//! Files gitvmf writes into a project: the managed parts of `.gitignore`
//! and `.gitattributes`.
//!
//! gitvmf only owns the lines between its markers. Anything the user
//! writes outside them is kept when gitvmf updates the block.

use std::path::Path;

/// First line of a managed block.
pub const BLOCK_START: &str = "# >>> gitvmf: managed block, changes here are overwritten";
/// Last line of a managed block.
pub const BLOCK_END: &str = "# <<< gitvmf";

/// What gitvmf keeps out of history.
pub const GITIGNORE_BLOCK: &str = "\
# Compiled maps and compiler by-products
*.bsp
*.lin
*.prt
*.log
# Hammer backups and autosaves
*.vmx
autosave/
# AI node graphs, rebuilt by the game
*.ain";

/// How git must treat project files.
pub const GITATTRIBUTES_BLOCK: &str = "\
# Map sources: stored without editor state or line ending conversion,
# compared object by object
*.vmf -text filter=gitvmf diff=gitvmf";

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
            let rest = existing[end..]
                .strip_prefix('\n')
                .unwrap_or(&existing[end..]);
            let rest = rest.strip_prefix('\r').unwrap_or(rest);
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
