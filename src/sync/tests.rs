use super::engine::{Remote, synchronize};
use super::*;
use crate::vault;
use anyhow::{Context, ensure};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

const P: Provider = Provider::Google;

#[derive(Default)]
struct Memory {
    root: RefCell<Option<String>>,
    objects: RefCell<BTreeMap<String, String>>,
    key: RefCell<Option<String>>,
    version: Cell<u64>,
    gets: Cell<usize>,
    puts: Cell<usize>,
    stale: Cell<bool>,
    revoked: Cell<bool>,
    edit_on_fetch: RefCell<Option<std::path::PathBuf>>,
}
impl Remote for Memory {
    fn account(&self) -> Result<String> {
        Ok(if self.revoked.get() { "other" } else { "owner" }.into())
    }
    fn download(&self) -> Result<(Option<String>, String)> {
        Ok((self.root.borrow().clone(), self.version.get().to_string()))
    }
    fn upload(&self, payload: &str, rev: &str) -> Result<()> {
        ensure!(
            !self.stale.get() && self.version.get().to_string() == rev,
            "Concurrent write"
        );
        self.root.replace(Some(payload.into()));
        self.version.set(self.version.get() + 1);
        Ok(())
    }
    fn get_object(&self, id: &str) -> Result<String> {
        self.gets.set(self.gets.get() + 1);
        if let Some(path) = self.edit_on_fetch.take() {
            std::fs::write(path, "edit while downloading")?;
        }
        self.objects
            .borrow()
            .get(id)
            .cloned()
            .context("Missing block")
    }
    fn put_object(&self, id: &str, payload: &str) -> Result<()> {
        ensure!(
            payload.len() <= 800 * 1024 && digest(payload) == id,
            "Incorrect encrypted object"
        );
        self.puts.set(self.puts.get() + 1);
        self.objects.borrow_mut().insert(id.into(), payload.into());
        Ok(())
    }
    fn remember(&self, _: &str, key: &str) -> Result<()> {
        self.key.replace(Some(key.to_owned()));
        Ok(())
    }
    fn key(&self, _: &str) -> Result<String> {
        self.key.borrow().clone().context("Missing key")
    }
}
impl Memory {
    fn create(&self, root: &Path, key: &str) -> Result<(String, bool)> {
        synchronize(root, P, self, Some((key, Setup::New)), Mode::Manual, |_| {})
    }
    fn link(&self, root: &Path, key: &str) -> Result<(String, bool)> {
        synchronize(
            root,
            P,
            self,
            Some((key, Setup::Existing)),
            Mode::Manual,
            |_| {},
        )
    }
    fn auto(&self, root: &Path) -> Result<(String, bool)> {
        synchronize(root, P, self, None, Mode::Automatic, |_| {})
    }
}

#[test]
fn restore_cannot_create_a_vault_and_creation_cannot_replace_one() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let remote = Memory::default();
    let key = generate_key();
    vault::save(root, "Personal", "private", None)?;
    assert!(remote.link(root, &key).is_err());
    assert_eq!(remote.puts.get(), 0);
    assert!(remote.key.borrow().is_none());
    assert!(remote.root.borrow().is_none());
    remote.create(root, &key)?;
    vault::save(root, "Personal", "edited", Some("private"))?;
    assert!(remote.create(root, &key).is_err());
    assert_eq!(remote.version.get(), 1);
    assert_eq!(remote.puts.get(), 1);
    Ok(())
}

fn set_history_time(root: &Path, time: std::time::SystemTime) -> Result<()> {
    let path = root.join(".notewiz").join(format!("{P:?}.json"));
    std::fs::File::options()
        .write(true)
        .open(path)?
        .set_modified(time)?;
    Ok(())
}

// Simulate a previous sync well before a deliberate delete on any filesystem.
fn earlier_sync(root: &Path) -> Result<()> {
    let when = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
    set_history_time(root, when)
}

#[test]
fn empty_scan_requires_trash_evidence_before_automatic_deletion() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let remote = Memory::default();
    let key = generate_key();
    vault::save(root, "A", "first", None)?;
    vault::save(root, "B", "second", None)?;
    remote.create(root, &key)?;
    earlier_sync(root)?;
    vault::trash(root, "A", "first")?;
    std::fs::remove_file(root.join("B.md"))?;
    assert!(remote.auto(root).unwrap_err().to_string().contains("empty"));
    assert_eq!(remote.version.get(), 1);
    let restore = tempfile::tempdir()?;
    remote.link(restore.path(), &key)?;
    assert_eq!(vault::scan(restore.path())?.len(), 2);
    vault::save(root, "B", "edited before deletion", None)?;
    vault::trash(root, "B", "edited before deletion")?;
    remote.auto(root)?;
    remote.auto(restore.path())?;
    assert!(vault::scan(restore.path())?.is_empty());
    Ok(())
}

#[test]
fn interrupted_first_restore_stays_bound_and_retries_missing_files() -> Result<()> {
    let (a, b) = (tempfile::tempdir()?, tempfile::tempdir()?);
    let (a, b) = (a.path(), b.path());
    let remote = Memory::default();
    let key = generate_key();
    vault::save(a, "A", "first", None)?;
    vault::save(a, "B", "second", None)?;
    vault::save(a, "C", "last", None)?;
    remote.create(a, &key)?;
    remote.edit_on_fetch.replace(Some(b.join("B.md")));
    assert!(remote.link(b, &key).is_err());
    assert_eq!(std::fs::read_to_string(b.join("A.md"))?, "first");
    assert!(!b.join("C.md").exists());
    remote.revoked.set(true);
    assert!(remote.link(b, &key).is_err());
    assert_eq!(remote.version.get(), 1);
    remote.revoked.set(false);
    remote.link(b, &key)?;
    assert_eq!(std::fs::read_to_string(b.join("C.md"))?, "last");
    assert_eq!(
        std::fs::read_to_string(b.join("B.md"))?,
        "edit while downloading"
    );
    assert!(vault::scan(b)?.iter().any(|n| n.body == "second"));
    Ok(())
}

#[test]
fn file_folder_collisions_are_rejected_before_publication() -> Result<()> {
    let (a, b) = (tempfile::tempdir()?, tempfile::tempdir()?);
    let remote = Memory::default();
    let key = generate_key();
    vault::save(a.path(), "Plan", "first", None)?;
    vault::save(b.path(), "plan.MD/Child", "second", None)?;
    remote.create(a.path(), &key)?;
    assert!(remote.link(b.path(), &key).is_err());
    assert_eq!(remote.version.get(), 1);
    assert_eq!(remote.puts.get(), 1);
    assert_eq!(remote.gets.get(), 0);
    assert_eq!(vault::scan(b.path())?.len(), 1);
    Ok(())
}

#[test]
fn encrypted_two_device_merge_and_review() -> Result<()> {
    let (a, b) = (tempfile::tempdir()?, tempfile::tempdir()?);
    let (a, b) = (a.path(), b.path());
    let remote = Memory::default();
    let key = generate_key();
    let id = "Folder/Private diary";
    vault::save(a, id, "private contents", None)?;
    assert!(remote.auto(a).is_err());
    assert!(remote.create(a, "incomplete").is_err());
    assert_eq!(remote.puts.get(), 0);
    assert!(!remote.create(a, &key)?.1);
    let root = remote.root.borrow().clone().unwrap();
    assert!(!root.contains(id) && !root.contains(&key) && !root.contains("private contents"));
    assert!(
        remote
            .objects
            .borrow()
            .values()
            .all(|s| !s.contains("private contents"))
    );
    assert!(remote.link(b, &generate_key()).is_err());
    assert_eq!(remote.key.borrow().as_ref(), Some(&key));
    assert!(vault::scan(b)?.is_empty());
    assert!(remote.link(b, &key)?.1);
    vault::save(a, id, "local", Some("private contents"))?;
    vault::save(b, id, "other", Some("private contents"))?;
    remote.auto(b)?;
    assert!(remote.auto(a)?.0.contains("1 cloud"));
    remote.auto(b)?;
    for dir in [a, b] {
        let notes = vault::scan(dir)?;
        assert_eq!(notes.len(), 2);
        assert_eq!(notes[0].body, "other");
        assert_eq!(notes[1].body, "local");
        assert_eq!(
            original_for_conflict(dir, &notes[0].id).as_deref(),
            Some(id)
        );
    }
    earlier_sync(a)?;
    vault::trash(a, id, "local")?;
    remote.auto(a)?;
    remote.auto(b)?;
    assert!(!b.join("Folder/Private diary.md").exists());
    remote.revoked.set(true);
    assert!(remote.auto(a).is_err());
    remote.revoked.set(false);
    remote.root.replace(None);
    assert!(remote.auto(a).is_err());
    Ok(())
}

#[test]
fn only_changed_files_move_including_images_and_large_notes() -> Result<()> {
    let (a, b) = (tempfile::tempdir()?, tempfile::tempdir()?);
    let (a, b) = (a.path(), b.path());
    let remote = Memory::default();
    let key = generate_key();
    let text = "a".repeat(4 * 1024 * 1024 + 1);
    vault::save(a, "Long", &text, None)?;
    vault::save(a, "Short", "hello", None)?;
    let mut image = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgba8(2, 2).write_to(&mut image, image::ImageFormat::Png)?;
    let id = vault::import_image_bytes(a, image.get_ref())?;
    remote.create(a, &key)?;
    assert_eq!(remote.puts.get(), 11);
    remote.link(b, &key)?;
    assert_eq!(remote.gets.get(), 11);
    assert_eq!(vault::read_attachment(b, &id)?, *image.get_ref());
    assert_eq!(std::fs::read_to_string(b.join("Long.md"))?, text);
    assert!(!remote.auto(b)?.1);
    assert_eq!(remote.version.get(), 1);
    vault::save(a, "Short", "changed", Some("hello"))?;
    assert!(!remote.auto(a)?.1);
    assert!(remote.auto(b)?.1);
    assert_eq!(remote.puts.get(), 12);
    assert_eq!(remote.gets.get(), 12);
    assert_eq!(std::fs::read_to_string(b.join("Short.md"))?, "changed");
    Ok(())
}

#[test]
fn stale_manifest_and_corrupt_blocks_leave_local_notes_untouched() -> Result<()> {
    let (a, b) = (tempfile::tempdir()?, tempfile::tempdir()?);
    let (a, b) = (a.path(), b.path());
    let remote = Memory::default();
    let key = generate_key();
    vault::save(a, "Home", "hello", None)?;
    remote.stale.set(true);
    assert!(remote.create(a, &key).is_err());
    assert!(!a.join(".notewiz/Google.json").exists());
    assert!(remote.root.borrow().is_none());
    remote.stale.set(false);
    remote.create(a, &key)?;
    let root = remote.root.borrow().clone().unwrap();
    let mut json: serde_json::Value = serde_json::from_str(&root)?;
    json["sealed"] =
        serde_json::json!("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA");
    remote.root.replace(Some(json.to_string()));
    assert!(remote.link(b, &key).is_err());
    remote.root.replace(Some(root));
    let saved = remote.objects.borrow().clone();
    for payload in remote.objects.borrow_mut().values_mut() {
        payload.push('A');
    }
    assert!(remote.link(b, &key).is_err());
    assert!(vault::scan(b)?.is_empty());
    assert!(!b.join(".notewiz/Google.json").exists());
    remote.objects.replace(saved);
    remote.link(b, &key)?;
    assert_eq!(std::fs::read_to_string(b.join("Home.md"))?, "hello");
    Ok(())
}

#[test]
fn plaintext_migration_is_explicit_and_never_downgrades() -> Result<()> {
    let folder = tempfile::tempdir()?;
    let root = folder.path();
    let remote = Memory::default();
    let payload = r#"{"version":1,"vault":"old","notes":{"Existing":"legacy secret"}}"#;
    remote.root.replace(Some(payload.into()));
    assert!(synchronize(root, P, &remote, None, Mode::Manual, |_| {}).is_err());
    assert!(vault::scan(root)?.is_empty());
    let key = generate_key();
    assert!(remote.link(root, &key).is_err());
    assert_eq!(remote.root.borrow().as_deref(), Some(payload));
    remote.create(root, &key)?;
    assert_eq!(
        std::fs::read_to_string(root.join("Existing.md"))?,
        "legacy secret"
    );
    assert!(
        !remote
            .root
            .borrow()
            .as_ref()
            .unwrap()
            .contains("legacy secret")
    );
    remote.root.replace(Some(payload.into()));
    assert!(remote.create(root, &key).is_err());
    Ok(())
}

#[test]
fn edit_beats_concurrent_delete_and_unsafe_legacy_names_are_rejected() -> Result<()> {
    let folder = tempfile::tempdir()?;
    let root = folder.path();
    let remote = Memory::default();
    let key = generate_key();
    for name in [
        "../escape",
        "a/../../escape",
        ".notewiz/config",
        "C:/escape",
    ] {
        remote.root.replace(Some(
            serde_json::json!({"version":1,"vault":"v","notes":{name:"data"}}).to_string(),
        ));
        assert!(remote.create(root, &key).is_err());
    }
    assert!(vault::scan(root)?.is_empty());
    remote.root.replace(None);
    let second = tempfile::tempdir()?;
    vault::save(root, "A", "old", None)?;
    remote.create(root, &key)?;
    remote.link(second.path(), &key)?;
    earlier_sync(root)?;
    vault::trash(root, "A", "old")?;
    vault::save(second.path(), "A", "edited", Some("old"))?;
    remote.auto(root)?;
    remote.auto(second.path())?;
    remote.auto(root)?;
    assert_eq!(std::fs::read_to_string(root.join("A.md"))?, "edited");
    Ok(())
}

#[test]
fn edits_during_download_and_rolled_back_snapshots_cannot_replace_newer_notes() -> Result<()> {
    let (a, b) = (tempfile::tempdir()?, tempfile::tempdir()?);
    let (a, b) = (a.path(), b.path());
    let remote = Memory::default();
    let key = generate_key();
    vault::save(a, "Home", "before", None)?;
    remote.create(a, &key)?;
    remote.link(b, &key)?;
    let older = remote.root.borrow().clone();
    vault::save(a, "Home", "new cloud edit", Some("before"))?;
    remote.auto(a)?;
    remote.edit_on_fetch.replace(Some(b.join("Home.md")));
    assert!(remote.auto(b).is_err());
    assert_eq!(
        std::fs::read_to_string(b.join("Home.md"))?,
        "edit while downloading"
    );
    remote.auto(b)?;
    let notes = vault::scan(b)?;
    assert_eq!(notes.len(), 2);
    assert_eq!(notes[0].body, "new cloud edit");
    assert_eq!(notes[1].body, "edit while downloading");
    remote.root.replace(older);
    assert!(remote.auto(b).is_err());
    assert_eq!(vault::scan(b)?.len(), 2);
    Ok(())
}

fn paused(result: Result<(String, bool)>) -> Result<RemovalReview> {
    result
        .expect_err("an ordinary sync must never approve removals")
        .downcast::<RemovalReview>()
}

#[test]
fn a_successful_unchanged_sync_retires_old_trash_evidence() -> Result<()> {
    let scratch = tempfile::tempdir()?;
    let root = scratch.path();
    let cloud = Memory::default();
    vault::save(root, "Team/Plan", "first", None)?;
    cloud.create(root, &generate_key())?;
    vault::trash(root, "Team/Plan", "first")?;
    let trashed = vault::versions(root)?
        .into_iter()
        .find(|v| v.trashed)
        .unwrap();
    vault::restore(root, &trashed, "Team/Plan")?;

    let deleted = std::fs::metadata(trashed.path.parent().unwrap())?.modified()?;
    earlier_sync(root)?;
    cloud.auto(root)?;
    assert_eq!(cloud.version.get(), 1);
    let history = root.join(".notewiz").join(format!("{P:?}.json"));
    assert!(std::fs::metadata(&history)?.modified()? >= deleted);

    // Reproduce a filesystem where the restore and sync share one tick
    // with the deletion. The prior Trash entry must not grant permission.
    set_history_time(root, deleted)?;
    assert_eq!(std::fs::metadata(history)?.modified()?, deleted);
    let manifest = cloud.root.borrow().clone();
    std::fs::rename(root.join("Team"), root.join(".detached"))?;
    let review = paused(cloud.auto(root))?;
    assert_eq!(review.notes, ["Team/Plan"]);
    assert_eq!(review.unexplained, 1);
    assert_eq!(cloud.version.get(), 1);
    assert_eq!(*cloud.root.borrow(), manifest);
    Ok(())
}

#[test]
fn partial_or_empty_scans_pause_every_entry_point_without_publishing() -> Result<()> {
    for partial in [true, false] {
        let scratch = tempfile::tempdir()?;
        let root = scratch.path();
        let cloud = Memory::default();
        let key = generate_key();
        vault::save(root, "Team/Plan", "secret", None)?;
        vault::save(root, "Team/Ideas", "cloud", None)?;
        vault::save(root, "Remaining", "kept", None)?;
        cloud.create(root, &key)?;
        let history = root.join(".notewiz").join(format!("{P:?}.json"));
        let baseline = std::fs::read(&history)?;
        let original = cloud.root.borrow().clone();
        let writes = cloud.puts.get();
        std::fs::rename(root.join("Team"), scratch.path().join(".offline"))?;
        if !partial {
            std::fs::remove_file(root.join("Remaining.md"))?;
        }
        let auto = paused(cloud.auto(root))?;
        let saved = paused(synchronize(root, P, &cloud, None, Mode::Manual, |_| {}))?;
        let unlock = paused(cloud.link(root, &key))?;
        assert_eq!(auto, saved);
        assert_eq!(auto, unlock);
        let mut expected = vec!["Team/Ideas", "Team/Plan"];
        if !partial {
            expected.insert(0, "Remaining");
        }
        assert_eq!(auto.unexplained, expected.len());
        assert_eq!(auto.notes, expected);
        assert_eq!(cloud.root.borrow().as_ref(), original.as_ref());
        assert_eq!(cloud.version.get(), 1);
        assert_eq!(cloud.puts.get(), writes);
        assert_eq!(cloud.gets.get(), 0);
        assert_eq!(std::fs::read(&history)?, baseline);
        assert!(!format!("{auto:?}").contains("Team/Plan"));
        let restored = tempfile::tempdir()?;
        assert!(cloud.link(restored.path(), &key)?.1);
        assert_eq!(vault::scan(restored.path())?.len(), 3);
        // Reconnecting a mount and retrying clears the warning without a delete.
        std::fs::rename(root.join(".offline"), root.join("Team"))?;
        if !partial {
            vault::save(root, "Remaining", "kept", None)?;
        }
        assert!(!cloud.auto(root)?.1);
        assert_eq!(cloud.version.get(), 1);
    }
    Ok(())
}

#[test]
fn approval_is_scoped_to_the_snapshot_and_exact_deletion_list() -> Result<()> {
    let source = tempfile::tempdir()?;
    let root = source.path();
    let cloud = Memory::default();
    let key = generate_key();
    for note in ["A", "B", "C", "D"] {
        vault::save(root, note, note, None)?;
    }
    cloud.create(root, &key)?;
    let backup = tempfile::tempdir()?;
    cloud.link(backup.path(), &key)?;
    earlier_sync(root)?;
    vault::trash(root, "A", "A")?;
    std::fs::remove_file(root.join("B.md"))?;
    let review = paused(cloud.auto(root))?;
    assert_eq!(review.notes, ["A", "B"]);
    assert_eq!(review.unexplained, 1);
    let approve =
        |plan: &RemovalReview| synchronize(root, P, &cloud, None, Mode::Approved(plan), |_| {});
    std::fs::remove_file(root.join("C.md"))?;
    let expanded = paused(approve(&review))?;
    assert_eq!(expanded.notes, ["A", "B", "C"]);
    assert_eq!(cloud.version.get(), 1);
    // A replacement local file invalidates an otherwise identical deletion set.
    vault::save(root, "D", "changed", Some("D"))?;
    let edited = paused(approve(&expanded))?;
    assert_ne!(edited, expanded);
    assert_eq!(cloud.puts.get(), 4);
    // Another device uploads a new revision. Approval expires, even if the
    // displayed missing filenames are identical.
    vault::save(backup.path(), "New", "new", None)?;
    cloud.auto(backup.path())?;
    let current = paused(approve(&edited))?;
    assert_ne!(current, edited);
    assert_eq!(cloud.version.get(), 2);
    approve(&current)?;
    assert_eq!(cloud.version.get(), 3);
    assert_eq!(std::fs::read_to_string(root.join("New.md"))?, "new");
    cloud.auto(backup.path())?;
    assert_eq!(
        std::fs::read_to_string(backup.path().join("D.md"))?,
        "changed"
    );
    assert_eq!(vault::scan(backup.path())?.len(), 2);
    assert!(approve(&current).is_err());
    assert_eq!(cloud.version.get(), 3);
    Ok(())
}

#[test]
fn confirmation_never_survives_a_restored_note_or_different_host() -> Result<()> {
    let root = tempfile::tempdir()?;
    let cloud = Memory::default();
    let key = generate_key();
    vault::save(root.path(), "A", "original", None)?;
    cloud.create(root.path(), &key)?;
    std::fs::remove_file(root.path().join("A.md"))?;
    let review = paused(cloud.auto(root.path()))?;
    cloud.revoked.set(true);
    assert!(
        synchronize(
            root.path(),
            P,
            &cloud,
            None,
            Mode::Approved(&review),
            |_| {}
        )
        .is_err()
    );
    cloud.revoked.set(false);
    vault::save(root.path(), "A", "original", None)?;
    assert!(
        synchronize(
            root.path(),
            P,
            &cloud,
            None,
            Mode::Approved(&review),
            |_| {}
        )
        .is_err()
    );
    assert_eq!(cloud.version.get(), 1);
    assert!(!cloud.auto(root.path())?.1);
    Ok(())
}

#[test]
fn local_restoration_while_downloading_stops_manifest_publication() -> Result<()> {
    let (a, b) = (tempfile::tempdir()?, tempfile::tempdir()?);
    let (a, b) = (a.path(), b.path());
    let cloud = Memory::default();
    let key = generate_key();
    vault::save(a, "A", "baseline", None)?;
    cloud.create(a, &key)?;
    cloud.link(b, &key)?;
    std::fs::remove_file(a.join("A.md"))?;
    vault::save(b, "New", "new", None)?;
    cloud.auto(b)?;
    let review = paused(cloud.auto(a))?;
    cloud.edit_on_fetch.replace(Some(a.join("A.md")));
    assert!(synchronize(a, P, &cloud, None, Mode::Approved(&review), |_| {}).is_err());
    assert_eq!(cloud.version.get(), 2);
    assert!(!a.join("New.md").exists());
    assert_eq!(
        std::fs::read_to_string(a.join("A.md"))?,
        "edit while downloading"
    );
    Ok(())
}

pub(crate) fn sample_review(root: &Path) -> Result<RemovalReview> {
    let cloud = Memory::default();
    let key = generate_key();
    vault::save(root, "Field work/Review", "body", None)?;
    cloud.create(root, &key)?;
    std::fs::remove_file(root.join("Field work/Review.md"))?;
    paused(cloud.auto(root))
}

#[test]
fn sync_worker_holds_review_in_memory_until_explicit_consent() -> Result<()> {
    let source = tempfile::tempdir()?;
    let root = source.path();
    let mut sync = Sync::default();
    let review = sample_review(root)?;
    sync.run(P, move |_| Err(review.into()));
    let start = std::time::Instant::now();
    while !sync.poll() {
        ensure!(
            start.elapsed() < std::time::Duration::from_secs(8),
            "No worker reply"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(sync.review.is_some() && !sync.success && !sync.reload && !sync.reviewed);
    assert!(!sync.status.contains("Field work"));
    sync.confirm_removals(root, P);
    assert!(!sync.busy() && sync.review.is_some());
    sync.reviewed = true;
    sync.confirm_removals(root, Provider::Github);
    assert!(!sync.busy() && sync.review.is_some());
    sync.run(P, |_| Ok(("Fixture retry".into(), false)));
    assert!(sync.review.is_none() && !sync.reviewed);
    Ok(())
}
