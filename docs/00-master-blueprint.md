# Watchback: master blueprint

Status: draft v1, written 2026-12-31, waiting for your review. No code exists yet.
"Watchback" is a working title.

## The idea in one line

Film an expert doing a hands-on task once. The next person gets a voice guide that watches them do it, catches wrong results as they happen, and leaves a record of what was verified.

Submission pitch (139 of 150 characters):

> Film an expert doing a hands-on task once. The next person gets a voice guide that watches them do it and speaks up when a step goes wrong.

## The loop

1. **Teach.** An expert records a 1–3 minute narrated video. Gemini Helium turns it into ordered steps, each with a yes/no visual check for "done" and for common wrong results.
2. **Calibrate.** Every check is run against the expert's own frames. Checks that cannot tell the done state from the previous state are repaired or downgraded before anyone relies on them.
3. **Guide.** A learner props up a phone or laptop. Every 2.5 seconds a frame goes to the Gemini Decisions API. A small state machine (the *step engine*) turns the probabilities into "step passed", "wrong result", or "can't see your work".
4. **Speak.** A Gemini Live session voices each engine event and answers the learner's spoken questions. If live capacity runs out, pre-generated speech clips take over.
5. **Record.** The session ends on a shareable record: each step, how it was verified, the evidence frame, and any corrections.

The design rule behind all of it: **the engine decides, the voice explains.** Google's own docs describe live interjections as soft steering and say declared tools "may occasionally be delayed or skipped", so nothing that goes into the record depends on the voice model choosing to act.

## Hackathon constraints that bind the design

| Constraint | Source | What it forces |
| :--- | :--- | :--- |
| Submissions close Jan 10, 2027, 11:59 PM PT | Participant guide | Feature freeze Jan 9 noon; submit by Jan 10 6 PM PT |
| Every project must call the Gemini API at runtime | Participant guide | Verifier, voice and capture all run live, including in the sample run |
| Live app URL judges can test immediately, no paywall | Participant guide | No login; a sample run that needs no camera or props |
| Public GitHub repo; new work only | Participant guide | Repo history starts inside the build window; dependencies disclosed in the README |
| Demo video 1–2 minutes; only the first 2 minutes are watched | Participant guide | The mistake-catch must land in the first 30 seconds |
| Rubric: technical execution 40, impact 25, innovation 20, demo 15 | Participant guide | Reliability and depth of Gemini use come first |
| No build-window API credits | Participant guide | Paid Tier 1 budget, plus a fallback that works at zero live quota |
| Avoid list includes dashboards, image analyzers, chatbots, sports coaches | Participant guide | The main screen is the guided session; product copy says "guide", never "coach" |

## Scope

**Must ship**

- Teach flow: record or upload, analysis, review and edit, calibration, publish to a link.
- Guide flow with camera, on phone and laptop browsers.
- Sample run: the same pipeline fed by a bundled learner video that makes a mistake at step 2.
- Voice through Gemini Live 1, with the speech-clip fallback.
- Record page.
- Two built-in procedures filmed by us.
- Usage caps and kill switches, because the app is public and unauthenticated.

**Stretch, in order**

1. Duplex mode (Gemini Live Duplex 1) as an opt-in experimental voice.
2. Offline evaluation report in the README (per-step detection rate and delay on labelled clips).
3. PDF export of the record.

**Not building**

Accounts, teams, a procedure library, languages other than English, native apps, video editing, procedures longer than 12 steps or 3 minutes of source video.

**Would make this a failure even if it works**

- A record that claims verification the system did not do. Unverified steps are labelled as self-attested.
- A dashboard or chat window as the main screen.
- Storing learner video. Only evidence frames are kept.
- Guidance for medical, electrical or other safety-critical work. The capture prompt refuses these.

## Decisions

"Verified" means I read it in Google's docs on 2026-12-31. "Spike" means a day-one experiment settles it. Everything else is my call and yours to overrule.

| # | Decision | Why | Status |
| :--- | :--- | :--- | :--- |
| D1 | The step engine decides; the voice explains | Live interjections are soft-steered and tools can be skipped | My call |
| D2 | Verifier is `gemini-decision-2` on one still frame every 2.5 s | Returns calibrated probabilities with zero output tokens; docs list reacting to video frames in real time as a use; 10,000 requests a day free | Spike S1 |
| D3 | Default voice is `gemini-live-1` over WebRTC, driven by text turns from the engine | It accepts mid-session text turns. Duplex 1 rejects them | Verified, then spike S3 |
| D4 | Fallback voice is pre-generated clips from `gemini-3.8-flash-tts` | Every instruction and correction is known at publish time, so the fallback costs nothing at run time | My call |
| D5 | The sample run feeds a bundled video through the real pipeline | Judges without a webcam still see live Gemini calls catch the mistake | My call |
| D6 | Capture uses `gemini-helium` with structured output and background execution | Free tier, 1M context, native video input | Spike S2 |
| D7 | Calibrate every check at publish time | Thresholds must be measured, and the docs say to calibrate on the production question batch | My call |
| D8 | Rust Cargo workspace (`watchback-core` pure engine/schemas, `watchback-db` embedding `coldrazer/RustyDB`, `watchback-server` Axum API on Fly.io/Railway with a persistent volume) + thin Next.js/TypeScript UI on Vercel with Vercel Blob, Vitest, Playwright | Embeds RustyDB directly in-process with zero DB network hop; Rust owns domain logic, storage, quota guard, and Gemini REST calls; browser stays thin for React UI, camera/canvas, and WebRTC Live voice. `RustyDB` stays private during dev, goes public before Jan 10, and is disclosed in the README as a pre-existing Apache-2.0 library. | Approved |
| D9 | No accounts; taught procedures are link-only | Removes moderation and auth from a 10-day build | My call |
| D10 | Paid Tier 1 from day one | Free Live 1 allows 20 requests a day; free-tier content may be used to improve Google's products, paid is not | Needs your OK |
| D11 | Built-in tasks: paper dart plane and a figure-8 knot in bright cord | Large, high-contrast end states that survive 1 frame per second | Spike S1 |
| D12 | English only | Duplex 1 is optimized for English; one language keeps checks comparable | My call |

Rejected: Firebase or Cloud Run hosting (all-Google, but slower to set up from here); the voice model as the judge of step completion (not deterministic); cable coiling as a demo task (the over-under twist is invisible at 1 frame per second).

## Questions only you can answer

1. **Budget.** Tier 1 needs a prepay, usually $5. I estimate $20–40 in total. Is that acceptable? If you have a Google AI Pro or Ultra plan, check whether it carries API credits.
2. **Team.** Solo, or up to three others? The build plan assumes solo with me.
3. **Filming.** Can you film yourself as the expert and one more take as the learner, with paper, a bright cord and good light? Day one needs this footage.
4. **Name.** Keep "Watchback" or pick another before the repo is created.
5. **Accounts.** Which GitHub account owns the public repo, and is a Neon database acceptable?

## Schedule

| Day | Date | Goal |
| :--- | :--- | :--- |
| 0 | Thu Dec 31 | Blueprints approved; accounts and billing set up |
| 1 | Fri Jan 1 | Film raw footage; run spikes S1–S4; lock tasks and voice mode |
| 2 | Sat Jan 2 | Scaffold, schema, step engine, verify route |
| 3 | Sun Jan 3 | Sample run works end to end with clip voice; record page |
| 4 | Mon Jan 4 | Teach pipeline through to a draft procedure |
| 5 | Tue Jan 5 | Review screen, calibration, publish |
| 6 | Wed Jan 6 | Live voice |
| 7 | Thu Jan 7 | Caps, fallbacks, error states, deploy hardening |
| 8 | Fri Jan 8 | Evaluation, threshold tuning, interface polish, optional Duplex mode |
| 9 | Sat Jan 9 | Freeze at noon; shoot and cut the video; README and write-up |
| 10 | Sun Jan 10 | Fresh-device check; submit by 6 PM PT |

## Document map

| File | Read it when |
| :--- | :--- |
| [01-product-spec.md](01-product-spec.md) | Deciding what a screen shows or how a flow behaves |
| [02-architecture.md](02-architecture.md) | Deciding where code lives or how parts talk |
| [03-data-schema.md](03-data-schema.md) | Touching a table, a stored JSON shape or an API payload |
| [04-gemini-integration.md](04-gemini-integration.md) | Writing or changing any Gemini call, prompt or quota rule |
| [05-build-plan.md](05-build-plan.md) | Picking up the next task |
| [06-demo-and-submission.md](06-demo-and-submission.md) | Filming, writing the README or submitting |
| [07-risks-and-test-plan.md](07-risks-and-test-plan.md) | Testing, or when something behaves badly |

## Glossary

| Term | Meaning |
| :--- | :--- |
| Procedure | One task captured from one expert video; an ordered list of steps |
| Step | An instruction, a done check, up to two mistake checks, a reference frame and a clip range |
| Check | A yes/no question about one still frame, answered by the Decisions API as a probability |
| Calibration | Running checks against the expert's frames to set each threshold |
| Session | One learner's run through a procedure |
| Verdict | The probabilities returned for one frame |
| Step engine | The pure state machine that turns verdicts into step outcomes and spoken events |
| Evidence frame | The stored frame on which a step passed |
| Record | The page that shows a finished session |
| Voice channel | How the app speaks: `live`, `duplex` (experimental) or `clips` |
| Sample run | A session whose camera is a bundled learner video |
