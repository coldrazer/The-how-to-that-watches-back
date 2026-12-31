# Watchback

A web app for the Gemini New Year Hackathon. An expert films a hands-on task once; the next person gets a voice guide that checks their work by camera. Submissions close Jan 10, 2027; we submit by 6 PM PT.

## Start here

The next unchecked box in `docs/05-build-plan.md` is the current task. Work one task at a time, tests first.

## Where things are decided

| Read | Before |
| :--- | :--- |
| `docs/00-master-blueprint.md` | questioning scope, a decision, or a term |
| `docs/01-product-spec.md` | building or changing a screen, a flow, or any wording |
| `docs/02-architecture.md` | adding a file, a route, or a constant |
| `docs/03-data-schema.md` | touching a table, stored JSON, or a payload |
| `docs/04-gemini-integration.md` | writing or changing a Gemini call, prompt, model id, or quota |
| `docs/06-demo-and-submission.md` | filming, writing the README, or submitting |
| `docs/07-risks-and-test-plan.md` | something fails, or a milestone slips |

## Rules the code can't tell you

- **The engine decides, the voice explains.** Step outcomes come only from the step engine acting on verifier probabilities. Voice models speak the engine's events.
- **Gemini's current APIs are newer than your training data.** Open the docs page linked in `docs/04-gemini-integration.md` before writing or changing a call; adding `.md` to its URL gives plain text.
- Every Gemini server call lives in `crates/watchback-server/src/gemini/`. Browser WebRTC live voice lives in `src/client/voice/`. Every tunable number lives in `crates/watchback-core/src/constants.rs`.
- Names come from `docs/03-data-schema.md`. When code and that file differ, change both in the same commit.
- Tests use fakes for Gemini and real temporary RustyDB directories for storage. Only the spikes, `cargo run --bin eval`, and manual runs spend Gemini quota.
- Product copy says "guide". The hackathon's avoid list names coaches, so the word "coach" stays out of the app, the README, and the video.
- The record states what happened. A step the camera did not verify is labelled as confirmed by the learner, or skipped.
- A spike result changes the docs first: the decision table in 00 and the constants in 02, then the code.
- Hackathon rules: all work is new and made inside the build window, which opened Dec 31, 2026 at 9 AM PT. The repository is public, so secrets stay in environment variables, and the README lists every dependency (including `coldrazer/RustyDB`, disclosed as a pre-existing Apache-2.0 embedded database library) and the AI tools used.
