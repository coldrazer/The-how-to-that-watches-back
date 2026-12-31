# Product spec

What each person sees and does. Terms are defined in the [glossary](00-master-blueprint.md#glossary).

## People

| Person | Wants | Constraint |
| :--- | :--- | :--- |
| Teacher | To hand off a task without writing instructions | Has one take and five minutes |
| Learner | To do the task right the first time, hands busy | Looks at the screen only between steps |
| Judge | To see it work in under a minute | May have no webcam, no props, and the sound off |

The judge constraint shapes two rules that apply everywhere: **captions are always on**, and **every flow starts in one click**.

## Screens

| Route | Screen | Purpose |
| :--- | :--- | :--- |
| `/` | Home | Two built-in procedures and the teach entry |
| `/p/[slug]` | Procedure | What the task is, what you need, how to start |
| `/s/[sessionId]` | Session | The guided run |
| `/r/[sessionId]` | Record | The finished run, shareable |
| `/teach` | Teach: capture | Record or upload the expert video |
| `/teach/[procedureId]` | Teach: review | Wait for analysis, edit steps, calibrate, publish |

## Home

- Headline: "Film an expert once. Watchback guides the next person and checks their work."
- One card per built-in procedure with two buttons:
  - **Watch a sample run**, subtitled "About a minute, no camera needed".
  - **Try it with your camera**, subtitled with what to have ready, for example "You need one sheet of paper."
- One secondary action: **Teach your own**.
- A short line under the cards names what is happening: "Live Gemini calls check each frame. Nothing is pre-recorded except the sample learner."

## Procedure

Shows the title, a one-line summary, materials, step titles, and the expert video. Offers **Start with my camera** and, when the procedure has sample videos, **Watch a sample run**.

Before the camera starts, a consent panel states: frames from your camera are sent to Google's Gemini API to check each step; only the frames that prove a step are stored; nothing is recorded continuously. The learner presses **Allow and start**.

## Session

The main screen of the product.

### Layout

- **Camera pane.** The live camera, or the sample video in a sample run. A corner badge shows `In view` or `Can't see your work`.
- **Step pane.** The current step's title, instruction, and a looping clip of the expert doing that step. Below it, the step list with one status per step.
- **Caption bar.** The last thing the guide said, always visible.
- **Evidence strip.** One thumbnail per passed step, added the moment it passes.
- **Controls.** `Repeat`, `Show expert clip`, `I'm done, check it`, `Skip step`, `End`. `Skip step` asks "Did you finish it?" with `Yes, I did it` and `No, skip it`.

On a phone the camera pane fills the top half and the step pane the bottom half. On a laptop they sit side by side.

### What happens, in order

1. The guide speaks the camera setup tip and the first instruction.
2. While the learner works, a frame is checked every 2.5 seconds.
3. When the done check passes, the step turns green, its evidence frame joins the strip, and the guide speaks the next instruction.
4. When a mistake check fires, a red banner names the wrong result and the guide speaks the correction. The same mistake is voiced at most twice, at least 15 seconds apart.
5. When the work is out of view for three checks in a row, the badge turns amber and the guide asks the learner to move it into view.
6. When a step takes more than twice its expected time (minimum 30 seconds), the guide offers to repeat the instruction or show the expert clip.
7. After the last step the guide says so and the session opens the record.

### Step outcomes

Every step ends with exactly one outcome, and the record shows it in these words:

| Outcome | Shown as | How it happens |
| :--- | :--- | :--- |
| `verified` | Verified by camera | The step's done check passed |
| `inferred` | Verified at the next step | The next step's done check passed first, so this one must have been done |
| `self_attested` | Confirmed by learner | The learner pressed `Skip step` after the check kept failing, or the step is marked as assisted |
| `skipped` | Skipped | The learner skipped without confirming |

### Voice

- The guide speaks engine events and answers spoken questions about the task. It never announces that a step is complete on its own.
- Saying "I'm done" or pressing `I'm done, check it` triggers an immediate check.
- A small label shows the active voice: `Live voice`, `Duplex voice (experimental)` or `Recorded voice`. When live capacity is unavailable the session starts in recorded voice and says so once: "Live voice is busy, so I'm using recorded prompts. Checking still runs live."

### Sample run differences

- The camera pane plays the bundled learner video; the same verifier and voice run on it.
- The microphone is not used. Controls other than `End` are hidden.
- A label reads "Sample learner video. Checks and voice are live."

### Failure states

| Situation | Behaviour |
| :--- | :--- |
| Camera permission denied | Explain how to allow it; offer the sample run |
| Verify request fails | Retry on the next tick; after 5 failures in a row show "Checking is unavailable" and enable `Skip step` |
| Live voice drops mid-session | Switch to recorded voice without stopping the session |
| Daily cap reached | Sessions start in recorded voice; teach shows "Teaching is paused for today. Try a sample run." |
| Tab hidden | Pause checking; resume on return |
| 8 minutes elapsed | End the session and open the record with remaining steps marked `skipped` |

## Record

- Header: procedure title, date, total time, and the count "5 of 6 steps verified by camera".
- One row per step: title, outcome label, time taken, evidence frame, and each correction that was spoken.
- A line stating how verification works: "Each frame was checked by Gemini against the expert's own result."
- Actions: `Copy link`, `Run it again`.

The record is a document, not a chart page. It has no graphs.

## Teach: capture

- Two options: **Record now** (uses the camera, stops at 3 minutes) and **Upload a video** (up to 3 minutes and 100 MB).
- Tips shown before recording: keep the camera still, keep your hands and the work in frame, say what you are doing, pause for a second with each finished result in view.
- After upload the screen moves to review.

## Teach: review

Three stages on one screen:

1. **Analysing.** Progress text: "Watching your video", "Writing steps". Typical wait under two minutes.
2. **Review.** One editable card per step: title, instruction, the done question, mistakes with their corrections, and the reference frame with a scrubber to pick a better one. Steps can be deleted or reordered. If the video was refused (unsafe or unusable), the reason is shown with a way to try another video.
3. **Calibrate and publish.** A progress list runs each step's check against the expert's frames and shows `Strong`, `Weak` or `Assisted` per step. Weak steps offer **Rewrite this check**. Publishing produces a link and a QR code.

## Copy rules

- The product "guides". The word "coach" is not used anywhere, including the README and video.
- Outcome labels are fixed as in the table above.
- Instructions are imperative and at most two sentences. Corrections name the wrong result and the fix.
- No claims of safety, certification or compliance.

## Limits

| Limit | Value |
| :--- | :--- |
| Steps per procedure | 1 to 12 |
| Mistake checks per step | 0 to 2 |
| Source video | Up to 180 s and 100 MB |
| Session length | Up to 8 minutes |
| Languages | English |

## Acceptance criteria

A flow is done when every line below is true on the deployed site.

**Sample run**

- From the home page, one click starts it, with no permission prompt.
- The mistake at step 2 is flagged within 6 seconds of becoming visible, in both banner and voice.
- Every passed step adds an evidence frame within 2 seconds of passing.
- The session ends on a record whose outcomes match what happened.
- It completes with live voice disabled.

**Camera run**

- Works in current Chrome and Safari on a laptop, and in Safari on an iPhone.
- A correct run of the paper plane verifies at least 5 of its steps by camera.
- A run with the planted mistake gets the correction at least 8 times in 10.
- Covering the camera produces the "can't see your work" prompt within 10 seconds.

**Teach**

- A 90-second video produces an editable draft in under 3 minutes.
- Publishing produces a link that starts a session on another device.
- A refused video shows a reason and does not create a published procedure.

**Record**

- Opens without login on another device.
- Shows a step as verified only when a `step_finished` event with outcome `verified` or `inferred` exists for it, and says so when its frame was not saved.
