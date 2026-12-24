# The receiver's tools

The agents' tools bound to the receiver: `send`, under `tools/send/`, for acting in rooms, and `rooms`,
under `tools/rooms/`, for opening an agent room and adding a chat-service room (「The rooms tool」 below). The
tool host places each and serves its entries to every session whose role holds them; this document is their part
of the catalogue and how their calls reach the receiver. The receiver's other tool, `wait`, holds no send: its
reminders and watches are `docs/reminders.md`'s. The other tools of the catalogue are their units'.

## Its entries

An agent's words reach a room only through these entries (`docs/messages.md`, 「What an agent can send back」): an entry
that holds words, asked in the agent's own round for the room its round works in or any other room the agent answers,
goes straight into that room, and one asked for another supervisor's room is handed to that supervisor (`docs/messages.md`,
「Words handed to the room's supervisor」). An entry takes a message's number (`replyTo`, `message`, `ownerMessage`) as a string of digits, which keeps a
number past 2^53 whole, and declares it with no other type, since a caller reads a value of a union as JSON and
makes it a number.

- **`say`**: words in the room `chat` names, on the road `via` names where given, with an optional
  `replyTo` naming the message there the line is to reply to; `reply` asks for that room's answer back. In the
  room the round answers, or any other room the agent answers, it goes out at once; for another supervisor's room
  it is handed to that supervisor.
- **`photo`**: one picture or an album, each `url` with an optional `label` (`docs/pictures.md`), and an optional
  `replyTo` naming the message it replies to. A `caption` is words, sent as `say` sends. A picture another room
  keeps goes on the owner's word alone, its message named as `ownerMessage` (`docs/room-files.md`, 「The owner's
  word」).
- **`file`**: one file from this machine, or several as one album, each a `path` and an optional `name`, with an
  optional `replyTo` naming the message it replies to; a `caption` is words, as for `photo`. A file a room's folder holds goes into
  another room only on the owner's word, its message named as `ownerMessage`, and a job sends none of them
  (`docs/room-files.md`). It is for a file a room saves or opens;
  a picture a room is to look at goes through `photo`, and the entry's manual says so.
- **`speak`**: the `text` said aloud, with an optional `spoken` the caller wrote after the engine's mechanical
  conversion, an optional `emotion` and an optional `alerts`, the notification sounds heard inside the note, each
  with the opening words of the sentence it stands before (`tools/send/speak.md`): in the room its own round works in, or any other
  room the agent answers, it goes out at once as a voice note in the agent's own voice (`docs/voiced-notices.md`,
  「An answer said aloud」); asked for another supervisor's room it is handed. Its verb is `voice`, so a room whose road sends no voice note
  is not shown it.
- **`brief`**: a voice briefing for one of the agent's own lines, with `kind` (`summary` or `full`), the line's
  `message` number, `text` as the spoken script, the line's room `chat` and optional `title` and `emotion`. It is
  made only in the agent's own round and is never handed: a notice turn's last line is summarised after
  `say` with `summary`, and a line whose whole reading the agent writes as its own script is given ahead of its
  chip with `full`
  (`docs/voiced-notices.md`, 「The voice briefing」). How to write it is injected through the entry's description,
  its `brief.md` manual and its schema; the tool holds no words and puts no message into a room.
- **`voice`**: an OGG/Opus voice note at `path`, with its `caption`, what it `said`, the `transcript` read out and
  an optional `replyTo` naming the message it replies to. A voice note is words, sent as `say` sends them.
- **`voice_claim`**: the voice of a live talk's speaker who says it is theirs, saved by the `message` they said it in,
  with an optional `name` and `chat` (the round's own where absent). It is asked of the claim's own route, not of
  `POST /sends` (`docs/messages.md`, 「Claiming a voice」).
- **`talk_report`**: asked work, a correction or a cancel a live talk's own session hands the working session, with
  its `kind` (`ask`, `correction` or `cancel`), `content` and an optional `chat`. It is asked of its own route
  (`docs/messages.md`, 「The live talk」).
- **`react`**: an emoji reaction on a message, or none to clear it.
- **`pin`**: a message pinned, or unpinned.
- **`sticker`**: one of the deployment's stickers, picked by its emoji, with an optional `replyTo` naming the
  message it replies to.
- **`random_draw`**: a fair draw (`docs/random-draw.md`).

Every entry is marked open-world. Its arguments are its schema, one JSON schema file beside the manifest for each
entry, and an argument the schema does not name is malformed. The road a send goes out on judges its verb itself,
and an entry that road cannot carry is refused at the call and sends nothing.

## How a call runs

- **The tool runs its own executable,** as every placed tool does. It reads the line from the call's session
  record (the run its place names, or the run's own variables). The record's place is its `place` where it names one, else its `labels.place`, which is
  where the tool host's record carries it; the line's variables are then read off that place's `run.json`.
- **Every entry but `voice_claim` and `talk_report` asks the receiver for the send:** `POST /sends` with the entry's name as `tool`, its arguments as
  `input`, and the asker (the room, the road the round names for it, the round's agent, the moment the round took its
  words as `began`, the chat that set it off as `by`, and whether a job asks). Where that agent's round is working
  in the room that set it off and the act holds no words, the receiver carries the act as that agent, on its own
  lines, and answers the lines it said, or those lines with the refusal it ended in; an act holding words asked
  in that round for the room its round works in or any other room the agent answers goes out as the agent's own
  line, and anything else (words for another supervisor's room, a job's call, a worker's, a call made outside any round) it hands to
  the room's supervisor and answers the line saying so
  (`docs/messages.md`, 「Words handed to the room's supervisor」).
- **An overtaken round sends nothing.** The receiver reads the agent's reset point from the agency's reset-point read as
  each send asks, beside the one it keeps from the agency's cut-off (`docs/wake.md`, 「An agent's
  reset」), and refuses a send whose `began` is at or before that point, before anything else is
  read, the refusal telling the round to end without another call.
- **Where each unit is found:** the receiver's address and token from the call's environment
  (`RECEIVER_ADDRESS`, `RECEIVER_TOKEN`), else from `env/receiver.env` under the data root, which the receiver's
  `tool-env` verb writes as it is deployed. The data root is the record's `dataRoot` where it names one, else the
  call's `BMO_DATA_DIR`, the variable every session the agency issues carries; the receiver's token is never a
  session variable. Each call goes under the agency's key, `env/identity/agency.token` of that data root, and once
  more under the token where no key stands or the receiver refuses it. The tool reaches no other unit.
- **A send's room is the one the call names;** a call naming none is refused, a `voice_claim` or a `talk_report` alone taking the
  round's own. Its road is the round's own
  for the round's own room alone (a call addressed to another room goes out on that room's own road), and its
  sender is the round's agent, who sends only where it answers the room and its role gives sending.
- **Where the receiver cannot be reached,** the call fails saying so; nothing is sent twice, since a call that
  reached a listener is never offered again.
- **A call waits for the receiver's answer within its act's bound.** Every entry is declared unbounded, so the tool
  host sets no limit on a call; the call to the receiver carries a bound its act gives it, and ends with the
  answer, the connection failing or the bound passing, never waiting on past it. A connection is given five
  seconds to open. A line, a spoken talk and a question of what a road performs are handed on or refused and
  answered at once, so the receiver is given a minute for them; a reaction, a pin,
  a sticker, a fair draw, the mark `speak` leaves and a `brief` go to the road, the round or the voice engine within
  the call, three minutes; a picture, a file and a voice note carry their bytes there, ten minutes. A call whose bound passed says so, and that what it asked may
  still be done, so the asker looks before asking it again. Every send returns once it is on its way, a draw once
  it is drawn and its line is out.

## Call context

- **What the tool fills.** The run name, the room the round answers, the road it answers on and who set a send off
  are never typed by the agent: each call reads them for itself.
  - No send has a default room: every send's entry names its room with `chat`, the round's own included, and
    `voice_claim` and `talk_report` alone take the round's own where it names none. The room the
    round answers is told to the agent and never filled in for it.
- **When it is read.** Every call reads the context afresh, never once when the tool starts.
- **Outside a round.** A call made while no run is going (a person typing in the pane, a keepalive touch) reads no
  room. A send there is refused unless it names one, as in a round; it never falls back to the room that
  launched last or to the owner's chat.

## One list in every room

- **The tool shows the same entries in every room and on every road,** since one session serves every room and the
  tools it is shown are the front of that session's cached prefix.
- **The round names no sending entries.** It carries the capability document's sections for what the
  answering road performs, the reply and the fold, and the rest of the block says what that road cannot do. The
  sending entries are shown by the tool alone, and the road a send goes out on judges its verb itself, so no list
  in the block can disagree with what the road does. `POST /sends/can` answers the verbs a room's road performs,
  for a caller that asks.
- **Where a round answers on a road other than the room's own,** a sending entry takes `via` naming the road it is
  to go out on. It is the one place a call names a road.
- **A room on the record performs the same entries** a messenger does where they take a room: `react`, `pin` and
  `sticker` are kept by the record on its own messages, as an edit and a delete the receiver makes are
  (`docs/messages.md`, 「What an agent can send back」), so a call names no other entry for a record room.
- **A sending entry called for a road that cannot carry its verb** answers with that road's own one-sentence
  refusal and sends nothing.

## The verbs beside it

The receiver's command line carries the same sends: `bmo room say`, `bmo talk`, `bmo photo`, `bmo react`,
`bmo pin`, `bmo sticker` and `bmo draw draw` (docs/boundary-api.md, 「The unit command」).
Each asks the receiver the same way, from its own shell's line, so a tool and a command cannot send differently:
in a shell of the supervisor's own working round a command carries what holds no words as that supervisor, and says
words into a room that supervisor answers; for words for another supervisor's room, a person, a job, a script or a
round whose tool call failed it hands the words to the room's supervisor, who says them in its own round.

## The rooms tool

- **`rooms`, under `tools/rooms/`, holds `room_open`, `room_list`, `room_supervisor_add`,
  `room_supervisor_remove`, `room_add`, `answer_watch_open`, `answer_watch_list` and `answer_watch_close`,** every call asking the running receiver as the `bmo` commands doing
  the same ask ask it. The first four open an agent room on the record alone, read the rooms a supervisor
  answers, and name one more supervisor to answer a room or take one off, each leaving the other names as they
  are (`docs/api.md`, 「Supervisors」). No entry writes a room's whole list of supervisors: that is the console's.
- **`answer_watch_open`, `answer_watch_list` and `answer_watch_close` keep the round's agent's answer watches,** its
  wait on one person's answer in one room (`docs/wake.md`, 「Who reaches the session」), over the receiver's watch
  routes (`docs/api.md`, 「Supervisors」). The agent is the call's own, never one it names, and a call standing in no
  agent's round is refused. A watch is opened in the round's room where the call names none; the list reads every
  room's where it names none.
- **`room_add` adds a chat-service room on the owner's word.** Adding a room is the owner's alone by the agent's
  judgment, and the call checks no round. It takes the provider's key and one of `roomId`, `contactId` or
  `contactIds` under `title`; a call naming none answers the rooms and contacts of the acting account's own messenger
  account on the provider, each by its name and with whether the receiver already holds it, so the owner picks, and
  the room is added through that account (`docs/receiver.md`, 「Adding a room」).
- **Beside them stand the room and message nouns,** `room`, `room_member`, `room_answerer`, `avatar`,
  `notice_switch`, `default_answerer` and `message`, each one entry taking a step of the one grammar, `list`,
  `show`, `add`, `set` or `remove` (`docs/verbs.md`). Each step asks the receiver's own routes as the account the
  round's agent acts as, which it reads from the receiver (`GET /acting-account`), never an account the call names;
  a step the agent road cannot judge is refused with who may do it and the next step. They share one schema,
  `verb.json`, and one manual, `verbs.md`.
- **The addition is the receiver's own `POST /rooms`** (`docs/api.md`, 「Rooms」), and its refusals are the
  receiver's own sentences. The room added is answered as every added room is (`docs/receiver.md`, 「Adding a
  room」); `bmo room add` carries the same call for a shell.
