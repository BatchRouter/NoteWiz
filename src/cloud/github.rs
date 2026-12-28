use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use reqwest::StatusCode;
use reqwest::blocking::RequestBuilder;
use serde_json::json;
use std::time::Instant;

const API: &str = "https://api.github.com";
const REPO: &str = "notewiz-vault";
const PATH: &str = "notes.json";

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
                .post("https://github.com/login/oauth/access_token")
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
                return restricted_login(client, token);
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
    let response = client
        .get(format!("{url}/contents/{PATH}"))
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
