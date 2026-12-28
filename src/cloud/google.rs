use super::*;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use rand::{RngCore, rngs::OsRng};
use reqwest::Url;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::time::Instant;

const API: &str = "https://www.googleapis.com/drive/v3";
const UPLOAD: &str = "https://www.googleapis.com/upload/drive";
const TOKEN: &str = "https://oauth2.googleapis.com/token";

fn credentials() -> Result<(String, String)> {
    Ok((
        setting(
            "NOTEWIZ_GOOGLE_CLIENT_ID",
            option_env!("NOTEWIZ_GOOGLE_CLIENT_ID"),
        )?,
        setting(
            "NOTEWIZ_GOOGLE_CLIENT_SECRET",
            option_env!("NOTEWIZ_GOOGLE_CLIENT_SECRET"),
        )?,
    ))
}

fn nonce() -> String {
    let mut random = [0_u8; 32];
    OsRng.fill_bytes(&mut random);
    URL_SAFE_NO_PAD.encode(random)
}

fn parse_callback(line: &str, state: &str) -> Option<Result<String>> {
    let mut parts = line.split_whitespace();
    if parts.next() != Some("GET") {
        return None;
    }
    let path = parts.next()?.strip_prefix("/?")?;
    let url = Url::parse(&format!("http://127.0.0.1/?{path}")).ok()?;
    let param = |key: &str| {
        url.query_pairs()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.into_owned())
    };
    if param("state")?.as_str() != state {
        return None;
    }
    Some(
        param("code")
            .filter(|c| !c.is_empty())
            .context("Google login cancelled or denied"),
    )
}

fn callback(listener: TcpListener, state: &str) -> Result<String> {
    listener.set_nonblocking(true)?;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(300) {
        let mut stream = match listener.accept() {
            Ok((s, _)) => s,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        stream.set_nonblocking(false)?;
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        let mut line = String::new();
        if BufReader::new((&stream).take(8192))
            .read_line(&mut line)
            .is_err()
        {
            continue;
        }
        if let Some(result) = parse_callback(&line, state) {
            let _=stream.write_all(b"HTTP/1.1 200 OK\r\nCache-Control: no-store\r\nContent-Type: text/plain\r\nConnection: close\r\n\r\nReturn to NoteWiz to check sign-in. You can close this tab.");
            return result;
        }
        let _ = stream.write_all(
            b"HTTP/1.1 400 Bad Request\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
        );
    }
    bail!("Google login timed out. Start sign-in again.")
}

fn identity(client: &Client, token: &str) -> Result<String> {
    let info: Value = checked(
        client
            .get(format!("{API}/about"))
            .query(&[("fields", "user(permissionId)")])
            .bearer_auth(token)
            .send()?,
    )?
    .json()?;
    Ok(format!("google-{}", string(&info["user"], "permissionId")?))
}

pub(super) fn login(client: &Client, status: impl Fn(String)) -> Result<Session> {
    let (id, secret) = credentials()?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let redirect = format!("http://{}/", listener.local_addr()?);
    let verifier = nonce();
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let state = nonce();
    let url = Url::parse_with_params(
        "https://accounts.google.com/o/oauth2/v2/auth",
        &[
            ("client_id", id.as_str()),
            ("redirect_uri", &redirect),
            ("response_type", "code"),
            ("scope", "https://www.googleapis.com/auth/drive.appdata"),
            ("prompt", "consent select_account"),
            ("access_type", "offline"),
            ("state", &state),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
        ],
    )?;
    status("Complete Google sign-in in your browser.".into());
    webbrowser::open(url.as_str())
        .map_err(|_| anyhow::anyhow!("Could not open your browser for Google login"))?;
    let code = callback(listener, &state)?;
    let data: Value = checked(
        client
            .post(TOKEN)
            .form(&[
                ("client_id", id.as_str()),
                ("client_secret", &secret),
                ("code", &code),
                ("code_verifier", &verifier),
                ("redirect_uri", &redirect),
                ("grant_type", "authorization_code"),
            ])
            .send()?,
    )?
    .json()?;
    let account = identity(client, string(&data, "access_token")?)?;
    Ok(Session {
        account,
        token: string(&data, "refresh_token")?.to_owned(),
        create_repo: false,
        device: None,
    })
}

// Drop the short-lived access token when the sync worker exits.
struct Access {
    session: [u8; 32],
    valid_until: Instant,
    token: String,
}
thread_local! {
    static ACCESS:RefCell<Option<Access>>=const{RefCell::new(None)};
}

fn cached(session: [u8; 32]) -> Option<String> {
    ACCESS.with_borrow(|saved| {
        saved
            .as_ref()
            .filter(|s| s.session == session && s.valid_until > Instant::now())
            .map(|s| s.token.clone())
    })
}

fn access(client: &Client, auth: &Session) -> Result<String> {
    let session: [u8; 32] = Sha256::digest(serde_json::to_vec(auth)?).into();
    if let Some(token) = cached(session) {
        return Ok(token);
    }
    let (id, secret) = credentials()?;
    let response = client
        .post(TOKEN)
        .form(&[
            ("client_id", id.as_str()),
            ("client_secret", &secret),
            ("refresh_token", &auth.token),
            ("grant_type", "refresh_token"),
        ])
        .send()?;
    ensure!(
        response.status().as_u16() != 400,
        "Google login expired or configuration changed. Sign in again."
    );
    let data: Value = checked(response)?.json()?;
    let token = string(&data, "access_token")?;
    ensure!(
        identity(client, token)? == auth.account,
        "Wrong Google account. Sign in again."
    );
    let lifetime = data["expires_in"]
        .as_u64()
        .unwrap_or(0)
        .min(3600)
        .saturating_sub(60);
    ACCESS.set(Some(Access {
        session,
        valid_until: Instant::now() + Duration::from_secs(lifetime),
        token: token.to_owned(),
    }));
    Ok(token.to_owned())
}

fn create_file(client: &Client, token: &str, name: &str, mime: &str, text: &str) -> Result<String> {
    let boundary = nonce();
    let meta = json!({"name":name,"parents":["appDataFolder"],"mimeType":mime});
    let body = format!(
        "--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{meta}\r\n--{boundary}\r\nContent-Type: {mime}\r\n\r\n{text}\r\n--{boundary}--\r\n"
    );
    let uploaded: Value = checked(
        client
            .post(format!("{UPLOAD}/v3/files?uploadType=multipart"))
            .bearer_auth(token)
            .header(
                "Content-Type",
                format!("multipart/related; boundary={boundary}"),
            )
            .body(body)
            .send()?,
    )?
    .json()?;
    Ok(string(&uploaded, "id")?.to_owned())
}

fn block_name(id: &str) -> String {
    format!("notewiz-block-{id}")
}

// Drive may return fewer files than requested alongside a continuation token.
// Never treat an incomplete search as permission to create a new manifest.
fn collect_files(
    mut page: impl FnMut(Option<&str>) -> Result<Value>,
    limit: usize,
) -> Result<Vec<Value>> {
    let mut files = Vec::new();
    let mut next = None;
    for _ in 0..32 {
        let mut list = page(next.as_deref())?;
        ensure!(
            list["incompleteSearch"] != true,
            "Incomplete Google Drive search. Retry sync."
        );
        let items = list["files"]
            .as_array_mut()
            .context("Incomplete Google Drive listing")?;
        files.append(items);
        if files.len() >= limit || list["nextPageToken"].is_null() {
            return Ok(files);
        }
        let token = string(&list, "nextPageToken")?;
        ensure!(
            next.as_deref() != Some(token),
            "Repeated Drive page. Retry sync."
        );
        next = Some(token.to_owned());
    }
    bail!("Incomplete Google Drive listing. Retry sync.")
}

fn files_named(client: &Client, token: &str, name: &str, limit: usize) -> Result<Vec<Value>> {
    let query = format!("name = '{name}' and trashed = false");
    let size = limit.to_string();
    collect_files(
        |page| {
            let mut request = client
                .get(format!("{API}/files"))
                .bearer_auth(token)
                .query(&[
                    ("spaces", "appDataFolder"),
                    ("q", query.as_str()),
                    ("fields", "nextPageToken,incompleteSearch,files(id)"),
                    ("pageSize", size.as_str()),
                ]);
            if let Some(page) = page {
                request = request.query(&[("pageToken", page)]);
            }
            Ok(checked(request.send()?)?.json()?)
        },
        limit,
    )
}

// Unlike the mutable manifest, simultaneous creates with the same digest
// may have two file IDs. Only the exact bytes matching the digest are accepted.
fn block(client: &Client, token: &str, id: &str) -> Result<Option<String>> {
    let items = files_named(client, token, &block_name(id), 10)?;
    if items.is_empty() {
        return Ok(None);
    }
    matching_copy(&items, id, |file_id| {
        let response = client
            .get(format!("{API}/files/{file_id}"))
            .query(&[("alt", "media")])
            .bearer_auth(token)
            .send()?;
        if response.status().as_u16() == 404 {
            return Ok(None);
        }
        Ok(Some(read_bounded(checked(response)?, OBJECT_LIMIT)?))
    })
    .map(Some)
}

fn matching_copy(
    items: &[Value],
    id: &str,
    mut read: impl FnMut(&str) -> Result<Option<String>>,
) -> Result<String> {
    for item in items {
        let file_id = string(item, "id")?;
        ensure!(
            file_id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')),
            "Invalid Google file ID"
        );
        if let Some(data) = read(file_id)?
            && verify_block(id, &data).is_ok()
        {
            return Ok(data);
        }
    }
    bail!("Google block failed integrity verification. Retry sync.")
}

pub(super) fn get_object(client: &Client, auth: &Session, id: &str) -> Result<String> {
    retry(|| {
        let token = access(client, auth)?;
        block(client, &token, id)?.ok_or_else(|| Transient(reqwest::StatusCode::NOT_FOUND).into())
    })
}

pub(super) fn put_object(client: &Client, auth: &Session, id: &str, text: &str) -> Result<()> {
    retry(|| {
        let token = access(client, auth)?;
        if block(client, &token, id)?.is_none() {
            create_file(
                client,
                &token,
                &block_name(id),
                "application/octet-stream",
                text,
            )?;
        }
        Ok(())
    })
}

// Drive allows duplicate filenames. Refuse an ambiguous vault rather than picking a winner.
fn file(client: &Client, token: &str) -> Result<Option<(String, String)>> {
    let files = files_named(client, token, "notewiz-v1.json", 2)?;
    ensure!(
        files.len() <= 1,
        "Multiple Google snapshots found. Sync stopped to protect both copies."
    );
    let Some(item) = files.first() else {
        return Ok(None);
    };
    let id = string(item, "id")?;
    ensure!(
        id.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')),
        "Invalid Google file ID"
    );
    // Drive v2 exposes the file entity tag used by conditional media updates.
    let metadata: Value = checked(
        client
            .get(format!("https://www.googleapis.com/drive/v2/files/{id}"))
            .bearer_auth(token)
            .query(&[("fields", "etag")])
            .send()?,
    )?
    .json()?;
    let etag = string(&metadata, "etag")?;
    ensure!(etag != "*", "Invalid Drive entity tag");
    Ok(Some((id.to_owned(), etag.to_owned())))
}

pub(super) fn download(client: &Client, auth: &Session) -> Result<(Option<String>, String)> {
    let token = access(client, auth)?;
    let Some((id, etag)) = file(client, &token)? else {
        return Ok((None, String::new()));
    };
    let response = client
        .get(format!("{API}/files/{id}"))
        .query(&[("alt", "media")])
        .bearer_auth(&token)
        .send()?;
    let text = read_snapshot(checked(response)?)?;
    ensure!(
        file(client, &token)?.as_ref() == Some(&(id.clone(), etag.clone())),
        "Google snapshot changed. Retry sync."
    );
    Ok((Some(text), serde_json::to_string(&(id, etag))?))
}

pub(super) fn upload(client: &Client, auth: &Session, text: &str, version: &str) -> Result<()> {
    let token = access(client, auth)?;
    let current = file(client, &token)?;
    if version.is_empty() {
        ensure!(
            current.is_none(),
            "A Google snapshot now exists. Retry sync."
        );
        let new_id = create_file(client, &token, "notewiz-v1.json", "application/json", text)?;
        ensure!(
            file(client, &token)?.is_some_and(|(id, _)| id == new_id),
            "Confirm Google snapshot by syncing again."
        );
    } else {
        let expected: (String, String) = serde_json::from_str(version)?;
        ensure!(
            current.as_ref() == Some(&expected),
            "Google snapshot changed. Retry sync."
        );
        let (id, etag) = expected;
        checked(
            client
                .put(format!("{UPLOAD}/v2/files/{id}?uploadType=media"))
                .bearer_auth(&token)
                .header("If-Match", etag)
                .header("Content-Type", "application/json")
                .body(text.to_owned())
                .send()?,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drive_search_follows_empty_pages_and_detects_duplicates() {
        let files = collect_files(
            |token| {
                Ok(match token {
                    None => json!({"files":[],"nextPageToken":"a"}),
                    Some("a") => json!({"files":[{"id":"one"}],"nextPageToken":"b"}),
                    Some("b") => json!({"files":[{"id":"two"}]}),
                    _ => panic!("unexpected page"),
                })
            },
            2,
        )
        .unwrap();
        assert_eq!(files, [json!({"id":"one"}), json!({"id":"two"})]);
        assert!(collect_files(|_| Ok(json!({"files":[],"incompleteSearch":true})), 2).is_err());
        assert!(collect_files(|_| Ok(json!({"files":[],"nextPageToken":"a"})), 2).is_err());
    }

    #[test]
    fn caches_access_only_for_current_session_until_expiry() {
        ACCESS.set(Some(Access {
            session: [1; 32],
            token: "example".into(),
            valid_until: Instant::now() + Duration::from_secs(60),
        }));
        assert_eq!(cached([1; 32]).as_deref(), Some("example"));
        assert_eq!(cached([2; 32]), None);
        ACCESS.with_borrow_mut(|saved| saved.as_mut().unwrap().valid_until = Instant::now());
        assert_eq!(cached([1; 32]), None);
        ACCESS.set(None);
    }

    #[test]
    fn duplicate_creations_resolve_only_to_matching_bytes() {
        let files = [json!({"id":"first"}), json!({"id":"second"})];
        let digest = format!("{:x}", Sha256::digest("expected"));
        let valid = matching_copy(&files, &digest, |id| {
            Ok(Some(
                if id == "first" { "wrong" } else { "expected" }.to_owned(),
            ))
        })
        .unwrap();
        assert_eq!(valid, "expected");
        assert!(matching_copy(&files, &digest, |_| Ok(Some("wrong".to_owned()))).is_err());
        assert!(matching_copy(&files, &digest, |_| Ok(None)).is_err());
    }
    #[test]
    fn only_accept_expected_loopback_response() {
        assert!(parse_callback("GET /?state=wrong&code=x HTTP/1.1", "abc").is_none());
        assert!(parse_callback("GET /?code=x HTTP/1.1", "abc").is_none());
        assert!(
            parse_callback("GET /?state=abc&error=access_denied HTTP/1.1", "abc")
                .unwrap()
                .is_err()
        );
        assert_eq!(
            parse_callback("GET /?state=abc&code=x%2By HTTP/1.1", "abc")
                .unwrap()
                .unwrap(),
            "x+y"
        );
        assert_eq!(nonce().len(), 43);
    }
}
