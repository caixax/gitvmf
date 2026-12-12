//! Working tree status and its parsing from `git status --porcelain=v2 -z`.

use crate::Revision;

/// How a file differs from the last saved version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ChangeKind {
    /// The file is new.
    Added,
    /// The file content changed.
    Modified,
    /// The file was removed.
    Deleted,
    /// The file was moved or renamed.
    Renamed,
    /// The file has an unresolved merge conflict.
    Conflicted,
}

/// One changed file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileChange {
    /// Path relative to the repository root, with `/` separators.
    pub path: String,
    /// What happened to the file.
    pub kind: ChangeKind,
    /// The previous path of a renamed file.
    pub from: Option<String>,
}

/// The state of a working tree compared with the last saved version.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RepoStatus {
    /// The current branch, `None` when no branch is checked out.
    pub branch: Option<String>,
    /// The last saved version, `None` before the first save.
    pub head: Option<Revision>,
    /// Changed files, sorted by path.
    pub changes: Vec<FileChange>,
}

/// Parses the output of
/// `git status --porcelain=v2 -z --branch --untracked-files=all`.
///
/// Staged and unstaged changes are merged: gitvmf only cares how a file
/// differs from the last saved version.
///
/// Also returns the files only modified on disk (nothing staged). Git may
/// report those as modified when only their size changed, without looking
/// at what its filters would store, so they need checking.
pub(crate) fn parse_porcelain_v2(output: &[u8]) -> (RepoStatus, Vec<String>) {
    let text = String::from_utf8_lossy(output);
    let mut status = RepoStatus::default();
    let mut modified_on_disk = Vec::new();
    let mut records = text.split('\0');
    while let Some(record) = records.next() {
        if let Some(header) = record.strip_prefix("# ") {
            if let Some(oid) = header.strip_prefix("branch.oid ")
                && oid != "(initial)"
            {
                status.head = Some(Revision::new(oid));
            } else if let Some(head) = header.strip_prefix("branch.head ")
                && head != "(detached)"
            {
                status.branch = Some(head.to_owned());
            }
            continue;
        }
        let change = match record.as_bytes().first() {
            Some(b'?') => record.get(2..).map(|path| FileChange {
                path: path.to_owned(),
                kind: ChangeKind::Added,
                from: None,
            }),
            Some(b'1') => {
                let fields: Vec<&str> = record.splitn(9, ' ').collect();
                if let (Some(&".M"), Some(path)) = (fields.get(1), fields.get(8)) {
                    modified_on_disk.push((*path).to_owned());
                }
                ordinary_change(&fields)
            }
            Some(b'2') => {
                let fields: Vec<&str> = record.splitn(10, ' ').collect();
                let from = records.next().map(str::to_owned);
                fields.get(9).map(|path| FileChange {
                    path: (*path).to_owned(),
                    kind: ChangeKind::Renamed,
                    from,
                })
            }
            Some(b'u') => {
                let fields: Vec<&str> = record.splitn(11, ' ').collect();
                fields.get(10).map(|path| FileChange {
                    path: (*path).to_owned(),
                    kind: ChangeKind::Conflicted,
                    from: None,
                })
            }
            _ => None,
        };
        status.changes.extend(change);
    }
    status.changes.sort_by(|a, b| a.path.cmp(&b.path));
    (status, modified_on_disk)
}

/// Interprets a `1 XY ...` record. Returns `None` for a file that was added
/// and then deleted again, which does not differ from the saved version.
fn ordinary_change(fields: &[&str]) -> Option<FileChange> {
    let (xy, path) = (fields.get(1)?, fields.get(8)?);
    let mut flags = xy.chars();
    let (staged, unstaged) = (flags.next()?, flags.next()?);
    let kind = match (staged, unstaged) {
        ('A', 'D') => return None,
        ('A', _) => ChangeKind::Added,
        ('D', _) | (_, 'D') => ChangeKind::Deleted,
        _ => ChangeKind::Modified,
    };
    Some(FileChange {
        path: (*path).to_owned(),
        kind,
        from: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(path: &str, kind: ChangeKind) -> FileChange {
        FileChange {
            path: path.into(),
            kind,
            from: None,
        }
    }

    #[test]
    fn parses_every_record_type() {
        let output = concat!(
            "# branch.oid 1234567890abcdef1234567890abcdef12345678\0",
            "# branch.head main\0",
            "1 .M N... 100644 100644 100644 aaa bbb mapsrc/a map.vmf\0",
            "1 A. N... 000000 100644 100644 000 bbb gitvmf.toml\0",
            "1 D. N... 100644 000000 000000 aaa 000 old.txt\0",
            "1 .D N... 100644 100644 000000 aaa aaa gone.txt\0",
            "1 AD N... 000000 100644 000000 000 bbb temp.txt\0",
            "2 R. N... 100644 100644 100644 aaa aaa R100 mapsrc/new.vmf\0mapsrc/old.vmf\0",
            "u UU N... 100644 100644 100644 100644 a b c conflict.vmf\0",
            "? materials/new texture.vtf\0",
        );
        let (status, modified_on_disk) = parse_porcelain_v2(output.as_bytes());
        assert_eq!(modified_on_disk, ["mapsrc/a map.vmf"]);
        assert_eq!(status.branch.as_deref(), Some("main"));
        assert_eq!(status.head.as_ref().map(Revision::short), Some("1234567"));
        assert_eq!(
            status.changes,
            [
                change("conflict.vmf", ChangeKind::Conflicted),
                change("gitvmf.toml", ChangeKind::Added),
                change("gone.txt", ChangeKind::Deleted),
                change("mapsrc/a map.vmf", ChangeKind::Modified),
                FileChange {
                    path: "mapsrc/new.vmf".into(),
                    kind: ChangeKind::Renamed,
                    from: Some("mapsrc/old.vmf".into()),
                },
                change("materials/new texture.vtf", ChangeKind::Added),
                change("old.txt", ChangeKind::Deleted),
            ]
        );
    }

    #[test]
    fn new_repository_has_no_head() {
        let output = "# branch.oid (initial)\0# branch.head main\0? a.vmf\0";
        let (status, _) = parse_porcelain_v2(output.as_bytes());
        assert_eq!(status.head, None);
        assert_eq!(status.branch.as_deref(), Some("main"));
        assert_eq!(status.changes.len(), 1);
    }

    #[test]
    fn detached_head_has_no_branch() {
        let output = "# branch.oid abc\0# branch.head (detached)\0";
        assert_eq!(parse_porcelain_v2(output.as_bytes()).0.branch, None);
    }
}
