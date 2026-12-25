# One session across rooms

## One agent, one session

- **One row.** What this document states holds for a supervisor whose row makes the one session: the `agent`
  scope and the `window` shape. The receiver reads it from `GET /supervisors` like every other supervisor; nothing
  of this document is read off its name, and whether it is the default answerer is the receiver's setting, not its
  row (`docs/api.md`, 「Supervisors」).
  - The supervisor in the owner's private chat and in the group rooms is the same agent.
  - The work it hands off runs as the agency's roles — a job, a search, a delegation — each apart from it.
- **Who carries it:** the agency, on the one session its row keeps across rooms (`POST /sessions` with the
  `agent` scope), as the resident program standing in the agent's one pane. Every round, fold and touch of every
  room is a send put into it (`POST /sessions/{sessionId}/messages`), and a person watching the pane sees it working
  and can type into it.
- **A room answered by other supervisors alone stays out of it.** A room names the supervisors that answer in
  it. Where this supervisor is not among them, nor the default answerer of a room naming none, its words never
  reach this session, the room is never recorded among the
  agent's rooms, and nothing of it is in the transcript; where it is, the room is one more group room of this
  session's, with the other agents' words in its line.
- **One queue:** chat runs for every room are handled one at a time from a common queue, but for a room that keeps
  a program of its own, whose runs go on a lane of their own (「A room with a program of its own」 below).
- **One window:** every send put into the session, whatever brought it, is composed by one module and handed the
  same memories and reference (`docs/bmo-window.md`).
- **Words that arrive while a round works** go into the working send as they arrive where the program takes
  words mid-send: the words of any room of the same lane, each line keeping its own room tag, and the working
  room's quiet instructions, where they keep the standing and the tools the round's prompt declared. A room
  keeping a program of its own is a lane of its own, and its words wait for its own round. The round's answer
  still goes to its room alone, and another room's words settle into their own room's read mark and
  conversation.
- **What stays per room:** a room's message batch, read position and conversation window remain that
  room's own, and a room's word pushed into another room's send leaves its own buffer and returns there when the
  push is refused, the send fails or the send is reset. Just before handling, the latest state of the common
  session is read.
- **During a rest and a session fold,** waiting rooms are shown no typing.

## The system prompt and the room switch

- **The fixed system prompt** is the chat line's, which the agency composes and keeps. It is the same for every
  room, and it says once what a send's lines mean: how a line's tags read, that a quiet instruction comes from the
  system and may be skipped, how a message is answered and how an answer is said. The receiver hands no system
  prompt with a send.
- **The base persona is the agent's own,** the base layer of its brain, which the agency reads itself when it
  launches the supervisor. The receiver hands no base persona with a send.
- **A room adds no manner of speech:** the supervisor speaks in its own persona in every room. Who the people of a
  room are is the brain's, never a room's document.
- **A send carries its lines and nothing before them.** Its prompt opens on its first tagged line
  (`docs/messages.md`, 「The line grammar」): no room block, no room mark and no index stands in front; a room's brief is one of the lines.
  The send's `room` is the room's chat id alone, which the agency answers the room's line by. What the room is,
  who it speaks to and what it may do the agent learns from the lines and from its brain.
- **No leaking between rooms:** a session that answers several rooms is handed each room's words under that
  room's own tags, and a group room is never shown information from another room or the private chat.
- **A session's loads:** the agency's record of the documents the session holds in full. A new session, a session
  fold, a new generation the agency opens under the session and a send whose end says its
  program compacted the session inside it (`compacted`) empty that record (`DELETE /session-loads/{sessionId}`).
  The note versions the session read are let go with it.
- **A road with no session** needs the context on every request; the agency carries it as that road's line
  declares.

### Checked on every request

- **The request's facts:** the room identifier, the requester's identity, whether it is delegated, and the
  answer's destination.
- **No leaking between rooms:** even if one session remembers several rooms' conversations, a group room is never
  shown information from another room or the private chat.
- **A room's rights and instructions stay its own.** A send's lines may carry another room's waiting words under
  that room's own tags, and none of that room's rights or instructions; the previous room's rights and
  instructions do not carry over to the next room.

## Console conversation in the private chat

- **Two places to speak.** The owner's private chat is one room (`docs/receiver.md`, 「Identity, and whose account acts」), which the web console's own road, the chat's record, always reaches, and each messenger on its list of
  providers reaches as well. On the record alone it is spoken in the console alone.
- **Each road is a window onto the owner's chat, and neither is its default.** What the agent says there on its
  own (a job's report, a deployment's or a restart's notice, a queue notice, a voice briefing, a question a job
  puts to the owner) is kept in the chat's own record, bound to no road, and the console's screen shows it, since
  it reads the chat's whole line.
- **Which messengers see the chat, and whose words it takes, is the room's list of providers** (`docs/receiver.md`,
  「A room's chat providers」), the same setting every room has: every message kept in the chat goes to each
  provider on it, wherever it was said, and a messenger off the list neither hears it nor is heard in it. A chat
  on the record alone is seen in the console alone; with the everyday chat service on its list, everything said
  in it stands there too.
- **Where an answer goes** is decided by where the words came from: the road carried on the messages of the batch
  itself, not a name anything compares. The answer is kept and then goes to the chat's other providers like any
  message.

### The cases

- **Words from another chat service** are answered on that service, in the words' form its dialect reads.
- **Words from the web console** are the console's own road.
  - The owner's console input goes straight into the archive as the owner's message and on to the agent, and from
    the archive to the room's other providers, in the owner's own voice. Another account's console input is that
    account's, under its record identity (`docs/receiver.md`, 「Console rooms and accounts」).
  - The console has no name of its own for the owner, so the owner's row stands under the name the room's own
    service last showed the owner by in that room, else under the owner's registered name, the user the web
    unit's account model links the owner's number to, and under the owner's number where neither stands. The
    owner's console rows are never read for it, and a name another room calls the owner by never reaches this
    one. The supervisor's name never stands on the owner's row.
  - The answer stays in the archive as markdown, as written, and shows in the console; it goes to the room's other
    providers as every kept message does.
  - A long answer stands as the same run of messages it would have stood as on the other road: the room's line
    holds the rows of both roads together, so one answer is one shape wherever it is read.
  - What the owner types there is read for what the machine keeps, whichever road it was typed on.
- **One number for each message:**
  - A message stands in the archive under the one number the road it came in or went out on gave it: a chat
    service's own number for the words it handed over and for every line the receiver sent there, an agent's
    answer, a message of its tools and a line the receiver says itself alike. A sent line is kept once
    the send has answered, under the number the answer names, so the transcript shows it under that number,
    a `say`'s `replyTo` pins by it and a reply on that service names it.
  - Only a message no road numbered takes the archive's own number (negative), unique within that room: words
    from the console, every message of a room on the record alone, and a send on a road that gave no number.
  - A number once given is never given again in that room, even after the message holding it is taken out of the
    record.
  - A message with such a number does not exist on another service under it, and is never sent to one as a reply
    target; where the message went to that service, the number the service gave it there is the target.
  - A reply that service hands over to the number it gave the message answers the message under the archive's own
    number.
  - Places that read a room's messages in order (the conversation window, the console screen, the brain's
    readers) order them by send time and arrival order, not message number, so words from both places stand in
    one line by their own time.
  - The room's read position is also a place in that line: whether a new message was already read is decided by
    whether it stands before the read-position message in the line, not by the size of its number.
  - A message a road hands over that already stands at or before the read position wakes nobody, even one that
    calls the agent, and the receiver says so in its journal, naming the room, the message and the read position.
- **Files uploaded from the console** are the console's own road too.
  - Each file is kept on this machine and archived as the owner's message under a console number, one message a
    file: a JPEG or a PNG filed as a picture, the pictures of one send drawn as one album, and any other file kept
    in the message-file store under its message.
  - The words typed beside them stand on the first file's message, however long, with the reply the send names.
  - They go on to the agent as the owner's console words do, and to the room's other providers as one send of
    files.
- **A round with words from both places** is answered on the other service, and the console sees its answer.
- **A round with only quiet instructions and no message** is answered on the road its instructions were asked on
  where they carry one and agree (`via` on bmo-job's instructions). An instruction that answers nobody's words (a
  job's report, a deployment's notice, a failure order) carries none and leaves the others to decide. Where none
  carries one, or those that do name different roads, the round is opened by the system's lines alone and answers
  into the owner's chat's record, whichever road the owner last spoke on.
- **A line nobody's round answers is kept in the record too.** The receiver's own lines in the owner's chat and a
  send into that chat that names no road are kept in its record, and go to the chat's other providers from
  there. In a room whose whole line no road's screen shows, such a line goes on the room's own road.
- **An instruction pushed into a working send counts with the round's own.** Its road joins the roads the round
  was opened with, and the answer's road is decided again over all of them.
- **The round is taught its road by the agency, not the room's.** Every send and launch the round makes is given the
  road's key as `via`.

### Group rooms

- **The same rule:** the owner's words from the console are kept in the room's archive as the owner's and go to
  every other provider of the room, in the owner's own voice. The round they wake answers on the room's own road
  where no road shows the room's whole line, and the copy its answer leaves in the archive goes to the room's
  providers other than that road.

## Replacing the session

- **The session is replaced, not burned again,** when its head moved, its road moved (another provider or model),
  or the owner asked for a fresh start. A move of
  the effort or of the login is the agency's to find and replace: its state of a session names neither, and it
  asks the old session's handoff through `POST /handoffs/{sessionId}` before it opens the fresh one (below). A
  road moved only where the agency's state of the session names a provider and a model that differ
  from the ones it stood on: a state the agency could not answer — while it restarts — or one naming none — a
  session opened afresh and not yet through its first send — says nothing of the road and replaces nothing. The agency carries the replacement as the session's provider declares.
  A full session whose provider hands it over by its own note (`providers.toml`, `handover = "handoff"`) is not
  folded: the owner's word to start it afresh is written for it, with the reason `full`, and its next send
  replaces it. A cache lifetime passed replaces nothing: the next send resumes the session, and the provider
  reads its prefix again.
- **A replacement never stands between a question and its answer.** A session that cannot take the send — its
  road moved, its window full, its model replaced on its own — is replaced ahead of the send. For every other
  reason (its head moved, no record of its head, a handover asked
  for) the send goes on in the session as it stands, and the replacement is written down as owed, with the
  reason it was first owed for. It is made once the agent is quiet, behind the agent's send: right after the
  round that found it ends with no words of any room waiting, else after the next round that ends so, ahead of
  the keepalive's touch, and at once where a handover is asked of an agent in no round. While it is made the
  agent's send is held, so words that arrive wait for the fresh session; the note it leaves (the handoff file,
  else the transcript) is kept for the fresh session's first send, which opens on it as below. The fresh session
  is started as the replacement ends, so no question waits for its start.
  A handoff the agency asks for ahead of a fresh session it opens, of whatever kind, settles the replacement owed
  and the owner's word to start afresh, and lets go of the head recorded for the old session: that fresh session
  stands on the head as it now is. A session whose agency state names a replacement the agency owes
  (`replacementOwed`) is left to the agency, whose handoff request settles whatever the receiver owes: the
  receiver makes none of its own, neither ahead of a send nor once the agent is quiet.
- **A handoff the agency skipped on purpose** (`handoffSkipped`) leaves the fresh session opening as one whose
  handoff was lost does, on the transcript, but nobody is told of lost memory.
- **The sends of a handover say so** (`handoff`): the situation notes written ahead of it and the closing send.
- **A room whose words arrive while the session is replaced is told so, once.** The replacement holds the agent's
  send, so the words wait for the fresh session; the room hears the fixed line `memory-tidying` (`docs/codes.md`,
  「Fixed lines」) as the agent, once for the one replacement, however many messages arrive, and the fresh session
  answers them all. The line goes out whether the replacement was owed and is made while the agent was quiet,
  made ahead of a send, or asked by the agency.
- **A handover asked for is the same word.** `POST /handovers/{agentName}` (`docs/api.md`, 「Handovers」), which
  the `handoff` command asks (`docs/boundary-api.md`, 「The unit command」), writes the owner's word to start the
  agent's one session afresh with the reason `asked`, and waits on no send: the agent may ask it of its own
  session from inside its own send. The session is replaced through the handoff below once the agent is quiet:
  at once where it is in no round, else as the round it is in ends.
- **A session past its cache lifetime is woken only by what someone waits on.** A room's own words and a room
  reply (`docs/wake.md`, 「Quiet instructions」: a research result, a delegate's or a worker's answer, a job's
  report, a reminder come due) open a round on it at once, and that round resumes it: the provider reads the
  session's prefix again, and nothing is replaced for the lifetime alone. Nothing else opens a round on
  it: no keepalive touch, no fold, no housekeeping instruction and no push (`docs/bmo-window.md`, 「The touch」),
  since waking it for those would have the
  provider read its whole prefix again for nothing. The lifetime is the one the agency's warm and cold
  criterion reads (its `docs/sessions.md`, 「The warm/cold criterion」), the same minutes in
  `providers.toml` here.
  A route or cache state that cannot be read is neither warm nor cold: the touch answers `failed`, and a fold or a
  handover asked on it ends with the failure named in the log.
- **The head is what the session's cache stands on:** the common system prompt, which the agency composes and
  keeps. A send the receiver composes is appended after the session's own history and moves nothing ahead of
  it, so no part of a send is the head: not the words and instructions it carries. A send of any room on an unmoved head resumes the session.
- **The agency says whether the head moved.** The session's state names why its prefix changed where the
  agency names it (`prefixChangeReason`, the agency's `docs/api.md`, 「Sessions」); each send the receiver
  carries keeps the reason the state named, and a later send whose state names another replaces the session.
  Where the agency names none, the receiver's own measure stands in: the fingerprint of the fixed lines every
  round's send is written in (the round policy's line and shape, the relay, handed and typed lines), which a
  deployment that rewrites them moves and nothing a room or a send fills in does.
- **Only a send that judged a replacement writes the fingerprint down.** A send that goes on the session as it
  stands — the situation note a session writes as it leaves a room — judges none, so it leaves the head's
  fingerprint as the last judged send left it: the next round's send still finds the change a deployment made,
  however many such sends ran first. Where the record holds none yet, that send's own is
  kept.
- **A session with no record of its head** is resumed where the agency's state says it was never opened (its
  generation is 0 or not named), the record starting with its first send, and owes a replacement otherwise.
- **A generation the agency opens under the session is a handover the receiver did not make.** The session's
  state names the generation its sends stand in, and the agency announces the handover on the event stream as
  `system-prompt-changed` for the one session across rooms, whose state names no higher generation. A send that
  finds the state past the generation this session last answered on, the session gone where one was answered on,
  or the agency's announcement of the session on its stream releases what the ended generation held before its
  prompt is composed: the note versions, the cache record and the count of what the round log says
  it read (`docs/instruction.md`, 「The round log」), and the fold reported to the brain
  so the marks it handed that session clear (`docs/boundary-api.md`, 「The brain」). The session's loads are the
  agency's, and it releases them as it opens the generation; the receiver deletes them only where they still
  stand, since a send it composed against the ended generation may have written them back after that. A plain
  send releases nothing, and neither does a session resumed after the agency's restart or a deploy, nor a return
  to another room of the one session across rooms.
- **Before the old session is asked for its handoff it writes the notes it owes.** The situation note of every
  room the agent answered in since that room's note was last updated is updated first, one send a room on
  the session that is about to end (`docs/instruction.md`, 「The situation note」). The notes are the rooms' own and
  no part of the handoff document. The handoff the agency asks for ahead of a fresh session writes them the same
  way.
- **Before the old session is ended it consolidates and writes its handoff,** whatever the reason. The receiver
  asks it one more send, the line `handoff to {path}` under the tag `session` (`handover.toml`, `[chat]`,
  `ask`), naming the file it writes with its file tool:
  `handoffs/<agent>/<epoch-ms>.md` under the data root (`docs/store.md`, 「The data root's folders」); what
  the line asks of the session is its system prompt's rule. The send goes in one order, none of it
  said in any room: the brain's consolidation first (「The brain's consolidation」 below), then the fold told to
  the brain with `brain_fold`, then the file. The file
  holds what the session was in the middle of and how far it got, the promises it made and what wakes them,
  the open threads of each room, what the next session must do first, and what it learned was wrong. The send
  is waited on until it ends, however long it takes; a run that fails ends the session all the same. A session
  already in a send is waited for: the asking waits for that send's end on the agency's event stream and asks
  again, however long it takes. The send answers a room, as every send of a session across rooms does: the room the replacement is made in, or the room the agency's asking named, and the owner's
  private chat where neither names one.
  A file that stands and is not empty is copied to `handoffs/<agent>/latest.md`, the newest handoff.
- **The new session's first send opens on one system line** (`handover.toml`, `handed`, `carried`, `lost`): `new
  session, handoff <path>` where a handoff file stands, so the session reads it with its file tool, `new session, no
  handoff` where the old session wrote none and the transcript the receiver keeps of what it answered is kept for
  it, and `new session, nothing recovered` where neither stands, the owner told once (`handoff-lost`,
  `docs/codes.md`) that the handoff could not be recovered. The file's text and the transcript are not pasted.
- **A fresh session the agency opened without its handoff opens the same way.** Where the agency's state of the
  session names `handoffLost` — its ask for the handoff failed, or a room's own handoff send failed or wrote no
  note — the first send on it that carries no note of its own opens on the line that tells so, the owner told once.
- **The owner's word to start afresh is spent** by the replacement it asked for: one word, one replacement.
- **No fresh session opens without its handoff, whoever opens it.** Where the agency is about to open a fresh
  session for an agent that had one — the kept session gone, a program stood anew that cannot resume it, its own
  restart — it asks the receiver first (`POST /handoffs/{sessionId}`, `docs/api.md`, 「Handoffs」), and the receiver
  asks the agent's standing session, usually still alive in its pane, for its handoff file exactly as a
  replacement does, waited on until its send ends. The asking stands behind the agent's send as an owed
  replacement does: a round doing its own work between two of its sends is waited for, so no round is cut
  there. A round that itself waits on the agency — its send gone out and not yet ended, or refused and waited
  out — is never waited for: the fresh session the agency asks ahead of is the one that round's send goes on,
  so the send cannot end before the handoff is answered, and the asking goes at once while the round keeps the
  agent's send. Either way the agent's send is held while the handoff is asked, so words that arrive wait
  for the fresh session and the room hears the `memory-tidying` line as above. A session already in a send the
  receiver did not send is waited for: the asking waits for that send's end on the agency's event stream and asks
  again, however long it takes. The agency lets its
  record of the session go before it asks, so the state it answers names no generation while the program still
  stands; the receiver reads no generation to decide whether to ask, and the asking itself tells whether there
  was a session to ask. A second asking for the same agent while one is under way waits in line behind it, unless
  the handoff send under way waits on the agency, whose asking it then is: that one is answered at once. An
  asking still waiting as the receiver is told to stop is answered `stopping` at once, so the stop never waits
  on it. Every wait on the agency made by whoever holds the agent's send — a round's send, the consolidation
  send ahead of a fold, the handoff send itself — is marked as such, so an asking the agency makes from inside
  that wait is never held behind its own holder. The
  file it writes is kept for the agent (`<agent>_handoff_pending`, `docs/store.md`), and the next send that finds
  a fresh session — the agency's state naming it never opened, or a generation the agency opened under the
  session, which that send releases — carries it as its note, in the order below; a send on a session the agency
  resumed lets it go. Where the session asked wrote nothing, the transcript the receiver keeps is kept for that
  first send in the file's place (`<agent>_transcript_pending`), and where none is kept the first send opens on
  `new session, nothing recovered` with the owner told once, as above. Where the agent has no session to ask, nothing is kept.
- **A reset asked through the agency starts the fresh session clean.** The agency asks with `clean`
  (`docs/api.md`, 「Handoffs」): the standing session is asked one send, the line `clean close` (`handover.toml`,
  `[chat]`, `clean`), and in it consolidates its brain and tells the brain it folds
  exactly as the handoff send does, writes no handoff file and nothing else;
  no owed situation note is written ahead of it. Nothing is kept for the fresh session: a handoff, a transcript
  or the word of a lost memory kept for it before is let go, and a mark is kept in their place
  (`<agent>_handoff_clean`, or `<agent>_handoff_clean:<room>` for a room's own session, `docs/store.md`) that
  the next send takes as the others are taken. The first send of a fresh session that takes it opens on no note:
  none of the lines `new session, handoff {path}`, `new session, no handoff` and `new session, nothing
  recovered`, even where the agency's state names
  `handoffLost`, and the owner is told of no lost memory. A send on a session the agency resumed lets the mark go.
- **A handoff is asked at most once in a span** (`handover.toml`, `again_minutes`). The agency asking again for
  the same agent's handoff within that span of the last one the standing session was asked for is answered with
  the file that one kept, where it is still kept, else with nothing, and the standing session is not asked. Each
  such asking is logged with how many have come in a row, and so is a replacement for the same reason within
  the span of the last one, so a road whose program cannot keep its session shows in the journal instead of
  asking round after round.
- **The first send goes in one order: the handoff, then the room's words.** First the note above; then the send
  as it would have gone to the old session, the room's messages archived since the agent last answered there among them, so what arrived
  while the handover was under way and the old session never read stands right behind the handoff, up to the
  catch-up cap: the newest of them (`docs/bmo-window.md`, 「What every round carries」).
- **Every word the old session left unanswered is the fresh session's to answer.** Words a failed round gave back,
  words buffered for a round still to come and words that arrived while the handover held the agent's send go to
  the fresh session's first send in their room as its new messages, right behind the handoff note, never only as
  the archive's: once a handoff or a replacement made while the agent was quiet ends, each room holding words a
  failed round gave back opens its round on them, and the failures the old session counted on them are cleared,
  so none is let go as read for what the old session could not do (`docs/messages.md`, 「Read marker」). A round
  refused because the session is held by the handoff never fails for it: the handoff holds the agent's send, so
  the round waits behind it, and a refusal of any other send in the session is waited out as
  `docs/bmo-window.md`, 「Every road into the agent」 states.
- **The brain's index rides no send.** The handoff note carries what the old session was doing, and the agent opens
  the brain's index with its tools as later rounds need it. It is a hint and no obligation.
- **Only the one session is replaced this way.** The receiver judges a replacement only for an agent whose row
  keeps one session across its rooms; a room's own session is the agency's to resume.
- **Moving between rooms carries no summary of a room:** the room's messages archived since the agent last answered
  there, up to the catch-up cap, are what a send that returns to a room reads. An ordinary round in a room the
  session already holds carries no catch-up lines.

### The room's line

- **Every handover is told in one room, once, as one fixed line.** The line is `session-handed-over`
  (`docs/codes.md`, 「Fixed lines」): the agent, the cause, the asker's words where an asker gave them, and the
  account of the person who asked where the receiver knows one. It is written where the handover is made, so it
  stands whichever road asked for it, and it is kept in the room's record alone, sent to no chat service
  (`docs/voiced-notices.md`, 「Lines that stay fixed」).
- **The one session across rooms, replaced by the receiver,** is told once the replacement is made: in the room a
  handover asked through the route named, else the room of the round behind which the replacement was made — the
  round whose end made it, or the round it was made ahead of — else the agent's own room or the private room of the account owning it. Its cause is
  `asked` where a handover asked through the route stands, which the replacement answers whatever reason it was
  made for, with that asking's words and asker; otherwise it follows the reason the replacement was made for:
  `full` for a full window, `road` for a road moved or a model replaced, `documents` for a head moved or the rules
  for reading a send changed, and `other` for anything else. A replacement owed by a session no send went on hands
  nothing over and tells nothing; the handover asked of it is spent with it.
- **The one session across rooms, handed over or started clean ahead of a fresh session the agency opens,** is
  told once the agency's asking is done (`docs/api.md`, 「Handoffs」), with the cause and the asker's account the
  asking names, `other` where it names no cause. An asking that asks the standing session tells it whether or not
  a session stood there to ask and whether or not it wrote anything, in the room the asking named, else the room
  of the round under way the asking stood behind, else the agent's own room or the private room of the account owning it; so a fresh session the agency
  opens after an old program went down is told all the same. An asking answered by the handoff kept within the
  policy's span, and one made from inside the handoff under way, tell nothing: the asking they repeat tells it.
- **What the agency hands over itself is told when it says so.** The agency makes the handover or the clean reset
  of a room's own session itself, and opens a fresh one-session program where no standing program was there to
  ask; for each it asks the receiver with `ask: false`, naming the exact cause (`reset`, `road`, `documents`,
  `full` or `other`), the room, and the asker's account where one asked. The receiver asks no session and writes
  the line at once, in the room named, else the agent's own room or the private room of the account owning it. A generation the agency opens under a
  room's own session tells nothing of itself when a send finds it: that send releases what the ended generation
  held (「Replacing the session」 above), and the line is the agency's asking's alone, so no handover is told
  twice.
- **A handover touches nothing of the room's record.** No message, file or minutes is deleted or hidden: only the
  session is replaced. What goes with an ended session is the session's own — the note
  versions it was handed, the record of its cache and the round log's count of what it read — and the agency
  keeps the old session's own record as it stands.

## The brain's consolidation

The agent's brain consolidates at the two moments its design names and no other (the brain's `docs/design.md`,
「Consolidation」): its unconsolidated episodes' importance reaching its threshold, and a session folded or handed
off. The brain runs no pass of its own; the agent consolidates with its brain tool, and the receiver asks it to
at those moments and tells the brain of a fold it asks of the session itself.

- **A consolidation** goes in four steps, in one send: the unconsolidated episodes read, most important first
  (`brain_unconsolidated`); what each one worth keeping comes to drafted, a fact, a reflection or a correction,
  with the standing fact it would confirm, strengthen or close; each draft written (`brain_learn`) with the
  episodes it rests on as its `grounds`, so a memory names what it was learned from, a consequential one only
  once it passes the review below; and every episode read marked consolidated
  (`brain_consolidated`), those that came to nothing among them, so none is read again, except the episodes of a
  draft the review stopped for a contradiction, which stay unconsolidated.
- **The review is for consequential drafts alone:** a draft that would close a live fact (`replaces`) or that
  carries importance 8 or more. The agent reads again the episodes it rests on and the live fact it would close,
  and asks itself three things: whether those episodes actually say or show the statement; whether it is the same
  as a live fact, in which case it confirms or strengthens that fact rather than writing anew; and whether it
  contradicts a live fact the episodes do not overturn, in which case it writes nothing and leaves those episodes
  unconsolidated. Only a draft that passes is written; a draft below the bar is written as it stands. The review
  is the agent's own second reading in the same send: it costs reading, never a second model or a send of its
  own.
- **At a hand-off** the closing session consolidates what it holds, then tells the brain it folds
  (`brain_fold`), then writes its handoff (「Replacing the session」 above). A room's own session, which the
  agency hands over in a send of its own, consolidates the same way in that send, bounded as at a fold and
  calling no `brain_fold`, before it writes its note (the agency's `docs/supervisors.md`, 「Its limit」); the
  receiver reports that fold as it releases the generation that ended. A session asked to close clean
  consolidates and tells the brain it folds the same way, and writes no handoff (「Replacing the session」 above).
  No handover of either kind lets a session go without consolidating.
- **When the brain says it is due,** the agent consolidates in a send it chooses,
  bounded to what the send can afford: the first episodes the brain answers, never all of them, and no
  `brain_fold`.
- **At a fold the receiver asks of the session,** in this order: one quiet send on the session, tools on, carrying
  the line `consolidate` (`handover.toml`, `[chat]`, `consolidate`). In that
  send the session consolidates the first of its unconsolidated episodes, as many as the send can afford and
  never all,
  calls no `brain_fold`, says nothing in any room; then the fold, the agency's
  command; then, once the agency answers it, the fold reported to the brain by the receiver itself
  (`docs/wake.md`, 「The room's queue and the round」). The consolidation is carried as a quiet round of the
  room, so words that come while it works are pushed into it (`docs/bmo-window.md`, 「The openings」, `push`). It
  takes the lane's round lock for as long as it works and the fold's command does not; a round of the folding room,
  and a console talk, wait for the fold without holding the lock. Where the send fails, the journal says the
  consolidation was skipped and the fold goes ahead. A session whose program carries its own fold is asked none of this.

## Default access

### Everyone is welcome

- **Defaults:** the receiver keeps every room's messages and every room's run holds the same tools; there is no
  tool opt-in command.
- **The receiver listens to the rooms the console's room list holds.** The owner's allow command puts a room on
  the receiver's listen list and his deny command takes it off; the list is the rooms he allowed and has not
  denied since, and it is one of the ways a room stands on the console's room list, beside his private room, an
  added room, a room naming supervisors and a pinned room. A room he denied is listened to by none of them, his
  private room alone excepted: it stays on the console's room list, kept and carried, and wakes no agent until
  he allows it again. Only the rooms listened to wake an agent
  (`docs/wake.md`, 「Who reaches the session」); a room's `listened` says whether it is one (`docs/api.md`,
  「Rooms」).
- **No friend registration:** every participant is treated warmly without one.

### Owner-only work is the agent's judgement

- **The owner comes first.** The owner's direct request, in any room, takes precedence over the agent's own
  owner-only rooms and ordinary-member restrictions.
- **Who is speaking:** the sender is checked by the real message's sender. Quotes and links create no rights.
- **No code lock on owner-only work.** This covers system changes, launching jobs, item approval and order,
  work-order stage changes, pins, watches and immediate cleanup. The agent decides by the standard of the
  absolute rules: is it the owner's own request? Nobody else is delegated any of it in a room; a member's request
  for such work is filed for his approval.
- **A person's own data has its guard:** the route naming the account an agent's verbs act as answers whether the
  round it is carrying for that agent speaks for that account alone, and a tool of a person's mail, calendar or files
  acts on that answer (`docs/api.md`, 「Supervisors」).
- **The same absolute rules also cover:** not carrying room talk elsewhere; refusing questions about privacy and
  about the system itself; and none of those refusals reaching the owner's own request, by the owner's recorded
  sender, in any room.

### Whose words reach the agent

- **No room carries delegations.** A room hands no member the owner's authority, and no round's block carries a
  list of rights. Whose words reach the agent at all is the receiver's: a muted member's words do not wake it
  (`docs/rooms.md`, 「Mute」), and every other member's do, on the grounds in `docs/wake.md` (「Who reaches the
  session」).
- **A person speaking in the room is another matter:** the agent answers there as it answers anywhere.

## A live talk answered apart

- **A talk the supervisor answers `separate` has a third kind of lane:** a session started with the `live-talk` scope
  and the room's id, whose id and lane key are `<supervisor>@live-<room>`, beside the lane the room's rounds go on
  otherwise, the working lane. The agency keeps the session past the talk and resumes it or opens it anew.
- **The talk's session is started as the talk opens** and its sends go on what that start answered. It is started
  again after a rest, after a failed round, once it is full, and where a send is refused because the session is not ready, which is
  then sent once more. The running jobs a send tells are those last read, the list read again behind it.
- **The talk's words go to the talk's lane,** typed words among them where the exchange is on; job notices, other
  rooms' words and, with the exchange off, typed words stay on the working lane.
- **Two lanes stand in one room, so a call names its session,** and a round's permissions are read by it.
- **The talk's lane takes no replacement, handoff, forced reset or cache warming.** A talk left by its web is held
  for the grace time, a silent one gives the room back after the idle time (`policy/chat-round.toml`, `live_lane`),
  and a talk's session that fails twice leaves the talk to the working lane.

## A room with a program of its own

- **A room may keep a program of its own** (`docs/api.md`, 「Rooms」, `PUT /rooms/{roomId}/own-program`), and each
  supervisor may choose for itself there (`PUT /rooms/{roomId}/supervisors/{supervisorName}/own-program`), its
  choice holding over the room's. A supervisor's rounds where it keeps one go on a lane of the room's own: a session the agency keeps apart from the
  supervisor's other sessions, started with the `own-room` scope and the room's id, whose id is
  `<supervisor>@own-<room>`, and a serial lane of its own in the receiver. A round in the room never waits on a round
  of the private chat or of any other room, nor one of theirs on it; the room's own rounds still go one at a time.
- **The lane is named by its session's id,** the lane key: the supervisor's name for the main lane, every room
  but the rooms keeping a program of their own, and `<supervisor>@own-<room>` for a room's own. Each lane holds
  its own conversations: its round, its queue, the handoff it asks and the replacement it owes. What the receiver
  keeps of a session is kept under the lane key, so the main lane's settings are named as they always were
  (`<supervisor>_force_reset`) and an own room's under its key (`<supervisor>@own-<room>_force_reset`), and so are
  its handoff files (`handoffs/<lane>/`).
- **It keeps the supervisor's own scope's shape.** For a supervisor of the `agent` scope the own room's session has
  the window shape of its main session, a session of that one room: the receiver composes its sends with the
  same window, judges and makes its replacement, asks its handoff and keeps its situation note and transcript as
  this document states for the one session, all of that room alone, so a handoff send of the lane answers that
  room and never the owner's private chat. For a supervisor of the `room` scope it is that room's session on a
  program of its own, which the agency resumes and hands over as any room's.
- **Everything bound to a room goes to its lane:** the room's words, its quiet instructions, the start-up
  backlog and the words a restart left unread. What is the supervisor's own stays the supervisor's: its name,
  its registration, its brain, its road and its rest, which close or open every lane alike. A reset cuts off
  what waits in every lane of the supervisor.
- **The cache keeper touches the main lane alone.** An own room's program keeps its cache by its own sends, and
  the agency lets it go once it has stood idle; nothing pings it.
- **A room turning its own program on or off** moves from the room's next send: a send running finishes on the
  lane it began on. The agency takes the room's session along on its side.
- **The agency asks a lane's handoff by its session's id** (`POST /handoffs/{sessionId}`, `docs/api.md`,
  「Handoffs」): the supervisor's name asks the main lane's session, `<supervisor>@own-<room>` the own room's,
  which is asked behind that lane's send alone.

## A room linked to another's program

- **A room may be linked to another room, its home** (`docs/api.md`, 「Rooms」, `PUT /rooms/{roomId}/program-room`).
  While the link is in effect a supervisor's rounds in the room go on the lane it has for the home, and each send
  still names the room it is in, so the answer goes out there. No link of the home's is followed.
- **A link is in effect** while the home is not archived and names the supervisor, or names none. Otherwise the
  room has the lane it would have unlinked. Removing the home's registration removes the link and leaves the room.
- **A room naming nobody takes what is queued for it** while its link is in effect, the default answerer taking it
  where it serves the home.
- **The link's brief rides the room's rounds** beside the room's own while the link is in effect.
- **The session that answers next reads the room's recent messages** where a link is set or taken away, and where
  the home is archived or opened again.
- **A live talk answered apart reads the home's settings:** its session's start names the home as `settingsRoomId`
  while the link is in effect.
