# Risks and test plan

## Risks

| # | Risk | Early signal | Response |
| :--- | :--- | :--- | :--- |
| R1 | The verifier cannot tell step states apart from one frame | Spike S1 differences under 0.40 | Try Helium as the scorer; then simpler, larger tasks; if no pair of tasks passes, stop and rethink before building |
| R2 | Checks feel slow | S1 latency over 1.5 s; catch delay over 6 s in evaluation | Shorten the interval, lower the resolution, rely on the instant-pass rule |
| R3 | The live voice claims progress on its own, or lags | S3 counts | Ship clips as the default voice and live as an option |
| R4 | Capacity or spend runs out during judging | 429s in logs; spend alert | The quota guard degrades to clips; raise limits only within budget |
| R5 | A judge teaches an arbitrary task and gets poor steps | S2 ratings; first outside tests | The review screen lets them fix steps; calibration labels weak checks honestly; the home page leads with the built-in tasks |
| R6 | Phone browsers block camera, audio or WebRTC | Day-3 phone test | Start everything from a button press; clips work without WebRTC; test Safari early, not on day 9 |
| R7 | A judge has no camera or props | n/a | The sample run |
| R8 | Disqualification: prior work, unclear contributions, assets without rights, or failing Gemini verification | n/a | New repository inside the window, README section on what was built, own footage only, every feature makes live Gemini calls |
| R9 | The preview Live Interactions API changes mid-build | A daily smoke test fails | Pin the SDK version; keep the clips channel independent of it |
| R10 | The genre is crowded with camera helpers | n/a | The video leads with "taught once" and the record, not with the camera |
| R11 | Frames of people are sent to an API | n/a | Consent panel; paid tier; store evidence frames only |
| R12 | Someone teaches a dangerous task | n/a | The capture prompt refuses; the copy says what the product is not for |
| R13 | The schedule slips | A milestone gate missed by a day | Use the cut list below |

### Cut list

Cut in this order when a milestone is a day late:

1. Duplex mode.
2. Record export.
3. Video upload in teach (keep record-now).
4. The second built-in task's sample run.
5. Live voice as the default (ship clips as default, live as an option).

Never cut: the sample run, the verifier, the record, the usage caps.

## Test layers

| Layer | Tool | Covers | Runs |
| :--- | :--- | :--- | :--- |
| Unit | Cargo test / Vitest | Rust schemas, step engine, thresholds, record building (`watchback-core`), client verifier loop and voice channels with fakes | Every task |
| Data | Cargo test (temp RustyDB) | Queries, quota guard, Axum routes against real temporary RustyDB directories | Every task |
| End to end | Playwright | Sample run and failure states with `/verify` stubbed by fixtures | Each milestone |
| Evaluation | `pnpm eval` | The real Decisions API on labelled footage: detection rate, false passes, delay | After S1, after any check or constant change, before submission |
| Manual | Checklist below | Real devices, real voice | Each milestone |

Unit and data tests never call Gemini. Only the spikes, the evaluation and manual runs spend quota.

## Manual checks

**Devices**

| Device | Browser | Sample run | Camera run | Teach |
| :--- | :--- | :--- | :--- | :--- |
| Laptop | Chrome | ✓ | ✓ | ✓ |
| Laptop | Safari | ✓ | ✓ | ✓ |
| iPhone | Safari | ✓ | ✓ | record-now |
| Android phone, if available | Chrome | ✓ | ✓ | record-now |

**Judge drill**, run in a private window before every milestone gate from M2 on:

1. Open the live URL. Start the sample run in one click.
2. With the sound off, confirm the captions, the red banner at step 2, the evidence strip and the record.
3. Repeat with live voice disabled.
4. Start a camera run with one sheet of paper.

**Quota drill**, once in M5:

1. Set every limit to 1 on a preview deployment.
2. Confirm: the second session from one IP is refused with a clear message; a session after the live cap starts in recorded voice and says so; teach shows the paused message.

**Daily smoke during judging week**

1. `/api/health` reports `live` and `teach` true.
2. A sample run finishes on a record.
3. Spend since yesterday is within the budget.

## Done

The project is done when every acceptance line in [01-product-spec.md](01-product-spec.md#acceptance-criteria) is true on the production URL, the evaluation report is in the README, and the checklist in [06-demo-and-submission.md](06-demo-and-submission.md#before-submitting) is complete.
