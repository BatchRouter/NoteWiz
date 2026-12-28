use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use reqwest::StatusCode;
use reqwest::blocking::RequestBuilder;
use serde_json::json;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const API: &str = "https://api.github.com";
const REPO: &str = "notewiz-vault";
const PATH: &str = "notes.json";
const TOKEN_URL: &str = "https://github.com/login/oauth/access_token";

#[derive(Serialize, Deserialize, PartialEq)]
pub(super) struct DeviceGrant {
    client_id: String,
    refresh_token: String,
    expires_at: u64,
}

fn now() -> Result<u64> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())
}

fn device_grant(reply: &Value, id: &str, issued_at: u64) -> Result<Option<DeviceGrant>> {
    if reply["expires_in"].is_null() && reply["refresh_token"].is_null() {
        return Ok(None); // GitHub Apps may opt out of token expiration.
    }
    let expires_in = reply["expires_in"]
        .as_u64()
        .filter(|ttl| *ttl > 0)
        .context("Missing GitHub access token lifetime")?;
    Ok(Some(DeviceGrant {
        client_id: id.to_owned(),
        refresh_token: string(reply, "refresh_token")?.to_owned(),
        expires_at: issued_at.saturating_add(expires_in),
    }))
}

pub(super) fn refresh_due(auth: &Session) -> Result<bool> {
    let Some(grant) = &auth.device else {
        return Ok(false);
    };
    Ok(grant.expires_at <= now()?.saturating_add(120))
}

fn renewed_session(auth: &Session, reply: &Value, issued_at: u64) -> Result<Session> {
    let grant = auth
        .device
        .as_ref()
        .context("Missing GitHub device login")?;
    ensure!(
        reply["error"].is_null(),
        "GitHub could not renew your login. Sign in again."
    );
    Ok(Session {
        account: auth.account.clone(),
        token: string(reply, "access_token")?.to_owned(),
        create_repo: false,
        device: device_grant(reply, &grant.client_id, issued_at)?,
    })
}

pub(super) fn refresh(client: &Client, auth: &Session) -> Result<Session> {
    let grant = auth
        .device
        .as_ref()
        .context("Missing GitHub device login")?;
    let issued_at = now()?;
    let reply: Value = checked(
        client
            .post(TOKEN_URL)
            .header("Accept", "application/json")
            .form(&[
                ("client_id", grant.client_id.as_str()),
                ("grant_type", "refresh_token"),
                ("refresh_token", grant.refresh_token.as_str()),
            ])
            .send()?,
    )?
    .json()?;
    let renewed = renewed_session(auth, &reply, issued_at)?;
    let (account, _) = retry(|| identity(client, &renewed.token))?;
    ensure!(
        account == auth.account,
        "Wrong GitHub account. Sign in again."
    );
    Ok(renewed)
}

fn api(request: RequestBuilder, token: &str) -> RequestBuilder {
    request
        .bearer_auth(token)
        .header("Accept", "application/vnd.github+json")
}

fn identity(client: &Client, token: &str) -> Result<(String, String)> {
    let me: Value = checked(api(client.get(format!("{API}/user")), token).send()?)?.json()?;
    let id = me["id"].as_u64().context("Missing GitHub account ID")?;
    let login = string(&me, "login")?;
    ensure!(
        !login.is_empty()
            && login
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-'),
        "Invalid GitHub username"
    );
    Ok((format!("github-{id}"), login.to_owned()))
}

pub(super) fn login(client: &Client, status: impl Fn(String)) -> Result<Session> {
    let id = setting(
        "NOTEWIZ_GITHUB_CLIENT_ID",
        option_env!("NOTEWIZ_GITHUB_CLIENT_ID"),
    )?;
    let response: Value = checked(
        client
            .post("https://github.com/login/device/code")
            .header("Accept", "application/json")
            .form(&[("client_id", id.as_str())])
            .send()?,
    )?
    .json()?;
    let device = string(&response, "device_code")?;
    let user = string(&response, "user_code")?;
    let url = "https://github.com/login/device";
    let mut interval = response["interval"].as_u64().unwrap_or(5).max(1);
    let ttl = Duration::from_secs(response["expires_in"].as_u64().unwrap_or(900).min(900));
    let start = Instant::now();
    status(format!("Enter {user} at {url} to authorize GitHub."));
    let _ = webbrowser::open(url);
    while start.elapsed() < ttl {
        std::thread::sleep(Duration::from_secs(interval.min(900)));
        if start.elapsed() >= ttl {
            break;
        }
        let reply: Value = checked(
            client
                .post(TOKEN_URL)
                .header("Accept", "application/json")
                .form(&[
                    ("client_id", id.as_str()),
                    ("device_code", device),
                    ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ])
                .send()?,
        )?
        .json()?;
        match reply["error"].as_str() {
            Some("authorization_pending") => continue,
            Some("slow_down") => interval = interval.saturating_add(5),
            Some(_) => bail!("GitHub declined the login or the code expired."),
            None => {
                let token = string(&reply, "access_token")?.to_owned();
                let device = device_grant(&reply, &id, now()?)?;
                let mut auth = restricted_login(client, token)?;
                auth.device = device;
                return Ok(auth);
            }
        }
    }
    bail!("GitHub sign-in expired. Start again for a new code.")
}

pub(super) fn token_login(client: &Client, token: &str) -> Result<Session> {
    ensure!(
        token.starts_with("github_pat_")
            && token.len() <= 1024
            && token
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_'),
        "Enter a fine-grained GitHub token restricted to your private notewiz-vault repository."
    );
    restricted_login(client, token.to_owned())
}

fn restricted_login(client: &Client, token: String) -> Result<Session> {
    let (account, login) = identity(client, &token)?;
    let auth = Session {
        account,
        token,
        create_repo: false,
        device: None,
    };
    let response = api(
        client.get(format!("{API}/repos/{login}/{REPO}")),
        &auth.token,
    )
    .send()?;
    ensure!(
        response.status() != StatusCode::NOT_FOUND,
        "Create a private notewiz-vault repository in your own account and grant it Contents read/write."
    );
    let metadata: Value = checked(response)?.json()?;
    verify_repo(&metadata, &auth.account)?;
    ensure!(
        metadata["permissions"]["push"] != false,
        "Grant Contents read/write for notewiz-vault."
    );
    Ok(auth)
}

pub(super) fn cli_login(client: &Client) -> Result<Session> {
    let mut command = std::process::Command::new("gh");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let result = command
        .args(["auth", "token", "--hostname", "github.com"])
        .output()
        .context("Install GitHub CLI and sign in with gh auth login")?;
    ensure!(result.status.success(), "Sign in with gh auth login first.");
    let token = String::from_utf8(result.stdout)
        .map_err(|_| anyhow::anyhow!("Invalid GitHub CLI output"))?
        .trim()
        .to_owned();
    let (account, _) = identity(client, &token)?;
    Ok(Session {
        account,
        token,
        create_repo: true,
        device: None,
    })
}

fn verify_repo(repo: &Value, account: &str) -> Result<()> {
    ensure!(
        repo["private"] == true && repo["visibility"] == "private",
        "GitHub repository must be private. Sync stopped."
    );
    let owner = repo["owner"]["id"]
        .as_u64()
        .context("Missing GitHub owner")?;
    ensure!(
        format!("github-{owner}") == account && repo["name"] == REPO,
        "Unexpected GitHub repository owner or name"
    );
    ensure!(
        repo["fork"] == false,
        "Use a dedicated private repository for NoteWiz"
    );
    Ok(())
}

// The repository ID and default branch bind a write to the downloaded destination.
fn repo(client: &Client, auth: &Session, create: bool) -> Result<Option<(String, String)>> {
    let (account, login) = identity(client, &auth.token)?;
    ensure!(
        account == auth.account,
        "Wrong GitHub account. Sign in again."
    );
    let url = format!("{API}/repos/{login}/{REPO}");
    let response = api(client.get(&url), &auth.token).send()?;
    let metadata: Value = if response.status() == StatusCode::NOT_FOUND {
        ensure!(
            auth.create_repo,
            "Check access to your private notewiz-vault repository. Grant Contents read/write."
        );
        if !create {
            return Ok(None);
        }
        checked(api(client.post(format!("{API}/user/repos")),&auth.token)
            .json(&json!({"name":REPO,"private":true,"description":"Personal NoteWiz sync vault"})).send()?)?.json()?
    } else {
        checked(response)?.json()?
    };
    verify_repo(&metadata, &account)?;
    let id = metadata["id"].as_u64().context("Missing repository ID")?;
    let branch = string(&metadata, "default_branch")?;
    Ok(Some((url, serde_json::to_string(&(id, branch))?)))
}

fn object_path(id: &str) -> String {
    format!("blocks/{}/{id}", &id[..2])
}

fn block_repo(client: &Client, auth: &Session, create: bool) -> Result<(String, String)> {
    let (url, repo_id) = repo(client, auth, create)?.context("Missing private GitHub vault")?;
    ACTIVE.with_borrow_mut(|binding| -> Result<()> {
        let (_, _, revision) = binding.as_mut().context("Download the manifest first")?;
        if revision.is_empty() {
            // The first block can create the CLI user's private repository.
            *revision = serde_json::to_string(&(&repo_id, ""))?;
        } else {
            let (expected, _): (String, String) = serde_json::from_str(revision)?;
            ensure!(
                expected == repo_id,
                "GitHub vault or branch changed. Retry sync."
            );
        }
        Ok(())
    })?;
    let (_, branch): (u64, String) = serde_json::from_str(&repo_id)?;
    Ok((url, branch))
}

fn read_block(
    client: &Client,
    auth: &Session,
    url: &str,
    branch: &str,
    id: &str,
) -> Result<Option<String>> {
    let response = client
        .get(format!("{url}/contents/{}", object_path(id)))
        .query(&[("ref", branch)])
        .header("Accept", "application/vnd.github.raw+json")
        .bearer_auth(&auth.token)
        .send()?;
    if response.status() == StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let text = read_bounded(checked(response)?, OBJECT_LIMIT)?;
    verify_block(id, &text)?;
    Ok(Some(text))
}

pub(super) fn get_object(client: &Client, auth: &Session, id: &str) -> Result<String> {
    retry(|| {
        let (url, branch) = block_repo(client, auth, false)?;
        read_block(client, auth, &url, &branch, id)?.context("Missing GitHub block. Retry sync.")
    })
}

pub(super) fn put_object(client: &Client, auth: &Session, id: &str, text: &str) -> Result<()> {
    retry(|| {
        let (url, branch) = block_repo(client, auth, true)?;
        let response = api(
            client.put(format!("{url}/contents/{}", object_path(id))),
            &auth.token,
        )
        .json(
            &json!({"message":"Add NoteWiz block","content":STANDARD.encode(text),"branch":branch}),
        )
        .send()?;
        // Omitting sha makes the operation create-only. A timeout can follow
        // a successful write, so accept an existing block only after verification.
        if matches!(response.status().as_u16(), 409 | 422) {
            if read_block(client, auth, &url, &branch, id)?.is_some() {
                return Ok(());
            }
            if response.status() == StatusCode::CONFLICT {
                return Err(Transient(response.status()).into());
            }
        }
        checked(response)?;
        Ok(())
    })
}

pub(super) fn download(client: &Client, auth: &Session) -> Result<(Option<String>, String)> {
    let Some((url, repo_id)) = repo(client, auth, false)? else {
        return Ok((None, String::new()));
    };
    let (_, branch): (u64, String) = serde_json::from_str(&repo_id)?;
    let response = client
        .get(format!("{url}/contents/{PATH}"))
        .query(&[("ref", branch)])
        .bearer_auth(&auth.token)
        .header("Accept", "application/vnd.github.object+json")
        .send()?;
    if response.status() == StatusCode::NOT_FOUND {
        return Ok((None, serde_json::to_string(&(repo_id, ""))?));
    }
    let meta: Value = checked(response)?.json()?;
    ensure!(
        meta["type"] == "file",
        "Expected a regular notes.json snapshot"
    );
    let size = meta["size"].as_u64().context("Missing snapshot size")?;
    ensure!(size <= LIMIT as u64, "Cloud snapshot exceeds 4 MiB");
    let sha = string(&meta, "sha")?;
    ensure!(
        sha.len() == 40 && sha.bytes().all(|c| c.is_ascii_hexdigit()),
        "Invalid GitHub blob ID"
    );
    let response = client
        .get(format!("{url}/git/blobs/{sha}"))
        .bearer_auth(&auth.token)
        .header("Accept", "application/vnd.github.raw+json")
        .send()?;
    let text = read_snapshot(checked(response)?)?;
    ensure!(text.len() as u64 == size, "Incomplete GitHub snapshot");
    Ok((Some(text), serde_json::to_string(&(repo_id, sha))?))
}

pub(super) fn upload(client: &Client, auth: &Session, json: &str, version: &str) -> Result<()> {
    let bound = ACTIVE.with_borrow(|saved| saved.as_ref().map(|(_, _, v)| v.clone()));
    let version = if version.is_empty() {
        bound.as_deref().unwrap_or(version)
    } else {
        version
    };
    let (url, repo_id) = repo(client, auth, version.is_empty())?
        .context("GitHub repository disappeared. Retry sync.")?;
    let mut body = json!({"message":"Sync NoteWiz notes","content":STANDARD.encode(json)});
    if !version.is_empty() {
        let (expected, sha): (String, String) = serde_json::from_str(version)?;
        ensure!(
            expected == repo_id,
            "GitHub repository or branch changed. Retry sync."
        );
        if !sha.is_empty() {
            body["sha"] = Value::String(sha);
        }
    }
    let (_, branch): (u64, String) = serde_json::from_str(&repo_id)?;
    body["branch"] = Value::String(branch);
    checked(
        api(client.put(format!("{url}/contents/{PATH}")), &auth.token)
            .json(&body)
            .send()?,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn existing_logins_and_nonexpiring_devices_do_not_refresh() {
        let legacy: Session =
            serde_json::from_value(json!({"account":"github-17","token":"old"})).unwrap();
        assert!(!refresh_due(&legacy).unwrap());
        assert!(
            device_grant(&json!({"access_token":"forever"}), "app", 50)
                .unwrap()
                .is_none()
        );
        assert!(device_grant(&json!({"expires_in":28800}), "app", 50).is_err());
    }

    #[test]
    fn device_refresh_rotates_both_tokens_and_keeps_account_binding() {
        let auth: Session = serde_json::from_value(json!({
            "account":"github-17", "token":"first",
            "device":{"client_id":"app","refresh_token":"old","expires_at":1}
        }))
        .unwrap();
        assert!(refresh_due(&auth).unwrap());
        let reply = json!({"access_token":"second","refresh_token":"rotated","expires_in":28800});
        let issued = now().unwrap();
        let updated = renewed_session(&auth, &reply, issued).unwrap();
        let saved: Session =
            serde_json::from_slice(&serde_json::to_vec(&updated).unwrap()).unwrap();
        assert_eq!(saved.account, auth.account);
        assert_eq!(saved.token, "second");
        assert!(!saved.create_repo && !refresh_due(&saved).unwrap());
        let grant = saved.device.unwrap();
        assert_eq!(grant.refresh_token, "rotated");
        assert_eq!(grant.client_id, "app");
        assert_eq!(grant.expires_at, issued + 28800);
        assert!(renewed_session(&auth, &json!({"error":"bad_refresh_token"}), issued).is_err());
    }
    #[test]
    fn token_login_refuses_classic_and_malformed_tokens_without_network() {
        let http = client().unwrap();
        assert!(token_login(&http, "ghp_example").is_err());
        assert!(token_login(&http, "github_pat_invalid token").is_err());
    }
    #[test]
    fn refuses_public_forks_or_another_owner() {
        let mut repo = json!({"name":REPO,"owner":{"id":17},"visibility":"private","private":true,"fork":false});
        assert!(verify_repo(&repo, "github-17").is_ok());
        assert!(verify_repo(&repo, "github-18").is_err());
        repo["fork"] = json!(true);
        assert!(verify_repo(&repo, "github-17").is_err());
        repo["fork"] = json!(false);
        repo["visibility"] = json!("public");
        assert!(verify_repo(&repo, "github-17").is_err());
        repo["visibility"] = json!("private");
        repo["private"] = json!(false);
        assert!(verify_repo(&repo, "github-17").is_err());
    }
}
