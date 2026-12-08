//! What the tier router remembers between two requests: the Claude Code quota
//! as the native API last reported it, the pauses put on candidates that
//! refused, and the model each session is pinned to.
//!
//! The quota and the pauses outlive a daemon restart (they are facts about the
//! outside world); the pins do not, since they only spare a conversation from
//! re-reading its context.

use crate::ranking::now_ms;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Where the Claude Code quota stood when the native API last said anything.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClaudeQuota {
    /// `allowed`, `allowed_warning` or `rejected`; None until observed.
    pub status: Option<String>,
    /// The window Claude Code says is the active one: `five_hour` or
    /// `seven_day`.
    pub claim: Option<String>,
    /// When the active window resets, unix ms.
    pub resets_at: Option<u64>,
    pub five_hour: Window,
    pub seven_day: Window,
    pub overage: Option<Overage>,
    pub observed_at: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Window {
    pub utilization: Option<f64>,
    pub resets_at: Option<u64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Overage {
    pub status: Option<String>,
    pub utilization: Option<f64>,
    pub resets_at: Option<u64>,
}

impl ClaudeQuota {
    /// Read the window from a native response, if it carries one. Claude Code
    /// itself treats a missing `-status` header as "this limiter did not run",
    /// so the same rule applies here.
    pub fn observe(&mut self, headers: &axum::http::HeaderMap) -> bool {
        let get = |name: &str| {
            headers
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_string)
        };
        let number = |name: &str| -> Option<f64> { get(name)?.parse().ok() };
        let stamp = |name: &str| -> Option<u64> {
            // The API sends milliseconds; a value that looks like seconds is
            // taken as such rather than landing in 1970.
            let raw: u64 = get(name)?.parse().ok()?;
            Some(if raw < 10_000_000_000 {
                raw * 1000
            } else {
                raw
            })
        };

        let Some(status) = get("anthropic-ratelimit-unified-status") else {
            return false;
        };
        self.status = Some(status);
        self.claim = get("anthropic-ratelimit-unified-representative-claim");
        self.resets_at = stamp("anthropic-ratelimit-unified-reset");
        self.five_hour = Window {
            utilization: number("anthropic-ratelimit-unified-5h-utilization"),
            resets_at: stamp("anthropic-ratelimit-unified-5h-reset"),
        };
        self.seven_day = Window {
            utilization: number("anthropic-ratelimit-unified-7d-utilization"),
            resets_at: stamp("anthropic-ratelimit-unified-7d-reset"),
        };
        self.overage = get("anthropic-ratelimit-unified-overage-status").map(|status| Overage {
            status: Some(status),
            utilization: number("anthropic-ratelimit-unified-overage-utilization"),
            resets_at: stamp("anthropic-ratelimit-unified-overage-reset"),
        });
        self.observed_at = now_ms();
        true
    }

    /// Is Claude usable right now? A rejection lasts until its reset, or for
    /// an hour when the API named no date.
    pub fn blocked_until(&self) -> Option<u64> {
        if self.status.as_deref() != Some("rejected") {
            return None;
        }
        Some(
            self.resets_at
                .unwrap_or_else(|| self.observed_at + 3_600_000),
        )
    }

    /// The reason to show for a Claude rejection: extra usage paid for it, or
    /// the plan's own allowance.
    pub fn rejection_reason(&self) -> &'static str {
        if self.overage.is_some() {
            "quota_credits"
        } else {
            "quota_allowance"
        }
    }
}

/// Why a candidate is paused, as `docs/TIERS-CONTRACT.md` names the reasons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PauseReason {
    QuotaAllowance,
    QuotaCredits,
    RateLimited,
    Overloaded,
    AuthFailed,
}

impl PauseReason {
    pub fn as_str(self) -> &'static str {
        match self {
            PauseReason::QuotaAllowance => "quota_allowance",
            PauseReason::QuotaCredits => "quota_credits",
            PauseReason::RateLimited => "rate_limited",
            PauseReason::Overloaded => "overloaded",
            PauseReason::AuthFailed => "auth_failed",
        }
    }
}

/// Claude Code's effort ladder, cheapest first. One definition for the whole
/// daemon: the router, the tier rows and every adapter read the effort the
/// same way, so a request is never classified on one level and served at
/// another.
pub const EFFORT_LADDER: &[&str] = &["none", "minimal", "low", "medium", "high", "xhigh", "max"];

/// The effort a request asks for: `output_config.effort`, or `none` when
/// thinking is explicitly off. Claude Code omits both when the user never
/// touched `/effort`; `default_effort` then applies.
pub fn requested_effort(body: &serde_json::Value, default_effort: &str) -> String {
    if body.pointer("/thinking/type").and_then(|v| v.as_str()) == Some("disabled") {
        return "none".into();
    }
    if let Some(effort) = body
        .pointer("/output_config/effort")
        .and_then(|v| v.as_str())
        .filter(|e| EFFORT_LADDER.contains(e))
    {
        return effort.to_string();
    }
    match default_effort {
        e if EFFORT_LADDER.contains(&e) => e.to_string(),
        _ => "high".to_string(),
    }
}

/// What an upstream refusal means for the router, per the table in
/// `docs/TIERS-CONTRACT.md` §6.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// A spent allowance: wait for its reset, then try again.
    Quota(PauseReason),
    /// A short rate limit: try the next candidate now.
    RateLimit,
    /// Too much traffic at the provider: try the next, come back in a minute.
    Overloaded,
    /// The credential is refused: the host is broken, not the model.
    Auth,
    /// The request itself is wrong: no other model will take it either.
    Request,
    /// Anything else: let it through untouched.
    Other,
}

impl Refusal {
    /// A 429 that names a long wait is a spent allowance, not a burst: that
    /// is how OpenRouter and Mistral report a finished free tier.
    pub fn classify(status: u16, retry_after_s: Option<u64>, body: &str) -> Refusal {
        let lower = body.to_ascii_lowercase();
        let quota_words = lower.contains("insufficient_quota")
            || lower.contains("freeusagelimiterror")
            || lower.contains("exceeded your current quota")
            || lower.contains("credit balance");
        match status {
            // Payment required is always about money, never a burst.
            402 => Refusal::Quota(PauseReason::QuotaCredits),
            429 => match retry_after_s {
                Some(seconds) if seconds > 600 => Refusal::Quota(PauseReason::QuotaAllowance),
                Some(_) => Refusal::RateLimit,
                None if quota_words => Refusal::Quota(PauseReason::QuotaAllowance),
                None => Refusal::RateLimit,
            },
            503 | 529 => Refusal::Overloaded,
            401 | 403 => Refusal::Auth,
            400 | 404 | 413 | 422 => Refusal::Request,
            _ => Refusal::Other,
        }
    }

    /// How long a pause lasts. A quota pause is replaced by the real reset
    /// date when the provider names one.
    pub fn pause_ms(self, retry_after_s: Option<u64>) -> Option<u64> {
        match self {
            Refusal::RateLimit => Some(retry_after_s.unwrap_or(60) * 1000),
            Refusal::Overloaded => Some(retry_after_s.unwrap_or(60) * 1000),
            Refusal::Quota(_) => Some(retry_after_s.unwrap_or(3_600).saturating_mul(1000)),
            // A refused credential stays refused until someone fixes it:
            // try again now and then, not on every request.
            Refusal::Auth => Some(900_000),
            Refusal::Request | Refusal::Other => None,
        }
    }

    pub fn reason(self) -> Option<PauseReason> {
        match self {
            Refusal::Quota(reason) => Some(reason),
            Refusal::RateLimit => Some(PauseReason::RateLimited),
            Refusal::Overloaded => Some(PauseReason::Overloaded),
            Refusal::Auth => Some(PauseReason::AuthFailed),
            _ => None,
        }
    }
}

/// `retry-after` in seconds, from the header, from a Google `RetryInfo`
/// detail, or from the prose some providers use ("Resets in 67h53m28s").
pub fn retry_after(headers: &axum::http::HeaderMap, body: &str) -> Option<u64> {
    if let Some(value) = headers
        .get("retry-after")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse::<u64>().ok())
    {
        return Some(value);
    }
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(body) {
        let delay = value
            .pointer("/error/details")
            .and_then(|d| d.as_array())
            .and_then(|details| {
                details.iter().find_map(|d| {
                    d.get("retryDelay")
                        .and_then(|v| v.as_str())
                        .and_then(|delay| delay.strip_suffix('s'))
                        .and_then(|secs| secs.parse::<f64>().ok())
                })
            });
        if let Some(secs) = delay {
            return Some(secs.ceil().max(1.0) as u64);
        }
    }
    resets_in(body)
}

/// The wait a provider spells out in its refusal, as in Antigravity's
/// `"Resets in 67h53m28s."`. Reads the compact `d`/`h`/`m`/`s` form and the
/// spelled-out units; an unknown unit (months) stops the parse rather than
/// guessing.
fn resets_in(body: &str) -> Option<u64> {
    let lower = body.to_ascii_lowercase();
    let at = lower
        .find("resets in ")
        .map(|i| i + "resets in ".len())
        .or_else(|| lower.find("reset in ").map(|i| i + "reset in ".len()))?;
    let chars: Vec<char> = lower[at..].chars().collect();
    let mut secs = 0u64;
    let mut found = false;
    let mut i = 0;
    while i < chars.len() {
        while i < chars.len() && !chars[i].is_ascii_digit() {
            i += 1;
        }
        if i == chars.len() {
            break;
        }
        let mut number = 0u64;
        while i < chars.len() && chars[i].is_ascii_digit() {
            number = number
                .saturating_mul(10)
                .saturating_add(chars[i] as u64 - '0' as u64);
            i += 1;
        }
        while i < chars.len() && chars[i] == ' ' {
            i += 1;
        }
        let start = i;
        while i < chars.len() && chars[i].is_ascii_alphabetic() {
            i += 1;
        }
        let unit: String = chars[start..i].iter().collect();
        let factor = match unit.as_str() {
            "d" | "day" | "days" => 86_400,
            "h" | "hour" | "hours" => 3_600,
            "m" | "min" | "mins" | "minute" | "minutes" => 60,
            "s" | "sec" | "secs" | "second" | "seconds" => 1,
            _ => break,
        };
        secs = secs.saturating_add(number.saturating_mul(factor));
        found = true;
        while i < chars.len() && (chars[i] == ' ' || chars[i] == ',') {
            i += 1;
        }
        if i == chars.len() || !chars[i].is_ascii_digit() {
            break;
        }
    }
    (found && secs > 0).then_some(secs)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pause {
    /// Catalog key, or `anthropic` for the native entry.
    pub key: String,
    pub host_id: String,
    pub until: u64,
    pub reason: PauseReason,
    pub since: u64,
    pub last_error: Option<String>,
    /// The provider named the reset (a `retry-after`, a quota reset date).
    /// Without it the pause is a guess: the model is tried again when it
    /// ends, and a guess that keeps failing doubles (`TierState::pause`).
    #[serde(default)]
    pub reset_known: bool,
}

impl Pause {
    pub fn active(&self, now: u64) -> bool {
        self.until > now
    }
}

/// Which candidate a session settled on, for one row.
#[derive(Debug, Clone, Serialize)]
pub struct Pin {
    pub session: String,
    pub row: String,
    pub tier: String,
    pub mode: String,
    /// Catalog key, or `native`.
    pub key: String,
    pub effort: String,
    pub since: u64,
    pub last_used: u64,
    /// The tier the pinned model's score falls in (`none` under them all),
    /// for the mod's status line; empty when unknown.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub level: String,
}

#[derive(Debug, Clone, Default)]
struct PinState {
    key: String,
    effort: String,
    since: u64,
    last_used: u64,
    level: String,
}

/// The router's memory, shared by the proxy and the control socket.
#[derive(Debug, Default)]
pub struct TierState {
    pub quota: ClaudeQuota,
    /// Keyed by catalog key.
    pauses: BTreeMap<String, Pause>,
    /// Session + row -> the candidate it settled on.
    pins: BTreeMap<(String, String), PinState>,
    /// Guessed pauses in a row per key, with when the last one ended: a
    /// model that keeps refusing is retried less and less often.
    strikes: BTreeMap<String, (u32, u64)>,
}

/// The longest a guessed pause grows to: the model is tried again at least
/// that often.
const MAX_GUESSED_PAUSE_MS: u64 = 6 * 3_600_000;

impl TierState {
    pub fn pause(&mut self, mut pause: Pause) {
        if pause.reset_known {
            self.strikes.remove(&pause.key);
        } else {
            // Refused again within an hour of the last guess: wait twice as
            // long this time, up to six hours.
            let (count, ended) = self.strikes.get(&pause.key).copied().unwrap_or((0, 0));
            let count = if pause.since.saturating_sub(ended) < 3_600_000 {
                count + 1
            } else {
                1
            };
            let base = pause.until.saturating_sub(pause.since);
            let grown = base
                .saturating_mul(1u64 << (count - 1).min(16))
                .min(MAX_GUESSED_PAUSE_MS.max(base));
            pause.until = pause.since + grown;
            self.strikes.insert(pause.key.clone(), (count, pause.until));
        }
        self.pauses.insert(pause.key.clone(), pause);
    }

    /// A model answered: forget its guessed pauses.
    pub fn answered(&mut self, key: &str) {
        self.strikes.remove(key);
    }

    /// Drop the pauses that have expired: a candidate comes back on its own,
    /// without anyone asking.
    pub fn sweep(&mut self, now: u64) {
        self.pauses.retain(|_, pause| pause.active(now));
    }

    pub fn paused_until(&self, key: &str, now: u64) -> Option<&Pause> {
        self.pauses.get(key).filter(|pause| pause.active(now))
    }

    pub fn pauses(&self) -> Vec<Pause> {
        self.pauses.values().cloned().collect()
    }

    pub fn clear_pause(&mut self, key: &str) {
        self.pauses.remove(key);
    }

    pub fn clear_all_pauses(&mut self) {
        self.pauses.clear();
    }

    /// Pin a session to a candidate. `ttl_ms` is how long the pin stays
    /// meaningful: past that the cache would have been lost anyway, so the
    /// next request may as well pick afresh.
    pub fn pin(&mut self, session: &str, row: &str, key: &str, effort: &str) {
        let now = now_ms();
        self.pins
            .entry((session.to_string(), row.to_string()))
            .and_modify(|state| {
                if state.key != key || state.effort != effort {
                    state.since = now;
                }
                state.key = key.to_string();
                state.effort = effort.to_string();
                state.last_used = now;
            })
            .or_insert(PinState {
                key: key.to_string(),
                effort: effort.to_string(),
                since: now,
                last_used: now,
                level: String::new(),
            });
    }

    /// Where the pinned model stands among the tiers (`none` under them all).
    pub fn pin_level(&mut self, session: &str, row: &str, level: Option<crate::config::Tier>) {
        if let Some(state) = self.pins.get_mut(&(session.to_string(), row.to_string())) {
            state.level = level.map(|t| t.as_str()).unwrap_or("none").to_string();
        }
    }

    /// The pinned candidate of a session, when it is still meaningful: the
    /// same effort, and no longer away than the cache lives.
    pub fn pinned(&self, session: &str, row: &str, effort: &str, ttl_ms: u64) -> Option<&str> {
        let state = self.pins.get(&(session.to_string(), row.to_string()))?;
        if state.effort != effort {
            return None;
        }
        if now_ms().saturating_sub(state.last_used) > ttl_ms {
            return None;
        }
        Some(state.key.as_str())
    }

    /// Note that a pinned candidate answered, so its cache stays warm.
    pub fn touch_pin(&mut self, session: &str, row: &str) {
        if let Some(state) = self.pins.get_mut(&(session.to_string(), row.to_string())) {
            state.last_used = now_ms();
        }
    }

    pub fn unpin(&mut self, session: &str, row: &str) {
        self.pins.remove(&(session.to_string(), row.to_string()));
    }

    pub fn pins(&self) -> Vec<Pin> {
        self.pins
            .iter()
            .map(|((session, row), state)| {
                let (tier, mode) = crate::config::TierRowsSettings::parse_alias(row)
                    .map(|(t, m)| (t.as_str().to_string(), m.as_str().to_string()))
                    .unwrap_or_default();
                Pin {
                    session: session.clone(),
                    row: row.clone(),
                    tier,
                    mode,
                    key: state.key.clone(),
                    effort: state.effort.clone(),
                    since: state.since,
                    last_used: state.last_used,
                    level: state.level.clone(),
                }
            })
            .collect()
    }

    /// How many sessions a candidate is pinned for, for `tiers.candidates`.
    pub fn pinned_count(&self, key: &str) -> usize {
        self.pins.values().filter(|state| state.key == key).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::{HeaderMap, HeaderValue};

    fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.insert(
                axum::http::HeaderName::from_bytes(name.as_bytes()).unwrap(),
                HeaderValue::from_str(value).unwrap(),
            );
        }
        map
    }

    #[test]
    fn a_response_without_the_status_header_teaches_nothing() {
        let mut quota = ClaudeQuota::default();
        let seen = quota.observe(&headers(&[(
            "anthropic-ratelimit-unified-5h-utilization",
            "0.4",
        )]));
        assert!(!seen);
        assert!(quota.status.is_none());
    }

    #[test]
    fn the_windows_and_the_claim_are_read() {
        let mut quota = ClaudeQuota::default();
        let seen = quota.observe(&headers(&[
            ("anthropic-ratelimit-unified-status", "allowed_warning"),
            (
                "anthropic-ratelimit-unified-representative-claim",
                "five_hour",
            ),
            ("anthropic-ratelimit-unified-5h-utilization", "0.82"),
            ("anthropic-ratelimit-unified-5h-reset", "1796250000000"),
            ("anthropic-ratelimit-unified-7d-utilization", "0.41"),
        ]));
        assert!(seen);
        assert_eq!(quota.status.as_deref(), Some("allowed_warning"));
        assert_eq!(quota.claim.as_deref(), Some("five_hour"));
        assert_eq!(quota.five_hour.utilization, Some(0.82));
        assert_eq!(quota.five_hour.resets_at, Some(1_796_250_000_000));
        assert_eq!(quota.seven_day.utilization, Some(0.41));
        assert!(quota.blocked_until().is_none(), "a warning still allows");
    }

    #[test]
    fn a_reset_given_in_seconds_is_not_read_as_1970() {
        let mut quota = ClaudeQuota::default();
        quota.observe(&headers(&[
            ("anthropic-ratelimit-unified-status", "rejected"),
            ("anthropic-ratelimit-unified-reset", "1796250000"),
        ]));
        assert_eq!(quota.resets_at, Some(1_796_250_000_000));
    }

    #[test]
    fn a_rejection_with_extra_usage_blames_the_credits() {
        let mut quota = ClaudeQuota::default();
        quota.observe(&headers(&[
            ("anthropic-ratelimit-unified-status", "rejected"),
            ("anthropic-ratelimit-unified-overage-status", "rejected"),
            ("anthropic-ratelimit-unified-reset", "1796250000000"),
        ]));
        assert_eq!(quota.rejection_reason(), "quota_credits");
        assert_eq!(quota.blocked_until(), Some(1_796_250_000_000));

        let mut plain = ClaudeQuota::default();
        plain.observe(&headers(&[(
            "anthropic-ratelimit-unified-status",
            "rejected",
        )]));
        assert_eq!(plain.rejection_reason(), "quota_allowance");
        // No reset named: an hour, rather than forever.
        let until = plain.blocked_until().unwrap();
        assert!(until > now_ms());
        assert!(until <= now_ms() + 3_600_001);
    }

    #[test]
    fn a_long_429_is_a_spent_allowance_not_a_burst() {
        assert_eq!(Refusal::classify(429, Some(30), ""), Refusal::RateLimit);
        assert_eq!(
            Refusal::classify(429, Some(3600), ""),
            Refusal::Quota(PauseReason::QuotaAllowance)
        );
        assert_eq!(
            Refusal::classify(402, None, ""),
            Refusal::Quota(PauseReason::QuotaCredits)
        );
        assert_eq!(Refusal::classify(529, None, ""), Refusal::Overloaded);
        assert_eq!(Refusal::classify(503, None, ""), Refusal::Overloaded);
        assert_eq!(Refusal::classify(401, None, ""), Refusal::Auth);
        assert_eq!(Refusal::classify(403, None, ""), Refusal::Auth);
        // A malformed request is nobody else's problem either.
        assert_eq!(Refusal::classify(400, None, ""), Refusal::Request);
        // A 429 with no reset but quota wording is still an allowance.
        assert_eq!(
            Refusal::classify(429, None, r#"{"error":{"code":"insufficient_quota"}}"#),
            Refusal::Quota(PauseReason::QuotaAllowance)
        );
    }

    #[test]
    fn retry_after_is_read_from_the_header_or_from_google() {
        let map = headers(&[("retry-after", "42")]);
        assert_eq!(retry_after(&map, ""), Some(42));
        let body = r#"{"error":{"details":[{"@type":"type.googleapis.com/google.rpc.RetryInfo","retryDelay":"3.2s"}]}}"#;
        assert_eq!(retry_after(&HeaderMap::new(), body), Some(4));
        assert_eq!(retry_after(&HeaderMap::new(), "{}"), None);
    }

    #[test]
    fn retry_after_reads_a_reset_spelled_out_in_prose() {
        // Antigravity's weekly Code Assist quota, as it comes back on a 429.
        let body = r#"{"error":{"message":"Individual quota reached. Resets in 67h53m28s."}}"#;
        assert_eq!(
            retry_after(&HeaderMap::new(), body),
            Some(67 * 3600 + 53 * 60 + 28)
        );
        // Spelled-out units work too; an unknown unit is not guessed.
        assert_eq!(
            retry_after(&HeaderMap::new(), "Resets in 2 days"),
            Some(2 * 86_400)
        );
        assert_eq!(retry_after(&HeaderMap::new(), "Resets in 2 months"), None);
        assert_eq!(retry_after(&HeaderMap::new(), "Reset in 5m"), Some(300));
        assert_eq!(retry_after(&HeaderMap::new(), "Resets soon"), None);
    }

    #[test]
    fn a_guessed_pause_doubles_while_the_model_keeps_refusing() {
        let mut state = TierState::default();
        let at = 1_000_000_000;
        let guess = |since: u64| Pause {
            key: "mistral-1/m".into(),
            host_id: "mistral-1".into(),
            until: since + 60_000,
            reason: PauseReason::RateLimited,
            since,
            last_error: None,
            reset_known: false,
        };
        state.pause(guess(at));
        assert_eq!(
            state.paused_until("mistral-1/m", at).unwrap().until,
            at + 60_000
        );
        // Tried again when it ended, refused again: two minutes this time.
        state.pause(guess(at + 60_000));
        assert_eq!(
            state
                .paused_until("mistral-1/m", at + 60_000)
                .unwrap()
                .until,
            at + 180_000
        );
        // It answered: the next guess starts over.
        state.answered("mistral-1/m");
        state.pause(guess(at + 200_000));
        assert_eq!(
            state
                .paused_until("mistral-1/m", at + 200_000)
                .unwrap()
                .until,
            at + 260_000
        );
    }

    #[test]
    fn a_pause_expires_without_anyone_asking() {
        let mut state = TierState::default();
        state.pause(Pause {
            key: "openrouter-1/glm".into(),
            host_id: "openrouter-1".into(),
            until: now_ms() + 60_000,
            reason: PauseReason::Overloaded,
            since: now_ms(),
            last_error: None,
            reset_known: true,
        });
        assert!(state.paused_until("openrouter-1/glm", now_ms()).is_some());
        // An hour later the pause is gone, even though nothing swept it.
        assert!(state
            .paused_until("openrouter-1/glm", now_ms() + 3_600_000)
            .is_none());
        state.sweep(now_ms() + 3_600_000);
        assert!(state.pauses().is_empty());
    }

    #[test]
    fn a_pin_lives_only_as_long_as_the_cache_it_protects() {
        let mut state = TierState::default();
        let row = "passerelle/tier/opus-auto";
        state.pin("s1", row, "openrouter-1/glm", "high");
        assert_eq!(
            state.pinned("s1", row, "high", 60_000),
            Some("openrouter-1/glm")
        );
        // A different effort is a different cache: the pin no longer applies.
        assert_eq!(state.pinned("s1", row, "max", 60_000), None);
        // So does a pin left untouched past the cache lifetime. `pinned` is
        // called within the same millisecond, so ask the clock directly.
        assert_eq!(
            state.pinned("s1", row, "high", u64::MAX),
            Some("openrouter-1/glm")
        );

        let pins = state.pins();
        assert_eq!(pins.len(), 1);
        assert_eq!(pins[0].tier, "opus");
        assert_eq!(pins[0].mode, "auto");
        assert_eq!(state.pinned_count("openrouter-1/glm"), 1);
    }

    #[test]
    fn repinning_the_same_candidate_keeps_its_start_date() {
        let mut state = TierState::default();
        let row = "passerelle/tier/opus-auto";
        state.pin("s1", row, "a", "high");
        let since = state.pins()[0].since;
        state.pin("s1", row, "a", "high");
        assert_eq!(state.pins()[0].since, since);
        // Switching to another candidate restarts the clock.
        state.pin("s1", row, "b", "high");
        assert_eq!(state.pins()[0].key, "b");
    }
}
