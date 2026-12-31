# Gemini integration

Every Gemini call the app makes, with the facts it rests on. Facts marked **verified** were read in Google's docs on 2026-12-31; the page is linked. Anything marked **spike** is unproven until the day-one experiment named beside it.

These APIs are newer than most training data. Before changing a call, open the linked page; each docs page also has a plain-markdown version at the same URL with `.md` added.

## Models

| Use | Model | API | Free tier | Paid price |
| :--- | :--- | :--- | :--- | :--- |
| Video to procedure; check repair | `gemini-helium` | Interactions | Yes; per-project limits shown in AI Studio | $1.50 in, $7.50 out per 1M tokens |
| Frame checks; calibration | `gemini-decision-2` | Decisions | 200 RPM, 50,000 TPM, 10,000 RPD | $0.10 per 1M input tokens, no output tokens |
| Live voice | `gemini-live-1` | Live Interactions (WebRTC) | 5 RPM, 65,000 TPM, 20 RPD, 5 concurrent | About $0.04 a minute with video |
| Experimental voice | `gemini-live-duplex-1` | Live Interactions (WebRTC) | 5 RPD, 1 concurrent | $0.105 a minute with video |
| Speech clips | `gemini-3.8-flash-tts` | Interactions | Yes | $1.00 per 1M text in, $18.00 per 1M audio out |

All verified on the [pricing](https://aistudio.google.com/docs/pricing) and [rate limits](https://aistudio.google.com/docs/rate-limits) pages. Tier 1 raises Live 1 to 5,000 RPD and 100 concurrent, Duplex 1 to 500 RPD and 10 concurrent, and Decision 2 to 150,000 RPD and 3M TPM. Tier 1 has a spend limit of $10 per 10 minutes and a billing cap of $250.

SDK: `@google/genai` 3.11.0 or later, with `apiVersion: "v1beta"` for Decisions and Live Interactions (verified, [Live Interactions](https://aistudio.google.com/docs/live-api/live-interactions)).

## Verified facts the design depends on

| Fact | Consequence | Page |
| :--- | :--- | :--- |
| The Decisions API scores every question against shared input in one pass; latency stays nearly flat as questions are added | One request per frame carries the done check, mistake checks, next-step check and in-view check | [Decisions](https://aistudio.google.com/docs/decisions-api) |
| A `noul` answer is the probability of yes, from 0 to 1 on Decision 2 | Thresholds are plain numbers per check | Decisions |
| Adding or removing sibling questions shifts probabilities slightly; calibrate on the production batch shape | Calibration sends exactly the batch the session will send | Decisions |
| Question instructions are text only; images go in the shared input | The reference frame and learner frame are both input blocks | Decisions |
| Image resolution is `low` 280, `medium` 560, `high` 1120 tokens | A check costs about 1,150 tokens | [Media resolution](https://aistudio.google.com/docs/media-resolution) |
| Live sessions need `store: false`, are created with the API key, and are joined with an interaction-scoped token (default life 30 minutes) | The server creates and mints; the browser connects | Live Interactions |
| `gemini-live-1` accepts discrete text turns mid-session (`session.send(text)`) | The engine can make the voice speak on demand | Live Interactions |
| `gemini-live-duplex-1` accepts no mid-session text turns and rejects system-instruction updates | Duplex cannot be driven the same way; it stays experimental | [Full-duplex](https://aistudio.google.com/docs/live-api/duplex) |
| `interaction.update` is rejected on token sessions | Tools and instructions are fixed at creation | Live Interactions |
| `input.video.append` takes one JPEG per second per stream; data-channel payloads must stay under about 48 KiB raw | Frames are 640×360 at quality 0.7 | Live Interactions |
| Live tools are declared at creation; the server emits `function_call`; the client answers with `function_result` | Tool handling lives in the browser | Live Interactions |
| On Duplex, tools slower than about 15–20 s cause filler speech, and tools may be delayed or skipped | No long-running tools; nothing in the record depends on a tool call | Full-duplex |
| A live interaction allows one attached client; connections are drained periodically and announce `interaction.requires_reconnection` | The live channel reconnects to the same interaction id | Live Interactions |
| Video input: Files API up to 2 GB, stored 48 hours; `processing` is `"auto"`, `"agentic"`, `"static"`, or `{ type: "static", fps }` | Capture uploads through the Files API; the mode is a spike variable | [Video understanding](https://aistudio.google.com/docs/video-understanding) |
| `background: true` returns at once; poll `interactions.get(id)` until `status` leaves `in_progress` | The teach pipeline never holds a request open | Video understanding |
| Structured output is `response_format: { type: "text", mime_type: "application/json", schema }`; the text is in `interaction.output_text` | The draft is parsed from `output_text` and validated with Zod | [Structured outputs](https://aistudio.google.com/docs/structured-output) |
| Speech: `response_format: { type: "audio" }`, voice in `generation_config.speech_config`, audio in `interaction.output_audio.data` | Clips are generated once and stored | [Speech generation](https://aistudio.google.com/docs/speech-generation) |
| Free-tier content may be used to improve Google's products; paid content is not | Run on the paid tier before the public sees it | Pricing |

## Call 1: capture (video to draft)

**When:** the teach pipeline reaches `file_processing` with an active file.

```ts
const interaction = await ai.interactions.create({
  model: "gemini-helium",
  input: [
    { type: "video", uri: file.uri, mime_type: file.mimeType, processing: CAPTURE_PROCESSING },
    { type: "text", text: CAPTURE_PROMPT },
  ],
  response_format: { type: "text", mime_type: "application/json", schema: procedureDraftJsonSchema },
  background: true,
});
```

`CAPTURE_PROCESSING` starts as `"auto"`. Spike S2 compares it with `"agentic"` and `{ type: "static", fps: 2 }`, because the docs say agentic helps on short high-motion clips and static loses detail at 1 frame per second.

**Prompt (`CAPTURE_PROMPT`):**

```text
You are turning one expert's demonstration video into a procedure that a camera can check.

Watch the whole video and listen to what the expert says. Return the procedure as JSON matching the schema.

Steps
- 3 to 12 steps, in the order performed. One physical result per step.
- "instruction" is spoken to a learner whose hands are busy: imperative, at most two sentences. When the result cannot be seen from a fixed camera while working, end with "Then hold it up to the camera."
- "clip_start" and "clip_end" are MM:SS marks where the expert performs the step.
- "done_frame" is the MM:SS mark where the finished result of the step is most clearly visible and still.
- "expected_seconds" is how long a beginner needs for the step.

Checks
- A check is a yes/no question about ONE still photo from a learner's camera. It is answerable without motion and without earlier photos.
- Ask about the visible result in positive form, for example "Is the paper folded in half along its long side, forming a narrow rectangle?"
- "yes_means" and "no_means" each describe in one sentence what the photo shows. "no_means" covers the state just before this step.
- The check is false for the previous step's finished result and true for this step's.

Mistakes
- 0 to 2 per step: wrong results a beginner plausibly produces that are visible in one still photo.
- "label" names the wrong result in a few words. "check" follows the rules above and is true when the wrong result is visible. "correction" is one or two spoken sentences naming what is wrong and how to fix it.

Refusal
- When the video shows medical, electrical, chemical or weapons work, any task where a wrong step could injure someone, or no hands-on task, set "rejected_reason" to one sentence and return an empty "steps" array.
```

**Handling:** parse `output_text`, validate against `ProcedureDraft`, then `normalizeDraft` converts marks to seconds, assigns ids `s1…` and `m1…`, clamps counts and lengths, and sorts steps by `clip_start`. A draft that fails validation is retried once, then the procedure is `failed`.

**Cost:** a 3-minute video is roughly 20,000–55,000 input tokens, so under $0.10.

## Call 2: verify (one frame)

**When:** every `VERIFY_INTERVAL_MS` during a session, plus confirmation frames.

```ts
const result = await ai.decisions.create({
  model: "gemini-decision-2",
  input: [
    { type: "text", text: `Task: ${spec.title}. Step ${n} of ${N}: ${step.title}.\nREFERENCE photo, the expert's finished result for this step:\n` },
    { type: "image", data: referenceB64, mime_type: "image/jpeg", resolution: "low" },
    { type: "text", text: "\nLEARNER photo, the live camera frame to judge:\n" },
    { type: "image", data: frameB64, mime_type: "image/jpeg", resolution: "medium" },
  ],
  questions: buildQuestionBatch(step, nextStep),
});
```

**Question batch (`buildQuestionBatch`).** Keys are fixed so calibration and sessions send the same shape:

| Key | Question | `true_description` | `false_description` |
| :--- | :--- | :--- | :--- |
| `done` | `step.done_check.question` + " Judge only the LEARNER photo." | `yes_means` | `no_means` |
| `m1`, `m2` | each `mistake.check.question` + " Judge only the LEARNER photo." | its `yes_means` | its `no_means` |
| `next_done` | the next step's done question, same suffix; omitted on the last step | its `yes_means` | its `no_means` |
| `in_view` | "Are a person's hands or the item being worked on clearly visible in the LEARNER photo?" | "Hands or the work item are visible and sharp enough to judge." | "No hands and no work item are visible, or the photo is too dark or blurred to judge." |

The docs advise positive phrasing and note that the model never sees question keys, which is why each question is written out in full.

The verify route loads the session's procedure and the step's reference photo from a per-instance cache keyed by session id and frame URL, so a warm instance makes no database or Blob read per frame.

**Result:** `answers[key].noul` becomes `p_done`, `mistakes[].p`, `p_next_done`, `p_in_view` in a `Verdict`. A safety block (HTTP 400 with a `code`) returns a verdict with `blocked: true`; the engine treats it as out of view.

**Spike S1 decides:** whether the reference photo helps (flag `VERIFY_USE_REFERENCE`), which resolution to use, the interval, and whether Decision 2 separates states well enough at all. The fallback is the same questions sent to `gemini-helium` at `thinking_level: "minimal"` with a JSON schema of numbers.

**Cost:** about 1,150 tokens a call. At 24 calls a minute that is about 28,000 tokens a minute per session: inside the free 50,000 TPM for one session, and about $0.003 a minute on the paid tier.

## Call 3: calibration and check repair

**When:** the teacher presses calibrate, one step per request.

For step *i* with reference frames `R[i]` (its done state) and `R[i-1]` (the state before it; the start frame for step 1):

1. Send the production batch with `R[i]` as the learner photo. Record `p_pos = done`, and each mistake's probability as `p_on_correct`.
2. Send it again with `R[i-1]` as the learner photo. Record `p_neg = done`.
3. `threshold = clamp((p_pos + p_neg) / 2, THRESHOLD_MIN, THRESHOLD_MAX)`; `separation = p_pos − p_neg`; `weak = separation < WEAK_SEPARATION`.
4. Each mistake's threshold is `clamp(p_on_correct + 0.35, THRESHOLD_MIN, THRESHOLD_MAX)`.

During calibration the reference photo slot holds `R[i]` as it will in a session.

**Repair.** A weak step can be rewritten once or twice by Helium:

```ts
const interaction = await ai.interactions.create({
  model: "gemini-helium",
  input: [
    { type: "text", text: "Photo A, the state before the step:\n" },
    { type: "image", data: beforeB64, mime_type: "image/jpeg" },
    { type: "text", text: "\nPhoto B, the finished result of the step:\n" },
    { type: "image", data: doneB64, mime_type: "image/jpeg" },
    { type: "text", text: repairPrompt(step, pPos, pNeg) },
  ],
  response_format: { type: "text", mime_type: "application/json", schema: checkJsonSchema },
  generation_config: { thinking_level: "low" },
});
```

**Prompt (`repairPrompt`):**

```text
A yes/no check is meant to be true for photo B and false for photo A, but a vision model scored it {pPos} on B and {pNeg} on A.

Step: {step.title}. Instruction: {step.instruction}
Current question: {step.done_check.question}

Write a better check as JSON. Name the single visible difference between A and B that is easiest to see in a small photo. Use positive form. "yes_means" describes B; "no_means" describes A.
```

A step still weak after two repairs is set to `verification: "assisted"`: the guide asks the learner to confirm, and the record says "Confirmed by learner".

## Call 4: live voice

**Server, when a session is granted the `live` channel:**

```ts
const interaction = await ai.interactions.create({
  model: "gemini-live-1",
  store: false,
  system_instruction: liveSystemInstruction(spec),
  tools: LIVE_TOOLS,
  generation_config: { thinking_level: "low", speech_config: [{ voice: LIVE_VOICE, language: "en-US" }] },
  api_version: "v1beta",
});
const { auth_token } = await ai.interactions.authTokens.create(interaction.id, {
  expire_time: new Date(Date.now() + 10 * 60 * 1000).toISOString(),
  api_version: "v1beta",
});
```

**Browser:**

```ts
const ai = new GoogleGenAI({ apiKey: authToken, apiVersion: "v1beta" });
const session = await ai.interactions.connect(
  interactionId,
  { transport: new InteractionWebRTCTransport({ mediaStream, audioElement }), api_version: "v1beta" },
  { timeout_ms: 30_000 },
);
session.send(`EVENT ${JSON.stringify(voiceEvent)}`);                                   // speak
session.send({ event_type: "input.video.append", mime_type: "image/jpeg", data });    // one frame a second
session.send({ event_type: "function_result", call_id, name, is_error: false, result });
```

The receive loop handles `function_call`, `output.transcript.delta` with `transcription_type` other than `interim` (captions), `interaction.requires_reconnection` (reconnect to the same id), and `error` (fail over to clips).

**System instruction (`liveSystemInstruction`):**

```text
You are the voice of Watchback. You guide one person through a hands-on task while they work. Their hands are busy, so every reply is one or two short sentences.

A separate checker watches the camera and decides when a step is done or wrong. Progress comes only from the checker.

You will receive text messages that begin with EVENT followed by JSON. When one arrives, speak its "say" text right away, naturally and close to the wording given.

When the person says they have finished a step or asks you to check, call request_check, then speak the "say" text from its result.
When they ask to see it done, call show_expert_clip.
When they ask to skip a step, call skip_step.
When they ask a question about the task, answer briefly from the procedure below. When the answer is not there, say you are not sure.
Tell them a step is complete only after an EVENT of kind "step_passed" or a request_check result says so.

Procedure: {title}
{n}. {step.title}: {step.instruction}
```

**Tools (`LIVE_TOOLS`):**

| Name | Parameters | Result |
| :--- | :--- | :--- |
| `request_check` | none | `{ result: "passed" \| "not_yet" \| "mistake", say: string }` after one immediate verify |
| `show_expert_clip` | none | `{ say: "Playing the expert's clip." }`; the screen replays the clip |
| `skip_step` | `{ confirmed: boolean }` | `{ say: string }` with the next instruction |

Each tool returns within a few seconds.

**Spike S3 proves:** a text turn makes the model speak within 2 seconds in at least 9 of 10 tries on a token session; the model does not announce completion unprompted; a text turn sent while the model is speaking behaves acceptably.

## Call 5: experimental Duplex voice

Not built until spike S4 passes. Duplex 1 is designed for hands-free camera guidance and can interject on its own, but it cannot be told to speak by text. S4 tries two ways to make its interjections dependable:

1. The docs' camera-guidance template plus the verbatim `Model interruption frequency: HIGH.` block, with the procedure in the system instruction, measuring how often it calls out the planted mistake unprompted.
2. A status strip drawn onto each frame sent with `input.video.append` (large text such as `STEP 2: WRONG FOLD`), with an instruction to speak whenever the strip changes.

Either way the step engine remains the source of the record. If neither reaches 8 of 10, Duplex is dropped and the write-up says why.

## Call 6: speech clips

**When:** publishing, one clip per request; and `/api/tts` for an uncached line.

```ts
const interaction = await ai.interactions.create({
  model: "gemini-3.8-flash-tts",
  input: [{ type: "user_input", content: [{ type: "text", text, annotations: [{ type: "speech_metadata", style: "calm, clear, encouraging" }] }] }],
  response_format: { type: "audio" },
  generation_config: { speech_config: [{ voice: CLIP_VOICE }] },
});
const wav = Buffer.from(interaction.output_audio.data, "base64");
```

Clips are stored in Blob under the keys listed in [03-data-schema.md](03-data-schema.md#blob-layout). A procedure of 8 steps needs about 25 clips and costs about $0.06 on the paid tier. `LIVE_VOICE` and `CLIP_VOICE` are chosen in spike S3 so both channels sound alike.

## Cost model

| Item | Estimate |
| :--- | :--- |
| One 4-minute session, live voice | $0.16 voice + $0.01 checks |
| One 4-minute session, clips voice | $0.01 |
| One 4-minute session, Duplex | $0.42 voice + $0.01 checks |
| One taught procedure | $0.10 capture + $0.06 clips + calibration under $0.01 |
| Development and spikes | About $10 |
| Judging week at 150 live sessions and 40 taught procedures | About $32 |

The quota guard's defaults keep a worst day under about $10.

## Open items

| Item | Settled by |
| :--- | :--- |
| Does Decision 2 separate step states on real frames, and how fast is it? | S1 |
| Does the reference photo help or hurt? | S1 |
| Which video processing mode gives usable steps and marks? | S2 |
| Do text turns drive Live 1 reliably on a token session? | S3 |
| Can Duplex interject dependably? | S4 |
| Helium and speech free-tier daily limits | Read them in the AI Studio rate-limit view for the project |

## Rules for changing Gemini code

- Every call goes through `src/lib/gemini/`. Routes and components import from there.
- Model ids, voices, resolutions and the processing mode are named constants in that folder.
- A changed question batch means every published procedure is recalibrated; bump `BATCH_VERSION`.
- Prompts live beside the call that uses them, as exported constants, so tests can snapshot them.
