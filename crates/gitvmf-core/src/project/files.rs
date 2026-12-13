//! Files gitvmf writes into a project: the managed parts of `.gitignore`
//! and `.gitattributes`.
//!
//! gitvmf only owns the lines between its markers. Anything the user
//! writes outside them is kept when gitvmf updates the block.

use std::path::Path;

use crate::config::AssetMode;

/// First line of a managed block.
pub const BLOCK_START: &str = "# >>> gitvmf: managed block, changes here are overwritten";
/// Last line of a managed block.
pub const BLOCK_END: &str = "# <<< gitvmf";

/// What gitvmf always keeps out of history.
const GITIGNORE_BASE: &str = "\
# Compiled maps and compiler by-products
*.bsp
*.lin
*.prt
*.log
# Hammer backups and autosaves
*.vmx
autosave/
# AI node graphs, rebuilt by the game
*.ain
# Release archives written by gitvmf release
/releases/
# Exports and snapshots written by gitvmf
/exports/";

/// How git must always treat project files.
const GITATTRIBUTES_BASE: &str = "\
# Map sources: stored without editor state or line ending conversion,
# compared object by object
*.vmf -text filter=gitvmf diff=gitvmf merge=gitvmf";

/// Folders of custom assets, kept on each computer in `local` mode.
pub const ASSET_FOLDERS: [&str; 4] = ["materials", "models", "sound", "particles"];

/// Binary asset files stored with Git LFS in `lfs` mode.
pub const LFS_PATTERNS: [&str; 10] = [
    "*.vtf", "*.mdl", "*.vvd", "*.vtx", "*.phy", "*.ani", "*.wav", "*.mp3", "*.ogg", "*.pcf",
];

/// What gitvmf keeps out of history for an asset storage mode.
pub fn gitignore_block(mode: AssetMode) -> String {
    let mut block = GITIGNORE_BASE.to_owned();
    if mode == AssetMode::Local {
        block.push_str("\n# Custom assets stay on each computer (assets.mode is local)");
        for folder in ASSET_FOLDERS {
            block.push_str(&format!("\n/{folder}/"));
        }
    }
    block
}

/// How git must treat project files for an asset storage mode.
pub fn gitattributes_block(mode: AssetMode) -> String {
    let mut block = GITATTRIBUTES_BASE.to_owned();
    if mode == AssetMode::Lfs {
        block.push_str("\n# Binary assets are stored with Git LFS (assets.mode is lfs)");
        for pattern in LFS_PATTERNS {
            block.push_str(&format!("\n{pattern} filter=lfs diff=lfs merge=lfs -text"));
        }
    }
    block
}

/// Returns `existing` with the managed block set to `body`, adding the
/// block at the end when there is none. Lines use LF.
pub fn with_managed_block(existing: &str, body: &str) -> String {
    let block = format!("{BLOCK_START}\n{body}\n{BLOCK_END}\n");
    let start = existing.find(BLOCK_START);
    let end = start.and_then(|start| {
        existing[start..]
            .find(BLOCK_END)
            .map(|offset| start + offset + BLOCK_END.len())
    });
    match (start, end) {
        (Some(start), Some(end)) => {
            let after = &existing[end..];
            let rest = after
                .strip_prefix("\r\n")
                .or_else(|| after.strip_prefix('\n'))
                .unwrap_or(after);
            format!("{}{block}{rest}", &existing[..start])
        }
        _ if existing.trim().is_empty() => block,
        _ => {
            let separator = if existing.ends_with('\n') {
                "\n"
            } else {
                "\n\n"
            };
            format!("{existing}{separator}{block}")
        }
    }
}

/// Writes the managed block into a file, creating the file if needed.
pub fn write_managed_block(path: &Path, body: &str) -> std::io::Result<()> {
    let existing = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error),
    };
    let updated = with_managed_block(&existing, body);
    if updated != existing {
        std::fs::write(path, updated)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crlf_checkouts_keep_their_layout() {
        let existing = format!("user.bsp\r\n{BLOCK_START}\r\nold\r\n{BLOCK_END}\r\nmine\r\n");
        assert_eq!(
            with_managed_block(&existing, "new"),
            format!("user.bsp\r\n{BLOCK_START}\nnew\n{BLOCK_END}\nmine\r\n")
        );
    }

    #[test]
    fn creates_the_block_in_an_empty_file() {
        assert_eq!(
            with_managed_block("", "*.bsp"),
            format!("{BLOCK_START}\n*.bsp\n{BLOCK_END}\n")
        );
    }

    #[test]
    fn appends_after_user_lines() {
        let text = with_managed_block("notes/\n", "*.bsp");
        assert_eq!(
            text,
            format!("notes/\n\n{BLOCK_START}\n*.bsp\n{BLOCK_END}\n")
        );
        let text = with_managed_block("notes/", "*.bsp");
        assert!(text.starts_with("notes/\n\n"));
    }

    #[test]
    fn replaces_only_the_block() {
        let before = format!("top/\n{BLOCK_START}\n*.old\n{BLOCK_END}\nbottom/\n");
        let after = with_managed_block(&before, "*.new");
        assert_eq!(
            after,
            format!("top/\n{BLOCK_START}\n*.new\n{BLOCK_END}\nbottom/\n")
        );
        assert_eq!(with_managed_block(&after, "*.new"), after);
    }
}
