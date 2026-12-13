//! Releasing a version of the maps (`gitvmf release`).
//!
//! A release compiles every map with a profile (default `final`) and stops
//! at the first problem. Then it adds a section to `CHANGELOG.md` listing
//! the versions saved since the previous release, saves it, tags that
//! version `v<version>` and writes `releases/<title>_v<version>.zip` with
//! the compiled maps and an optional readme.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use gitvmf_vcs::Vcs;
use serde::Serialize;

use super::compile::{CompileOptions, CompileReport};
use super::{Project, ProjectError, io_error};
use crate::compile::CompileEvent;
use crate::session::Session;

/// The changelog file at the project root.
pub const CHANGELOG_FILE: &str = "CHANGELOG.md";

/// What to release.
#[derive(Debug, Clone, Default)]
pub struct ReleaseOptions {
    /// The version, such as `1.2.0` (a leading `v` is accepted).
    pub version: String,
    /// The compile profile (default: `final`).
    pub profile: Option<String>,
    /// A readme to put in the archive as `README.txt`.
    pub readme: Option<PathBuf>,
    /// Build cubemaps, overriding the profile.
    pub cubemaps: Option<bool>,
}

/// What a release did.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReleaseReport {
    /// The version.
    pub version: String,
    /// The tag naming it.
    pub tag: String,
    /// Short id of the release version.
    pub revision: String,
    /// The archive written.
    pub archive: PathBuf,
    /// The changelog section added.
    pub changelog: String,
    /// How the maps compiled.
    pub compile: CompileReport,
}

/// Whether a version looks like `1.2.3` or `1.2.3-beta.1`.
pub fn is_version(version: &str) -> bool {
    let (core, pre) = match version.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (version, None),
    };
    let parts: Vec<&str> = core.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
        && pre.is_none_or(|pre| {
            !pre.is_empty()
                && pre
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        })
}

/// Today's date as `YYYY-MM-DD` (UTC).
pub fn today() -> String {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let (year, month, day) = civil_date(i64::try_from(seconds / 86_400).unwrap_or(0));
    format!("{year:04}-{month:02}-{day:02}")
}

/// The calendar date of a day number counted from 1970-01-01.
fn civil_date(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// `CHANGELOG.md` with a new section added after its title.
pub fn with_changelog_section(existing: &str, section: &str) -> String {
    if existing.trim().is_empty() {
        return format!("# Changelog\n\n{section}");
    }
    match existing.split_once('\n') {
        Some((title, rest)) if title.starts_with("# ") => {
            format!("{title}\n\n{section}\n{}", rest.trim_start_matches('\n'))
        }
        _ => format!("{section}\n{existing}"),
    }
}

impl Project {
    /// Releases a version: compile, changelog, save, tag and archive.
    pub fn release(
        &self,
        session: &Session,
        options: &ReleaseOptions,
        on_event: &mut dyn FnMut(CompileEvent<'_>),
    ) -> Result<ReleaseReport, ProjectError> {
        let version = options.version.trim().trim_start_matches('v').to_owned();
        if !is_version(&version) {
            return Err(ProjectError::InvalidVersion {
                version: options.version.clone(),
            });
        }
        let tag = format!("v{version}");
        let tags = self.repo.tags()?;
        if tags.iter().any(|existing| existing.name == tag) {
            return Err(ProjectError::Vcs(gitvmf_vcs::VcsError::TagExists {
                name: tag,
            }));
        }
        self.repo.head()?.ok_or(ProjectError::NothingSavedYet)?;
        let unsaved: Vec<String> = self
            .repo
            .status()?
            .changes
            .into_iter()
            .map(|change| change.path)
            .collect();
        if !unsaved.is_empty() {
            return Err(ProjectError::UnsavedChanges { files: unsaved });
        }

        let (profile, _) = self.choose_profile(options.profile.as_deref(), true)?;
        let compile = self.compile(
            session,
            &CompileOptions {
                profile: Some(profile),
                maps: Vec::new(),
                cubemaps: options.cubemaps,
            },
            on_event,
        )?;
        let problems: Vec<String> = compile
            .maps
            .iter()
            .filter(|map| !map.is_clean())
            .map(|map| map.map.clone())
            .collect();
        if !problems.is_empty() {
            return Err(ProjectError::ReleaseFailed { maps: problems });
        }

        // Versions saved since the previous release, newest first.
        let released: Vec<String> = tags
            .iter()
            .filter(|tag| tag.name.starts_with('v'))
            .map(|tag| tag.revision.as_str().to_owned())
            .collect();
        let mut entries = Vec::new();
        for commit in self.repo.log(None, None)? {
            if released.contains(&commit.revision.as_str().to_owned()) {
                break;
            }
            entries.push(format!(
                "- {} ({})",
                commit.summary,
                commit.revision.short()
            ));
        }
        let section = format!("## {tag} ({})\n\n{}\n", today(), entries.join("\n"));
        let path = self.root.join(CHANGELOG_FILE);
        let existing = std::fs::read_to_string(&path).unwrap_or_default();
        std::fs::write(&path, with_changelog_section(&existing, &section))
            .map_err(io_error(format!("write {CHANGELOG_FILE}")))?;

        let identity = session.identity(&self.root)?;
        self.repo.stage(&[CHANGELOG_FILE.to_owned()])?;
        let revision = self.repo.commit(&format!("Release {tag}"), &identity)?;
        self.repo.create_tag(&tag, &revision, &section, &identity)?;

        let archive = self.write_archive(&version, &compile, options.readme.as_deref())?;
        Ok(ReleaseReport {
            version,
            tag,
            revision: revision.short().to_owned(),
            archive,
            changelog: section,
            compile,
        })
    }

    /// Writes `releases/<title>_v<version>.zip` with the compiled maps under
    /// `maps/` and the readme as `README.txt`.
    fn write_archive(
        &self,
        version: &str,
        compile: &CompileReport,
        readme: Option<&Path>,
    ) -> Result<PathBuf, ProjectError> {
        let folder = self.root.join("releases");
        std::fs::create_dir_all(&folder).map_err(io_error("create the releases folder"))?;
        let path = folder.join(format!("{}_v{version}.zip", self.config.project.title));
        let file =
            std::fs::File::create(&path).map_err(io_error(format!("create {}", path.display())))?;
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let mut add = |name: &str, source: &Path| -> Result<(), ProjectError> {
            let bytes =
                std::fs::read(source).map_err(io_error(format!("read {}", source.display())))?;
            zip.start_file(name, options)
                .map_err(|error| ProjectError::Io {
                    action: format!("add {name} to the archive"),
                    source: std::io::Error::other(error),
                })?;
            zip.write_all(&bytes)
                .map_err(io_error(format!("add {name} to the archive")))
        };
        for map in &compile.maps {
            let name = map
                .bsp
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            add(&format!("maps/{name}"), &map.bsp)?;
        }
        if let Some(readme) = readme {
            add("README.txt", readme)?;
        }
        zip.finish().map_err(|error| ProjectError::Io {
            action: format!("finish {}", path.display()),
            source: std::io::Error::other(error),
        })?;
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        for good in ["1.0.0", "0.3.12", "2.0.0-beta.1", "1.0.0-rc1"] {
            assert!(is_version(good), "{good}");
        }
        for bad in ["1.0", "1.0.0.0", "v1.0.0", "1.x.0", "1.0.0-", "1.0.0-a b"] {
            assert!(!is_version(bad), "{bad}");
        }
    }

    #[test]
    fn dates() {
        assert_eq!(civil_date(0), (1970, 1, 1));
        assert_eq!(civil_date(11_017), (2000, 3, 1));
        assert_eq!(civil_date(20_435), (2025, 12, 13));
        assert_eq!(today().len(), 10);
    }

    #[test]
    fn changelog_sections_go_after_the_title() {
        let section = "## v1.1.0 (2026-12-13)\n\n- Faster door (abc1234)\n";
        assert_eq!(
            with_changelog_section("", section),
            format!("# Changelog\n\n{section}")
        );
        let existing = "# Changelog\n\n## v1.0.0 (2026-12-01)\n\n- First (def5678)\n";
        assert_eq!(
            with_changelog_section(existing, section),
            format!("# Changelog\n\n{section}\n## v1.0.0 (2026-12-01)\n\n- First (def5678)\n")
        );
    }
}
