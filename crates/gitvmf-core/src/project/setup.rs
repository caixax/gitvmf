//! Keeping a project's git setup current: the gitvmf drivers in the
//! repository settings and the managed block of `.gitattributes`.
//!
//! Repository settings are not part of the history, so a fresh copy of a
//! project has none. Every command that opens a project checks them and
//! fixes what is missing or points to another gitvmf program.

use std::path::Path;

use gitvmf_vcs::GitRepository;

use super::files::{BLOCK_END, BLOCK_START, GITATTRIBUTES_BLOCK, with_managed_block};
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
    ]
}

/// Sets the driver settings that are missing or different. Returns whether
/// anything changed.
pub(crate) fn register_drivers(repo: &GitRepository, program: &str) -> Result<bool, ProjectError> {
    let mut current = repo.local_config("filter.gitvmf.")?;
    current.extend(repo.local_config("diff.gitvmf.")?);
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

/// Rewrites the managed block of `.gitattributes` when it is missing or
/// from an older gitvmf. Returns whether the file changed.
pub(crate) fn refresh_attributes(root: &Path) -> Result<bool, ProjectError> {
    let path = root.join(".gitattributes");
    let existing = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(io_error("read .gitattributes")(error)),
    };
    let current = format!("{BLOCK_START}\n{GITATTRIBUTES_BLOCK}\n{BLOCK_END}");
    if existing.contains(&current) {
        return Ok(false);
    }
    std::fs::write(&path, with_managed_block(&existing, GITATTRIBUTES_BLOCK))
        .map_err(io_error("update .gitattributes"))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(settings.len(), 3);
        assert_eq!(settings[0].1, "'gitvmf' filter clean -- %f");
        assert_eq!(settings[2].0, "diff.gitvmf.command");
    }
}
