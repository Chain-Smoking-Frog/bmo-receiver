# The receiver's boundary

The receiver's fixed API — every route it serves, in the one common wire format — is `docs/api.md`, and its machine
form is `docs/openapi.json`. This document states the rest of the receiver's boundary: what it is configured with,
the commands its binary answers, every call it makes on another unit, and the statements a sibling's document does
not yet match.

Rooms are the receiver's: the chats it receives through the chat services, their owner, the messages said in them,
the agents that answer in them, each room's rights and windows, the instructions it hands an agent's session
there, and the envelope a send goes out in. What a send is told, whom an agent answers and whether an answer may go
into the room are decided here; the agency carries the send, the gate chooses its reference and reads it on the way
in and out, and the brain keeps what the agents remember.

## Configuration

The receiver reads one configuration file, `settings.toml`. The file `--config` names is read first; with none
named, the file stands in the folder `BMO_RECEIVER_SETTINGS` names, else in the folder above the binary's own, a
release's root, else in the working directory. Each release links its own to the data root's `env/receiver.toml`.
A deployment that finds no such file is refused, and the unit does not start where the data root holds none.
`settings.example.toml` at the repository root is the checked-in example, naming a database and neutral names,
and it loads as it stands.

Beside its own listen address, its token and its database it names, for each unit it calls, that unit's base
address and the token that unit takes. A chat service's base address names the receiver's `/chat` prefix, where
the protocol's receiving-side routes stand.

`[federation]` names the console's public address under `address`, by which the other servers of a federated room
reach this one (`docs/federation.md`); left out or empty, this server joins none, and an address that names no
server is refused at load. `private_peers` lets peers stand at private addresses over plain HTTP, for tests alone.

How permissions are judged is no setting of this file: the platform mode is read once at start from
`env/platform-mode` under the data root it names (`docs/receiver.md`, 「Who may do what」).

The receiver's own key is the file `env/identity/receiver.token` of the data root, made by the `identity` deploy step.
The top-level `keyed` lists the units called under that key as the bearer in place of the token the file gives them,
each by the name it stands under in the file: `agency`, `gate`, `job`, `brain`, `warmer`, `voice` or `roads.<key>`.
A unit that answers 401 or 403 to the key is asked the same request once more under the token the file gives it
(a unit still on a release that knows only that token); its answer to that stands, and a third try is never made. A
unit whose file gives no token is asked once. A key that cannot be read leaves the call with no credential. The one
retry is made in the shared request layer of `receiver-ports` and, for a chat service, in the road's client wrapper,
so every call, an event stream's connect and a one-shot send among them, has it.
Its `relations.toml` is declared to the web unit as the service starts (`docs/receiver.md`, 「Who may call the
receiver」).

The address is one of the two roads the receiver answers. The other is the machine's Unix socket standing beside
that address's port (`bmo-app-transport`, whose document is the base's `docs/transport.md`), and that is the road
a caller within the machine takes; a caller on another machine finds no socket beside the address and is answered
on the address itself. Routes, tokens, answers and refusals are the same on either road, and where the machine
leaves the unit no socket folder to enter, the address is all it answers.

The console relay's own credential stands under `[console]` as `token`: a token apart from the receiver's own,
which the web unit's console holds as the receiver's token in its own settings and no other unit or shell is
given. It reaches every route, and beside a key holding `receiver/words:*` it alone reaches the routes that file a
person's words (`docs/api.md`, 「Auth」); a configuration without it, or naming the receiver's own token there,
refuses those routes to every caller under a token. It stands in the configuration file and never in `env/receiver.env`, the file the send tool and every
shell read the receiver's own token from.

The two tokens are the install's: `receiver.service`, the receiver's own, in `env/receiver.token` under the data
root, and `receiver.console`, the console relay's, in `env/receiver-console.token`. The install writes each as
`sk-bmo-` followed by 64 hexadecimal digits; it never rewrites a token file that stands, and the receiver
compares the whole value, so a token made before in another shape keeps working. `bmo install --rotate receiver.service` (or `receiver.console`) makes one anew: it writes the
file, carries the value into every install-declared settings and line file holding the old one (this
configuration, the web console's `RECEIVER_TOKEN` for the relay's, and the settings of each unit calling the
receiver), and restarts each live repository reading it, the agency and the gate among them, whose settings name
`env/receiver.token`. The rotation also carries the new value into `env/receiver.env`, which `tool-env` writes,
since it stands among the data root's files the install's rotation reaches.

The deployment's names are read from the same file: the owner, his sender, whose private room is found as
anyone's is (`docs/api.md`, 「Private rooms」), no file naming a room as his or as his notices'; `agent`, the registration name of the supervisor
the default answerer setting is seeded with where the store holds none (`docs/api.md`, 「Supervisors」),
whose label and call names (`aliases` on `GET /supervisors`) are the words a room calls it by; the infrastructure room, where one is named; the language the rooms are spoken in, which
a fixed line is rendered in; the brain
root, where the brain's documents stand; the document tree, where the documents that ship with the agents' code
stand; the deploy roots, the folder every unit's deploy root stands in as `bmo-<unit>`, the account's
`.local/share` where it names none; the tool host's control socket, `tool_host_socket`, where it stands apart
from the one 「The tool host」 below finds; the voice engine's base address and token under `voice`, where the
deployment speaks briefings, a configuration without it speaking none; the brain's base address and token under
`brain`, where the deployment names it apart from the brain's own `env/brain.env` under the data root
(`BRAIN_ADDRESS` and `BRAIN_TOKEN`), which stands in where the configuration names none, a deployment with
neither telling no round of a due consolidation and reporting no fold (「The brain」 below); and each chat service's
road name with its base address and token. The configuration sets no limit on a file's size: an
`attachment_bytes` it names is read and ignored, so a file that still names one loads, and so is a `tones`, since
no room carries a tone layer.

### The service and its commands

- **The service runs as the user unit `bmo-receiver.service`,** this repository's `deploy/bmo-receiver.service`,
  which the deployment links from the deploy tree under `~/.local/share/bmo-receiver`. It starts the deploy
  tree's `bin/bmo-receiver` with `serve`, and does not start where the data root holds no configuration.
- **`serve`** runs the migrations, stands the receiver on the configuration, settles the start (the data root's
  folders made, the cache warmer told of the consumer and its one target, the agency told of the three hooks it
  answers), keeps the clocks and answers the routes on the configured address until the process is told to stop.
- **`routes`** prints every route the receiver answers, one method and path to a line, sorted; the table is what
  the router is built from.
- **`deliver-waiting`** runs one pass over the instruction rows a job's end left waiting, with no clock of the
  receiver's.
- **`tool-env`** writes where the receiver's tools find it and ends.
- **`keyed <unit>…`** writes the named units as `keyed` into the configuration, adding to a list that stands only
  the units it lacks, and ends; every deployment runs it with the list the install writes.
- **`quiet`** says whether work stands under way that a restart of the receiver would cut, for the testbed's wait
  before a deployment's flip (`testbed.toml`, `quiet`): it names each piece of work that counts by what it is,
  never by a word of its name, however long it has run. It asks the agency for the runs still open and counts
  every send the receiver carries, the run naming its `round`: each send the receiver makes names one, its
  round's, or one of its own for a send outside any round (a console talk, the warmer's touch), and a restart cuts
  the following of each. A run naming no round is no send of the receiver's: a job's run names its room and no
  round, and the agency answers `jobId` on no run, so a room is no sign of a chat round. The agency
  opens no run for a round a supervisor handed to a double of the agency's double role, so where the store
  `quiet` reads still keeps the table of such slots (`double_slots`), each slot in it counts as a round under
  way: `quiet` runs from the release about to go live against the store the running one keeps, which may still
  carry such rounds; a store without that table holds none. Any
  other run counts not: a job's run, a research run and every run of another unit go on through the receiver's
  restart, and what they send it waits for it as rows of its own. A job counts
  only with `--with-jobs`, for a unit whose restart can cut a worker's tool calls mid-send: then every job the
  agency answers as starting or running counts, however long it has run, each named by its role and its
  repository, with the checkout it runs in beside it. It ends 0 where none counts, 1 where some does, each one
  named on its own line, and 2 where the agency or the store did not answer, so a caller tells work under way
  from a quiet that could not be read.
- **`owner-room --title <words>`** stands up a room for the deployment's own sender once, on the record alone, under that
  title, and prints its number: numbered as a console room is, below every room the receiver has numbered, with
  the record as its one provider, the owner and the default answerer its members and the default answerer's number there one
  of the console's own. Run again, it prints the room it stood up before and stands up nothing. It writes the
  store and never the configuration, and the service's next start keeps the room as the private room of the
  account the web unit links to that sender. It stands in for nothing else.
- **`private-rooms`** prints how every room the store holds would be settled as a private room, one a line: its
  number, `private to <account>`, `sealed` or `shared` (each `kept` where the record keeps it so already and `to be
  kept` where the start would keep it), `unknown` where what would settle it was not read, its title and why
  (`docs/receiver.md`, 「Console rooms and accounts」). It writes nothing, reads a store from before the private
  rooms were kept as keeping none, and asks no other unit unless named: `--ask-agency` reads the agency's
  supervisors, which settle a BMO's own room the store keeps nothing of (left out, those print `unknown`), and
  `--ask-web` reads the web unit's link of the owner's sender (left out, the room `owner-room` stood up prints sealed).
  Run it against a copy of the store with `bmo-receiver --config <file> private-rooms [--ask-agency] [--ask-web]`,
  the configuration naming that copy as its database.
- **`health`** asks the service the configuration names whether it is ready and ends.
- **`nouns`** prints the nouns `bmo` dispatches to this command, one a line (「The unit command」).
- **`import`** moves the old archive's exported rows into this store. It reads one export directory — a manifest
  carrying each source table's exact count and key, and one NDJSON file a table — and writes only this store,
  refusing one that already holds rows of its tables. Two path columns are rewritten on the way: `--stale-root`
  names the prefix the old archive's paths carry, and `--data-root` names the data root those files stand under
  here, whose relative layout the old paths keep. Only that prefix is rewritten, and a relative path is written
  as it stands. The import reads its arguments and never the deployment's configuration, so both roots are
  always given. It runs whole inside one transaction, so a dry run or a failed run leaves the store as it stood;
  `--dry-run` reads, checks and counts everything and writes nothing.
- **The consumer's name** the receiver registers with the cache warmer is `receiver`, unless the configuration
  names another.

### The unit command

`bmo-receiver` is the unit command bmo-cli finds (bmo-cli's `docs/api.md`, 「The unit command」). Asked `nouns`,
it declares twenty-two, each marked `home` after a tab, since the receiver, its store and the rooms it answers are
the operations machine's:

| Noun | Words | What it asks |
|---|---|---|
| `room say` | `[--chat <id>] [--by <who>] [--reply] [--reply-to <id>] [--text <words>]` | `POST /sends`, the act `say`; the words come from standard input where `--text` names none, and the room is the chat the configuration's owner number names where `--chat` names none; `--reply-to` names the message the line replies to; `--by` names the chat that set it off, the round's own room where none is named; `--reply` asks that room's answer back; it answers at once with the line saying to whom the words were handed and the order's number, or the refusal, and where the receiver has not answered within a minute it ends with an error saying so (`docs/chat-mcp.md`, 「How a call runs」) |
| `room registration` | `--room <id> --by <account>` | `GET /rooms/{roomId}/registration`, printing whether the room was added, the providers and whether the list was chosen, whether the room is read-only and by which chat services, and the answerers |
| `room add` | `--provider <key> [--room-id <id> \| --contact-id <id> \| --contact-ids <id,…>] [--title <words>]` | `POST /rooms`, carrying `provider` and the one of `roomId`, `contactId` or `contactIds` named, with `title` where one is; a call naming none prints the provider's rooms and contacts by name, each with whether the receiver holds it, through `GET /providers`, `GET /providers/{key}/rooms` and `GET /providers/{key}/contacts`; the room's refusals are the receiver's own |
| `room fill-files` | `--room <id> [--rows <n>] [--dry-run]` | `POST /rooms/{roomId}/file-fills` (`docs/room-files.md`, 「Files filled in later」): one line for each row the pass reached, its number, what the road answered and the kinds and bytes kept, and a last line counting the rows filled and the bytes; `--dry-run` prints the rows it would ask and asks nothing |
| `room mend-lines` | `--room <id> [--dry-run] [--fetch-files]` | `POST /rooms/{roomId}/line-mends` (`docs/messages.md`, 「The archive」): one line for each misfiled row the pass reached, its number, the agent taken off it and the person's name it takes, with what the road answered and the kinds and bytes where `--fetch-files` asked the files a mended row never kept, one line for each of the room's rows that held neither words nor file `--fetch-files` asked again, and one line for each of the room's voice notes it heard again, what it heard or why it could not; a last line counts the rows mended, the names written, the files fetched and the notes heard; `--dry-run` prints the list and writes nothing |
| `talk` | the words of `room say`, and `[--voice <name>] [--spoken <words>]` | `POST /sends`, the act `say` where no voice is named, and the act `talk` where `--voice` names a trained voice, carrying the voice, the words and the `--spoken` words where given (taken only with `--voice`); either is handed or refused as `room say` is, and nothing is synthesised |
| `photo` | `[--chat <id>] --url <url> [--url <url> …] [--label <word> …] [--caption <words>]` | `POST /sends`, the act `photo`; the nth label is drawn into the nth picture; a caption is words, refused in the shell's own round for that round's room and handed elsewhere |
| `react` | `--chat <id> --message <id> --emoji <emoji>` | `POST /sends`, the act `react`; `none` clears the agent's own |
| `pin` | `--chat <id> --message <id> [--unpin]` | `POST /sends`, the act `pin` |
| `sticker` | `--chat <id> --emoji <emoji>`, or `--list` | `POST /sends`, the act `sticker`; `--list` prints the road's own sentence about its set |
| `draw` | `draw --chat <id> --spec '<json>'`, or `verify <id>`, or `verify --seed <hex> --draw <id> --spec '<json>' [--commitment <hex>] [--result <words>]` | `draw` asks `POST /sends`, the act `random_draw`; `verify` reads the store by number, or checks the published claim without one |
| `handoff` | `handoff <agent> --reason <words>` | `POST /handovers/{agentName}`: the agent's one session hands over once the agent is quiet, writing its handoff note and a fresh session opening on it; prints one line that the handover is asked and happens at the next round; a refusal is the route's own sentence |
| `room list`, `room show`, `room set`, `room remove` | `room list`; `room show <room>`; `room set <room> --set title=<words> --set archived=true\|false --set pinned=true\|false`; `room remove <room> [--confirm]` | the room noun of the agent verbs (`docs/verbs.md`): the rooms the shell's account reads through `GET /rooms` and `GET /accounts/{account}/rooms`, one room through `GET /rooms/{roomId}`, its archive and its providers, its title, lock and pinned place through their routes, and its removal through `DELETE /rooms/{roomId}`, previewed unless `--confirm` |
| `room member` | `room member list\|show\|add\|set\|remove <room> [<account> …] [--add rights=let-in\|take-out] [--remove rights=…]` | the room member noun: `GET /rooms/{roomId}/accounts`, the grants routes, and the membership routes once `GET /rooms/{roomId}/accounts/{account}/entry` lets the account |
| `room answerer` | `room answerer list <room>`, or `set <room> <supervisor> --set on=true\|false` | `GET /rooms/{roomId}/answerers` and `PUT /rooms/{roomId}/supervisors/{supervisorName}/answering` |
| `avatar` | `avatar set <kind>/<subject> --set path=<file>`, or `remove <kind>/<subject>` | `PUT` and `DELETE /avatars/{kind}/{subject}` |
| `notice-switch` | `notice-switch list`, or `set restart\|rest --set on=true\|false` | `GET /notice-switches` and `PUT /notice-switches/{kind}` |
| `default-answerer` | `default-answerer show` | `GET /default-answerer` |
| `message` | `message list <room> [--filter q=<words>] [--filter before=<id>] [--filter limit=<n>] [--filter pinned=true]`, `show <room> <message>`, `remove <room> <message>` | `GET /rooms/{roomId}/messages`, `GET /rooms/{roomId}/pins`, `GET /rooms/{roomId}/messages/{messageId}` and `DELETE /rooms/{roomId}/messages/{messageId}` |

- **The room and message nouns act as an account** (`docs/verbs.md`, 「Who may act」): the shell's agent's, read
  through `GET /acting-account`; a shell standing in no agent's round acts as no account and is refused `no-agent`. Each
  asks the receiver's own routes naming that account, judges first what the console judges, and refuses a step the
  agent road cannot judge with who may do it and the next step; they print the answer as JSON.
- **`handoff` puts no words into a room.** It asks for the agent's handover (`docs/api.md`, 「Handovers」), answered
  at once and running no send, so an agent may run it on itself inside its own round; it changes nothing of a
  room's conversation, its logs or its runs. The agent's next round asks the old session for its handoff note,
  ends it, and opens the new session on the note (`docs/unified-bmo.md`, 「Replacing the session」); the
  replacement keeps its one `session-handed-over` line in the record of the room behind whose round it was made,
  else the agent's own room or its owner account's private room, naming no person, since the command names no room and no asker (「The room's
  line」 there).
- **A send is asked as the shell's round:** the room, the agent whose round the process works in, the chat that set
  it off (the round's own room where `--by` names none), whether a job asks and the noun it came through are read
  from the environment and the words, and the running receiver carries it on its own lines.
- **A noun's words go out only from the supervisor's own round.** Run in a shell of the supervisor's working round,
  a noun carries what holds no words as that supervisor, and says words into the room that round works in or any
  other room that supervisor answers; words for another supervisor's room, and anything run anywhere else (the operator's
  shell, a job, a worker, a script, a round whose tool call failed over to the shell), are handed to the room's
  supervisor, whose session there takes them up in its own round, and nothing is sent (`docs/messages.md`,
  「Words handed to the room's supervisor」). It
  prints the line the receiver answered with, naming the agent it was handed to, and ends 0. The address and token
  come from the process's environment, else from the data root's `env/receiver.env` (「Its tools」).
- **`room add` is the owner's own, wherever it runs.** Adding a room is the owner's alone by the agent's judgment,
  and the command checks no round. A call naming no room, contact or contacts prints the provider's rooms and
  contacts instead, each by name, and writes nothing.
- **A spoken `talk` is handed as its words.** The voice, the written words and the spoken words go to the room's
  supervisor as they were given, and nothing is synthesised; the supervisor's round says them as words in its
  message.
- **`--via <road>`** is taken after the noun's words as bmo-cli hands it on, and names the road a send goes out
  on where that road answers in the room.
- **Every noun ends 0** where it did what it was asked, 1 where it refused, and 2 where its words or the
  configuration could not be read. The lines it said of what it did go to standard output; a refusal goes to
  standard error.

### Its tools

- **The receiver's tools are `send` (`docs/chat-mcp.md`), `rooms` (`docs/chat-mcp.md`, 「The rooms tool」) and
  `wait` (`docs/reminders.md`),** each a folder under `tools/` with its `tool.toml`, its schemas and its
  executable, which a release's `bin/` holds.
- **Every deployment places and registers all three,** before the release goes live: each tool's executable,
  manifest, schemas and manuals are copied into the release's own placed folder for it, and that folder is put
  with the tool host's `bmo-pocket put --service receiver --placed`, allowing the capabilities its entries and
  their bundles ask for. So the tool host serves the entries of the release that is live, and an entry a release
  no longer holds is gone from the catalogue with it.
- **The send tool finds the receiver** as `docs/chat-mcp.md`, 「How a call runs」, states, and the rooms tool asks
  it the same way; the wait tool calls no unit.

## Calls the receiver makes

Each call goes to the serving unit's configured base address, carrying as a bearer the receiver's key where
`keyed` lists the unit, and once more that unit's token where the key is refused, else that unit's token
(「Configuration」), by the method, path and body the serving unit's own boundary document gives it. Every unit the receiver calls takes a
token, the cache warmer included, and the receiver is configured with each. Each unit is a port of the crate
`receiver-ports`: a trait the receiver's code is written against and the HTTP client that answers it. A call is
offered again where the connection was refused, every two seconds until the unit listens, since a refusal is the
unit down or coming up. A read or another call that changes nothing by being made twice (`GET`, `PUT`, `DELETE`)
is offered again the same way where its connection was cut before an answer came, as a unit stopping cuts it; a
call that may have started work at a listener (`POST`, `PATCH`) is never offered again by the port, and the part
that made it decides: a round's send is re-attached to (`docs/bmo-window.md`, 「Quiet instruction」). No request timeout cuts a call
short: it ends with its answer, a broken connection, or the peer gone, which the connection's TCP keep-alive
tells.

Each call takes the road the base's transport gives it (`docs/transport.md` of bmo-app-sdk): the unit's socket
where one answers beside the port of its configured address on this machine, the address itself everywhere else,
the unit on another machine included. The request carries the same URL, method, headers and body down either road,
so the unit called is told nothing of the road it came by. The tool host is called on its own control socket,
named by the configuration, as it was before this road existed.

### The agency

Its `docs/api.md`. The agency supplies, carries and controls; the receiver composes every send and decides every
room's matter.

| Call | Route | Sends | Answers |
|---|---|---|---|
| the supervisors | `GET /supervisors` | | `items`, every supervisor with its row's fields — its `label`, `aliases`, `sessionScope`, `promptShape`, `repository`, `voice`, `ownerAccount`, the account it belongs to, and the `provider`, `model` and `effort` its road goes out on — and `more`; every supervisor listed stands, and is read as awake; kept for a short span (`docs/receiver.md`, 「What is kept for a moment」) |
| a supervisor | `GET /supervisors/{supervisorName}` | | the supervisor's row as the list answers it, of which the receiver reads `seeded`, whether the deployment seeds it; 404 where no supervisor has the name, read as none. Asked afresh, never kept, before a supervisor is taken out (`docs/api.md`, 「Supervisors」) |
| a supervisor's settings | `GET /supervisors/{supervisorName}/settings` | | the supervisor's settings page, of which the receiver reads `settings.brainOn` and `settings.referenceOn`, whether its brain and its reference are on, either off carrying no brain into its rounds; a field it does not answer, a 404 or an agency that does not answer reads as on. Asked afresh, never kept, as a round composes its send (`docs/instruction.md`, 「A supervisor whose brain or reference is off」). |
| a supervisor's reset point | `GET /supervisors/{supervisorName}/reset-point` | | `supervisor` and `resetPoint`, the moment in epoch milliseconds its last reset cut its rounds off at, or null where it was never reset; 404 where no supervisor has the name, read as none. Asked afresh, never kept, by every send for its agent's reset point (`docs/wake.md`, 「An agent's reset」) |
| a supervisor's typed line | `GET /supervisors/{supervisorName}/typed-line` | | `line`, null or the line a person typed into the supervisor's program that the program is on now: `startedAt` and `typedBy`, the account that alone reaches the pane, null where no one account does; 404 or an agency that does not answer reads as none. Asked afresh, never kept, by the acting-account route (`docs/api.md`, 「Supervisors」) |
| the roles | `GET /roles` | | `roles`, each its `name`, `label`, `description` and `bundles` (each its `name`), which the owner's roster and a role's send read |
| the repositories | `GET /repositories` | | `items`, each its `name` and `label`, which a supervisor added on the console is checked against |
| an account's own folders | `GET /person-ground/{ownerAccount}` | | `account` and `folders`: the folders of that account's own ground the agency keeps, the home its isolation node runs as and the work folder of every agent whose owner account it is. Asked afresh, never kept, when the acting-account route answers what a caller may open (`docs/api.md`, 「Supervisors」) |
| a supervisor's road | `GET /supervisors/{supervisorName}/road` | | `supervisor`, `provider`, `model`, `effort`, `thinking`, `answers` and `reason`, of which the receiver reads `answers`, whether a send would go out on the supervisor's one road now; asked afresh, never kept, by a round the rest's gate closed, which it takes where `answers` is true. 404 where no supervisor has the name, read as not answering |
| a live answer | `POST /supervisors/{supervisorName}/live-answers` | `talk` and `recent`, each a list of `own` and `text`, and `said` | server-sent events `words`, `handed`, `misheard` (`heard`, `meant`), then `ended` or `failed` with its `code`; a refusal's code is told to the caller of the turn |
| the rest | `GET /rest` | | `resting`, `until`, `kind` |
| a rest passed | `PATCH /rest` | `clearPassed` | `kind` |
| start a session | `POST /sessions` | `agentName`, `scope`, `agent`, `room` or `own-room`, and `roomId` for a room's and for a room keeping a program of its own (`docs/unified-bmo.md`, 「A room with a program of its own」) | the session's `id`, `agentName`, `scope`, `roomId`; the id of an `own-room` session is `<supervisor>@own-<room>` |
| a round's send | `POST /sessions/{sessionId}/messages` | `prompt`, the context: `room` (the room's `chatId` alone), `via`, the road the send answers on where not the room's own, `answers`, the messages the send answers, `began`, when the send took its words, `round`, the name of the round the send belongs to, or one of its own for a send outside any round, `files`, the stored files of the room the prompt names (`docs/room-files.md`, 「Message files」), `key`, the carrying's own key, the round's name and the send's place in it, under which a repeat attaches to the send standing, and `handoff`, true on a send of the session's handover, the situation notes written ahead of it and the closing send, left out otherwise; no base persona, which the agency takes from the agent's brain | `SendEnd`: `delivery`, `run`, `outcome`, `ending`, `answer`, `answers` (`text` and `opened`, `handed` or `program`), `reason` and `engineError`, answered once the send ends, a cut connection being no end of the send (`docs/bmo-window.md`, 「Quiet instruction」); 409 `session-busy` where the session already carries a send, which the receiver waits out on the events and asks again |
| read a session | `GET /sessions/{sessionId}` | | `id`, `agentName`, `scope`, `provider`, `model`, `place`, `generation`, `context` (what the session carries: `carried` against its `window`, which the fold is judged from, and the send's token counts), `foldRatio`, `foldsItself`, whether the session's program carries its own fold, in which case the receiver folds it never (`docs/wake.md`), `supervisor` or `role`, the row the session runs for, the other null, and `prefixChangeReason` where it names why the session's prefix changed, which tells the receiver whether the session's head moved, and `handoffLost`, true where the agency opened the session or its generation without the handoff it was owed, which opens its first send on the transcript, `handoffSkipped`, true where it left that handoff unasked on purpose, so nothing is told as lost, and `replacementOwed`, why the agency owes a replacement it makes itself (`docs/unified-bmo.md`, 「Replacing the session」) |
| push words | `POST /sessions/{sessionId}/words` | `words`, `files`, the stored files the pushed words name in each room they came from, and `answers`, the numbers of the room messages the pushed words carry, left out where they carry none | `said` |
| interrupt a run | `POST /sessions/{sessionId}/interrupt` | nothing | `run`, `sessionId`, `state`, `waiting`, `outcome`, `ending` |
| fold a session | `POST /sessions/{sessionId}/folds` | | `sessionId`, `at` |
| end a session | `DELETE /sessions/{sessionId}` | | nothing |
| give back what a stopped receiver held | `DELETE /slot-requests?owner=` | `owner`, a slot's own key as the store's `double_slots` kept it | what was given back: the request, its reservation and the role session bound to it, whose running send the agency cuts; asked once, as the receiver starts, for each key that table held before the migration that drops it (`docs/receiver.md`) |
| list sessions | `GET /sessions` | | `items`, each a session's `id`, `agentName`, `scope` — `agent`, `room`, `own-room`, `role` or `conversation` — and `roomId` |
| forget a room | `DELETE /room-holdings/{roomId}?dryRun=` | | `gone`, `stayed` for a dry run, nothing otherwise |
| register a hook | `PUT /hooks/{point}` | `url`, the receiver's own `POST /hooks/{point}` at the address it listens on; `token`, the receiver's | the registration |
| a supervisor registered | `POST /supervisors` | `name`, `label`, `repository` where the console names one, and its road as the console hands it: `provider` and `model`, with `effort`, `thinking` and `answerTokens` where the console names them, and `ownerAccount` where it names the account the supervisor belongs to | 201, `supervisor` and `brain`. A field the agency refuses names itself under `field`, a road it refuses as `provider`; a name it holds already is 409 `name-taken` |
| a supervisor's registration ended | `DELETE /supervisors/{supervisorName}?rooms=&forgetBrain=&force=` | `rooms`, the room numbers that name it, joined by commas | 204; 409 `seeded` and `running`. A seeded supervisor, and the one the default answerer setting names, is never asked to be taken out: the receiver reads `seeded` off the supervisor first and refuses the console itself |
| a supervisor started afresh | `POST /supervisors/{supervisorName}/resets` | `conversation`, `person`, `dryRun`, `by`, and `alone` and `shared`, the rooms that name it alone and beside another | the reset's counts as the agency answers them, handed to the console as they came |
| a run's log | `GET /log-lines?run=&after=` | | `items` |
| the block a session's answer is writing | `GET /sessions/{sessionId}/streaming` | | `index`, `kind`, `bytes`; 204 where none is open |
| a session's loads | `GET /session-loads/{sessionId}` | | `sessionId`, `documents`, each `path` and `version` |
| a session's loads kept | `PUT /session-loads/{sessionId}` | `documents`, every load the session now holds | `sessionId`, `documents` |
| a session's loads forgotten | `DELETE /session-loads/{sessionId}` | | nothing |
| a run | `GET /runs/{id}` | | the run's row, its `startedAt` in epoch milliseconds |
| the runs under way | `GET /runs?live=true&limit=500` | | `items`, the runs still open, newest first, each its `id`, `name`, `startedAt` and `round`, which `quiet` reads |
| the jobs under way | `GET /jobs?running=true&limit=500` | | `items`, the jobs starting or running, newest first, each its `id`, `roleName`, the role it runs as, `repositoryName`, the repository it runs in, or null for a checkout no repository holds any longer, `workerName`, the checkout of it the job runs in, `itemId` and `startedAt`, which `quiet --with-jobs` reads |
| a round's runs | `GET /runs?round=` | | `items`, the runs the round's sends opened, each its `id`, newest first; the round's last run is the one with the highest id, whatever the order |
| an answer attached to its run | `PATCH /runs/{runId}` | `messageId` alone | the run |
| the events | `GET /events?kinds=` | | a stream of the kinds named, each event its number (`id`), `kind`, the moment it was published (`at`) and its `data` |
| the events kept | `GET /events?after=&limit=1000` with `Accept: application/json` | | `items`, the events the agency still keeps after that number, each as the stream carries it, oldest first, and `more` |
| a session's output | `GET /sessions/{sessionId}/output` | | `run`, `running`, `text` and `waiting`, what the session's current or last run has written so far and what it waits for, its `for` the reason code the round's picture carries as `waitingOn` (`docs/api.md`, `run-progress`), or null while nothing holds it; `unknown-session` where the agency holds no session of the id. Asked on every re-attachment and on every look at a working send that no words went to, where its running state is what the round learns; a send answered whose run was never named makes the round re-attach at its next look instead |

The events read, each by the part of the receiver its effect belongs to, on one stream that names every kind read
and is opened again when it drops: `session.changed`, `system-prompt-changed`, `supervisor-reset.created`,
`document-move.created`, `rest.changed`, `worker.changed`, `overtime-request.created`,
`overtime-request.changed`, `road.changed` and `session.deleted`. Each time it opens
the receiver reads the events kept since the last one it heard and hands those it has not (`docs/wake.md`, 「What
the agency's events wake」); a round whose own stream was cut before its send ended opens its own again, reads the
events kept since the last one heard before its send went out and reads the session's output (`docs/bmo-window.md`, 「Quiet
instruction」). The
agency's numbers only rise, across its restarts too, and it keeps its newest events in its store; a page asked
after a number it no longer keeps answers `missed`, and the receiver then hands every event it keeps as new.

Of the events whose shape the receiver reads:

- **`session.changed`** names `session`, `run` and `at`, beside `waiting`, what the run waits for while the agency holds its program back, its `for` the reason code the round's
  picture carries as `waitingOn` (`docs/api.md`, `run-progress`), or left out as the wait clears, and `end` where the run ended: the send's `SendEnd`, with `run`, `outcome`, `ending`, `answer`, `answers`, `reason`, `engineError` and
  `delivery`, `taken` or `blocked`, which the receiver reads as the send's `delivered` and `blocked`. `answers` is
  each run's answer of the program the round spanned, `text` and `opened` (`handed` or `program`), which the
  round's answer is built from; an end that carries
  none is read by its `answer` alone. **`system-prompt-changed`** names `session` and `run`, the generation the agency opened under the session.
- **`session.changed`** with no `end` is published as a send begins and as the run's wait begins, changes or clears, and the round's own stream reads it for its run alone.

- **`road.changed`** names its row as `supervisor` or `role`, the other null, beside its `fact` and what the fact
  carries.
- **`worker.changed`** names `repository`, the repository the job's run ran in, or null for a checkout no
  repository holds any longer, `worker`, the checkout of it the run ran in, and `role`, the role it ran as,
  beside the models and the job.
- **`supervisor-reset.created`** names `agent` and either `point`, the moment the reset cut the agent off, which the
  receiver keeps as the agent's reset point (`docs/store.md`, 「The settings」), or the ranges the reset took. The
  point it names is the live signal; the agency's reset-point read is the point itself, read again by every ask
  it judges, so a cut-off the receiver never heard still counts.

A send of a round names the round in its body, and the agency opens the send's run in its ledger under that name.
Once a line the round said is filed in the room, the receiver asks for the round's runs and attaches the line, as
the room keeps it (under the number its road gave it, the record's own where the road gave none), to the newest
of them, so the message reads back the run that wrote it. A round that opened no run is attached to nothing, and
one whose runs cannot be read or whose attach is refused says so in the journal.

A session's loads are the documents it was handed in full, each the `path` and the `version` it read. A keep
replaces the whole list, so the receiver writes the session's loads it reads back with the send's new ones laid
over them by path.

### The brain

Its `docs/boundary-api.md`, in camelCase and behind its token, at the `brain` the configuration names or the
address its `env/brain.env` gives. The receiver reaches it for the two moments the brain's consolidation answers
to (the brain's `docs/design.md`, 「Consolidation」), to tell it which senders are one person's (`docs/receiver.md`,
「One person's senders in the brain」) and to link a person to the voice they claimed (`docs/messages.md`, 「Claiming
a voice」), and for nothing else the agent reads or writes: what the agent remembers
it writes with its own brain tool, and the rest a send is handed of the brain is the gate's choice (「The gate」
below).

| Call | Route | Sends | Answers |
|---|---|---|---|
| the agent's brain | `GET /brains?agentKey=&limit=2` | the round's agent | `items`, of which the receiver reads `id`: the one brain registered for the agent; none, or more than one, is read as no brain, and the calls below are not made |
| whether a consolidation is due | `GET /brains/{brainId}/consolidation` | | `unconsolidatedImportance`, `consolidationDue`, `threshold` and `unconsolidatedCount`, of which the receiver reads `consolidationDue`; a reading with no effect on the brain |
| a fold reported | `POST /brains/{brainId}/folds` | `sessionKey`, the agency's id of the session folded | `clearedCount` |
| a person's subject | `GET /brains/{brainId}/subjects?type=person&key=&limit=1` | the person's sender number | `items`, of which the receiver reads `id` and `name`: none where the brain holds nothing of them, and a name where one of their records is a `name` memory |
| whether the brain holds records of a person | `GET /brains/{brainId}/memories?subjectId=&status=active&limit=1` | the person's subject | `items`: none where no live record is about them |
| whom memories are about | `GET /brains/{brainId}/memories?ids=&limit=` | the memories a session loaded, at most 200 | `items`, of which the receiver reads each one's `subjects`, `type` and `key`: the people of type `person` |
| a claimed voice linked, and the name of a person first heard by it | `POST /brains/{brainId}/memories` | `type` (`fact` for the link, `name` for the name), `text`, `actorName` (the agent), `key` (`voiceprint:<print key>` or `voiceprint-name:<print key>`), `subjects`: the person's sender number | 201; 409 where a live memory holds the key, which is left as it is |
| the link of a voice ended | `GET /brains/{brainId}/memories?key=&status=active&record=false`, then `PATCH /brains/{brainId}/memories/{memoryId}` | the link's key; `status` `invalidated`, `actorName` | `items`, of which the receiver reads each `id` |
| one person's keys | `POST /person-joins` | `keys`: the sender numbers of one person, two to 50, the standing one first | `joined`, the rows changed: `subjects`, `subjectLinks`, `keys` |

- **The agent's brain is kept for the process,** by the agent's name, once a lookup has found it: the next
  call for the agent uses the kept id and asks no lookup. A call on a kept id that the brain answers 404 lets
  the id go, so the next call for the agent looks it up again; a lookup that finds no brain keeps nothing.
- **Due:** the agent's own brain says whether a consolidation is due; no send of the receiver carries it.
- **The fold:** once the agency answers a fold the receiver asked of a session (`docs/wake.md`, 「The room's queue
  and the round」), the receiver reports it for the session's agent, so the marks the brain keeps of what it
  handed that session clear. The receiver reports the same fold when it releases a generation the agency opened
  under a session (`docs/unified-bmo.md`, 「Replacing the session」): the marks of the generation that ended clear
  with it. A report that fails is said in the journal and changes nothing of the fold.
- **The fold's key is the agency's id of the session.** A session's sends run under names of their own: the
  agency names each send of a chat session's run `chat:<room>:<moment>`, new with every send, and hands it to
  the send's tools as `BMO_RUN_NAME`, which the brain's tool reports its own `brain_fold` under. No run's name
  outlives its send, so none names the session a fold ends; the session's id is the one key that stays the same
  across its sends.
- **Offered once.** A call on the brain is never offered again, a refused connection included: neither the due
  line nor a fold's report is worth holding a send or a fold for.

What the brain reads of the receiver it reads over this service's own routes (`docs/api.md`), and its documents
stand under the brain root a document reload reads.

### bmo-job

Its `docs/api.md`, snake_case. The receiver reads a room's holdings and the items a round filed, reads and answers
the questions of a job the owner answers in his chat, and tells the queue it moved.

### A declared holder

A unit that declares itself a holder of rows naming a room (`PUT /room-holders/{holderName}`, `docs/api.md`)
names the address it is reached at, and a room's removal asks it `GET <address>/rooms/{chat}/holdings`. The call
carries what a call on the unit the configuration names at the same origin (scheme, host and port) as that
address carries, the first in the configuration's order where several do: the agency, the gate, bmo-job, the web unit,
the cache warmer, the voice engine, the brain, then each chat service. A holder at an origin the configuration
names no unit at is called with no token. The answer is `holdings`, each holding the room has at least one of
as `code` and `count`; the codes are the holder's own, and the receiver shows them as they come.

### A room given another number

Every unit this configuration names that holds rows of rooms, the brain first, since the gate asks it what a room is
and keeps the answer, then the agency, the gate, bmo-job and the web unit, is told of a room given another number
(`docs/receiver.md`) as `POST /room-moves`: `fromRoomId`, `toRoomId` and `messages`, each `from` and `to`, the messages
whose number changed. The unit makes its rows of the old room the new one's in one write, a person's number staying
the person's, and answers `moved`, how many rows of each of its tables; a call made again changes nothing. A call that
was refused, or that nothing answered, is made again by the receiver's own clock, a minute on, until the unit takes
it: a unit may refuse while it is at work in the room.

The units told of none, the voice engine, the archive, the research, the projects and the work unit, hold a room's
number only where it was named to them. Their stores are read, never written, before a room moves, which is the one
read the receiver makes of another unit's store (`docs/receiver.md`, 「A room given another number」).

### The gate

Its `docs/api.md` and `docs/boundary-api.md`, in the common format: camelCase keys and epoch milliseconds. The
receiver hands it the round's envelope and the words on their way in and out, every body in the gate's own shape:

| Call | Route | Sends | Answers |
|---|---|---|---|
| a round's reference | `POST /reference/selected` | `roomId`, `messageId?`, `lines`, `speakerIds`, `situation?` (`agentName`, `roomKind`, `events` each `kind` and `itemId?`, `nowAt`), `holds?`, `round?`, `peopleSpoke`, `answered?`, `records`, and `audience`, the room's for the round's agent (`docs/receiver.md`, 「Whether someone outside the company sits in a room」) | `entries`, each `path`, `text`, `source` and `holds?`: what attaches with no pick, which the gate hands the brain to count; the receiver puts each in the send whole, as the round's core. A selection that fails costs a round carrying no events its reference alone; one whose envelope carried events fails the round, so the rows that brought them are given back rather than settled unread (`docs/bmo-window.md`, 「Quiet instruction」) |
| a room's index | `GET /reference/index?room=&session=&agent=&audience=` | | `groups`, each `group` (`system-documents`, `situation-rules`, `knowledge`, `people`, `room-memories`, `organisation`), `unread`, the entries the session's loads do not hold, `hint` or null, and `entries`, each `slug`, `holds`, `path` and `memoryId?`; the receiver reads `group`, `unread` and `hint` into the index the room's block carries when the session opens, and an entry's `slug`, `holds`, `path` and `memoryId` into a round's reads (`docs/instruction.md`, 「The round log」) |
| a judgement | `POST /judgements` | `roomId`, `messageId?`, `gateName`, `verdict`, `detail?`, `ms?`, `round?` | 201, the judgement as written |
| a round's judgements attached | `POST /judgements/attached` | `roomId`, `messageId`, `since` in epoch milliseconds | 204 |

A round's verdicts stand under the answer that ends it. Once the answer is sent the receiver asks the attach with
`since` the moment the round began, before it took the room's words and asked for their reference, and with
`messageId` the answer as the room keeps it: on the record its number there, and on a chat service the copy the
record keeps beside that service's own send. The verdict of the send itself is written under the same message.
| a new supervisor's options copied from the default answerer's | `POST /options/copied` | `agentName`, `fromAgentName` | 204 |

### The deployments

The receiver calls no unit to learn what was deployed: it reads each unit's deployment record, `deployed.json`
under the unit's deploy root (the testbed's `docs/deploy.md`, 「Deployment record」), for the deployment briefing
(`docs/wake.md`, 「Quiet instructions」). A unit is named by its deploy root's folder past `bmo-`. Of a record it
reads `at`, the moment it went live, as an RFC 3339 time or epoch milliseconds; the deploy message, `message`
where the record carries one, else `summary`, else `subject`; the commit, its first twelve characters; and the
version, `version`, the set's version the deployment was built as, else that commit where a record names none.
A folder with no record, or a record with no time that reads, is no deployment.

### The tool host

bmo-pocket's `docs/api.md`, 「The control socket」. The receiver reaches it over HTTP on its control socket — the
path the configuration's `tool_host_socket` names, else `BMO_MCP_HOST_SOCKET`, else `bmo/mcp-host.sock` under the
user's runtime directory — under the receiver's own key, and once more under the issuer token the host keeps in
`tool-host/issuer-token` under the data root, read again at every connection, where the host refuses the key or
none stands. Where no socket can be named, nothing is heard of it.

| What | Route | Read |
|---|---|---|
| the catalogue's changes | `GET /events?kinds=tool.placed,tool.removed`, resumed with `after` | each event's `id`, `kind` and `data`: `tool`, `namespaces`, `entries` (`tool`, `reachedBy`, `summary`) and `replaced` |
| the tool sessions standing | `GET /tool-sessions`, paged by `after` | each session's `holderName` and `namespaces` |

- **The stream is heard for as long as the service runs.** It is resumed after the last event read; one answered
  `410 gone` is opened again with no cursor, since the host keeps no event of an earlier run; one that drops, or
  hears neither a frame nor the host's ping for a minute, is opened again after the policy's wait
  (`policy/tool-host.toml`). What the host published while nothing listened is heard by nobody, as the host's own
  document says.
- **A voice note is heard through the listening tool.** The receiver issues a tool session for itself under its
  own key, or under the issuer token where the host refuses the key (`POST /tool-sessions`; the `ear` namespace,
  the `room.tools` capability, `BMO_DATA_DIR`) and calls `ear/listen` with the saved recording's path
  (`POST /tool-calls`), keeping the session for the next call. The session names the namespace of the tool its
  call names, since the host gives a session only the entries of the namespaces its record names and answers a
  call outside them `not-found` (bmo-pocket's `docs/api.md`, 「Tool sessions」, 「Tool calls」). The
  answer's `structuredContent` carries `transcript`, `language` and `duration`; a tool failure is kept as the
  message's failed hearing, never as silence.

- **Whose tools an event changes** is read off the tool sessions standing when it is heard: a supervisor of the
  agency's (`GET /supervisors`) is told of an event whose namespaces meet those of a
  session the host holds for it (`docs/wake.md`, 「Quiet instructions」). An agent with no session standing is told
  nothing; its next session's record shows it the host's tools as they are.

### The web unit

Its `docs/boundary.md` and `docs/openapi.json`, in the common format: the account model, a sender's user, a user
and its senders, whether the entry check lets one user let another into a room or take them out
(`POST /checks/entry` with `room`, `actor`, `user` and `act`, read for `allowed`, relayed by
`GET /rooms/{roomId}/accounts/{account}/entry`), a fixed line's
words, the machine a user's account is bound to,
whether it is attached and whether the account has left (`GET /users/{user}/node`, answering `agent`, `attached` and
`left`), the company a user stands in (`GET
/users/{user}/unit`, read for the `id` of its `company`, 404 a user placed in no unit, `docs/receiver.md`,
「Whether someone outside the company sits in a room」), an organisation unit's name and its people
(`GET /units/{unit}`, read for its `name`, its `members` and the `user` of each of its `concurrent` posts, each
user an account's key as decimal text, its `members` still holding an account that has left, so letting a unit in
reads each person's `GET /users/{user}/node` for its `left`), and the rooms the console has open:
`GET /watching` answers `rooms` and the moment the console last reported, which the restart's backlog reads before
it serves an open room. The port reads the model as `inForce`. The delegation chain's setting `chat.services` is resolved for the account a
supervisor's registration names through bmo-chat's `bmo-chain` client, at the same address and token
(`GET /chain/kinds/chat.services/resolve?person=`, read for its `value`, a list of chat service keys, where its
`layers` hold a link's word; with none the `value` is the setting's declared default and narrows nothing, as 404
`no-such-kind` and a person the chain does not hold do), as `docs/wake.md`, 「Who reaches the session」
says. The setting `chat.<service>.account`, a person's messenger account on one chat service, is
resolved the same way for the person a call acts for (`GET /chain/kinds/chat.<service>.account/resolve?person=`,
read for its `value`, `mode` with `handle` or `node`, where its `layers` hold a link's word; with none, 404
`no-such-kind` or a person the chain does not hold, they set none), as `docs/receiver.md`, 「A person's messenger
account」 says. The sender a chat service answers that account attaches as is linked to the person with
`PUT /users/{user}/senders/{sender}` and no body, its `Owner-Key` that user itself, since a sender links only to
its own account: 204 where the link stands, 409 `sender-linked` where another user holds the
sender, which links nothing. The people who could set a messenger account are read with `GET /users` under the
receiver's service credential, with no `Owner-Key` or `Owner-Role`, read for
each of its `users`' `user`, an account's key as decimal text, to tell each chat service whose accounts it is to
read (`docs/receiver.md`, 「A person's messenger account」).

Its relation store, the one place the receiver learns who may do what (`docs/receiver.md`, 「Who may do what」),
each call under the receiver's token with its key in `Caller-Key`: `POST /relations/check` with `subject`, `relation` and `object`, read for
`allowed`; `POST /relations/checks` with `checks`, read for `allowed` in the same order; `POST /relations/subjects`
with `relation` and `object`, read for `subjects`, the subjects holding it by a tuple of their own and by no rule;
and `PUT` and `DELETE /relations` with one tuple, answering 204. A platform administrator is a `user:<account>`
holding `admin` on `platform:root`. The receiver asks `admin` on `receiver/room:<chat>` (the chat id signed as the
record keeps it), `agency/supervisor:<name>`, `agency/agent:<name>` and `receiver/person:<account>`. It writes
`user:<account> owner receiver/person:<account>` for each person, and on a room `owner` tuples of
`user:<account>` (its leaders and the account it is kept private to) and `unit:<unit>` (its leading units) and
`member` tuples of `user:<account>` (its accounts), when the room's registration or lead changes and in one pass
at start (`docs/receiver.md`, 「Who may do what」); the agency writes the owner tuples of its supervisors and
agents. The store's rules give `admin` on such a room to its `user` owners, to a head of an owner's unit or of one
above it, to a head of an owning unit or of one above it, and, on a room with no owner, to a platform
administrator. A unit's members hold no `admin` on a room the unit owns. Any failure of these calls, a 404 among them, refuses the act it was asked for
as a call that did not reach.

### The voice engine

Its `docs/boundary-api.md` and `docs/openapi.json`, in camelCase and behind its token, at the `voice` the
configuration names: `POST /hearings` with a WAV body, answering the `text` and `seconds` of a live turn's
recording, heard in the `language` and under the `talk` it names, with its `timings` (`device`, `nodeMs`) and `speaker` (`key`, `unknown`, `voices`, `score`, `utterance`) where
the engine could tell who spoke; `POST /voiceprints/{key}/learnings` with `talk`, `utterances` and, for a claim,
`consent`, which takes what the talk heard into the key's print; `GET /voiceprints/{key}`, of which the receiver reads
`seconds` and `consentedAt` (404 where none is kept), and `DELETE /voiceprints/{key}` (a 404 is no failure); `PUT /hearing-corrections/{heard}` with `meant`, a word corrected in a live talk (`docs/messages.md`, 「Correcting a mishearing」); `POST /briefings` with `voiceName`, `text`, `chatId`, `messageId`, `kind`, `title?`,
`emotion?`, `plays`, `key?` and `askedBy`, a notice round's summary, a line's full reading or an answer said aloud
(`speech`, with no `messageId` and keyed by its round and the send), its `text` the written words and its `spoken`
only an answer said aloud's, the words its caller wrote and had checked, so the engine converts the words of any
other by code, and its `askedBy` the agent whose line it speaks, which the engine only keeps; `POST
/spoken-conversions` with `text` and `spoken`, which the receiver asks when a `speak` call carries `spoken`, and which
answers 422 `unconverted-run` where the engine's check refuses the words; `GET /briefings` with `chatId`, `messageId` and `kind`, the page a line's full reading is looked up
in; `GET /briefings/{briefingId}`, a speech read until it ends; `GET /briefings/{briefingId}/sound`, a done speech's
sound, which goes out as the answer's voice note; `POST /briefings/{briefingId}/line` with `messageId`, the line a
speech went out as; `POST /briefings/stop` with `kind` `summary` and no room, every room's summaries stopped once
the whole voice briefing is switched off, while a full reading a person asked for goes on, and with `chatId` and
`kind` `speech`, a room's speech the receiver waited on past its bound. The voice an agent speaks in is the `voice`
its agency registration names. The receiver reads `id`, `state`, `kind` and `synthesisId` of a briefing, and the
sound of a speech alone: listeners read a summary's sound, and every briefing's events, from the engine.

### The cache warmer

Its `docs/api.md`, in camelCase and behind its token: `PUT /consumers/{consumer}` with `url`, the consumer's
target-ping hook; `PUT /consumers/{consumer}/targets/chat-touch` with the target's clocks, `ttlMs` among them; and
`POST /consumers/{consumer}/targets/chat-touch/uses`, a use of the target reported with `at?` and `startedAt?`.

### The chat services

Every provider route of bmo-chat's `docs/protocol.md`, through `bmo-chat-client`: `GET /declaration`,
`GET /health`, `POST /sends`, `GET /rooms/{roomId}/messages/{messageId}/files` (a replied-to picture, and a row
filled in later, `docs/room-files.md`, 「Files filled in later」), `POST /dialect/readings`,
`POST /dialect/checks`, the room routes, `GET /rooms` for the rooms of a service's account, `GET /contacts` for
its contacts, `POST /rooms` to start a conversation on it, `GET /people/{personId}/private-room` for a person's
one-to-one with the service's account, and `GET /avatars`,
`GET /attached-person` for the sender a person's messenger account attaches as (`docs/receiver.md`, 「A person's
messenger account」), `GET /rooms/{roomId}/avatar` and `GET /people/{personId}/avatar` for the profile pictures the receiver takes
on a service's word that they changed, walks as it starts and asks for each subject that holds none
(`docs/pictures.md`, 「Profile pictures」), and `GET /rooms/{roomId}/members` for the members route and, as the
receiver starts, for each room whose senders hold no picture (`docs/messages.md`, 「A sender matched to the room's
members」). Each service is reached through
one `ChatProviderClient` built as the receiver starts and held for its whole life, so every call on that service,
the room list's walk over every room among them, shares that client's connections, each handed back as its call
ends. The
receiver holds no per-provider code: what differs between providers is read from what each declares, the largest
file it takes among it (its dialect's `limits.fileBytes`, which sets the largest file a room takes, `docs/api.md`,
「Sends」). The
declaration is asked once and kept, except where a room is added: there it is asked afresh, since a mode's
standing moves while the service runs. A room's facts are read off `GET /rooms/{roomId}`, its answer kept by road
and room for a short span (`docs/receiver.md`, 「What is kept for a moment」), except a room the record holds
alone, of which no service is asked (`docs/receiver.md`, 「A room's chat providers」); a room added reads its
title there afresh, and an answer asked afresh carries the room's title onto the record (`docs/receiver.md`,
「A room's title」). Whether a service reads a room in the owner's account alone is read off that answer's `modes`, and where
the answer states none, off the service's declared modes and the answer's `identity` (`docs/receiver.md`,
「A read-only room」).

A message kept in a room goes to each other chat service on the room's list of providers as a `POST /sends` of
its words or its files (`docs/receiver.md`, 「A room's chat providers」): `mode` `human-reader` with `accountId`
naming the account of the person who said it, where that is the owner or a person who set a messenger account on
that service; an account's console words that set no messenger account on that service, or that the service refused in that
person's account, are not carried to it and the reason is kept beside the message (`docs/receiver.md`,
「Console rooms and accounts」); and
otherwise the voice that service answers the room by, read off the room's mode and the service's declared modes,
none where that names none; each with a `tag` naming the delivery, and `replyToMessageId` only where the message it
answers stands on that service under the service's own number. A hand-over whose `context.tag` names a delivery to
that service, or whose number is the one that service gave a delivery, is answered as held and kept no second time.

An account's typing in the console goes to each chat service on the room's list that declares the `typing` verb
as a `POST /sends` of kind `typing` with `on`, in the voice its words would go in: `human-reader` with `accountId`
naming the writer, where the writer set a messenger account on that service and the service declares the mode, the
owner's as anyone's; an account that set none is handed no mark, and the mark goes in no voice of the service's own
and as no `speaker`; a refusal is let go (`docs/receiver.md`, 「Typing and presence」). While a typing mark or a
presence a service told stands, the service's `GET /health` is asked once
every look of `presence.toml`, and an answer that is not ready, or none, ends what it told.

## Contract gaps

Statements the receiver makes that a sibling's document does not yet match, each for that sibling to take up:

- **The web unit's console** adds a supervisor on its provider and model alone and sets the rest of its road on
  the agency's supervisor afterwards, until it hands the whole road, `effort`, `thinking` and `answerTokens` with
  them, to the receiver's one add (`docs/api.md`, 「Supervisors」); its language pack words the add's refusal
  `provider` as a provider that cannot supervise, where the code stands for any road the agency refuses
  (`docs/codes.md`).
- **The web unit's console** names a room's providers whose account lists rooms where the room's own road performs
  `history`, reading `send-verbs` for that road, and its `docs/web.md` (「Where a room's line begins」) says the
  receiver answers a road's verbs for the room's own road alone. Each provider's own verbs stand as its `can` on
  `GET /providers` (`docs/api.md`, 「Rooms」), so the console can name the providers that perform `history`
  themselves, until it reads them there.
- **The agency's session loads** state `documents` as items of no fixed shape; the receiver writes each as `path`
  and `version` and reads back only those, until the agency states the item.
- **The agency** answers no route that tallies an agent's runs by room: how many it ran in a room, when it last
  did, and the tokens they spent. The console's room figures answer `runs`, `lastRunAt`, `weekTokens` and
  `totalTokens` null until the agency serves a tally by agent and room.
- **The agency's handoff ask** (`POST /handoffs/{sessionId}`, the supervisor's name for its main session and
  `<supervisor>@own-<room>` for a room's own) names why a fresh session is coming in an English
  `reason` for the journal, and the receiver takes beside it (`docs/api.md`, 「Handoffs」) the `cause` its room's
  line names, one of the `HandoverCause` kinds (`docs/codes.md`), `by`, the account key of the person who asked,
  `clean`, and `ask`. The agency is to send `clean: true` with `cause: "reset"` for a reset of the one session
  across rooms, so it is consolidated and starts clean with no handoff; `ask: false` with `room` and the exact
  cause (`reset`, `road`, `documents`, `full` or `other`) once it has made the handover or the clean reset of a
  room's own session itself; and `ask: false` for the one session across rooms where it opens a fresh session and
  no standing program was there to ask. Until it sends them, a handover of a room's own session is told in no
  room, and the line of the one session names `other` where no cause is sent.
- **bmo-chat's message file** does not say whether a sound was a spoken note or a video, a round note or an
  animation in every case; the receiver keeps the kind where the provider gives one.
- **The word chain** reads the receiver's message stream for its moves, and no document states how the receiver
  learns a message was taken as a move: until one does, a move is woken on as any message is.
- **bmo-chat's `POST /sends`** carries no word of who said a message the receiver carries to another provider
  beyond the voice: a message of a person or of an agent other than the room's voice goes in the provider's own
  voice, under no name of its own, until the protocol states one.
- **The web unit** is to link each account's record identity (`PUT /accounts/{account}/identity`) to that
  account's user as it links any chat service's identity, and to ask it for every account that stands already,
  naming it with the account's shown name there and whenever a profile's full name changes, so the record reads the
  name with no words sent, and its language packs to render `account-let-in`, `accounts-let-in`, `unit-let-in`,
  `account-left` and `account-taken-out` with the accounts' names, `accounts` as a list of them, and the unit by
  `unitName`, and word `private-room` (`docs/codes.md`). Until then an account's words stand under its record identity
  all the same, its own supervisor reads a room by its membership alone, and the lines fall back to the policy's
  plain sentences, which name the accounts by their keys.
- **A room the console made** is no room any chat service numbers, so a chat service put on its list refuses
  what is carried to it until that service holds the room; each refusal is said in the journal.
- **No unit's document states how a deployment records its purpose** before the receiver stops; the receiver keeps
  what was recorded as its `restart_reason` setting, and where none was, reads its own deployment record
  (「The deployments」) at start-up for the purpose and the commit.
- **The gate's room facts** (the gate's `docs/boundary-api.md`, 「bmo-receiver」) are read through the receiver's
  fixed API in the common format, each at the route `docs/api.md` states: every room's title and senders off
  `GET /rooms` (each `Room`'s `id`, `title` and `senders`); a room's kind off `GET /rooms/{roomId}/roads`;
  `GET /rooms/{roomId}/spoke-between?person=&from=&to=`; `GET /rooms/{roomId}/owner-spoke?person=&before=&windowMs=`;
  the names people went under off `GET /people?ids=`, a page of `Person`, `id` and `name`; whether a text waits on
  a happening off `POST /promise-readings` with `text`; an agent's own number off
  `GET /rooms/{roomId}/own-number?agentName=`; and one stored message off
  `GET /rooms/{roomId}/messages/{messageId}`, a `Message` whose sender, name and moment are `senderId`,
  `senderName` and `sentAt`, 404 `not-found` where the receiver keeps none. The receiver
  serves no second family of these: `POST /rooms/titles`, `POST /rooms/roads`, `POST /rooms/spoke-between`,
  `POST /rooms/owner-spoke`, `POST /people/names`, `POST /promises/waits`, `POST /rooms/own-number` and
  `POST /owner/notice` answer 404 `no-route`, and the message read carries no snake_case `sent_at`. The gate's
  port asks those routes and reads those fields until it moves onto the ones above.
- **The gate's reference entries** name no `holds` on a piece of the round's core and no `memoryId` on an entry of
  its index. The receiver reads either where the gate gives it; until the gate states them, a core piece the index
  does not list is named by the receiver's policy word for its `source`, and a piece's memory is read off the two
  path forms the gate builds for one memory, `memories/<id>` and `memories/<room>/memory-<id>`, so a knowledge
  piece or a rule filed under a path of its own names no memory (`docs/instruction.md`, 「The round log」).
- **The testbed's deployment record** names its commit, subject, time, backup and version, and no deploy
  message. The receiver reads `message` where a record carries one and stands in the subject where it does not
  (「The deployments」).
- **The brain's tool** reports its `brain_fold` under the send's `BMO_RUN_NAME` where the session's record names a
  run, and else under `BMO_SESSION_KEY`, the key the agency keeps for a resident program's session and renews at a
  compaction (the agency's `docs/agent-control.md`). The receiver reports a fold under the agency's id of the
  session (「The brain」 above), another key: in a resident program the agent's own `brain_fold` clears the marks
  its steps left, and in a session whose sends each name a run it clears the marks of its own send alone.
- **The agency's usage by send** is read by round: every send of a round goes out naming its round, so the agency's
  ledger opens each under the round's name. No document of the agency
  states a per-send usage record the console reads beside a round's pipeline rows yet.
