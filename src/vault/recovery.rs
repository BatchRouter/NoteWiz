use super::{is_link, markdown, metadata, save, validate_id};
use anyhow::{Context, Result, ensure};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Debug)]
pub struct Version {
    pub id: String,
    pub trashed: bool,
    pub modified: SystemTime,
    pub path: PathBuf,
}

fn archive_folder(path: &Path) -> Result<bool> {
    let Some(m) = metadata(path)? else {
        return Ok(false);
    };
    ensure!(
        m.is_dir() && !is_link(&m),
        "Unsafe recovery folder {}",
        path.display()
    );
    Ok(true)
}

pub fn versions(root: &Path) -> Result<Vec<Version>> {
    let mut result = vec![];
    let private = root.join(".notewiz");
    if !archive_folder(&private)? {
        return Ok(result);
    }
    for (kind, trashed) in [("trash", true), ("history", false)] {
        let base = private.join(kind);
        if !archive_folder(&base)? {
            continue;
        }
        let mut pending = vec![base.clone()];
        while let Some(dir) = pending.pop() {
            for entry in fs::read_dir(&dir)? {
                let path = entry?.path();
                let Some(meta) = metadata(&path)? else {
                    continue;
                };
                if is_link(&meta) {
                    continue;
                }
                if meta.is_dir() {
                    pending.push(path);
                    continue;
                }
                if !meta.is_file() || !markdown(&path) {
                    continue;
                }
                let relative = dir.strip_prefix(&base)?;
                let parent = if trashed {
                    // Each delete gets its own unique subdirectory.
                    let Some(folder) = relative.parent() else {
                        continue;
                    };
                    if relative
                        .file_name()
                        .is_none_or(|n| !n.to_string_lossy().starts_with(".tmp"))
                        || folder.file_name() != path.file_stem()
                    {
                        continue;
                    }
                    folder
                } else {
                    if !history_file(&path) {
                        continue;
                    }
                    relative
                };
                let id = parent
                    .to_str()
                    .context("Invalid recovery filename")?
                    .replace(std::path::MAIN_SEPARATOR, "/");
                validate_id(&id)?;
                result.push(Version {
                    id,
                    trashed,
                    modified: meta.modified()?,
                    path,
                });
            }
        }
    }
    result.sort_by_key(|v| std::cmp::Reverse(v.modified));
    Ok(result)
}

pub(super) fn history_file(path: &Path) -> bool {
    markdown(path)
        && path
            .file_stem()
            .and_then(|v| v.to_str())
            .and_then(|s| s.split_once('-'))
            .is_some_and(|(stamp, suffix)| {
                stamp.len() == 13
                    && stamp.bytes().all(|c| c.is_ascii_digit())
                    && suffix.len() == 6
                    && suffix.bytes().all(|c| c.is_ascii_alphanumeric())
            })
}

pub fn read_version(root: &Path, v: &Version) -> Result<String> {
    validate_id(&v.id)?;
    let mut folder = root.join(".notewiz");
    ensure!(archive_folder(&folder)?, "Recovery folder unavailable");
    folder.push(if v.trashed { "trash" } else { "history" });
    ensure!(archive_folder(&folder)?, "Recovery folder unavailable");
    for part in v.id.split('/') {
        folder.push(part);
        ensure!(archive_folder(&folder)?, "Recovery folder unavailable");
    }
    if v.trashed {
        let parent = v.path.parent().context("Missing recovery folder")?;
        ensure!(
            parent.parent() == Some(folder.as_path())
                && parent
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with(".tmp"))
                && markdown(&v.path)
                && v.path.file_stem() == folder.file_name()
                && archive_folder(parent)?,
            "Invalid trash entry"
        );
    } else {
        ensure!(
            v.path.parent() == Some(folder.as_path()) && history_file(&v.path),
            "Invalid history entry"
        );
    }
    let m = fs::symlink_metadata(&v.path)?;
    ensure!(
        m.is_file() && !is_link(&m) && m.modified()? == v.modified,
        "Recovery entry changed. Reopen recovery."
    );
    Ok(fs::read_to_string(&v.path)?)
}

pub fn restore(root: &Path, v: &Version, new_id: &str) -> Result<()> {
    let body = read_version(root, v)?;
    save(root, new_id, &body, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::trash;
    #[test]
    fn recovery_restores_a_copy_without_overwriting_existing_notes() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        save(root, "Folder/Name", "first", None)?;
        save(root, "Folder/Name", "second", Some("first"))?;
        trash(root, "Folder/Name", "second")?;
        let all = versions(root)?;
        assert_eq!(all.len(), 2);
        let former = all.iter().find(|v| !v.trashed).unwrap();
        let deleted = all.iter().find(|v| v.trashed).unwrap();
        assert_eq!(read_version(root, former)?, "first");
        assert_eq!(read_version(root, deleted)?, "second");
        restore(root, deleted, "Folder/Name")?;
        assert!(restore(root, former, "Folder/Name").is_err());
        restore(root, former, "Saved")?;
        assert_eq!(fs::read_to_string(root.join("Saved.md"))?, "first");
        assert_eq!(versions(root)?.len(), 2);
        let mut forged = former.clone();
        forged.path = root.join("Saved.md");
        assert!(read_version(root, &forged).is_err());
        Ok(())
    }
}
