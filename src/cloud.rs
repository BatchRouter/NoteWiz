//! Blocking provider calls. Call these on a background worker.
mod github;
mod google;

use anyhow::{Context, Result, bail, ensure};
use reqwest::blocking::{Client, Response};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::io::Read;
use std::sync::Mutex;
use std::time::Duration;
use zeroize::Zeroizing;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Provider {
    Google,
    Github,
}

const LIMIT: usize = 4 * 1024 * 1024;
const OBJECT_LIMIT: usize = 800 * 1024;

thread_local! {
    // Reuse TLS connections while this sync worker runs. No default credentials.
    static CONNECTIONS: RefCell<Option<Client>> = const { RefCell::new(None) };
    // Every sync runs on one worker. Bind object transfers to the same account
    // as the manifest, including when another window changes the active login.
    static ACTIVE: RefCell<Option<(Provider, String, String)>> = const { RefCell::new(None) };
}

#[derive(Serialize, Deserialize, PartialEq)]
struct Session {
    account: String,
    token: String,
    #[serde(default)]
    create_repo: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    device: Option<github::DeviceGrant>,
}

// Refreshes are single-use. Keep saving a login and signing out independent of
// the network request, then recheck the saved session before replacing it.
static SESSION_WRITES: Mutex<()> = Mutex::new(());
static GITHUB_REFRESH: Mutex<()> = Mutex::new(());

fn entry(p: Provider) -> Result<keyring::Entry> {
    Ok(keyring::Entry::new(
        "com.batchrouter.notewiz",
        match p {
            Provider::Google => "google",
            Provider::Github => "github",
        },
    )?)
}

fn session(p: Provider) -> Result<Session> {
    let saved = entry(p)?
        .get_password()
        .context("Sign in first and unlock your system credential store")?;
    Ok(serde_json::from_str(&Zeroizing::new(saved))?)
}

fn write_session(p: Provider, auth: &Session) -> Result<()> {
    let saved = Zeroizing::new(serde_json::to_string(auth)?);
    entry(p)?
        .set_password(&saved)
        .context("Could not save your login in the system credential store")
}

fn save_login(p: Provider, auth: &Session) -> Result<()> {
    let _guard = SESSION_WRITES.lock().unwrap_or_else(|e| e.into_inner());
    write_session(p, auth)
}

fn transfer_session(p: Provider) -> Result<Session> {
    let auth = session(p)?;
    if p != Provider::Github || !github::refresh_due(&auth)? {
        return Ok(auth);
    }
    let _refresh = GITHUB_REFRESH
        .try_lock()
        .map_err(|_| anyhow::anyhow!("Another sync is renewing your GitHub login. Retry sync."))?;
    let current = session(p)?;
    ensure!(
        current.account == auth.account,
        "Account changed. Retry sync."
    );
    if !github::refresh_due(&current)? {
        return Ok(current);
    }
    let renewed = github::refresh(&client()?, &current)?;
    // Another process may have signed out or switched credentials during I/O.
    let _guard = SESSION_WRITES.lock().unwrap_or_else(|e| e.into_inner());
    ensure!(session(p)? == current, "Login changed. Retry sync.");
    write_session(p, &renewed)?;
    Ok(renewed)
}

pub fn account(p: Provider) -> Result<String> {
    Ok(session(p)?.account)
}

/// Read local state only. The settings page calls this on a worker because a
/// locked credential store may prompt the user or take a while to respond.
pub(crate) fn connection(p: Provider) -> Result<(bool, bool)> {
    let connected = match entry(p)?.get_password() {
        Ok(raw) => {
            let raw = zeroize::Zeroizing::new(raw);
            let session: Session =
                serde_json::from_str(&raw).context("Saved sign-in is damaged. Sign in again.")?;
            !session.token.is_empty() && !session.account.is_empty()
        }
        Err(keyring::Error::NoEntry) => false,
        Err(error) => return Err(error.into()),
    };
    let configured = match p {
        Provider::Google => setting(
            "NOTEWIZ_GOOGLE_CLIENT_ID",
            option_env!("NOTEWIZ_GOOGLE_CLIENT_ID"),
        )
        .and_then(|id| {
            setting(
                "NOTEWIZ_GOOGLE_CLIENT_SECRET",
                option_env!("NOTEWIZ_GOOGLE_CLIENT_SECRET"),
            )
            .and_then(|secret| client_fields(p, &id, &secret))
        }),
        Provider::Github => setting(
            "NOTEWIZ_GITHUB_CLIENT_ID",
            option_env!("NOTEWIZ_GITHUB_CLIENT_ID"),
        )
        .and_then(|id| client_fields(p, &id, "")),
    };
    if let Err(e) = &configured
        && (e.is::<std::io::Error>() || e.is::<keyring::Error>() || e.is::<serde_json::Error>())
    {
        return Err(anyhow::anyhow!(
            "Check your credential store and NoteWiz sign-in settings. {e}"
        ));
    }
    Ok((connected, configured.is_ok()))
}

pub fn login(p: Provider, status: impl Fn(String)) -> Result<()> {
    let client = client()?;
    let auth = match p {
        Provider::Google => google::login(&client, status)?,
        Provider::Github => github::login(&client, status)?,
    };
    save_login(p, &auth)
}

pub fn logout(p: Provider) -> Result<()> {
    let _guard = SESSION_WRITES.lock().unwrap_or_else(|e| e.into_inner());
    match entry(p)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.into()),
    }
}

pub fn download(p: Provider) -> Result<(Option<String>, String)> {
    ACTIVE.set(None);
    let client = client()?;
    let auth = transfer_session(p)?;
    let (text, version) = retry(|| match p {
        Provider::Google => google::download(&client, &auth),
        Provider::Github => github::download(&client, &auth),
    })?;
    let revision = serde_json::to_string(&(&auth.account, &version))?;
    ACTIVE.set(Some((p, auth.account, version)));
    Ok((text, revision))
}

pub fn upload(p: Provider, json: &str, revision: &str) -> Result<()> {
    ensure!(
        json.len() <= LIMIT,
        "Cloud snapshots can hold up to 4 MiB of JSON"
    );
    let client = client()?;
    let auth = transfer_session(p)?;
    let (owner, version): (String, String) = serde_json::from_str(revision)?;
    ensure!(
        auth.account == owner,
        "Account changed during sync. Please retry."
    );
    match p {
        Provider::Google => google::upload(&client, &auth, json, &version),
        Provider::Github => github::upload(&client, &auth, json, &version),
    }
}

fn object_session(p: Provider) -> Result<Session> {
    let auth = transfer_session(p)?;
    ACTIVE.with_borrow(|saved| {
        let (provider, account, _) = saved
            .as_ref()
            .context("Download the manifest before transferring blocks")?;
        ensure!(
            p == *provider && auth.account == *account,
            "Cloud account changed. Retry sync."
        );
        Ok(auth)
    })
}

fn validate_id(id: &str) -> Result<()> {
    ensure!(
        id.len() == 64
            && id
                .bytes()
                .all(|c| c.is_ascii_digit() || matches!(c, b'a'..=b'f')),
        "Invalid sync block ID"
    );
    Ok(())
}

fn verify_block(id: &str, text: &str) -> Result<()> {
    ensure!(text.len() <= OBJECT_LIMIT, "Cloud block exceeds 800 KiB");
    ensure!(
        format!("{:x}", Sha256::digest(text.as_bytes())) == id,
        "Cloud block does not match its ID"
    );
    Ok(())
}

pub fn get_object(p: Provider, id: &str) -> Result<String> {
    validate_id(id)?;
    let auth = object_session(p)?;
    let client = client()?;
    let text = match p {
        Provider::Google => google::get_object(&client, &auth, id)?,
        Provider::Github => github::get_object(&client, &auth, id)?,
    };
    verify_block(id, &text)?;
    Ok(text)
}

pub fn put_object(p: Provider, id: &str, payload: &str) -> Result<()> {
    validate_id(id)?;
    verify_block(id, payload)?;
    let auth = object_session(p)?;
    let client = client()?;
    match p {
        Provider::Google => google::put_object(&client, &auth, id, payload),
        Provider::Github => github::put_object(&client, &auth, id, payload),
    }
}

fn registration(p: Provider) -> Result<keyring::Entry> {
    Ok(keyring::Entry::new(
        "com.batchrouter.notewiz",
        match p {
            Provider::Google => "google-desktop-client",
            Provider::Github => "github-device-client",
        },
    )?)
}

fn client_fields(p: Provider, id: &str, secret: &str) -> Result<Value> {
    let id = id.trim();
    ensure!(
        !id.is_empty()
            && id.len() <= 256
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_')),
        "Enter a valid client ID"
    );
    match p {
        Provider::Google => {
            ensure!(
                id.ends_with(".apps.googleusercontent.com"),
                "Enter the Google Desktop app client ID"
            );
            let secret = secret.trim();
            ensure!(
                !secret.is_empty() && secret.len() <= 512 && !secret.contains(char::is_whitespace),
                "Enter the Google Desktop app client secret"
            );
            Ok(serde_json::json!({"google_client_id":id,"google_client_secret":secret}))
        }
        Provider::Github => {
            ensure!(
                id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.')
                    && id.bytes().any(|b| b.is_ascii_alphanumeric()),
                "Enter the GitHub App client ID"
            );
            Ok(serde_json::json!({"github_client_id":id}))
        }
    }
}

pub fn save_client(p: Provider, id: &str, secret: &str) -> Result<()> {
    let registration_data = client_fields(p, id, secret)?;
    registration(p)?
        .set_password(&registration_data.to_string())
        .context("Unlock your credential store to save the provider registration")?;
    Ok(())
}

pub fn login_token(token: &str) -> Result<()> {
    let auth = github::token_login(&client()?, token.trim())?;
    save_login(Provider::Github, &auth)
}

fn setting(name: &str, built: Option<&str>) -> Result<String> {
    if let Ok(value) = std::env::var(name)
        && !value.trim().is_empty()
    {
        return Ok(value.trim().to_owned());
    }
    let p = if name.starts_with("NOTEWIZ_GOOGLE_") {
        Provider::Google
    } else {
        Provider::Github
    };
    let key = name.trim_start_matches("NOTEWIZ_").to_lowercase();
    match registration(p)?.get_password() {
        Ok(saved) => {
            let data: Value = serde_json::from_str(&saved)?;
            return Ok(string(&data, &key)?.to_owned());
        }
        Err(keyring::Error::NoEntry) => {}
        Err(e) => return Err(e.into()),
    }
    let path = wiz_base::folders::base(wiz_base::folders::Base::Roaming)
        .context("Cannot locate system configuration directory")?
        .join("NoteWiz")
        .join("oauth.json");
    if path.try_exists()? {
        let config: Value = serde_json::from_slice(&std::fs::read(&path)?)
            .context("Check NoteWiz oauth.json syntax")?;
        if let Some(value) = config[&key]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Ok(value.to_owned());
        }
    }
    built
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .with_context(|| {
            format!("Save your provider client ID in sync settings or set {name}. See CLOUD.md.")
        })
}

fn client() -> Result<Client> {
    if let Some(client) = CONNECTIONS.with_borrow(Clone::clone) {
        return Ok(client);
    }
    let http = Client::builder()
        .user_agent(concat!("NoteWiz/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(45))
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    CONNECTIONS.set(Some(http.clone()));
    Ok(http)
}

fn checked(response: Response) -> Result<Response> {
    let status = response.status();
    match status.as_u16() {
        200..=299 => Ok(response),
        401 => bail!("Login expired or revoked. Sign in again."),
        408 | 429 | 500 | 502..=504 => Err(Transient(status).into()),
        409 | 412 | 422 => {
            bail!("Cloud data changed or the provider rejected the update ({status}). Sync again.")
        }
        _ => bail!("Cloud request failed ({status}). Check account permissions and quota."),
    }
}

// Only retry reads and create-only operations which recheck content after
// ambiguous responses. Never blindly replay a manifest update.
fn retry<T>(mut operation: impl FnMut() -> Result<T>) -> Result<T> {
    for delay in [250, 750] {
        match operation() {
            Ok(value) => return Ok(value),
            Err(error)
                if error
                    .downcast_ref::<reqwest::Error>()
                    .is_some_and(|e| e.is_connect() || e.is_timeout() || e.is_body())
                    || error.is::<Transient>() =>
            {
                std::thread::sleep(Duration::from_millis(delay))
            }
            Err(error) => return Err(error),
        }
    }
    operation()
}

#[derive(Debug)]
struct Transient(reqwest::StatusCode);
impl std::fmt::Display for Transient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Temporary cloud failure ({}). Retry sync.", self.0)
    }
}
impl std::error::Error for Transient {}

fn string<'a>(data: &'a Value, key: &str) -> Result<&'a str> {
    data[key]
        .as_str()
        .filter(|s| !s.is_empty())
        .with_context(|| format!("Provider omitted {key}"))
}

fn read_snapshot(response: Response) -> Result<String> {
    read_bounded(response, LIMIT)
}

fn read_bounded(response: Response, limit: usize) -> Result<String> {
    ensure!(
        response.status().as_u16() == 200,
        "Incomplete snapshot download"
    );
    let mut buffer = Vec::new();
    response.take(limit as u64 + 1).read_to_end(&mut buffer)?;
    ensure!(buffer.len() <= limit, "Cloud data exceeds the size limit");
    Ok(String::from_utf8(buffer)?)
}

/// Import the active GitHub CLI credential only after explicit user opt-in.
pub fn login_gh() -> Result<()> {
    let auth = github::cli_login(&client()?)?;
    save_login(Provider::Github, &auth)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refuses_missing_or_empty_fields() {
        let obj = serde_json::json!({"missing_value":"","valid":"hello"});
        assert!(string(&obj, "missing").is_err());
        assert!(string(&obj, "missing_value").is_err());
        assert_eq!(string(&obj, "valid").unwrap(), "hello");
    }

    #[test]
    fn client_registration_never_saves_a_token_as_client_id() {
        assert!(client_fields(Provider::Google, "example.apps.googleusercontent.com", "").is_err());
        assert!(client_fields(Provider::Github, "github_pat_sample", "").is_err());
        let fields = client_fields(Provider::Github, "Iv1.example", "ignored").unwrap();
        assert_eq!(
            fields,
            serde_json::json!({"github_client_id":"Iv1.example"})
        );
    }

    #[test]
    fn rejects_tampered_blocks_and_noncanonical_paths_before_contacting_provider() {
        let block = "test";
        let id = format!("{:x}", Sha256::digest(block));
        assert!(validate_id(&id).is_ok());
        assert!(validate_id(&id.to_uppercase()).is_err());
        assert!(validate_id("../vault.json").is_err());
        assert!(verify_block(&id, block).is_ok());
        assert!(verify_block(&id, "wrong").is_err());
        assert!(verify_block(&id, &"a".repeat(OBJECT_LIMIT + 1)).is_err());
    }
}
