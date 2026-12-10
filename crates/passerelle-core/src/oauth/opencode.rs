//! The OpenCode account's own sign-in (Zen and Go).
//!
//! OpenCode's CLI signs in with a device flow against its console
//! (`https://opencode.ai/console`, public client `opencode-cli`) and keeps the
//! resulting access and refresh tokens in its own store: the `credential`
//! table of `opencode.db` (SQLite), or `auth.json` on older builds. Passerelle
//! adopts that credential, like it adopts the Antigravity CLI's session, and
//! refreshes it on the same endpoint the CLI uses.
//!
//! The account token is what bills the OpenCode plan: a plain API key is a
//! different thing, and Go refuses a request without `x-opencode-session`.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The public client the CLI registers for its device flow.
const CLIENT_ID: &str = "opencode-cli";
const DEFAULT_SERVER: &str = "https://opencode.ai/console";
/// The integration id the credential is stored under.
const INTEGRATION: &str = "opencode";

/// What the CLI holds: an account session, or an API key typed into it.
#[derive(Debug, Clone)]
pub enum Credential {
    OAuth(OpencodeTokens),
    Key(String),
}

/// The account session, as the CLI stores it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OpencodeTokens {
    pub access: String,
    pub refresh: Option<String>,
    /// Unix milliseconds, the unit the CLI stores.
    pub expires: Option<i64>,
    /// The console this account belongs to.
    pub server: Option<String>,
    #[serde(rename = "org_id")]
    pub org_id: Option<String>,
    #[serde(rename = "email")]
    pub email: Option<String>,
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// Where the CLI keeps its data, most likely first: `XDG_DATA_HOME` (what the
/// CLI uses on Linux), the platform defaults, then the old config folder.
fn data_dirs() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(dir) = std::env::var("OPENCODE_DATA_DIR") {
        if !dir.trim().is_empty() {
            out.push(PathBuf::from(dir));
        }
    }
    if let Ok(dir) = std::env::var("XDG_DATA_HOME") {
        if !dir.trim().is_empty() {
            out.push(Path::new(&dir).join("opencode"));
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let home = Path::new(&home);
        out.push(home.join(".local/share/opencode"));
        out.push(home.join("Library/Application Support/opencode"));
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        out.push(Path::new(&appdata).join("opencode"));
    }
    out
}

fn config_dirs() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(dir) = std::env::var("XDG_CONFIG_HOME") {
        if !dir.trim().is_empty() {
            out.push(Path::new(&dir).join("opencode"));
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        out.push(Path::new(&home).join(".config/opencode"));
    }
    out
}

/// The credential the OpenCode CLI already holds, with the place it came from.
pub fn cli_credential() -> Option<(Credential, &'static str)> {
    if let Ok(explicit) = std::env::var("PASSERELLE_OPENCODE_DB") {
        if let Some(found) = read_store(Path::new(&explicit)) {
            return Some(found);
        }
    }
    for dir in data_dirs() {
        if let Some(found) = read_store(&dir) {
            return Some(found);
        }
    }
    for dir in config_dirs() {
        let path = dir.join("auth.json");
        if let Some(found) = read_auth_file(&path) {
            return Some(found);
        }
    }
    None
}

fn read_store(dir: &Path) -> Option<(Credential, &'static str)> {
    let db = dir.join("opencode.db");
    if db.is_file() {
        if let Some(credential) = read_db(&db) {
            return Some((credential, "opencode.db"));
        }
    }
    read_auth_file(&dir.join("auth.json")).map(|(credential, _)| (credential, "auth.json"))
}

/// Read the account row out of the CLI's SQLite store. Read-only: Passerelle
/// never writes the CLI's database.
fn read_db(path: &Path) -> Option<Credential> {
    use rusqlite::{Connection, OpenFlags};
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;
    let _ = conn.busy_timeout(Duration::from_secs(2));
    let value: String = conn
        .query_row(
            "select value from credential where integration_id = ?1 \
             order by active desc, time_updated desc limit 1",
            [INTEGRATION],
            |row| row.get(0),
        )
        .ok()?;
    parse_credential(&value)
}

/// Older builds keep the same shape in `auth.json`, under the provider id.
fn read_auth_file(path: &Path) -> Option<(Credential, &'static str)> {
    let text = std::fs::read_to_string(path).ok()?;
    let value: Value = serde_json::from_str(&text).ok()?;
    let entry = value.get(INTEGRATION).unwrap_or(&value);
    parse_credential(&entry.to_string()).map(|credential| (credential, "auth.json"))
}

/// Both stores hold `{"type":"oauth","access":…,"refresh":…,"expires":…,
/// "metadata":{"server":…,"orgID":…}}`, or `{"type":"api","key":…}`.
fn parse_credential(text: &str) -> Option<Credential> {
    let value: Value = serde_json::from_str(text).ok()?;
    match value.get("type").and_then(Value::as_str) {
        Some("api") => {
            let key = value.get("key")?.as_str()?.trim().to_string();
            (!key.is_empty()).then_some(Credential::Key(key))
        }
        Some("oauth") => {
            let access = value.get("access")?.as_str()?.trim().to_string();
            if access.is_empty() {
                return None;
            }
            let metadata = value.get("metadata").cloned().unwrap_or(Value::Null);
            let text_of = |name: &str| {
                metadata
                    .get(name)
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .filter(|s| !s.trim().is_empty())
            };
            Some(Credential::OAuth(OpencodeTokens {
                access,
                refresh: value
                    .get("refresh")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .filter(|s| !s.is_empty()),
                expires: value.get("expires").and_then(Value::as_i64),
                server: text_of("server"),
                org_id: text_of("orgID").or_else(|| text_of("org_id")),
                email: text_of("email"),
            }))
        }
        _ => None,
    }
}

fn server(tokens: &OpencodeTokens) -> String {
    tokens
        .server
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_SERVER)
        .trim_end_matches('/')
        .to_string()
}

/// Exchange the refresh token on the same endpoint the CLI uses.
pub async fn refresh(client: &reqwest::Client, tokens: &OpencodeTokens) -> Result<OpencodeTokens> {
    let refresh = tokens
        .refresh
        .as_deref()
        .filter(|token| !token.is_empty())
        .context("no OpenCode refresh token; run `opencode` and sign in again")?;
    let response = client
        .post(format!("{}/auth/device/token", server(tokens)))
        .form(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh),
            ("client_id", CLIENT_ID),
        ])
        .header("accept", "application/json")
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .context("OpenCode token refresh")?;
    let status = response.status();
    let text = response.text().await.unwrap_or_default();
    if !status.is_success() {
        if text.contains("invalid_grant") {
            bail!("the OpenCode session was revoked; run `opencode` and sign in again");
        }
        bail!("OpenCode refresh HTTP {status}: {}", text.trim());
    }
    #[derive(Deserialize)]
    struct Refreshed {
        access_token: String,
        #[serde(default)]
        refresh_token: Option<String>,
        #[serde(default)]
        expires_in: Option<i64>,
        #[serde(default)]
        org_id: Option<String>,
    }
    let parsed: Refreshed =
        serde_json::from_str(&text).context("parse OpenCode refresh response")?;
    Ok(OpencodeTokens {
        access: parsed.access_token,
        refresh: parsed.refresh_token.or_else(|| tokens.refresh.clone()),
        expires: parsed
            .expires_in
            .map(|secs| now_ms() + secs.saturating_mul(1000))
            .or(tokens.expires),
        org_id: parsed.org_id.or_else(|| tokens.org_id.clone()),
        ..tokens.clone()
    })
}

/// A session within a minute of its expiry is refreshed first.
pub async fn ensure_fresh(
    client: &reqwest::Client,
    tokens: &OpencodeTokens,
) -> Result<OpencodeTokens> {
    let fresh = tokens
        .expires
        .is_none_or(|expires| expires > now_ms() + 60_000);
    if fresh {
        Ok(tokens.clone())
    } else {
        refresh(client, tokens).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_cli_store_shape() {
        let text = r#"{"type":"oauth","methodID":"device","refresh":"r1","access":"a1",
            "expires":1799334659123,"metadata":{"server":"https://opencode.ai/console",
            "orgID":"org_1","email":"me@example.com","accountID":"user_1"}}"#;
        let Credential::OAuth(tokens) = parse_credential(text).expect("parse") else {
            panic!("expected an oauth credential");
        };
        assert_eq!(tokens.access, "a1");
        assert_eq!(tokens.refresh.as_deref(), Some("r1"));
        assert_eq!(tokens.expires, Some(1_799_334_659_123));
        assert_eq!(
            tokens.server.as_deref(),
            Some("https://opencode.ai/console")
        );
        assert_eq!(tokens.org_id.as_deref(), Some("org_1"));
        assert_eq!(tokens.email.as_deref(), Some("me@example.com"));
        assert_eq!(server(&tokens), "https://opencode.ai/console");
    }

    #[test]
    fn reads_a_key_credential() {
        let credential = parse_credential(r#"{"type":"api","key":" sk-1 "}"#).expect("parse");
        assert!(matches!(credential, Credential::Key(key) if key == "sk-1"));
    }

    #[test]
    fn ignores_anything_else() {
        assert!(parse_credential(r#"{"type":"wellknown","token":"x"}"#).is_none());
        assert!(parse_credential(r#"{"type":"oauth","access":""}"#).is_none());
    }

    #[test]
    fn reads_the_account_out_of_a_cli_database() {
        let dir = std::env::temp_dir().join(format!("passerelle-oc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let db = dir.join("opencode.db");
        {
            let conn = rusqlite::Connection::open(&db).expect("open");
            conn.execute_batch(
                "create table credential (id text, integration_id text, label text, value text,
                   connector_id text, method_id text, active integer, time_created integer,
                   time_updated integer);",
            )
            .expect("schema");
            conn.execute(
                "insert into credential values ('c1','opencode','Personal',
                   '{\"type\":\"oauth\",\"access\":\"a1\",\"refresh\":\"r1\",\"expires\":1,
                     \"metadata\":{\"server\":\"https://opencode.ai/console\"}}',
                   null, null, 1, 0, 0)",
                [],
            )
            .expect("row");
        }
        let Credential::OAuth(tokens) = read_db(&db).expect("read") else {
            panic!("expected an oauth credential");
        };
        assert_eq!(tokens.access, "a1");
        assert_eq!(tokens.refresh.as_deref(), Some("r1"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
