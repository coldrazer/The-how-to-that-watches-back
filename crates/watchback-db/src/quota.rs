use chrono::{DateTime, Timelike, Utc};
use chrono_tz::America::Los_Angeles;
use rustydb::{ErrorCode, Predicate, Request, Value};
use watchback_core::schema::VoiceKind;

use crate::{DbResult, DbStoreError, WatchbackDb, TABLE_USAGE_COUNTERS};

const MAX_TX_RETRIES: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuotaWindow {
    Hour,
    Day,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuotaResult {
    pub ok: bool,
    pub count: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VoiceFlags {
    pub live: bool,
    pub duplex: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limits {
    pub sessions_per_ip_hour: i64,
    pub live_sessions_per_ip_hour: i64,
    pub live_minutes_per_day: i64,
    pub verify_calls_per_day: i64,
    pub teach_per_ip_day: i64,
    pub teach_per_day: i64,
    pub uncached_tts_per_session: i64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            sessions_per_ip_hour: 10,
            live_sessions_per_ip_hour: 4,
            live_minutes_per_day: 180,
            verify_calls_per_day: 100_000,
            teach_per_ip_day: 3,
            teach_per_day: 40,
            uncached_tts_per_session: 10,
        }
    }
}

impl Limits {
    pub fn from_env() -> Self {
        let mut limits = Self::default();
        if let Some(v) = env_i64("LIMIT_SESSIONS_PER_IP_HOUR") {
            limits.sessions_per_ip_hour = v;
        }
        if let Some(v) = env_i64("LIMIT_LIVE_SESSIONS_PER_IP_HOUR") {
            limits.live_sessions_per_ip_hour = v;
        }
        if let Some(v) = env_i64("LIMIT_LIVE_MINUTES_PER_DAY") {
            limits.live_minutes_per_day = v;
        }
        if let Some(v) = env_i64("LIMIT_VERIFY_CALLS_PER_DAY") {
            limits.verify_calls_per_day = v;
        }
        if let Some(v) = env_i64("LIMIT_TEACH_PER_IP_DAY") {
            limits.teach_per_ip_day = v;
        }
        if let Some(v) = env_i64("LIMIT_TEACH_PER_DAY") {
            limits.teach_per_day = v;
        }
        if let Some(v) = env_i64("LIMIT_UNCACHED_TTS_PER_SESSION") {
            limits.uncached_tts_per_session = v;
        }
        limits
    }
}

fn env_i64(key: &str) -> Option<i64> {
    std::env::var(key).ok().and_then(|v| v.parse().ok())
}

pub fn window_start_key(window: QuotaWindow, now: DateTime<Utc>) -> String {
    match window {
        QuotaWindow::Hour => {
            let truncated = now
                .with_minute(0)
                .and_then(|t| t.with_second(0))
                .and_then(|t| t.with_nanosecond(0))
                .unwrap_or(now);
            truncated.format("%Y-%m-%dT%H:00:00Z").to_string()
        }
        QuotaWindow::Day => {
            let pt = now.with_timezone(&Los_Angeles);
            pt.format("%Y-%m-%d-PT").to_string()
        }
    }
}

fn counter_key(bucket: &str, window_start: &str) -> String {
    format!("{bucket}|{window_start}")
}

pub fn current_count(
    db: &WatchbackDb,
    bucket: &str,
    window: QuotaWindow,
    now: DateTime<Utc>,
) -> DbResult<i64> {
    let ws = window_start_key(window, now);
    let key = counter_key(bucket, &ws);
    let view = db.raw().snapshot()?;
    let res = view
        .table(TABLE_USAGE_COUNTERS)?
        .read(&Request::point(vec![3], Value::Text(key)))?;
    match res.rows.first() {
        Some(row) => match row[0] {
            Value::Int(n) => Ok(n),
            _ => Ok(0),
        },
        None => Ok(0),
    }
}

/// Atomically checks whether adding `amount` stays within `limit` and increments the counter.
pub fn check_and_count(
    db: &WatchbackDb,
    bucket: &str,
    limit: i64,
    window: QuotaWindow,
    now: DateTime<Utc>,
    amount: i64,
) -> DbResult<QuotaResult> {
    let ws = window_start_key(window, now);
    let key = counter_key(bucket, &ws);

    for _ in 0..MAX_TX_RETRIES {
        let mut tx = db.raw().begin()?;
        let view = tx.snapshot();
        let res = view
            .table(TABLE_USAGE_COUNTERS)?
            .read(&Request::point(vec![3], Value::Text(key.clone())))?;
        let existing = res.rows.first().and_then(|r| match r[0] {
            Value::Int(n) => Some(n),
            _ => None,
        });
        let current = existing.unwrap_or(0);
        let next = current + amount;
        if next > limit {
            tx.rollback();
            return Ok(QuotaResult {
                ok: false,
                count: current,
            });
        }

        if existing.is_some() {
            let pred = Predicate::Eq(Value::Text(key.clone()));
            tx.update(TABLE_USAGE_COUNTERS, &pred, |row| {
                row[3] = Value::Int(next);
            })?;
        } else {
            tx.insert_batch(
                TABLE_USAGE_COUNTERS,
                vec![vec![
                    Value::Text(key.clone()),
                    Value::Text(bucket.to_string()),
                    Value::Text(ws.clone()),
                    Value::Int(next),
                ]],
            )?;
        }

        match tx.commit() {
            Ok(_) => {
                return Ok(QuotaResult {
                    ok: true,
                    count: next,
                })
            }
            Err(e)
                if matches!(
                    ErrorCode::of(&e),
                    ErrorCode::Conflict | ErrorCode::UniqueViolation
                ) =>
            {
                continue;
            }
            Err(e) => return Err(e.into()),
        }
    }

    Err(DbStoreError::Conflict(
        "too many transaction retries updating usage_counters".to_string(),
    ))
}

pub fn count_live_minutes(
    db: &WatchbackDb,
    minutes: i64,
    now: DateTime<Utc>,
) -> DbResult<i64> {
    if minutes <= 0 {
        return current_count(db, "live_minutes:all", QuotaWindow::Day, now);
    }
    let res = check_and_count(
        db,
        "live_minutes:all",
        i64::MAX / 2,
        QuotaWindow::Day,
        now,
        minutes,
    )?;
    Ok(res.count)
}

pub fn pick_voice_kind(
    db: &WatchbackDb,
    want: VoiceKind,
    ip_hash: &str,
    flags: &VoiceFlags,
    limits: &Limits,
    now: DateTime<Utc>,
) -> DbResult<VoiceKind> {
    if want == VoiceKind::Clips {
        return Ok(VoiceKind::Clips);
    }

    let desired = match want {
        VoiceKind::Duplex if flags.duplex => VoiceKind::Duplex,
        VoiceKind::Duplex => VoiceKind::Live,
        VoiceKind::Live => VoiceKind::Live,
        VoiceKind::Clips => VoiceKind::Clips,
    };

    if !flags.live {
        return Ok(VoiceKind::Clips);
    }

    let used_minutes = current_count(db, "live_minutes:all", QuotaWindow::Day, now)?;
    if used_minutes >= limits.live_minutes_per_day {
        return Ok(VoiceKind::Clips);
    }

    let bucket = format!("live_sessions:ip:{ip_hash}");
    let per_ip = check_and_count(
        db,
        &bucket,
        limits.live_sessions_per_ip_hour,
        QuotaWindow::Hour,
        now,
        1,
    )?;
    if !per_ip.ok {
        return Ok(VoiceKind::Clips);
    }

    Ok(desired)
}
