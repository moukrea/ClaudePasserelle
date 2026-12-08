//! The journal: what the daemon and the app did, and above all what failed,
//! kept in the state folder so a problem can be read after the fact.
//!
//! - `logs/daemon.log`: the proxy (each request, and the body of each error it
//!   answered), the control socket (each call that failed or reported a
//!   failure), syncs, probes, refreshes, panics.
//! - `logs/app.log`: the window: failed control calls, JavaScript errors and
//!   the error toasts the person saw.
//!
//! Each file rolls over at [`MAX_BYTES`] and keeps [`KEEP`] older files.
//! Every line goes through [`redact`] first: keys, tokens and secrets never
//! reach the disk.

use serde_json::Value;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, Layer};

/// Size at which a log file rolls over.
pub const MAX_BYTES: u64 = 8 * 1024 * 1024;
/// Rolled files kept next to the live one (`.1` is the newest).
pub const KEEP: usize = 3;
/// The longest body or result a line carries.
const MAX_FIELD: usize = 4000;

/// Which process writes: each has its own file, so two processes never
/// rotate the same one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Component {
    Daemon,
    App,
}

impl Component {
    pub fn file_name(self) -> &'static str {
        match self {
            Self::Daemon => "daemon.log",
            Self::App => "app.log",
        }
    }
}

/// The log file a component writes.
pub fn file(paths: &crate::paths::Paths, component: Component) -> PathBuf {
    paths.logs_dir().join(component.file_name())
}

/// Sets up tracing: the terminal (when there is one) and the component's file.
/// `RUST_LOG` overrides the level of both; the file defaults to `info` for
/// Claude Passerelle and `warn` for everything else.
pub fn init(paths: &crate::paths::Paths, component: Component, stderr: bool) {
    let filter = || {
        EnvFilter::try_from_default_env().unwrap_or_else(|_| {
            EnvFilter::new("warn,passerelle=info,passerelle_core=info,passerelle_app=info")
        })
    };
    let file_layer = Rolling::open(&file(paths, component)).map(|writer| {
        tracing_subscriber::fmt::layer()
            .with_ansi(false)
            .with_target(true)
            .with_writer(writer)
            .with_filter(filter())
    });
    let stderr_layer = stderr.then(|| {
        tracing_subscriber::fmt::layer()
            .with_target(false)
            .with_writer(std::io::stderr)
            .with_filter(filter())
    });
    let _ = tracing_subscriber::registry()
        .with(file_layer)
        .with(stderr_layer)
        .try_init();
    install_panic_hook();
    tracing::info!(
        version = crate::VERSION,
        os = std::env::consts::OS,
        pid = std::process::id(),
        "{} started",
        match component {
            Component::Daemon => "daemon",
            Component::App => "app",
        }
    );
}

/// A panic lands in the log with where it happened, then runs the default hook.
fn install_panic_hook() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let backtrace = std::backtrace::Backtrace::force_capture();
            tracing::error!(target: "passerelle::panic", "panic: {info}\n{backtrace}");
            previous(info);
        }));
    });
}

/// The control calls the window makes every few seconds: only their failures
/// are worth a line.
fn polled(method: &str) -> bool {
    matches!(
        method,
        "state" | "hosts.list" | "hosts.presets" | "catalog.list" | "tiers.get" | "proxy.status"
    ) || method.starts_with("usage.")
        || method.ends_with(".get")
        || method.ends_with(".list")
        || method.ends_with(".status")
}

/// Runs a control call and logs it: failures always (with the redacted
/// parameters), results that report a failure inside (`ok: false`, an
/// `error`), and every call that changes something.
pub async fn control<F>(method: &str, params: &Value, call: F) -> anyhow::Result<Value>
where
    F: std::future::Future<Output = anyhow::Result<Value>>,
{
    let started = Instant::now();
    let out = call.await;
    let ms = started.elapsed().as_millis() as u64;
    match &out {
        Err(e) => tracing::warn!(
            target: "passerelle::control",
            method,
            ms,
            params = %clip(&redact_json(params).to_string()),
            "control call failed: {}",
            redact(&format!("{e:#}"))
        ),
        Ok(result) if reports_failure(result) => tracing::warn!(
            target: "passerelle::control",
            method,
            ms,
            params = %clip(&redact_json(params).to_string()),
            result = %clip(&redact_json(result).to_string()),
            "control call reported a failure"
        ),
        Ok(_) if !polled(method) => tracing::info!(
            target: "passerelle::control",
            method,
            ms,
            params = %clip(&redact_json(params).to_string()),
            "control call"
        ),
        Ok(_) => {}
    }
    out
}

/// Whether a result says, inside, that something did not work: `ok: false`
/// or an `error` at the top, or in one of its `results`.
fn reports_failure(value: &Value) -> bool {
    let failed = |v: &Value| {
        v.get("ok").and_then(Value::as_bool) == Some(false)
            || v.get("error").is_some_and(|e| !e.is_null() && e != "")
    };
    failed(value)
        || value
            .get("results")
            .and_then(Value::as_array)
            .is_some_and(|items| items.iter().any(failed))
}

/// Cuts a field to [`MAX_FIELD`] characters.
pub fn clip(text: &str) -> String {
    if text.chars().count() <= MAX_FIELD {
        return text.to_string();
    }
    let mut out: String = text.chars().take(MAX_FIELD).collect();
    out.push_str("… (cut)");
    out
}

/// Object keys whose value is a secret, whatever it looks like.
fn secret_key(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    // Not `key` alone: a model's catalog key travels under that name.
    [
        "api_key",
        "apikey",
        "token",
        "secret",
        "password",
        "authorization",
        "cookie",
        "bundle",
        "verifier",
        "code_verifier",
        "device_code",
        "credential",
    ]
    .iter()
    .any(|s| key == *s)
        || key.ends_with("_key")
        || key.ends_with("_token")
        || key.ends_with("_secret")
        || key.ends_with("password")
}

/// A JSON value with every secret field masked and every string redacted.
pub fn redact_json(value: &Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| {
                    let masked = if secret_key(k) && !v.is_null() && v != &Value::Bool(false) {
                        Value::String("<redacted>".into())
                    } else {
                        redact_json(v)
                    };
                    (k.clone(), masked)
                })
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(redact_json).collect()),
        Value::String(s) => Value::String(redact(s)),
        other => other.clone(),
    }
}

/// Text with what looks like a credential masked: bearer values, the usual
/// key prefixes, JWTs, Google tokens and client secrets, and the values of
/// `key=`/`token=` style pairs.
pub fn redact(text: &str) -> String {
    static PREFIXES: &[&str] = &[
        "sk-",
        "sk_",
        "pk-",
        "rk-",
        "xai-",
        "gsk_",
        "ghp_",
        "gho_",
        "ghu_",
        "github_pat_",
        "glpat-",
        "ya29.",
        "1//",
        "GOCSPX-",
        "AIza",
        "eyJ",
        "csk-",
        "nvapi-",
        "hf_",
        "r8_",
        "fw_",
    ];
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    let token_char =
        |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/' | b'+' | b'=');
    while i < bytes.len() {
        let rest = &text[i..];
        // `Bearer <value>` and `Basic <value>`.
        let scheme = ["Bearer ", "bearer ", "Basic ", "basic "]
            .iter()
            .find(|s| rest.starts_with(**s));
        if let Some(scheme) = scheme {
            out.push_str(scheme);
            let start = i + scheme.len();
            let end = start
                + bytes[start..]
                    .iter()
                    .take_while(|b| token_char(**b))
                    .count();
            if end > start {
                out.push_str("<redacted>");
            }
            i = end;
            continue;
        }
        // A known prefix at a word start, followed by a long token.
        let at_start = i == 0 || !token_char(bytes[i - 1]);
        if at_start {
            if let Some(prefix) = PREFIXES.iter().find(|p| rest.starts_with(**p)) {
                let len = bytes[i..].iter().take_while(|b| token_char(**b)).count();
                if len >= prefix.len() + 12 {
                    out.push_str(prefix);
                    out.push_str("<redacted>");
                    i += len;
                    continue;
                }
            }
            // `"access_token":"…"`, `api_key=…` and the like.
            if let Some(value_start) = secret_pair(rest) {
                out.push_str(&rest[..value_start]);
                let quoted = rest.as_bytes().get(value_start) == Some(&b'"');
                let body = value_start + usize::from(quoted);
                let len = rest.as_bytes()[body..]
                    .iter()
                    .take_while(|b| if quoted { **b != b'"' } else { token_char(**b) })
                    .count();
                if len >= 8 {
                    if quoted {
                        out.push('"');
                    }
                    out.push_str("<redacted>");
                    i += body + len;
                    continue;
                }
            }
        }
        let ch = rest.chars().next().expect("char");
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// A `name<sep>value` pair whose name says secret: where its value starts
/// (on its opening quote, if any).
fn secret_pair(text: &str) -> Option<usize> {
    let quoted_name = text.starts_with('"');
    let name_start = usize::from(quoted_name);
    let name_len = text.as_bytes()[name_start..]
        .iter()
        .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_' || **b == b'-')
        .count();
    if name_len == 0 {
        return None;
    }
    let name = &text[name_start..name_start + name_len];
    if !secret_key(&name.replace('-', "_")) {
        return None;
    }
    let mut at = name_start + name_len + usize::from(quoted_name);
    let rest = text.as_bytes();
    while rest.get(at) == Some(&b' ') {
        at += 1;
    }
    if !matches!(rest.get(at), Some(b'=') | Some(b':')) {
        return None;
    }
    at += 1;
    while rest.get(at) == Some(&b' ') {
        at += 1;
    }
    Some(at)
}

/// The last `lines` lines of a component's log (newest file only), with
/// `errors_only` keeping WARN and ERROR lines.
pub fn tail(
    paths: &crate::paths::Paths,
    component: Component,
    lines: usize,
    errors_only: bool,
) -> Vec<String> {
    let text = std::fs::read_to_string(file(paths, component)).unwrap_or_default();
    let kept: Vec<&str> = text
        .lines()
        .filter(|line| !errors_only || line.contains(" WARN ") || line.contains(" ERROR "))
        .collect();
    kept[kept.len().saturating_sub(lines)..]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

/// A file that rolls over past [`MAX_BYTES`]; every write is redacted.
#[derive(Clone)]
struct Rolling {
    inner: Arc<Mutex<RollingFile>>,
}

struct RollingFile {
    max: u64,
    path: PathBuf,
    file: File,
    size: u64,
}

impl Rolling {
    fn open(path: &Path) -> Option<Self> {
        Self::open_capped(path, MAX_BYTES)
    }

    fn open_capped(path: &Path, max: u64) -> Option<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).ok()?;
        }
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .ok()?;
        let size = file.metadata().map(|m| m.len()).unwrap_or(0);
        Some(Self {
            inner: Arc::new(Mutex::new(RollingFile {
                max,
                path: path.to_path_buf(),
                file,
                size,
            })),
        })
    }
}

impl RollingFile {
    fn roll(&mut self) {
        for n in (1..KEEP).rev() {
            let from = rolled(&self.path, n);
            if from.exists() {
                let _ = std::fs::rename(&from, rolled(&self.path, n + 1));
            }
        }
        let _ = self.file.flush();
        let _ = std::fs::rename(&self.path, rolled(&self.path, 1));
        if let Ok(file) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
        {
            self.file = file;
            self.size = 0;
        }
    }
}

fn rolled(path: &Path, n: usize) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{n}"));
    path.with_file_name(name)
}

/// One event's bytes, written (redacted) when the formatter drops it.
pub struct RollingWriter {
    inner: Arc<Mutex<RollingFile>>,
    buf: Vec<u8>,
}

impl Write for RollingWriter {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        self.buf.extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Drop for RollingWriter {
    fn drop(&mut self) {
        if self.buf.is_empty() {
            return;
        }
        let text = redact(&String::from_utf8_lossy(&self.buf));
        if let Ok(mut file) = self.inner.lock() {
            if file.size + text.len() as u64 > file.max {
                file.roll();
            }
            if file.file.write_all(text.as_bytes()).is_ok() {
                file.size += text.len() as u64;
            }
        }
    }
}

impl<'a> MakeWriter<'a> for Rolling {
    type Writer = RollingWriter;

    fn make_writer(&'a self) -> Self::Writer {
        RollingWriter {
            inner: self.inner.clone(),
            buf: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn credentials_never_reach_the_line() {
        let jwt = format!(
            "{}.{}.{}",
            "eyJhbGciOiJIUzI1NiJ9", "eyJzdWIiOiIxMjM0NTY3ODkwIn0", "abcdefghijklmnop"
        );
        let line = format!(
            "auth Bearer abcdefghijklmnopqrstuvwxyz0123 key sk-or-v1-0123456789abcdef0123 jwt {jwt} \
             body {{\"access_token\":\"ya29_not_prefixed_but_named_0123\",\"model\":\"kimi-k3\"}} url ?api_key=0123456789abcdef&x=1"
        );
        let out = redact(&line);
        assert!(out.contains("Bearer <redacted>"), "{out}");
        assert!(out.contains("sk-<redacted>"), "{out}");
        assert!(!out.contains("eyJzdWIi"), "{out}");
        assert!(out.contains("\"access_token\":\"<redacted>\""), "{out}");
        assert!(out.contains("\"model\":\"kimi-k3\""), "{out}");
        assert!(out.contains("api_key=<redacted>"), "{out}");
        assert!(out.contains("&x=1"), "{out}");
    }

    #[test]
    fn ordinary_text_is_left_alone() {
        let line =
            "Grok Build /models HTTP 403 Forbidden: User does not have permission; token budget 12";
        assert_eq!(redact(line), line);
    }

    #[test]
    fn secret_fields_are_masked_in_json() {
        let params = json!({"id": "or-1", "api_key": "sk-or-v1-0123456789abcdef", "nested": {"refresh_token": "x"}, "enabled": true});
        let out = redact_json(&params);
        assert_eq!(out["api_key"], "<redacted>");
        assert_eq!(out["nested"]["refresh_token"], "<redacted>");
        assert_eq!(out["id"], "or-1");
        assert_eq!(out["enabled"], true);
    }

    #[test]
    fn a_result_with_a_failed_item_is_a_failure() {
        assert!(reports_failure(
            &json!({"results": [{"ok": true}, {"ok": false, "error": "401"}]})
        ));
        assert!(reports_failure(&json!({"ok": false})));
        assert!(!reports_failure(&json!({"ok": true, "error": null})));
    }

    #[test]
    fn the_file_rolls_over_and_keeps_a_few() {
        let dir = std::env::temp_dir().join(format!("passerelle-logs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("daemon.log");
        let rolling = Rolling::open_capped(&path, 4096).unwrap();
        let line = "x".repeat(1000);
        for _ in 0..40 {
            let mut w = rolling.make_writer();
            w.write_all(line.as_bytes()).unwrap();
            w.write_all(b"\n").unwrap();
        }
        assert!(path.exists());
        assert!(rolled(&path, 1).exists());
        assert!(!rolled(&path, KEEP + 1).exists());
        assert!(std::fs::metadata(&path).unwrap().len() <= 4096);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
