use anyhow::{Context, Result, ensure};
use regex::Regex;
use std::collections::BTreeSet;
use std::fs::{self, File, Metadata};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{SystemTime, UNIX_EPOCH};
use tempfile::{Builder, NamedTempFile};

mod images;
mod recovery;
pub use images::{
    import_image, import_image_bytes, read_attachment, save_attachment, scan_attachments,
    validate_attachment,
};
pub use recovery::{Version, read_version, restore, versions};

#[derive(Clone, Debug)]
pub struct Note {
    pub id: String,
    pub body: String,
    pub links: Vec<String>,
    pub tags: Vec<String>,
    pub headings: Vec<(usize, String)>,
}

// The same ID must be safe to restore on Windows, macOS and Linux.
pub fn validate_id(id: &str) -> Result<()> {
    for part in id.split('/') {
        let device = part
            .split('.')
            .next()
            .unwrap_or_default()
            .trim_end()
            .to_ascii_uppercase();
        let reserved = matches!(
            device.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        ) || device
            .strip_prefix("COM")
            .or_else(|| device.strip_prefix("LPT"))
            .is_some_and(|s| {
                matches!(
                    s,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            });
        ensure!(
            !part.is_empty()
                && !part.starts_with('.')
                && !part.ends_with(['.', ' '])
                && !part.contains(['\\', ':', '*', '?', '"', '<', '>', '|'])
                && !part.chars().any(char::is_control)
                && !reserved,
            "Invalid note name “{id}”. Use / between folders and a valid filename."
        );
    }
    Ok(())
}

pub(crate) fn is_link(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Directory junctions and other reparse points can also leave the vault.
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    meta.file_type().is_symlink()
}

fn metadata(path: &Path) -> Result<Option<Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(m) => Ok(Some(m)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("Cannot inspect {}", path.display())),
    }
}

// Create each component separately so an existing link cannot redirect writes.
fn directory(path: &Path) -> Result<()> {
    if metadata(path)?.is_none() {
        match fs::create_dir(path) {
            Ok(()) => (),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => (),
            Err(e) => return Err(e).with_context(|| format!("Cannot create {}", path.display())),
        }
    }
    let m = fs::symlink_metadata(path)?;
    ensure!(
        m.is_dir() && !is_link(&m),
        "Unsafe directory {}",
        path.display()
    );
    Ok(())
}

fn lock(root: &Path) -> Result<File> {
    fs::create_dir_all(root)?;
    let dir = root.join(".notewiz");
    directory(&dir)?;
    let path = dir.join("write.lock");
    if let Some(m) = metadata(&path)? {
        ensure!(m.is_file() && !is_link(&m), "Unsafe vault lock");
    }
    let file = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)?;
    file.lock()?;
    Ok(file)
}

fn note_path(root: &Path, id: &str, create: bool) -> Result<PathBuf> {
    validate_id(id)?;
    let mut path = root.to_path_buf();
    if let Some((parent, _)) = id.rsplit_once('/') {
        for component in parent.split('/') {
            path.push(component);
            if create {
                directory(&path)?;
            } else {
                let m = fs::symlink_metadata(&path)?;
                ensure!(m.is_dir() && !is_link(&m), "Unsafe folder in {id}");
            }
        }
    }
    let name = id.rsplit('/').next().unwrap_or_default();
    let mut note = path.join(format!("{name}.md"));
    // Preserve the original extension, including on case-sensitive drives.
    if metadata(&note)?.is_none() {
        for entry in fs::read_dir(path)? {
            let candidate = entry?.path();
            if candidate.file_stem().and_then(|s| s.to_str()) == Some(name) && markdown(&candidate)
            {
                note = candidate;
                break;
            }
        }
    }
    if let Some(m) = metadata(&note)? {
        ensure!(m.is_file() && !is_link(&m), "Unsafe note path {id}");
        ensure!(!create, "A note named {id} already exists");
    }
    Ok(note)
}

fn markdown(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
}

pub fn scan(root: &Path) -> Result<Vec<Note>> {
    scan_notes(root, false)
}

pub fn scan_for_sync(root: &Path) -> Result<Vec<Note>> {
    // Missing folders and skipped links could otherwise propagate as deletions.
    ensure!(root.is_dir(), "Vault folder unavailable");
    scan_notes(root, true)
}

fn scan_notes(root: &Path, syncing: bool) -> Result<Vec<Note>> {
    let mut notes = Vec::new();
    if metadata(root)?.is_none() {
        ensure!(!syncing, "Vault folder unavailable");
        return Ok(notes);
    }
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for item in fs::read_dir(&dir).with_context(|| format!("Cannot open {}", dir.display()))? {
            let path = item?.path();
            if path
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with('.'))
            {
                continue;
            }
            let meta = fs::symlink_metadata(&path)?;
            if is_link(&meta) {
                ensure!(
                    !syncing,
                    "Sync paused. {} is a link or reparse point. Use a local copy to include it in sync.",
                    path.display()
                );
                continue;
            }
            if meta.is_dir() {
                pending.push(path);
            } else if meta.is_file() && markdown(&path) {
                let relative = path.strip_prefix(root)?.with_extension("");
                let id = relative
                    .to_str()
                    .context("Note name must be UTF-8")?
                    .replace(std::path::MAIN_SEPARATOR, "/");
                validate_id(&id)?;
                let body = fs::read_to_string(&path)
                    .with_context(|| format!("Cannot read {}", path.display()))?;
                notes.push(index(&id, &body));
            }
        }
    }
    notes.sort_by(|a, b| a.id.cmp(&b.id));
    ensure!(
        !notes.windows(2).any(|pair| pair[0].id == pair[1].id),
        "Multiple Markdown files share a note name"
    );
    Ok(notes)
}

fn verify(path: &Path, expected: &str) -> Result<()> {
    let m =
        fs::symlink_metadata(path).context("The note was moved or deleted. Refresh the vault.")?;
    ensure!(m.is_file() && !is_link(&m), "Unsafe note path");
    ensure!(
        fs::read(path)? == expected.as_bytes(),
        "{} changed on disk. Reload before saving.",
        path.display()
    );
    Ok(())
}

fn archive_dir(root: &Path, kind: &str, id: &str) -> Result<PathBuf> {
    let mut dir = root.join(".notewiz").join(kind);
    directory(&dir)?;
    for part in id.split('/') {
        dir.push(part);
        directory(&dir)?;
    }
    Ok(dir)
}

fn backup(root: &Path, id: &str, expected: &str) -> Result<()> {
    let dir = archive_dir(root, "history", id)?;
    let millis = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
    let mut version = Builder::new()
        .prefix(&format!("{millis}-"))
        .suffix(".md")
        .tempfile_in(&dir)?;
    version.write_all(expected.as_bytes())?;
    version.as_file().sync_all()?;
    version.keep()?;
    // Only trim versions named by NoteWiz. Trash is retained until manually removed.
    let mut history: Vec<_> = fs::read_dir(dir)?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|p| recovery::history_file(p))
        .collect();
    history.sort();
    for old in history.iter().rev().skip(30) {
        let _ = fs::remove_file(old);
    }
    Ok(())
}

fn stage(path: &Path, body: &str) -> Result<NamedTempFile> {
    let mut staged = NamedTempFile::new_in(path.parent().context("Missing note directory")?)?;
    staged.write_all(body.as_bytes())?;
    staged.as_file().sync_all()?;
    Ok(staged)
}

pub fn save(root: &Path, id: &str, body: &str, expected: Option<&str>) -> Result<()> {
    validate_id(id)?;
    let _guard = lock(root)?;
    let path = note_path(root, id, expected.is_none())?;
    if let Some(previous) = expected {
        verify(&path, previous)?;
        if previous == body {
            return Ok(());
        }
        let staged = stage(&path, body)?;
        backup(root, id, previous)?;
        verify(&path, previous)?;
        staged.persist(&path)?;
    } else {
        stage(&path, body)?.persist_noclobber(&path)?;
    }
    Ok(())
}

pub fn trash(root: &Path, id: &str, expected: &str) -> Result<()> {
    validate_id(id)?;
    let _guard = lock(root)?;
    let path = note_path(root, id, false)?;
    let dir = archive_dir(root, "trash", id)?;
    let unique = tempfile::tempdir_in(dir)?;
    let dest = unique
        .path()
        .join(path.file_name().context("Missing note name")?);
    verify(&path, expected)?;
    fs::rename(&path, dest)?;
    let _ = unique.keep();
    Ok(())
}

mod changes;
pub use changes::{apply_rename, preview_rename, resolve_conflict};

#[cfg(test)]
fn rename(root: &Path, id: &str, new_id: &str, expected: &str) -> Result<()> {
    let notes = scan(root)?;
    let plan = preview_rename(&notes, id, new_id)?;
    ensure!(
        notes.iter().any(|n| n.id == id && n.body == expected),
        "Stale note"
    );
    apply_rename(root, &plan)
}
mod links;
pub use links::LinkIndex;

static TAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|[\s(>])#([\p{L}\p{M}\p{N}_/-]+)").unwrap());

pub fn index(id: &str, body: &str) -> Note {
    let (tags, headings) = links::metadata_for(body);
    let links: BTreeSet<_> = links::references(body)
        .into_iter()
        .map(|r| r.target)
        .collect();
    Note {
        id: id.to_owned(),
        body: body.to_owned(),
        links: links.into_iter().collect(),
        tags,
        headings,
    }
}

#[cfg(test)]
fn resolve(notes: &[Note], from: &str, target: &str) -> Option<String> {
    LinkIndex::new(notes)
        .resolve(from, target)
        .map(str::to_owned)
}
#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn rejects_paths_that_escape_or_alias_reserved_files() {
        for name in [
            "",
            "/absolute",
            "a//b",
            "a/",
            ".notewiz/trash",
            "a/../b",
            "a/./b",
            "c:/test",
            r"a\..\x",
            "NUL",
            "a/con.txt",
            "a/COM1",
            "LPT²",
            "name.",
            "space ",
            "file:stream",
        ] {
            assert!(validate_id(name).is_err(), "{name:?}");
        }
        validate_id("Journal/Åre 2026.12.28").unwrap();
    }

    #[test]
    fn sync_needs_an_available_vault_and_excludes_private_history() -> Result<()> {
        let d = tempdir()?;
        let root = d.path().join("vault");
        assert!(scan_for_sync(&root).is_err());
        save(&root, "Note", "old", None)?;
        save(&root, "Note", "new", Some("old"))?;
        let notes = scan_for_sync(&root)?;
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].body, "new");
        Ok(())
    }

    #[test]
    fn stale_writers_cannot_clobber_an_edit_or_delete_a_note() -> Result<()> {
        let d = tempdir()?;
        let root = d.path().join("vault");
        save(&root, "Work/A", "first", None)?;
        assert!(save(&root, "Work/A", "second", None).is_err());
        fs::write(root.join("Work/A.md"), "edited externally")?;
        assert!(save(&root, "Work/A", "second", Some("first")).is_err());
        assert!(rename(&root, "Work/A", "Moved", "first").is_err());
        assert!(trash(&root, "Work/A", "first").is_err());
        assert_eq!(scan(&root)?[0].body, "edited externally");
        Ok(())
    }

    #[test]
    fn history_and_trash_are_recoverable_and_excluded_from_scan() -> Result<()> {
        let d = tempdir()?;
        let root = d.path();
        fs::write(root.join("Original.MD"), "old")?;
        save(root, "Original", "new", Some("old"))?;
        let previous = fs::read_dir(root.join(".notewiz/history/Original"))?
            .next()
            .unwrap()?
            .path();
        assert_eq!(fs::read_to_string(previous)?, "old");
        rename(root, "Original", "Folder/Copy", "new")?;
        save(root, "Other", "occupied", None)?;
        assert!(rename(root, "Folder/Copy", "Other", "new").is_err());
        trash(root, "Folder/Copy", "new")?;
        let entry = fs::read_dir(root.join(".notewiz/trash/Folder/Copy"))?
            .next()
            .unwrap()?
            .path();
        assert_eq!(fs::read_to_string(entry.join("Copy.md"))?, "new");
        let all = scan(root)?;
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].body, "occupied");
        Ok(())
    }

    #[test]
    fn indexes_links_tags_and_headings_and_ignores_code() {
        let note = index(
            "Home",
            "# My title\n[[Project.md#Plan|Roadmap]] #café #work/now #123\n`#skip`\n~~~rust\n# skip\n[[hidden]]\n~~~  \n## Plan\n[[Project]]",
        );
        assert_eq!(note.links, ["Project"]);
        assert_eq!(note.tags, ["café", "work/now"]);
        assert_eq!(
            note.headings,
            [(1, "My title".to_owned()), (2, "Plan".to_owned())]
        );
    }

    #[test]
    fn resolves_siblings_and_explicit_targets_and_avoids_ambiguous_names() {
        let notes = [
            index("A/Idea", ""),
            index("B/Idea", ""),
            index("B/Plan", ""),
        ];
        assert_eq!(resolve(&notes, "A/Home", "idea").as_deref(), Some("A/Idea"));
        assert_eq!(
            resolve(&notes, "A/Home", "[[B/Idea|Alias]]").as_deref(),
            Some("B/Idea")
        );
        assert_eq!(
            resolve(&notes, "A/Home", "../B/Plan").as_deref(),
            Some("B/Plan")
        );
        assert_eq!(resolve(&notes, "Home", "Idea"), None);
    }

    #[cfg(unix)]
    #[test]
    fn skip_linked_files_and_reject_writes_through_links() -> Result<()> {
        use std::os::unix::fs::symlink;
        let outside = tempdir()?;
        let d = tempdir()?;
        let root = d.path();
        let other = outside.path().join("Other.md");
        fs::write(&other, "external")?;
        symlink(outside.path(), root.join("Folder"))?;
        assert!(scan_for_sync(root).is_err());
        fs::remove_file(root.join("Folder"))?;
        symlink(&other, root.join("Linked.md"))?;
        assert!(scan_for_sync(root).is_err());
        symlink(outside.path(), root.join("Folder"))?;
        assert!(scan(root)?.is_empty());
        assert!(save(root, "Folder/Other", "changed", Some("external")).is_err());
        assert!(save(root, "Linked", "changed", Some("external")).is_err());
        assert_eq!(fs::read_to_string(other)?, "external");
        Ok(())
    }
}
