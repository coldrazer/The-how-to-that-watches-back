# Demo and submission

What to film, what to say, and what to hand in. Rules quoted here come from the participant guide you pasted on Dec 31; the two PDF guides (Builder Guide, Submission Guide) were not read in full, so read the Submission Guide yourself before submitting.

## Built-in tasks

| Task | Props | Why it suits a camera |
| :--- | :--- | :--- |
| Paper dart plane, 5–6 folds | One sheet of white paper on a dark surface | Each fold changes the outline; a judge has paper at hand |
| Figure-8 knot, 4–5 moves | 60 cm of thick, bright cord on a plain surface | The loop shapes are large and distinct |

A task qualifies when it has 4 to 7 steps, every step ends in a result that looks different in a still photo, the whole thing takes 60 to 120 seconds, a wrong result is easy to stage, and nothing about it can hurt anyone. Spike S1 confirms both tasks or replaces them.

## Filming

Three takes per task. All footage is ours; anyone on camera has agreed to appear; no logos, music or other people's material in frame.

| Take | Content | Length |
| :--- | :--- | :--- |
| Expert | The task done once, narrated aloud | 60–120 s |
| Learner, correct | The task done by following the guide, each result held in view | 60–90 s |
| Learner, mistake | Same, with the wrong result at step 2 shown, then fixed | 60–90 s |

Rules for every take:

- Fixed camera, landscape, 720p or 1080p, hands and work filling most of the frame.
- Even light from the front or above. No window behind the work.
- A plain surface that contrasts with the work.
- Hold each finished result still and in view for five seconds. Checks need two frames a few seconds apart.
- In the mistake take, the wrong result is in view by about 0:20 so the catch lands inside the first 30 seconds.

The learner takes are both the evaluation set (S0, Task 18) and the sample-run videos.

## The two-minute video

Judges watch only the first two minutes. Slide-only videos are not accepted, so everything shown is the running app. Captions stay on. Target length 1:55.

| Time | Picture | Words |
| :--- | :--- | :--- |
| 0:00–0:08 | The expert folding, inside the teach screen, recording | "An expert shows the task once. One take." |
| 0:08–0:20 | The draft steps appear; calibration marks each step `Strong` | "Gemini writes the steps and a visual check for each, then tests every check against the expert's own frames." |
| 0:20–0:50 | A learner follows the voice. Wrong fold. Red banner and the voice within seconds. Fix. Green check, evidence frame drops into the strip | Mostly the guide's own voice. One line over it: "It watches the next person and speaks up when a result is wrong." |
| 0:50–1:05 | The record: frames per step, one step labelled "Confirmed by learner" | "Every step ends on proof, and the record says plainly when the camera didn't verify one." |
| 1:05–1:30 | The architecture diagram, then the live verdict numbers moving in the app | "Four Gemini models at run time. Helium reads the video. Decision 2 scores a frame every two and a half seconds. A deterministic engine decides. Live 1 is the voice." |
| 1:30–1:48 | The knot task taught and run, sped up; the evaluation numbers | "It works on a task it has never seen. On our test clips it verified X of Y steps and caught the planted mistake N times in 10." |
| 1:48–1:55 | The home page and URL | "Try the sample run. No camera needed." |

Host it as a public link on YouTube, Vimeo or Loom. English audio.

## Submission form

| Field | Content |
| :--- | :--- |
| Title | Watchback (or the final name) |
| One-line pitch, 150 characters max | "Film an expert doing a hands-on task once. The next person gets a voice guide that watches them do it and speaks up when a step goes wrong." (139) |
| Description | Draft below |
| Live app URL | Production URL; opens the home page with the sample run one click away |
| Code | Public GitHub repository |
| Demo video | Public link, under 2 minutes |
| How you used the Gemini API and Google tools, 150–300 words | Draft below |
| Team | Names |
| Eligibility and rules | Confirm after reading the Official Rules |

### Description draft

> Hands-on skills are taught by standing next to someone. When the person who knows the task is busy, retired or in another building, the knowledge stays with them. Watchback lets an expert record a task once. Gemini turns the video into steps with a visual check for each result and tests those checks against the expert's own frames. The next person props up a phone and is talked through the task while every frame is checked: a wrong result is called out in seconds, a finished step is confirmed with a saved frame, and the run ends on a record that says exactly what the camera verified. It is for anyone who trains people to do things with their hands: workshops, kitchens, labs, repair benches.

### Gemini usage draft

Fill the bracketed numbers from `docs/eval-report.md`. Keep it between 150 and 300 words.

> Watchback calls four Gemini models at run time. Gemini Helium, through the Interactions API with native video input, structured output and background execution, watches the expert's video and writes the procedure: ordered steps, a yes/no visual check for each finished result, and checks for common wrong results. Gemini Decision 2, through the Decisions API, is the verifier. At publish time it scores every check against the expert's own frames and each threshold is set from the measured gap; weak checks are rewritten by Helium or downgraded to learner-confirmed. During a session it scores a camera frame every 2.5 seconds, answering the done check, the mistake checks, a next-step check and an in-view check in a single request. A deterministic step engine turns those probabilities into outcomes, so nothing in the record depends on a voice model choosing to act. Gemini Live 1, through the Live Interactions API over WebRTC with interaction-scoped tokens, is the voice: the engine sends events as text turns, the model speaks them, answers spoken questions, and calls a tool when the learner says they are done. Gemini 3.8 Flash TTS pre-generates every instruction and correction, so guidance continues when live capacity runs out. The sample run feeds a recorded learner through the same live calls. On our labelled clips the verifier passed [X] of [Y] steps with a median delay of [Z] seconds and caught the planted mistake in [N] of 10 runs. Third-party and pre-existing libraries: Rust (Axum, Tokio), RustyDB (pre-existing Apache-2.0 embedded Rust database by the author), Next.js, Vercel hosting and Blob storage, Fly.io/Railway hosting. [State the AI coding tools used.]

## README outline

1. What it is, in two sentences, with the live link and the video.
2. Try it: sample run, camera run, teach your own.
3. How it works: the diagram from 02 and the five-step loop.
4. Gemini at run time: the model table from 04.
5. Results: the evaluation table.
6. What was built during the hackathon: everything in the repository, with the date of the first commit.
7. Disclosures: every dependency, the hosting services, and the AI coding tools used.
8. Run it locally.
9. Limits and what it is not for.
10. Licence.

## Before submitting

- [ ] The live URL opens in a private window with no login, and the sample run finishes with the sound off.
- [ ] A camera run works on a phone.
- [ ] `LIVE_ENABLED` and `TEACH_ENABLED` are on; limits are set; a billing alert is set.
- [ ] The repository is public, the README is complete, and no secret is in the history.
- [ ] The video is public, under two minutes, and shows only what was built in the window.
- [ ] The Submission Guide PDF and the Official Rules have been read.
- [ ] Every form field is filled; the pitch is under 150 characters; the usage text is 150–300 words.
- [ ] Submitted by 6 PM PT on Jan 10, with a screenshot of the confirmation.

## Judging week, Jan 11–16

- Keep the site and the database up until winners are announced.
- Check spend and the health route each morning.
- Deploy only to fix an outage. The submission should stay what it was at the deadline.
- If live voice capacity runs out, the clips fallback covers it; raise `LIMIT_LIVE_MINUTES_PER_DAY` only if spend allows.
