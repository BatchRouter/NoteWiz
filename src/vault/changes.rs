use super::links::{self, Names};
use super::{Note, archive_dir, backup, lock, note_path, stage, validate_id, verify};
use anyhow::{Context, Result, ensure};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempPath;

#[derive(Clone, Debug)]
struct Edit {
    id: String,
    original: String,
    replacement: String,
}

#[derive(Clone, Debug)]
pub struct RenamePlan {
    pub affected: Vec<String>,
    pub count: usize,
    source: Edit,
    dest: String,
    backlinks: Vec<Edit>,
}

fn relative(from: &str, to: &str) -> String {
    let source: Vec<_> = from
        .rsplit_once('/')
        .map(|(folder, _)| folder.split('/').collect())
        .unwrap_or_default();
    let dest: Vec<_> = to.split('/').collect();
    let same = source
        .iter()
        .zip(dest.iter().take(dest.len() - 1))
        .take_while(|(a, b)| a == b)
        .count();
    format!(
        "{}{}",
        "../".repeat(source.len() - same),
        dest[same..].join("/")
    )
}

fn replacement(names: &Names, from: &str, to: &str, raw: &str, md: bool) -> Result<String> {
    ensure!(
        !to.contains(['#', '[', ']']),
        "This note name cannot be represented safely in existing links"
    );
    let path = if raw.starts_with('/') {
        format!("/{to}")
    } else if md || raw.starts_with("./") || raw.starts_with("../") {
        relative(from, to)
    } else if names.resolve(from, to) == Some(to) {
        to.to_owned()
    } else {
        format!("/{to}")
    };
    let mut result = if md && (raw.contains("%20") || !raw.contains(' ')) {
        ensure!(
            !path.contains(['(', ')', '?', '%']),
            "The new name needs a Markdown escape. Choose a simpler name."
        );
        path.replace(' ', "%20")
    } else {
        path
    };
    if raw
        .get(raw.len().saturating_sub(3)..)
        .is_some_and(|ext| ext.eq_ignore_ascii_case(".md"))
    {
        result.push_str(&raw[raw.len() - 3..]);
    }
    Ok(result)
}

pub fn preview_rename(notes: &[Note], id: &str, new_id: &str) -> Result<RenamePlan> {
    validate_id(id)?;
    validate_id(new_id)?;
    ensure!(!id.eq_ignore_ascii_case(new_id), "Choose a different name");
    let folded = new_id.to_lowercase();
    ensure!(
        !notes.iter().any(|n| n.id.to_lowercase() == folded),
        "A note named {new_id} already exists"
    );
    let old = Names::from_ids(notes.iter().map(|n| n.id.as_str()));
    let new = Names::from_ids(
        notes
            .iter()
            .map(|n| if n.id == id { new_id } else { n.id.as_str() }),
    );
    let mut source = None;
    let mut affected = vec![];
    let mut backlinks = vec![];
    let mut count = 0;
    for n in notes {
        let moving = n.id == id;
        let from = if moving { new_id } else { &n.id };
        // Most notes are unrelated. Only parse offsets if an edge must change.
        let needs_edit = |target: &str| -> Option<&str> {
            let before = old.resolve(&n.id, target)?;
            let wanted = if before == id { new_id } else { before };
            (new.resolve(from, target) != Some(wanted)).then_some(wanted)
        };
        let mut body = std::borrow::Cow::Borrowed(n.body.as_str());
        let initial = count;
        if n.links.iter().any(|target| needs_edit(target).is_some()) {
            for link in links::references(&n.body).into_iter().rev() {
                let Some(to) = needs_edit(&link.target) else {
                    continue;
                };
                let raw = &n.body[link.span.clone()];
                let new_target = replacement(&new, from, to, raw, link.markdown)?;
                body.to_mut().replace_range(link.span, &new_target);
                count += 1;
            }
        }
        if count > initial {
            affected.push(n.id.clone());
        }
        if moving || initial != count {
            let edit = Edit {
                id: n.id.clone(),
                original: n.body.clone(),
                replacement: body.into_owned(),
            };
            if moving {
                source = Some(edit);
            } else {
                backlinks.push(edit);
            }
        }
    }
    Ok(RenamePlan {
        source: source.context("The note was moved or deleted. Reload before renaming.")?,
        dest: new_id.to_owned(),
        count,
        affected,
        backlinks,
    })
}

struct Prepared<'a> {
    edit: &'a Edit,
    path: PathBuf,
    staged: TempPath,
}

fn prepare<'a>(root: &Path, edit: &'a Edit) -> Result<Prepared<'a>> {
    let path = note_path(root, &edit.id, false)?;
    verify(&path, &edit.original)?;
    // Close staged files eagerly so a heavily linked note can move even on
    // systems with a low limit on open file descriptors.
    let staged = stage(&path, &edit.replacement)?.into_temp_path();
    backup(root, &edit.id, &edit.original)?;
    Ok(Prepared { edit, path, staged })
}

fn undo(path: &Path, edit: &Edit) -> Result<()> {
    verify(path, &edit.replacement)?;
    stage(path, &edit.original)?.persist(path)?;
    Ok(())
}

// Every write is staged and backed up before publication. Verify again on
// rollback so an outside editor's changes survive a failed transaction.
pub fn apply_rename(root: &Path, plan: &RenamePlan) -> Result<()> {
    let _guard = lock(root)?;
    let src = note_path(root, &plan.source.id, false)?;
    verify(&src, &plan.source.original)?;
    let dest = note_path(root, &plan.dest, true)?;
    let staged = stage(&dest, &plan.source.replacement)?;
    let prepared = plan
        .backlinks
        .iter()
        .map(|e| prepare(root, e))
        .collect::<Result<Vec<_>>>()?;
    backup(root, &plan.source.id, &plan.source.original)?;
    verify(&src, &plan.source.original)?;
    staged.persist_noclobber(&dest)?;
    let mut published = Vec::new();
    let action = (|| -> Result<()> {
        for p in prepared {
            verify(&p.path, &p.edit.original)?;
            p.staged.persist(&p.path)?;
            published.push((p.path, p.edit));
        }
        verify(&src, &plan.source.original)?;
        fs::remove_file(src)?;
        Ok(())
    })();
    if let Err(failure) = action {
        let mut failed = vec![];
        for (path, edit) in published.into_iter().rev() {
            if undo(&path, edit).is_err() {
                failed.push(path);
            }
        }
        if verify(&dest, &plan.source.replacement).is_err() || fs::remove_file(&dest).is_err() {
            failed.push(dest);
        }
        ensure!(
            failed.is_empty(),
            "Rename failed ({failure}). Review files changed during rollback: {failed:?}. Originals are in .notewiz/history."
        );
        return Err(failure);
    }
    Ok(())
}

pub fn resolve_conflict(root: &Path, original: &Note, copy: &Note, merged: &str) -> Result<()> {
    ensure!(
        original.id.to_lowercase() != copy.id.to_lowercase(),
        "Select two distinct notes"
    );
    let _guard = lock(root)?;
    let src = note_path(root, &original.id, false)?;
    let other = note_path(root, &copy.id, false)?;
    verify(&src, &original.body)?;
    verify(&other, &copy.body)?;
    let folder = tempfile::tempdir_in(archive_dir(root, "trash", &copy.id)?)?;
    let dest = folder
        .path()
        .join(other.file_name().context("Missing filename")?);
    let edit = Edit {
        id: original.id.clone(),
        original: original.body.clone(),
        replacement: merged.to_owned(),
    };
    let modified = original.body != merged;
    if modified {
        let prepared = prepare(root, &edit)?;
        verify(&other, &copy.body)?;
        verify(&src, &original.body)?;
        prepared.staged.persist(&src)?;
    }
    let cleanup = (|| -> Result<()> {
        verify(&src, merged)?;
        verify(&other, &copy.body)?;
        fs::rename(&other, dest)?;
        let _ = folder.keep();
        Ok(())
    })();
    if let Err(e) = cleanup {
        if modified {
            undo(&src,&edit).context("Conflict cleanup failed and the original changed. Review .notewiz/history before retrying.")?;
        }
        return Err(e);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::{save, scan, versions};

    #[test]
    fn moves_update_aliases_anchors_relative_paths_and_skip_code() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        save(root, "Project/Plan", "[[./Peer]] [[Plan#Top]]", None)?;
        save(
            root,
            "Project/Peer",
            "[[ Plan.MD#Top | Alias ]] and [here](Plan.md#Top)\r\n",
            None,
        )?;
        save(
            root,
            "Home",
            "[[Project/Plan]] `[[Project/Plan]]`\n~~~\n[[Project/Plan]]\n~~~\n\\[[Project/Plan]]",
            None,
        )?;
        let notes = scan(root)?;
        let plan = preview_rename(&notes, "Project/Plan", "Archive/New Plan")?;
        assert_eq!(plan.count, 5);
        assert_eq!(plan.affected.len(), 3);
        apply_rename(root, &plan)?;
        assert_eq!(
            fs::read_to_string(root.join("Archive/New Plan.md"))?,
            "[[../Project/Peer]] [[Archive/New Plan#Top]]"
        );
        assert_eq!(
            fs::read_to_string(root.join("Project/Peer.md"))?,
            "[[ Archive/New Plan.MD#Top | Alias ]] and [here](../Archive/New%20Plan.md#Top)\r\n"
        );
        assert_eq!(
            fs::read_to_string(root.join("Home.md"))?,
            "[[Archive/New Plan]] `[[Project/Plan]]`\n~~~\n[[Project/Plan]]\n~~~\n\\[[Project/Plan]]"
        );
        assert!(!root.join("Project/Plan.md").exists());
        assert_eq!(versions(root)?.len(), 3);
        Ok(())
    }

    #[test]
    fn stale_preview_cannot_overwrite_a_backlink_or_an_existing_target() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        save(root, "Old", "content", None)?;
        save(root, "Other", "[[Old]]", None)?;
        let plan = preview_rename(&scan(root)?, "Old", "New")?;
        fs::write(root.join("Other.md"), "external")?;
        assert!(apply_rename(root, &plan).is_err());
        assert!(!root.join("New.md").exists());
        assert_eq!(fs::read_to_string(root.join("Old.md"))?, "content");
        assert_eq!(fs::read_to_string(root.join("Other.md"))?, "external");
        save(root, "New", "occupied", None)?;
        assert!(apply_rename(root, &plan).is_err());
        assert_eq!(fs::read_to_string(root.join("New.md"))?, "occupied");
        Ok(())
    }

    #[test]
    fn keep_both_originals_recoverable_after_a_merge() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        save(root, "Local", "draft", None)?;
        save(root, "Conflicts/Cloud", "remote", None)?;
        let notes = scan(root)?;
        let remote = &notes[0];
        let local = &notes[1];
        fs::write(root.join("Conflicts/Cloud.md"), "updated")?;
        assert!(resolve_conflict(root, local, remote, "merge").is_err());
        assert_eq!(fs::read_to_string(root.join("Local.md"))?, "draft");
        fs::write(root.join("Conflicts/Cloud.md"), "remote")?;
        resolve_conflict(root, local, remote, "merge")?;
        assert_eq!(fs::read_to_string(root.join("Local.md"))?, "merge");
        assert_eq!(scan(root)?.len(), 1);
        assert_eq!(versions(root)?.len(), 2);
        Ok(())
    }
}
