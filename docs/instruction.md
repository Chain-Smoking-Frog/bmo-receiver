# The round

How a round and its send are made and what the round leaves: what reaches the agent, the one send the round asks of
the agent's session, the words that arrive while it works, the work behind a round, the voice note, the switches of the
supervisor's brain and reference, the room's situation note and the record each round leaves. What the agent says goes
into a room through the send tool and its siblings alone (`docs/messages.md`, 「What an agent can send back」). A quiet
instruction is a row of the instruction table (`docs/bmo-window.md`, 「Quiet instruction」).

## What reaches an agent

- **What reaches an agent is a message or an instruction** (`docs/bmo-window.md`, 「A message and an instruction」). A
  message is a room's words; an instruction is a quiet one the system hands the session, or a send the session's own
  work opens: the situation note, a handoff, a consolidation, the summary of a notice round.
- **Each reaches the agent as lines and nothing around them.** A message is one tagged line, an instruction one line of
  the system's own (`docs/messages.md`, 「The line grammar」). A round's send is the catch-up lines where the room's
  window opens again, then the lines of its words and its quiet instructions in the order they arrived: no send head,
  no scope or count line, no reference or quoted-context block (`docs/bmo-window.md`, 「What every round carries」).

## What it is

- **A round is one send asked of the agent's session.** It is composed by the window and carried into the session
  through the agency (`docs/wake.md`, 「The room's queue and the round」). In it the agent thinks, reads with its
  tools what the words need, engraves what it establishes in the brain, and says what it says with the send tool's
  `say` or one of its siblings (`docs/messages.md`).
- **The send's own text reaches no room.** The agent's words go into a room only as sends of the round; what the send
  writes at its end is kept in the round log and sent nowhere. A round that sent nothing ends in silence: its
  session and read mark are kept, its room is answered, the window keeps the time it had, and a `skipped`
  judgement is written without a reason (`docs/wake.md`, 「The names and the window」). Prompt scaffolding a
  session's program wrote past its text is cut out before anything reads it, and a text left with nothing is no
  text.
- **Every tool the round has is open in it:** reading and writing memories, searching, filing a job and every send.
  A send of words into a room the agent answers goes straight into it, and one for another supervisor's room is
  handed to that supervisor (`docs/messages.md`, 「Words handed to the room's supervisor」).
- **A round runs every supervisor's alike.** No agent's rounds are exempt, and no step stands between the agent and a
  room: what a round says is what it sends. A console talk, a typed line, the touch and the line before a fold are
  no rounds of a room.
- **A round that ends in silence is no failure,** and a round whose send failed is: the words it took and the words
  pushed into it go back to wait, its row of the round log keeps why, and the round ends as a failure
  (`docs/bmo-window.md`, 「Quiet instruction」).
- **No clock and no count bounds a round.** The send works until the agent ends it; no send has a time bound and no
  tool call is counted.

## Long work in a round

- **The agent answers every round in its own session.** The round's send goes to the session that holds the agent's
  rooms (`docs/bmo-window.md`), and no round is handed to another session or run, so a reply to a person never waits
  on a slot, a role's line or another session's work.
- **Work longer than moments goes behind the round, after the person is answered.** Where a round calls for work
  longer than moments — an investigation across files or machines, a change made and checked, something to wait on,
  more than a handful of tool calls — the agent says in a few words what it will do, and the work goes behind the
  round by one of the roads the agency's rule for a supervisor's long work gives (the agency's `docs/supervisors.md`,
  「A supervisor's long work」): a call made apart, whose result wakes the agent in the room it was asked in; the
  program's own background, a shell command or a subagent put there, for work that ends within the session: the send
  that launched it ends at its stop with the work still running, and the work, living only inside the program, is
  lost with it; a job item for work whose result is code or a document. The agent comes back to the room with the
  result, in the round that result opens. A subagent run inside the send, for reading whose conclusion the answer
  needs, holds the round while it runs.
- **The end of background work opens its room's round as an instruction.** The agency hands the receiver an order for
  the supervisor in the room the work was launched in, under the sort `background`, the kind `background-ended:<task>`
  or `background-lost:<task>` and the cause `reply` (`docs/api.md`, 「Instructions」). The receiver names no sort in
  reading it: the order opens the agent's round in that room as any room reply does. The send the program itself opens
  on the notice is no round's and reaches no room.

## A voice note

- **The round reads a voice note as text.** The receiver transcribes the saved recording before the round
  (`docs/messages.md`, 「Every kind of message」), and the line stands as a voice message with its length and what was
  said. A recording that could not be transcribed is one line saying so, never nothing.
- **The transcript is not the message's words.** The archived text stays the service's voice mark and its caption; the
  transcript stands on its own column and the console reads it under the player.

## A supervisor whose brain or reference is off

- **A supervisor's brain switch and reference switch are the agency's settings,** `brainOn` and `referenceOn` among
  its settings (the agency's `docs/supervisors.md`, 「Its settings」), both read by the receiver from the one settings
  page, asked afresh as a round composes its send; a switch its settings do not say, a supervisor the agency does not
  know, or an agency that does not answer reads as on, so every round runs as it did.
- **Where either is off, nothing of the brain reaches the supervisor's rounds from the receiver:** the reference switch
  off closes what the receiver carries exactly as the brain switch off does, since the index and the core are the
  round's reference: the round carries no index, no hint and no due line (`docs/bmo-window.md`, 「What every round
  carries」), the round's core is not asked of the gate's reference selection, and a round carries no thread.
- **The tools that reach the brain are the agency's to leave out** of the supervisor's session record under the same
  switch (the agency's `docs/supervisors.md`).

## The situation note

- **The note is an analysis of the room, and it sends nothing.** Its send writes the note and nothing else: it
  answers nobody, and nothing of it goes to a room. It says what the room is about, what has been talked about and
  settled so far, who is talking with whom, who waits on whom, what the agent has itself been asked or promised, and
  what is still to be done, and then it judges what came in against that state: what it changes and how the room is
  best answered, as the course to take and never as the message.
- **The note says what is talked about and what is owed, never what went out.** It never says that a reply was sent,
  attached, fixed or answered: where it would say something was sent, it says what remains to be done. It never copies
  a message or restates the agent's own answer, and it holds no first-person claim that a reply, a fix, an attachment
  or a send happened, whether the claim is fresh or copied. A note that copies a shown sentence or makes such a claim
  is refused, and the note as it stood stays. Only a message the room's record holds counts as sent.
- **One note a room, the receiver's own.** The note stands in `room_situations` (`docs/store.md`), one row a room,
  replaced when it changes, with the row of the room's record it has read to. It is the room's live state, not the
  agent's long-term memory: the brain's `situation` rows are rules for a situation, while this note is written and
  read by the receiver alone. It stands in no round's send.
- **The note is written when no room waits on the session, never by a round.** Two moments write it, each one send a
  room on the agent's one session across rooms: a handoff and a keepalive touch. A round in another room never waits
  on one. A room is owed a note from the agent's answer in it until its note is updated, kept in
  `<agent>_notes_owed` (`docs/store.md`), the last of them the room last answered in.
- **The update send is one line.** It is the system's own line naming the room (`chat-round.toml`,
  `[situation]`, `tag`, `line`) and carries neither the note nor the room's messages; the session reads the room for
  itself. Its answer is the note, and the row of the last message the note has read to is kept with it, where the room
  has no note yet at the newest of the latest messages the policy names (`recent_messages`). A send that answers
  nothing leaves the note's words as they stood but takes its position forward. The send is carried as a quiet round
  of the room: words that come while it works are pushed into it (「What came in meanwhile」). Where more messages stand between the
  note's mark and the newest than `gap_messages`, the position is taken over the newest `gap_messages` alone instead
  of the whole gap. The note stays under `ceiling_chars`.
- **The console reads the note beside each judgement.** The note as it stood when a round opened stands on every
  message that round judged (`docs/api.md`, the `Message`'s `situation`), so a message's judgement record says what the
  room's situation was as the round found it; its `changed` is false, since no round writes the note. A room answers
  the note as it stands now, with when it last changed, at `GET /rooms/{roomId}/situation`.

## What came in meanwhile

- **Words that come while the send works go into it.** Words the room queue hands over while a send of the lane's
  round works, the working room's own and any other room's on the same lane, are pushed into it as they arrive
  (`docs/bmo-window.md`, 「The openings」, `push`): the paragraph is the lines a round's own send carries, chat lines
  and system lines in the order they arrived, each chat line keeping its room tag, and the agent's program takes them
  between tool calls. The send takes the quiet instructions delivered meanwhile for the working room in the same
  paragraph. A room keeping a program of its own is a lane of its own, and its words wait for its own round.
- **The agent judges each message it was shown.** Every message pushed into the send is the round's own once the
  agency says it was delivered. When the working send ends successfully, the working room's own messages are read
  there, its read mark moving past them, and the agent answers them or leaves them unanswered as it judges, with its
  own sends. Another room's messages are read in that room's own conversation: its read mark advances, its
  conversation is marked answered and its queued mark clears, and it opens no round for them; its message batch,
  read position and window stay that room's.
- **All waiting words join.** Every waiting word of the lane goes into its working send as it arrives, whatever
  its sender and room; each line names the room and sender it came under, and the agent judges who spoke.
- **What no push put in waits in its own room.** Words the send refused or met with a wait on a person wait in
  their own room's buffer and are offered again every `look_ms` (`chat-round.toml`, `[pushing]`) while the
  send works. What it has not taken by its end, as where its provider takes no words while it works, opens that
  room's next round. Where another room waits for the lane, the next round takes the lane after the rooms
  already waiting for it.
- **A send whose run failed showed nothing:** the words pushed into it go back to each room's own buffer, and that
  room's round opens after the working one; a round that is stopped gives back every word pushed into it, and an
  agent's reset lets them go unread in their own rooms.

## The round log

- **Every round leaves rows of the receiver's round log** (`instruction_rounds`, `docs/store.md`): one for the round's
  own send, numbered 1, and one for its end. A row holds the round it belongs to, the room, the agent, its number, its
  name (`message` for the send), its kind, how long its answer is in characters, whether the answer differs from the
  one before it, how it ended, the answer itself and how long the send took.
- **The kinds are `round` and `end`.** The send's row ends `answered` or `failed`; its answer is the text the send
  ended on, which no room reads. The end row ends `message`. A send that ended with no text, or a round of agent-only
  notices alone, leaves no row.
- **A row's detail says why it ended as it did:** on a send whose run failed, what the failure said of itself, or
  `none given` where it said nothing. The round's own send leaves its row whether it answered or its run failed, so a
  round that failed on that send keeps the reason in the log; one that failed on a step that writes no row, the
  composing of the send among them, keeps the reason in the journal alone, said with the quiet instructions the round
  gave back (`docs/bmo-window.md`, 「Quiet instruction」).
- **The round's end is a row of its own,** of kind `end`, and in its detail the supervisor whose round it was.
- **The end row names what the round read,** its `reads`, each a `path`, what the piece holds (`holds`), the brain
  memory it is (`memoryId`) and how it was read (`how`: `attached`, `held` or `read`), and the session its send ran on
  and how many pieces that session's earlier rounds in the room read in full, as `docs/unified-bmo.md`, 「Replacing
  the session」 counts them: the end rows of the room after the session's last release alone, a `held` piece counting
  nothing.
- **The log is read by round** (`GET /rounds/pipeline`): the rounds a reader names, as a screen names those its
  messages stand under, in the order of their names; or, where it names none, the room's newest rounds, at most `limit`
  of them (20 by default, 200 at most), oldest first, the page's `more` saying older rounds stand.
