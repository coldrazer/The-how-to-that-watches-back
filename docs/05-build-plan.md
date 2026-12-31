# Watchback Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ship a public web app where an expert's one video becomes a camera-checked, voice-guided procedure, by Jan 10, 2027, 6 PM PT.

**Architecture:** The browser runs the real-time loop: a media source feeds frames to a verify route (Gemini Decisions API), a pure step engine turns verdicts into outcomes and voice events, and a voice channel speaks them (Gemini Live 1, or stored clips). The server holds the key, data and usage caps. A teach pipeline turns an uploaded video into a calibrated procedure with Gemini Helium.

**Tech Stack:** Rust Cargo workspace (`watchback-core`, `watchback-db` embedding `coldrazer/RustyDB`, `watchback-wasm`, `watchback-server` with Axum on Fly.io/Railway persistent volume) + thin Next.js (App Router) & TypeScript UI on Vercel, Vercel Blob, `@google/genai` (browser Live WebRTC), Vitest, Playwright, pnpm, Node 24, Rust 1.89+.

**Spec:** [00-master-blueprint.md](00-master-blueprint.md), [01-product-spec.md](01-product-spec.md), [02-architecture.md](02-architecture.md), [03-data-schema.md](03-data-schema.md), [04-gemini-integration.md](04-gemini-integration.md). Type and payload names in this plan are defined in 03.

## Global Constraints

- Node 24, pnpm, TypeScript `strict`, Rust 1.89+ (`#![forbid(unsafe_code)]` in `watchback-core`, `watchback-db`, `watchback-server`).
- `@google/genai` 3.11.0 or later in browser Live WebRTC; `v1beta` for Decisions and Live Interactions.
- Every server Gemini call lives in `crates/watchback-server/src/gemini/`. Model ids, voices and prompts are exported constants there.
- Every tunable number lives in `crates/watchback-core/src/constants.rs` with the values in 02.
- `snake_case` for anything crossing a boundary; names come from 03.
- Frames are 640×360 JPEG at quality 0.7 and at most 48,000 bytes.
- Limits: 12 steps, 2 mistakes per step, 180 s and 100 MB of source video, 8-minute sessions.
- Product copy says "guide" and never "coach". Outcome labels are exactly those in 01.
- Captions are always shown. Learner audio and video are never stored.
- Secrets live in environment variables; `.env.local` is git-ignored.
- All Watchback code is written inside the build window. The README lists every dependency (including `coldrazer/RustyDB` disclosed as a pre-existing Apache-2.0 embedded database library, made public before Jan 10) and states that AI coding tools were used.
- Each task ends with `cargo test`, `pnpm test`, `pnpm typecheck`, and `pnpm lint` passing.

## Review Focus

1. A verdict that arrives after its step has already advanced is ignored (test in Task 3).
2. Two voice events close together: a `mistake` or `out_of_view` cuts in ahead of queued speech; nothing overlaps (test in Task 9).
3. An evidence upload that fails twice still posts its event with `evidence_url: null`, and the record says the frame was not saved (tests in Tasks 4 and 10).
4. A retried event batch does not create duplicate events (test in Task 7).
5. A video with no usable task, or model output that is not valid JSON, ends in `rejected` or `failed` with a message and never publishes (test in Task 11).

## How the plan is ordered

Risk first. Milestone 1 proves the three unproven claims before any product code. Milestone 2 delivers the whole guided loop without the live voice, so the product works on the free tier from day 3. Each milestone ends with something a person can use.

| Milestone | Days | Ends with |
| :--- | :--- | :--- |
| M0 Setup | 0–1 | A deployed health check |
| M1 Spikes | 1 | Written results and locked decisions |
| M2 Core loop | 2–3 | A sample run that finishes on a record, on the live site |
| M3 Teach | 4–5 | A task taught on one device and run on another |
| M4 Live voice | 6 | A camera run guided by Gemini Live 1 |
| M5 Hardening | 7–8 | Acceptance criteria in 01 all true |
| M6 Submission | 9–10 | Submitted |

---

## M0: Setup

### Task 0: Accounts and keys (owner: you)

- [ ] Create a Google AI Studio project and API key. Add billing so the project is on Tier 1.
- [x] Create a public GitHub repository for the project.
- [ ] Create a Vercel project linked to that repository (with Vercel Blob) and a Fly.io or Railway app with a persistent volume for `watchback-server` + embedded RustyDB.
- [ ] Put `GEMINI_API_KEY`, `RUSTYDB_PATH`, `BLOB_READ_WRITE_TOKEN`, and a random `IP_HASH_SALT` into the Rust server host + local `.env.local`, and `WATCHBACK_API_URL` into Vercel.
- [ ] Make `coldrazer/RustyDB` public before Jan 10 submission and disclose it in the README.
- [ ] Verify the key: the Decisions quickstart request from 04 returns HTTP 200 with an `answers` object.

### Task 1: Scaffold and first deploy

**Files:**
- Create: the Next.js app in `src/app/`, `package.json`, `tsconfig.json`, `vitest.config.ts`, `playwright.config.ts`, `drizzle.config.ts`, `.gitignore`, `.env.example`
- Create: `src/app/api/health/route.ts`, `tests/smoke.test.ts`

**Interfaces:**
- Produces: scripts `dev`, `build`, `test` (`vitest run`), `typecheck` (`tsc --noEmit`), `lint`, `e2e` (`playwright test`), `db:generate`, `db:migrate`, `seed`, `eval`.
- Produces: `GET /api/health` returning `HealthResponse`.

- [x] **Step 1:** Scaffold a current stable Next.js app with TypeScript, the App Router, a `src` directory, Tailwind, ESLint and the `@/*` alias. The folder already holds `docs/` and `CLAUDE.md`, so scaffold into a temporary folder and move the files in.
- [x] **Step 2:** Add `zod`, `@google/genai`, `drizzle-orm`, `@neondatabase/serverless`, `@vercel/blob`, `nanoid`; dev: `vitest`, `@electric-sql/pglite`, `drizzle-kit`, `@playwright/test`.
- [x] **Step 3:** Write `tests/smoke.test.ts` asserting the health handler returns `{ live: false, duplex: false, teach: false }` when `LIVE_ENABLED`, `DUPLEX_ENABLED` and `TEACH_ENABLED` are unset.
- [x] **Step 4:** Implement the health route reading those three variables as `"true"` flags.
- [x] **Step 5:** Run `pnpm test && pnpm typecheck && pnpm lint`. Expected: all pass.
- [ ] **Step 6:** Commit, push, and confirm the Vercel deployment's `/api/health` returns the JSON.

---

## M1: Spikes

Each spike is a script in `scripts/spikes/` plus a result file in `docs/spikes/`. A result file states what was run, the numbers, and the decision. After M1, update the decision table in 00 and the starred constants in 02.

### Task S0: Footage and labels (owner: you, with me)

- [ ] Film, for the paper plane and the figure-8 knot: one expert take with narration, one correct learner take, one learner take with a planted wrong result at step 2. Fixed camera, good light, plain contrasting surface, 60–120 s each.
- [ ] Extract frames: `ffmpeg -i <take>.mp4 -vf fps=1,scale=640:360 -q:v 4 footage/<take>/%03d.jpg`.
- [ ] Label each learner take in `footage/<take>/labels.csv` with columns `frame,state`, where `state` is `before`, `s1`…`sN` (that step's finished result is visible), `m:<step>:<n>` (that wrong result is visible) or `none`.

### Task S1: Does the verifier separate states?

**Files:** `scripts/spikes/s1-verifier.ts`, `docs/spikes/S1-result.md`

- [ ] Hand-write checks for each step of both tasks, following the check rules in 04.
- [ ] For every labelled frame, call the Decisions API with the production batch in four configurations: reference photo on or off, learner resolution `low` or `medium`.
- [ ] Report per step and configuration: mean `done` on frames labelled with that step, mean on frames labelled with the previous state, their difference, and latency p50 and p95.
- [ ] **Pass:** for each task, at least 80% of steps have a difference of 0.40 or more in one configuration, and p50 latency is 1,500 ms or less.
- [ ] **If it fails:** repeat with `gemini-helium` at `thinking_level: "minimal"` returning the same numbers as JSON. If that also fails, change the tasks to larger, simpler objects and repeat. If no pair of tasks passes, stop and bring the result to the owner before building.
- [ ] Record the winning configuration, and set `VERIFY_USE_REFERENCE`, resolution, `VERIFY_INTERVAL_MS` and `INSTANT_P` from the numbers.

### Task S2: Does capture produce usable steps?

**Files:** `scripts/spikes/s2-capture.ts`, `docs/spikes/S2-result.md`

- [ ] Run Call 1 from 04 on both expert takes with `processing` set to `"auto"`, `"agentic"` and `{ type: "static", fps: 2 }`.
- [ ] Rate each draft by hand: steps in the right order, no missing or invented steps, `done_frame` within 2 seconds of a good frame, checks answerable from a still.
- [ ] **Pass:** one mode gives a draft that needs edits to at most two steps, for both tasks.
- [ ] Record the chosen mode as `CAPTURE_PROCESSING` and any prompt changes.

### Task S3: Can the engine make Live 1 speak?

**Files:** `scripts/spikes/s3-live/server.ts`, `scripts/spikes/s3-live/index.html`, `docs/spikes/S3-result.md`

- [ ] A page that connects to `gemini-live-1` with a token (Call 4 in 04), the system instruction from 04, and the three tools.
- [ ] Send ten `EVENT` text turns at random intervals; measure the time from send to the first model transcript event.
- [ ] Say "I'm done, check it" five times; count `request_check` calls.
- [ ] Send an `EVENT` while the model is speaking; note what happens.
- [ ] Run two minutes with no events while working in view of the camera; count unprompted claims that a step is complete.
- [ ] **Pass:** 9 of 10 events spoken within 2 seconds; 4 of 5 check requests call the tool; zero unprompted completion claims.
- [ ] **If it fails:** the product ships with the `clips` channel as default and live voice as opt-in.
- [ ] Choose `LIVE_VOICE` and `CLIP_VOICE`.

### Task S4: Is Duplex dependable enough to offer? (2 hours, optional)

**Files:** `scripts/spikes/s4-duplex/`, `docs/spikes/S4-result.md`

- [ ] Run both experiments in Call 5 of 04 against the planted-mistake take, ten times each.
- [ ] **Pass:** either experiment calls out the mistake in 8 of 10 runs. Then Task 16 is built. Otherwise Duplex is dropped and the result goes in the write-up.

---

## M2: Core loop

### Task 2: Schemas (`crates/watchback-core`)

**Files:**
- Create: `crates/watchback-core/src/schema.rs`
- Test: `crates/watchback-core/tests/schema_tests.rs`

**Interfaces:**
- Produces: Serde structs and enums for every shape in 03; `procedure_draft_json_schema()`, `check_json_schema()` (JSON Schema objects for Gemini); `normalize_draft(draft: ProcedureDraft, video_seconds: f64) -> Result<ProcedureSpec, DraftRejected>`; `parse_mark(mark: &str) -> Result<f64, MarkError>`.

- [x] **Step 1: Write failing tests**
  - `parseMark("01:05")` is `65`; `parseMark("0:07")` is `7`; `parseMark("abc")` throws.
  - `normalizeDraft` assigns step ids `s1`, `s2`… and mistake ids `m1`, `m2`.
  - Steps given out of order come back sorted by `clip.start_s`.
  - A `done_frame` of `"09:59"` in a 90-second video is clamped to `90`.
  - 14 draft steps yield 12; 3 mistakes on a step yield 2.
  - A 300-character question is cut to 200.
  - `estimated_seconds` equals the sum of `expected_seconds`; every step has `verification: "auto"`.
  - A draft with `rejected_reason: "Shows electrical work."` throws `DraftRejected` with that reason.
- [x] **Step 2:** Run `pnpm test tests/schema`. Expected: fail, module not found.
- [x] **Step 3:** Implement the schemas and `normalizeDraft`.
- [x] **Step 4:** Run the tests. Expected: pass.
- [x] **Step 5:** Commit.

### Task 3: Step engine (`crates/watchback-core`)

**Files:**
- Create: `crates/watchback-core/src/constants.rs`, `crates/watchback-core/src/thresholds.rs`, `crates/watchback-core/src/step_engine.rs`
- Test: `crates/watchback-core/tests/step_engine_tests.rs`, `crates/watchback-core/tests/thresholds_tests.rs`

**Interfaces:**
- Consumes: types from Task 2.
- Produces: every constant in 02; `initial_state() -> EngineState`; `reduce(state, event, ctx) -> (EngineState, Vec<EngineEffect>)`; `threshold_for(ctx, step_id, mistake_id) -> f64`; `compute_threshold(p_pos, p_neg)`; `mistake_threshold(p_on_correct)`; `voice_event_for(kind, ctx, step_index, extra)` implementing the table in 03.

- [x] **Step 1: Write failing tests.** Use a three-step fixture spec with one mistake on step 2 and helper `verdict(overrides)`.
  - `computeThreshold(0.9, 0.1)` gives threshold `0.6`, separation `0.8`, `weak: false`.
  - `computeThreshold(0.7, 0.5)` gives `weak: true`.
  - `computeThreshold(0.99, 0.95)` gives threshold `0.9`.
  - `mistakeThreshold(0.1)` is `0.6`; `mistakeThreshold(0.7)` is `0.9`.
  - `start` emits `log(session_started)`, `log(step_started)` and `say(start)` whose `clip_keys` are `["camera_setup", "s1.instruction"]`.
  - One verdict with `p_done` 0.8 at threshold 0.75 does not pass; it emits `verify_now` with `delay_ms` 700.
  - Two such verdicts in a row pass: `log(step_finished)` with outcome `verified` and the second verdict's `seq` as `frame_seq`, then `say(step_passed)`.
  - One verdict with `p_done` 0.96 passes at once.
  - A verdict with `p_done` 0.3 between two passing verdicts resets the streak.
  - On step 1, two verdicts with `p_next_done` over step 2's threshold give step 1 `inferred` and step 2 `verified`, and `step_index` becomes 2.
  - Two verdicts with the mistake over threshold emit `log(mistake_flagged)` and `say(mistake)` with `clip_keys` `["s2.m1"]`.
  - The same mistake inside 15,000 ms is silent; after 15,000 ms it speaks once more; a third time is silent.
  - A verdict over both the done and mistake thresholds passes and does not flag the mistake.
  - Three verdicts with `p_in_view` 0.2 emit `say(out_of_view)` once, and done and mistake streaks are zero afterwards.
  - A verdict with `blocked: true` counts as out of view.
  - `tick` past `max(30000, expected_seconds × 2000)` emits `say(stuck)` once per step.
  - `check_requested` emits `verify_now` with `delay_ms` 0; the next failing verdict emits `say(check_result)` with `result: "not_yet"`.
  - `skip_requested` with `confirmed: true` gives `self_attested`; with `false` gives `skipped`; on a step with `verification: "assisted"`, `confirmed: false` is ignored.
  - `repeat_requested` emits `say(repeat)` with `clip_keys` `["s2.instruction"]` while on step 2.
  - A verdict whose `step_id` is not the current step changes nothing.
  - Passing the last step emits `say(finished)` and `finish` with reason `completed`.
  - `tick` at 480,001 ms logs the remaining steps as `skipped` and emits `finish` with reason `timed_out`.
  - `end_requested` emits `finish` with reason `ended_early`.
- [x] **Step 2:** Run `pnpm test tests/engine`. Expected: fail.
- [x] **Step 3:** Implement constants, thresholds and the reducer.
- [x] **Step 4:** Run the tests. Expected: pass.
- [x] **Step 5:** Commit.

### Task 4: Database (`watchback-db` + RustyDB), queries and the record

**Files:**
- Create: `crates/watchback-core/src/record.rs`, `crates/watchback-db/src/lib.rs`, `crates/watchback-db/src/queries.rs`, `crates/watchback-db/src/ids.rs`
- Test: `crates/watchback-core/tests/record_tests.rs`, `crates/watchback-db/tests/queries_tests.rs`

**Interfaces:**
- Produces: `WatchbackDb::open_or_create(path)` creating all 5 RustyDB tables from 03; `WatchbackDb::open_temp()` for real-DB unit tests; queries `insert_procedure`, `get_procedure_by_id`, `get_procedure_by_slug`, `update_procedure`, `insert_session`, `get_session`, `finish_session`, `append_events(session_id, events) -> usize`, `list_events(session_id)`, `get_tts_cache`, `put_tts_cache`; `build_record(spec, session, events) -> RecordView`; `new_procedure_id()`, `new_session_id()`, `slug_for(title)`, `hash_ip(ip, salt)`.

- [x] **Step 1: Write failing tests**
  - `appendEvents` with the same `seq` twice stores one row and returns the count of new rows.
  - `buildRecord` shows a step `verified` with `frame_saved: true` when its `step_finished` has an `evidence_url`.
  - `step_finished` with outcome `verified` and `evidence_url: null` gives `frame_saved: false`.
  - An `inferred` step shows the next step's `evidence_url`.
  - A step with no `step_finished` event is `skipped`.
  - `verified_count` counts `verified` and `inferred`.
  - `mistake_flagged` events appear under their step's `corrections` in time order.
- [x] **Step 2:** Run. Expected: fail.
- [x] **Step 3:** Implement the schema, generate the migration with `pnpm db:generate`, implement queries and `buildRecord`.
- [x] **Step 4:** Run the tests; then `pnpm db:migrate` against the Neon database. Expected: tests pass, tables exist.
- [x] **Step 5:** Commit.

### Task 5: Quota guard (`crates/watchback-db`)

**Files:**
- Create: `crates/watchback-db/src/quota.rs`
- Test: `crates/watchback-db/tests/quota_tests.rs`

**Interfaces:**
- Produces: `Limits` (the table in 02, each overridable by `LIMIT_*`); `check_and_count(db, bucket, limit, window, now, amount) -> QuotaCheck`; `pick_voice_kind(db, want, ip_hash, flags, limits, now) -> VoiceKind`; `count_live_minutes(db, minutes, now)`.

- [x] **Step 1: Write failing tests**
  - The tenth call in an hour for a limit of 10 is `ok: true`; the eleventh is `ok: false`.
  - A call in the next hour is `ok: true`.
  - A day window uses the Pacific-time day.
  - `pickVoiceKind` returns `clips` when `LIVE_ENABLED` is not `"true"`.
  - It returns `clips` once `live_minutes:all` has reached 180 for the day.
  - It returns `clips` for the fifth live session from one IP in an hour.
  - It returns `live` when `want` is `duplex` and `DUPLEX_ENABLED` is not `"true"`.
- [x] **Step 2–5:** Run to fail, implement with one atomic upsert per count, run to pass, commit.

### Task 6: Verify

**Files:**
- Create: `src/lib/gemini/client.ts`, `src/lib/gemini/verify.ts`, `src/app/api/sessions/[id]/verify/route.ts`
- Test: `tests/gemini/verify.test.ts`, `tests/api/verify.test.ts`

**Interfaces:**
- Consumes: Tasks 2, 4, 5.
- Produces: `BATCH_VERSION = 1`; `buildQuestionBatch(step: Step, nextStep: Step | null): Record<string, DecisionQuestion>`; `verifyFrame(deps: { decisions: DecisionsClient; now: () => number }, args: { spec: ProcedureSpec; stepId: string; seq: number; frameB64: string; referenceB64: string | null }): Promise<Verdict>`; `DecisionsClient = { create(request): Promise<{ answers: Record<string, { type: string; noul?: number }> }> }`.

- [ ] **Step 1: Write failing tests**
  - For a middle step with one mistake, batch keys are exactly `done`, `m1`, `next_done`, `in_view`.
  - The last step's batch has no `next_done`.
  - Every question ends with "Judge only the LEARNER photo." except `in_view`, whose text matches 04.
  - With a fake client returning `done: 0.91`, `m1: 0.05`, `next_done: 0.02`, `in_view: 0.99`, the verdict has those values, the given `seq`, and `blocked: false`.
  - When the fake client throws an error whose body has `code: "image_safety"`, the verdict has `blocked: true` and zero probabilities.
  - With `referenceB64: null` the input has one image block; otherwise two, the reference first at `low`.
  - The route returns 404 for an unknown session, 413 for a frame over 48,000 bytes, and 429 when `verify:all` is over its limit.
- [ ] **Step 2–5:** Run to fail, implement, run to pass, commit.

### Task 7: Session routes

**Files:**
- Create: `src/app/api/sessions/route.ts`, `src/app/api/sessions/[id]/route.ts`, `src/app/api/sessions/[id]/events/route.ts`, `src/app/api/sessions/[id]/evidence/route.ts`, `src/app/api/sessions/[id]/finish/route.ts`, `src/lib/blob.ts`
- Test: `tests/api/sessions.test.ts`

**Interfaces:**
- Consumes: Tasks 4, 5; from Task 15 later, `createLiveSession`.
- Produces: the five routes with the payloads in 03; `putImage(path: string, bytes: Buffer): Promise<string>` and `putAudio(path, bytes)` in `blob.ts`, taking the store as an injectable dependency.

- [ ] **Step 1: Write failing tests**
  - Creating a session for an unpublished procedure returns 404.
  - With live disabled, the response has `voice.kind: "clips"` and null `interaction_id` and `auth_token`.
  - The eleventh session from one IP in an hour returns 429.
  - Posting the same event batch twice returns `accepted: 3` then `accepted: 0`.
  - Evidence is stored at `sessions/{id}/evidence/{frame_seq}.jpg` and its URL returned.
  - Finish sets `status`, `ended_at` and `duration_ms`, and a second finish does not change them.
  - `GET` returns a `RecordView` built by `buildRecord`.
- [ ] **Step 2–5:** Run to fail, implement, run to pass, commit.

### Task 8: Media source and verifier loop

**Files:**
- Create: `src/client/media/media-source.ts`, `src/client/verifier/verifier-loop.ts`
- Test: `tests/client/verifier-loop.test.ts`

**Interfaces:**
- Produces: `createCameraSource(): Promise<MediaSource>`, `createSampleSource(videoUrl: string): Promise<MediaSource>`, where `MediaSource = { stream: MediaStream; video: HTMLVideoElement; grabFrame(): Promise<Blob>; stop(): void }`; `createVerifierLoop(deps: { grabFrame(): Promise<Blob>; postVerify(seq: number, frame: Blob): Promise<Verdict>; onVerdict(v: Verdict): void; onError(e: Error): void; intervalMs: number }): { start(): void; stop(): void; verifyNow(delayMs: number): void; frameFor(seq: number): Blob | undefined; pause(): void; resume(): void }`.
- A sample source's stream carries a silent audio track.

- [ ] **Step 1: Write failing tests** with fake timers
  - After `start`, `postVerify` is called at 0 ms, 2,500 ms and 5,000 ms with `seq` 1, 2, 3.
  - `verifyNow(700)` adds one call 700 ms later and the regular schedule continues.
  - While a request is in flight, a due tick is skipped, not queued.
  - `frameFor` returns the last five frames and `undefined` for older ones.
  - `pause` stops calls; `resume` restarts them.
  - A rejected `postVerify` calls `onError` and the loop continues.
- [ ] **Step 2–5:** Run to fail, implement, run to pass, commit.

### Task 9: Clips voice

**Files:**
- Create: `src/lib/gemini/tts.ts`, `src/app/api/tts/route.ts`, `src/client/voice/voice-channel.ts`, `src/client/voice/clips-channel.ts`, `scripts/seed/sys-clips.ts`
- Test: `tests/client/clips-channel.test.ts`, `tests/gemini/tts.test.ts`

**Interfaces:**
- Produces: `synthesize(deps, text: string): Promise<Buffer>`; `SYS_CLIPS: Record<string, string>` (the `sys.*` rows in 03); `VoiceChannel` as in 02; `createClipsChannel(deps: { clips: Record<string, string>; play(url: string): PlayHandle; fetchTts(text: string): Promise<string> }): VoiceChannel`, where `PlayHandle = { done: Promise<void>; stop(): void }`.

- [ ] **Step 1: Write failing tests**
  - `say` with two `clip_keys` plays them in order.
  - A second `say` waits for the first to finish.
  - A `say` of kind `mistake` or `out_of_view` stops the current clip, drops queued speech, and plays next.
  - A missing key calls `fetchTts` with the event's `say` text and plays the result.
  - `onCaption` fires with the `say` text immediately, before audio ends.
  - `synthesize` sends the request shape in Call 6 of 04 and decodes `output_audio.data`.
  - `/api/tts` serves a cached line from `tts_cache` without calling Gemini, and returns 429 on the eleventh uncached line for one session.
- [ ] **Step 2–5:** Run to fail, implement, run to pass, commit. Then run `scripts/seed/sys-clips.ts` once to store the `sys.*` clips.

### Task 10: Session controller, session screen, record page

**Files:**
- Create: `src/client/session/session-controller.ts`, `src/app/s/[sessionId]/page.tsx`, `src/app/r/[sessionId]/page.tsx`, `src/app/p/[slug]/page.tsx`, `src/app/page.tsx`, components under `src/components/session/` and `src/components/record/`
- Create: `seed/paper-plane/procedure.json` (hand-made from S1 and S2), `public/samples/paper-plane/mistake.mp4`, `scripts/seed/builtin.ts`
- Test: `tests/client/session-controller.test.ts`, `tests/e2e/sample-run.spec.ts`

**Interfaces:**
- Consumes: Tasks 3, 7, 8, 9.
- Produces: `createSessionController(deps: { engine: { reduce; initialState }; ctx: EngineContext; loop; voice: VoiceChannel; api: { postEvents; postEvidence; finish }; now(): number; onState(view: SessionView): void }): { start(): void; requestCheck(source): void; skip(confirmed: boolean): void; end(): void }`; `SessionView = { stepIndex: number; outcomes; caption: string; banner: { kind: "mistake" | "out_of_view"; text: string } | null; inView: boolean; evidence: { step_id: string; url: string }[]; voiceKind: string; status: string }`.

- [ ] **Step 1: Write failing tests**
  - Given scripted verdicts that pass step 1, `postEvidence` is called before the `step_finished` event is posted, and the posted event carries the returned URL.
  - When `postEvidence` rejects twice, the event is posted with `evidence_url: null`.
  - Events are posted in `seq` order in batches at most every 2 seconds, and all are flushed before `finish`.
  - A `say` effect calls `voice.say` and sets `SessionView.caption` to the event's text.
  - `voice.onFailure` swaps to a clips channel, logs `voice_fallback`, and speaks the `notice` event.
  - When `live` was wanted and the server granted `clips`, the `notice` event is spoken before `start`.
  - A check requested by voice resolves the request handler with the engine's `check_result` text and does not call `voice.say` for it.
  - Five verify errors in a row set `status` to `checking_unavailable`.
  - End-to-end: with `/verify` stubbed by a fixture of verdicts, clicking **Watch a sample run** on the home page reaches `/r/…` showing "Verified by camera" on the passed steps and one correction on step 2.
- [ ] **Step 2:** Run. Expected: fail.
- [ ] **Step 3:** Implement the controller, then the screens to the layout in 01. Plain styling is enough here; Task 19 does the visual pass.
- [ ] **Step 4:** Run `pnpm test && pnpm e2e`. Expected: pass.
- [ ] **Step 5:** Seed the paper-plane procedure, deploy, and run the sample run on the live site against the real Decisions API. Expected: it finishes on a record with the step-2 mistake flagged.
- [ ] **Step 6:** Commit.

---

## M3: Teach

### Task 11: Capture pipeline

**Files:**
- Create: `src/lib/gemini/capture.ts`, `src/app/api/procedures/route.ts`, `src/app/api/procedures/[id]/route.ts`, `src/app/api/procedures/[id]/analyze/route.ts`, `src/app/api/blob/upload/route.ts`
- Test: `tests/gemini/capture.test.ts`, `tests/api/procedures.test.ts`

**Interfaces:**
- Produces: `CAPTURE_PROMPT`, `CAPTURE_PROCESSING`; `advanceProcedure(deps: CaptureDeps, row: ProcedureRow): Promise<Partial<ProcedureRow>>`, where `CaptureDeps = { files: { uploadFromUrl(url, mime): Promise<{ name: string }>; get(name): Promise<{ state: string; uri: string; mimeType: string }> }; interactions: { create(request): Promise<{ id: string }>; get(id): Promise<{ status: string; output_text?: string }> } }`.

- [ ] **Step 1: Write failing tests** with fake deps
  - A row in `uploaded` becomes `file_processing` with `gemini_file_name` set.
  - `file_processing` with a file still `PROCESSING` is unchanged; with `ACTIVE` it becomes `analyzing` with `analysis_interaction_id` set, and the create request has `background: true`, the video block, `CAPTURE_PROMPT` and the draft schema.
  - `analyzing` with status `in_progress` is unchanged.
  - `analyzing` with valid output becomes `drafted` with a normalized `spec`, `title`, and `spec_version` 1.
  - Output with a `rejected_reason` becomes `rejected` with that reason.
  - Invalid JSON the first time restarts the interaction and sets `attempts` to 1; the second time becomes `failed` with an `error`.
  - A file in state `FAILED` becomes `failed`.
  - `POST /api/procedures/[id]/analyze` returns 429 on the fourth analysis from one IP in a day, and 400 when `seconds` is over 180.
- [ ] **Step 2–5:** Run to fail, implement, run to pass, commit.

### Task 12: Teach capture screen

**Files:**
- Create: `src/app/teach/page.tsx`, `src/client/teach/recorder.ts`, `src/client/teach/video-checks.ts`
- Test: `tests/client/video-checks.test.ts`

**Interfaces:**
- Produces: `checkVideo(file: { size: number; type: string }, seconds: number): { ok: true } | { ok: false; message: string }`; `createRecorder(stream: MediaStream, maxSeconds: number): { start(): void; stop(): Promise<Blob>; onTick(cb: (elapsed: number) => void): void }`.

- [ ] **Step 1: Write failing tests**
  - A 181-second video is refused with "Keep the video under 3 minutes."
  - A 101 MB file is refused with "Keep the video under 100 MB."
  - `text/plain` is refused; `video/mp4`, `video/webm` and `video/quicktime` are accepted.
- [ ] **Step 2–4:** Run to fail, implement the helpers and the screen (record now, upload, tips from 01), run to pass.
- [ ] **Step 5:** By hand on the deployed preview: record 20 seconds, see it upload, land on `/teach/[id]` in the analysing stage.
- [ ] **Step 6:** Commit.

### Task 13: Review screen and reference frames

**Files:**
- Create: `src/app/teach/[procedureId]/page.tsx`, `src/client/teach/extract-frame.ts`, `src/app/api/procedures/[id]/reference-frames/route.ts`; modify `src/app/api/procedures/[id]/route.ts` (PATCH)
- Test: `tests/api/procedure-edit.test.ts`

**Interfaces:**
- Produces: `extractFrame(video: HTMLVideoElement, seconds: number): Promise<Blob>` (640×360 JPEG at quality 0.7); PATCH and reference-frame routes with the payloads in 03.

- [ ] **Step 1: Write failing tests**
  - PATCH with a stale `spec_version` returns 409 and leaves the spec unchanged.
  - PATCH with a spec of 13 steps returns 400.
  - PATCH on a published procedure returns 400.
  - A reference frame for key `s2` is stored at `procedures/{id}/ref/s2.jpg` and recorded in `reference_frames`.
  - A reference frame for a key that is neither `start` nor a step id returns 400.
- [ ] **Step 2–4:** Run to fail, implement routes and the review stage: polling, step cards, scrubber, delete and reorder, automatic extraction of all reference frames when the draft arrives (each step's `done_frame_s`, plus `start` at step 1's `clip.start_s`).
- [ ] **Step 5:** Commit.

### Task 14: Calibration, repair, clips, publish

**Files:**
- Create: `src/lib/gemini/calibrate.ts`, `src/app/api/procedures/[id]/calibrate/route.ts`, `src/app/api/procedures/[id]/clips/route.ts`, `src/app/api/procedures/[id]/publish/route.ts`
- Test: `tests/gemini/calibrate.test.ts`, `tests/api/publish.test.ts`

**Interfaces:**
- Consumes: `verifyFrame`, `computeThreshold`, `mistakeThreshold`, `synthesize`.
- Produces: `calibrateStep(deps, args: { spec; stepId; frames: Record<string, string> }): Promise<StepCalibration>`; `repairCheck(deps, args): Promise<Check>`; `clipKeysFor(spec: ProcedureSpec): string[]`.

- [ ] **Step 1: Write failing tests**
  - `calibrateStep` calls `verifyFrame` twice: once with the step's frame as the learner photo, once with the previous step's frame (the `start` frame for `s1`).
  - With fake results 0.92 and 0.08 it returns threshold 0.6, separation 0.84, `weak: false`, and a mistake threshold of `clamp(p_on_correct + 0.35)`.
  - `repair: true` on a weak step replaces the check, recalibrates, and increments `repairs`.
  - A step still weak at `repairs: 2` is saved with `verification: "assisted"`.
  - `clipKeysFor` on the fixture returns `camera_setup`, each `sN.instruction`, and each `sN.mN`.
  - Publish returns 400 when a step has no reference frame, when a step has no calibration entry, or when the calibration's `batch_version` differs from `BATCH_VERSION`.
  - Publish sets `status: "published"` and `published_at` and returns the slug.
- [ ] **Step 2–4:** Run to fail, implement, add the calibrate-and-publish stage to the review screen with a per-step progress list, run to pass.
- [ ] **Step 5:** By hand on the deployed site: teach the figure-8 knot from the S0 expert take, publish, open the link on a phone, complete a run.
- [ ] **Step 6:** Commit.

---

## M4: Live voice

### Task 15: Live channel

**Files:**
- Create: `src/lib/gemini/live.ts`, `src/client/voice/live-channel.ts`; modify `src/app/api/sessions/route.ts`, `src/app/api/sessions/[id]/finish/route.ts`
- Test: `tests/gemini/live.test.ts`, `tests/client/live-channel.test.ts`

**Interfaces:**
- Produces: `LIVE_MODEL`, `LIVE_VOICE`, `LIVE_TOOLS`; `liveSystemInstruction(spec: ProcedureSpec): string`; `createLiveSession(deps, spec): Promise<{ interactionId: string; authToken: string }>`; `createLiveChannel(deps: { connect(): Promise<LiveSession>; grabFrame(): Promise<Blob> }): VoiceChannel`, where `LiveSession = { send(message: string | object): void; receive(): AsyncIterable<LiveServerEvent>; complete(): Promise<void> }`.

- [ ] **Step 1: Write failing tests**
  - `liveSystemInstruction` contains every step's title and instruction and the sentence beginning "You will receive text messages that begin with EVENT".
  - `createLiveSession` requests `store: false`, model `gemini-live-1`, the three tools, `thinking_level: "low"`, and a token expiring 10 minutes from now.
  - `say` sends the string `EVENT ` followed by the JSON of the voice event.
  - A `function_call` named `request_check` calls the request handler and sends a `function_result` with the same `call_id` and `name` and the handler's result.
  - While connected, one `input.video.append` message is sent per 1,000 ms with a JPEG under 48,000 bytes.
  - A final model transcript fires `onCaption` with source `guide`.
  - An `error` event fires `onFailure`.
  - `interaction.requires_reconnection` followed by the stream ending calls `connect` again.
  - Creating a session granted `live` returns an `interaction_id` and `auth_token`; finish adds the session's minutes to `live_minutes:all`.
- [ ] **Step 2–4:** Run to fail, implement, run to pass.
- [ ] **Step 5:** By hand on the deployed site with `LIVE_ENABLED=true`: a camera run of the paper plane where the voice speaks each event, answers one spoken question, and "I'm done, check it" triggers a check.
- [ ] **Step 6:** Commit.

### Task 16: Duplex channel (only if S4 passed)

**Files:** `src/client/voice/duplex-channel.ts`, `tests/client/duplex-channel.test.ts`

- [ ] Implement `VoiceChannel` for `gemini-live-duplex-1` using the mechanism S4 chose, behind `DUPLEX_ENABLED`, with a "Duplex voice (experimental)" option on the procedure page.
- [ ] Test that `say` uses the S4 mechanism and that `onFailure` hands over to clips.

---

## M5: Hardening

### Task 17: Failure states and limits

**Files:** components under `src/components/session/`, `src/components/consent-panel.tsx`; modify the session controller
- Test: `tests/client/failure-states.test.ts`, `tests/e2e/camera-denied.spec.ts`

- [ ] **Step 1: Write failing tests**, one per row of the failure table in 01: camera denied offers the sample run; five verify failures show "Checking is unavailable" and enable `Skip step`; a hidden tab pauses the loop and a visible tab resumes it; 8 minutes ends the session with remaining steps `skipped`; a 429 on session creation shows the quota message.
- [ ] **Step 2–5:** Run to fail, implement, run to pass, commit.

### Task 18: Evaluation harness

**Files:** `scripts/eval/run-eval.ts`, `docs/eval-report.md`

**Interfaces:**
- Consumes: `verifyFrame`, `reduce`, the labelled footage from S0.
- Produces: `pnpm eval` printing, per task and step: detection rate (runs where the step passed while its state was visible), false passes (passed while the state was not visible), median delay from first visible frame to pass, and for the planted mistake: flagged or not, and delay.

- [ ] Replay each labelled take through `verifyFrame` and the reducer at the production interval.
- [ ] Tune the starred constants until both built-in tasks meet the camera-run criteria in 01. Record before and after numbers in `docs/eval-report.md`.
- [ ] Commit.

### Task 19: Interface pass

- [ ] Apply the frontend-design skill to the home, procedure, session, record and teach screens. Phone layout first for the session screen.
- [ ] Check every acceptance line in 01 on the deployed site in Chrome and Safari on a laptop and Safari on an iPhone. Fix what fails.
- [ ] Commit.

### Task 20: Built-in procedures made with the product

- [ ] Film final expert takes and sample learner takes for both tasks.
- [ ] Teach both through the deployed teach flow, review, calibrate, publish.
- [ ] Export each as `seed/{slug}/procedure.json`, set `source: "builtin"`, add `sample_videos`, put the videos in `public/samples/{slug}/`, and confirm `pnpm seed` restores them on an empty database.
- [ ] Commit.

---

## M6: Submission

### Task 21: README, video, form

- [ ] Follow [06-demo-and-submission.md](06-demo-and-submission.md) end to end.
- [ ] Freeze features at noon on Jan 9. After that, fixes only.
- [ ] Submit by 6 PM PT on Jan 10.

---

## Execution

Recommended approach: native, in this session and its successors, one task at a time with a review at each milestone gate. The tasks share types tightly and the calendar is short, so the hand-off cost of a fresh agent per task outweighs its benefit here.
