#![forbid(unsafe_code)]

//! Embedded RustyDB persistence and atomic quota guard for Watchback.

pub mod ids;
pub mod queries;
pub mod quota;

use std::collections::{BTreeMap, HashSet};
use std::io;
use std::path::Path;
use std::sync::Arc;

pub use rustydb;
use rustydb::{Column, Db, ErrorCode, Type};
use tempfile::TempDir;
use thiserror::Error;
use watchback_core::schema::{
    Calibration, ProcedureSource, ProcedureSpec, ProcedureStatus, ProcedureView,
    RecordSessionSummary, SampleVideo, SessionMode, SessionStatus, VoiceKind,
};

pub const TABLE_PROCEDURES: &str = "procedures";
pub const TABLE_SESSIONS: &str = "sessions";
pub const TABLE_SESSION_EVENTS: &str = "session_events";
pub const TABLE_USAGE_COUNTERS: &str = "usage_counters";
pub const TABLE_TTS_CACHE: &str = "tts_cache";

#[derive(Debug, Error)]
pub enum DbStoreError {
    #[error("storage error: {0}")]
    Io(#[from] io::Error),
    #[error("serialization error: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("record not found")]
    NotFound,
    #[error("spec_version conflict")]
    VersionConflict,
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("corrupt row in {table}: {message}")]
    CorruptRow { table: &'static str, message: String },
}

pub type DbResult<T> = Result<T, DbStoreError>;

#[derive(Debug, Clone, PartialEq)]
pub struct ProcedureRow {
    pub id: String,
    pub slug: String,
    pub source: ProcedureSource,
    pub status: ProcedureStatus,
    pub title: Option<String>,
    pub spec: Option<ProcedureSpec>,
    pub spec_version: i64,
    pub calibration: Option<Calibration>,
    pub reference_frames: BTreeMap<String, String>,
    pub clips: BTreeMap<String, String>,
    pub sample_videos: Vec<SampleVideo>,
    pub expert_video_url: Option<String>,
    pub expert_video_mime: Option<String>,
    pub expert_video_seconds: Option<f64>,
    pub gemini_file_name: Option<String>,
    pub analysis_interaction_id: Option<String>,
    pub rejected_reason: Option<String>,
    pub error: Option<String>,
    pub attempts: i64,
    pub creator_ip_hash: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub published_at: Option<String>,
}

impl ProcedureRow {
    pub fn to_view(&self) -> ProcedureView {
        ProcedureView {
            id: self.id.clone(),
            slug: self.slug.clone(),
            source: self.source,
            status: self.status,
            title: self.title.clone(),
            spec: self.spec.clone(),
            spec_version: self.spec_version,
            calibration: self.calibration.clone(),
            reference_frames: self.reference_frames.clone(),
            clips: self.clips.clone(),
            sample_videos: self.sample_videos.clone(),
            expert_video_url: self.expert_video_url.clone(),
            rejected_reason: self.rejected_reason.clone(),
            error: self.error.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRow {
    pub id: String,
    pub procedure_id: String,
    pub spec_version: i64,
    pub mode: SessionMode,
    pub voice_kind: VoiceKind,
    pub status: SessionStatus,
    pub live_interaction_id: Option<String>,
    pub ip_hash: Option<String>,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub duration_ms: Option<u64>,
}

impl SessionRow {
    pub fn to_record_summary(&self) -> RecordSessionSummary {
        RecordSessionSummary {
            id: self.id.clone(),
            mode: self.mode,
            voice_kind: self.voice_kind,
            status: self.status,
            started_at: self.started_at.clone(),
            duration_ms: self.duration_ms,
        }
    }
}

/// Embedded RustyDB handle for all Watchback persistence.
pub struct WatchbackDb {
    inner: Db,
}

impl WatchbackDb {
    pub fn open_or_create(path: impl AsRef<Path>) -> DbResult<Self> {
        let path = path.as_ref();
        let inner = match Db::open(path) {
            Ok(db) => db,
            Err(err) if ErrorCode::of(&err) == ErrorCode::NotFound => {
                if let Some(parent) = path.parent() {
                    if !parent.as_os_str().is_empty() {
                        std::fs::create_dir_all(parent)?;
                    }
                }
                Db::create(path)?
            }
            Err(err) => return Err(err.into()),
        };

        let store = Self { inner };
        store.ensure_schema()?;
        Ok(store)
    }

    pub fn raw(&self) -> &Db {
        &self.inner
    }

    fn ensure_schema(&self) -> DbResult<()> {
        let existing: HashSet<String> = self
            .inner
            .tables()?
            .into_iter()
            .map(|schema| schema.name().to_string())
            .collect();

        let text = |name: &str| Column {
            name: name.to_string(),
            ty: Type::Text,
        };
        let int = |name: &str| Column {
            name: name.to_string(),
            ty: Type::Int,
        };
        let float = |name: &str| Column {
            name: name.to_string(),
            ty: Type::Float,
        };

        if !existing.contains(TABLE_PROCEDURES) {
            self.inner.create_table_with_key(
                TABLE_PROCEDURES,
                vec![
                    text("id"),
                    text("slug"),
                    text("source"),
                    text("status"),
                    text("title"),
                    text("spec"),
                    int("spec_version"),
                    text("calibration"),
                    text("reference_frames"),
                    text("clips"),
                    text("sample_videos"),
                    text("expert_video_url"),
                    text("expert_video_mime"),
                    float("expert_video_seconds"),
                    text("gemini_file_name"),
                    text("analysis_interaction_id"),
                    text("rejected_reason"),
                    text("error"),
                    int("attempts"),
                    text("creator_ip_hash"),
                    text("created_at"),
                    text("updated_at"),
                    text("published_at"),
                ],
            )?;
        }

        if !existing.contains(TABLE_SESSIONS) {
            self.inner.create_table_with_key(
                TABLE_SESSIONS,
                vec![
                    text("id"),
                    text("procedure_id"),
                    int("spec_version"),
                    text("mode"),
                    text("voice_kind"),
                    text("status"),
                    text("live_interaction_id"),
                    text("ip_hash"),
                    text("started_at"),
                    text("ended_at"),
                    int("duration_ms"),
                ],
            )?;
        }

        if !existing.contains(TABLE_SESSION_EVENTS) {
            self.inner.create_table_with_key(
                TABLE_SESSION_EVENTS,
                vec![
                    text("event_key"),
                    text("session_id"),
                    int("seq"),
                    int("at_ms"),
                    text("type"),
                    text("step_id"),
                    text("payload"),
                    text("created_at"),
                ],
            )?;
        }

        if !existing.contains(TABLE_USAGE_COUNTERS) {
            self.inner.create_table_with_key(
                TABLE_USAGE_COUNTERS,
                vec![
                    text("counter_key"),
                    text("bucket"),
                    text("window_start"),
                    int("count"),
                ],
            )?;
        }

        if !existing.contains(TABLE_TTS_CACHE) {
            self.inner.create_table_with_key(
                TABLE_TTS_CACHE,
                vec![text("text_hash"), text("audio_url"), text("created_at")],
            )?;
        }

        Ok(())
    }
}

/// Real temporary RustyDB directory that cleans up on drop (used in unit and integration tests).
pub struct TempWatchbackDb {
    _dir: TempDir,
    db: Arc<WatchbackDb>,
}

impl TempWatchbackDb {
    pub fn new() -> DbResult<Self> {
        let dir = TempDir::new()?;
        let db = Arc::new(WatchbackDb::open_or_create(
            dir.path().join("watchback.db"),
        )?);
        Ok(Self { _dir: dir, db })
    }

    pub fn db(&self) -> &WatchbackDb {
        &self.db
    }

    pub fn shared_db(&self) -> Arc<WatchbackDb> {
        Arc::clone(&self.db)
    }
}
