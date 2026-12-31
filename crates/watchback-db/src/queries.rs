use std::collections::{BTreeMap, HashSet};

use chrono::Utc;
use rustydb::{ErrorCode, Predicate, Request, Value};
use serde::de::DeserializeOwned;
use serde::Serialize;
use watchback_core::schema::{
    ProcedureSource, ProcedureStatus, SessionEventInput, SessionEventType, SessionMode,
    SessionStatus, VoiceKind,
};

use crate::{
    DbResult, DbStoreError, ProcedureRow, SessionRow, WatchbackDb, TABLE_PROCEDURES,
    TABLE_SESSIONS, TABLE_SESSION_EVENTS, TABLE_TTS_CACHE,
};

const MAX_TX_RETRIES: usize = 8;

fn opt_text(value: &Option<String>) -> Value {
    match value {
        Some(s) => Value::Text(s.clone()),
        None => Value::Null,
    }
}

fn opt_json<T: Serialize>(value: &Option<T>) -> DbResult<Value> {
    match value {
        Some(v) => Ok(Value::Text(serde_json::to_string(v)?)),
        None => Ok(Value::Null),
    }
}

fn enum_to_text<T: Serialize>(value: &T) -> DbResult<Value> {
    let json = serde_json::to_value(value)?;
    let s = json
        .as_str()
        .ok_or_else(|| DbStoreError::CorruptRow {
            table: "enum",
            message: format!("expected string enum, got {json}"),
        })?
        .to_string();
    Ok(Value::Text(s))
}

fn parse_enum<T: DeserializeOwned>(
    val: &Value,
    table: &'static str,
    col: &str,
) -> DbResult<T> {
    let s = req_str(val, table, col)?;
    serde_json::from_value(serde_json::Value::String(s.to_string())).map_err(DbStoreError::Serde)
}

fn req_str<'a>(val: &'a Value, table: &'static str, col: &str) -> DbResult<&'a str> {
    match val {
        Value::Text(s) => Ok(s.as_str()),
        other => Err(DbStoreError::CorruptRow {
            table,
            message: format!("column {col} expected Text, got {other:?}"),
        }),
    }
}

fn opt_str(val: &Value, table: &'static str, col: &str) -> DbResult<Option<String>> {
    match val {
        Value::Null => Ok(None),
        Value::Text(s) => Ok(Some(s.clone())),
        other => Err(DbStoreError::CorruptRow {
            table,
            message: format!("column {col} expected Text or Null, got {other:?}"),
        }),
    }
}

fn req_i64(val: &Value, table: &'static str, col: &str) -> DbResult<i64> {
    match val {
        Value::Int(i) => Ok(*i),
        other => Err(DbStoreError::CorruptRow {
            table,
            message: format!("column {col} expected Int, got {other:?}"),
        }),
    }
}

fn opt_i64(val: &Value, table: &'static str, col: &str) -> DbResult<Option<i64>> {
    match val {
        Value::Null => Ok(None),
        Value::Int(i) => Ok(Some(*i)),
        other => Err(DbStoreError::CorruptRow {
            table,
            message: format!("column {col} expected Int or Null, got {other:?}"),
        }),
    }
}

fn opt_f64(val: &Value, table: &'static str, col: &str) -> DbResult<Option<f64>> {
    match val {
        Value::Null => Ok(None),
        Value::Float(f) => Ok(Some(*f)),
        Value::Int(i) => Ok(Some(*i as f64)),
        other => Err(DbStoreError::CorruptRow {
            table,
            message: format!("column {col} expected Float or Null, got {other:?}"),
        }),
    }
}

fn parse_opt_json<T: DeserializeOwned>(
    val: &Value,
    table: &'static str,
    col: &str,
) -> DbResult<Option<T>> {
    match opt_str(val, table, col)? {
        None => Ok(None),
        Some(s) => Ok(Some(serde_json::from_str(&s)?)),
    }
}

fn procedure_to_tuple(row: &ProcedureRow) -> DbResult<Vec<Value>> {
    Ok(vec![
        Value::Text(row.id.clone()),
        Value::Text(row.slug.clone()),
        enum_to_text(&row.source)?,
        enum_to_text(&row.status)?,
        opt_text(&row.title),
        opt_json(&row.spec)?,
        Value::Int(row.spec_version),
        opt_json(&row.calibration)?,
        Value::Text(serde_json::to_string(&row.reference_frames)?),
        Value::Text(serde_json::to_string(&row.clips)?),
        Value::Text(serde_json::to_string(&row.sample_videos)?),
        opt_text(&row.expert_video_url),
        opt_text(&row.expert_video_mime),
        match row.expert_video_seconds {
            Some(s) => Value::Float(s),
            None => Value::Null,
        },
        opt_text(&row.gemini_file_name),
        opt_text(&row.analysis_interaction_id),
        opt_text(&row.rejected_reason),
        opt_text(&row.error),
        Value::Int(row.attempts),
        opt_text(&row.creator_ip_hash),
        Value::Text(row.created_at.clone()),
        Value::Text(row.updated_at.clone()),
        opt_text(&row.published_at),
    ])
}

fn tuple_to_procedure(r: &[Value]) -> DbResult<ProcedureRow> {
    if r.len() < 23 {
        return Err(DbStoreError::CorruptRow {
            table: TABLE_PROCEDURES,
            message: format!("expected 23 columns, got {}", r.len()),
        });
    }
    Ok(ProcedureRow {
        id: req_str(&r[0], TABLE_PROCEDURES, "id")?.to_string(),
        slug: req_str(&r[1], TABLE_PROCEDURES, "slug")?.to_string(),
        source: parse_enum::<ProcedureSource>(&r[2], TABLE_PROCEDURES, "source")?,
        status: parse_enum::<ProcedureStatus>(&r[3], TABLE_PROCEDURES, "status")?,
        title: opt_str(&r[4], TABLE_PROCEDURES, "title")?,
        spec: parse_opt_json(&r[5], TABLE_PROCEDURES, "spec")?,
        spec_version: req_i64(&r[6], TABLE_PROCEDURES, "spec_version")?,
        calibration: parse_opt_json(&r[7], TABLE_PROCEDURES, "calibration")?,
        reference_frames: parse_opt_json::<BTreeMap<String, String>>(
            &r[8],
            TABLE_PROCEDURES,
            "reference_frames",
        )?
        .unwrap_or_default(),
        clips: parse_opt_json::<BTreeMap<String, String>>(&r[9], TABLE_PROCEDURES, "clips")?
            .unwrap_or_default(),
        sample_videos: parse_opt_json(&r[10], TABLE_PROCEDURES, "sample_videos")?
            .unwrap_or_default(),
        expert_video_url: opt_str(&r[11], TABLE_PROCEDURES, "expert_video_url")?,
        expert_video_mime: opt_str(&r[12], TABLE_PROCEDURES, "expert_video_mime")?,
        expert_video_seconds: opt_f64(&r[13], TABLE_PROCEDURES, "expert_video_seconds")?,
        gemini_file_name: opt_str(&r[14], TABLE_PROCEDURES, "gemini_file_name")?,
        analysis_interaction_id: opt_str(&r[15], TABLE_PROCEDURES, "analysis_interaction_id")?,
        rejected_reason: opt_str(&r[16], TABLE_PROCEDURES, "rejected_reason")?,
        error: opt_str(&r[17], TABLE_PROCEDURES, "error")?,
        attempts: req_i64(&r[18], TABLE_PROCEDURES, "attempts")?,
        creator_ip_hash: opt_str(&r[19], TABLE_PROCEDURES, "creator_ip_hash")?,
        created_at: req_str(&r[20], TABLE_PROCEDURES, "created_at")?.to_string(),
        updated_at: req_str(&r[21], TABLE_PROCEDURES, "updated_at")?.to_string(),
        published_at: opt_str(&r[22], TABLE_PROCEDURES, "published_at")?,
    })
}

fn session_to_tuple(row: &SessionRow) -> DbResult<Vec<Value>> {
    Ok(vec![
        Value::Text(row.id.clone()),
        Value::Text(row.procedure_id.clone()),
        Value::Int(row.spec_version),
        enum_to_text(&row.mode)?,
        enum_to_text(&row.voice_kind)?,
        enum_to_text(&row.status)?,
        opt_text(&row.live_interaction_id),
        opt_text(&row.ip_hash),
        Value::Text(row.started_at.clone()),
        opt_text(&row.ended_at),
        match row.duration_ms {
            Some(ms) => Value::Int(ms as i64),
            None => Value::Null,
        },
    ])
}

fn tuple_to_session(r: &[Value]) -> DbResult<SessionRow> {
    if r.len() < 11 {
        return Err(DbStoreError::CorruptRow {
            table: TABLE_SESSIONS,
            message: format!("expected 11 columns, got {}", r.len()),
        });
    }
    Ok(SessionRow {
        id: req_str(&r[0], TABLE_SESSIONS, "id")?.to_string(),
        procedure_id: req_str(&r[1], TABLE_SESSIONS, "procedure_id")?.to_string(),
        spec_version: req_i64(&r[2], TABLE_SESSIONS, "spec_version")?,
        mode: parse_enum::<SessionMode>(&r[3], TABLE_SESSIONS, "mode")?,
        voice_kind: parse_enum::<VoiceKind>(&r[4], TABLE_SESSIONS, "voice_kind")?,
        status: parse_enum::<SessionStatus>(&r[5], TABLE_SESSIONS, "status")?,
        live_interaction_id: opt_str(&r[6], TABLE_SESSIONS, "live_interaction_id")?,
        ip_hash: opt_str(&r[7], TABLE_SESSIONS, "ip_hash")?,
        started_at: req_str(&r[8], TABLE_SESSIONS, "started_at")?.to_string(),
        ended_at: opt_str(&r[9], TABLE_SESSIONS, "ended_at")?,
        duration_ms: opt_i64(&r[10], TABLE_SESSIONS, "duration_ms")?.map(|v| v.max(0) as u64),
    })
}

pub fn event_key(session_id: &str, seq: u32) -> String {
    format!("{session_id}:{seq:010}")
}

impl WatchbackDb {
    pub fn insert_procedure(&self, row: &ProcedureRow) -> DbResult<()> {
        for _ in 0..MAX_TX_RETRIES {
            let mut tx = self.inner.begin()?;
            let view = tx.snapshot();
            let existing = view
                .table(TABLE_PROCEDURES)?
                .read(&Request::scan(vec![0, 1]))?;
            for r in &existing.rows {
                if let Value::Text(slug) = &r[1] {
                    if slug == &row.slug {
                        tx.rollback();
                        return Err(DbStoreError::Conflict(format!(
                            "procedure slug '{}' already exists",
                            row.slug
                        )));
                    }
                }
            }
            tx.insert_batch(TABLE_PROCEDURES, vec![procedure_to_tuple(row)?])?;
            match tx.commit() {
                Ok(_) => return Ok(()),
                Err(e) if ErrorCode::of(&e) == ErrorCode::UniqueViolation => {
                    return Err(DbStoreError::Conflict(format!(
                        "procedure id '{}' already exists",
                        row.id
                    )));
                }
                Err(e) if ErrorCode::of(&e) == ErrorCode::Conflict => continue,
                Err(e) => return Err(e.into()),
            }
        }
        Err(DbStoreError::Conflict(
            "too many transaction retries inserting procedure".to_string(),
        ))
    }

    pub fn get_procedure_by_id(&self, id: &str) -> DbResult<Option<ProcedureRow>> {
        let view = self.inner.snapshot()?;
        let cols: Vec<usize> = (0..23).collect();
        let res = view
            .table(TABLE_PROCEDURES)?
            .read(&Request::point(cols, Value::Text(id.to_string())))?;
        match res.rows.first() {
            Some(row) => Ok(Some(tuple_to_procedure(row)?)),
            None => Ok(None),
        }
    }

    pub fn get_procedure_by_slug(&self, slug: &str) -> DbResult<Option<ProcedureRow>> {
        let view = self.inner.snapshot()?;
        let cols: Vec<usize> = (0..23).collect();
        let res = view.table(TABLE_PROCEDURES)?.read(&Request::scan(cols))?;
        for row in &res.rows {
            if let Value::Text(s) = &row[1] {
                if s == slug {
                    return Ok(Some(tuple_to_procedure(row)?));
                }
            }
        }
        Ok(None)
    }

    pub fn list_builtin_procedures(&self) -> DbResult<Vec<ProcedureRow>> {
        let view = self.inner.snapshot()?;
        let cols: Vec<usize> = (0..23).collect();
        let res = view.table(TABLE_PROCEDURES)?.read(&Request::scan(cols))?;
        let mut out = Vec::new();
        for row in &res.rows {
            let proc_row = tuple_to_procedure(row)?;
            if proc_row.source == ProcedureSource::Builtin
                && proc_row.status == ProcedureStatus::Published
            {
                out.push(proc_row);
            }
        }
        out.sort_by(|a, b| a.created_at.cmp(&b.created_at));
        Ok(out)
    }

    pub fn update_procedure(
        &self,
        id: &str,
        expected_spec_version: Option<i64>,
        mut mutate: impl FnMut(&mut ProcedureRow),
    ) -> DbResult<ProcedureRow> {
        let cols: Vec<usize> = (0..23).collect();
        for _ in 0..MAX_TX_RETRIES {
            let mut tx = self.inner.begin()?;
            let view = tx.snapshot();
            let res = view
                .table(TABLE_PROCEDURES)?
                .read(&Request::point(cols.clone(), Value::Text(id.to_string())))?;
            let Some(raw) = res.rows.first() else {
                tx.rollback();
                return Err(DbStoreError::NotFound);
            };
            let mut current = tuple_to_procedure(raw)?;
            if let Some(expected) = expected_spec_version {
                if current.spec_version != expected {
                    tx.rollback();
                    return Err(DbStoreError::VersionConflict);
                }
            }
            let old_slug = current.slug.clone();
            mutate(&mut current);
            current.updated_at = Utc::now().to_rfc3339();

            if current.slug != old_slug {
                let all = view
                    .table(TABLE_PROCEDURES)?
                    .read(&Request::scan(vec![0, 1]))?;
                for r in &all.rows {
                    if let (Value::Text(other_id), Value::Text(other_slug)) = (&r[0], &r[1]) {
                        if other_id != id && other_slug == &current.slug {
                            tx.rollback();
                            return Err(DbStoreError::Conflict(format!(
                                "procedure slug '{}' already exists",
                                current.slug
                            )));
                        }
                    }
                }
            }

            let new_tuple = procedure_to_tuple(&current)?;
            let pred = Predicate::Eq(Value::Text(id.to_string()));
            tx.update(TABLE_PROCEDURES, &pred, |row| {
                *row = new_tuple.clone();
            })?;
            match tx.commit() {
                Ok(_) => return Ok(current),
                Err(e) if ErrorCode::of(&e) == ErrorCode::Conflict => continue,
                Err(e) => return Err(e.into()),
            }
        }
        Err(DbStoreError::Conflict(
            "too many transaction retries updating procedure".to_string(),
        ))
    }

    pub fn insert_session(&self, row: &SessionRow) -> DbResult<()> {
        let mut tx = self.inner.begin()?;
        tx.insert_batch(TABLE_SESSIONS, vec![session_to_tuple(row)?])?;
        tx.commit().map_err(|e| {
            if ErrorCode::of(&e) == ErrorCode::UniqueViolation {
                DbStoreError::Conflict(format!("session '{}' already exists", row.id))
            } else {
                e.into()
            }
        })?;
        Ok(())
    }

    pub fn get_session(&self, id: &str) -> DbResult<Option<SessionRow>> {
        let view = self.inner.snapshot()?;
        let cols: Vec<usize> = (0..11).collect();
        let res = view
            .table(TABLE_SESSIONS)?
            .read(&Request::point(cols, Value::Text(id.to_string())))?;
        match res.rows.first() {
            Some(row) => Ok(Some(tuple_to_session(row)?)),
            None => Ok(None),
        }
    }

    pub fn finish_session(
        &self,
        id: &str,
        status: SessionStatus,
        ended_at: &str,
        duration_ms: u64,
    ) -> DbResult<Option<SessionRow>> {
        let cols: Vec<usize> = (0..11).collect();
        for _ in 0..MAX_TX_RETRIES {
            let mut tx = self.inner.begin()?;
            let view = tx.snapshot();
            let res = view
                .table(TABLE_SESSIONS)?
                .read(&Request::point(cols.clone(), Value::Text(id.to_string())))?;
            let Some(raw) = res.rows.first() else {
                tx.rollback();
                return Ok(None);
            };
            let mut current = tuple_to_session(raw)?;
            if current.status != SessionStatus::Active {
                tx.rollback();
                return Ok(Some(current));
            }
            current.status = status;
            current.ended_at = Some(ended_at.to_string());
            current.duration_ms = Some(duration_ms);
            let new_tuple = session_to_tuple(&current)?;
            let pred = Predicate::Eq(Value::Text(id.to_string()));
            tx.update(TABLE_SESSIONS, &pred, |row| {
                *row = new_tuple.clone();
            })?;
            match tx.commit() {
                Ok(_) => return Ok(Some(current)),
                Err(e) if ErrorCode::of(&e) == ErrorCode::Conflict => continue,
                Err(e) => return Err(e.into()),
            }
        }
        Err(DbStoreError::Conflict(
            "too many transaction retries finishing session".to_string(),
        ))
    }

    /// Appends session events idempotently by `(session_id, seq)`. Returns count of new rows added.
    pub fn append_events(
        &self,
        session_id: &str,
        events: &[SessionEventInput],
    ) -> DbResult<usize> {
        if events.is_empty() {
            return Ok(0);
        }
        let range_start = format!("{session_id}:");
        let range_end = format!("{session_id};");
        let now_str = Utc::now().to_rfc3339();

        for _ in 0..MAX_TX_RETRIES {
            let mut tx = self.inner.begin()?;
            let view = tx.snapshot();
            let existing_res = view.table(TABLE_SESSION_EVENTS)?.read(&Request {
                columns: vec![0],
                predicate: Predicate::Range {
                    start: Value::Text(range_start.clone()),
                    end: Value::Text(range_end.clone()),
                },
            })?;
            let mut seen: HashSet<String> = existing_res
                .rows
                .into_iter()
                .filter_map(|mut r| match r.pop() {
                    Some(Value::Text(k)) => Some(k),
                    _ => None,
                })
                .collect();

            let mut to_insert = Vec::new();
            for ev in events {
                let key = event_key(session_id, ev.seq);
                if seen.insert(key.clone()) {
                    to_insert.push(vec![
                        Value::Text(key),
                        Value::Text(session_id.to_string()),
                        Value::Int(ev.seq as i64),
                        Value::Int(ev.at_ms as i64),
                        enum_to_text(&ev.event_type)?,
                        opt_text(&ev.step_id),
                        Value::Text(serde_json::to_string(&ev.payload)?),
                        Value::Text(now_str.clone()),
                    ]);
                }
            }

            let count = to_insert.len();
            if count == 0 {
                tx.rollback();
                return Ok(0);
            }
            tx.insert_batch(TABLE_SESSION_EVENTS, to_insert)?;
            match tx.commit() {
                Ok(_) => return Ok(count),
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
            "too many transaction retries appending events".to_string(),
        ))
    }

    pub fn list_events(&self, session_id: &str) -> DbResult<Vec<SessionEventInput>> {
        let view = self.inner.snapshot()?;
        let res = view.table(TABLE_SESSION_EVENTS)?.read(&Request {
            columns: vec![0, 2, 3, 4, 5, 6],
            predicate: Predicate::Range {
                start: Value::Text(format!("{session_id}:")),
                end: Value::Text(format!("{session_id};")),
            },
        })?;
        let mut events = Vec::with_capacity(res.rows.len());
        for row in &res.rows {
            let seq = req_i64(&row[1], TABLE_SESSION_EVENTS, "seq")? as u32;
            let at_ms = req_i64(&row[2], TABLE_SESSION_EVENTS, "at_ms")? as u64;
            let event_type =
                parse_enum::<SessionEventType>(&row[3], TABLE_SESSION_EVENTS, "type")?;
            let step_id = opt_str(&row[4], TABLE_SESSION_EVENTS, "step_id")?;
            let payload_str = req_str(&row[5], TABLE_SESSION_EVENTS, "payload")?;
            let payload = serde_json::from_str(payload_str)?;
            events.push(SessionEventInput {
                seq,
                at_ms,
                event_type,
                step_id,
                payload,
            });
        }
        events.sort_by_key(|e| e.seq);
        Ok(events)
    }

    pub fn get_tts_cache(&self, text_hash: &str) -> DbResult<Option<String>> {
        let view = self.inner.snapshot()?;
        let res = view
            .table(TABLE_TTS_CACHE)?
            .read(&Request::point(vec![1], Value::Text(text_hash.to_string())))?;
        match res.rows.first() {
            Some(row) => Ok(Some(req_str(&row[0], TABLE_TTS_CACHE, "audio_url")?.to_string())),
            None => Ok(None),
        }
    }

    pub fn put_tts_cache(
        &self,
        text_hash: &str,
        audio_url: &str,
        created_at: &str,
    ) -> DbResult<()> {
        let mut tx = self.inner.begin()?;
        tx.insert_batch(
            TABLE_TTS_CACHE,
            vec![vec![
                Value::Text(text_hash.to_string()),
                Value::Text(audio_url.to_string()),
                Value::Text(created_at.to_string()),
            ]],
        )?;
        match tx.commit() {
            Ok(_) => Ok(()),
            Err(e) if ErrorCode::of(&e) == ErrorCode::UniqueViolation => Ok(()),
            Err(e) => Err(e.into()),
        }
    }
}
