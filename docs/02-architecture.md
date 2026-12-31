# Architecture

How the parts fit. Payload and table shapes live in [03-data-schema.md](03-data-schema.md); every Gemini call lives in [04-gemini-integration.md](04-gemini-integration.md).

## System at a glance

```mermaid
flowchart LR
  subgraph Browser
    MS[Media source<br/>camera or sample video]
    VL[Verifier loop]
    SE[Step engine]
    VC[Voice channel]
    UI[Session screen]
  end
  subgraph Server["Rust Axum server (Fly.io / Railway)"]
    VR[/verify/]
    SR[/sessions, events, evidence/]
    PR[/procedures, analyze, calibrate/]
    Q[Quota guard]
    DB[(Embedded RustyDB<br/>persistent volume)]
  end
  subgraph Gemini
    D2[gemini-decision-2]
    HE[gemini-helium]
    L1[gemini-live-1]
    TTS[gemini-3.8-flash-tts]
  end
  BL[(Vercel Blob)]

  MS -->|frame every 2.5 s| VL --> VR --> D2
  VR -->|verdict| SE
  SE -->|voice event| VC
  SE -->|outcomes, events| SR --> DB
  SE --> UI
  VC <-->|WebRTC audio, 1 FPS frames, text turns| L1
  MS -->|evidence frame| SR --> BL
  PR --> HE
  PR --> D2
  PR --> TTS
  VR --> Q
  SR --> Q
  PR --> Q
```

The browser holds the real-time loop. The server holds the API key, the data, and the caps. Audio and live video go straight from the browser to Google over WebRTC with a short-lived token, so the server never relays media.

## Components

| Component | Runs in | Responsibility | Depends on |
| :--- | :--- | :--- | :--- |
| Media source | Browser | Give a `MediaStream` and a `grabFrame()` for either the camera or a sample video | `getUserMedia`, a `<video>` element and a canvas |
| Verifier loop | Browser | Send a frame to `/verify` on a timer and hand the verdict to the engine | Media source |
| Step engine | Rust (`watchback-core`, native + WASM) | Turn verdicts, button presses and ticks into outcomes and effects | Nothing; it is a pure reducer |
| Voice channel | Browser (TypeScript) | Speak a voice event; surface the learner's spoken requests | Gemini Live WebRTC session or stored clips |
| Session controller | Browser (TypeScript) | Wire media, verifier loop, step engine and voice together, run effects, post events | All of the above |
| Verify route | Rust server (`watchback-server`) | Build the question batch, call the Decisions API, return a verdict | Quota guard, `watchback-core` |
| Session routes | Rust server (`watchback-server`) | Create sessions, mint live tokens, store events, evidence and outcomes | Embedded RustyDB, Vercel Blob |
| Procedure routes | Rust server (`watchback-server`) | Run the teach pipeline, calibration and publishing | Helium, Decisions, speech, Embedded RustyDB, Vercel Blob |
| Quota guard | Rust server (`watchback-db`) | Count usage per IP and per day atomically in RustyDB transactions; pick voice channel | Embedded RustyDB |

## The session loop

```mermaid
sequenceDiagram
  participant C as Session controller
  participant E as Step engine
  participant S as Server
  participant G as Gemini Decisions
  participant V as Voice channel

  C->>S: POST /api/sessions
  S-->>C: session, spec, calibration, voice channel and token
  C->>V: connect
  C->>E: start
  E-->>C: say(start)
  C->>V: say
  loop every 2.5 s while running
    C->>S: POST /verify (frame, step)
    S->>G: decisions.create (question batch)
    G-->>S: probabilities
    S-->>C: verdict
    C->>E: verdict
    alt done streak reached
      E-->>C: log(step_finished), say(step_passed)
      C->>S: POST /evidence, then POST /events
      C->>V: say
    else mistake streak reached
      E-->>C: log(mistake_flagged), say(mistake)
      C->>S: POST /evidence, then POST /events
      C->>V: say
    else first hit over threshold
      E-->>C: verify_now
    end
  end
  E-->>C: finish
  C->>S: POST /finish
  C->>C: open /r/[sessionId]
```

## Step engine

A pure reducer in `crates/watchback-core/src/step_engine.rs` (compiled natively for `cargo test`/eval and to WebAssembly for the browser):

```rust
pub fn reduce(state: &EngineState, event: &EngineEvent, ctx: &EngineContext) -> (EngineState, Vec<EngineEffect>)
```

`EngineContext` carries the procedure spec and its calibration. Types are in [03-data-schema.md](03-data-schema.md#engine-types). The reducer never reads a clock or the network; every event carries `atMs`.

### Rules

| Rule | Behaviour |
| :--- | :--- |
| Pass | `p_done ≥ threshold` on `PASS_STREAK` verdicts in a row, or one verdict with `p_done ≥ INSTANT_P`. Outcome `verified`. |
| Inferred pass | Same test on `p_next_done` against the next step's threshold. The current step gets `inferred`, the next gets `verified`, and the engine moves two steps on. |
| Confirmation frame | The first verdict over threshold emits `verify_now`, so the second frame arrives after `CONFIRM_DELAY_MS` instead of a full interval. |
| Mistake | `p ≥ threshold` on `MISTAKE_STREAK` verdicts in a row, outside that mistake's cooldown, and under its spoken limit. Emits `log(mistake_flagged)` with the frame's `seq` and `say(mistake)`. A pass on the same verdict wins over a mistake. |
| Evidence | Events that carry a `frame_seq` are completed by the session controller: it uploads that frame from its buffer of the last five, fills in `evidence_url`, then posts the event. |
| Out of view | `p_in_view < IN_VIEW_MIN`, or `blocked`, on `NOT_IN_VIEW_STREAK` verdicts in a row, outside its cooldown. Done and mistake streaks reset while out of view. |
| Stuck | Step time over `max(STUCK_MIN_MS, expected_seconds × 1000 × STUCK_FACTOR)`, once per step. |
| Check requested | Emits `verify_now`; the next verdict is answered with `say(check_result)` whether it passes or not. |
| Repeat requested | Emits `say(repeat)` with the current step's instruction. |
| Skip | `confirmed: true` gives `self_attested`; `confirmed: false` gives `skipped`. Assisted steps accept only the confirmed form. |
| Timeout | Total time over `SESSION_MAX_MS` marks the remaining steps `skipped` and finishes. |
| Stale verdict | A verdict whose `step_id` is not the current step is ignored. |

### Constants

One file, `crates/watchback-core/src/constants.rs`. Spike S1 may change the starred values.

| Name | Value |
| :--- | :--- |
| `VERIFY_INTERVAL_MS` * | 2500 |
| `CONFIRM_DELAY_MS` * | 700 |
| `PASS_STREAK` | 2 |
| `MISTAKE_STREAK` | 2 |
| `INSTANT_P` * | 0.95 |
| `DEFAULT_THRESHOLD` | 0.75 |
| `THRESHOLD_MIN`, `THRESHOLD_MAX` | 0.60, 0.90 |
| `WEAK_SEPARATION` | 0.40 |
| `IN_VIEW_MIN` | 0.40 |
| `NOT_IN_VIEW_STREAK` | 3 |
| `NOT_IN_VIEW_COOLDOWN_MS` | 20000 |
| `MISTAKE_COOLDOWN_MS` | 15000 |
| `MAX_SPOKEN_PER_MISTAKE` | 2 |
| `STUCK_FACTOR`, `STUCK_MIN_MS` | 2, 30000 |
| `SESSION_MAX_MS` | 480000 |
| `FRAME_WIDTH`, `FRAME_HEIGHT`, `FRAME_QUALITY` | 640, 360, 0.7 |
| `FRAME_MAX_BYTES` | 48000 |
| `LIVE_FRAME_INTERVAL_MS` | 1000 |

## Voice channel

One interface, three implementations, chosen by the server when the session is created.

```ts
interface VoiceChannel {
  readonly kind: "live" | "duplex" | "clips";
  connect(): Promise<void>;
  say(event: VoiceEvent): Promise<void>;
  onRequest(handler: (request: VoiceRequest) => Promise<VoiceRequestResult>): void;
  onCaption(handler: (text: string, source: "guide" | "learner") => void): void;
  onFailure(handler: (reason: string) => void): void;
  close(): Promise<void>;
}
```

| Kind | Model | How `say` works | How requests arrive |
| :--- | :--- | :--- | :--- |
| `live` (default) | `gemini-live-1` | Sends the text turn `EVENT {json}`; the model speaks the `say` field | Tool calls: `request_check`, `show_expert_clip`, `skip_step` |
| `clips` (fallback) | none at run time | Plays the stored clip named by `clip_key`; if absent, fetches one from `/api/tts` | Buttons only |
| `duplex` (experimental) | `gemini-live-duplex-1` | To be settled by spike S4; text turns are rejected by this model | Tool calls |

Every `say` also updates the caption bar from the event's own text, so captions are identical across channels and never wait for audio.

`onFailure` hands the session to a `clips` channel without stopping the engine.

When a check is requested by voice, the session controller returns the engine's `check_result` event as the tool result and does not also send it as an `EVENT`, so the guide says it once.

When the learner wanted live voice and the server granted `clips`, the controller speaks the `notice` event before `start`.

### Frames to the live model

The session controller sends the live model one JPEG a second with `input.video.append` on the WebRTC data channel, from the same canvas grabber the verifier uses. That gives one code path for camera and sample video on every browser, and keeps each frame under the 48 KiB data-channel limit.

In a sample run the live session's audio input is a silent track, so the model speaks only when the engine sends an event.

## Teach pipeline

A procedure moves through statuses. The client polls `GET /api/procedures/[id]`; each poll advances at most one stage, so no request runs long.

| Status | Entered when | Next poll does |
| :--- | :--- | :--- |
| `created` | `POST /api/procedures` | Nothing; waits for the upload |
| `uploaded` | The client finishes the Blob upload and calls `/analyze` | Streams the video to the Gemini Files API, stores the file name |
| `file_processing` | The file exists in the Files API | Checks the file state; when active, starts the Helium interaction in the background |
| `analyzing` | The interaction started | Fetches the interaction; when finished, validates and stores the draft |
| `drafted` | A valid draft is stored | Nothing; the teacher reviews |
| `published` | `/publish` succeeds | Nothing |
| `rejected` | The model set `rejected_reason` | Nothing |
| `failed` | Any stage errors twice | Nothing; the screen offers a retry |

Reference frames are cut in the teacher's browser: seek the video to each step's `done_frame_s`, draw to a canvas, upload the JPEG. One more frame, keyed `start`, is cut at step 1's `clip.start_s`; it is the "before" state for calibrating step 1. Calibration and clip generation are then driven by the client as a sequence of short calls, one step per call, with a progress list on screen.

## Routes

| Method and path | Purpose |
| :--- | :--- |
| `GET /api/health` | Which voice channels and features are available right now |
| `POST /api/procedures` | Create a draft procedure and return its id |
| `POST /api/blob/upload` | Issue a client-upload token for the expert video |
| `POST /api/procedures/[id]/analyze` | Mark the video uploaded and start the pipeline |
| `GET /api/procedures/[id]` | Return the procedure; advance the pipeline one stage |
| `PATCH /api/procedures/[id]` | Save edits to the spec |
| `POST /api/procedures/[id]/reference-frames` | Store one reference frame |
| `POST /api/procedures/[id]/calibrate` | Calibrate one step; optionally rewrite its check |
| `POST /api/procedures/[id]/clips` | Generate and store one speech clip |
| `POST /api/procedures/[id]/publish` | Publish and return the share link |
| `POST /api/sessions` | Create a session; pick the voice channel; mint a live token |
| `POST /api/sessions/[id]/verify` | Check one frame |
| `POST /api/sessions/[id]/evidence` | Store one evidence frame |
| `POST /api/sessions/[id]/events` | Append a batch of session events |
| `POST /api/sessions/[id]/finish` | Close the session and count its live minutes |
| `GET /api/sessions/[id]` | Return the record |
| `POST /api/tts` | Synthesize an uncached line for the `clips` channel |

## Quota guard

The app is public and has no login, so every costly route is counted before it runs.

| Bucket | Default limit | When exceeded |
| :--- | :--- | :--- |
| Sessions per IP per hour | 10 | 429 with a message |
| Live sessions per IP per hour | 4 | New sessions get `clips` |
| Live minutes per day, all users | 180 | New sessions get `clips` |
| Verify calls per day, all users | 100,000 | Session shows "Checking is unavailable" |
| Teach analyses per IP per day | 3 | Teach is paused for that IP |
| Teach analyses per day, all users | 40 | Teach is paused |
| Uncached speech lines per session | 10 | The caption shows without audio |

Limits come from environment variables with these defaults. Two switches, `LIVE_ENABLED` and `TEACH_ENABLED`, turn the features off without a deploy. Counts are rows in `usage_counters`, incremented with one atomic upsert.

## Security and privacy

- `GEMINI_API_KEY` exists only in server environment variables. The browser receives an interaction-scoped token with a 10-minute expiry. The token gates connecting only, so a session that outlives it keeps running until the 8-minute limit ends it.
- IP addresses are stored only as a salted hash.
- Learner audio and video are never stored. Stored images are evidence frames for passed steps and flagged mistakes.
- Taught procedures are reachable only by their link and never listed.
- Uploads are limited by type, size and duration before analysis.
- Frames and videos are sent to Google's API. On the paid tier Google states the content is not used to improve its products; the consent panel says where frames go.

## Directory layout

```
Cargo.toml                       Rust workspace (watchback-core, watchback-db, watchback-wasm, watchback-server)
crates/
  watchback-core/src/
    constants.rs                 every tunable number
    schema.rs                    Serde types for specs, drafts, sessions, verdicts, payloads; normalize_draft
    thresholds.rs                threshold maths used by calibration and the engine
    step_engine.rs               pure deterministic reducer
    record.rs                    pure build_record(spec, session, events)
    question_batch.rs            Decisions API question batch builder
  watchback-db/src/
    lib.rs                       embedded rustydb::Db initialization & schema (5 tables)
    queries.rs                   typed queries & transactions
    quota.rs                     atomic RustyDB transaction quota guard
    ids.rs                       URL-safe ids, slugs, salted SHA-256 IP hashing
  watchback-wasm/src/            thin wasm32 bridge exposing watchback-core to the browser
  watchback-server/src/
    main.rs                      Axum HTTP server (Fly.io / Railway persistent volume)
    routes/                      all /api/* routes
    gemini/                      server-only Gemini REST calls (capture, verify, calibrate, live, tts)
    blob.rs                      Vercel Blob upload helper
    bin/                         Rust CLI binaries: spikes (s1, s2), eval, seed
src/                             thin Next.js App Router frontend on Vercel (rewrites /api/* to Rust server)
  app/                           screens (Home, Procedure, Session, Record, Teach)
  client/
    media/media-source.ts        camera and sample video
    verifier/verifier-loop.ts    the timer
    voice/voice-channel.ts       interface and factory
    voice/live-channel.ts        gemini-live-1 WebRTC (@google/genai)
    voice/clips-channel.ts       stored clips
    voice/duplex-channel.ts      experimental
    session/session-controller.ts   wiring and effects
  components/                    interface pieces
public/samples/                  sample learner videos
tests/                           Vitest client tests and Playwright end-to-end tests
```

## Test seams

- The step engine, schema normalizer, thresholds, and `build_record` are pure Rust in `watchback-core`, covered by `cargo test` with deterministic verdict sequences.
- `watchback-db` tests run against real temporary `RustyDB` directories on disk—no database mocks required.
- Gemini server modules take trait clients so `watchback-server` tests pass fakes with zero network calls.
- The browser verifier loop takes `grabFrame` and `postVerify` as parameters for Vitest fake-timer tests.
- `cargo run --bin eval` replays labelled frames through the real Decisions API and reports per-step detection rate, false alarms and delay.

## Environments

| Variable | Purpose |
| :--- | :--- |
| `GEMINI_API_KEY` | Server key for all Gemini calls (Rust server) |
| `RUSTYDB_PATH` | Persistent directory path for embedded RustyDB (e.g. `/data/watchback.db`) |
| `BLOB_READ_WRITE_TOKEN` | Vercel Blob store access |
| `IP_HASH_SALT` | Salt for IP hashing |
| `WATCHBACK_API_URL` | Base URL of the Rust Axum server (used by Next.js `/api/*` rewrite on Vercel) |
| `PORT` | Listen port for the Rust Axum server (default `8080`) |
| `LIVE_ENABLED`, `DUPLEX_ENABLED`, `TEACH_ENABLED` | Feature switches |
| `LIMIT_*` | Overrides for the quota table |

Local development uses `.env.local`, which stays out of git. Preview and production values live in Vercel (frontend) and Fly.io/Railway (Rust server).
