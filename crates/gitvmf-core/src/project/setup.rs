//! Keeping a project's git setup current: the gitvmf drivers in the
//! repository settings and the managed block of `.gitattributes`.
//!
//! Repository settings are not part of the history, so a fresh copy of a
//! project has none. Every command that opens a project checks them and
//! fixes what is missing or points to another gitvmf program.

use std::path::Path;

use gitvmf_vcs::{Git, GitRepository};

use super::files::{BLOCK_END, BLOCK_START, with_managed_block};
use super::{ProjectError, io_error};

/// The program text git runs for the drivers, such as
/// `'C:/Tools/gitvmf.exe'`: the path in single quotes, with forward slashes
/// so the shell git uses on Windows reads it correctly.
pub fn driver_program(executable: &Path) -> String {
    let path = executable.to_string_lossy().replace('\\', "/");
    format!("'{}'", path.replace('\'', "'\\''"))
}

/// The repository settings gitvmf needs, for a given program text.
pub fn driver_settings(program: &str) -> Vec<(String, String)> {
    vec![
        (
            "filter.gitvmf.clean".to_owned(),
            format!("{program} filter clean -- %f"),
        ),
        (
            "filter.gitvmf.smudge".to_owned(),
            format!("{program} filter smudge -- %f"),
        ),
        (
            "diff.gitvmf.command".to_owned(),
            format!("{program} filter diff"),
        ),
        (
            "merge.gitvmf.name".to_owned(),
            "gitvmf object by object map merge".to_owned(),
        ),
        (
            "merge.gitvmf.driver".to_owned(),
            format!("{program} filter merge %O %A %B %P"),
        ),
    ]
}

/// Sets the driver settings that are missing or different. Returns whether
/// anything changed.
pub(crate) fn register_drivers(repo: &GitRepository, program: &str) -> Result<bool, ProjectError> {
    let mut current = repo.local_config("filter.gitvmf.")?;
    current.extend(repo.local_config("diff.gitvmf.")?);
    current.extend(repo.local_config("merge.gitvmf.")?);
    let mut changed = false;
    for (key, value) in driver_settings(program) {
        let up_to_date = current
            .iter()
            .any(|(existing, existing_value)| existing == &key && existing_value == &value);
        if !up_to_date {
            tracing::debug!(%key, %value, "registering git driver");
            repo.set_local_config(&key, &value)?;
            changed = true;
        }
    }
    Ok(changed)
}

/// Rewrites the managed block of a file when it is missing or out of date
/// (an older gitvmf, or another asset storage mode). Returns whether the
/// file changed.
pub(crate) fn refresh_managed_block(
    root: &Path,
    file: &str,
    body: &str,
) -> Result<bool, ProjectError> {
    let path = root.join(file);
    let existing = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(io_error(format!("read {file}"))(error)),
    };
    let current = format!("{BLOCK_START}\n{body}\n{BLOCK_END}");
    // Git may check the file out with CRLF (core.autocrlf), which is the
    // same content.
    if existing.replace("\r\n", "\n").contains(&current) {
        return Ok(false);
    }
    std::fs::write(&path, with_managed_block(&existing, body))
        .map_err(io_error(format!("update {file}")))?;
    Ok(true)
}

/// Prepares Git LFS for a project that stores assets with it: checks it is
/// installed, enables it for the repository and writes `.lfsconfig` when a
/// separate LFS server is set. Returns notices about files it changed.
pub(crate) fn prepare_lfs(
    git: &Git,
    repo: &GitRepository,
    root: &Path,
    lfs_url: Option<&str>,
) -> Result<Vec<String>, ProjectError> {
    if git.lfs_version().is_none() {
        return Err(ProjectError::LfsMissing);
    }
    if repo.local_config("filter.lfs.")?.is_empty() {
        repo.install_lfs()?;
    }
    let mut notices = Vec::new();
    if let Some(url) = lfs_url {
        let wanted = format!("[lfs]\n\turl = {url}\n");
        let path = root.join(".lfsconfig");
        let present = std::fs::read_to_string(&path)
            .ok()
            .map(|text| text.replace("\r\n", "\n"));
        if present.as_deref() != Some(wanted.as_str()) {
            std::fs::write(&path, wanted).map_err(io_error("write .lfsconfig"))?;
            notices.push(format!(
                "set the Git LFS server to {url} in .lfsconfig; the change is part of the next save"
            ));
        }
    }
    Ok(notices)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crlf_checkouts_of_a_current_block_are_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let block = format!("{BLOCK_START}\r\n*.bsp\r\n{BLOCK_END}\r\n");
        std::fs::write(dir.path().join(".gitignore"), &block).unwrap();
        assert!(!refresh_managed_block(dir.path(), ".gitignore", "*.bsp").unwrap());
        assert_eq!(
            std::fs::read_to_string(dir.path().join(".gitignore")).unwrap(),
            block
        );
        assert!(refresh_managed_block(dir.path(), ".gitignore", "*.prt").unwrap());
    }

    #[test]
    fn program_paths_are_quoted_for_the_shell() {
        assert_eq!(
            driver_program(Path::new("C:\\Program Files\\gitvmf\\gitvmf.exe")),
            "'C:/Program Files/gitvmf/gitvmf.exe'"
        );
        assert_eq!(
            driver_program(Path::new("/home/o'neil/bin/gitvmf")),
            "'/home/o'\\''neil/bin/gitvmf'"
        );
    }

    #[test]
    fn settings_cover_both_filters_and_the_diff_driver() {
        let settings = driver_settings("'gitvmf'");
        assert_eq!(settings.len(), 5);
        assert_eq!(settings[0].1, "'gitvmf' filter clean -- %f");
        assert_eq!(settings[2].0, "diff.gitvmf.command");
    }
}
