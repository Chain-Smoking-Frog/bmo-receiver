# The policy

The receiver's fixed numbers and words, as TOML files under `policy/`, read by the crate `receiver-policy` and
built into the binary: one module to a file, each file read once on first use into its type, a file that does not
read as its type failing the crate's load test. A line an agent reads is English, and its `{name}` marks say what
each line carries; `fill_marks` fills them. Korean words the code matches on (the command phrases, the words the
answer checks read promises and rules by, the marks a picture and a voice are kept under), and the script ranges
the code tells a character's script and width by, are data and stand here, never in code. No sentence a person
reads in a room stands here: those are codes the agent says, or the few fixed lines the web unit's language packs
render (`docs/codes.md`). Every line an agent reads is English, without exception: a round's lines and the system's
own lines; a line names what it asks as a rule and quotes no sentence for the agent to copy.

## The receiver's own files

| File | What it holds | Read by |
|---|---|---|
| `alerts.toml` | `most_sounds`, `gap_ms`, `chars_per_second`: how many notification sounds one voice note is heard with, how far apart two stand, and the pace that is judged at | which sounds a `speak` is heard with, and where (`src/chat/alerts.rs`) |
| `chat-round.toml` | the fixed words of a round's lines: the head and notes each message carries, the time every line carries and the offset it is shown at (`[line]`, `[shape]`), the room's situation note's one update round, at a handoff or a keepalive touch (`[situation]`: `ceiling_chars` and its words, `gap_messages` (the most messages between the note's mark and the newest before the newest that many are read alone; 0 for no bound)), the continuation a round whose round was cut is carried on with: its tag, its line with the moment and the cause, and the words each cause is named by (`[cut]`, `docs/bmo-window.md`, 「Quiet instruction」), the tag a typed line stands under (`[typed]`), the relay of another room's answer and the line a handed send stands as (`[relay]`, `[handed]`); the fields a quiet instruction's line opens on and the line a row of a removed room opens with (`[instructions]`, `tag`, `room`, `again`, `unknown_publisher`, `room_removed`); how many of the messages a round has not read its catch-up lines carry at most (`archived_messages`, 100 by default; the newest are carried); the closed list of emotions a briefing may be spoken with (`[voice]`, `emotions`); what the `brief` tool answers with: the briefing the engine took, a full reading the line already has, and a summary not made while the switch stands off, `{kind}`, `{id}` the engine's briefing and `{message}` the line (`[brief]`, `made`, `standing`, `off`); the voice note's line, its length and its transcript, and the line a hearing that failed stands as (`[shape]`, `voice`, `voice_empty`, `voice_failed`, and the phrases a recognised voice, an unrecognised one and one still being told apart are noted by, `voice_heard_as`, `voice_heard_unknown`, `voice_heard_telling`; a live talk's sound, `sound`, `sound_before`); and the clocks: the queue's gathering, the conversation window, the instruction pass's tick and cold-wake gap, the failure limit a row and a round's words go through before they are let go, the pace and the while a cut round is re-attached to (`[attach]`), how many times a round's message is sent and the gap between two tries (`[send]`), the backlog's settling and the while within which a line it reads still wakes an agent (`[backlog]`, `docs/messages.md`, 「Backlog」), the progress gap, the push's look, the typing renewal, the ceiling the thinking block a working round's picture carries is cut at (`[thinking]`, `docs/messages.md`, 「A working round's thinking」), and a voice claimed in a live talk (`[voice_print]`, `docs/messages.md`, 「Claiming a voice」) | the conversations, the window, the instruction pass |
| `roads.toml` | the room's own record (its key, label, the verbs it keeps, what a round answering into it is told, the words an agent's own file, voice and audio file are kept under in it, and its dialect), the marks a picture and a voice are kept under, which the receiver matches on, how a picture a message carried is filed (the size past which it is brought down, its longest side, its JPEG quality), what a file handed over with no name is named (a sound, a video, and the extension each type implies), how a placeholder row is filled later (`[filling]`: the placeholder heads a row's words are matched on, and how many rows a pass asks by default and at most), how long a line handed over waits for the number of a send on its way (`[echo]`) | the sends, the record, the files a message carried, the file fills |
| `wake.toml` | `file_lead_seconds` and `file_lead_messages`: how far back a person's file is read as leading up to their words | the wake (`docs/room-files.md`, 「Who a file wakes」) |
| `talk.toml` | the tags and notes a console talk's messages are written in (an item, a document with its passage, anything a caller names), the item states its note names, and how many earlier messages it restates (`messages_given`) and how much of each (`message_clip`) | the talks |
| `restart.toml` | the back notice a restart leaves the owner's session: its facts, joined into one line, how long a deployment's record speaks for a stop, how long the notice rides and lives; and the deployment briefing (`briefing`): its row's kind and sort, and the clause naming each deployment by unit, version, moment, message or subject and commit, joined into the one line the row carries | the restart, the deployment briefing |
| `answer-reading.toml` | the words an answer's own sentences are read by: the syllables a sentence ends on and the words of something that has to happen first | the readings an answer is held to (`docs/answer-checks.md`) |
| `handover.toml` | the span within which a handoff is not asked again (`again_minutes`), the folder and the newest file's name the handoffs are kept under, how much of a session's transcript is kept, the lines a transcript is written in, and the one line each session note is (`[chat]`: the tag, the handoff ask with its `{path}`, the consolidation, the clean close, and the lines a new session opens on: handed a handoff, carried, nothing recovered) | the session replacement, the fold of a session its provider hands over by a note, the consolidation before a fold |
| `fixed-lines.toml` | `sentences`, each language's plain sentence by a fixed line's code; `choices`, a sentence a line takes in place of its code's by the value of one of its fields, by language, code, field and value | what a fixed line says where the web unit's language packs cannot render it (`docs/voiced-notices.md`, 「Lines that stay fixed」) |
| `files.toml` | the name a file with none goes by; no limit on a file's size or count, which a room's chat providers alone set (`docs/api.md`, 「Sends」) | `POST /rooms/{roomId}/word-files`, the file send |
| `kept.toml` | how long a chat service's facts of a room, the agency's list of agents, a person's link to an account and the sender a person's messenger account attaches as are kept before they are asked again, how long each listing of a chat service answers, how long one ask may run and how long a screen waits for a list of nothing is kept, how long a failed ask is kept and how long a chat service may go quiet on a listing before what it last listed answers nothing at all, in seconds (`docs/receiver.md`, 「What is kept for a moment」 and 「A listing is read beside the call」) | the roads' room facts, every read of the agents, every listing of a chat service |
| `presence.toml` | how often a chat service whose typing marks or presence stand is asked whether it is ready, in seconds (`docs/receiver.md`, 「Typing and presence」) | the typing marks and presence held |
| `resends.toml` | the wait after each try of a console message that certainly did not go (`delays_seconds`), how often what waits is looked at (`every_seconds`) and how long a stopping service waits for the sends under way (`stop_wait_seconds`) | sending again (`docs/receiver.md`, 「Sending again」) |
| `person-joins.toml` | how often every person's senders are told to the brain again, in seconds (`docs/receiver.md`, 「One person's senders in the brain」) | the person joins |
| `open-files.toml` | how often the files the process holds open are counted, in seconds, and the share of the process's ceiling, in percent, at which the journal says the count stands near it (`docs/receiver.md`, 「The open-file ceiling」) | the open-file watch |
| `owner-facts.toml` | what the owner's session is told of the agency's events that no other part words: a road the agency moved, returned or found closed, named by its supervisor or its role, the facts and follow-ups of a job's run fallen to a lesser model, named by its role and its repository with its checkout beside it, and the lines of the overtime order | the road facts, the jobs' runs' facts, the overtime order |
| `commands.toml` | the owner's in-room command phrases (each command's plain form first), the polite endings a command may carry, and the suffix an answer to a job's question may put after an option's number | the receiver's commands, a question's answer |
| `tool-host.toml` | how long the tool host's stream waits before it is opened again and how long it may stay silent, and the one line a supervisor is told a tool placed or removed in: `{tool}` and `{entries}`, each entry's name, its kind, sort and summary | the tool host's changes (`docs/wake.md`, 「Quiet instructions」) |
| `output-language.toml` | how a sentence is told to be in another language than the one asked: the foreign words that refuse it, the characters an unspaced script counts as a word, and the shortest sentences told apart | the words a supervisor's language holds (`docs/answer-checks.md`) |
| `scripts.toml` | the Hangul blocks, the modern Hangul syllables, the kana, Latin and Han letters, and the ranges a label's width counts as a whole em | the wording check, a round's language note, the web addresses a text names, a call name matched as a word, the labels' width, a labelled picture, the words a supervisor's language holds |

## Keys the receiver takes from files the agency also holds

The agency keeps its own copy of each of these files for its own side of a send; the receiver holds only the keys
it acts on itself, each named here.

| File | Keys | What the receiver does with them |
|---|---|---|
| `chat-health.toml` | `rest_lifted` (the notice's `fact` and `kind`), `order` (`what`, `another`, `check_seconds`), `touch` (`label`, `rank`, `idle_ms`, `lifetime_ms`, `margin_ms`, `ping_bound_ms`, `warm_by_default`, `failure_touches`, `honours_idle_override`) | the lifting of a rest, the failure order and its minute, and the chat touch target as the receiver declares it |
| `rest.toml` | `lift_check_seconds` | how often a rest past its end is looked for and lifted; when a login rests, and until when, is the agency's alone |
| `resident-run.toml` | `fold_ratio` | the fold share that stands in where a session's state names no `foldRatio` |
| `roles.toml` | `send`, the bundle that opens sending, and `supervisor`, the bundles every supervisor holds; a role's own bundles are the agency's (`GET /roles`) | whether the asker gives sending |
| `keepalive.toml` | `tag`, `prompt` | the touch's line |
| `voice-briefing.toml` | `stop_again_ms`, `speech_read_every_ms`, `speech_within_ms` | how long the receiver waits before asking the voice engine again to stop its briefings, once a stop it asked for when the whole briefing was switched off failed; how often an answer said aloud is read while the engine speaks it, and how long it is waited for before the answer goes out written (`docs/voiced-notices.md`, 「An answer said aloud」) |
| `providers.toml` | each provider's `handover`, and Claude Code's `keepalive_idle_minutes` and `cache_minutes` | how a full session is handed over, when the touch is due, when a session's cache has expired |

## What is configuration rather than policy

A value that names a room, an agent or a file of the deployment is the deployment's, read from the receiver's
configuration (`docs/boundary-api.md`, 「Configuration」), never written here: the rooms the deployment seeds for its
agents (which a removal refuses), the sticker
set the agents send from and the infrastructure room's seed.

## Names in the lines

No line of the policy names an agent, the owner or a language. Where a line an agent reads names the owner, it
carries the mark `{owner}`, filled with the owner's name as the configuration gives it; where it names an agent,
`{agent}`, filled with the agent's registered label from the agency. So the talks' lines (`talk.toml`) and the lines a
transcript is written in (`handover.toml`, `transcript`) carry these marks.
