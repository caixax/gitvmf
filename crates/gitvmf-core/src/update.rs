//! Updates of gitvmf itself.
//!
//! Every release publishes `manifest.json` (the version and, for each file,
//! its address and SHA-256) and `manifest.json.sig` (an Ed25519 signature of
//! the manifest bytes, in hex). A manifest is only trusted when its
//! signature matches the public key built into gitvmf, and a downloaded file
//! only when its SHA-256 matches the manifest. Downloads use the `curl`
//! program that comes with Windows 10 and later and with Linux, so proxy
//! and certificate settings of the system apply. The formats are described
//! in `docs/releases.md`.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};

use crate::assets::sha256_hex;
use crate::config::UpdateSettings;

/// Version of the manifest format this gitvmf understands.
pub const MANIFEST_FORMAT: u32 = 1;
/// Where the manifest of the latest release is published.
pub const DEFAULT_MANIFEST_URL: &str =
    "https://github.com/caixax/gitvmf/releases/latest/download/manifest.json";
/// The public key release manifests are signed with.
pub const PUBLIC_KEY: &str = "39f1bd8f9f5c4193e0f5f7ed11a5a1b46af9186aab59d8bfdedf6b2b72be5f40";
/// Environment variable that replaces the manifest address.
pub const URL_ENV: &str = "GITVMF_UPDATE_URL";
/// Environment variable that turns automatic checks off.
pub const DISABLE_ENV: &str = "GITVMF_NO_UPDATE_CHECK";
/// Environment variable that replaces the public key, honored only in
/// debug builds so tests can sign their own manifests.
pub const KEY_ENV: &str = "GITVMF_UPDATE_PUBLIC_KEY";
/// File, next to `user.toml`, remembering the last automatic check.
pub const CACHE_FILE: &str = "update-check.json";
/// Automatic checks happen at most this often, in seconds.
pub const CHECK_INTERVAL: u64 = 12 * 60 * 60;

/// Something that stops an update.
#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    /// No `curl` program.
    #[error("updates need the curl program, which was not found")]
    CurlMissing,
    /// A download failed.
    #[error("cannot download {url}: {message}")]
    Download {
        /// The address.
        url: String,
        /// What curl reported.
        message: String,
    },
    /// The manifest signature does not match.
    #[error("the update information could not be verified (bad signature), so it was ignored")]
    BadSignature,
    /// The manifest cannot be read.
    #[error("the update information cannot be read: {0}")]
    BadManifest(String),
    /// The release has nothing for this system.
    #[error("version {version} has no download for this system")]
    NoDownload {
        /// The version.
        version: String,
    },
    /// A downloaded file does not match the manifest.
    #[error("the download of {name} is damaged (its SHA-256 does not match), nothing was changed")]
    Damaged {
        /// The file.
        name: String,
    },
    /// The program cannot be replaced.
    #[error(
        "cannot replace {}: {source}. Download the new version from the releases page instead",
        path.display()
    )]
    Replace {
        /// The program.
        path: PathBuf,
        /// Why.
        source: std::io::Error,
    },
}

/// `manifest.json` of a release.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseManifest {
    /// Format version.
    pub format: u32,
    /// The released version.
    pub version: String,
    /// When it was published (RFC 3339).
    #[serde(default)]
    pub published: String,
    /// Address of the release notes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// The released files.
    pub files: Vec<ReleaseFile>,
}

/// One file of a release.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseFile {
    /// File name.
    pub name: String,
    /// What it is: `cli`, `gui-portable` or `gui-setup`.
    pub kind: String,
    /// The system it runs on, such as `windows-x64` (see [`platform`]).
    pub platform: String,
    /// Download address.
    pub url: String,
    /// SHA-256 in lowercase hex.
    pub sha256: String,
    /// Size in bytes.
    pub size: u64,
}

impl ReleaseManifest {
    /// The file of a kind for this system.
    pub fn file(&self, kind: &str) -> Option<&ReleaseFile> {
        let platform = platform()?;
        self.files
            .iter()
            .find(|file| file.kind == kind && file.platform == platform)
    }
}

/// This system, as named in manifests.
pub fn platform() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => Some("windows-x64"),
        ("linux", "x86_64") => Some("linux-x64"),
        _ => None,
    }
}

fn parse_version(text: &str) -> Option<([u64; 3], bool)> {
    let text = text.trim().trim_start_matches('v');
    let (core, pre) = match text.split_once(['-', '+']) {
        Some((core, rest)) => (core, !rest.is_empty() && text.contains('-')),
        None => (text, false),
    };
    let mut parts = core.split('.').map(|part| part.parse::<u64>().ok());
    let version = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some((version, pre))
}

/// Whether `candidate` is a later version than `current`.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some((new, new_pre)), Some((old, old_pre))) => {
            new > old || (new == old && old_pre && !new_pre)
        }
        _ => false,
    }
}

fn decode_hex(text: &str) -> Option<Vec<u8>> {
    let text = text.trim();
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(text.get(at..at + 2)?, 16).ok())
        .collect()
}

/// Checks a manifest against its signature and reads it.
pub fn verify_manifest(
    bytes: &[u8],
    signature_hex: &str,
    public_key_hex: &str,
) -> Result<ReleaseManifest, UpdateError> {
    let key: [u8; 32] = decode_hex(public_key_hex)
        .and_then(|key| key.try_into().ok())
        .ok_or(UpdateError::BadSignature)?;
    let signature: [u8; 64] = decode_hex(signature_hex)
        .and_then(|signature| signature.try_into().ok())
        .ok_or(UpdateError::BadSignature)?;
    let key = VerifyingKey::from_bytes(&key).map_err(|_| UpdateError::BadSignature)?;
    key.verify(bytes, &Signature::from_bytes(&signature))
        .map_err(|_| UpdateError::BadSignature)?;
    let manifest: ReleaseManifest = serde_json::from_slice(bytes)
        .map_err(|error| UpdateError::BadManifest(error.to_string()))?;
    if manifest.format > MANIFEST_FORMAT {
        return Err(UpdateError::BadManifest(format!(
            "it uses format {}, newer than this gitvmf understands; download the new version from the releases page",
            manifest.format
        )));
    }
    Ok(manifest)
}

/// Where and how to look for updates.
#[derive(Debug, Clone)]
pub struct Updater {
    /// Address of the manifest.
    pub manifest_url: String,
    /// Public key of the signatures, in hex.
    pub public_key: String,
    /// Whether automatic checks are on.
    pub automatic: bool,
    /// File remembering the last automatic check.
    pub cache: Option<PathBuf>,
}

impl Updater {
    /// Settings from `user.toml` and the environment.
    pub fn new(settings: &UpdateSettings, user_config_path: Option<&Path>) -> Updater {
        let manifest_url = std::env::var(URL_ENV)
            .ok()
            .or_else(|| settings.url.clone())
            .unwrap_or_else(|| DEFAULT_MANIFEST_URL.to_owned());
        let public_key = match std::env::var(KEY_ENV) {
            Ok(key) if cfg!(debug_assertions) => key,
            _ => PUBLIC_KEY.to_owned(),
        };
        // Development builds only check when pointed at a manifest.
        let automatic = settings.check
            && std::env::var_os(DISABLE_ENV).is_none()
            && (!cfg!(debug_assertions) || std::env::var_os(URL_ENV).is_some());
        Updater {
            manifest_url,
            public_key,
            automatic,
            cache: user_config_path
                .and_then(Path::parent)
                .map(|dir| dir.join(CACHE_FILE)),
        }
    }

    /// Reads and verifies the manifest of the latest release.
    pub fn latest(&self, timeout_secs: u32) -> Result<ReleaseManifest, UpdateError> {
        let manifest = curl_bytes(&self.manifest_url, timeout_secs)?;
        let signature = curl_bytes(&format!("{}.sig", self.manifest_url), timeout_secs)?;
        verify_manifest(
            &manifest,
            &String::from_utf8_lossy(&signature),
            &self.public_key,
        )
    }

    /// The automatic check: at most every [`CHECK_INTERVAL`], with a short
    /// timeout. Returns the newer release, if any; failures count as checks
    /// so an offline computer is not slowed down on every command.
    pub fn automatic_check(&self, current: &str) -> Result<Option<ReleaseManifest>, UpdateError> {
        if !self.automatic {
            return Ok(None);
        }
        let now = now();
        let cache: Option<CheckCache> = self
            .cache
            .as_ref()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|text| serde_json::from_str(&text).ok());
        if cache.is_some_and(|cache| now.saturating_sub(cache.checked) < CHECK_INTERVAL) {
            return Ok(None);
        }
        let result = self.latest(4);
        if let Some(path) = &self.cache {
            let record = CheckCache {
                checked: now,
                latest: result
                    .as_ref()
                    .ok()
                    .map(|manifest| manifest.version.clone()),
            };
            let _ = std::fs::create_dir_all(path.parent().unwrap_or(Path::new(".")));
            let _ = std::fs::write(path, serde_json::to_string(&record).unwrap_or_default());
        }
        Ok(result?.into_new(current))
    }
}

impl ReleaseManifest {
    /// Keeps the manifest only when it is newer than `current`.
    pub fn into_new(self, current: &str) -> Option<ReleaseManifest> {
        is_newer(&self.version, current).then_some(self)
    }
}

#[derive(Serialize, Deserialize)]
struct CheckCache {
    checked: u64,
    latest: Option<String>,
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

fn curl(timeout_secs: u32) -> Command {
    let mut command = Command::new("curl");
    command
        .args(["-fsSL", "--proto", "=https,file", "--proto-redir", "=https"])
        .arg("--connect-timeout")
        .arg(timeout_secs.min(10).to_string())
        .arg("--max-time")
        .arg(timeout_secs.to_string())
        .stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
}

fn run_curl(mut command: Command, url: &str) -> Result<Vec<u8>, UpdateError> {
    let output = command.output().map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound => UpdateError::CurlMissing,
        _ => UpdateError::Download {
            url: url.to_owned(),
            message: error.to_string(),
        },
    })?;
    if output.status.success() {
        return Ok(output.stdout);
    }
    let message = String::from_utf8_lossy(&output.stderr);
    Err(UpdateError::Download {
        url: url.to_owned(),
        message: message.trim().trim_start_matches("curl: ").to_owned(),
    })
}

fn curl_bytes(url: &str, timeout_secs: u32) -> Result<Vec<u8>, UpdateError> {
    let mut command = curl(timeout_secs);
    command.arg("--").arg(url);
    run_curl(command, url)
}

/// The program next to `exe` while it is downloaded, and the old program
/// after it was replaced.
fn sibling(exe: &Path, suffix: &str) -> PathBuf {
    let mut name = exe.file_name().unwrap_or_default().to_os_string();
    name.push(suffix);
    exe.with_file_name(name)
}

/// Removes what an earlier update left next to the program.
pub fn remove_leftovers(exe: &Path) {
    for suffix in [".old", ".new"] {
        let path = sibling(exe, suffix);
        if path.exists() {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Downloads the file of `kind` for this system from a release, checks it,
/// and puts it in place of `exe`. The running program keeps working; the
/// new one is used from the next start.
pub fn install(manifest: &ReleaseManifest, kind: &str, exe: &Path) -> Result<(), UpdateError> {
    let download = sibling(exe, ".new");
    download_checked(manifest, kind, &download)?;
    replace(exe, &download)
}

/// Downloads the zip of `kind` for this system from a release, checks it,
/// and puts each of `names` from it in place of the file with that name in
/// `dir`: the desktop application updates itself and the command line tool
/// next to it this way.
pub fn install_bundle(
    manifest: &ReleaseManifest,
    kind: &str,
    dir: &Path,
    names: &[&str],
) -> Result<(), UpdateError> {
    let archive_path = dir.join("gitvmf-update.zip");
    let file = download_checked(manifest, kind, &archive_path)?;
    let damaged = || UpdateError::Damaged {
        name: file.name.clone(),
    };
    let extracted: Result<Vec<(PathBuf, PathBuf)>, UpdateError> = (|| {
        let archive = std::fs::File::open(&archive_path).map_err(|_| damaged())?;
        let mut archive = zip::ZipArchive::new(archive).map_err(|_| damaged())?;
        let mut extracted = Vec::new();
        for name in names {
            let mut entry = archive.by_name(name).map_err(|_| damaged())?;
            let target = dir.join(name);
            let new = sibling(&target, ".new");
            let mut out = std::fs::File::create(&new).map_err(|source| UpdateError::Replace {
                path: target.clone(),
                source,
            })?;
            std::io::copy(&mut entry, &mut out).map_err(|_| damaged())?;
            extracted.push((target, new));
        }
        Ok(extracted)
    })();
    let _ = std::fs::remove_file(&archive_path);
    for (target, new) in extracted? {
        replace(&target, &new)?;
    }
    Ok(())
}

/// Downloads the file of `kind` to `path` and checks it against the
/// manifest.
fn download_checked<'a>(
    manifest: &'a ReleaseManifest,
    kind: &str,
    path: &Path,
) -> Result<&'a ReleaseFile, UpdateError> {
    let file = manifest.file(kind).ok_or_else(|| UpdateError::NoDownload {
        version: manifest.version.clone(),
    })?;
    let mut command = curl(900);
    command.arg("-o").arg(path).arg("--").arg(&file.url);
    run_curl(command, &file.url)?;
    let bytes = std::fs::read(path).unwrap_or_default();
    if bytes.len() as u64 != file.size || sha256_hex(&bytes) != file.sha256 {
        let _ = std::fs::remove_file(path);
        return Err(UpdateError::Damaged {
            name: file.name.clone(),
        });
    }
    Ok(file)
}

/// Puts `new` in place of `target`. A running program cannot be overwritten
/// on Windows, but it can be renamed: move it aside, then move the new one
/// in.
fn replace(target: &Path, new: &Path) -> Result<(), UpdateError> {
    let replace_error = |source| UpdateError::Replace {
        path: target.to_path_buf(),
        source,
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(new, std::fs::Permissions::from_mode(0o755))
            .map_err(replace_error)?;
    }
    let old = sibling(target, ".old");
    let _ = std::fs::remove_file(&old);
    if target.exists()
        && let Err(error) = std::fs::rename(target, &old)
    {
        let _ = std::fs::remove_file(new);
        return Err(replace_error(error));
    }
    if let Err(error) = std::fs::rename(new, target) {
        let _ = std::fs::rename(&old, target);
        let _ = std::fs::remove_file(new);
        return Err(replace_error(error));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use ed25519_dalek::{Signer, SigningKey};

    use super::*;

    #[test]
    fn versions_compare_by_number() {
        assert!(is_newer("0.2.0", "0.1.9"));
        assert!(is_newer("1.10.0", "1.9.3"));
        assert!(is_newer("v1.0.0", "1.0.0-beta.2"));
        assert!(!is_newer("1.0.0-beta.2", "1.0.0"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1", "0.0.1"));
        assert!(!is_newer("nonsense", "0.1.0"));
    }

    #[test]
    fn manifests_need_a_valid_signature() {
        let key = SigningKey::from_bytes(&[7; 32]);
        let public: String = key
            .verifying_key()
            .to_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let manifest = br#"{"format":1,"version":"9.0.0","files":[]}"#;
        let signature: String = key
            .sign(manifest)
            .to_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();

        let read = verify_manifest(manifest, &signature, &public).unwrap();
        assert_eq!(read.version, "9.0.0");
        let tampered = br#"{"format":1,"version":"9.0.1","files":[]}"#;
        assert!(matches!(
            verify_manifest(tampered, &signature, &public),
            Err(UpdateError::BadSignature)
        ));
        assert!(matches!(
            verify_manifest(manifest, &signature, PUBLIC_KEY),
            Err(UpdateError::BadSignature)
        ));
        assert!(matches!(
            verify_manifest(manifest, "zz", &public),
            Err(UpdateError::BadSignature)
        ));
    }

    #[test]
    fn bundles_replace_every_named_file() {
        let dir = tempfile::tempdir().unwrap();
        let zip_path = dir.path().join("bundle.zip");
        {
            use std::io::Write;
            let mut zip = zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
            for (name, text) in [
                ("app.exe", "new app"),
                ("tool.exe", "new tool"),
                ("README.md", "x"),
            ] {
                zip.start_file(name, zip::write::SimpleFileOptions::default())
                    .unwrap();
                zip.write_all(text.as_bytes()).unwrap();
            }
            zip.finish().unwrap();
        }
        let bytes = std::fs::read(&zip_path).unwrap();
        let url = format!(
            "file:///{}",
            zip_path
                .to_str()
                .unwrap()
                .replace('\\', "/")
                .trim_start_matches('/')
        );
        let manifest = ReleaseManifest {
            format: 1,
            version: "9.9.9".into(),
            published: String::new(),
            notes: None,
            files: vec![ReleaseFile {
                name: "bundle.zip".into(),
                kind: "gui-portable".into(),
                platform: platform().unwrap_or("unknown").into(),
                url,
                sha256: sha256_hex(&bytes),
                size: bytes.len() as u64,
            }],
        };
        if platform().is_none() {
            return;
        }
        let install_dir = dir.path().join("install");
        std::fs::create_dir_all(&install_dir).unwrap();
        std::fs::write(install_dir.join("app.exe"), "old app").unwrap();
        install_bundle(
            &manifest,
            "gui-portable",
            &install_dir,
            &["app.exe", "tool.exe"],
        )
        .unwrap();
        assert_eq!(
            std::fs::read_to_string(install_dir.join("app.exe")).unwrap(),
            "new app"
        );
        assert_eq!(
            std::fs::read_to_string(install_dir.join("tool.exe")).unwrap(),
            "new tool"
        );
        assert!(!install_dir.join("README.md").exists());
        assert!(!install_dir.join("gitvmf-update.zip").exists());
    }

    #[test]
    fn the_built_in_key_is_valid() {
        let key: [u8; 32] = decode_hex(PUBLIC_KEY).unwrap().try_into().unwrap();
        assert!(VerifyingKey::from_bytes(&key).is_ok());
    }
}
