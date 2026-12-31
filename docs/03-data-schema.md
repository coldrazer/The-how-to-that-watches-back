# Data schema

Every stored shape and every payload. This file is the single source for names: when code and this file disagree, fix one of them in the same change.

## Conventions

- Anything that crosses a boundary (database, API body, stored JSON, Gemini schema) uses `snake_case`. Function and variable names in Rust use `snake_case`; in TypeScript browser code they use `camelCase`.
- Ids are URL-safe random strings: 10 characters for procedures, 21 for sessions. A session id is unguessable and acts as the key to its own routes.
- Step ids are `s1`…`s12` in order. Mistake ids are `m1`, `m2` within a step.
- Times inside a session are integer milliseconds since the session started (`at_ms`). Times inside a video are seconds as numbers.
- Rust Serde structs in `crates/watchback-core/src/schema.rs` are the canonical definitions for stored JSON, API payloads, and Gemini JSON schemas.

## Tables (Embedded RustyDB)

Stored in `rustydb::Db` (`create_table_with_key`, sorted by column 0). RustyDB column types are `Bool`, `Int` (`i64`), `Float` (`f64`), and `Text`; structured JSON blobs and ISO-8601 UTC timestamps are stored in `Text`.

1. **`procedures`** (key = `id: Text`):
   - `id: Text`, `slug: Text`, `source: Text` (`builtin` | `user`), `status: Text` (`created` | `uploaded` | `file_processing` | `analyzing` | `drafted` | `published` | `rejected` | `failed`), `title: Text`, `spec: Text` (JSON `ProcedureSpec`), `spec_version: Int`, `calibration: Text` (JSON `Calibration`), `reference_frames: Text` (JSON), `clips: Text` (JSON), `sample_videos: Text` (JSON), `expert_video_url: Text`, `expert_video_mime: Text`, `expert_video_seconds: Float`, `gemini_file_name: Text`, `analysis_interaction_id: Text`, `rejected_reason: Text`, `error: Text`, `attempts: Int`, `creator_ip_hash: Text`, `created_at: Text`, `updated_at: Text`, `published_at: Text`.
   - `slug` uniqueness is enforced transactionally in `watchback-db`.

2. **`sessions`** (key = `id: Text`):
   - `id: Text`, `procedure_id: Text`, `spec_version: Int`, `mode: Text` (`camera` | `sample`), `voice_kind: Text` (`live` | `duplex` | `clips`), `status: Text` (`active` | `completed` | `ended_early` | `timed_out`), `live_interaction_id: Text`, `ip_hash: Text`, `started_at: Text`, `ended_at: Text`, `duration_ms: Int`.

3. **`session_events`** (key = `event_key: Text` = `"{session_id}:{seq:010}"`):
   - `event_key: Text`, `session_id: Text`, `seq: Int`, `at_ms: Int`, `type: Text`, `step_id: Text`, `payload: Text` (JSON), `created_at: Text`.
   - Encoding `{session_id}:{seq:010}` in column 0 enforces `(session_id, seq)` uniqueness natively and makes `list_events(session_id)` a sorted range scan in exact `seq` order.

4. **`usage_counters`** (key = `counter_key: Text` = `"{bucket}|{window_start}"`):
   - `counter_key: Text`, `bucket: Text`, `window_start: Text`, `count: Int`.
   - Atomic increments use `DbTransaction` with conflict retry.

5. **`tts_cache`** (key = `text_hash: Text`):
   - `text_hash: Text`, `audio_url: Text`, `created_at: Text`.

Notes:

- `spec_version` rises by one on every saved edit. A session stores the version it ran against.
- There is no step-results table. The record is computed from `session_events` by the pure function `build_record(spec, session, events)` in `watchback-core`, so the event log is the only source.
- `usage_counters.bucket` examples: `sessions:ip:<hash>`, `live_sessions:ip:<hash>`, `live_minutes:all`, `verify:all`, `teach:ip:<hash>`, `teach:all`. `window_start` is the ISO-8601 start of the UTC hour or the Pacific-time day the limit covers.
- `tts_cache.text_hash` is the SHA-256 of the voice name and the text.
- Tables are created idempotently on `WatchbackDb::open_or_create(path)` in `crates/watchback-db/src/lib.rs`.

## Stored JSON

### ProcedureSpec

```ts
type ProcedureSpec = {
  schema_version: 1;
  title: string;                // up to 80 characters
  summary: string;              // up to 240
  materials: string[];          // up to 8 items
  camera_setup: string;         // up to 200; spoken before step 1
  estimated_seconds: number;
  steps: Step[];                // 1 to 12
};

type Step = {
  id: string;                   // "s1"…
  title: string;                // up to 60
  instruction: string;          // up to 220; spoken; at most two sentences
  detail: string;               // up to 400; shown on screen; may be empty
  clip: { start_s: number; end_s: number };
  done_frame_s: number;
  expected_seconds: number;     // 5 to 120
  done_check: Check;
  mistakes: Mistake[];          // 0 to 2
  verification: "auto" | "assisted";
};

type Check = {
  question: string;             // up to 200; positive form; about one still photo
  yes_means: string;            // up to 200
  no_means: string;             // up to 200
};

type Mistake = {
  id: string;                   // "m1" | "m2"
  label: string;                // up to 60; shown in the red banner
  check: Check;
  correction: string;           // up to 200; spoken
};
```

### ProcedureDraft

What Call 1 returns, before normalizing. Differences from `ProcedureSpec`: there are no ids and no `verification`; time marks are `"MM:SS"` strings named `clip_start`, `clip_end` and `done_frame`; and there is one extra top-level field.

```ts
type ProcedureDraft = Omit<ProcedureSpec, "schema_version" | "steps" | "estimated_seconds"> & {
  rejected_reason: string;      // empty when the video is accepted
  steps: DraftStep[];           // empty when rejected
};

type DraftStep = {
  title: string;
  instruction: string;
  detail: string;
  clip_start: string;           // "MM:SS"
  clip_end: string;
  done_frame: string;
  expected_seconds: number;
  done_check: Check;
  mistakes: { label: string; check: Check; correction: string }[];
};
```

`normalizeDraft(draft: ProcedureDraft, videoSeconds: number): ProcedureSpec` converts marks to seconds, clamps them into the video, sorts steps by `clip.start_s`, assigns ids, truncates over-long strings, drops steps beyond 12 and mistakes beyond 2, sets `verification: "auto"`, and sums `expected_seconds` into `estimated_seconds`. It throws `DraftRejected` when `rejected_reason` is not empty.

### Calibration

```ts
type Calibration = {
  model: "gemini-decision-2";
  batch_version: number;        // equals BATCH_VERSION when calibrated
  use_reference: boolean;       // whether the reference photo was in the input
  calibrated_at: string;        // ISO time
  steps: Record<string, StepCalibration>;   // keyed by step id
};

type StepCalibration = {
  threshold: number;            // for the done check
  p_pos: number;                // done probability on this step's reference frame
  p_neg: number;                // done probability on the previous state's frame
  separation: number;           // p_pos - p_neg
  weak: boolean;                // separation < WEAK_SEPARATION
  repairs: number;              // rewrites tried, 0 to 2
  mistakes: Record<string, { threshold: number; p_on_correct: number }>;
};
```

A step with no entry uses `DEFAULT_THRESHOLD` for everything.

### Clip keys

| Key | Text spoken |
| :--- | :--- |
| `camera_setup` | `spec.camera_setup` |
| `{step_id}.instruction` | the step's instruction |
| `{step_id}.{mistake_id}` | the mistake's correction |
| `sys.got_it` | "Got it." |
| `sys.inferred` | "Looks like you're already past that one. Moving on." |
| `sys.not_yet` | "Not yet. Keep going." |
| `sys.out_of_view` | "I can't see your work. Move it into the camera's view." |
| `sys.stuck` | "Take your time. Want me to repeat that, or show the expert's clip?" |
| `sys.finished` | "That's every step. Nice work." |
| `sys.clips_notice` | "Live voice is busy, so I'm using recorded prompts. Checking still runs live." |

`sys.*` clips are generated once and shared by all procedures.

## Engine types

```ts
type Verdict = {
  seq: number;                  // frame sequence number within the session
  step_id: string;
  p_done: number;
  p_next_done: number | null;   // null on the last step
  p_in_view: number;
  mistakes: { id: string; p: number }[];
  latency_ms: number;
  blocked: boolean;             // the request was refused by a safety filter
};

type StepOutcome = "verified" | "inferred" | "self_attested" | "skipped";

type EngineContext = { spec: ProcedureSpec; calibration: Calibration | null };

type EngineState = {
  status: "idle" | "running" | "finished";
  step_index: number;
  step_started_ms: number;
  done_streak: number;
  next_done_streak: number;
  out_of_view_streak: number;
  out_of_view_last_ms: number | null;
  mistake_streak: Record<string, number>;
  mistake_spoken: Record<string, { count: number; last_ms: number }>;
  stuck_prompted: boolean;
  check_pending: boolean;
  outcomes: { step_id: string; outcome: StepOutcome }[];
};

type EngineEvent =
  | { type: "start"; at_ms: number }
  | { type: "verdict"; at_ms: number; verdict: Verdict }
  | { type: "check_requested"; at_ms: number; source: "button" | "voice" }
  | { type: "skip_requested"; at_ms: number; confirmed: boolean }
  | { type: "repeat_requested"; at_ms: number }
  | { type: "tick"; at_ms: number }
  | { type: "end_requested"; at_ms: number };

type EngineEffect =
  | { type: "say"; event: VoiceEvent }
  | { type: "log"; event: SessionEventInput }
  | { type: "verify_now"; delay_ms: number }
  | { type: "finish"; reason: "completed" | "ended_early" | "timed_out" };
```

`initialState(): EngineState` returns `status: "idle"` with zeroed counters.

### Voice types

```ts
type VoiceEvent = {
  kind: "start" | "step_passed" | "mistake" | "out_of_view" | "stuck" | "check_result" | "repeat" | "finished" | "notice";
  say: string;                  // caption text; the live model speaks close to it
  clip_keys: string[];          // clips to play in order on the clips channel
  step: number | null;          // 1-based current step
  of: number;                   // total steps
  result?: "passed" | "not_yet" | "mistake";   // check_result only
};

type VoiceRequest =
  | { type: "request_check" }
  | { type: "show_expert_clip" }
  | { type: "skip_step"; confirmed: boolean };

type VoiceRequestResult = { say: string; result?: "passed" | "not_yet" | "mistake" };
```

How `say` and `clip_keys` are built:

| Kind | `say` | `clip_keys` |
| :--- | :--- | :--- |
| `start` | camera setup + step 1 instruction | `camera_setup`, `s1.instruction` |
| `step_passed` | "Got it." + next instruction | `sys.got_it`, `{next}.instruction` |
| `step_passed` after an inferred step | "Looks like you're already past that one. Moving on." + next instruction | `sys.inferred`, `{next}.instruction` |
| `mistake` | the correction | `{step}.{mistake}` |
| `out_of_view` | fixed text | `sys.out_of_view` |
| `stuck` | fixed text | `sys.stuck` |
| `check_result` | as `step_passed`, the correction, or "Not yet. Keep going." | matching keys |
| `repeat` | the current step's instruction | `{step}.instruction` |
| `finished` | fixed text | `sys.finished` |
| `notice` | fixed text | `sys.clips_notice` |

## Session events

`SessionEventInput` is what the engine and controller produce; the server adds `id` and `created_at`.

```ts
type SessionEventInput = {
  seq: number;                  // client counter, unique per session
  at_ms: number;
  type: SessionEventType;
  step_id: string | null;
  payload: Record<string, unknown>;
};
```

| Type | Payload | Written when |
| :--- | :--- | :--- |
| `session_started` | `{ mode, voice_kind }` | The engine starts |
| `step_started` | `{ step_index }` | A step becomes current |
| `verdict` | the `Verdict` without `step_id` | Every verdict |
| `mistake_flagged` | `{ mistake_id, label, p, frame_seq, evidence_url }` | A mistake streak completes |
| `out_of_view` | `{ p_in_view }` | The out-of-view streak completes |
| `stuck_prompted` | `{}` | The stuck rule fires |
| `check_requested` | `{ source }` | Button or voice asks for a check |
| `said` | `{ kind, say, channel }` | Any voice event is spoken |
| `step_finished` | `{ outcome, p_done, frame_seq, evidence_url }` | A step ends; `p_done`, `frame_seq`, `evidence_url` are null unless `verified` |
| `voice_fallback` | `{ reason }` | The live channel fails over to clips |
| `verify_error` | `{ message }` | A verify request fails |
| `session_finished` | `{ reason }` | The engine finishes |

For `mistake_flagged` and `step_finished`, the engine emits the event with `frame_seq`; the controller uploads that frame, fills in `evidence_url`, then posts the event. If the upload fails twice, `evidence_url` stays null and the record says the frame was not saved.

An `inferred` step has no frame of its own; the record shows the next step's frame beside it.

## API payloads

All bodies are JSON. Errors are `{ error: { code: string, message: string } }` with a 4xx or 5xx status. `429` always means a quota guard limit.

```ts
// GET /api/health
type HealthResponse = { live: boolean; duplex: boolean; teach: boolean };

// POST /api/procedures
type CreateProcedureResponse = { id: string; upload_path: string };

// POST /api/procedures/[id]/analyze
type AnalyzeRequest = { video_url: string; mime_type: string; seconds: number };
type AnalyzeResponse = { status: "uploaded" };

// GET /api/procedures/[id]
type ProcedureView = {
  id: string; slug: string; source: "builtin" | "user"; status: string;
  title: string | null; spec: ProcedureSpec | null; spec_version: number;
  calibration: Calibration | null;
  reference_frames: Record<string, string>;
  clips: Record<string, string>;
  sample_videos: { label: string; url: string; has_mistake: boolean }[];
  expert_video_url: string | null;
  rejected_reason: string | null; error: string | null;
};

// PATCH /api/procedures/[id]        409 when spec_version is stale
type SaveSpecRequest = { spec: ProcedureSpec; spec_version: number };
type SaveSpecResponse = { spec_version: number };

// POST /api/procedures/[id]/reference-frames
type ReferenceFrameRequest = { key: string; image_b64: string };   // key: "start" or a step id
type ReferenceFrameResponse = { url: string };

// POST /api/procedures/[id]/calibrate
type CalibrateRequest = { step_id: string; repair: boolean };
type CalibrateResponse = { step_id: string; calibration: StepCalibration; check: Check };

// POST /api/procedures/[id]/clips
type ClipRequest = { clip_key: string };
type ClipResponse = { clip_key: string; url: string };

// POST /api/procedures/[id]/publish   400 unless every step has a reference frame and a calibration entry
type PublishResponse = { slug: string; url: string };

// POST /api/sessions
type CreateSessionRequest = {
  procedure_slug: string;
  mode: "camera" | "sample";
  sample_index: number | null;
  want_voice: "live" | "duplex" | "clips";
};
type CreateSessionResponse = {
  session_id: string;
  procedure: ProcedureView;
  voice: { kind: "live" | "duplex" | "clips"; interaction_id: string | null; auth_token: string | null };
  sample_video_url: string | null;
};

// POST /api/sessions/[id]/verify
type VerifyRequest = { seq: number; step_id: string; frame_b64: string };
type VerifyResponse = Verdict;

// POST /api/sessions/[id]/evidence
type EvidenceRequest = { frame_seq: number; image_b64: string };
type EvidenceResponse = { url: string };

// POST /api/sessions/[id]/events
type EventsRequest = { events: SessionEventInput[] };
type EventsResponse = { accepted: number };

// POST /api/sessions/[id]/finish
type FinishRequest = { reason: "completed" | "ended_early" | "timed_out"; duration_ms: number };
type FinishResponse = { record_url: string };

// GET /api/sessions/[id]
type RecordView = {
  session: { id: string; mode: string; voice_kind: string; status: string; started_at: string; duration_ms: number | null };
  procedure: { slug: string; title: string };
  steps: RecordStep[];
  verified_count: number;       // outcomes "verified" or "inferred"
  total_steps: number;
};
type RecordStep = {
  step_id: string; title: string; outcome: StepOutcome;
  started_ms: number | null; finished_ms: number | null;
  evidence_url: string | null; frame_saved: boolean;
  corrections: { label: string; at_ms: number; evidence_url: string | null }[];
};

// POST /api/tts
type TtsRequest = { session_id: string; text: string };
type TtsResponse = { url: string };
```

`POST /api/blob/upload` follows the Vercel Blob client-upload protocol and is limited to `video/mp4`, `video/webm` and `video/quicktime` up to 100 MB.

`buildRecord(spec: ProcedureSpec, session: SessionRow, events: SessionEventRow[]): RecordView` reads only `step_started`, `step_finished`, `mistake_flagged` and `session_finished` events. A step with no `step_finished` event is `skipped`.

## Blob layout

```
procedures/{procedure_id}/expert.{mp4|webm|mov}
procedures/{procedure_id}/ref/start.jpg
procedures/{procedure_id}/ref/{step_id}.jpg
procedures/{procedure_id}/clips/{clip_key}.wav
sessions/{session_id}/evidence/{frame_seq}.jpg
clips/sys/{name}.wav
tts/{text_hash}.wav
```

Sample learner videos are files in the repo under `public/samples/{slug}/`, so the public repo is self-contained.

## Built-in procedures

Built-in procedures are made with the product: we film the expert, run the teach flow, review, calibrate and publish, then export the result. `scripts/seed/builtin.ts` loads `seed/{slug}/procedure.json` (a `ProcedureView` with `source: "builtin"`) into a fresh database, so a new deployment has the demos without re-running capture.
