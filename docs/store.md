# The store

The receiver keeps its rooms in a PostgreSQL database of its own and their files in folders of its own under the
data root. No other unit reads or writes either: a unit that needs a room's rows asks the receiver
(`docs/boundary-api.md`), and the receiver reaches another unit's tables only through that unit's routes.

## The database

- **The address is the configuration's** (`docs/boundary-api.md`, 「Configuration」). The receiver connects
  through a pool that never hands out a connection opened before the database's shape last moved under the
  process, and runs every migration it has not run yet before it serves. A connection of the pool is kept
  until the process ends: the pool closes none for its age or for standing idle, since the task of the pool
  library that would close them can read its count of idle connections mid-change and then turns on a
  processor core without end.
- **Migrations are run by SeaORM's migrator,** which keeps the ones it ran in its own table, `seaql_migrations`,
  beside the receiver's. Each migration states its tables in SQL and takes them down in the reverse order.
- **The schema starts at the 1.0.0 baseline,** one migration that makes every table below with its indexes, and
  whose way down drops them all. Every later change to the schema is a migration after it.
- **An install from before 1.0.0 is taken as it stands.** A database whose record names every migration of the
  last release before 1.0.0, and nothing else, already holds the baseline's schema: the record is rewritten to
  name the baseline alone, in one transaction, and no table and no row is touched. A database whose record names
  only part of them is refused, with the migration it stopped at; it is brought to the last release before 1.0.0
  by that release first.
- **Every statement goes through the store's three helpers,** one row, every row, or what a statement wrote.
  Each binds every number at its widest, since a text the driver prepared with one width refuses a value of
  another on the same connection. A statement prepared before a migration moved a table under it is refused by
  the server; the helper marks the shape moved and runs it once more on a connection that prepares it afresh.
  Inside a transaction that second run can only meet the aborted transaction, so the first error stands.
- **A time is a `bigint` of epoch milliseconds,** as the API's times are, and a duration is a `bigint` of the unit
  its column names (a message's `answer_seconds` is seconds). A room, a person and a message are signed 64-bit numbers, as the chat
  protocol numbers them (bmo-chat's `docs/protocol.md`, 「Numbers」).
- **Every table carries a `rowid`,** the row's own number where its key is one number and an identity of its
  own otherwise, so a row can be named in one column whatever its key.

## The tables

The table shapes are the ones the receiver's rows have always had. An instruction names the agent whose session
takes it outright: the table holds no default agent.

| Table | One row is | Key |
|---|---|---|
| `messages` | a message said in a room, by a person or an agent: its sender and name, time, words, the words typed with a file (the caption), stored picture, the message it answers by the number the room keeps it under and, where the sender chose a part of it to quote, that part, how long its answer took, the round that answered it, its album, the chat service it came by and the person's account whose messenger account carried it in where a service read it through one (none for every line a service read through its own account), and — on a send the receiver archived itself and on any line its one decision judges the agent's (`docs/messages.md`, 「The archive」) — the agent whose words it holds and the voice it was sent in, both null on every line the decision reads as a person's; its kind where it is a sticker, a thinking block the record holds as a message or a fixed line, one the receiver said itself or a line a chat service handed over, the line's code and fields as JSON text on a fixed line, the place it shares as JSON text, on a voice message of a live talk the shown name of the account its voice sounded like and the number of an unrecognised voice within the talk, and when it was edited, deleted and pinned on the record; on a voice note, what the listening tool heard, how long it ran and whether it could be heard; while none of its file is kept, whether it is on its way or cannot arrive; on a copy the owner forwarded, the room, the message and the name it copies; and, on a message the supervisor judged, the room's situation note as that round read it and whether the round changed it, and for a part of a live talk how it was said (`live`: `afterMs`, `more`, `cut`) | room and message |
| `message_reactions` | a reaction kept on the record on a message, its emoji and who put it there, one to a reactor | room, message and reactor |
| `message_read_counts` | how many people other than its sender have read a message, as one read teller of its room told it last — a chat service, or the receiver's own key on the mark it puts on a private room's message once its account's session was handed it — and when (`docs/messages.md`, 「Read counts」) | room, message and the teller |
| `message_metadata` | what a chat service handed over beside a message as its context's `metadata`, kept as it arrived, and otherwise never read into (`docs/api.md`, 「Messages」) | room and message |
| `instructions` | a quiet instruction waiting for, handed to or delivered to an agent's session in a room (`docs/bmo-window.md`): its words, kind, sort and summary, the unit that published it, its cause (`reply` or `housekeeping`, `docs/wake.md`, 「Quiet instructions」), whether it is for the agent alone and no room hears it, events, ride, the round that settled it and the run it carries the result of; the session that carries its text and the attempt it is on (`attempts`), how often its text reached a send that did not end answered (`restarts`) and how often a round the agency answered failed with it (`failures`), and where it was let go, why (`docs/bmo-window.md`, 「Quiet instruction」) | its number |
| `settings` | one setting: a key and its text value (below) | the key |
| `allowed_chats` | a room on the listen list: one the owner allowed with his allow command and has not denied since. It is one of the ways a room stands on the console's room list, and only a room on that list is listened to, a room in `denied_chats` excepted: its words wake its agents, and a chat service asking about it is told it is listened to. Every other room's messages wake nobody and are kept unless the owner's choice for a room never added says otherwise (`docs/receiver.md`, 「Keeping a room never added」); a `Room`'s `listened` answers it (`docs/api.md`, 「Rooms」) | room |
| `denied_chats` | a room the owner denied with his deny command and has not allowed since: whatever else stands it on the console's room list, it is not listened to, so it is kept and carried and wakes no agent. | room |
| `photo_chats` | a room's word on whether its agent opens the pictures it stores (`docs/pictures.md`) | room |
| `muted_members` | a person muted in a room (`docs/rooms.md`) | room and person |
| `chat_notices` | a room's notice switches, `restart` and `rest`, each switched on or off (`docs/voiced-notices.md`) | room and kind |
| `chat_reads` | the last message of a room the receiver has read | room |
| `chat_titles` | a room's title | room |
| `brain_signals` | something that happened, waiting to be taken by the brain: its id, event, the room, sender, item or repository it names, the agent that did it and when (`docs/receiver.md`, 「What the brain is told happened」) | its number |
| `room_supervisors` | a supervisor a room names to answer it; a room naming none is answered by the supervisor its own private person owns, where one stands, and otherwise by the default answerer (`docs/api.md`, 「Supervisors」) | room and supervisor |
| `voice_links` | a voice claimed in a live talk (`docs/messages.md`, 「Claiming a voice」): the print's key at the voice engine, the account whose talk the claim was made in, the person's sender number, the agent whose brain holds the link and when | print key and agent |
| `people_names` | the name a person goes by and when it was last given: an account's record identity, named by `PUT /accounts/{account}/identity` and by each of its words, files or forwards that carries a name; every reading of the person's name answers it before the name their messages carry (`docs/receiver.md`, 「Console rooms and accounts」) | person's number |
| `people_reads` | a message an agent's book of a room has read, and when the mark was made | agent, room and message |
| `answer_watches` | an answer a supervisor waits for from one person in one room: the sender their lines stand under, what was asked, the answer awaited, why, what the supervisor does then and when it was made (`docs/wake.md`, 「Who reaches the session」) | its number |
| `room_windows` | when a room's window for an agent closes, in epoch milliseconds (`docs/wake.md`, 「The names and the window」) | room and agent |
| `run_records` | what a room's runs once wrote down beside them; nothing writes or reads it now, and a room's rows go with the room | its number |
| `federation_rooms` | a federated room this server holds, under the hash of its create event, with the number the receiver keeps it under where it has one (`docs/federation.md`) | room |
| `federation_events` | one copy of a federated room's signed event, as it arrived | room, event and copy |
| `federation_peers` | another server: the key document last read from it, and how long it is left alone after a failed send | server |
| `federation_outbox` | an event waiting to be sent to another server | server, room and event |
| `federation_epochs` | the key of an epoch of a federated room | room and epoch |
| `federation_messages` | the message a room keeps for a federated room's event | room and event |
| `federation_invites` | the account of this server that issued an invite, which may take it back | room and token |
| `federation_media` | an encrypted file the server serves to a room's other servers | file and room |
| `bmo_rooms` | a room a supervisor's one shared session has answered in (`docs/unified-bmo.md`) | room |
| `bmo_session_rooms` | a room a chat session has been given the context of | session and room |
| `collected_items` | a file a message carried, kept in the message-file store (`docs/room-files.md`) | its number; one per room, message and the file's id among its message's files, `file_unique_id` |
| `message_file_asks` | a message whose files a pass asked its chat service for again, and what the service answered: the outcome, the service's sentence where it gave one, how many files were kept, their bytes and when it was asked (`docs/room-files.md`, 「Files filled in later」) | room and message |
| `avatars` | the picture a chat service shows for a room or a person, taken from that service: its stored path and when it was taken (`docs/pictures.md`) | kind and subject |
| `avatar_sets` | the picture set on a room or a person from the console, its stored path and when it was set (`docs/pictures.md`) | kind and subject |
| `agent_avatar_sets` | the picture set on an agent from the console, kept under its registration name: its stored path and when it was set; each number the agent stands under wears it as an `avatar_sets` row naming the same path (`docs/pictures.md`, 「Profile pictures」) | agent name |
| `random_draws` | a fair draw made in a room (`docs/random-draw.md`) | its number |
| `random_draw_rooms` | the seed a room's next draw will use and its commitment | room |
| `say_relays` | an answer to relay back to the room that asked another room something; a row still naming the handed order its line rides waits for the round carrying that order to send its message before it relays anything (`docs/messages.md`, 「Words handed to the room's supervisor」) | its number |
| `reload_pending` | a document moved that a room's session has not been told of yet | room and path |
| `reload_sent` | when a room was last told of moved documents | room |
| `provider_rooms` | a room a chat service numbered: its own room id, the number and its title | chat service and room id; one per number |
| `provider_users` | a person a chat service numbered: their own user id and the number; on the record, an agent under its name and an account under `account:<account>`, the account's record identity (`docs/receiver.md`, 「Console rooms and accounts」), and a person with no account first heard by their voice under `voice:<random>` | chat service and user id; one per number |
| `provider_private_rooms` | not read or written: a room a chat service says is one person's one-to-one with the agent | chat service and room |
| `provider_owner_users` | a user id of a chat service that is the owner in a room | chat service, room and user id |
| `chat_listings` | what a chat service last listed, a room's members or a page of an account's rooms or contacts, as the reading that needs it answers off it: the list, the room it was read of where it was read of one, when it was listed, the last ask that brought none, what the service has said of the listing since the last list — the first of those asks, and the first refusal the service meant after it, which a later passing failure does not take over — and the moment the service went quiet on the listing, which is the first of those asks, the quiet it is judged by being the span from that first one to the last (`docs/receiver.md`, 「A listing is read beside the call」) | the listing: its kind, the road it was read from, what it was read of and, for a page of an account, the messenger account it was read through |
| `message_number_marks` | the lowest number the room's own record has handed out, to a message no road numbered, so a number whose message left the record is never handed out again (`docs/unified-bmo.md`, 「The cases」) | room |
| `added_rooms` | a room added from a chat service, when it was added, the person's account it was added through, none for an addition naming none, and the account that added it, its owner (`docs/receiver.md`, 「Adding a room」) | room |
| `service_keeping` | the choice whether a chat service's rooms that stand on no list are kept, which every person with no choice of their own follows; a service with none keeps them (`docs/receiver.md`, 「Keeping a room never added」) | chat service |
| `account_keeping` | a person's own choice whether the rooms a chat service reads through their messenger account, standing on no list, are kept, over the service's | person's account and chat service |
| `room_keeping` | the choice whether one room that stands on no list is kept, over its readers' and its service's; a room with none follows them | room |
| `room_supervisor_programs` | a supervisor's own choice of a program of its own in a room, over the room's, and when it was set; a supervisor with none follows the room (`docs/unified-bmo.md`, 「A room with a program of its own」) | room |
| `room_program_links` | a room linked to another room's program: the room it is linked to, the brief its rounds carry meanwhile and when it was set; a room has one (`docs/unified-bmo.md`, 「A room linked to another's program」) | room |
| `room_own_programs` | a room that keeps a program of its own, its supervisors' rounds there going on a lane and a session of the room's own, and when it was set; a room with none keeps none (`docs/unified-bmo.md`, 「A room with a program of its own」) | room |
| `avatar_rooms` | a room's avatar switch, whether an agent's words may go out in a person's own messenger account there, and when it was set; a room with no row has it off, and the migration wrote it on for each room whose agent lines were kept in `human-avatar` alone (`docs/receiver.md`, 「A room's avatar switch」) | room |
| `unlisted_rooms` | a room that stands off the console's room list, since another unit's screen shows it, and when it was set; a room with none is listed (`docs/api.md`, 「Rooms」) | room |
| `held_rooms` | the unit that holds a room, which alone removes it, and since when; a room with none is held by none (`docs/api.md`, 「Rooms」) | room |
| `room_briefs` | a room's brief, as the service holding the room set it, and when; a room with none has no brief (`docs/bmo-window.md`, 「What every round carries」) | room |
| `room_providers` | a chat provider a room is on, by its key, and its place in the room's list; a room with none stands on its default (`docs/receiver.md`, 「A room's chat providers」) | room and provider |
| `room_deliveries` | a kept message carried to one of the room's providers, or standing on the road a send of the receiver's went out on: the provider, which part of the message it carries, the number the provider gave its copy once it answers, what became of the send (`taken`, `again`, `refused`, `unsure`, none while it is in flight) and when it went; its number is the send's tag | its number |
| `room_moves` | a room given another number (`docs/receiver.md`, 「A room given another number」): the old and the new number, the chat service that told it, how its message numbers read in the new room, when it was told, moved and put back, the units told of it since, what stops it and whether the old room held nothing but its title | the old number |
| `room_move_messages` | the number a message of a moved room took in the new one | old number and message |
| `room_move_rows` | a row of either room as it stood before the move, by its table, which an undoing puts back | its number |
| `message_undelivered` | why a message said on this side did not go to a chat service of its room: the reason, the refusal's code and sentence, which of its files did not go and how large each was, and when; for a console account's message also the account, whether it waits, is being sent or is held, whether it may have gone, how often it was tried, when it is next due and what is to go with the folder of its files (`docs/receiver.md`, 「Sending again」) | room, message and the service, empty where no road of the room carries words |
| `news_briefs` | not read or written: a room's morning news edition: the time it is sent, how long before it the writing starts, how long its link lives, whether it is on and the day it last started | its number |
| `holidays` | not read or written: a day off, so no morning news edition goes out on it | its day |
| `instruction_rounds` | one send of a round, or its end (`docs/instruction.md`, 「The round log」): the round, the room, the agent, its number, the name its row goes by, its kind, its answer's length, whether it changed, how it ended, a detail, the answer, how long it took and when, and on the end what the round read from the brain, the session its send ran on and how many pieces that session's earlier rounds in the room read in full | its number |
| `private_rooms` | a room kept as a private room: the account it is private to, or null while that account is not known yet and the room is sealed, and when the row was written. A room with no row is no private room. An account once written never changes or clears, whatever becomes of the supervisor or the account; the row goes only with the room's removal (`docs/receiver.md`, 「Console rooms and accounts」) | room |
| `room_accounts` | an account that is a member of a room in the console: who let it in and when, and, once it went out or was taken out, who and when, both null while it is a member; let in again, the row stands as let in anew (`docs/receiver.md`, 「Console rooms and accounts」) | room and account |
| `room_grants` | a room member's rights over its people, beside its membership: whether it may let a person in and take a member out, each a switch; a row stands while either is on, and a manager who governs the room writes them (`docs/receiver.md`, 「Console rooms and accounts」) | room and account |
| `room_situations` | a room's situation note, the receiver's own (`docs/instruction.md`, 「The situation note」): its text, replaced when it changes, when it last did, and the row of the room's record it has read to | room |

A message is one row a room and number, so a message handed over again writes the same row (`docs/messages.md`,
「The archive」): the hand-over sets its sender's number, time, words, reply, road, album and the person's account
whose messenger account heard it, and every column the receiver wrote itself stands. Those are the answer's wait and
round, the kind, the edit, deletion and pin times, the hearing, the forwarded copy and the judged note; the stored
picture where the hand-over names none; the words where the row was edited or deleted on the record; the agent,
sender name and voice where the hand-over names no agent and the row names one; and the account that heard the line
where a later hand-over of it names none (`docs/receiver.md`, 「A room read through a person's account」).

A room's situation note is the receiver's own row, one a room: the room's live state, not the agent's memory. The
brain's `situation` rows stay rules for a situation, and this note is written and read by the receiver alone. Its
text is the version the round's record names.

A room's line is read newest first or from a message the reader holds, by when each message was sent and then by
its row, so `messages` is indexed by room, time and row, and a page reads only the messages it answers. The roads a
room's messages came in on are read off an index of the messages that name one, by room and road, and the rooms a
service is asked to keep reading through one person's account off an index of the messages naming that account, by
account, road and room.
The rooms an account is a member of are read off an index of `room_accounts` by account, and an account's rights
over the people of its rooms off an index of `room_grants` by account. An account's removal takes every row keyed by
the account or its record identity: its private rooms' whole records, its `room_accounts` and `room_grants` rows, its
`provider_users` row, and the `people_names`, `muted_members`, `avatar_sets` and `avatars` rows of its record
identity (`docs/receiver.md`, 「An account's removal」).
A round's end reads the end of its room and session written last before it, so the round log's end rows are indexed
by room and session in the order they were written, and a room's rounds are listed off an index of the round log
by room and row.

The morning news briefing's schedule and the holiday calendar its days skip are this store's. The page goes to
its room through the receiver's own sends.

## The settings

A setting is one row of `settings`, its value text. The store supplies reading, writing, forgetting and taking a
key, the numbers of a family of keys, and every key carrying a name after a prefix with its value, for the members
such a family is kept for; each key is named by the code that writes it, and the table below is the whole list. A key an `<agent>` opens is opened by a lane key (`docs/unified-bmo.md`, 「A room with a program of its own」) where it is kept of a session: the agent's name for its main lane, `<agent>@own-<room>` for a room keeping a program of its own. A key that names a room is built only through a room setting's declaration
(`docs/receiver.md`, 「Removing a room's registration」).

| Key | Value | Kept by |
|---|---|---|
| `default_answerer` | no longer read: the platform's own BMO is the configuration's `agent` (`docs/api.md`, 「Supervisors」) | nothing |
| `photos_look` | `on` while the agent opens the pictures rooms store; absent otherwise | nothing the receiver serves |
| `voice_briefing` | `off` while voice briefings are switched off | the voice switch |
| `voice_briefing_autoplay` | `off` while a briefing does not play by itself | the voice switch |
| `record_room_mark` | the lowest room number the record ever gave, so a number once given is never given again (`docs/rooms.md`, 「A room's number」) | the record's room numbering |
| `record_sender_mark` | the lowest sender number the record gave a person whose row has since been taken, so the number is never handed to anybody again (`docs/receiver.md`, 「An account's removal」) | an account's removal, read by the record's sender numbering |
| `private_rooms_adopted` | `done` once the one start that assigns each BMO's own room to the owner its registration names has read the agency (`docs/receiver.md`, 「Console rooms and accounts」) | the settling of private rooms at start |
| `restart_reason` | what a deployment recorded before the receiver stopped: its purpose and the items going live, taken once at start-up | the restart |
| `console_pinned_rooms` | the rooms the console stands over the rest, as a JSON list of room numbers in the owner's order; a room's removal takes its number out, and a number the record no longer has stands for nothing | the console's pinned order (`docs/api.md`, 「Rooms」), read by the console's room list |
| `room_holder:<unit>` | a unit declared a holder of rows naming a room: its API base and its holdings, as JSON | the holder's declaration (`PUT /room-holders/{unit}`) |
| `<agent>_active_route` | the road an agent's one chat session stands on, as JSON, with the tail of what the session answered in each room, the transcript a replacement falls back on | the chat session |
| `<agent>_force_reset` | the owner's word to start an agent's session afresh, with its reason, spent by the replacement it asks for | the chat session, and a handover asked (`POST /handovers/{agentName}`) |
| `<agent>_handover_asked` | the handover last asked through the route, as JSON: the asker's words, and the room its line goes to and the account key of the person who asked where the asking named them; taken by the replacement that answers it, whose room line names them (`docs/unified-bmo.md`, 「The room's line」) | a handover asked (`POST /handovers/{agentName}`) |
| `brief_told:<session>:<room>` | the brief of a room a session was last told and the generation it stood on, as JSON; let go as the session folds or ends | the chat session |
| `<agent>_generation:<session>` | the generation of a session the receiver last answered on (`docs/unified-bmo.md`, 「Replacing the session」) | the chat session |
| `<agent>_cache:<session>` | what the receiver knows of a session's cache between sends, as JSON: the fingerprint of the head and the agency's reason for a changed prefix its last send stood on, when that send was, and whether a resumed send read nothing from the cache (`docs/unified-bmo.md`, 「Replacing the session」) | the chat session |
| `loaded_cut:<session>` | the round log's last row as a session's ended generation was released; the end rows after it alone count what the session's present generation read in a room (`docs/instruction.md`, 「The round log」) | the release of an ended generation |
| `<agent>_notes_owed` | the rooms an agent has said a line in since their situation note was last updated, as JSON, in the order of the last answer (`docs/instruction.md`, 「The situation note」) | the chat session, the touch, the handoff and a renewal for live talks |
| `<agent>_handoff_pending` | the path of the handoff file an agent's standing session wrote when the agency asked ahead of a fresh session, taken by the next send (`docs/unified-bmo.md`, 「Replacing the session」) | the handoff the agency asks for |
| `<agent>_transcript_pending` | the transcript a fresh session's first send opens on where the session it replaced wrote no handoff, taken by that send (`docs/unified-bmo.md`, 「Replacing the session」) | a replacement, and the handoff the agency asks for |
| `<agent>_handoff_lost` | the word that nothing of a replaced session was recovered, kept while the agent was quiet for the fresh session's first send, which opens on the line `new session, nothing recovered` and takes it (`docs/unified-bmo.md`, 「Replacing the session」) | a replacement, and the handoff the agency asks for |
| `<agent>_handoff_clean`, `<agent>_handoff_clean:<room>` | the mark that the agent's one session, or its session of the room, was asked to start clean, kept for the fresh session's first send, which then opens on no note and takes it; a send on a session the agency resumed takes it too (`docs/unified-bmo.md`, 「Replacing the session」) | a clean handoff the agency asks for (`docs/api.md`, 「Handoffs」) |
| `<agent>_transcript:<room>` | the tail of what an agent answered in one room, the transcript a room's own session the agency opened without its handoff opens on (`docs/unified-bmo.md`, 「Replacing the session」) | the chat session |
| `brain_signals_deployed_at` | the moment of the latest deployment written as a signal for the brain, or, before any, of the first look | the brain's signals |
| `<agent>_briefed_at` | the moment deployments are briefed from, whatever sessions the agent answers on: the latest deployment its owner was briefed on, or, before any, the fresh while before its first look, in epoch milliseconds (`docs/wake.md`, 「Quiet instructions」) | the deployment briefing |
| `reset_point:<agent>` | the moment an agent's last reset cut it off, in epoch milliseconds, a later point in place of an earlier: the agency's point as the receiver last heard or read it, which stands alone where the agency does not answer; a send begun at or before it is refused (`docs/wake.md`, 「An agent's reset」) | the agency's `supervisor-reset.created`, and the supervisor's reset point each such ask reads |
| `rest_limit` | the usage limit the agency last published, as JSON: its `until` in epoch seconds, where known, and when it was heard; forgotten once the deployment is read answering again, unless a newer one was heard meanwhile (`docs/voiced-notices.md`, 「Rest and a run's fall」) | the agency's `rest.changed` |
| `rest_open_since` | the moment the deployment was first read answering again while a room is still to hear so, in epoch milliseconds; forgotten as it rests again and once no room is left to tell and no line is on its way | the rest's telling |
| `rest_room:<room>:<agent>` | an agent the rest kept from answering a room, as JSON: its `stage` (`held`, a person's words unanswered and the room told nothing yet; `begun`, told of the limit, or of an earlier one whose voiced lifting was withdrawn as this one was told; `ending`, still to be told of its lifting), `voiced` where the room is an administrator's private one, `called` where the room does not designate the agent, which the messages it was kept from called by name, settled as the limit is told, `unsettled`, the numbers of those messages, those held since the record was written among them, where the room was not read to designate the agent as they were held, and `tries` and `next_at`, the sends that certainly did not go, a chat service or a delegation chain that did not answer before one counting for none, and the moment of the next, in epoch milliseconds; a refused line of the limit sets `tries` to the most the policy allows, so none follows. Where an earlier limit's lifting was withdrawn, the record stays `begun` with `tries` 0 though the new limit's line is refused or certainly does not go: that line is not sent again, and the room is still told of the lifting. A send writes what it came to as it ends, and only where no other record was written since it began. Declared a room setting, so removing the room's registration takes it | the wake, the chat session and the restart as the rest holds words, and the rest's telling |
| `agency_events_heard` | the last of the agency's events the receiver handed to its hearers, as JSON: its number and the moment the agency published it, so a stream opened again resumes after it (`docs/wake.md`, 「What the agency's events wake」) | the agency's events |
| `<agent>_last_chat_launch` | the launch the agent's one chat session last stood on, as JSON: the room it stood in, whether every word of it was the owner's, whether the room's tools were on, and when it went out, in epoch milliseconds | the chat session |

No setting holds the note a replaced session leaves: that note is its handoff file under the data root
(「The data root's folders」 below).

## The data root's folders

The data root is the configuration's. Three stores under it keep a folder per room, named by the room's number
(`docs/room-files.md`, 「The stores that keep files by room」):

| Store | Folder | Moved by |
|---|---|---|
| the message-file store | `collected/<room>/` | `BMO_COLLECT_DIR`, naming the folder that stands for `collected/` |
| the picture store | `images/<room>/` | `BMO_IMAGE_DIR`, naming the folder that stands for `images/` |
| the outboxes | `outbox/<room>/` | nothing |

`resends/` holds no room's folder: each folder in it is the copy of the files of one message still to go to one
chat service, under a name of its own, its files named by their place in the message. The row that names it
(`message_undelivered`, `kept_in`) has it removed once the service has the message.

A room's folder in a store is found only where it stands; finding it makes nothing. The folders go only with
the removal of the room's registration. Each store and the rooms' pictures keep the folders of rooms given another
number under `.moved/`, by the old number, for the move's undoing (`docs/receiver.md`, 「A room given another
number」); their files stand in the new room's folder too.

The message-file store holds one folder that is no room's: `.spool/`, where each file a chat service carries as a
part is written as its bytes arrive, so filing it under its message moves it within one disk rather than copying
it (`docs/room-files.md`, 「Message files」). A file there is removed once the receiver has done with it, and
whatever a receiver that stopped left there is removed as the service starts, before anything arrives.

One folder under the data root holds no room's files for long: `incoming/`, where each file a form of the console
carries is written as its bytes arrive (`docs/api.md`, 「Sends」). Each file there is the request's own and is
removed once the request is answered, its bytes filed under the message by then (`docs/room-files.md`,
「Message files」).

One folder under the data root is kept per agent rather than per room:

| Store | Folder | Holds |
|---|---|---|
| the handoffs | `handoffs/<lane>/` | each handoff a replaced session of the lane wrote, `<lane>` the agent's name for its main lane and `<agent>@own-<room>` for a room keeping a program of its own, as `<epoch-ms>.md`, the moment it was asked for, and `latest.md`, a copy of the newest (`docs/unified-bmo.md`, 「Replacing the session」) |

A handoff is written by the agent's session with its own file tool and read by the receiver once, for the new
session's first send; the receiver makes the folder as it asks for one and removes nothing from it.
