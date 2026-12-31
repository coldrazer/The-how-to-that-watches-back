use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use thiserror::Error;

pub const MAX_STEPS: usize = 12;
pub const MAX_MISTAKES_PER_STEP: usize = 2;
pub const MAX_MATERIALS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProcedureSource {
    Builtin,
    User,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProcedureStatus {
    Created,
    Uploaded,
    FileProcessing,
    Analyzing,
    Drafted,
    Published,
    Rejected,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionMode {
    Camera,
    Sample,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceKind {
    Live,
    Duplex,
    Clips,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionStatus {
    Active,
    Completed,
    EndedEarly,
    TimedOut,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerificationMode {
    Auto,
    Assisted,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcedureSpec {
    pub schema_version: u32,
    pub title: String,
    pub summary: String,
    pub materials: Vec<String>,
    pub camera_setup: String,
    pub estimated_seconds: u32,
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub id: String,
    pub title: String,
    pub instruction: String,
    pub detail: String,
    pub clip: ClipRange,
    pub done_frame_s: f64,
    pub expected_seconds: u32,
    pub done_check: Check,
    pub mistakes: Vec<Mistake>,
    pub verification: VerificationMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ClipRange {
    pub start_s: f64,
    pub end_s: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Check {
    pub question: String,
    pub yes_means: String,
    pub no_means: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mistake {
    pub id: String,
    pub label: String,
    pub check: Check,
    pub correction: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcedureDraft {
    pub title: String,
    pub summary: String,
    pub materials: Vec<String>,
    pub camera_setup: String,
    pub rejected_reason: String,
    pub steps: Vec<DraftStep>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DraftStep {
    pub title: String,
    pub instruction: String,
    pub detail: String,
    pub clip_start: String,
    pub clip_end: String,
    pub done_frame: String,
    pub expected_seconds: u32,
    pub done_check: Check,
    pub mistakes: Vec<DraftMistake>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftMistake {
    pub label: String,
    pub check: Check,
    pub correction: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Calibration {
    pub model: String,
    pub batch_version: u32,
    pub use_reference: bool,
    pub calibrated_at: String,
    pub steps: BTreeMap<String, StepCalibration>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepCalibration {
    pub threshold: f64,
    pub p_pos: f64,
    pub p_neg: f64,
    pub separation: f64,
    pub weak: bool,
    pub repairs: u32,
    pub mistakes: BTreeMap<String, MistakeCalibration>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MistakeCalibration {
    pub threshold: f64,
    pub p_on_correct: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SampleVideo {
    pub label: String,
    pub url: String,
    pub has_mistake: bool,
}

// --- Engine types ---

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Verdict {
    pub seq: u32,
    pub step_id: String,
    pub p_done: f64,
    pub p_next_done: Option<f64>,
    pub p_in_view: f64,
    pub mistakes: Vec<MistakeProbability>,
    pub latency_ms: u64,
    pub blocked: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MistakeProbability {
    pub id: String,
    pub p: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepOutcome {
    Verified,
    Inferred,
    SelfAttested,
    Skipped,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EngineContext {
    pub spec: ProcedureSpec,
    pub calibration: Option<Calibration>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineStatus {
    Idle,
    Running,
    Finished,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MistakeSpokenState {
    pub count: u32,
    pub last_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepOutcomeEntry {
    pub step_id: String,
    pub outcome: StepOutcome,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EngineState {
    pub status: EngineStatus,
    pub step_index: usize,
    pub step_started_ms: u64,
    pub done_streak: u32,
    pub next_done_streak: u32,
    pub out_of_view_streak: u32,
    pub out_of_view_last_ms: Option<u64>,
    pub mistake_streak: BTreeMap<String, u32>,
    pub mistake_spoken: BTreeMap<String, MistakeSpokenState>,
    pub stuck_prompted: bool,
    pub check_pending: bool,
    pub outcomes: Vec<StepOutcomeEntry>,
    pub next_event_seq: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckSource {
    Button,
    Voice,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EngineEvent {
    Start {
        at_ms: u64,
        #[serde(default = "default_session_mode")]
        mode: SessionMode,
        #[serde(default = "default_voice_kind")]
        voice_kind: VoiceKind,
    },
    Verdict {
        at_ms: u64,
        verdict: Verdict,
    },
    CheckRequested {
        at_ms: u64,
        source: CheckSource,
    },
    SkipRequested {
        at_ms: u64,
        confirmed: bool,
    },
    RepeatRequested {
        at_ms: u64,
    },
    Tick {
        at_ms: u64,
    },
    EndRequested {
        at_ms: u64,
    },
}

fn default_session_mode() -> SessionMode {
    SessionMode::Camera
}

fn default_voice_kind() -> VoiceKind {
    VoiceKind::Clips
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FinishReason {
    Completed,
    EndedEarly,
    TimedOut,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EngineEffect {
    Say { event: VoiceEvent },
    Log { event: SessionEventInput },
    VerifyNow { delay_ms: u64 },
    Finish { reason: FinishReason },
}

// --- Voice types ---

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceEventKind {
    Start,
    StepPassed,
    Mistake,
    OutOfView,
    Stuck,
    CheckResult,
    Repeat,
    Finished,
    Notice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckResultKind {
    Passed,
    NotYet,
    Mistake,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceEvent {
    pub kind: VoiceEventKind,
    pub say: String,
    pub clip_keys: Vec<String>,
    pub step: Option<u32>,
    pub of: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<CheckResultKind>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum VoiceRequest {
    RequestCheck,
    ShowExpertClip,
    SkipStep { confirmed: bool },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceRequestResult {
    pub say: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<CheckResultKind>,
}

// --- Session events ---

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionEventType {
    SessionStarted,
    StepStarted,
    Verdict,
    MistakeFlagged,
    OutOfView,
    StuckPrompted,
    CheckRequested,
    Said,
    StepFinished,
    VoiceFallback,
    VerifyError,
    SessionFinished,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionEventInput {
    pub seq: u32,
    pub at_ms: u64,
    #[serde(rename = "type")]
    pub event_type: SessionEventType,
    pub step_id: Option<String>,
    pub payload: Value,
}

// --- API payloads ---

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthResponse {
    pub live: bool,
    pub duplex: bool,
    pub teach: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiErrorBody {
    pub error: ApiErrorDetail,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiErrorDetail {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateProcedureResponse {
    pub id: String,
    pub upload_path: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnalyzeRequest {
    pub video_url: String,
    pub mime_type: String,
    pub seconds: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnalyzeResponse {
    pub status: ProcedureStatus,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcedureView {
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
    pub rejected_reason: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SaveSpecRequest {
    pub spec: ProcedureSpec,
    pub spec_version: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveSpecResponse {
    pub spec_version: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReferenceFrameRequest {
    pub key: String,
    pub image_b64: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReferenceFrameResponse {
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalibrateRequest {
    pub step_id: String,
    pub repair: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CalibrateResponse {
    pub step_id: String,
    pub calibration: StepCalibration,
    pub check: Check,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipRequest {
    pub clip_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipResponse {
    pub clip_key: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishResponse {
    pub slug: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateSessionRequest {
    pub procedure_slug: String,
    pub mode: SessionMode,
    pub sample_index: Option<usize>,
    pub want_voice: VoiceKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionVoiceGrant {
    pub kind: VoiceKind,
    pub interaction_id: Option<String>,
    pub auth_token: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CreateSessionResponse {
    pub session_id: String,
    pub procedure: ProcedureView,
    pub voice: SessionVoiceGrant,
    pub sample_video_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifyRequest {
    pub seq: u32,
    pub step_id: String,
    pub frame_b64: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceRequest {
    pub frame_seq: u32,
    pub image_b64: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceResponse {
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventsRequest {
    pub events: Vec<SessionEventInput>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventsResponse {
    pub accepted: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FinishRequest {
    pub reason: FinishReason,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FinishResponse {
    pub record_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordSessionSummary {
    pub id: String,
    pub mode: SessionMode,
    pub voice_kind: VoiceKind,
    pub status: SessionStatus,
    pub started_at: String,
    pub duration_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordProcedureSummary {
    pub slug: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordCorrection {
    pub label: String,
    pub at_ms: u64,
    pub evidence_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordStep {
    pub step_id: String,
    pub title: String,
    pub outcome: StepOutcome,
    pub started_ms: Option<u64>,
    pub finished_ms: Option<u64>,
    pub evidence_url: Option<String>,
    pub frame_saved: bool,
    pub corrections: Vec<RecordCorrection>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordView {
    pub session: RecordSessionSummary,
    pub procedure: RecordProcedureSummary,
    pub steps: Vec<RecordStep>,
    pub verified_count: usize,
    pub total_steps: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TtsRequest {
    pub session_id: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TtsResponse {
    pub url: String,
}

// --- Normalization and validation ---

#[derive(Debug, Error, PartialEq, Eq)]
#[error("invalid video timestamp mark: {0}")]
pub struct MarkError(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("draft rejected: {reason}")]
pub struct DraftRejected {
    pub reason: String,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum DraftError {
    #[error(transparent)]
    Rejected(#[from] DraftRejected),
    #[error(transparent)]
    InvalidMark(#[from] MarkError),
    #[error("draft must contain at least one step")]
    EmptySteps,
}

/// Parses `"MM:SS"` (or `"M:SS"`, with optional fractional seconds) into seconds.
pub fn parse_mark(mark: &str) -> Result<f64, MarkError> {
    let trimmed = mark.trim();
    let Some((min_str, sec_str)) = trimmed.split_once(':') else {
        return Err(MarkError(mark.to_string()));
    };
    if min_str.is_empty()
        || sec_str.is_empty()
        || !min_str.chars().all(|c| c.is_ascii_digit())
    {
        return Err(MarkError(mark.to_string()));
    }
    let minutes: u64 = min_str
        .parse()
        .map_err(|_| MarkError(mark.to_string()))?;

    let (whole_sec, frac_sec) = match sec_str.split_once('.') {
        Some((w, f)) => (w, Some(f)),
        None => (sec_str, None),
    };
    if whole_sec.is_empty()
        || whole_sec.len() > 2
        || !whole_sec.chars().all(|c| c.is_ascii_digit())
    {
        return Err(MarkError(mark.to_string()));
    }
    if let Some(f) = frac_sec {
        if f.is_empty() || !f.chars().all(|c| c.is_ascii_digit()) {
            return Err(MarkError(mark.to_string()));
        }
    }
    let seconds: f64 = sec_str
        .parse()
        .map_err(|_| MarkError(mark.to_string()))?;
    if !seconds.is_finite() || seconds < 0.0 || seconds >= 60.0 {
        return Err(MarkError(mark.to_string()));
    }
    Ok(minutes as f64 * 60.0 + seconds)
}

fn truncate_chars(value: &str, max_chars: usize) -> String {
    value.trim().chars().take(max_chars).collect()
}

fn normalize_check(check: Check) -> Check {
    Check {
        question: truncate_chars(&check.question, 200),
        yes_means: truncate_chars(&check.yes_means, 200),
        no_means: truncate_chars(&check.no_means, 200),
    }
}

pub fn normalize_draft(
    draft: ProcedureDraft,
    video_seconds: f64,
) -> Result<ProcedureSpec, DraftError> {
    let reason = draft.rejected_reason.trim();
    if !reason.is_empty() {
        return Err(DraftError::Rejected(DraftRejected {
            reason: reason.to_string(),
        }));
    }
    if draft.steps.is_empty() {
        return Err(DraftError::EmptySteps);
    }

    let max_s = video_seconds.max(0.0);
    let mut parsed_steps = Vec::with_capacity(draft.steps.len());

    for raw in draft.steps {
        let start_s = parse_mark(&raw.clip_start)?.clamp(0.0, max_s);
        let end_s = parse_mark(&raw.clip_end)?.clamp(start_s, max_s);
        let done_frame_s = parse_mark(&raw.done_frame)?.clamp(0.0, max_s);
        let expected_seconds = raw.expected_seconds.clamp(5, 120);

        let mistakes = raw
            .mistakes
            .into_iter()
            .take(MAX_MISTAKES_PER_STEP)
            .enumerate()
            .map(|(idx, m)| Mistake {
                id: format!("m{}", idx + 1),
                label: truncate_chars(&m.label, 60),
                check: normalize_check(m.check),
                correction: truncate_chars(&m.correction, 200),
            })
            .collect();

        parsed_steps.push((
            start_s,
            Step {
                id: String::new(),
                title: truncate_chars(&raw.title, 60),
                instruction: truncate_chars(&raw.instruction, 220),
                detail: truncate_chars(&raw.detail, 400),
                clip: ClipRange { start_s, end_s },
                done_frame_s,
                expected_seconds,
                done_check: normalize_check(raw.done_check),
                mistakes,
                verification: VerificationMode::Auto,
            },
        ));
    }

    parsed_steps.sort_by(|a, b| a.0.total_cmp(&b.0));

    let steps: Vec<Step> = parsed_steps
        .into_iter()
        .take(MAX_STEPS)
        .enumerate()
        .map(|(idx, (_, mut step))| {
            step.id = format!("s{}", idx + 1);
            step
        })
        .collect();

    let estimated_seconds = steps.iter().map(|s| s.expected_seconds).sum();

    Ok(ProcedureSpec {
        schema_version: 1,
        title: truncate_chars(&draft.title, 80),
        summary: truncate_chars(&draft.summary, 240),
        materials: draft
            .materials
            .into_iter()
            .take(MAX_MATERIALS)
            .map(|m| truncate_chars(&m, 100))
            .collect(),
        camera_setup: truncate_chars(&draft.camera_setup, 200),
        estimated_seconds,
        steps,
    })
}

pub fn validate_spec(spec: &ProcedureSpec) -> Result<(), String> {
    if spec.schema_version != 1 {
        return Err("schema_version must be 1".to_string());
    }
    if spec.steps.is_empty() || spec.steps.len() > MAX_STEPS {
        return Err(format!("steps must contain 1 to {MAX_STEPS} items"));
    }
    if spec.materials.len() > MAX_MATERIALS {
        return Err(format!("materials must contain at most {MAX_MATERIALS} items"));
    }
    for step in &spec.steps {
        if step.mistakes.len() > MAX_MISTAKES_PER_STEP {
            return Err(format!(
                "step {} has more than {MAX_MISTAKES_PER_STEP} mistakes",
                step.id
            ));
        }
        if step.expected_seconds < 5 || step.expected_seconds > 120 {
            return Err(format!(
                "step {} expected_seconds must be between 5 and 120",
                step.id
            ));
        }
    }
    Ok(())
}

/// JSON Schema object sent to Gemini Interactions API for Call 3 check repair.
pub fn check_json_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "question": { "type": "string" },
            "yes_means": { "type": "string" },
            "no_means": { "type": "string" }
        },
        "required": ["question", "yes_means", "no_means"],
        "additionalProperties": false
    })
}

/// JSON Schema object sent to Gemini Interactions API for Call 1 video capture.
pub fn procedure_draft_json_schema() -> Value {
    let check = check_json_schema();
    json!({
        "type": "object",
        "properties": {
            "title": { "type": "string" },
            "summary": { "type": "string" },
            "materials": {
                "type": "array",
                "items": { "type": "string" }
            },
            "camera_setup": { "type": "string" },
            "rejected_reason": { "type": "string" },
            "steps": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "title": { "type": "string" },
                        "instruction": { "type": "string" },
                        "detail": { "type": "string" },
                        "clip_start": { "type": "string" },
                        "clip_end": { "type": "string" },
                        "done_frame": { "type": "string" },
                        "expected_seconds": { "type": "integer" },
                        "done_check": check.clone(),
                        "mistakes": {
                            "type": "array",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "label": { "type": "string" },
                                    "check": check,
                                    "correction": { "type": "string" }
                                },
                                "required": ["label", "check", "correction"],
                                "additionalProperties": false
                            }
                        }
                    },
                    "required": [
                        "title",
                        "instruction",
                        "detail",
                        "clip_start",
                        "clip_end",
                        "done_frame",
                        "expected_seconds",
                        "done_check",
                        "mistakes"
                    ],
                    "additionalProperties": false
                }
            }
        },
        "required": [
            "title",
            "summary",
            "materials",
            "camera_setup",
            "rejected_reason",
            "steps"
        ],
        "additionalProperties": false
    })
}
