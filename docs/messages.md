# Messages in and out

What becomes of a message a chat service hands in (how it is archived, what each kind turns into, how many have
read it, how far an agent has read), what an agent can send back, how words anything else wants said reach the room's supervisor,
and when a room sees it typing.

## The archive

- **Every message a chat service hands in, in every chat, is stored** in the receiver's database together with its
  sender.
- **One decision settles whose every handed-over line is, by what is known of the line, never by the room's
  `identity` alone.** A room read through a person's own messenger account files the agent's avatar lines and that
  person's words under one and the same number (`docs/receiver.md`, 「A room read through a person's account」), so
  the number says nothing on its own. The decision runs in this order, and the whole receiver asks it in one place:
  - a line that came in on the record road — put in on the console, or by a program, for a person — is that
    person's, whatever it begins with and whatever the room's `identity` is; the name tag is read on lines a chat
    service hands over, never on these;
  - a line a chat service put in its own room, standing under no sender, is nobody's words;
  - a line a chat service read in the agent's avatar voice, `human-avatar`, is the agent's where it stands under a
    number the road files an agent's words under: the room's `identity`, or the number this service gave one of
    the platform's registered agents. No voice decides alone, because what a voice says is the service's own: one
    that hands over every line it reads through a person's account in the avatar voice (bmo-kakaotalk's
    `docs/kakao.md`, 「The avatar mode」) says nothing of who spoke, and the line's number says everything. A line
    under any other number is whoever's messenger numbered it, whatever voice it came in;
  - a line that stands under the room's `identity` — what the room's road answers as the number the agent's words
    are filed under there, the service's own account where it reads the room with one (`docs/receiver.md`,
    「Identity, and whose account acts」) is the agent's, its name tag among the registered agents' being its mark. Where the line was read through a person's own messenger account, that `identity` is the number the
    account it was read through speaks the room under: a line under it carrying neither the avatar voice nor a name
    tag stays the agent's only where this chat service filed one of the platform's registered agents under that
    number, or where the service speaks in the room with an account of its own, and is that person's every other
    time. Which accounts speak a room is the road's own answer for it, and where that answer names no voices, the
    service's declaration: a voice of the service's own, `bot-account` or `own-account`, standing active
    (`docs/receiver.md`, 「A room read through a person's account」). No list of people's numbers is asked here, and
    the receiver keeps none: a person whose number the deployment's owner, an account's record identity and the
    web unit's link of a sender to a user all know nothing of is a person in such a room like every other;
  - a line standing under any other number is the agent's where this chat service gave that number to one of the
    platform's registered agents — a room with several answerers files each under the number its own account has
    there, and only the voice the road itself speaks in stands under the room's `identity` — and otherwise a
    person's, whoever's messenger numbered it. One number stands under one user of one chat service in the record,
    so a person never wears an agent's number on a road they both speak in.
- **A line the decision judges the agent's is kept as its own send would be kept:** as the words of the agent whose
  name tag they begin with, the tag taken off, else of the agent the record already keeps on that line, else of the
  agent this chat service files its words under the line's number, else of the default answerer; under the name the
  agent's sends stand under (the deployment's sender name for the configured agent, every other agent's label) and
  in the voice the provider handed it over in, never under the name the platform shows that number by. The kept row
  carries its agent's name, and every reading that afterwards asks whose a kept line is reads that mark
  (`docs/wake.md`, 「Who reaches the session」), never a sender's number. So a read of the agent's own send that the
  provider did not take for its echo still stands as the agent's line, and like every word of the agent's own it
  wakes nobody. The lines the receiver says itself in a room, asked by nobody or fixed, are kept with the agent that
  says them: the default answerer's where a line names none.
- **Rows kept before the record marked whose a line is take the agent named under their number** as the receiver
  starts: an unnamed row under a number the record names exactly one agent under, which is none of the readings of
  a person (the deployment's owner, an account's record identity, a sender the web unit links, or any number while
  the web unit cannot be asked, which the pass asks again a minute later), under a name the agent's own rows there
  stand under, and which was not heard through a person's account. A named row is never touched, so the pass
  writes nothing once it has run.
- **A name tag is the chat service's mark, never the record's words.** An agent's words that go out in the owner's
  own account carry its name tag before them (`docs/receiver.md`, 「A room's chat providers」), so a reader of the
  room tells them from the owner's; the record keeps the words alone and the speaking agent beside them, and the
  console draws the agent's name and picture from that.
  - A send is kept with the words alone: where the words the agent wrote already begin with the tag its send
    carries, the tag is taken off them in the record, as the chat service puts it there once and never twice.
  - What goes on to the room's other chat services carries the speaking agent's tag as its `prefix` too: its words
    copied to another service and an act on its message carried there, so a service sending them in the owner's
    account marks them the same way.
  - An edit handed back of a line the decision keeps as an agent's is read the same way, so the record's words
    stay without the tag.
  - A line standing under the room's `identity` is read against every registered agent's name tag, compared as
    written, its emoji included: the longest one the line's typed words begin with, followed by white space (the
    line break a send puts there, or a space on lines kept from before it) or by nothing, names the agent, and it
    is taken off with the one white space character after it, from the typed words and from the message's words
    alike, a placeholder the service writes before the typed words left as it stands. A line beginning with no tag
    is taken as it stands, so a service that took the tag off itself is read the same way.
  - **The tag says which agent, never whether one:** it is read on a line standing under the number the agent's
    words go under in that room, and on no other. A tag typed by a member of a group, or by a stranger to the
    room, marks nothing and is kept as it was typed, and their line wakes on it as any other word does. A line
    that came in on the record road is never read against the tags at all.
  - The tags read are the registrations' as they stand at the hand-over: the agency's own name tag, else the
    policy's default made of the agent's label.
- **A line kept under the wrong speaker is filed again on the record alone** (`PUT
  /rooms/{roomId}/messages/{messageId}/speaker`, `docs/api.md`, 「Messages」): where the message stands under the
  named agent's own number in its room on the road it came by, the number `GET /rooms/{roomId}/own-number` reads
  off that road, it takes that agent's name, the agent and the voice the road answers the room by. Its sender, words,
  time and number stay as they are, nothing goes to a chat service, and the room's screens are told with
  `message.changed`. A message under any other sender is refused, so no person's words are filed as an agent's.
- **An answer of an agent's own is stored with how long the room waited for it**: the whole seconds from the arrival
  of the earliest message that answer answers to the moment the answer went out, both ends on the chat service's
  own clock; an answer that began no wait is stored without one.
- **A message handed over again under a number the room already keeps is that message, read again,** live or from
  the room's past alike. The provider's copy of a send the receiver carried to it is taken for the kept send and
  writes nothing (`docs/receiver.md`, 「A room's chat providers」); any other hand-over of a kept number writes the
  row again on these terms:
  - **What the receiver wrote of it stays:** how long the room waited for it and the round that answered it, its
    kind, its edit, deletion and pin on the record, its reactions, what was heard of it, its stored picture where
    the hand-over brings none, and its forwarded copy and judged note. A message edited or deleted on the record
    keeps the record's words.
  - **Whose words it holds stays where the hand-over names nobody:** a kept agent's line, the receiver's own send
    or one filed as the agent's, keeps its agent, the name its sends stand under and its voice, whatever the
    provider calls its sender. A hand-over the one decision judges the agent's files it as the agent's line, the
    agent named as above: by its name tag, else the kept one, else the agent this chat service numbers by the
    line's sender, else the default answerer; one it judges a person's names no agent.
- **Rows the record misfiled as an agent's are mended from the record alone** (`POST /rooms/{roomId}/line-mends`,
  `docs/api.md`, 「Messages」; the unit command's `room mend-lines`, `docs/boundary-api.md`). Two faults made
  them: a room read through a person's own account, where their number is the room's `identity`, and a chat
  service that reads every line of such an account in the agent's avatar voice, which let a member's line be kept
  as the agent's under the member's own number. The list each row is judged against is the shape of those faults,
  read off the row and the room as its road answers it now: a row kept in `human-reader`, the voice of a person's
  own words which no room is answered by, is its person's whoever wears the number; a row kept in the agent's
  avatar voice is the person's where its number says no agent speaks there, neither the room's `identity` nor a
  number this road files an agent's words under, and where that same number stands in the room's own record as
  somebody's line with no agent on it, the record's own witness that the number is a person's; and a row the
  record holds with no voice is a person's where its sender is one of the readings the receiver has of a person,
  the deployment's owner, an account's record identity or a sender the web unit links to a user. The receiver's
  own keeps stand: its fixed line, and an agent's send under the number that road filed that agent. A row the
  list reaches loses its agent and takes its person's name: the name the room's record last showed that sender by
  on a line of nobody's agent, else the name it holds for that sender, else the name the web unit's user of that
  sender carries. Every other row stands as it is, the avatar voice and the name tag among them, and every row
  whose sender the record, the deployment and the web unit together make nobody a person, an agent's own number
  among them. The pass says its whole list before it writes, `dryRun` writing nothing, and names the rows it took
  and the rooms they stand in. A line that carries a file the fault never kept is asked of the room's
  chat service by the number its delivery there was answered under, and what comes back is kept as a late file is
  (`docs/room-files.md`, 「Files filled in later」) and heard where it is a voice note, when the caller asks for
  files; the pass says what each row's road answered. A number that no longer stands as an agent's anywhere loses
  the agent's picture it had been made to wear.
  - **Where files are asked, the pass fills the rows the room holds nothing of**: a row with no words, no picture
    and no kept file, whose copy the room's road took and answered a number for, is asked of that road by that
    number alone, and again naming the second the row holds where that first ask gives nothing
    (`docs/room-files.md`, 「Files filled in later」), kept and heard as a mended line's file is, and recorded in
    `message_file_asks`. A row an earlier ask left with nothing stands in the list again, since a past ask proves
    only that the way it was asked fetched nothing, and the record of the ask is rewritten with what this pass
    fetched. The room is asked whole, and a dry run lists the rows without asking any of them.
  - **Where files are asked, the pass hears the room's voice notes that were never heard**: the rows saying
    their hearing failed, whose recording still stands in the message-file store (`docs/room-files.md`, 「Message
    files」). Each is handed to the listening tool again the way a live note is (「Every kind of message」), and the
    pass says which it heard, how long each ran, and why another could not be heard. A note with no recording
    kept, and one already heard, are nothing to take up. The room is asked whole: a room with nothing to mend is
    heard in the same pass, and a dry run lists the notes without hearing any of them.
  - **The rest is the provider's:** who sent it by number, when, its words, what it answers, the road it came by,
    the person's account whose messenger account heard it where the road read through one
    (`docs/receiver.md`, 「A room read through a person's account」), and its album.

## A sender matched to the room's members

- **A message's sender is the person the room's member list names,** under the number the room's own road gives
  that person, so the face the console draws beside a message, the member sheet (`docs/api.md`, 「Rooms」) and the
  profile pictures (`docs/pictures.md`, 「Profile pictures」) name one person by one number.
- **A road can number one person twice:** words kept under a number the road gave when it read the room another
  way, and the same person in the room's member list under the number the road gives now. Such a sender holds no
  profile picture, since the road keeps its pictures under the number it gives now.
- **As the service starts, once the profile pictures are taken,** every room whose own road carried words from a
  sender that holds no picture has that road's member list asked once. Each such sender of the words that came on
  that road is compared by nickname, the name its words were archived under, with the names the list gives:
  - **one member of that nickname, with a number:** the sender's messages in that room, its mute there and its
    reactions there move to that member's number, in one write; the names the messages were archived under stay
    as they were;
  - **no member of that nickname:** nothing moves, since the person left the room or the list does not show them;
  - **two or more members of that nickname, or several nicknames of the sender naming different members:** nothing
    moves, and the log names the room and the nickname, since the name alone cannot say which person it is.
- **Never moved:** the owner's number and every number the room's road maps onto the owner, every number an
  agent's own words stand under, and a sender the member list already names. A room whose road lists no members,
  holds none of the room or does not answer is left as it stands and asked again at the next start.

## The line grammar

- **A message reaches a session as one line.** `[chat:<room>]`, then `[voice]` where its words were said aloud and
  written down by machine, then `[user:<sender>][message:<id>]`, then `[reply:<id>]` where it replies to a message and
  `[audio:<n>s]` where it is a voice message, then `[live]`, `[after:<n>s]` and `[more]` where it is a part of a live
  talk (「The live talk」), then `[time:MM-DD HH:MM]`, with seconds on a live part, then `: ` and
  its words. Nothing else opens a line: no send head, block head, end line or marker. The head's brackets are data
  and are read only at the very front of a line.
- **The sender is the message's sender number.** Where the message names none and keeps an agent's words, the number
  the room's road gave that agent, else the one its newest own words there are archived under, else its registration
  name. The owner's mark and the sender's name are not written.
- **The time is at a fixed offset from UTC,** `[line] utc_offset_minutes` of `policy/chat-round.toml`, the month and
  day, the hour and minute and on a live part the second, whatever zone the machine is in. A message's is its `sent_at`.
- **The words stand as written, indented after the first line.** Every later line of them begins with two spaces
  (`[line] indent`), so a line that opens with `[` or with a note word at the first column is always the system's.
  The notes stand at the first column right under the words, each on a line of its own: `file: <path>` or
  `file: <name> not stored`, `emoticon: <path>` for an inline emoticon's picture, `image: <path>` or the line saying it is not looked at, no longer stored
  or not stored, `album: <n> pictures`, `album: sent together with <ids>`, `quote: <part>` where a reply chose a part of the message it answers to quote (cut
  at `quote_limit`) and `audio: ...` where a voice message carried no speech or could not be heard.
- **A voice message's words are its transcript.** Where nothing was heard the words are empty and the `audio:` note
  says why. What a message replies to is its number in `[reply:<id>]` alone; its words and its picture are not
  repeated and are read from the room by that number.
- **One line to a send:** the rows of an album stand under its first row.
- **A `[language]` line opens a round's prompt** where its session is owed the output languages
  (`docs/answer-checks.md`, 「The language an answer goes out in」).
- **A `[room-brief]` line follows it** where the room has a brief (`docs/api.md`, 「Rooms」) and the session does not
  hold it as it stands: once to a session and generation, and again when the brief changes or the session folds;
  it names its room.
- **A watched sender's words are followed by an `[answer-watch]` line,** one for each answer watch the agent keeps on
  that sender in that room, after the round's other lines: the watch's number, room and sender, what was asked, the
  answer awaited, why, what to do then, and that only the awaited answer closes it (`[answer_watch]` of
  `policy/chat-round.toml`). Each value stands on the one line, whole.

## Words as written

- **A message's words stand as they were written** wherever they are kept or go: the row the record keeps, the
  copy carried to the room's other providers, what a send is handed, the console's pages and live events, the
  progress lines and the thinking block of a working round's picture. No word of a message is read for a
  secret-shaped value, and none is replaced.

## The live talk

A live voice talk is held in a supervisor's own room or the speaker's private room (`docs/api.md`, 「The live
talk」).

- **The voice engine's hearing stream decides where a part ends and hears it;** the receiver is handed the part's
  words and sound and does not hear it again. A part of nothing but the caller's `passing` words is kept no more
  than silence is.
- **A part is one message,** the person's voice message of the kind `live` with its words as its transcript, kept
  and handed to the room's agents at once, a talk's parts one at a time. No answer is waited on: the supervisor's
  own round reads it and answers as it answers any words.
- **A part or a sound is timed by its sound:** `sentAt` is when it began, counted back from the request by the
  event's `beganMs` and the caller's `lag`. A part also keeps when its speaker stopped, which the wait for its answer
  and a sound's wake are counted from.
- **The quiet after a part with `[more]` ends it:** told of it, the receiver has the talk's own session answer the
  part, read at once, unless a later part or an agent's line stands after it. It does so once for a part.
- **A line the agent said is timed as it sounds:** told when the listener heard it, the line takes that moment as
  `sentAt` and the kind `live-said`. The first one that answers a part keeps the stages from the part's end to
  that sound: `quietMs`, `hearingMs`, `keptMs`, `enteredMs`, `recallMs`, `thinkingMs`, `speakMs`, `voiceMs`,
  `playMs` and `totalMs`, those known adding up to the total. They are read from the run's `time` lines and its
  `speak` call.
- **An answer newer words outdate is never heard.** A send of the talk's agent waits, within
  `live_lane.hearing_wait_ms`, for words told as being heard (`live-hearing`). A line said aloud that has not been
  told `sounded` when a new part comes is taken back: it leaves the room, its speech is stopped and the talk's
  session is told with the new words. A `speak` asks once more for parts that came
  while its voice was taken in or made: a voice made before the line is sent is not sent, the call refused
  `new-words`, and a line kept ahead of its sound is taken back. A line a chat service already carries stays. This holds for a talk opened with `tellsSounded`, or once it has told one
  sounding, and for `live_lane.withdrawn_limit` lines in a row.
- **A part that is only a name the agent is called by** has no `[more]` where its speaker is not speaking on
  (`speaksOn` false).
- **A part's line says how it was said:** `[live]`, `[after:<n>s]` the silence since the speaker's part before,
  where the talk had one, and `[more]` where the speaker did not sound finished or was speaking on. A part said over
  the agent's voice carries the note `cut: he spoke over your message <id> after <n>s of it` under its words.
- **A working send takes a part at once:** words pushed into it that hold a part ask the program to read them now
  rather than at its next step (agency's `docs/agent-control.md`, 「Words that arrive while a send is working」).
- **A part no send read is answered after a restart** as any unread words are. Its sound leads up to no later words.

### Who answers

The supervisor's `liveAnswer` picks it: `separate`, also where it says nothing, a session of the talk's own on a lane
of its own (`docs/unified-bmo.md`, 「A live talk answered apart」); `working`, the session that answers the room
otherwise. A row carrying no setting is answered by the working session.

### What passes between the talk and the working session

With `liveExchange` on, also where it says nothing, what passes is kept as instruction rows addressed to one of the two
lanes, so it waits out a long call or a restart and is never let go for failing. Neither session asks the other.

- **What was said and answered** gathers from the room's record into one row the working session's next round reads,
  waking nothing until the talk ends.
- **Asked work, a correction or a cancel** the talk's session hands over with `bmo/talk_report` after it answered. It
  goes at once, into a round the working session is in wherever that round works.
- **The working session's `say` and `speak` into the talk's room** are handed to the talk's session to tell. A picture,
  a file or a voice note goes out, and the talk's session is told it did.
- **Where the working session stands** rides the talk session's sends as `[work]` lines where it changed: what it does,
  the jobs the supervisor holds and what was handed over and no round has finished. The receiver writes them from
  what it holds, telling a room only what the loop's news would.
- **The opening note names who speaks** under a line's head, so what is ruled of them is known before their first
  word.
- **The room's situation note** as it stands rides the opening note, with no wait on the working session, and one
  renewed while the talk stands is handed to the talk's session (`docs/instruction.md`, 「The situation note」).
- **The talk's end** hands the working session one row: the talk session's summary, or the talk's lines where there is
  none.

With `liveExchange` off nothing passes either way: `talk_report` is refused, no row is written, and what the working
session says into the room goes out written, `speak` among it.

## Who spoke

- **A talk is named by its room and the moment it began,** so the voice engine tells who spoke and holds an
  unrecognised voice's number only for as long as the talk goes on.
- **A recognised voice is shown beside the sender, never instead of them.** The message's `sender_id`, `sender_name`
  and everything judged from them, the owner's rights included, stay those of the account that holds the talk. The
  message's `heard_speaker` is the shown name of the person the voice belongs to, the account's own included;
  `heard_unknown` is the number of an unrecognised voice within its talk.
- **The agent is told in words that grant nothing:** a part's line carries the policy's `voice_heard_as`,
  `voice_heard_unknown` or, while the engine has not settled who it is, `voice_heard_telling`. The last two say the
  voice may be whoever opened the talk, so it is answered all the same.
- **A name learned later is put on the earlier lines** of the same voice number that carry none, once a later part is
  recognised or the voice is claimed. A voice that arrives unrecognised after it was recognised, or under another
  unrecognised number, shows the engine numbered the talk afresh, and no line before it is joined to it. A talk
  numbered afresh whose next voice under a number is already recognised does not show it, so that name is put on the
  unrecognised lines held under the number.

## Sounds

- **A sound that is no speech is a message of its own,** of kind `live-sound`, holding its recording, its labels and
  the line `sound: {names}`. It is carried to none of the room's other providers and is never transcribed.
- **It wakes the room only where it lasted to the end of a part of its talk or past it and began shortly after**
  (the policy's `sound_wake_ms`), as a sound the speaker wants heard, and then goes to the talk's session as a part does, without counting towards a summary.
- **Any other sound wakes nobody,** a restart's backlog included. The talk's next part names each under its line; one
  no part took up is named under the talk's summary, and stands among the lines where there is none.

## Claiming a voice

A voice print is made from a live talk alone, out of what a person said in it (the voice's
`docs/boundary-api.md`, 「Voice prints」).

- **A recognised voice's print takes in a part's utterance at once** where the engine is sure of it. An unrecognised
  voice is saved only when it is claimed.
- **The room's supervisor claims a voice** with `bmo/voice_claim`, naming the part its speaker said it in, with the
  name they gave where they are not the talk's account. Only that supervisor's own working round is taken, and only
  while the running service holds the part.
- **A claim saves the voice** under the account's number, or for another person under `sender:<id>`, a record identity
  made for them with their name. What the voice said in the talk is learned with the policy's
  `spoken_claim_consent`. A voice recognised as another person's, or too short to be judged, is saved as nobody's.
- **A saved voice is linked to the person** in the agent's brain as a fact about them, and recorded in `voice_links`.
- **A saved voice is listed and deleted by its account** (`docs/api.md`, `GET /accounts/{account}/voices`): the
  delete ends the brain's link, deletes the print and removes the record.
- **None of this grants anything:** a voice only recognised holds no right.

## Every kind of message

- **What a message is, the chat service says.** A message arrives as the chat protocol's `ChatMessage`: its words,
  and for every kind that is not plain words (a location, a contact, a poll, a sticker, a video, a voice note, a
  document, someone joining or leaving, a pin, a title change) the short bracketed placeholder its chat service
  writes for it, carrying what a reader could act on, plus the caption when there is one. It is archived and
  routed like any message. A message whose only words are a thing it carried reaches the session with that thing's
  note beside its empty words (`docs/room-files.md`, 「Who a file wakes」; `docs/pictures.md`, 「Pictures
  received」), never as a line with nothing in it.
- **Anything forwarded is prefixed with who it came from,** as the chat service hands it over.
- **A voice note is heard before it reaches the round.** Once its recording stands, the receiver hands the saved
  file to the listening tool (`ear/listen`, through the tool host) and keeps what was heard, how long it ran and whether
  it could be heard on the message's row. The round reads it as a voice message with its length and its transcript;
  a recording that could not be heard is one line saying so, never silence. The console shows the transcript under
  the player. A voice note still being gathered is heard when its file comes. A row left saying its hearing failed
  is heard again when the room's lines are mended, the recording the store keeps asked of the same tool (「The
  archive」).
- **A signed-in person acts on a message from the console** as the agents do on the record: reacts, pins, edits
  and deletes their own, and sends a sticker of the record's set (`docs/api.md`, 「Messages」); a room's pinned
  messages are listed newest pin first. An edit or a delete of an agent's message goes to each chat service through
  the account that sent it, which alone may change it: the agent's own account where it holds one there, the
  service's own otherwise, whoever asked from the console.
- **An account forwards a message from the console** into another room: a copy kept there as the forwarding
  account's, a call naming no account refused, marked as forwarded with where it came from and who said it,
  carried out on that room's own road and waking nobody
  (`docs/api.md`, 「Sends」). A picture the message stores is kept again under the copy, so the copy shows and
  reads as a picture wherever the original does, and goes to the room's other providers as a picture with the
  message's words as its caption; a picture whose file is no longer there leaves the copy with the words alone.
- **An edit (`POST /edited`) changes the archived text in place and wakes nobody.**
- **A message kept in a room goes to each of the room's other chat providers** (`docs/receiver.md`, 「A room's
  chat providers」); a message read back from a room's past goes nowhere.

## What an agent can send back

- **Words go into a room only as a `say` of the agent's own round.** The round's send text goes out as no message: it stands in the round log alone, and
  every round ends as a silent one does, its read mark kept and its room answered. A `say` of the working
  round puts its words into the room it names, its own or another the agent answers, through that room's
  gates, and everything that follows the room's answer going out follows that send: the room's window, its
  situation note, the sent event, the hand to the receiver and the relays waiting on the round's orders. The
  summary of a notice round is no part of a `say`: the round keeps the last line it sent into its own room
  and asks the session for the summary at its end, before it lets the room go. A line is pinned to the
  message the call names and, where it names none, to no message; an answer folded where its road's dialect
  folds (`docs/wake.md`, 「Folds」).
- **Each send is an entry of the send tool** (`docs/chat-mcp.md`), and some are a noun of the receiver's command
  line (docs/boundary-api.md, 「The unit command」). A send holding no words is carried in the agent's own round,
  into any room the agent answers, and anything asked from outside that round is handed to the room's supervisor
  (「Words handed to the room's supervisor」):
  - a photo, or several as one album, with no caption (`photo`; `bmo photo`);
  - a file from this machine, or several as one album, with no caption (`file`);
  - an emoji reaction (`react`; `bmo react`, allowed in restricted runs too);
  - one of its own stickers (`sticker`; `bmo sticker`, from the sticker set the deployment names, picked by
    feeling emoji, allowed in restricted runs too, archived like a received sticker);
  - a pinned message (`pin`; `bmo pin`, the owner's alone by the session's judgement);
  - a fair draw and its room line (`random_draw`; `bmo draw draw`, `docs/random-draw.md`).
- **A line, a spoken talk, a voice note, words said aloud and a caption are words.** `say` (`bmo room say`),
  `voice`, `speak`, and a `photo` or `file` naming a `caption` go straight into the room the agent's own
  round works in or any other room the agent answers; asked for another supervisor's room, they are handed
  to that supervisor (「Words handed to the room's supervisor」). A spoken talk (`bmo talk --voice`, the act
  `talk`) is asked by its words alone and is handed.
- **`speak` says the agent's own words aloud.** In the agent's own round its words go out as a voice note in the
  agent's own voice, the same send every other `say` makes, and in a room whose own road is the record the
  words stand first and the sound joins them (`docs/voiced-notices.md`, 「An answer said aloud」); asked outside its round it is handed like any other words.
- **A send asks the room's road first:** the road it names (`via`), and where it names none the road the round is
  read on in the round's own room and the room's own road in any other; a road that does not answer in the room
  gives way to the room's own. Then the agent whose round it is, which sends only into a room it answers and only
  where its role gives sending; and whether the road performs the verb at all, as its chat service's capabilities
  declare. A refusal is the road's one sentence, and nothing is sent.
- **Every send goes through bmo-chat-client** to the chat service the room's road names (`POST /send`,
  `POST /media`), in the words' form the dialect of that chat service reads (`POST /dialect/read`).
- **A send that puts a message in the room is kept in the room's record as the words of the agent it went out
  as,** whichever road carried it, the road's own voice where no agent's round asked it. It is kept once the road
  has answered, under the number the road gave the message (`docs/unified-bmo.md`, 「The cases」), the record's
  own number where the road is the record or gave none, filed under the number the room's road gave the agent
  where it numbered it and under who the agent is in the room otherwise, with the agent named. Its words are what
  the record keeps of a send: a line as it stands, a picture under its caption, a file, a sound and a voice note
  under the marks the policy keeps them with. It goes on to the room's other providers as every kept message
  does. A reaction, a pin, an edit or a delete puts no message in the room, and a send of which nothing went out
  keeps nothing.
- **On the record, a room's road of its own, the record keeps every act on its messages,** and the console is the
  reader: a reaction stands in the message's reactions under who put it there, one to a reactor, an empty emoji
  taking that reactor's off; a pin stands as the moment it was pinned, taken off by an unpin; an edit stands as the
  new words and the moment they changed; a delete keeps the message in its place in the room's line with its words
  cleared and the moment it went; a sticker is a message of its own, its kind `sticker`, its words the sticker's
  emoji, and its picture where the deployment holds one. Each tells the room's screens with `message.changed`, and
  each goes on to the room's other providers wherever the message stands under a number of the provider's own,
  as a kept message does (`docs/receiver.md`, 「A room's chat providers」). An act carried in a voice the provider
  refuses it in goes again in the voice the provider answers the room by, where that is another voice and the
  provider does not read the room in the owner's account alone. An act that does not go is never passed over
  without a word: each provider that holds no number for the message, that stands under no chat service, or that
  turns the act down in every voice it has for the room is named as not carried, in the service's log and — where
  the act came from the console — in the answer's `notCarried` (`docs/api.md`, 「Messages」). The record keeps such
  an act as it keeps any other, and the room's screens are told of it the same way.
- **A chat service's word of what happened to a message on its platform is kept the same way** (bmo-chat's
  `docs/contract.md`, 「The receiving side, as a provider sees it」): a reaction change stands in the message's
  reactions, each person it lists under their number, or under the provider's key where it names the account
  itself, taking the first emoji listed for them or none, and where the change is the message's whole set, every
  other reactor's taken off; a message deleted on the platform keeps its place and its words, marked with the
  moment it went, so the console can still open it. Each tells the room's screens with `message.changed`. A
  reaction change for a message the room does not hold is answered `not-found`, and a deletion passes over one.
- **Everyday conversation is answered with a sticker** (a greeting, a joke, small talk, a remark that only wants a
  nod) when one of the set fits, sending it and saying no words after it; words are for questions, errands and
  reports.

## A working round's thinking

- **A working round's thinking is shown in the round's picture and never sent as a message.** The picture of a
  supervisor's round working in the owner's private chat carries the last thinking block its run wrote, as
  `thinking` (`docs/receiver.md`, 「The event stream」): the block as it stands, in its own language and
  untranslated, cut at the policy's ceiling with an ellipsis marking the cut (`chat-round.toml`, `[thinking]`). A newer block takes its place, and it goes with the picture when the round ends: no room's record keeps it.
- **Only a round in the owner's private chat carries it.** Thinking can quote private or other-room material and a
  group room holds other people, so the picture of a round in any other room carries none.
- **A message of kind `thinking` is no part of a room's conversation.** Where a room's record holds one, the room
  is shown it and no round is handed it: the room's recent messages as a round, a situation note or a keepalive's
  touch reads them leave it out, it is none of the unread messages an agent's book is handed, and it never counts
  as the agent having answered what the room said. Nothing the receiver sends is of that kind.

## Words handed to the room's supervisor

Every message a room receives comes from that room's supervisor, the one that answers it. The agent's own round
says its words straight into the room its round works in or any other room the agent answers; anything else that
wants something said in a room — words for another supervisor's room, or a send from outside a round — hands them to
that room's supervisor, whose round there takes them up, or lets them go.

- **A send is carried only in its supervisor's own round, and only where it holds no words.** `POST /sends`
  carries an act as asked where its asker names an agent, no job asks it, that agent has a round working at that
  moment in the room that set the send off (the asker's `by`, `chat:<room>`), and the act holds no words: a
  picture or a file with no caption, a reaction, a pin, a sticker or a fair draw. Those are carried in the round's
  own send, where the send tool's entries and the shell verbs of that round run, into that room or another room
  the agent answers.
- **Words asked by the agent's own round for the room its round works in go straight there.** A line, a voice note,
  words said aloud, or a picture or a file with a caption, asked in the agent's own round for the room its round
  works in, goes out through the round's own gates and carries the round's name, its road and the message it
  answers.
- **Words for a room the same agent answers go straight there.** The same acts asked in the agent's own round for
  another room it answers go out at once through that room's own gates. A `reply` asked with them does nothing: that
  room's answer reaches the agent as the room's words. Only another supervisor's room is handed, as below.
- **Nor is a quiet round.** A round no room's words opened that holds only agent-only rows refuses a send its agent
  asks into that room, `quiet` (`docs/bmo-window.md`, 「Quiet instruction」).
- **Nor is one past words its round has not read.** A `say`, `speak`, `voice`, `photo` or `file` the round puts
  straight into a room is judged once, right before it goes: where a person said words there that the round's
  program has not read, nothing goes and nothing is recorded, and the call is refused `new-words` with their lines.
  Words the receiver still holds or a push is carrying are waited for up to `settle_ms`. Unread are the words the
  receiver held as the send was asked, those that came after it was asked, and words pushed in that stand queued
  in the program, as the agency names them. A word a push was already carrying as the send was asked holds it only
  where it stands queued in the same way, save a live talk's line, which holds it: that one is pushed to be read
  at once, so the send was written without it. A send asked after a live line went in was written past it, and is
  held by it only while it still stands queued. Other rooms' words, agents' lines, a live talk's sounds and quiet
  instructions do not count. A room's sends are held at most `limit` times in a row for new words; words already
  told hold another call only while they stand unread and for `again_ms`. An agency that does not answer in
  `ask_ms` names none (`chat-round.toml`, `[unread]`).
- **Every other send is handed over, and nothing reaches the room on that call.** A command at a shell, a job's
  run, a worker, a runner, a unit's own process, a script or a round's tool call that failed over to the shell asks
  the same route, and the receiver queues a quiet instruction marked as words handed to the supervisor and
  carrying what was asked as data: who handed it, the command or unit it came through where the asker names one
  (`from`), the room, the act and its arguments (the words, the pictures, the files, the voice note, the spoken
  talk, the reaction, the pin, the sticker or the draw) and the road it named. The rule the marker stands for
  stands in the room's block. The asker is answered with one line naming the agent it was handed to, and the
  instruction's number as `handed`.
- **Who it is handed to:** the asker's own agent where that agent answers the room (its shell outside its
  round, a process of its own past its round), and the room's voice otherwise — words handed to a room the
  same agent answers therefore reach that agent's own session there, which takes them up in its own round
  (`docs/voiced-notices.md`, 「The rule」).
- **The supervisor says it in its own round.** The instruction is an order of the sort `handed`, queued for
  the room the words are for and on the road the asker named; it opens a round there and never rides. The
  supervisor says the handed words with its own `say`, in its own words and voice, as its rule for handed
  lines says (the agency's chat manual): it relays them as they stand, rephrases them, pins them as a
  reply, or judges them not worth saying and says nothing. A spoken talk and a voice note handed are said
  as words in that line. A picture or a file handed goes out through the `photo` or `file` entry with no caption,
  and the caption's words are said with `say`.
- **An answer wanted back is armed when the line goes out.** A line asked with `reply` from a round of another
  room (the asker's `by`) names that room as the one waiting. Once the round carrying the order sends its message,
  the room it went to is armed to relay its next answer to the waiting room as a quiet instruction (sort `relay`,
  `docs/bmo-window.md`, 「Quiet instruction」); a round that sends nothing arms nothing, and a waiting room that has
  already asked the most rooms one room may ask within the stretch arms no more.
- **A person's own words are not handed:** what a person puts in a room from the console, forwards there or does
  to a message is their own (`docs/receiver.md`, 「Words from the console」), and a line the receiver says as the service
  is the system's own (`docs/voiced-notices.md`, 「System notices」 and 「Lines that stay fixed」).

## Typing

- **The typing state is shown only while a line is actually on its way to the room.**
- **A round shows typing from the moment a `say` of it starts its send,** through the send, whether the round read
  new messages or carries only a quiet instruction, and a round that sends nothing never shows it at all.
- **Nothing shows it** in a room whose round the rest's gate holds back, before the provider has answered again
  after an outage, or while that room's compaction is in progress, and a round of a console talk never moves a
  room's typing state.
- **The typing state is put out when the `say`'s send ends, whether it went out or failed,** and stays off when a
  round has ended, answered or failed, or the room is forgotten, so a round that stalls or crashes leaves no mark
  standing. A chat service's typing state fades after a few seconds, so it is renewed every four while on, one
  renewal per room however often it is asked for; a failure to send the state never touches the round.
- **The console's stream tells the same moments** as the answerer's `typing` mark in the room, on when the room is
  first shown typing and off when it stops (`docs/receiver.md`, 「Typing and presence」).

## Read counts

- **Every message keeps how many people other than its sender have read it,** as each chat service of its room
  tells it on `POST /chat/read-changes` (bmo-chat's `docs/contract.md`, 「Read counts」). Each service turns its
  platform's own way into that one count, an unread count taken from the room's people among them, so nothing here
  reads a platform's way.
- **A service's newest count stands over its last,** kept beside the message by the service that told it; a message
  carried to a service is found by the number that service gave its copy, and one the room does not hold is passed
  over.
- **A count counts while the service of its room tells reads:** only a service of the room that declares
  `readCounts` now is counted, so a count a service told before it stopped declaring them counts for nothing,
  though the record keeps the last one it told.
- **A room of one person and one supervisor (`personAndSupervisor`, `docs/api.md`, 「Rooms」) is counted on the
  receiver's own mark alone:** the moment one of the room's messages is handed to the agent's session — pushed into
  its working send, or carried into the send that opens the round once the program is seen to take it — the record
  counts the message read by one, kept under the record's own key, and no chat service of the room is counted there.
  A mark once put stands through a round that later fails: the message was delivered. A group room keeps counting
  what its services tell.
- **A message's count is every read teller's counted together** — the telling services, or the record's own mark in
  a room of one person and one supervisor — and none where none of them tells one: a room whose tellers tell no
  reads leaves its messages with none, never nought. It is no message and no act: it wakes nobody, moves no read
  marker and stands in no round, and a change of it is told on the stream as the message's `message.changed`.
- **The console colours its sent mark by it:** a message of this side that one person or more has read shows its
  mark read.

## Read marker

- **The receiver records, per chat, the id of the last message an agent has finished answering.**
- **The marker advances only when a conversation ends,** so a run killed mid-answer leaves its messages unread.
- **A round that failed leaves its words unread.** A round whose message no send put into the room is such a
  round (`docs/wake.md`, 「The room's queue and the round」). A round that failed for anything but a stop asked
  of it puts the marker back where it stood before the round, and the words it took, with those that came in while it
  worked, wait for the room's next round, and the service says once which words have started waiting. They are that
  round's new messages, so the round stands under them as the failed one did: its speakers, its reference, its
  reply and what the owner is owed. Only a failure the agency answered is counted on them, and words counted the
  round policy's `failure_limit` times are left read with the round that failed last; the words that came in while
  that round worked never stood in a round of their own, so they wait for the next at a count below the limit.
  Where a counted failure leaves words waiting and no row of the agent waits in the room to open their next round —
  the failure order among them — the lane opens that round itself once the repeat window has passed, and says so;
  a send refused because the session is in another send is no failure, since the round waits for that
  send and sends its own again (`docs/bmo-window.md`, 「Every road into the agent」). They are kept by the running service alone:
  after a restart the backlog finds them unread.
- **Words a replaced session left unanswered are the fresh session's.** Where the agent's one session is replaced
  or handed off, the words it never answered — given back by a failed round, buffered for a round still to come,
  or arrived while the handover held the agent's round — go to the fresh session's first send in their room as
  its new messages, right behind the handoff note, and the failures the old session counted on them are cleared
  (`docs/unified-bmo.md`, 「Replacing the session」).
- **A line of a live talk stands in that line by when it was written down,** since its time is its sound's: wherever
  one of two lines compared is one, the later written is the later, though it shows earlier.
- **It only ever moves forward in the room's line:** a conversation handed older words after newer ones still marks
  the newest it read.
- **The brain's read marks are another record:** one per agent and message, kept for its recollectors, and
  never moved by a conversation.

## Backlog

- **On start-up the receiver reads the unread lines of every room it listens to:** the lines after the room's
  read mark, leaving out those the record keeps as an agent's line — every answerer of the room's, whichever
  number it stands under and whichever account carried it (`docs/messages.md`, 「The archive」) — and those of a
  muted sender. Which road reaches the room, and what that road's screen shows, is no part of it.
- **An agent is served from the first unread line that wakes it.** For each agent the room designates, the first
  of those lines that wakes it by the one rule a message is judged by (`docs/wake.md`), judged as the scan runs,
  and sent within the policy's while (`chat-round.toml`, `[backlog]`, `within_minutes`, six hours), opens its
  round. The round takes that line and every unread line after it, as a live round takes the words that came after
  the call that woke it, so the words a round cut by the restart held are handed again whole. A line older than
  the while wakes nothing, so a restart never answers a call gone cold, and the lines before the first waking one
  open no round: they are read once a round's read mark passes them.
- **The same scan runs as a rest lifts** (`docs/receiver.md`, 「Where it stands」): no room is read past the words
  the rest held, and each agent is served from the first unread line that wakes it, sent since the rest first held
  a word however long ago that was, or within the policy's while where that reaches further back. A room whose
  agent kept answering on a road the rest did not close holds nothing unread, so it is not served again.
- **Rooms are served one at a time, in room order:** the next room waits until this room's rounds have gone out
  and its read mark stands at the last line handed, or until the room holds nothing more to answer for any agent
  served.
- **The scan runs a few seconds after the chat services report ready,** so the messages a chat service held while
  the receiver was down are archived first and answered in the same pass. A message still waiting in its room's
  queue when the receiver stopped is one of them, since it was archived before it queued.
- **A chat already talking when the scan runs is not passed over** (most often the round that says the agent is
  back, which reads no message as its own to answer): its unread messages are handed into that talk as new
  messages, and one the talk already holds is not taken twice.
- **A line the service itself put in the room is handed as the record holds it, and is nobody speaking.** The
  going-down notice a stop left (`docs/voiced-notices.md`, 「System notices」) stands after the read mark like any
  line, so it reaches the round after the restart as a new message; it gives the agent the room as it stands,
  and does not make that round one somebody spoke in (`docs/voiced-notices.md`, 「The summary of a notice
  round」).
- **A chat with no marker yet is marked as read up to its newest message instead,** so old history is never
  replayed.
- **Messages already answered are ignored when a chat service hands them over again.**
