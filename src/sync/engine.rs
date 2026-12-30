use super::blocks::{Cipher, File};
use super::{Provider, Setup, cloud};
use crate::vault;
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use zeroize::Zeroizing;

pub(super) fn digest(data: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(data.as_ref()))
}

type Notes = BTreeMap<String, String>;
type Files = BTreeMap<String, File>;

pub(super) trait Remote {
    fn account(&self) -> Result<String>;
    fn download(&self) -> Result<(Option<String>, String)>;
    fn upload(&self, payload: &str, rev: &str) -> Result<()>;
    fn get_object(&self, id: &str) -> Result<String>;
    fn put_object(&self, id: &str, payload: &str) -> Result<()>;
    fn remember(&self, label: &str, key: &str) -> Result<()>;
    fn key(&self, label: &str) -> Result<String>;
}
fn entry(label: &str) -> Result<keyring::Entry> {
    Ok(keyring::Entry::new(
        "com.batchrouter.notewiz.recovery",
        label,
    )?)
}
impl Remote for Provider {
    fn account(&self) -> Result<String> {
        cloud::account(*self)
    }
    fn download(&self) -> Result<(Option<String>, String)> {
        cloud::download(*self)
    }
    fn upload(&self, payload: &str, rev: &str) -> Result<()> {
        cloud::upload(*self, payload, rev)
    }
    fn get_object(&self, id: &str) -> Result<String> {
        cloud::get_object(*self, id)
    }
    fn put_object(&self, id: &str, payload: &str) -> Result<()> {
        cloud::put_object(*self, id, payload)
    }
    fn remember(&self, label: &str, key: &str) -> Result<()> {
        entry(label)?
            .set_password(key)
            .context("Unlock the operating system credential store to save the recovery key")
    }
    fn key(&self, label: &str) -> Result<String> {
        entry(label)?
            .get_password()
            .context("Unlock the credential store or enter the vault recovery key")
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    version: u8,
    vault: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sealed: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    notes: Option<Notes>,
}

#[derive(Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Index {
    #[serde(default)]
    revision: u64,
    notes: Files,
    images: Files,
    conflicts: Notes,
}

#[derive(Default, Serialize, Deserialize)]
struct History {
    account: String,
    vault: String,
    hashes: Notes,
    #[serde(default)]
    revision: u64,
    #[serde(default)]
    encrypted: bool,
    #[serde(default)]
    conflicts: Notes,
}

fn regular(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            ensure!(
                meta.is_file() && !vault::is_link(&meta),
                "Unsafe sync metadata path"
            );
            Ok(true)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

fn history(root: &Path, p: Provider) -> Result<Option<History>> {
    let dir = root.join(".notewiz");
    if !dir.try_exists()? {
        return Ok(None);
    }
    let metadata = fs::symlink_metadata(&dir)?;
    ensure!(
        metadata.is_dir() && !vault::is_link(&metadata),
        "Unsafe sync folder"
    );
    let path = dir.join(format!("{p:?}.json"));
    if !regular(&path)? {
        return Ok(None);
    }
    Ok(Some(serde_json::from_slice(&fs::read(path)?)?))
}

pub fn original_for_conflict(root: &Path, copy: &str) -> Option<String> {
    for p in [Provider::Google, Provider::Github] {
        if let Ok(Some(mut h)) = history(root, p)
            && let Some(original) = h.conflicts.remove(copy)
            && vault::validate_id(&original).is_ok()
            && original != copy
        {
            return Some(original);
        }
    }
    None
}

fn hashes(notes: &Notes) -> Notes {
    notes.iter().map(|(k, v)| (k.clone(), digest(v))).collect()
}

fn validate(notes: &Notes) -> Result<()> {
    let mut names = BTreeSet::new();
    for id in notes.keys() {
        vault::validate_id(id)?;
        ensure!(
            names.insert(format!("{}.md", id.to_lowercase())),
            "Case-insensitive name collision in vault"
        );
    }
    // Two individually valid vaults can merge into an impossible tree, e.g.
    // the note Plan.md on one device and a folder Plan.md on another.
    for path in &names {
        for (i, _) in path.match_indices('/') {
            ensure!(
                !names.contains(&path[..i]),
                "A note and a folder share the path {}. Rename one before syncing.",
                &path[..i]
            );
        }
    }
    Ok(())
}

/// In-memory only. Approval carries no credentials and authorizes one worker
/// to repeat the *same* authenticated merge after the user checks the file list.
#[derive(PartialEq, Eq)]
pub struct RemovalReview {
    pub provider: Provider,
    pub notes: Vec<String>,
    pub unexplained: usize,
    root: std::path::PathBuf,
    snapshot: String,
}

impl std::fmt::Display for RemovalReview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Sync paused. Check for an empty or disconnected folder. Review {} cloud removals in Accounts & sync.",
            self.notes.len()
        )
    }
}

impl std::fmt::Debug for RemovalReview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Note titles and local paths belong only in the review UI.
        std::fmt::Display::fmt(self, f)
    }
}
impl std::error::Error for RemovalReview {}

pub(super) enum Mode<'a> {
    Automatic,
    Manual,
    Approved(&'a RemovalReview),
}

// A disconnected subfolder can disappear even when some notes remain. Inspect
// the actual cloud removals after merging, excluding edits that survived.
fn needs_review(root: &Path, history_path: &Path, removed: &[String]) -> Result<usize> {
    if removed.is_empty() {
        return Ok(0);
    }
    let mut missing: BTreeSet<_> = removed.iter().collect();
    let baseline = fs::symlink_metadata(history_path)?.modified()?;
    for version in vault::versions(root)?.into_iter().filter(|v| v.trashed) {
        // The note keeps its old modification time. The Trash directory is
        // unique to this deletion. Equal timestamps cannot prove which came
        // first on a coarse filesystem, so require review in that case.
        if missing.contains(&version.id)
            && let Some(parent) = version.path.parent()
            && fs::symlink_metadata(parent)?.modified()? > baseline
        {
            missing.remove(&version.id);
            if missing.is_empty() {
                break;
            }
        }
    }
    Ok(missing.len())
}

fn scan_notes(root: &Path) -> Result<Notes> {
    Ok(vault::scan_for_sync(root)?
        .into_iter()
        .map(|note| (note.id, note.body))
        .collect())
}

// The plan stores fingerprints and aliases only. Remote content is fetched after
// resolving deletions and local edits, so a no-op sync needs just the root request.
#[derive(Default)]
struct Plan {
    hashes: Notes,
    copies: Notes,
    conflicts: usize,
}
fn merge(base: &Notes, local: &Notes, remote: &Notes) -> Plan {
    let ids: BTreeSet<_> = local.keys().chain(remote.keys()).collect();
    let mut result = Plan::default();
    for &id in &ids {
        let (l, r, b) = (local.get(id), remote.get(id), base.get(id));
        let chosen = if l == r || r == b {
            l
        } else if l == b {
            r
        } else {
            // Keep the surviving edit if one writer deleted the old version.
            result.conflicts += 1;
            if let (Some(_), Some(hash)) = (l, r) {
                let key = digest(format!("{id}\0{hash}"));
                let title: String = id
                    .rsplit('/')
                    .next()
                    .unwrap_or("Note")
                    .chars()
                    .take(40)
                    .collect();
                for n in 1.. {
                    let copy = format!("Conflicts/{title} - Cloud {}-{n}", &key[..12]);
                    if local.get(&copy) == Some(hash)
                        && remote.get(&copy) == Some(hash)
                        && base.get(&copy) == Some(hash)
                    {
                        break;
                    }
                    if !ids.contains(&copy) && !result.hashes.contains_key(&copy) {
                        result.hashes.insert(copy.clone(), hash.clone());
                        result.copies.insert(copy, id.clone());
                        break;
                    }
                }
            }
            l.or(r)
        };
        if let Some(hash) = chosen {
            result.hashes.insert(id.clone(), hash.clone());
        }
    }
    result
}

fn apply(
    root: &Path,
    local: &Notes,
    incoming: &Notes,
    next: &Notes,
    images: &BTreeMap<String, Vec<u8>>,
) -> Result<()> {
    for (id, bytes) in images {
        vault::save_attachment(root, id, bytes)?;
    }
    // Write conflict copies before their originals. Edits made while the worker
    // was downloading fail the expected-content check and are merged on retry.
    for (id, body) in incoming {
        vault::save(root, id, body, local.get(id).map(String::as_str))?;
    }
    for (id, body) in local {
        if !next.contains_key(id) {
            vault::trash(root, id, body)?;
        }
    }
    Ok(())
}

fn session_lock(root: &Path) -> Result<fs::File> {
    ensure!(root.is_dir(), "Vault folder unavailable");
    let dir = root.join(".notewiz");
    if !dir.try_exists()? {
        fs::create_dir(&dir)?;
    }
    let meta = fs::symlink_metadata(&dir)?;
    ensure!(
        meta.is_dir() && !vault::is_link(&meta),
        "Unsafe sync directory"
    );
    let path = dir.join("sync.lock");
    regular(&path)?;
    let handle = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)?;
    handle.try_lock().context("Already syncing this vault")?;
    Ok(handle)
}

pub(super) fn synchronize(
    root: &Path,
    p: Provider,
    remote: &impl Remote,
    explicit_key: Option<(&str, Setup)>,
    mode: Mode<'_>,
    progress: impl Fn(String),
) -> Result<(String, bool)> {
    let _guard = session_lock(root)?;
    let account = digest(remote.account()?);
    let previous = history(root, p)?;
    if let Some(h) = &previous {
        ensure!(
            h.account == account,
            "Vault already connected to another account. Use a separate local folder."
        );
    }
    ensure!(
        !matches!(mode, Mode::Automatic) || previous.as_ref().is_some_and(|h| h.encrypted),
        "Set up encrypted sync for this folder first."
    );
    let (json, rev) = remote.download()?;
    ensure!(
        account == digest(remote.account()?),
        "Account changed during sync"
    );
    let mut envelope: Envelope = match &json {
        Some(data) => {
            serde_json::from_str(data).context("Unrecognized cloud data. Nothing overwritten")?
        }
        None => {
            ensure!(
                previous.is_none(),
                "Cloud vault missing. Check the connected account and restore the remote copy."
            );
            Envelope {
                version: 2,
                vault: format!("{:032x}", rand::random::<u128>()),
                ..Default::default()
            }
        }
    };
    ensure!(
        !envelope.vault.is_empty()
            && envelope.vault.len() <= 128
            && envelope
                .vault
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-'),
        "Invalid cloud vault ID"
    );
    let base = previous.unwrap_or_default();
    ensure!(
        base.vault.is_empty() || base.vault == envelope.vault,
        "Cloud vault has been replaced. Open an empty folder to restore."
    );
    let legacy = envelope.version == 1;
    if let Some((_, setup)) = explicit_key {
        if setup == Setup::New {
            ensure!(
                json.is_none() || legacy,
                "This account already has an encrypted vault. Choose Use existing key."
            );
        } else {
            ensure!(
                json.is_some(),
                "No cloud vault found. Check the account and provider before restoring."
            );
            ensure!(
                !legacy,
                "This cloud vault is unencrypted. Choose New vault to generate a key and migrate it."
            );
        }
    }
    ensure!(
        !base.encrypted || !legacy,
        "Cloud vault rolled back to an unencrypted snapshot. Restore the encrypted copy."
    );
    ensure!(
        explicit_key.is_some() || (!legacy && json.is_some() && base.encrypted),
        "Set up encrypted sync with your recovery key. Older cloud revisions may retain readable notes."
    );
    let label = digest(format!("{p:?}/{account}/{}", envelope.vault));
    let stored;
    let key = if let Some((key, _)) = explicit_key {
        key
    } else {
        stored = Zeroizing::new(remote.key(&label)?);
        &stored
    };
    let cipher = Cipher::new(&envelope.vault, key)?;
    let current: Index = match (
        envelope.version,
        envelope.sealed.as_deref(),
        envelope.notes.as_ref(),
    ) {
        (2, Some(text), None) => serde_json::from_slice(&cipher.open("manifest", text)?)?,
        (2, None, None) if json.is_none() => Index::default(),
        (1, None, Some(notes)) => {
            validate(notes)?;
            Index::default()
        }
        _ => bail!("Incompatible cloud vault format"),
    };
    ensure!(
        current.revision >= base.revision,
        "An earlier cloud version was restored. Open an empty folder to inspect it before merging."
    );
    if explicit_key.is_some() {
        // Authenticate a downloaded vault before replacing any saved key.
        remote.remember(&label, key)?;
    }

    progress("Checking for changes…".into());
    let local = scan_notes(root)?;
    let local_hashes = hashes(&local);
    let cloud_hashes = match &envelope.notes {
        Some(notes) => hashes(notes),
        None => current
            .notes
            .iter()
            .map(|(id, file)| (id.clone(), file.hash.clone()))
            .collect(),
    };
    validate(&local_hashes)?;
    validate(&cloud_hashes)?;
    let planned = merge(&base.hashes, &local_hashes, &cloud_hashes);
    validate(&planned.hashes)?;
    let history_path = root.join(".notewiz").join(format!("{p:?}.json"));
    let removed: Vec<_> = cloud_hashes
        .keys()
        .filter(|id| !planned.hashes.contains_key(*id))
        .cloned()
        .collect();
    let publishing_deletions = !removed.is_empty();
    let unexplained = needs_review(root, &history_path, &removed)?;
    if unexplained > 0 || matches!(mode, Mode::Approved(_)) {
        // Bind to the exact provider, account, vault, revision, baseline and
        // local contents. A changed plan can never inherit a previous approval.
        let snapshot = digest(serde_json::to_vec(&(
            &label,
            &rev,
            digest(json.as_deref().unwrap_or_default()),
            &base,
            &local_hashes,
            &planned.hashes,
        ))?);
        let review = RemovalReview {
            provider: p,
            notes: removed,
            unexplained,
            root: fs::canonicalize(root)?,
            snapshot,
        };
        if !matches!(mode, Mode::Approved(previous) if previous==&review) {
            if unexplained > 0 {
                return Err(review.into());
            }
            bail!("The removal list changed. Check this folder and start a fresh sync.");
        }
    }
    let images = vault::scan_attachments(root)?;
    let mut next = Index {
        revision: current.revision,
        conflicts: current.conflicts.clone(),
        ..Default::default()
    };
    next.conflicts
        .retain(|copy, _| planned.hashes.contains_key(copy));
    next.conflicts.extend(planned.copies.clone());
    let mut incoming = Notes::new();

    for (id, hash) in &planned.hashes {
        let source = planned.copies.get(id).unwrap_or(id);
        if cloud_hashes.get(source) == Some(hash) {
            if let Some(file) = current.notes.get(source) {
                next.notes.insert(id.clone(), file.clone());
            }
            if local_hashes.get(id) != Some(hash) {
                progress(format!(
                    "Downloading note {} of {}…",
                    incoming.len() + 1,
                    planned.hashes.len()
                ));
                let body = if let Some(notes) = &envelope.notes {
                    notes[source].clone()
                } else {
                    String::from_utf8(current.notes[source].download(remote, &cipher)?)?
                };
                incoming.insert(id.clone(), body);
            }
        }
    }
    // Images have content-addressed names. Keep the union even if a writer
    // removed a reference while another device was offline.
    let mut image_size: usize = images.values().map(Vec::len).sum();
    let mut downloads = BTreeMap::new();
    for (id, file) in &current.images {
        if let Some(data) = images.get(id) {
            ensure!(digest(data) == file.hash, "Conflicting attachment");
        } else {
            ensure!(
                file.size <= 3 * 1024 * 1024 && image_size + file.size <= 20 * 1024 * 1024,
                "Combined images exceed the vault's 20 MiB image limit"
            );
            image_size += file.size;
            progress("Downloading encrypted images…".into());
            let bytes = file.download(remote, &cipher)?;
            vault::validate_attachment(id, &bytes)?;
            downloads.insert(id.clone(), bytes);
        }
        next.images.insert(id.clone(), file.clone());
    }

    ensure!(
        account == digest(remote.account()?),
        "Account changed during sync"
    );
    let mut sent = 0;
    for (id, hash) in &planned.hashes {
        if next.notes.contains_key(id) {
            continue;
        }
        let body = local
            .get(id)
            .filter(|text| digest(text) == *hash)
            .or_else(|| incoming.get(id))
            .context("Incomplete local note. Please retry.")?;
        progress(format!(
            "Uploading encrypted note {} of {}…",
            sent + 1,
            planned.hashes.len()
        ));
        next.notes
            .insert(id.clone(), File::upload(remote, &cipher, body.as_bytes())?);
        sent += 1;
    }
    for (id, data) in &images {
        if !next.images.contains_key(id) {
            progress("Uploading encrypted images…".into());
            next.images
                .insert(id.clone(), File::upload(remote, &cipher, data)?);
            sent += 1;
        }
    }
    if json.is_none() || legacy || current != next {
        next.revision = next
            .revision
            .checked_add(1)
            .context("Invalid cloud revision")?;
        envelope.notes = None;
        envelope.version = 2;
        envelope.sealed = Some(cipher.seal("manifest", &serde_json::to_vec(&next)?)?);
        let payload = serde_json::to_string(&envelope)?;
        ensure!(
            payload.len() <= 4 * 1024 * 1024,
            "Encrypted file index exceeds the provider's 4 MiB metadata limit."
        );
        // Publish only after every required block exists and has passed validation.
        if publishing_deletions {
            // An editor or a returning mount can repopulate files while the
            // worker transfers data. Recheck before publishing the new index.
            ensure!(
                hashes(&scan_notes(root)?) == local_hashes,
                "The folder changed while syncing. Check it and retry."
            );
        }
        ensure!(
            account == digest(remote.account()?),
            "Account changed during sync"
        );
        remote.upload(&payload, &rev)?;
    }

    ensure!(
        account == digest(remote.account()?),
        "Account changed during sync"
    );
    let reload =
        !incoming.is_empty() || !downloads.is_empty() || local.len() != planned.hashes.len();
    let received = incoming.len() + downloads.len();
    if reload {
        // A first restore can fail partway through (disk full, external edit).
        // Bind the folder before publishing any local files, but leave the
        // baseline empty so a retry still downloads all missing notes.
        if base.vault.is_empty() {
            regular(&history_path)?;
            let pending = History {
                account: account.clone(),
                vault: envelope.vault.clone(),
                revision: next.revision,
                encrypted: true,
                ..History::default()
            };
            wiz_base::save::replace(&history_path, &serde_json::to_vec(&pending)?)?;
        }
        apply(root, &local, &incoming, &planned.hashes, &downloads)?;
    }
    regular(&history_path)?;
    let bytes = serde_json::to_vec(&History {
        account,
        vault: envelope.vault,
        hashes: planned.hashes,
        revision: next.revision,
        encrypted: true,
        conflicts: next.conflicts,
    })?;
    // The file time marks the last successful scan for Trash evidence.
    // Even an unchanged merge can observe a restored note. Retire the older
    // deletion so a later disconnected folder cannot publish it again.
    wiz_base::save::replace(&history_path, &bytes)?;
    let mut status =
        format!("Encrypted sync with {p:?} complete. {sent} sent, {received} received.");
    if !planned.copies.is_empty() {
        status.push_str(&format!(
            " Review {} cloud copies in Conflicts/.",
            planned.copies.len()
        ));
    } else if planned.conflicts > 0 {
        status.push_str(" Kept edits made during concurrent deletions.");
    }
    if legacy {
        status.push_str(" Older cloud revisions may still contain readable notes.");
    }
    Ok((status, reload))
}
