# Voiced notices

How a room is told something on the system's own account: a restart, a setting changed, a rest lifted, a
background run that failed. There are no fixed sentences in the receiver: every room has its own voice, so the
agent that answers the room says the line.

## The rule

- **A notice goes to the private room of the person it concerns,** found as every person's private room is
  (`docs/api.md`, 「Private rooms」): a supervisor's or a run's to the account owning its agent, and what
  concerns the deployment as a whole and is only told to every platform administrator's. A notice standing in one
  room that concerns no account goes nowhere and is logged. No room is configured for notices.
- **Where that person keeps no private room, the notice goes nowhere** and the journal says so; no other room,
  the owner's included, stands in for it.
- **A briefing goes to a private room, and to no other room unless that room's own setting asks for it.** The
  deployment briefing goes to the private room of the account owning the agent that gives it; the voice briefing's
  switch line and a deployment's going-down and back lines to every platform administrator's. A notice round's
  summary is a briefing too.

- **Every line the system says in a chat on its own account is a voiced notice.** The receiver does not send a
  sentence. It hands the room's voice a quiet instruction carrying the facts, and the session says it in one
  short line, in that room's voice and manner.
- **The room's voice is the agent that answers it:** the supervisor a user's own private chat's person owns where
  one stands; otherwise the default answerer in a room it answers (every room that names nobody awake, and every
  room naming it among its answerers) and, in a room that names only other agents, the first of them by name. The
  row is that agent's, which only
  its rounds take, so a notice for a room the default answerer does not answer reaches the room rather than being let
  go as its.
- **The caller owns its facts.** The code that knows what happened writes what the session is told: what
  happened, who asked for it, whether anything follows, as one short English line. There is no shared table of
  wordings and no frame around the facts: the row's text is the fact alone.
- **A fact is one line the session reads on the system's grammar.** The line opens on the tag of the unit that
  published its row, then `[time:MM-DD HH:MM]`, then the fact (`docs/messages.md`, 「The line grammar」). What the line
  is for, whether it may be left unsaid, and what follows it are not written in each round: the chat system prompt
  states them once for each tag. A fact queued as a string stands as it is; one that is no string stands as its
  compact JSON.
- **A notice round is a whole round, and its line promises nothing it leaves undone.** The round a notice opens is a
  round of the agent's session with its tools, like any other. Where the facts call for work, the session does it
  in that round and says in its line what it came to; it never announces work as coming next. The receiver opens no
  second round on the strength of a notice's words: what a line means to do is never read out of its words, since
  the receiver matches no person's language in code.
- **Recipients and switches are the notice's own.** A voiced notice goes to exactly the chats the line is for,
  under the per-chat switches (「Operating notices per chat」), and a room's session folding says nothing to any
  room. The rest is the one notice that goes beyond the administrators: a usage limit's line and its lifting's are
  also said in the rooms where it left a person's words unanswered (「Rest and a run's fall」).
- **Pass-through content is not a notice.** A search, browse or say result, or a session's own answer is already
  written by an agent and goes out as it is. A job's report is not among them: it is the worker's English to the
  agent, and the agent tells it (「What each path says」 below).
- **In the owner's private chat a notice stays in the chat's record.** A round of the system's own lines answers
  into the owner's chat's record, which the console's screen shows, and the lines the receiver says itself in
  that chat do too (`docs/unified-bmo.md`, 「The cases」).

## Delivery

- **Through the instruction queue, always.** A notice is a queued instruction row, never a direct hand-off to a
  live session: the queue holds a row while the rest closes its agent's road, where a direct hand-off to a
  session that cannot take a send would be lost. The agency queues the job queue's notices with `POST /instructions`, as `bmo job ask` does a job's
  question from the job's own process; a unit that tells a person a fact as a code and its parameters, with
  no words of its own, queues it with `POST /instructions` as a fact in that person's private room, which it
  reads off `GET /senders/{sender}/private-room` or `GET /accounts/{account}/private-room`, and tells nobody where
  none is found.
- **Delivered at once, unless it rides.** The instruction pass delivers pending rows on its regular tick; a
  notice queued through a route or by the receiver itself also asks for a pass straight away, so it does not wait
  for the tick. A notice queued to ride waits for the next round its room opens for something else instead
  (`docs/bmo-window.md`, 「Rows that ride」).
- **One line per kind.** Each notice carries a kind (a setting, a rest lifted, a deploy going down). A notice of
  a kind still undelivered for that chat is replaced by the newer one, so a setting toggled twice, or a state
  that flapped, leaves one line.
- **A notice waits until it is said.** A notice carries no expiry: it waits for a round to take it, however long
  that is, and a state that has moved on meanwhile replaces it by the newer notice of the same kind.
- **Shut rooms are not woken.** A row for a chat that is not allowed is discarded and logged, never left pending.
  The owner's private chat is always deliverable.
- **Nothing waits on a notice.** A launcher that starts a slow tool returns at once; no tool holds a room while a
  notice is spoken. Where a session starts the tool itself, its own round already is the notice.

## What each path says

- **Search and browse.** No script announces a search. The session that launches it says in the same round, in
  its own voice, that it is looking something up, or stays silent where its persona wants a quiet lookup.
  The result returns later as a quiet instruction. A run somebody stopped hands back what it had written where
  there is anything to hand back, and says nothing more.
- **Deploy and restart.** The deployment's purpose says why this goes live now, and whether the work is finished
  or continues.
  1. Before the receiver stops for a deployment, the deployment records its purpose and the items going live,
     and the receiver sends the going-down notice as it stops (「System notices」); no session is woken to say
     it, since a round spent on going down is a round the owner's session reads again on every send after it.
  2. After starting, the receiver queues one back notice for every platform administrator's private room naming the unit deployed, its
     commit and subject, the item it served, and whether it cut a chat round or a job. The unit, commit and
     subject are the ones a deployment recorded as the `restart_reason` setting where one stands; where none
     does, they are the receiver's own deployment record, `deployed.json` under the deploy root its release
     stands in, where that record went live within the fresh window (`policy/restart.toml`,
     `fresh_minutes`). The same facts the deployment briefing names, so the two never contradict. When a job
     is still running or will report, the notice says so, and the session neither summarises the work nor
     calls it finished: the job's own report does that once. A round the restart cut is named as cut, and what
     it had read is handed back after the restart.
  3. The back notice after a deployment rides for good: the deployment's outcome fact (`deployed`, or
     the way it stopped short) follows within seconds and opens the one round the restart costs, with the back
     notice and the queue standing at start-up in it. A restart no deployment announced opens its own round.
  4. The back line is never sent verbatim. A job's line is English, as every close's reason is, and the session
     says it in the room's own language.
  5. A restart no deployment announced, one with neither a recorded reason nor a fresh deployment record, has no
     purpose to tell: its going-down notice is the restart one, and its
     back notice opens its round at once and says only that the agent is back from an unannounced restart.
  6. **What went live is briefed to the owner, not the room.** At the first round of the owner's private
     room after a deployment went live, the deployment briefing (`docs/wake.md`, 「Quiet instructions」) goes to the private room of the account
     owning the agent, naming one clause a unit: the unit, its version, its deploy message or subject, its commit and when it went
     live, as the deployment record holds them. It asks for one short paragraph in the owner's language, in the
     agent's own words, with no talk of tools and nothing claimed of a release beyond those facts. It is the one
     voiced briefing that is a paragraph, because it names each deployment. A round that carries only the
     instruction writes the brief; a round the owner's own words opened answers him first. A release that failed
     its checks or never went live has no deployment record and is named in no brief; the deployment outcome
     notice tells that release's outcome as it happened.
- **Rest and a run's fall.** Going to rest is a fixed line (see below): `provider-down` for an outage, said in
  every platform administrator's private room as the agency's `rest.changed` comes, and `rest-begins` for a usage
  limit, carrying its end as `until`.
  1. **Who tells a limit, and where.** Each agent the limit silences tells it in its own name, in each
     administrator's private room it answers and in each room where the limit left a person's words to it
     unanswered. A room nobody spoke in, one no agent answers and one whose called agent answers all the same are
     told nothing; where the room was not read to designate the agent as the words were held, whether it answers the
     room is settled before the line is said, by the words that were held, and in a one-to-one the agent that does
     answer it tells the limit in place of one that does not. The infrastructure room, a room not listened to, an
     archived room and a read-only one are told nothing either. Everything here that a chat service answers is read
     strictly (`docs/receiver.md`, 「What is kept for a moment」): one that does not answer settles nothing, and the
     line waits as its lifting does below. Each administrator's private room is read on its own: while one cannot be,
     only the rooms that may be it wait.
  2. **What counts as a limit.** The agency answers `GET /rest` with `limit` for a refused login too, and
     publishes a `rest.changed` of the kind `limit` only for a usage limit, so the line is said while both
     stand: the deployment resting for `limit`, and a published limit whose `until` has not passed. The end
     it names is the one `GET /rest` answers, the earliest reopening, or the published one where that has passed or
     is not known, with its year where that is not the present one; an end past what a calendar holds is left
     unnamed. Before an agent says it, its own road is read as closed.
  3. **Once for one limit.** What was told is kept by room and agent before it is sent (`docs/store.md`, 「The
     settings」), so neither a restart nor a send that may have arrived says it twice. What a send came to is told
     apart as `docs/receiver.md`, 「Sending again」, does. One that certainly did not go is made again after a wait
     that doubles, counted from the send before, in a bounded number of sends (`policy/rest.toml`), however late
     it failed; where the limit lifted before that, the room hears neither line; one that is unknown counts as told;
     a refused one is not made again under this limit, and its room, told of no limit, is told of no lifting.
     Before a room is kept as told, the line's road and the account it is said in are read strictly too: where
     they turn on a chat service that does not answer, nothing is sent, no send is counted, and the line waits.
     Right before each send the delegation chain is asked whether the agent may use the chat service
     (`docs/wake.md`, 「Who reaches the session」): barred counts as refused, and a chain that cannot be read sends
     nothing, counts no send and is asked again at growing spans, as a chat service that does not answer is. The
     line's copy goes to each other chat service of the room only where the chain lets the agent use that one, and
     is not tried again. Why a service that was handed the copy did not take it is kept beside a line said on the
     record, whichever others the chain closed.
  4. **Its lifting.** The rooms told of the limit are told that it lifted once the deployment has answered for
     `lifted_after_seconds`; a limit that falls again sooner is the same one to them. The agent says the fixed line
     `rest-ends`, and in an administrator's private room is given a voiced notice instead, the one round the
     lifting costs, since a model answers again by then. `rest-ends` is judged by the chain and sent again as the
     limit's line is. An agent that answers the room no more, or is registered no more, tells no lifting there and
     its record goes; where who answers the room, the line's road or the chain cannot be read, the lifting waits, as
     the limit's line does, and the room is asked again after `say_again_seconds`, then after twice as long each time
     up to the longest wait of a line sent again. A voiced notice already queued waits so too: its row is let go for an agent
     that answers the room no more, never for a chat service that does not answer. One that no round has taken as the
     next limit is told is withdrawn, so the room hears one lifting, that limit's; where the next limit's line does
     not go, it is not made again and the lifting is told all the same, since the room still holds that the earlier
     limit stands. The words the limit held are answered at once and wait for none of this.
  5. **Apart from everything else.** One task tells the limit and its lifting, on the events and the words that wake
     it and every `lift_check_seconds`. The agency's next event and the held words' backlog wait for no send of it.
     It waits `say_within_seconds` for one line's send and then goes on: the send goes on by itself, writes what it
     came to as it ends, and a line the service takes late is still kept in the record. While it is on its way the
     agent says no other line in that room: the next line due there cuts it off, which counts it as unknown, and goes
     out at the pass after.
  6. **Beside a live talk.** Newer words neither hold back nor take back the two fixed lines, which are no answer of
     the talk (`docs/messages.md`, 「The live talk」). The voiced lifting is an answer of its round: said aloud in a
     talk it may be held or taken back, which its agent is told and answers as it judges, and its row is settled by
     the round that took it.

  The outage over, the provider answering again and a downgraded answer are voiced. Every line and the lifting's
  notice stand under the `rest` switch of the room each is said in. A supervisor
  stands on one road, so no stand-in answers for it while that road is closed and no notice tells of one. The
  agency publishes a job's run's fall as an event (`worker.changed`) and the receiver queues its notice for every
  platform administrator's private room: the role the run ran as and the repository it ran in, with the checkout of it beside it,
  the model it fell to and the one it was launched on, its job, and whether the session its role keeps there was
  dropped or kept. A checkout no repository holds any longer is named by the checkout alone.
- **Room settings.** The owner's in-chat setting commands are acknowledged by that chat's session after the
  setting has changed, so a change that relaunches the session is acknowledged by the new one.
- **A broken run.** A chat round that died, or a job that failed while it worked, is handed to the default
  answerer's session as an order: the facts read where it broke, and an instruction to find the cause and fix it
  at the root. A chat round's order stands in the room it broke in where the default answerer answers that room;
  a round that broke in a room it does not answer — a person's own supervisor's in their room, a group's own BMO's —
  is ordered in the private room of the person the agent concerns (the account that owns it, else the owner),
  naming the agent and the room by its title, under a kind of that room's own, as a job that failed in another room is told to the owner (the agency's `docs/agent-control.md`, 「An
  item's change is told to its orderer」): the platform's operator keeps every room's broken runs in view. The
  order carries the agent, the room's title and the cause the agency gave, never the room's words. A round that
  broke in a room no chat service speaks in with an account of its own is ordered in the private room as another
  room's is, and raises no order where that private room is the room itself, so an order never fails again where
  its round did. The agent tells
  the owner in its own words; the receiver sends a fixed line only when the agent cannot answer at all. A round
  the agency's restart or the rest cut is no broken run: it raises no order, and its round is continued in the
  room it ran in once the agency answers again or the rest lifts (`docs/bmo-window.md`, 「Quiet instruction」). A round that failed, and a round that ended with nothing said, send
  no line to their room. A round somebody stopped says nothing anywhere: the room that was watching the agent
  type hears nothing, the owner hears nothing at all, and nothing is recorded to recover from: a stop is not a
  failure.
- **A run past its clock.** A supervisor's send past its clock gets no
  holding line in any room: the console shows the answering agent at work. The order below is for a worker's job
  alone, in the private room of the account owning the run's agent; one naming no agent goes nowhere. A worker's send that reached its bound (the agency's `overtime-request.created`) is
  handed to the agent's session in that room as an order to decide on, keep or cut, never as a line to
  say; the order is withdrawn where `overtime-request.changed` comes first.
  - The order carries the ask's number, what the run is doing, its agent and run, how long it has run and since
    when, its clock, its last sign of work and when it was, and the word that nothing cuts the run without a
    verdict; then the judgement the verdict is made by, written out in the order itself (look first, keep a run
    still working, cut a stuck one, a job's silent tool call kept only where the work hangs on it), and the verb
    the event names with its keep, cut and list forms, so no document need be read first.
  - It is kept under the run's own kind (`overtime:<run>`), so a later ask on the same run replaces one not yet
    handed over, and the ask's closing withdraws only an order no round has taken.
- **A job's end.** The job's report is the worker's English, written to the agent, and carries the system:
  commits, test and suite counts, file counts, worker and model names, paths, commands. The receiver sends it to
  nobody: the agent that filed the item tells it. An item another agent filed is told to that agent as the one
  fact below, report and all: in the room it was filed in where the agent answers it, else in a room the agent
  answers, else in the private room of the account owning the agent, by its voice (`docs/api.md`, 「Instructions」), and the item's room
  hears no line of it besides; the default answerer's own items, and those whose fact names no agent, are told
  by the default answerer as follows.
  1. **The agent writes the owner the report.** The ending fact is told in the owner's own room the report
     belongs to (the room that asked where that is one of the owner's own, the owner's private chat otherwise)
     and carries the worker's report whole. The agent writes the owner the report in its own words there: the
     whole account and not a summary of it, in the same shape (a summary paragraph, the detail, a closing line of
     figures), commits, paths, commands and counts kept as they stand, followed by what the report could not say:
     a deployment it starts, the next item it launches, why a run failed, a decision the owner has to make. A fact
     carrying a report is always said.
  2. A room other than the owner's own that asked for the work hears one voiced line as well: that the work it
     asked for is finished, or that it is not, and what it came to for the people there.
  3. The facts of that line are the report's summary paragraph with every sentence that names the system or
     carries code taken out whole, so the session is never handed the internals to leave out.
  4. **The report is told once.** The ending fact names the room that heard a line of it, so the agent does not
     tell that room again.
  5. A fact with no report in it is an ending the agent tells by itself, from what the fact says.
  6. The agency decides which room the fact goes to — the room of the supervisor that ordered the item, up the
     chain of items it was raised from (its `docs/agent-control.md`, 「An item's change is told to its
     orderer」) — and queues it; the receiver delivers it by the rules standing
     when it is delivered.
- **Background runs.** A digest or person-book run that failed, a person-book sort that gave up on a room, a rule
  candidate awaiting approval, a paused digest, a voice briefing that failed, a job that died without reporting:
  each is voiced to the chat that would have heard it, from the code its unit sends. A failed voice run, and a
  dead job, say plainly that nothing more is coming.

## The voice briefing

A line of the default answerer's is heard as well as read: a notice round of the private room of the account owning the agent is spoken as a
summary, and any agent's line can be read out whole from its chip. An answer the agent itself says aloud is no briefing
of these: it goes out as a voice note (「An answer said aloud」). The voice engine speaks and keeps every
briefing with its room and its line (its `docs/boundary-api.md`, 「Briefings」); the receiver decides when one is
spoken, and the agent writes what is said with the `brief` tool.

- **The agent writes the script the voice speaks, as written words.** A summary or a full reading is made by
  calling `bmo/brief` (`docs/chat-mcp.md`, 「Its entries」) in the agent's own round with `kind`, the line's
  `message` number, `text`, an optional `title`, an optional `emotion` and an optional `chat`. `text` is the
  spoken script: sentences a person would say aloud, with no markup, symbol, list or quotation, and names,
  acronyms, numbers, dates, times and units written as the line writes them. How to write the script is told
  by the entry's description, its `brief.md` manual injected into the session, and its `brief.json` schema.
  No gate stands between the agent and the engine: the receiver hands the engine exactly `text` as the
  briefing's `text`, which the engine keeps as its transcript.
- **The agent names the emotion a briefing is said with.** `emotion` is one of the briefing emotions,
  `[voice]` `emotions` (`policy/chat-round.toml`), the set the voice engine speaks with and the face draws a
  face for, each one English word, so an emotion is never written in another language. The receiver checks it
  against that list and refuses any other word `brief-emotion` (`docs/codes.md`, 「SendRefusal」); it hands the
  emotion to the engine as the briefing's `emotion`, which the engine keeps on the briefing and its events, so a
  face listening shows it while the briefing plays.
- **A briefing with no emotion is said plainly.** Omitting `emotion` leaves the briefing without one; so does a
  line's opening spoken in place of a summary and a line spoken as it stands. The engine keeps such a briefing
  with no emotion, and a face shows its default for it.
- **The engine converts the spoken words by code.** A briefing carries no spoken words of its own: the engine's
  mechanical conversion reads the text (the voice name table's rows, capital-letter abbreviations, figures, dates and
  units) and speaks the result as it stands, left words and all; no model is asked and none is waited for.
- **The agent whose line it speaks is named in `askedBy`,** which the engine keeps with the line and asks nothing
  with.

### The switches

- **One switch for what BMO speaks by itself,** the receiver's setting `voice_briefing`, `on` or `off`; a missing
  row reads as on. It governs the summaries of notice rounds, which nobody asks for, and nothing else: a line's
  full reading is asked for by a person and is made and served whichever way the switch stands. The `brief` tool
  reads it for `kind: "summary"`: with it off, the tool answers the policy's off line and makes nothing without
  calling the engine. It is read again at the moment the summary is handed to the engine, so a summary handed
  while the switch moved is stopped.
- **Switching it off silences the summaries the engine already holds.** Right after the setting is written `off`,
  the receiver asks the engine to stop every summary of every room that has not ended (`POST /briefings/stop` with
  no room and the kind `summary`), so a summary waiting or speaking is stopped, the console's player falls silent
  and no summary taken before plays afterwards, while a full reading waiting or speaking goes on. A summary the
  engine took while the switch was being set off is stopped as well: the receiver reads the switch again once the
  engine has taken it, and asks for the stop where it now stands off. A stop that fails is logged and asked again
  at the policy's pace (`voice-briefing.toml`) for as long as the switch stays off, and the receiver asks for it
  once more at its own start while the switch stands off, so a stop a restart cut short is still made. Writing
  `off` where it already stood asks for the stop as well. Switching it back on starts nothing that was stopped: a
  stopped briefing never plays again.
- **A second switch, whether a briefing plays by itself,** the setting `voice_briefing_autoplay`, on unless it
  holds `off`. It decides only whether a listener plays a summary on its own: the receiver hands it to the engine
  with each summary, as it stands at that moment, and the engine keeps it on the briefing and its events. It stays
  switchable while the whole briefing is off.
- **The console moves them** through `PUT /voice-briefing`, one switch at a time, and reads both through
  `GET /voice-briefing` (`docs/api.md`, 「The voice briefing」). A request naming neither, or both, is refused
  `one-switch`.
- **Moving the whole briefing is told to the owner.** The receiver queues the voice fact `briefing-on` or
  `briefing-off` for every platform administrator's private room under the kind `voice-briefing`, so a switch flipped twice before
  the session speaks leaves one line, about where it ended. A write that changes nothing says nothing, and moving
  the second switch says nothing: it changes how the owner hears a briefing, not what the agent says.

### Whose voice

- **A voice is an agent's,** the `voice` its registration names at the agency, a voice the engine holds by that
  name. An agent whose registration names none is never spoken: no summary is asked of its rounds and its line's
  reading is refused `voiceless`.
- **Nothing is spoken without the engine.** A configuration that names no voice engine speaks nothing: no summary
  is asked for, and a reading is refused `unreachable`, as is one the engine did not take.

### The summary of a notice round

- **A round qualifies** when all of these hold: it is the private room of the account owning the agent; nobody spoke in its round, so it
  carried quiet instructions and no message of anyone; it sent a line, so a round that said nothing is not
  spoken; the switch is on; and its agent has a voice. The receiver records at the round's start whether it is a
  notice round, to judge a `brief` summary and the round-end fallback against that same round.
- **A line the service itself put in the room is nobody speaking.** Such a line stands under no sender, or under
  the room's own account on a chat service's road; the going-down notice (「System notices」) is one. A round
  whose new messages hold only such lines, as the first round after a restart may hold the going-down notice the
  backlog hands it (`docs/messages.md`, 「Backlog」), still qualifies; one message under any other sender makes
  the round a conversation.
- **The agent summarises its line with `brief`.** In the notice round, after saying the line with `say`, the agent
  calls `bmo/brief` with `kind: "summary"`, `message` its last line's number, `text` one or two sentences of the
  line's gist (or of the notices the round told, every notice covered in its newest state, never the line read
  out), a one-line `title` and an `emotion` of the set. The call is answered with the policy's made line naming
  the briefing the engine took, or with the policy's off line when the switch stands off, and makes nothing in
  the latter case. It is refused when the call is outside the agent's own round, when the line is not the agent's
  own, when the line is not the last line of that notice round, or when the text is blank or the emotion is not
  one of the set (`docs/codes.md`, 「SendRefusal」). A successful summary clears the round's last line so the
  round-end fallback does not speak over it.
- **A briefing summary is never handed to another room.** `brief` is not a send into a room and holds no words:
  it acts only in the agent's own round, for a line of its own, and nothing of it goes into the room.
- **A round whose last line no `brief` summarised has its line's opening spoken:** the first sentence, or the
  first two where the first is short, with no title and no emotion.
- **The receiver carries the facts to the engine:** `POST /briefings` of kind `summary`, in the agent's voice,
  naming the room and the message the line went out as, with the `title` the agent gave, its `emotion`, and
  whether it plays by itself as the second switch stands. The line already stands when the summary is asked for,
  so the summary never awaits it.
- **A summary that fails tells nobody.** The line stands in the room as text either way, so an engine that
  refused the briefing or a synthesis that failed is the receiver's journal line or the engine's own, and no
  notice is queued.
- **Ordinary conversation is never spoken by itself.** A round somebody spoke in, the owner in his own chat or a
  message pushed into a round a notice opened, is a conversation, and its answer stays text.

### The full reading on a line's chip

- **Every line of an agent with a voice can be read out whole,** in that agent's voice, through
  `POST /rooms/{roomId}/messages/{messageId}/reading`. The line is a message the receiver archived as an agent's
  send, with words of its own; any other message is `not-found`.
- **Nothing is made before it is asked for.** The receiver asks the engine for the line's full reading
  (`GET /briefings` by room, line and kind): one waiting or speaking answers `making`, one done answers `ready`.
  Where there is none, or the last one failed or was stopped, it answers `making` with the engine's `briefingId`
  at once and calls `POST /briefings` of kind `full` with the line's own words as they stand (a spoken line's
  without the voice mark), no title, no emotion, not playing by itself, and the agent whose line it is as
  `askedBy`. No round is opened and no script is written: the line's own words are spoken when it has no script. An engine failure answers
  `unreachable`. Once launched, the answer names the briefing, whose sound the engine serves.
- **An agent may give a full reading ahead of the chip.** In its own round, for a line of its own, it calls
  `bmo/brief` with `kind: "full"`, `message`, `text` as its spoken script and an optional `emotion`. Where a
  full reading that did not fail or stop already stands for that line, the tool does not make another and answers
  the policy's standing line with its id; otherwise it calls the engine with kind `full`, not playing by itself,
  no title and the emotion given. The reading route then finds that briefing and answers it.
- **It is kept on the line** by the engine, so a later ask answers `ready` at once. It goes to no road and no
  listener plays it by itself.
- **It asks the voice, never the switch.** A person asked for it, so it is launched with the whole switch off as
  with it on, and switching the briefing off leaves it waiting or speaking; an agent with no voice is refused
  `voiceless` (`docs/codes.md`, 「VoiceRefusal」).
  Where a briefing language is set, the reading is in it (「The language a briefing is read in」).

### What a listener hears

- **The engine's event stream.** A listener reads `briefing.ended` on the engine's stream and plays a summary
  that is `done` and plays by itself; it shows rather than plays one it learns of more than two minutes after it
  ended. The sound is the engine's `GET /briefings/{briefingId}/sound`.
- **A briefing a unit other than the engine put in a room as a voice message** is told through the receiver's
  `POST /events` as a `briefing` event, stamped with whether it plays by itself as the second switch stands, and
  goes out on the receiver's stream to the same listeners.

### The language a briefing is read in

Where the agent's `briefingLanguage` is set (`docs/answer-checks.md`, 「The language an answer goes out in」):

- **`brief` refuses** a `text` or `title` in another language, and the engine is told the language.
- **Words no agent writes are translated:** a notice round's opening and a line's full reading go through the gate's
  `POST /translations`, waited for at most `translate_within_ms` (`policy/voice-briefing.toml`). The opening is
  translated behind the round's end. A translation that fails, is not whole or is still in another language reads
  nothing: no summary is spoken, and the reading answers `untranslated`.
- **A standing full reading in another language stands for nothing,** so asking again makes a new one.

## An answer said aloud

An agent asked to say something aloud in a room it answers says its words in its own voice: they go out as a voice
note, and the voice engine keeps it as the agent speaking as itself (its `docs/boundary-api.md`,
「Briefings」, the kind `speech`), which a listener showing the agent's face plays as it is said. Any other sound
an agent makes, a voice generated through the voice's own tool among them, is a file it sends, and is no speech.

- **The round asks it with `speak`,** an entry of the send tool (`docs/chat-mcp.md`), carrying the words to say and
  naming the emotion they are said with, one of `[voice]` `emotions` (`policy/chat-round.toml`), or none, and
  optionally the `spoken` words. It goes out
  at once, as every `say` of the round does (`docs/messages.md`, 「What an agent can send back」), and is answered
  with the line saying the note went out and under which message number.
- **Only the agent's own round says it, into its room or another the agent answers.** `speak` asked for another
  supervisor's room, or from a shell, a job or outside a round, is handed as any words are; one naming an emotion outside the set is
  refused `speak-emotion`; one of an agent whose registration names no voice is refused `speak-voiceless`; and one
  where no voice engine is named is refused `speak-no-engine` (`docs/codes.md`, 「SendRefusal」).
- **The caller refines the reading, once, before it sends.** `text` is the written words, and the engine's
  mechanical conversion reads it first. The tool's manual, injected with it, tells the caller to ask
  `voice/convert` once where `text` holds a Latin word, a code or an address, and to write `spoken` only where words
  were left. A `spoken` is put to the engine's check when the call is made (`POST /spoken-conversions`, the same
  check as for a briefing's own `spoken`), against the text as the briefing will carry it. Words the check refuses
  refuse the call `speak-unconverted`, whose sentence is the engine's, naming the first word that failed; nothing
  goes out and the caller writes the word again. A call with no `spoken` is not checked and is said as the
  conversion made it. Where the check could not be made the call is refused in a sentence of its own. The checked
  `spoken` goes to the engine as the speech's `spoken`.
- **A road that sends no voice note says so.** `speak` asks the room's road, as every send does, whether it performs
  `voice`, and is refused with the road's own sentence where it does not, so the agent says it in writing. A room's
  block leaves the entry out where its road does not perform `voice` (`docs/chat-mcp.md`, 「One list in every room」).
- **In a room whose own road is the record the words stand first.** There, whichever road the round was read on, the receiver
  hands the engine the words, keeps them as the message, names the speech that line and answers `speak`, without
  waiting for the sound. The sound is added to the same message once made, the screens are told, and the room's other
  providers are then carried the voice note. Where the speech fails or does not end in time, the message loses its
  voice mark, stays written and is carried on as text. A stop of the service waits for a sound under way.
- **On every other road the words are spoken as the note goes out,** since such a road takes a voice note only with
  its sound.
- **In a live talk the live voice says it.** Where the room holds a live talk of the agent's (`docs/api.md`, 「The live
  talk」) and its registration names `liveVoice`, a speech service registered with the voice engine, the speech names
  that `service` for the talk's account (`Owner-Key`).
- **The speech.** The receiver hands the words to the engine with `POST /briefings` of kind `speech`: in the agent's voice, for the
  room, awaiting its line, with the emotion named, playing by itself, and keyed by the round, so a send tried again
  takes the same speech. It reads the speech at the pace `speech_read_every_ms` sets (`policy/voice-briefing.toml`)
  until it is done, and fetches its sound.
- **It goes out as a voice note with its words.** The note carries the words as what it says, which a road shows or
  folds with the note, so the words stand in the room as well as the sound; the room's record keeps the message under
  the voice mark and the note's sound under it (`docs/room-files.md`, 「Message files」), and the speech is told the
  line it went out as (`POST /briefings/{briefingId}/line`).
- **Words that could not be said go out written.** On a road other than the record, where the road answering does not perform `voice`, the
  engine refuses or fails the speech, or the speech has not ended within `speech_within_ms`, the words go out as
  text, as any line does, the journal saying why; a speech the bound let go is stopped (`POST /briefings/stop`, the
  room and the kind `speech`).
- **A live talk is told why it heard nothing.** Where the room holds a live talk of the agent's and a speech is
  refused or fails, the event stream carries `speech-unsaid` with `chatId`, `messageId` (null where no message
  stands yet) and `code`: the engine's own code, `unreachable` where no engine is named, reached or read,
  `speaking-failed` where a taken speech failed, `speech-slow` where it did not end within the bound. A stopped
  speech and an agent with no voice tell nothing.
- **The voice briefing's switches do not govern it.** Somebody asked for it, so it is said with the whole briefing
  switched off, and it plays by itself whatever the second switch says.

## Operating notices per chat

- **Each account's private room holds two notice switches,** each on until it is set off: `restart`, set in the
  room by the owner's command (`notice:restart:on` and `notice:restart:off`), and `rest`, the rest's line and its
  lifting's notice; the console reads and sets an account's own, `Owner-Key` naming it (`docs/api.md`,
  「Notices」).
- **Every other room holds the same `rest` switch,** since a usage limit's line is said in every room where it
  left a person's words unanswered: on until it is set off in that room with `notice:rest:off` (or the rest
  words of the policy), and set on again with `notice:rest:on`. A room switched off is told nothing; switched on
  while the limit still stands, it is told then.
- **The restart notice is every platform administrator's private room's,** each under its own switch. The going-down line is a system notice the stopping
  receiver sends, a deployment's or an unannounced stop's (「System notices」). On the next start-up the owner's
  session is told it is back, with the deployment's purpose, and says so in the same round as the deployment's
  outcome; the same round or the one the deployment briefing opens also briefs him on what went live (「What each
  path says」).
- **No feature announcements.** A deployment tells no group room what the agent gained, and no room hears the
  deployment briefing; the owner's own chat hears the going down, the coming back and what went live.
- **The restart notice can be switched off per chat:** going down, back up.
- **Where it is switched:** inside the chat with `notice:restart:off` / `notice:restart:on` (or the words of the
  policy), which refuses a value other than on or off before it writes.
- **It is on unless switched off;** the setting is stored per chat in the receiver's database.
- **The infrastructure room** is switched off for it, and hears nothing of the agent's own state whatever the
  switch says (`docs/rooms.md`, 「The infrastructure room」).

## A failure says why

- **Every failure order carries its cause** as a plain sentence under `cause`, beside what failed and what
  follows. The agent reads it and says it in its own words, so the owner hears why and not only that.
- **The run that failed owns its cause.** The unit that saw the failure writes the sentence, in English.
- **No internal message is pasted.** An error's text, a stderr tail or a list of problems goes to the unit's
  journal or the run log, never into the fact, and never cut to a length mid-sentence.
- **An unknown cause is said to be unknown**, with where the whole account is: the run log, the unit's journal, a
  job's record.
- **A broken run is an order, not a notice.** The agent reads the cause and says it itself; the one fixed line is
  the last resort for when no session can answer.

## System notices

- **A line the receiver sends as the service, not as an agent, is a system notice.** It states what the service is
  doing, in no persona's voice, and opens with no mark: it is said as a fixed line (「Lines that stay fixed」), so
  the room's record keeps it with the kind `fixed-line` and the line it was said from, and the chat service is
  handed its words alone.
- **The going-down notice is one.** The receiver sends it to every platform administrator's private room as it stops, under the
  restart switch: a stop a fresh deployment record speaks for names the items the record carries, and a stop no
  deployment announced says the service restarts. The back line stays the agent's own, voiced (「What each path
  says」).
- **The console stands it as a system line** rather than a bubble, by its kind, as every fixed line.
- **It is never heard in an agent's voice.** It carries no full-reading chip, and no send carries it, so no notice
  round's summary speaks it.
- **It never makes a round a conversation.** Handed to a round as a new message, it counts as nobody speaking,
  so the notice round it rides in is still summarised (「The summary of a notice round」).

## Lines that stay fixed

Each is sent as a code with its fields, because no session is to say it in its own words: no session can say it
at that moment, or the line must reach the room as itself. Its words in the room's language are rendered by the
web unit's language packs (`POST /words/render`, `docs/boundary-api.md`, 「The web unit」).

- **A person never reads a code.** Where the web unit cannot render a line, or its pack holds no sentence for the
  code, the line falls back to the plain sentence the receiver's policy keeps for that code in the rooms' language
  (`policy/fixed-lines.toml`), its fields filled in as words: a list as its members, a draw's result as its values.
  An agent the line names stands as the label its registration carries, its name where it carries none, as the
  console shows it and the web unit's rendering names it; the policy's sentence takes no particle by the name's
  sound, so a Korean sentence there carries both where one follows the name. A line whose words differ by one of
  its fields takes the sentence the policy keeps for that field's value where it keeps one, and its code's otherwise: `session-handed-over` reads as a reset for the cause `reset`, and as
  the agent going to sleep to tidy its memories and waking in a fresh session for every other cause. Where the policy holds no sentence for the code in that language, the line is dropped, nothing reaches the room,
  and the journal says which line and why. A code and its fields, or any JSON, never stand in a room.
- **A usage limit's lines are the receiver's own sentences.** `rest-begins` and `rest-ends`, the codes the policy
  lists under `own`, are said in the policy's sentence first, which writes the moment a limit ends with its time zone
  (`UTC+09:00`), at the offset the policy writes a room's times in. In a language the policy holds no sentence for,
  the web unit renders them, asked with no `until`.
- **A fixed line is the service's own, never an agent's.** No send asks for one: a session's words reach a room
  only as its sends in its own round (`docs/messages.md`, 「What an agent can send back」).
- **A line a chat service hands over is kept as a fixed line.** A person coming into a room or going out of it, said
  by the platform as a line (bmo-chat's `docs/contract.md`, 「Lines」), is kept with the kind `fixed-line` and its
  code and fields as they came, beside the plain sentence the service wrote for it (`docs/api.md`, 「The chat
  services」).
- **A fixed line the receiver says into a room itself is kept as one.** The room's record keeps its words as they
  were rendered, with the kind `fixed-line` and the line it was said from, its code and its fields, so a screen
  reading the room knows what the line is without matching its words (`docs/api.md`, 「Messages」). This holds for
  each line in the table below the receiver says on its own: the rest and its lifting, a broken run's last resort,
  a shut room, a memory being tidied, a room's members by account, a session handed over, the going-down notices (「System
  notices」), and a person's supply left empty, which the agency asks for beside the instruction it queues (`docs/api.md`, 「Instructions」, its `line`), and an agent's
  night of sleep, which the agency asks to be kept (`docs/api.md`, 「Kept lines」). A draw's line goes out as the agent's send, so it does
  not carry the kind.
- **A line kept in the record alone goes to no chat service.** `session-handed-over`, `slept` and the lines of a room's members by account are kept in the room's record,
  in the road's own voice and with its kind and line, and the screens reading the room are told; it is carried to
  none of the room's providers, whatever road the room has. A read-only room keeps it as any room does, since
  nothing is sent anywhere; an archived room is locked and keeps nothing, and neither does a room no road holds.

| Line | Why it stays fixed |
| --- | --- |
| `rest-begins` (a usage limit begins) | No model can answer while the limit holds. |
| `rest-ends` (the usage limit lifted), said by each agent in the rooms it said `rest-begins` in but an administrator's private room, which hears the lifting voiced | A round in each of those rooms would cost a model round for one short line; a room told the agent cannot answer is owed the word that it can. |
| `provider-down` (the provider stopped answering) | No model can answer during the outage. |
| `run-broken`, the last resort when a run broke and the agent cannot answer the order about it | No session is able to say it; it is composed out of what the broken run left. |
| `chat-denied` | The room is being shut; its session is not woken for it. |
| `going-down`, `going-down-for-update` (the system notices above) | The service is stopping. |
| `account-let-in`, `accounts-let-in`, `unit-let-in`, `account-left`, `account-taken-out` (an account let into a room, several let in at once, an organisation unit's members let in, an account leaving or taken out, each naming the accounts by their keys, `docs/receiver.md`, 「Console rooms and accounts」) | It records who did it, as it was done, for every member to read; no session is woken for it. |
| `session-handed-over` (an agent's session handed over to a fresh one or started afresh, with why, kept in the record alone, `docs/unified-bmo.md`, 「The room's line」) | It records what became of the session as it was done, whichever road asked it; no session is woken for it, and the fresh session has said nothing yet. |
| `supply-closed` (a person's run found no supply source left, said once into the room the run answers while it stays so, with why) | No send can go out in the room until a source opens, so no session can tell the person; the supply fact the agency queues there only rides a round that never comes. |
| `research-failed` (a research run ended without its result, said once into the room it answers, with the run and why) | The person must hear it at once; the instruction beside it only tells the agent, which answers when it can. |
| `slept` (an agent's brain slept the night through: the date and what it learned, merged and closed, kept in the agent's owner's private room alone, `docs/api.md`, 「Kept lines」) | The sleep is a run apart that answers no room, so no session says it, and the owner reads it as a record rather than a message. |
| `draw` (a fair draw's room line) | A gate that rewrote it would make the draw impossible to check (`docs/random-draw.md`). |
