# The receiver

What the receiver is, what it carries, and how it stands among the units around it.

## Where it stands

```mermaid
flowchart TD
  CS[Chat services<br/>through bmo-chat] -->|POST /message, /attachment, /edited, /gathered| Rx[Receiver: rooms, wake, roads]
  Console[Console] -->|an account's words, members, reads| Rx
  Rx --> DB[(The receiver's database)]
  Rx --> Conv[The one runner:<br/>each agent's conversations]
  Pass[The instruction pass] --> Conv
  Job[bmo-job] -->|POST /instructions, /rooms/{roomId}/notices, /talks| Pass
  Conv -->|the envelope| Gate[the gate]
  Conv -->|POST /sessions/{sessionId}/messages| Agency[the agency]
  Agency -->|session.changed and its other events| Conv
  Conv -->|answers, through bmo-chat-client| CS
  Rx -->|GET /events, GET /live| Screens[Console screens]
```

- **One receiver.** It stands where its configuration names its database, the owner and the default answerer; without
  the owner it stands no receiver and says so on its output.
- **What it carries:**
  - the judgement of a message: whether the room is listened to; the owner's commands (allow, shut, pictures,
    mute, the two notices) with their acknowledgements queued as voiced notices; the
    message kept with the room's title; an agent's own words and a message already read stopped there; an edit
    written in place;
  - the wake: which designated agents of the room a message wakes, by the one rule (`docs/wake.md`), with
    everything that stops a message before it:
    - the owner's answer to a job's open question in the owner's private chat, handed to bmo-job;
    - the rest's gate, read off the agency's rest (`GET /rest`, and `GET /supervisors/{supervisorName}/road`
      for a round the rest closes);
    - the read mark and a mute;
    - the window each agent keeps in the room, and the one a call opens for it;
    - the files a person posted just before the words of theirs that woke the default answerer;
  - the conversations (`docs/wake.md`, `docs/bmo-window.md`): each room's queue, rounds and window, the
    round's send on the agent's session with the room's words and the quiet instructions that arrive while it
    works pushed into it (`docs/instruction.md`), the lines the agent says in it sent on the road the round
    answers on with the room shown typing meanwhile, the fold, the failure orders and the cache warmer's touch;
    each line sent is handed back to the receiver like any word filed in the room;
  - the instruction pass over every agent's rows (`docs/bmo-window.md`, 「The agent's queue」): each row handed to
    its room's conversation on the tick and at once where a row was queued, cold wakes paced, the rows that ride
    a round handed to it as it starts, and, as the receiver starts, every row a stopped round left handed and
    unsettled made pending again;
  - the rest's telling (`docs/voiced-notices.md`, 「Rest and a run's fall」): a usage limit and its lifting said in the
    rooms they concern, in a task of its own that nothing else waits for;
  - the restart (`docs/voiced-notices.md`, 「What each path says」): a rest lifted past its end, the words it held
    in every room, the owner's private chat among them, answered after it as a backlog (`docs/messages.md`,
    「Backlog」); and, as the receiver starts, the owner's back notice with the deployment's unit, commit,
    subject, item and what it cut, then the words a restart left unread handed, by the backlog's rule
    (`docs/messages.md`, 「Backlog」), to the agents they wake, one room at a time and in room order, the room's
    read mark advancing as its round goes out; a room with nothing waiting is not served, and a line already
    served is not served again;
  - the slots of the agency's double role a store still keeps (`double_slots`), read as the receiver starts,
    before the migration that drops their table, and each given back once by its key with the agency's owner
    release (`docs/boundary-api.md`), so nothing stays held at the agency for a round no process follows; a key
    the agency does not take is named in the log and not kept;
  - the console's talks about an item and a document (`POST /talks`), each one a round of the owner's chat on the default
    answerer's session;
  - the one runner: each woken agent's rounds in its conversations, every supervisor's alike, a room keeping a
    program of its own on a lane of its own (`docs/unified-bmo.md`, 「A room with a program of its own」),
    every agent's rows of the instruction pass, and the words the room sessions left untaken taken up as the
    receiver starts, each answer handed back to the receiver like any word filed in the room;
  - the console's road in (「Console rooms and accounts」 below): an account's words and files said in a room
    (`POST /rooms/{roomId}/words`, `POST /rooms/{roomId}/word-files`, the second with `voice` for a recording),
    the owner's as anyone's, a room's members by account, and the sender each account's words stand under;
  - the delivery of every kept message to the room's chat providers (「A room's chat providers」 below);
  - the words' form of its own sends: the scaffolding guard, the dash net, and the words handed to the room's chat
    service in the form its dialect reads; refused where nothing but scaffolding is left;
  - the going-down line said to the owner as it stops (`docs/voiced-notices.md`, 「System notices」);
  - the event stream and the live board (「The event stream」 below).
- **What it does not carry:** a chat service's platform (its reading, its sending, its gathering of files and its
  numbering are the chat service's, behind bmo-chat), the agent sessions and the road each supervisor stands on
  (the agency's), the gate stage (the gate's), the memories and digests (the brain's), reminders, waits and watches (the wait tool's,
  run through bmo-cli's `bmo use`, `docs/reminders.md`), the job queue (bmo-job's), the accounts (the web unit's), the voice (the voice
  unit's), and the keepalive pass (the cache warmer's).
- **A woken agent's round is its conversations' own:** the message goes into its room's queue with the files
  leading up to it ahead of it, opening the window where its ground does. A round the rest's gate closed is taken
  only where the agent is pinned to a provider the rest does not close, or the agency answers that the
  supervisor's one road takes a send now. A room's silence under the rest is judged by that same road, the
  answering agent's own: a room a supervisor on an open road answers stays open while the default answerer's
  road rests. The owner's private chat is held the same way: while the rest closes its answerer's road his
  words, from a chat service or the screen, go into no round, so no round fails and no failure order is raised,
  and they wait unread until the rest lifts. A
  message read through somebody else's account, or by a read mode its chat service declares answers cannot be
  pinned to, goes in as read through a reader, so no answer is aimed at it. The owner's words from the screen go
  into the owner's conversation the same way, opening nothing.
- **Another unit reaches the conversations through the instruction pass alone:** a row it queues is delivered as
  any is.
- **A row queued for an agent that no longer answers its room goes to the room's voice:** a run's ending whose
  asker was taken off the room or rests is queued for the agent that speaks for the room (`docs/api.md`,
  「Instructions」), so the result is told in the room's own voice. A job's status notice is the exception: it
  follows the supervisor that ordered its item to a room that supervisor answers, else to its owner account's
  private room; a name no supervisor is registered under is read as the default answerer's (`docs/api.md`,
  「Instructions」). A row whose agent stops answering after it was queued is let go by the pass, as every row no
  send could take.

## The one hard rule

- **A chat service's key may be stored, logged, shown and looked up. It may never be compared to a literal.**
- Allowed: kept on a message row, written to the log, shown on a console screen, handed to bmo-chat-client to reach
  that service.
- Forbidden: a comparison against any service's key anywhere in the receiver, and equally a chat-number range test
  or a message id sign test standing in for one.
- **Every difference is asked of the declaration instead** (`GET /declaration` and the room routes): the
  capabilities, the read modes, the dialect, the numbering, who the agent is in this room, whether this room is
  the owner's private chat, whose one-to-one with the agent it is, whether the service lists its account's rooms
  and whether it answers in the account of the person it reads.
- **A screen follows the same rule:** what the receiver answers a screen about a provider is read off its
  declaration, so a screen offers each provider what it declares and branches on no provider's name either.
- The reason is the cost of the next chat service. A comparison to a literal is a branch somebody has to find and
  extend; a question asked of the declaration answers itself for a service that did not exist when the question
  was written.

## A room's chat providers

- **A chat service that refuses the connection is skipped at once for the round.** Its client offers the request
  once, the receiver logs the failure once, and the round goes on to the room's other roads; a service that is
  live but slow is still waited on. A road that is down is not waited on until it listens, as other units' calls
  are.

- **A room is on one or more chat providers, and which is one setting of the room's registration.** A provider is
  a road a room's messages come and go on, and the setting says both ways which: whether a messenger's messages
  for the room are taken, and whether what is said in the room goes out to that messenger. Every room stands in
  the web console whatever its providers, since the console reads the archive. each chat service the configuration lists, and the room's record, the
  road the receiver keeps itself, which is the web console's, since the console reads the archive. Each is named
  by its key, as the record's stands in the policy and a chat service's in the configuration; nothing here names
  one provider apart from the others.
- **The list is read over `GET /rooms/{roomId}/providers` and set over its `PUT`** (`docs/api.md`, 「Rooms」). A room
  whose list was never set is on every provider that has handed it a message or kept one in it, in the order
  each first did, and on the chat service that says the room is its own, so a room stands where it stood until
  its list is set. A list that cannot be read is not a list never set: every question about the room's road answers an error
  naming the room and the cause, a request about it is answered with that error, and a background pass logs it and
  does nothing for the room until the list reads.
- **An added room's chat service is fixed as it is added.** Adding sets its list to the chat service it was chosen
  on and the record (「Adding a room」), and the list stays so while the room stands added: a `PUT` of an added
  room's list is refused 409 `providers-fixed` and nothing is written. Which chat service carries a room is chosen
  only by adding it.
- **Every message kept in a room goes to each of the room's providers,** whoever said it and whichever road it
  came in on: a person's words a chat service handed over, the owner's words from the console, an agent's
  answer, a line the receiver says itself. The rule is the same in every room and turns on nothing but the list.
  - A provider the message already stands on is not handed it again: the road it came in on, and the road a
    line of the receiver's went out on, under whose number the record keeps it. The record holds every kept
    message by being the archive, so it is never sent anything.
  - Every other provider on the list is handed the message through its own `POST /sends`, as the words or the
    files the message carried, the caption with the first file, answering the message it answers where that
    message stands on that provider under a number of the provider's own.
  - **A person's own words go out in the account of the person who said them,** whatever supervisors the room
    names: in `human-reader`, the chat protocol's voice for a person's own words, naming their account, never one
    read from the room's leaders. Words said in the console go as 「An account's words on a messenger」 below says.
    Words a chat service handed over go the same way where the web unit links their sender to an account: the
    owner's always, and another person's on a provider they set a messenger account on (「A person's messenger
    account」). Any other message goes in the voice the provider answers the room by.
  - **An agent speaks only in an account of its own or in the messenger account of the person who owns it;** no
    agent's words go out in another agent's account or in another person's. One rule decides it for every send an
    agent speaks, an answer of its round, a line its tools put in the room and its typing mark alike, and it reads
    what the agent's registration holds, never which agent it is:
    - an agent holding, as the agency registers it, the account the service answers the room by (the room's
      `identity` on that service) speaks in the service's own voice there, the voice the provider answers the
      room by below;
    - an agent holding an account on the service that stands among the room's members (`docs/wake.md`, 「Who
      reaches the session」) speaks through it, the send naming the agent as its `speaker`; a send the service
      refuses in that account stays unsent, its refusal saying the account was turned down, and goes in no other
      account;
    - every other send an agent speaks goes in `human-avatar`, behind the agent's name tag, naming the account the
      agency registers as the agent's owner (`ownerAccount`): the words go out in that person's messenger account
      on the service (「A person's messenger account」), so the owner's own account carries only the owner's own
      agents. This holds only where the room's avatar switch is on (「A room's avatar switch」); where it is off,
      the agent has no voice there. A service whose `human-avatar` mode does not stand active, or whose answer for the room states modes
      without it, refuses that send with its reason, and nothing goes out in another account instead;
    - an agent that has none of these, no account of its own there and no `ownerAccount`, has no voice in the room:
      its sends are refused saying so.
    An agent whose words could go out in no account a room's services take cannot be called into the room: its
    words wake it nowhere there (`docs/wake.md`, 「Who reaches the session」), and the room's answerers say why
    (`docs/api.md`, 「Rooms」, `voice` and `ownerVoice`).
  - The voice a provider answers a room by is the one a send speaking as no agent goes in, a line the receiver
    says itself, a typing indicator or a message carried, and the one an act refused in the voice named is tried
    again in: the service's own account's, held by the agent registered with it, where the service's answer for
    the room states modes; where it states none, `human-avatar` where the service's declaration holds exactly one mode active and that
    mode is `human-avatar`, the one voice the service stands on; and none otherwise, the send naming no voice
    and the service answering in its own. `human-avatar` is that voice only where the room's avatar switch is on;
    where it is off, the voice is none. A voice the send names, the owner's own among them, stands above it.
    The owner's own voice, `human-reader`, is never the voice a room is answered by, even where it is the one mode
    a service has active: it goes on a person's own words alone, and a send in it is the one a read-only room takes
    (「A read-only room」).
  - Every send the receiver makes to a chat service names the account it goes out in, as `accountId` (bmo-chat's
    `docs/contract.md`, 「The account a call is for」). A person's own words and acts name that person's account, and
    an agent's send in `human-avatar` its owner's, as above; a `human-reader` send whose person's account is not
    known names none. Every other send takes it from the room's leaders, the accounts that own a supervisor
    the room names (`docs/api.md`, 「Rooms」): the account of the supervisor the send speaks as where that
    supervisor is one of them, else the one leader of a room that has exactly one; a room with no leader, or
    with several and a send that speaks as none of theirs, names no account, and the service sends in its own.
    The leaders are read as the agency's list of agents is kept (「What is kept for a moment」); where that list
    cannot be read, the send names no account.
  - Every send an agent makes, an answer of its round or a line its tools put in the room, hands the chat service
    the agent's name tag as its `prefix`, a line break after it, so the tag stands on its own line and the words
    start on the next: the tag its registration names, else the policy's default made of its label (`roads.toml`,
    `[name_tag]`), `🤖 <label>`. A service puts it before the words only where they go out in a person's own
    account, the agent's owner's (bmo-chat's `docs/contract.md`, 「Sends」), so a reader of the room
    tells the agent's words from that person's; a send naming its own prefix keeps it. Every chat service marks a
    person's account's words this one way, from the send's `prefix` alone, and hands a line it reads back with the tag on;
    the record keeps the words without it and names the agent by it (`docs/messages.md`, 「The archive」).
  - Each send carries a `tag`, and the number the provider gave it is kept beside the message. A message a
    provider hands over that is the echo of such a send, by its tag or by that number, is the message already
    kept: it is answered as held, kept no second time and wakes nobody. A send the provider answered no number for
    stands from its tagged echo on under the number the echo carries, so an edit, a deletion, a pin or a reaction of
    that message reaches it there.
  - A provider may hand an echo over before the send has answered with its number. A line that could be such an
    echo, one of the agent's own or one holding the words of a send still on its way, waits for the number
    (`roads.toml`, `[echo]`); any other line is taken at once. A copy kept because the send outlasted the wait is
    folded into the message once both stand: what names the copy names the message, the copy goes, and nothing is
    asked of the provider.
  - A message a provider hands over that answers its copy of a message kept under another number, by the number
    the provider gave the copy, answers the kept message: it is kept naming the number the room keeps that message
    under, and is read, woken on and carried on as a reply to it.
  - A provider that refuses or does not answer leaves the message kept as it is. Where the message was said on this
    side, why each service did not take it is kept beside it (`message_undelivered`), the room's screens are told with
    `message-changed`, and the message is answered with it (`docs/api.md`, 「Messages」), so whoever wrote it reads
    that it did not go and why. So is a message of a room no road of which carries words. A message a chat service
    handed over went where its writer wrote it, so a further service that does not take it is said in the journal
    alone. A console account's message that did not go is sent again (「Sending again」).
- **A chosen list rules both directions.** A message a chat service hands over for a room whose chosen list does
  not name that service is not taken: it is not kept, wakes nobody and is not answered, and the journal says so
  once for the room and the service. Nothing of the room goes out on a chat service the list does not name: no
  answer, no send, no line the receiver says itself, no notice and no picture.
- **A chosen list names the room's own road: its first provider.** A round whose words came in on a road the list
  names answers on that road; every other answer, every send that names no road or one the list does not name,
  and every line nobody asked for goes on the room's own road. Where a room has chosen its list, neither whether a
  road shows the room's whole line nor whether a chat service reaches the room beyond its own rooms is read for
  it: the list alone decides.
- **A room on the record alone** reaches no messenger: what is said there stands in the archive and the console,
  whether or not a chat service holds the room. A room whose list names the record alone is such a room; so is a
  room no chat service holds and whose list was never chosen, where the receiver numbered it on the record or
  keeps messages of it: an agent's console room is born with the record as its one provider.
- **No chat service is asked of a room the record holds alone by its own rows:** one whose chosen list names no
  chat service the configuration lists, or one whose list was never chosen and whose number the record gave. What
  such a room is comes from its record, whether every chat service is up or down: it is a one-to-one only where it
  is a private room the record keeps, with its owner account's record identity (「Console rooms and accounts」 below), the agent's words there
  stand under no number of a road's, no road reads it in the owner's account, and its own road is the record. Its
  words are kept and wake its answerers by the one rule every room's words are judged by (`docs/wake.md`). Every
  other room's facts are asked of the chat services that may hold it.
- **A list set on a room never added rules from then on:** a messenger taken off it has its messages for the room
  no longer taken and is sent nothing of it, and one put back has its messages taken again and every message kept
  from then on carried to it. Nothing else of the room changes, its record and its registration among them.

## Sending again

A console account's message said on this side is sent again where a chat service does not take it. No other
message is: not an agent's words, a federated room's copy or a message a chat service handed over. The two lines of
a usage limit are sent again by a clock of their own (`docs/voiced-notices.md`, 「Rest and a run's fall」), on the
same judgement of what a try came to.

- **Kept before it goes.** Before the first try each chat service of the room has a row on the message
  (`message_undelivered`) holding what is to go, its files linked or copied under `resends/`, since a form's files
  go with the request. The row goes where the message went, and no reader is told of a first try still out.
- **What a try came to** is one of three. *Certainly not sent*: the service could not be connected to, answered
  `not-ready`, or what the receiver needed before sending could not be read. *Refused*: any other refusal. *Unknown*:
  `failed`, `upstream-failed`, an answer with no code or one that does not read, or a connection that broke.
- **Only what certainly did not go is tried by itself**, after each of the waits of `policy/resends.toml` in turn;
  after the last, and on a refusal or an unknown, the row is `held` for its writer. `account-unavailable` is a
  refusal: a try on an account signed out would have the service ask for its login again.
- **In order.** The messages of one account waiting for one messenger of one room go in the order they were said,
  a new one stands behind them, and a try that certainly did not go stops the rest. The waits are each message's own.
- **The same send.** A try uses the delivery row, and so the tag, of the first, and a part that went is not sent
  again. A later try says the words the message was edited to; a deleted message is not sent, and an archived
  room's is held. Where the room's chosen list no longer names the messenger, the row goes.
- **Heard back.** A send that comes back under its tag went: with nothing left to send the row goes, and of files
  any part never started is sent.
- **Asked for.** `POST /rooms/{roomId}/messages/{messageId}/resends` tries the writer's held rows again. Where the
  try before got no answer, only a service that knows a send again by its tag keeps it from arriving twice.
- **Over a stop.** A stopping service takes up no new try and waits for those under way. At the next start, before
  it answers, a row left `sending` is held where one of its sends may have gone and waits otherwise, and a folder no
  row names is removed.

## A person's messenger account

- **A call that acts in a person's own account carries the messenger account they set on that chat service**
  (bmo-chat's `docs/contract.md`, 「The account a call is for」): the person's setting `chat.<service>.account` on
  the web unit's delegation chain, their own sign-in or the account signed in on one of their nodes (the web unit's
  `docs/accounts.md`, 「A person's messenger accounts」), handed as `messengerAccount`. The calls that act in a
  person's own account are a send in a person's voice, `human-reader` or `human-avatar`, that names the person's
  account and no speaker of its own, a listing of the person's contacts and a conversation started for them; a send
  in the service's own voice, or one an agent's own account speaks, carries none.
- **It is read afresh for each such call and kept nowhere.** A person who set none, a setting no unit declares and a
  person the chain does not hold hand nothing, so the call names the person's account alone, and a service that
  attaches people's accounts refuses it rather than act in its own account or in another person's. A setting
  that cannot be read stops the call, which fails saying why, so no call meant for a person's own account goes out
  in another. A listing or a start a caller asks for carries the setting the person set, never one the caller
  names.
- **Everyone's account is read the one same way:** no account is handed, read or kept another way because of
  whose it is.
- **What a chat service does with it is the service's:** one that attaches people's accounts acts through it, and
  one that holds its own account alone refuses the call, through the base, rather than make it in that account.
- **The receiver tells each chat service whose accounts it is to read** over the protocol's `GET /accounts`
  (bmo-chat's `docs/protocol.md`): every person who set an account on that service, each with the way they set it,
  which for a node is the one node they chose to read it on, and the rooms of theirs it holds. The people are read
  from the web unit under the receiver's own service credential (`docs/boundary-api.md`, 「The web unit」), and each one's
  setting afresh, so a person who sets an account, takes it off or chooses another node is told from the next
  list. `GET /accounts/{accountId}` answers one account the same way, and refuses `not-found` for a person who set
  none, which is what a service reads as nothing to read. A service is told only of the accounts set on it.
- **A person who set no account on a chat service is placed on their own PC for its look on their own sign-in
  alone** (bmo-chat's `GET /accounts/{accountId}/own-node`): the machine their account is bound to at the web unit
  (`GET /users/{user}/node`), as the node a service such as Teams opens the person's own page on to hand a unit
  acting for them the token that page holds. Nothing of their chats is read through it and nothing is handed over
  under it. A person who set an account on the service is placed as they set it, one bound to no machine, or who
  left, is answered none, and a machine that cannot be read fails the question saying why.
- **The rooms told with an account** are the rooms the receiver holds words of read through that account on that
  service, and every room added on that service (「Adding a room」), each `read` true where it was added there, so
  the people's words of an added room are read through the accounts in it. Everything else of the account is the
  service's to read without being named: its one-to-ones whole, and the account's own words in its other rooms.
  What becomes of what it hands over is 「A room read through a person's account」 below.
- **The sender that account stands under on the service is linked to the person.** Beside a call that hands a
  person's messenger account, never holding it up, the receiver asks the chat service whose account it attaches as
  (bmo-chat's `GET /attached-person`) and links the person number it answers to the person at the web unit
  (`PUT /users/{user}/senders/{sender}`, as that person, since a sender links only to its own account), so the lines that account says on the
  service read as the person's own and the room's contact list names them. It asks once a span for each person,
  service and setting (「What is kept for a moment」). A service that cannot tell, a sender another person already
  holds and a failure anywhere link nothing, are said on the log, and leave the call as it went.

## A read-only room

- **A chat service reads a room in the owner's account alone** where its answer for the room states the room's
  `modes` and they hold `human-reader` alone. Where its answer states no modes, the room is read so where the
  service reads through the owner's account (it declares the `human-reader` mode) and either that is the one
  voice it has active, or its answer holds the room under no identity of its own: no words of its own account
  stand there, only the owner's. The service's declaration and its answer for the room are read as they are kept
  (「What is kept for a moment」), so a room whose service starts answering there, the account the road sends
  through joining it, stops being read so at the next read of its facts.
- **A room is read-only where its list of providers names at least one chat service and every chat service on it
  reads the room in the owner's account alone.** The room's record on the list changes nothing either way: a room
  on the record alone is answered in the console as any room is.
- **A read-only room is listed, read and kept like any other,** and its messages stand in the archive, where the
  agents read them as archived messages from their rounds elsewhere.
- **The people's words in a room read through a person's account are read only where the room was added.** A
  chat service reading a person's account is told the rooms of it with each one's `read` (「A person's messenger
  account」), true for a room added on that service (「Adding a room」) that is still on its list of providers; for
  every other room it is false. So a room of a person's account that was never added hands over that person's own
  words alone, a one-to-one of theirs excepted, which is read whole, and one added hands over everyone's, which is
  what makes it a room its agents answer in (「A room's chat providers」). A service that reads a room through an
  account of its own reads it whether asked or not, and a `read` there asks it nothing more.
- **The agents never answer in it:** no message wakes an agent there, whether it calls one by name, replies to
  one's words, falls in an open window or carries a picture (`docs/wake.md`, 「Who reaches the session」); a quiet
  instruction queued for it is let go undelivered; a send an agent asks into it is refused `read-only-room`
  before anything is sent or kept; and a line the receiver says itself is not said there.
- **The owner's own words still go out:** words the owner typed into the room from the console are kept and
  carried to its chat services in the owner's own voice, `human-reader` (「A room's chat providers」), as in any
  room.
- **A chat service that reads a room in the owner's account alone is handed people's own words alone,** in any room
  whose list carries it: the owner's, and those of a person who set a messenger account on that service, each in
  `human-reader` in their own account. Every other message kept there is not carried to it, and nothing else is
  sent to it in that room.

## A room read through a person's account

- **A hand-over naming the person's account its line was read through** (the route's `accountId`, bmo-chat's
  `docs/protocol.md`) is kept as that person's: the message keeps the account that heard it beside the road it
  came in on, and the room it stands in is that account's room on that service, which is what the receiver asks
  that account to keep reading (`docs/api.md`, 「The chat services」).
- **Such a hand-over is taken in any room of that account** where the receiver holds words of the room read
  through it already, or where the person set an account on that service, read afresh from their setting; then the
  keeping choice judges it as any line of a room on no list (「Keeping a room never added」), the person's own
  choice first. A line handed over through an account whose person set none on the service is kept nowhere, wakes
  nobody, is carried nowhere and is answered as not held, and the journal says so once for the room, the account
  and the service. A chain that cannot be read refuses the hand-over, so the service hands the line again rather
  than lose it.
- **A room read through a person's own account files their words and the agent's under one and the same
  number.** Such a room's `identity` is the account's own number, which is the number the room's agents' lines are
  filed under there, so what tells them apart is the line and never the number: the avatar voice marks an agent's
  line only where the line stands under that number or under a number this service files an agent's words under,
  and under that number it and the agent's name tag are the marks. A voice a service reads every line of the
  account in marks nothing at all, and a line standing under a member's own number is theirs in whatever voice it
  was read. Where one service reads a room through a person's account and carries an account of its own there
  besides, the room's `identity` is that account's number, which is no person's number, and the lines that account
  speaks there stay the agent's however they were read. Which accounts speak a room the road says: its answer for
  the room names the voices it is read by and may be sent in, a voice of the service's own (`bot-account`,
  `own-account`) standing among them wherever it holds an account there, and where its answer names no voices, the
  declaration's active voices stand in place (「A read-only room」). So a line read through a person's account and
  standing under the room's `identity` is the agent's only where this service files one of the platform's
  registered agents under that number or speaks in the room with an account of its own, and is that person's every
  other time (`docs/messages.md`, 「The archive」). This holds for every person whose account a supervisor speaks
  through, the owner's own among them, whether or not the receiver knows their number anywhere: it keeps no list of
  people's numbers, and no line of no person is judged by a path of its own.
- **The room stands on its chat service and the record** as any room a service hands over does: its provider list
  is the service that handed it and the record, its own road is that service, and a line read through a person's
  account already stands on that road, so nothing of it is carried back out. Its words are archived, and the
  console reads them as any room's, each naming the account that heard it (`docs/api.md`, 「Messages」).
- **Nothing is woken by it** while nothing names agents in the room, as no message of a room the receiver holds
  but never added wakes an agent (`docs/wake.md`, 「Who reaches the session」); it becomes an answered room the
  way every room does, by being added.
- **Reading stops where the person takes their account off the chat service**: `GET /accounts/{accountId}` is
  refused for it, a service reads nothing more of it, and what the receiver keeps of it stands in the archive.

## Who may do what

- **The web unit's relation store is the one authority over who reaches what** (bmo-web's
  `docs/accounts.md`, its relation calls). The receiver keeps no permission rule of its own: it asks the store
  with the service's token and reads its yes or no. A store that does not answer refuses the act, 502
  `upstream-failed`, and no rule of the receiver's stands in for it.
- **The platform mode decides whether the store is asked at all,** read once at start from `env/platform-mode`
  under the data root (bmo-web's install input `platform.mode`). `console` is the mode beside the web console: an
  act is allowed only where a tuple the store holds says so, and a web unit named no address or token, one that
  does not answer, answers unreadably or answers a batch of another count refuses it. `standalone` judges nothing:
  every relation check is allowed without asking the store, every account is a platform administrator and every
  sender's words carry that standing, and no tuple is written or removed. A file missing, unreadable, empty or
  naming any other word is console mode, said on one line at start; nothing else decides the mode. Each deployment
  writes the input's default, `console`, there before the flip where the file holds no word (the `platform-mode`
  deploy step), and leaves a word standing there as it is.
- **The receiver's own token is the deployment's own grant** in both modes, and an empty one matches nothing: a
  receiver configured with none lets no request in under it, on its own routes, the chat services' hand-over
  routes and the warmer's hook alike.
- **The calls:** `POST /relations/check {subject, relation, object}` answering `{allowed}`, `POST
  /relations/subjects {relation, object}` answering the `{subjects}` holding that relation, and `PUT` or `DELETE /relations` with one tuple. A
  subject is `user:<account>` or `unit:<unit>`.
- **The objects asked about:** `receiver/room:<chat>` for a room, `agency/supervisor:<name>` and
  `agency/agent:<name>` for what the agency registers, and `receiver/person:<account>` for a person. An act on one
  is asked as `admin` on it, which the store's own rules give from the object's tuples. No account, room or call
  is a special case in the receiver.
- **Who writes the tuples:** the agency writes the `owner` tuples of its supervisors and agents. The receiver
  writes `user:<a> owner receiver/person:<a>` for each person, at start, as an account's identity is asked (`PUT
  /accounts/{account}/identity`) and before a write that needs it, and a
  room's tuples: `owner`, the room's leaders (`user:`), its leading units (`unit:`) and the account the room is
  kept private to; `member`, the room's accounts. A room's tuples are written only where its registration or lead
  changes (a room added, an agent's room opened, a supervisor named or unnamed, a member let in or taken out, a
  room first kept private) and let go with a removed room; an account's removal lets go of its person tuple and
  its memberships. One pass at start writes every registered and private room. Reads and dry runs write nothing;
  a failed write is logged and written again at the next start.
- **A platform administrator** is an account holding `admin` on `platform:root`. Several may hold it, and none
  is marked in any configuration, room or header. The receiver asks the store for one account's standing when a
  call names it, and lists every holder where it needs them all: the senders whose words carry an administrator's
  standing are the ones the web unit links to those accounts, read afresh as words arrive and a round opens, and a
  read that fails leaves none holding it until one answers. In standalone mode the holders are the accounts the
  record keeps a private room for.
- **What concerns the deployment as a whole and is only told** (the back, stop and rest notices,
  a run downgraded, a road's change, the briefing's switch) goes to every platform administrator's private room,
  each as that room's own notice switches allow. What stands in one room belongs to one
  account: a directive, a session's room, a briefing and a failure order go to the private room of the account
  owning the agent the round or run belongs to, and an instruction naming no room to the private room of the
  account owning the agent that queues it. A notice standing in one room that concerns no account goes nowhere
  and is logged. The notice switches are each account's own, kept on its private room.
- **An agent that answers in a room is a member of it:** `agency/agent:<name> member receiver/room:<chat>` for each
  agent the room names or whose account stands in it, written with the room's other tuples. A room no account and no
  unit leads is owned by `system:root`.
- **An agent run acts as an account:** the named supervisor's owner account, or the named agent's where it is no
  supervisor, and that agent's owner account where the run has no supervisor. A call naming no agent acts as no
  account.

## Who may call the receiver

- **A unit calls under a key of its own,** the file `env/identity/receiver.token` of the data root for the receiver's
  own, made by the `identity` deploy step. The receiver names itself by it in a
  `Caller-Key` header on its calls to the web unit's user, sender and relation routes, its asks of the delegation
  chain and of whom a key belongs to, and its declaration, which still take the service's token as the bearer; a key
  it judges is sent in the body of the question, never as a header.
- **`relations.toml` at the repository's root is the receiver's design as relations:** the units that call it, the
  console acting for people, and the chat services that hand it messages. It is compiled into the binary and
  declared to the web unit under the receiver's key in the background as the service starts, asked again
  every five seconds until the service answers; a refusal is logged once and not asked again. In standalone mode
  nothing is declared.
- **The agents' tools call under the agency's key.** The rooms and send tools, and this binary's commands that
  call the service when run in an agent's round, present `env/identity/agency.token` first and the receiver's token
  once where the key is refused; `service:agency` acts for the round's agent's account by its `act_for` line. The
  same commands run in a shell standing in no round present the `bmo` command line's key,
  `env/identity/cli.token`, the same way (`service:cli`); `bmo-receiver health` alone asks under the token.
- **A bearer that is neither the receiver's token nor the console relay's is a unit's key.** The web unit is
  asked whether the unit it belongs to holds `viewer` (a read) or `editor` (any other call) on the kind of object the
  route is about: `receiver/room:*` for rooms and what they keep, `receiver/person:*` for accounts and the account a
  holder acts for, `receiver/send:*`, `receiver/instruction:*`, `receiver/holder:*`, `receiver/event:*`,
  `receiver/hook:*`, `receiver/mark:*`, `receiver/supervisor:*`, `receiver/health:root`, and for the routes that
  file a person's words and an account's removal `receiver/words:*` and `receiver/removal:*`, which take the console
  relay's credential or a key holding that. Linking a room to another's program takes `receiver/program-room:*`,
  held by a key alone where permissions are judged: the console relay's credential and the receiver's token are
  refused it. A key the service does not know or does not hold the relation for is
  refused 403 `forbidden`, a service that does not answer 503 `not-ready`; in standalone mode a key is no
  credential and the call is 401.
- **A call that names the account it acts for** (`Owner-Key`, `account` or `by`) is also asked whether the unit holds
  `act_for` on `receiver/user:<account>` and the account holds the relation on `receiver/person:<account>`, which it
  owns. A write that names no account, under a key, acts as the unit, which must hold `editor` on the room;
  the receiver's own token still acts as the deployment.
- **The chat services' receiving-side routes** admit a key by the same asking, `receiver/chat:*`; the warmer's ping
  admits a key in the bearer or the query beside the receiver's token.
- **The units the receiver calls** are called under its key as the bearer where the configuration's `keyed` lists
  them (`agency`, `gate`, `job`, `brain`, `warmer`, `voice` or `roads.<key>`), and under their tokens otherwise. A
  keyed unit that refuses the key with 401 or 403 is called once more under its token (`docs/boundary-api.md`,
  「Configuration」); neither credential is shown or logged.

## Who governs a room

- **A room is governed by whoever holds `admin` on `receiver/room:<chat>` in the relation store** (「Who may do
  what」), by the store's own rules over the room's `owner` tuples: each leader, an account that owns a supervisor
  the room names, each organisation unit the agency files such a supervisor under, its `ownerUnit`, and the
  account the room is kept private to. Asking writes nothing; the tuples are written as the room's registration and
  lead change.
- **The supervisors a room's leaders are read of are the ones that answer it** (`docs/wake.md`, 「Who reaches the
  session」): the ones it names and the ones standing in it through their chat account, less the ones it turned
  off. `GET /rooms/{roomId}/leaders` answers the accounts and the units of that same set (`docs/api.md`, 「Rooms」),
  so a screen that asks it judges the rooms the receiver's own checks judge. Whether an account governs the room is
  judged off a listing of its members within its span alone, as whose audience a round is said before is: a listing
  past its span is waited out within the road's own bound rather than taken for an answer, and the people a room's
  record names there, who need never stand in it, govern nothing (「A listing is read beside the call」 below).
- **A platform administrator governs a room as far as the store's rules give it `admin`,** and the receiver
  adds nothing to them.
- **Whether an account governs a room is the relation store's to say**, and nothing else the receiver reads of an
  account's standing decides it. A store that does not answer is a call that did not reach, refused 502
  `upstream-failed`.
- **What governing a room grants:** locking and opening it (「An archived room」), writing a member's rights in it
  (「Console rooms and accounts」), muting a member in it (`docs/rooms.md`, 「Mute」), deleting another person's message in it and setting or letting go its picture
  (`docs/pictures.md`, 「Profile pictures」). Reading its registration (「Reading a room's registration」) and removing it
  (「Removing a room's registration」) are a platform administrator's acts, and theirs only in a room they
  govern.
- **What an account or a unit owns is governed the same way,** as `admin` on its object: a supervisor on
  `agency/supervisor:<name>`, another agent on `agency/agent:<name>`, by the owner tuples the agency writes; a
  person on `receiver/person:<account>`, the account the web unit links the person's sender to. A sender linked to
  no account is governed by nobody. An agent's or a person's picture asks `editor` on its object instead, the
  standing its owner holds (`docs/pictures.md`, 「Profile pictures」).
- **The deployment's own platform grant** is a call naming no account, under the receiver's token or the
  console's: no `by`, `account` or `Owner-Key`, or each of them blank. One holding anything but an account's number
  is refused 400 `bad-request` before anything is read, so a call never stands as the deployment by a name it
  misspells. It is the deployment acting as itself (「Console rooms and accounts」, a unit acting as itself). The
  guard on another account's private room refuses it nowhere, a supervisor it adds may be for any account, and a
  picture it sets or lets go is judged by no one's standing. The acts that name who asks them, `by` for a lock, a
  removal, a member's rights or a member's mute, and a message's delete, which a person makes, are not its.

## A room's avatar switch

- **A room's avatar switch says whether an agent's words may go out in a person's own messenger account there,**
  the avatar voice (`human-avatar`). It is a fact of the room the receiver keeps, set in the console by whoever
  governs the room (「Who governs a room」) with `PUT /rooms/{roomId}/avatar-mode` (`docs/api.md`, 「Rooms」), and
  every room answer carries it as `avatarMode`.
- **Turning it on for a room on a chat service that takes the owner's account there makes the room listened to,**
  and a room with no supervisor, named or standing by its account, is named one owned by the account the room was
  added through, else by the account turning it on; the default answerer first where it is that account's, and
  none where the account owns none.
- **A room starts with it off,** every room added or first read included, until someone turns it on.
- **Where it is off, nothing speaks in a person's account there.** An agent that would speak in its owner's
  account, or in the service's voice where the service reads the room through a person's account, has no voice in
  the room: its words wake it nowhere there and its sends are refused saying the switch is off. A send that names
  no voice goes in the service's own account where the service has one there, and the service refuses it where it
  has none. A person's own words, `human-reader`, are theirs and go as they always do.
- **The rooms the receiver held when the switch came in start from the record:** the migration wrote it on for each
  room whose agent lines were kept in `human-avatar` and never in `bot-account` or `own-account`, as each such room
  was answered until then, and every other room, one with no agent line among them, has no row and so has it off.
  Nothing asks a chat service, since a service states the voices it holds for the service as a whole more often than
  for a room. A store that cannot be read reads the switch off, and the journal says so.
- **A room's `ownerVoice` tells it** (`docs/api.md`, 「Rooms」): where no service on the room's list blocks the
  owner's account itself, a switch that is off is answered as `avatar-off`.
- **Why nothing was sent is kept where it already is:** the journal, the send's verdict (`judge`, `FAILED`) and the
  room's answerers, whose `voiceless` is `avatar-off`.

## An archived room

- **A room is archived and locked by whoever governs it** (「Who governs a room」), `by` naming that account.
  Archiving keeps the room's record, title, providers and messages as they stand; it is undone by the same
  people, and the room then stands as it did.
- **An archived room is listed and read like any other,** its messages standing in the archive for the people and
  agents who could read them before.
- **Nothing more is said in it:** no message wakes an agent there, a quiet instruction queued for it is let go
  undelivered, a line the receiver says itself is not said there, words or files typed into it from the console are refused 409 `room-archived` before anything is
  kept, and a send an agent asks into it is refused `archived-room` before anything is sent or kept.

## Adding a room

- **A room is added by choosing a chat service and one of the rooms its account is in or a conversation started
  with its contacts,** and the receiver holds the room from then on (`docs/api.md`, 「Rooms」). Each choice is
  offered by what the service declares, asked afresh each time:
  - the rooms offered are the list of a service that declares `roomList`, relayed page by page as it answers it,
    each marked `held` where the receiver already holds it: one added, one it keeps a message of, or one kept as
    an account's private room; a title alone is not held. Whether a room is held is the receiver's own record, never the service's (bmo-chat's
    `docs/contract.md`, 「The rooms of the account」);
  - the contacts offered are the list of a service that declares `contactList`, relayed the same way, each with
    the one-to-one the service's account already has with it, marked held as a room is. A one-to-one is started
    with one contact where the service declares `startChat`, and a group with several under a title where it
    declares `startGroup`; the service starts it, and the room it comes to is added as a room chosen from the
    list is. What the started room is, read-only or answered, is the service's answer for it;
  - people beyond the contacts are found by name on a service that declares `findPeople`: the search is asked
    now, in the asking person's account alone and through the messenger account they set, waited on within its
    own bound and kept nowhere. Everyone found under the name is offered, each a contact a one-to-one start takes,
    and the person chooses one; a search opens nothing, and an empty answer found nobody.
- **A room is added through the person's account it is chosen from,** the account the addition names: the rooms
  and the contacts offered are that person's messenger account's on the service, listed through the account they
  set there (「A person's messenger account」), and the room is kept as added through that account, whose messenger
  account then reads its people's words (「A read-only room」). An addition naming no account is read through the
  service's own account.
- **The account adding a room owns it:** the console relay names the signed-in person as `Owner-Key` on every
  addition, by room, by one contact or by a group, and the receiver keeps that account as the room's adder and
  writes it the room's `owner` in the relation store (「Who may do what」). An addition naming no `Owner-Key` is
  refused 400 `bad-request` and nothing is kept. A room added before the adder was recorded is given, once at
  start, the account the web unit links to the deployment's own sender, as its adder and as the account it is
  read through where it names none.
- **Adding keeps the room on the service and the record:** the room's title and its list of providers set to the
  service it was chosen on and the room's record (「A room's chat providers」 above), so every message said in it
  stands in the archive. A room the service does not say is its own, and a room already added that the adding account is a member of, are
  refused, and nothing is written.
- **A room already added is added again by an account that is no member of it,** where the room is shared and the
  account owns it, or the room stands on the account's own messenger account: a conversation started with
  `accountId` the adding account's own, or a room the service lists in that account's rooms. Otherwise it is refused
  `room-added`. The adding account is let in as any addition lets it in, and the room's title, providers and
  adder stay as they were.
- **An added room is answered by the one rule every room is:** it stands on the console's room list, so its words
  wake its agents on the grounds `docs/wake.md` gives, and each agent answers in its own account where that is in
  the room and in the owner's account where it is not (「A room's chat providers」). A room that is to be kept
  and never answered is taken off the listen list (`docs/wake.md`, 「Who reaches the session」): its messages are
  kept and carried as any room's, and no agent is woken by them.
- **A group room names its leader's BMO where it names one,** one of the supervisors of the person who made the
  room and no other member's; a group naming none carries none, and the default answerer answers it
  (`docs/wake.md`, 「Who reaches the session」). A member's own supervisor reads the room's messages without
  answering it (`docs/api.md`, 「Messages」).
- **A supervisor adds a chat-service room only on the owner's word,** through the `rooms` tool's `room_add` entry
  or `bmo room add` (`docs/chat-mcp.md`, 「The rooms tool」): adding a room is the owner's alone by the agent's
  judgment, and the call checks no round. A call naming no room, a contact or the contacts of a group answers the
  rooms and contacts of the acting account's own messenger account on the provider by name, each with whether the
  receiver holds it, so the owner picks; the addition, made through that account, is the receiver's own
  `POST /rooms` (`docs/api.md`, 「Rooms」) and its refusals are the receiver's own.
- **A room never added** stands as the roads that handed it messages make it.

## Keeping a room never added

- **A room off the console's room list is kept or not by a choice:** a chat service carries every room its
  account is in, and every room of each person's account it reads, and whether what it hands over for a room that
  stands on no list is kept is set for each chat service, by each person for the rooms their own messenger account
  reads there, and for one room over both. A line read through a person's account follows the room's choice, else
  that person's, else the service's; any other line the room's, else the service's. Nothing set keeps it, so
  nothing changes until somebody chooses.
- **The rooms it rules are those nothing else holds:** a room handed over by a chat service that is not on the
  listen list, not denied there, not added, naming no supervisor, not pinned,
  and no person's one-to-one with a supervisor's own account (`docs/wake.md`, 「Who reaches the session」). Every
  other room is kept whatever is set, since an agent may read or answer it, and a denied room is kept because
  denying it was the owner's word to keep it unanswered.
- **A room the choice does not keep takes nothing it is handed:** its words, files, edits and past read back are
  not kept, its title and its metadata are not written, it wakes nobody and nothing of it is carried to another
  chat service, and the journal says so once for the room and the service. The owner's own allow and deny
  commands said in it are still taken, so allowing the room keeps it from then on. Adding it, or anything else
  that stands it on the room list, keeps it from then on too; the service still lists it among the rooms its
  account is in, so it may be added at any time.
- **Choosing never removes what was kept:** a room switched to not kept keeps every message kept before, and one
  switched back is kept again from then on.
- **Each person sets their own,** read and set through `GET` and `PUT /providers/{key}/keeping` with `account`
  naming them, the service's own choice through the same routes naming no account, and `PUT /rooms/{roomId}/keeping`
  for one room, whose `keep` of null takes the room's own choice away so it follows the person's and the service's
  again; the rooms a service lists, for a person's account or its own, answer each room's own choice beside it
  (`docs/api.md`, 「Rooms」). The console sets a person's on their messenger account for the service.

## Reading a room's registration

- **A platform administrator reads the registration of a room they govern** (「Who governs a room」) through
  `GET /rooms/{roomId}/registration`, `by` naming them by their account's number: whether it was added, its list of
  providers and whether that list was chosen, the agents answering it, and whether it is read-only. A room they do
  not govern is refused `not-room-leader`, and anyone but a platform administrator `not-administrator`. It is
  read-only where every chat service on its list reads it in the owner's account alone (「A read-only room」
  above), and `readOnlyBy` names those services.
- **Nothing on a registration turns a room's answering on or off.** Who answers a room is the supervisors standing
  in it, each in the account the rule above gives; whether its words wake anyone at all is the listen list's. A
  read-only room stays read-only: what would make it answer is an account of the service's own standing in the
  room, or the room added so the service reads it through the owner's account, which the room's platform and the
  addition give.

## Words from the console

- **`POST /rooms/{roomId}/words` and `POST /rooms/{roomId}/word-files` put an account's words into a room from the
  console,** the owner's as anyone's.
  - The words are archived in the room under a console number (`docs/unified-bmo.md`, 「The cases」), under the
    sender the account's words stand under (「Console rooms and accounts」) and the name the call gives, and handed
    to the room's conversations as any words of that sender are; then they go to the room's other providers as
    every kept message does, in the account's own messenger account where its person set one there and the service
    declares the mode; where there is no such way the words are not carried and the console is told the reason
    beside the message (「Console rooms and accounts」, 「An account's words on a messenger」).
  - A `replyTo` names the archived message the words answer; one the archive does not hold is refused 409 and
    nothing is kept.
  - The files of one call are archived as one message carrying every file in the order the call gave them and the
    words typed with them once, so the agents it calls for are woken once and read it as one message. They go to each
    provider in the
    shape that provider declares of itself, read anew for every send: one album of the pictures
    and videos and one of the sounds where it takes albums and each document on its own, an album no larger than the
    number its dialect gives one and a larger group divided at that number; or each file as a send of its own, in the
    order the call gave them, where it takes no album. The words stand once, on the first send that takes a caption
    that long, and ahead of the files as words otherwise. The form is read as it
    arrives, each file written to the disk as its bytes come, under no ceiling of the receiver's own: the largest
    file a room takes is the smallest any chat service on its list declares, and a room none of whose services
    declares one takes any size (`docs/api.md`, 「Sends」). A file past it is turned away with its name and the
    limit, and a call none of whose files stood answers as one refusal, 413.
  - What did not go is told, and nothing that went is sent again. Each send carries the files standing in it, named
    and measured, so a provider that took a message while leaving some of what it carried out answers with which ones
    it left, and a provider that turned a send down is refused for the files of that one send alone — a second file
    refused behind a first is named with it, not lost behind it. Both are kept on the message's undelivered row as
    data of their own: each file's name and its size where it was measured, each size standing with its own file
    rather than under the name the two of them might share (`docs/api.md`, 「Messages」, `docs/store.md`). The code
    says why — `partly` where the message went without some of them, the service's own code where it took nothing —
    and the service's sentence is kept for the log beside them, never shown. A screen words the names and sizes in
    its own language. A send that failed
    among several of an agent's message is never made again behind the answer it was given: what went stands, and
    only the refusal is written. Of a console account's message the sends that did not go are sent again, and those
    alone (「Sending again」).
  - A voice note is the same form with `voice`: one sound file, kept as a message under the voice word and the
    caption beside it, and handed to the room's other providers as a voice message with that caption. The
    console records it; no reading of it is made, so what it says stands only in the recording. A call with
    no file, more than one, or one that is no sound is refused 400, and a file past the room's limit 413.

## Console rooms and accounts

The console comes first and a provider only supplies chat and connects it; in the console a person is their
account (`STRUCTURE.md`, 「Accounts, companies and units」). The console server acts for the accounts and calls the
receiver under the console's own token, the one that alone files a person's words (`docs/receiver.md`, 「Who may call the receiver」); the
receiver judges no right of an account, which the console asks the web unit before it calls, but it holds the rules
below whoever calls.

```mermaid
flowchart TD
  A[An account's words in the console] --> S{The account the web unit links to the owner's sender?}
  S -->|yes| O[Filed under the owner's sender]
  S -->|no| R[Filed under the account's record identity]
  O --> P[The one pipeline: kept, judged, woken, carried]
  R --> P
```

- **Coming through the console grants nothing.** What is granted to the owner hangs on his sender, which the web
  unit links to his account, and never on words having come through the console: his commands, his wake in his
  private chat, the owner's directive a round owes an answer to, the round marked his
  that files work as asked by the owner, his answer to a job's open question, `sender-is-owner` and `owner-spoke`.
  The console has one road for every account's words, his among them: `POST /rooms/{roomId}/words` and
  `POST /rooms/{roomId}/word-files`, naming the account that speaks; on a messenger his words go out as anyone's.
- **An account's record identity** is the number its words stand under on the record, the console's road: a row
  of the record's numbered people keyed by the account, made the first time it is asked for and the same one ever
  after. `PUT /accounts/{account}/identity` answers the sender the account's words stand under: the owner's sender
  for the account the web unit links to it, and the record identity for every other. The same call may name it, and so does each of
  the account's words, files or forwards that carries a name: the latest is kept in `people_names`, and every
  reading of the person's name answers it, so the console tells the record a changed name without any words. The
  web unit links it to the account's user
  as it links any chat service's identity, so every reading that asks whose user a sender is reads it as that
  account's: a member's own supervisor reading the room, and a member's call of their own supervisor by name
  (`docs/wake.md`, 「Who reaches the session」).
- **An account's words** (`POST /rooms/{roomId}/words`, `POST /rooms/{roomId}/word-files`) are filed under the
  owner's sender where the account is the one the web unit links to the owner's sender, and under the account's
  record identity otherwise, made where it is missing; under the shown name the console gives, the owner's
  account as any other. From
  there they are kept, judged, woken on and carried exactly as any message, whether the sender is the owner read
  off the sender as for every message. A web unit that cannot say which account the owner's is refuses the words
  502 `upstream-failed` and nothing is kept.
- **A room's members are accounts.** In a room on the record alone they are the accounts let into it; in a room a
  chat service carries they are those beside the people the service lists, whom the console links to accounts
  itself. An account is let in by another (`by`), and goes out by itself or is taken out; each of those writes a
  line into the room's record saying who did what to whom, a fixed line the room's members all read and no chat
  service is sent (`docs/voiced-notices.md`, 「Lines that stay fixed」). Several accounts let in by one call write one line naming them all, and so do the
  members of an organisation unit let in together: the unit's members are read from the web unit's organisation
  as they stand at that moment, each is let in as an account is, and the room keeps no link to the unit, so a
  person who joins the unit later is not let in by it and one who leaves it stays a member. A member taken out is no longer listed and no longer reads the room through its
  membership. An agent room opened by an account (`POST /rooms`, `openedBy`) has that account as its first member,
  let in by itself and with no line, and so is the account that adds a room on a chat service where the room is
  shared: it stands in the room's list at once, goes out as any member does, and is let in again by adding the room.
- **A member's rights over the room's people stand beside its membership** (`room_grants`, `docs/store.md`): whether
  it may let a person in and take a member out, each a switch a manager sets. Being a member grants neither; a room
  is let into and cleared of members by the rule the web unit's entry check applies, and these rights are the
  manager's to extend beyond it. Who may write them is whoever governs the room (「Who governs a room」), the
  standing that locks it. The receiver judges no other right of an account here,
  holding only that nothing in a private room is written by another account, and that its own account writes in
  it while the relation store holds that account the room's `owner`. The console offers the switches on its
  members list and the entry check reads what the receiver keeps, so a right a manager grants takes effect for that
  person.
- **A BMO's private room is the record room written when the supervisor was added,** naming it alone: its own
  room under the supervisor's name on the record. It is one-to-one with the supervisor's owner account, the
  account its addition names as `ownerAccount` or, where that named none, the one the agency's registration names;
  the room stood up on the record for the deployment's own sender (`owner-room`) is one-to-one with the account the web unit links to that sender. That account is its one member and the room's one-to-one person is its record identity
  once that stands, so its words wake the supervisor with no name and no open window, as a user's own private chat's do
  (`docs/wake.md`, 「Who reaches the session」), and the room is no group: no member's supervisor reads it.
- **Whose private room a room is is the record's row, confirmed by the relation store** (`private_rooms`,
  `docs/store.md`): the account the row names must hold `owner` on the room, and a store that does not answer finds
  none. The record keeps one row a room: no row is no private room, a row
  naming an account is that account's private room, and a row naming none is a private room whose account is not
  known, sealed. A row naming none is filled in once its account is known; a row naming an account never changes
  or clears by itself, so a retired BMO's room, a supervisor no longer listed and an account that has left all stay
  that account's private room. No read assigns a room to an account on what the agency lists now. A room is
  assigned by these alone:
  - **a BMO's own room by the addition that makes it,** `POST /supervisors` naming its `ownerAccount` onto a room
    this addition writes. An addition under a name whose room stands already takes it back only where the record
    keeps it as the private room of the account the addition names; any other standing room, one the record keeps
    nothing of among them, is sealed and the name refused `name-taken`, so a supervisor added under a retired
    one's name never reads what was said there. The room's half is written before the agency is asked and taken
    back where the agency does not stand the supervisor, so a refusal leaves nothing in either;
  - **every BMO's own room once, by the first start that reads the agency after the record began keeping private
    rooms:** each own room the record keeps nothing of is assigned to the owner its supervisor's registration
    names, and the pass is marked done in the record. Registrations made before the receiver handed the agency the
    addition's owner account name none, so a supervisor whose registration names none and whose name is exactly
    `u<n>`, `n` a positive number written without a leading zero, the name the console gives the BMO it stands for
    account `n`, is read as account `n`'s; the name gives the room only to the account it names, never to whoever
    registered it, and any other ownerless supervisor's room is left no one's. Every start after only seals the own rooms no registered
    supervisor claims and assigns none; a BMO's own room is one standing on the record under a supervisor's name
    whose number on the record stands;
  - **the room stood up for the deployment's own sender by the web unit's link of that sender alone,** asked only
    while the record keeps no account of it, and kept once the web unit names one: the one a chat service says is
    that account's one-to-one with the agent, unless its registration was removed.
- **Which rooms are private is the receiver's to say,** from these rules alone: every room read answers
  `privateOf`, the account whose private room it is, or null, and `sealed`, whether it is a private room whose
  account is not known yet (`docs/api.md`, 「Rooms」). A room is never private by how many members it holds or
  which providers it is on: a group room every other member has left stays a group room, `privateOf` null, and its
  writes are judged as any group room's.
- **Who reads a private room:** its account alone; no other account reads it, a platform administrator's among them.
  This is the one place the receiver states it. No read route of the receiver keeps anything of who read, so a
  read leaves no mark, no window opened, no wake and no event; and in a private room every write for another
  account is refused, a platform administrator's and the room's removal among them.
- **Nothing in a private room is said or changed by another account.** Every route that changes a room, a message
  in it or what is kept of it reaches the room through one guard, which reads who the write acts for off the
  request and refuses another account's private room before the route holds anything; a route has no other way to
  its room. Who acts is the account the call names, as `account` or `by` in its query or body or as the relay's
  `Owner-Key`, one account wherever it is named and refused 400 `bad-request` where two differ. In a private room a
  write for any account but its own, a platform administrator's among them, is refused 403 `private-room`: words and
  files, every act on a message, a sticker, a forward out of the room or into it (a forward shares what was said in
  the one and writes in the other), a line's reading aloud (a briefing the voice engine keeps for the room), the
  room pinned or unpinned in the console's pinned order, the room's picture,
  its providers, its archive, the supervisors it names, a unit's notice into it, an agent's read marks in
  it, its files filled, and its removal. No write reaches a private room past the guard, a platform administrator's
  among them. A member let in or taken out of a private room is refused for every account, its
  own among them.
- **A sealed private room is written in by no account.** A room kept as no one's whose privacy cannot be asked,
  the agency not answering, refuses every account's write 502 `upstream-failed`. A BMO's own
  room whose person cannot be read has its facts read as sealed, so it is no group: no member's supervisor reads it
  and nothing of it is carried into another chat.
- **When a private room's supervisor retires or its account leaves, the room stays on the record, sealed to
  everyone else:** retiring a BMO leaves its room standing and kept as its account's, and an account that leaves
  keeps its private rooms as they stand. The account reads its room while it exists, and no other account reads or
  writes in it; nothing removes another account's private room but
  that account's removal (「An account's removal」).
- **The owner writes as any account:** his console words name his account, and a room private to another
  account refuses them as it refuses anyone's. A chat service's hand-over of his words is a unit's and judged
  nowhere.
- **A unit acting as itself names no account,** under the receiver's token or its own key where a relation gives
  it the route, and is refused in no room: this is the
  deployment's own platform grant (「Who governs a room」), the one every such call stands on: an agent's
  own acts through its tools (`POST /sends`, a handoff, a handover, a talk), a unit's instruction or notice into a
  room (bmo-job and the agency: `POST /instructions`, `POST /rooms/{roomId}/notices`), the brain's read marks of an
  agent's book, a chat service's hand-over, the receiver's own lines, and the `bmo` command line acting as the
  deployment. The console never writes for a person without naming the account it acts for, and an agent's room
  and message verbs never write without naming the account the agent acts as (`docs/verbs.md`, 「Who may act」).
- **A forward is the forwarding account's:** the copy stands under the sender that account speaks as, the owner's
  for the owner's account and its record identity for any other, and is carried as that account's words are; a
  forward naming no account is refused, never kept as the owner's.
- **An account's words on a messenger.** The room's chat services are handed the words as every kept message is
  (「A room's chat providers」). An account's words go in that account's own messenger account alone: in
  `human-reader`, naming that account, where its person set a messenger account on that service (「A person's
  messenger account」) and the service declares the mode. The setting is read the one same way for everyone, the
  owner's as anyone's. Where there is no such way — the person set none on that service, the service declares no
  such mode, or the service refuses them in that person's account — the words are not carried there: the reason is
  kept beside the message (`message_undelivered`), the console is told and shows it next to the message, and a
  refusal in that person's account stays a refusal with the service's own code. They go in no voice of the
  provider's and in no speaker's, so no account's words go out in another person's account or in the provider's own.

## Whether someone outside the company sits in a room

A supervisor's reference carries what the organisation of the person it serves holds, and an org memory marked
internal-only is kept from a room where someone outside that person's company sits (the gate's
`docs/reference-selection.md`, 「What an organisation hands its members」). The receiver, which knows a room's
members, says which a room is for a supervisor: its audience, `internal` where everyone in it stands in the company
and `external` otherwise.

- **The company is the supervisor's owner's:** the account the agency registers as its `ownerAccount`, and the
  company the web unit places that account in (`docs/boundary-api.md`, 「The web unit」). A supervisor of no account,
  one the agency does not register, and an owner the web unit places in no unit have no company, and every room is
  `external` for them.
- **Who sits in a room:** in a private room, its one account (「Console rooms and accounts」 above); in any other
  room, the accounts that are its members and the people each chat service on the room's list of providers last
  listed in it (`GET /rooms/{roomId}/members` of the service, read as 「A listing is read beside the call」
  below), less every number an agent's own words stand under.
- **A person's company** is the one the web unit places their user in: an account is its own user, and a listed
  person is the user the account model links their sender to.
- **`internal` only where everyone is read and stands in the company.** Every other case is `external`: a person in
  another company or in none, a listed person the service gave no number or whom no user is linked to, a sealed
  private room, a chat service on the list that lists no members, refuses or does not answer, a listing grown too
  old to answer with, and an agency or a web unit that does not answer. A failure never lets an internal-only
  memory into a room.
- **It is read afresh each time it is asked** and kept nowhere, over the members as each road last listed them, and
  a listing past its span is never taken for an answer: the new one is waited for within the road's own bound, so a
  person let in counts from the next round on and one spoken before was stood there to hear it (「A listing is read
  beside the call」 below).
- **It is said** on every round's envelope and on the index the receiver reads (`docs/boundary-api.md`, 「The
  gate」), and answered to any caller by `GET /rooms/{roomId}/audience` (`docs/api.md`, 「Rooms」).

## The event stream

- **The frames of `GET /events`:**
  - `event: run` first, naming the stream's run, the moment the receiver's process started;
  - each event as `id: <n>`, `event: bot` and its JSON, out of a ring of the last 500, replayed after the cursor.
    The ring is there so a screen whose stream dropped picks up where it was, so a cursor is read only against
    the run it was taken in: one from another run is handed the whole ring, and a reader naming no run has
    nothing to pick up and starts at the present, with no replay;
  - `event: live` with the picture as it stands, after the replay and with no id;
  - the present picture of each round that works (`run-progress`), which stands until the round ends or a newer
    one takes its place: a reader starting at the present is handed every one after the picture, which names
    their rounds; a reader with a cursor is handed, ahead of the replay, those after its cursor that the ring no
    longer holds, so the ids it is handed still rise;
  - the typing marks that stand and the presence known in the rooms (「Typing and presence」 below), after the
    replay, the picture and the rounds that work, each as `event: bot` with no id, so a screen opened late shows
    who is writing now and who is reachable;
  - the loops that run, as the present typing marks are;
  - `: ping` every fifteen seconds;
  - `event: stopping` with no id when the receiver stops on purpose, after which the stream ends. The signal
    tells every stream at once and the serve lets go only after them, so a stop never waits out a stream that
    was not told.
- **What goes into it** is the news the receiver makes itself: a message it kept or wrote again, a window opened
  or restarted, a window closed as `window-closed` with its room, its agent and `closedAt`, the moment it closed
  (`docs/wake.md`, 「The names and the window」), a verdict it wrote of a round as `judgement` with its
  `messageId` (null where it stands under no message yet), `stage`, `verdict` and `detail`, a round of a conversation as
  it begins, moves, sends and ends, each of these under the round's `speaker` (`docs/api.md`, 「Events and the live
  board」), a room whose
  registration was removed as `room-removed` with its
  number, a room cleared of its messages as `room-cleared` with its number, a room that is another one now as `room-moved` with the number it was under and the one it is, the picture whenever it
  changes, a typing mark and a presence as `typing` and `presence` (「Typing and presence」 below), and what
  `POST /events` says (a message or a briefing checked against the archive first, the profile pictures a chat
  service took).
- **A typing mark and a presence are told and never replayed.** They go to every listener as they come, with no
  id and outside the ring, so a burst of them never pushes a room's messages out of what a screen picks up again,
  and a mark that ended is never handed again as news; what stands of them is handed on opening instead.
- **A supervisor's loop is told to every room it answers, as `loop`.** Each send of a lane's session, a handoff's
  and a typed line's among them, holds the lane's loop, told on as the first begins and off as the last ends, again
  at once where what it does changes, and at most once a gap where its tokens alone moved. The main lane tells the
  rooms its supervisor answers that keep no program of their own, an own room's lane that room alone. Every room
  hears the state and the tokens written; outside `work`, no room hears another room's number. `here` turns false in a room while
  the lane works elsewhere or another room's words went into its send, as a handoff's send always reads.
- **The work itself, `work`, goes to a room that may see it:** its progress line and the calls it is at, sent while
  `here` is true or `alone` is. `alone` says the room holds the person the supervisor serves and the supervisor,
  no one else: that account's private room, or a room the record holds alone with that account its one member, one
  supervisor at most and no other person's words. It starts false, is read for each loop, and is withdrawn as soon
  as the room's people or providers change, until read again; what cannot be read leaves it false. A typed line's
  loop is read off its open blocks alone and has no work.
- **The picture (`GET /live`) is drawn of what the receiver runs itself:** the chat rounds of every agent's conversations,
  the rooms whose session it is folding and the message each room queued for a round, the picture going
  out again as each of them begins, moves or ends. A round names the messages of its own room it read and, as
  `messageId`, the one it reads last; words it takes while it works — pushed into it, or shown under a question of
  its round — move it on for its own room's messages, so from then it names the newest of them as the one it reads
  last, among the rest it read. Another room's words pushed into its working round clear their own room's queued
  mark and enter neither its `messageIds` nor its `messageId`. A queued message is let go once a round of its room
  has read it — every message the round read, those it took while it worked among them, not only the last — or once
  the working round of its lane read it in a cross-room push, or when another is put in after it. With none of them
  standing, it is empty.
- **A round's progress is read off the lines its run leaves in the agency's log as they come** (the agency's
  `docs/run-records.md`, 「Agent log」): the stream lines of an agent's own road, and the `progress` and `answer`
  lines a pane program's record writes. A record naming no phase, no tool or no usage leaves what the picture
  already holds: the phase, the tool being called, the thinking and the tokens each request spent, the written
  estimate, and how full the session stands. A pane program's `progress` line carries the round's spend so far,
  and its `answer` line carries the round's whole spend: what the requests spent and how full the session
  stands are set where they stand, never added to.
  - **The thinking and the written figures are the round's running totals, and move only forward while it
    runs.** Thinking and written follow one rule. What one block or one request states for itself is added
    to what stands: a block's estimate, a stretch of thinking the program counted, a request's thinking
    tokens. A request's measured output is counted once by the request's id, at the largest figure its
    lines or events report, so a request that states a partial count first and its whole later counts the
    whole once. A figure the program states for the whole round so far, the running count of its thinking or
    a pane program's output, is not added: the figure stands at the greater of it and what was already
    counted. Measured output, a request's or the round's, covers the thinking, the words and the calls
    together, so the thinking and the written figures together reach at least what was measured, the
    written figure making up what the thinking counted does not; an estimate counted beside a measured
    figure, as the call lines a pane program's run files beside its `progress` lines, stays where it stands
    above it. The `answer` line's measured output replaces the written figure once the round ends, so the
    round ends on the program's own count.
  - **A line the agency filed already told apart is read as what it names.** A road whose program keeps its own
    record is filed as lines of a kind — a thinking block, words, a call, a call's result — each holding its words,
    and beside them, in its metadata, the request its message answers: that request's id and the usage the
    provider stated for it (the agency's `docs/api.md`, 「log-lines」). A thinking line puts the round at thinking and words at writing; a call puts it at the tool the
    line names and stands in the picture's actions, the words held before it becoming the progress line; a result
    settles the call it answers. What the round thought and wrote is counted by estimate, from those lines'
    length, and reaches at least what the requests the lines name measured as their output. How full the
    session stands is the latest request's input, read and written cache together, and what
    the round spent adds each request once, by its id, as a record's own line would; a line that names no request
    leaves both as they stand.

  - **The block a round is still writing is read from the agency beside the lines** (the agency's `docs/api.md`,
    「sessions」): a line says a block only once it has ended, so on every look the session's open block, as the
    model gateway counts it, is read after the log, and the bytes it has written so far stand in the picture by
    estimate on top of what the lines have said — under thinking for a thinking block, under the written figure
    for words and calls. A block that ends is let go of, and its line says it from then on; a look that finds none
    open, or a read that fails, leaves no open block in the picture. The figures a look draws are the least any
    later look of the round draws: the gateway lets go of a block before its line is filed, and a call's line
    holds a summary of its arguments rather than the bytes it streamed, so the figures hold where they reached
    until the lines pass them. The `answer` line of a pane program's round lets go of them with the rest.

  The log is read as each of the round's events comes and once every look the pushing policy sets
  (`chat-round.toml`, `[pushing]`), so what the run writes reaches the picture within that look.
- **A round's picture goes out only where it changed.** One whose drawn part changed (its phase, its tool, its
  actions and how many were dropped, its progress line and its thinking) goes out at once; one whose counts
  alone moved (the tokens, the request and its spend) goes out at most once the progress gap
  (`chat-round.toml`, `[progress]`) after the last that went out; one the screens were told already is never told
  again, however long the round works or waits. A screen that connects later is handed the round's present picture
  on connect, as the stream's frames above say. A look whose read fails leaves the picture as it stands until the next; a read an
  event called for that fails ends the round as a fault.
- **A round's progress line is the words it writes and then goes on working,** shown in the room while the round
  works and no part of its message: the line of the step the round is on, and only that one. A text block the round
  writes is held until a call of the same round follows it, which makes it the progress line: in an agent's own road
  a `tool_use` block after the text block, in the same line or a later one, and in a rollout a `function_call` or
  `custom_tool_call` item after an assistant `message` item. What the round writes last, with no call after it, is
  its answer and never a progress line, and so is what a round of the program wrote before words handed over
  opened the next — the round's next instruction, words pushed in — since those words close the round before them.
  A failed request's text is none, and thinking never is one; a pane program's record carries no text, so its
  rounds have none. The picture carries it as `said`, one `{text, before}` while the round stands at a step and an
  empty array where it stands at none: `text` is the line as it was written, its whitespace run together into one
  line and cut at 240 characters with an ellipsis; `before` is how many actions the round had made when the call it
  led to was made, those dropped off the front of `actions` counted, so the line stands just before the action of
  that number, the kept action at place `i` being number `droppedActions + i`. The picture keeps nothing after the
  round; the run's lines stay in the agency's log under the runs a message names, where they are read again.
  - **The line ends with the step it led, and nothing of an older step is ever shown beside it.** A newer line
    takes its place as soon as the call it led is made. A thinking or a text line, a thinking or a text block the
    round is still writing, counted thinking and words handed over all take it back, and so does a call of the next
    request that wrote no line of its own, once the call the line led has ended. The calls of the one request that
    wrote the line stand together under it, and a call's result takes nothing back: while the call the line led
    runs, the line stands.
- **The picture of a round working in the owner's private chat carries the run's last thinking block,** as
  `thinking`: the block as it stands and in its own language, cut at the
  policy's ceiling with an ellipsis marking the cut (`chat-round.toml`, `[thinking]`). A newer block takes its
  place; a round that has written none carries null, and so does a round in any other room: thinking can quote
  private or other-room material and a group room holds other people. It is never sent as a message and never the
  round's answer (`docs/messages.md`, 「A working round's thinking」).
- **`GET /health` answers for the receiver itself:** `ok`, the owner, `bot` with this process's number and the
  moment it started, and its version. A deployment's wait matches `bot`'s number against the unit's main process.

## Typing and presence

Who is writing in a room now, and who is reachable now, as bmo-chat's `docs/presence.md` designs them across every
side. Neither is a message: nothing of either is filed, raises an unread count, moves a read mark, wakes anybody or
stands in a round, and whatever composes an answer reads neither.

```mermaid
flowchart TD
  P["A chat service"] -->|POST /chat/typing-marks, /chat/presence-changes| H["Held in memory"]
  C["The console"] -->|its account's typing and presence| H
  A["The room's answerer"] -->|while its answer is on its way| H
  H -->|typing and presence, per room| S["GET /events"]
  C -.->|a typing send in the writer's own voice| R["The room's chat services"]
```

### What is held

- **What stands is held in memory alone:** a typing mark by room and by who writes, a presence by its source. A
  restart loses it, and the whole lists chat services tell on becoming ready restore it.
- **Who is one of three:**
  - an account, `{kind: "account", account}`: a console account, and a chat service's person the web unit links to
    an account (a sender's user), since a person linked to an account is that account;
  - a chat service's person linked to no account, `{kind: "person", via, personId}`;
  - the room's answerer, `{kind: "answerer"}`, under the speaker the stream names the room's rounds under.
- **The link is asked of the web unit** and kept for the span `kept.toml` gives it (`link_seconds`), so a mark
  renewed every few seconds asks once a span; a link that cannot be read leaves the person as the provider's own.

### A typing mark

- **`POST /chat/typing-marks` takes a mark of a chat service's person** (bmo-chat's `docs/protocol.md`): passed over,
  and still answered 201, where the receiver holds nothing of the room or the room's chosen list of providers does
  not name the service (「A room's chat providers」).
- **A mark told `on` stands for its life,** the `lastsMs` its provider named or the base's six seconds where it
  named none, and told `on` again it stands for a new life from then.
- **A mark ends at once:**
  - when it is told off;
  - when its life runs out without its being told again;
  - when a message of the same person is kept live in the same room: a chat service's hand-over, the owner's words
    and an account's words in the console, read by the sender the message is kept under, linked to its account
    where the web unit links one. The one decision of whose a kept line is speaks first (`docs/messages.md`,
    「The archive」), and an agent's own line ends no person's mark where the room reads through that person's
    account and the two stand under one and the same number;
  - when the chat service that told it stops being ready (「A chat service that stops being ready」 below).
- **A mark that ends is told off once;** a mark told off that was not standing tells nothing.

### Presence

- **`POST /chat/presence-changes` takes a chat service's people's presence:** each person's state and last moment
  seen held as that service's word about that person, until it tells another. A change with `whole` true makes every
  person of that service it does not list unknown. A person the receiver holds in no room is passed over.
- **The console is one more source:** `PUT /accounts/{account}/presence` holds the account's presence as the console
  draws it from its tabs (「The console as a source」 below).
- **An account's presence is gathered from every source that tells of it,** the console and each person linked to
  it on each chat service: `online` where any source says so, else `away` where any does, else `offline` where any
  does, else unknown; its `lastSeenAt` is the latest any source gives.
- **Presence is never worn out by time.** It stands until it is told again, and a source that stops being ready
  leaves what it told unknown, never `offline`.

### Told per room

- **Every event names one room,** so the console holds it to that room's readers by the same scoping that holds the
  room's messages to them:
  - `typing`: `chatId`, `who`, `on` and `lastsMs`, the mark's life in milliseconds, or null for the answerer's mark,
    which stands until it is told off;
  - `presence`: `chatId`, `who`, `state` (`online`, `away`, `offline`, or null where unknown) and `lastSeenAt`.
- **A mark is told in the room it is typed in alone.**
- **A presence is told once for each room the receiver holds that its person stands in:** for a person, each room
  holding a message of theirs; for an account, each room it is a member of and each room holding a message of a
  sender linked to it. It is told when the gathered presence changes, in each such room; one that becomes unknown
  is told as null in the rooms it was told in.
- **What stands is handed to a stream as it opens,** after the replay and the picture (「The event stream」): every
  mark that stands, and every presence known, in its room.

### The answerer writing

- **The room's answerer is shown writing when the chat services are.** Its `typing` event goes on when the
  receiver starts showing the answerer typing on the room's own road, the moment a line of the round starts its send
  (`docs/messages.md`, 「Typing」), and off when that send ends, whether it went out or failed, and again when the
  round ends, answered or failed, or the room is forgotten, so every surface agrees and a stalled round leaves no
  mark standing. It carries the round's `speaker` as the round's other events do (`docs/api.md`, 「Events and
  the live board」).
- **A round that works before its answer is let through** is on the stream as a round at work already, and shows no
  mark.

### A chat service that stops being ready

- **While anything a chat service told stands,** a mark or a presence, the service is asked `GET /health` once
  every look `presence.toml` gives (`provider_look_seconds`).
- **A look that finds it not ready, or not answering,** ends every mark it told and leaves every presence it told
  unknown, each told in its rooms; the look stops then, and starts again with the next thing the service tells.

### The console as a source

- **`PUT /accounts/{account}/presence`** holds the account's presence as the console tells it as it changes, one
  source among the account's: `state` and `lastSeenAt`, a `state` of null taking the console's word back. The
  console draws it from its tabs' reports (bmo-chat's `docs/presence.md`, 「The console as a messenger of its
  own」).
- **`POST /rooms/{roomId}/typing`** takes an account's typing in a room, `account` and `on`, through the guard every
  write to a room passes (「Console rooms and accounts」), so another account's private room refuses it 403
  `private-room`. The mark stands for the base's six seconds unless the console tells it again, and is told on the
  stream as any mark.
- **The mark goes to the room's chat services as a `typing` send in the writer's own voice,** as an account's words
  go (「Console rooms and accounts」), to each provider on the room's list that declares the `typing` verb: in
  `human-reader`, naming the writer's account as `accountId`, where the writer set a messenger account on that
  service and the service declares the mode, the owner's as anyone's. An account that set none is handed no mark,
  and the mark goes in no voice of the service's own and as no `speaker`. A service that refuses lets it go: the
  receiver says nothing of it and the mark goes nowhere else. Off is handed once, as the console tells it.

### A read made unseen

- **A read made unseen tells nothing of its reader.** An account reading a room it is no member of is told the
  room's marks and presence through the console as its readers are, and nothing of its own reaches the room: its
  presence is told only in the rooms it stands in, never in one it reads, and its typing there is refused as any
  write to another account's private room is, while the console stands no box for it to type into.

## Removing a room's registration

- **A platform administrator removes the registration of a room they govern** (「Who governs a room」) through
  `DELETE /rooms/{roomId}`, which with `dryRun` answers what would go and otherwise takes it. Both meet first the
  guard every write in a private room meets (「Console rooms and accounts」), so another account's private room and
  a sealed one are refused `private-room`; then anyone the relation store names no platform administrator is
  refused `not-administrator`, and one in a room they do not govern `not-room-leader`. The refusals below stand
  for them all the same. No other act or chat service's event
  removes a room, but an account's removal, which removes each of the account's private rooms the same way past
  these checks (「An account's removal」).
- **What goes is the room's whole record in the receiver:** every row of every receiver table holding the room's
  number in a `chat_id` column, the tables read off the database's own schema as the removal runs rather than off
  any list (its registration and title, its switches and answerers, its messages and the metadata they arrived
  with, its reads, its collected-file rows, its draws); what an owner of room state outside those columns declares
  beside its own code (its picture, the settings that name it, its place in the console's pinned order, what its
  runs wrote down, and its folders in the message-file store, the picture store
  and the outboxes, `docs/room-files.md`).
- **Every other unit's part goes through that unit:** the agency forgets the room
  (`DELETE /room-holdings/{roomId}`), and every declared holder (`PUT /room-holders/{unit}`) is asked what it holds
  (`GET <address>/rooms/{chat}/holdings`, behind the token the configuration names for the unit standing at that
  address, `docs/boundary-api.md`, 「A declared holder」): what it keeps stays and keeps the room's chat, what it
  warns of is shown in the confirmation.
- **The brain is not asked.** A room is one of its subjects, and what an agent remembers of the room stays as that
  agent's own memory after the room's registration is gone.
- **What stays is work filed from the room, and accounting:** its items, jobs, job questions and searches, each
  keeping the room's number as where it came from, the log lines of a job's runs, and the usage of every run
  there. Each table or row of the receiver's that outlives its room says so in a declaration beside the code that
  writes it, and the tests fail on any column holding a room's number that the removal neither sweeps nor finds
  declared.
- **A setting that names a room is made only through a declaration** whose prefix and shape build its key from the
  room's number, and the removal takes every key a declaration matches. Any other setting whose key holds the
  room's number as one of its parts is listed in the confirmation as undeclared and kept: a private chat's number
  may be its person's number too.
- **Some rooms are refused,** with the reason and nothing written: a room the agent room seeds declare, which the
  next start would make again; the infrastructure room the configuration names; and a supervisor's default one-to-one room (`own-room`), the room the supervisor's addition stood on the record road under the supervisor's own name, while the agency lists the supervisor. The room goes with the supervisor: once the agency no longer lists it, the room is removed like any. Which room it is, is read of the record's own road and the agency alone, never of a room's `privateOf`, which a person's messenger one-to-one carries too; an agency that does not answer refuses the removal rather than guessing. A room a unit holds is refused (`held-room`) to everyone but that unit, which removes it as itself (`docs/api.md`, 「Rooms」). No messenger room is refused
  for being anyone's private chat: its removal takes the console's registration
  and the record and never the chat service's room, and the room is listed as removed (the `removed_rooms`
  setting), so a notice never takes a chat service's one-to-one up again as a person's private room on the
  service's say alone; the room is registered anew only by words said in it. Each refusal is declared by the code that depends on the room, not kept in one list.
- **The confirmation lists what goes and what stays before anything is taken,** with a count for each table, the
  folders with their files and every holder's answer, and it warns: of each other agent answering the room, which
  stays with this room no longer to answer in; of open items and job questions filed from the room; of another
  user's private chat, naming the user; of a road that can still reach the room, where a later message would make
  it anew.
- **Once begun it runs to its end,** whatever becomes of the request that asked for it: open runs in the room are
  cut and its sessions ended through the agency; every holder of live per-room state forgets the room (every
  agent's conversation there with its timer, its queue and its window, and the receiver's caches kept by room);
  the rows go in one write; once that write stands, the picture and the folders go; and the event stream carries
  one `room-removed` event naming the room.
- **Kept work whose room is gone reaches an account's private room instead:** an instruction queued for such a
  room, a run's ending among them, goes to the private room of the account owning the agent that queues it, naming
  the room it came from (`docs/api.md`, 「Instructions」). A room read for its work (`GET /rooms/{chat}`,
  `work_chat`) whose registration is gone names no room to work in.
- **A room that speaks again afterwards is a new registration** with an empty record, answered as any room the
  receiver has never seen, numbered as its chat service numbers a room. None of the old record comes back.

## A room given another number

A chat service may come to number a chat otherwise than it did (`docs/contract.md` of bmo-chat, 「A room given another
number」): a person's one-to-one once kept under the other person's number has a room of its own. The receiver then
holds one chat as two rooms, one with what people set and said there and one with what the service reads now, and a
line written in the old one goes nowhere. The service tells the move, and the two become one room under the new
number, the same way whoever's room it is.

- **What is told is kept first** (`room_moves`) and carried out beside the answer, by one move at a time, and taken up
  again every minute until nothing of it is owed. Nothing is kept of a number the receiver holds no room under, or of a room moved or put back before.
- **A room at work waits.** The rows move only while no round and no words on their way to one stand in either
  room for any agent.
- **A room another unit's store names and no move carries is not moved.** The stores of the units told of no move are
  named by `policy/room-moves.toml` and each read once before the rows move, the databases on the receiver's own
  server and the files under the data root; a store that does not stand holds nothing, and one that holds a row of
  the room or cannot be read stops the move with a plain sentence, kept on it and said in the journal.
- **The files are linked first** into the new room's folder of each store, a name the new room uses for another file
  given the old number before it, so a row never names a file that does not stand. The old folders are put away once
  the rows moved, as `.moved/<old number>/` beside the store's rooms.
- **The rows move in one write,** nothing said in either room meanwhile, and every row of both as it stood is kept
  first (`room_move_rows`).
  - **A message's number:** one the service handed over takes the number the service says it has; one kept on the
    record takes the number of its copy on the service; one with no copy there keeps its own, or takes a free one
    below the lowest where the new room uses it.
  - **A message both rooms hold stands once.** It stands where and when the service has it, under the number, the
    moment and the reading account of the new room. A message of this side's own, an agent's or one typed in the
    console, keeps its speaker, voice and words as they were said here; another keeps the service's. What only one of
    the two rooms knows, a picture, a hearing, a round, a note, stands with it. The further copies of a message carried in
    parts are that message, and a reply to one answers it.
  - **Everything else of the old room** is read off the schema, as a removal reads it: each row of a table with a
    `chat_id` becomes the new room's, its messages' numbers with it. What people set in the old room (its title, who
    answers, its windows, its rights, whether it is listened to or pinned) stands over the new room's own; how far
    it was read is the later of the two; a row of a message both rooms hold is the new room's.
  - **The settings that name the room** take the new number in their key, their list or the session they name. A
    person's number in a key, which a one-to-one's number also is, stays the person's, as their picture, their name
    and their silences do.
  - **A round keeps its name,** which opens on the number its room had then, so a room's rounds are found by every
    number it was under.
- **A room that holds nothing but its title and picture is let go:** both are kept beside the move and taken away, the
  new room is neither read nor written, whatever goes on in it, and the old number leads to it.
- **A private room takes in no other room's words.** A room that holds more than its title is not moved to an account's
  private room, the owner's among them: the move stops with a sentence, kept on it and said in the journal.
- **Then every other unit that holds rows of the room is told** (`docs/boundary-api.md`, 「A room given another
  number」), one that does not take it being told again, and the event stream carries one `room-moved` event.
- **The old number leads to the new room** for as long as no chat stands under it (`docs/api.md`, 「Rooms given another
  number」): a saved link, an open page and a unit that names it reach the new room. A chat that comes to stand under
  it, as a person's private chat with the service's own account does once they write to it, is a room of its own from then on.
- **A move is undone** by `DELETE /room-moves/{roomId}`, a platform administrator's: both rooms' rows and files stand as they
  did, what was said in the new room since stays there, and each unit told of the move is told it the other way
  about, which makes every row it holds of the new room the old one's. A room put back is not moved again by a
  telling. What a move kept goes with the removal of the room it made.

## Clearing a room's record

`DELETE /rooms/{roomId}/messages?by=` empties a room of what was said in it and leaves the room standing: for
everyone, every message and every file kept under the messages go, in one write, and the room's folders in the
message-file store and the picture store are taken down. It is the console's 「대화 기록 초기화」, and it is a room
governor's (`by` names the account, 「Who governs a room」), in a room the caller may write in.

- **What goes:** the room's rows in `messages`, `message_reactions`, `message_read_counts`, `message_metadata`,
  `message_undelivered`, `message_file_asks`, `collected_items`, `room_deliveries`, `people_reads` and `chat_reads`.
- **What stays:** the room, its members, its agents, its settings and its title, the instructions and what the
  rounds wrote down, the room's situation note, and the marks that keep a message number from being given out again
  (`message_number_marks`). An agent's session is not touched, and neither is a chat service's own chat: a message
  the service hands over again is recorded again.
- **A room at work is refused:** while a round or words on their way to one stand in the room, the answer is 409
  `round-running`, since the round's answer would look for a message that is gone.
- **The event stream carries one `room-cleared` event** naming the room.

## An account's removal

The platform's permanent delete of an account reaches the receiver as one call of a platform administrator's
(`DELETE /accounts/{account}`, with `GET /accounts/{account}/removal` counting the same with nothing written,
`docs/api.md`, 「Rooms」). Whether the account may go is not the receiver's to judge: the web unit
decides that before it calls, and the receiver removes what is keyed to the number it is handed.

- **Only a platform administrator is answered:** the call comes under the console's token, or a key holding
  `receiver/removal:*`, with an `Owner-Key` the relation store names a platform administrator. A call under the receiver's own token, which every shell holds, is refused
  whatever it names.
- **Each of the account's private rooms is removed whole,** one after another, as a room's removal removes
  it (「Removing a room's registration」): its record, its picture, its folders, the agency's part and
  every holder of live state forgetting it. The private rooms are those the record keeps as the account's
  (`private_rooms`); a sealed one, which names no account, is no account's and is never taken. A room whose removal
  is refused, or whose agency part does not answer before anything of it is taken, stops the call before that room;
  one whose files could not all be taken, or whose agency part failed once begun, stops it after. What was taken stays taken, and calling again goes on with
  the rooms still standing.
- **The account goes out of every other room it is a member of,** its rows there taken with no line said in the
  room, the rooms and every other member standing; the relation store lets go of its memberships and its person
  tuple. The console's word on its presence is taken back first, so the
  rooms it stood in are told it is unknown.
- **Its record identity goes:** the row of the record's numbered people keyed by the account, the name it goes by,
  its mutes in any room and the pictures set on it with their files, in one write. Its number is never handed to
  anybody again: the lowest number the record handed to a person whose row is gone is kept (`record_sender_mark`,
  `docs/store.md`), and the next number is below it. The messages, reactions and files said under the number stay
  with the rooms they were said in, as their record.
- **Nothing else is the account's:** a row naming no account, a sealed private room, and the rows of another account
  (a membership it let in, an archive it set) stand as they are. The receiver keys nothing by an organisation
  unit, so an organisation unit's removal takes nothing here.

## Identity, and whose account acts

Every act stands for one account, read off what the act carries and never off a deployment-wide setting. Whether that
account may do it is the relation store's answer alone (「Who may do what」).

- **A sender stands for its own account only:** the web unit links a sender to the person whose own sender it is,
  and the receiver asks for no other link and makes none on anyone's behalf.
- **A messenger room is read as the account that owns the node its chat service reads it on:** the account it was
  added through, whose messenger account reads its people's words (「A room read through a person's account」).
- **An added room is owned by the account that added it,** the one the console relay names as `Owner-Key` on the
  addition (「Adding a room」).
- **An agent's run acts as that agent's owner account** (`GET /acting-account`); a run naming no agent acts as no
  one and is refused `no-agent`. A supervisor the agency names no owner for belongs to no account, and what it would
  tell goes to the private room of the default answerer's owner account.
- **What a chat service says of a room is asked through its room route** (bmo-chat's `GET /rooms/{roomId}`): whether
  the service holds the room, the agent's number there and whose one-to-one it is. These are the room's facts.
  Every screen and round reads a room's title off the receiver's own record, which follows what the room's chat
  service calls it (「A room's title」 below).
- **Who the agent is differs per room,** so it is asked per room, the room route's `identity`: the number the
  agent's words are filed under there. A chat service where
  the agent holds an ordinary account has the agent's own words under an ordinary sender number, and a receiver that
  derived the agent's identity from one service's token would count its own words as unread and fail to recognise a
  reply to itself. The number is where the agent's lines go, not which lines are the agent's: in a room read
  through a person's own account it is that person's number, which their own words share (「A room read through a
  person's account」 above), and whose every line is one is the one decision's (`docs/messages.md`, 「The
  archive」).
- **Every person's private room is found one way** (`docs/api.md`, 「Private rooms」): the room kept as the
  account's and owned by it in the relation store, else the one-to-one a chat service answers for one of the
  account's senders (bmo-chat's `GET /people/{person}/private-room`) that is private to the account, kept from then
  on. No configuration, chat service or flag marks a room as anyone's in particular. Where none is found, what would
  go there goes nowhere and the journal says so.
- **`owner-room` stands up a room on the record alone** (`docs/boundary-api.md`, 「The service and its commands」),
  the owner and the default answerer its members and naming no supervisor, so the default answerer answers it;
  the service's start keeps it as the private room of the account linked to the deployment's own sender, and it
  stands in for nothing else.
- **Whose one-to-one with the agent a room is, is a chat service's question too** (its `privateTo`). The
  receiver turns the answer into a user's private chat only where that person's sender is linked to a user
  (`docs/wake.md`, 「Who reaches the session」); a one-to-one with somebody linked to no user is an ordinary room.
- **In a room the console made, every supervisor answering it has a number of the console's own,** given as the
  room is stood up (`POST /supervisors`, `owner-room`), and a supervisor's words are filed under the number it
  was given and under its own name, the label its registration carries (where it carries none, the deployment's
  sender name for the configured `agent`), each message naming the agent that said it, so one room holds every speaker apart.
- **Every agent holds one number on the record,** under the record's own key, the one it was first given in
  whichever room: its words in every room the record numbers stand under it, and its kept picture with them.
- **Every account holds one number on the record too,** its record identity (「Console rooms and accounts」 above),
  whichever rooms it speaks in; the owner's own words stay under his own number.
- **Reaching an account without naming a transport** is its private room, kept in its record and carried to the
  providers its list names: a notice concerning the whole deployment goes to each platform administrator's, and
  a briefing to the account owning the agent that gives it (「Who may do what」). A notice that concerns another person goes to that person's private room instead
  (`docs/voiced-notices.md`). This is a destination alone: the room is listened to, removed, muted and judged as
  any room is, and nothing said in it carries more than its speaker's own account.

## One person's senders in the brain

The web unit knows which senders are one person's and the brain calls no unit, so the receiver tells the brain
(`docs/boundary-api.md`, 「The brain」). At the start and then every span `policy/person-joins.toml` sets, it reads
every person and the senders the web unit links to each, and posts one join for each person with two or more, the
owner's own number first among his. A link or a brain made since is covered by the next pass, and a call that fails
is said in the journal and made again then. With no brain configured nothing is told.

## What the brain is told happened

The brain wakes an agent for a promise that waits on something happening (the brain's `docs/design.md`,
「Schedules」), and the receiver tells it what happens (`docs/boundary-api.md`, 「The brain」). Each signal is written
with what it comes from and waits in `brain_signals`, so one that happens while the brain is down is told later:

| Event | Written | Subjects | `agent` |
|---|---|---|---|
| `spoken` | with a message's first writing, never when it is read again | `room`, and `person` where the message names a sender | the agent whose words they are |
| `job-ended` | with an instruction whose events name `job-ended:#<item>`, once for each item and run | `item` | |
| `use-ended` | with an instruction of the sort `use-ended` | | the agent it is queued for |
| `deployed` | from the units' deployment records (`docs/boundary-api.md`, 「The deployments」) | `repository`: the deploy root's folder name | |

Every span `policy/brain-signals.toml` sets, the queue is told oldest first and each signal is let go once the brain
has taken it; the first it does not take ends the pass, it and every later one kept. With no brain configured nothing
is kept.

## A room's title

- **A room's title is what its chat service calls the room now,** kept on the receiver's record so every screen,
  round and hook reads it there without asking a service. The service says it in two places, and either replaces
  the kept title: a message it hands over carrying the room's title, and its answer for the room (bmo-chat's
  `GET /rooms/{roomId}`) each time the receiver asks it afresh rather than reading a kept answer (「What is kept
  for a moment」). So a room whose service renames it, or comes to read another chat under the same number, takes
  the new title within a span of its facts being read, with no message handed again: the room list reads every
  room's facts.
- **The answer that titles a room is the room's own service's:** the first chat service its chosen list names,
  where the list was chosen; any service that holds the room, where it was not.
- **A service's answer replaces the title only of a room whose registration stands:** a room removed, or one never
  added, takes no title from an answer, so a removed room does not come back through it. A message handed over
  still titles a room it sees for the first time.
- **A title the service does not give changes nothing:** an answer or a message with no title, or an empty one,
  leaves the kept title as it stands, and a title equal to the kept one writes nothing.
- **A room added** takes the title the addition names, else the one its service answers then (「Adding a room」),
  and follows its service from then on as any room does. A room on the record alone keeps the title it was made
  under, since no service is asked of it, until a caller names another with `PUT /rooms/{roomId}/title`: the
  console retitles a person's own supervisor's private room as the person's name changes. A room a chat service
  carries is refused that write, its title standing as its service gives it.


## The room's situation

- **A room's situation note is the receiver's own row** (`room_situations`, `docs/store.md`), one a room, replaced
  when it changes. It is the room's live state, not the agent's long-term memory: the brain's `situation` rows are
  rules for a situation, and what the agent remembers beyond the room is the brain's. The note is written before a
  handoff, on a keepalive touch and, where live talks are told of the work, after a working round
  (`docs/instruction.md`, 「The situation note」).

## What is kept for a moment

- **A room's facts and the agency's list of agents are read once and kept for a short span,** rather than asked
  again for every room a request walks, every page of a room's line and every step of a round. The spans are the
  policy's (`kept.toml`): a minute for a room's facts, ten seconds for the agents, whose standing a wake turns on,
  and a minute for the account a chat service's person is linked to, which every typing mark and presence reads
  (「Typing and presence」). The sender a person's messenger account attaches as is asked once an hour for each
  person, service and setting, since asking runs a look on their node (「A person's messenger account」).
- **A room's facts are kept by road and room:** the answer of each chat service asked, a room the service does not
  hold kept as not held, a room the record holds alone read off the record each time and never asked of a service
  (「A room's chat providers」), and an answer that did not come kept not at all, so the next read asks again.
- **A chat service is waited for a few seconds, and one that did not answer is passed by for a while.** The
  receiver waits `road_answer_seconds` for a service's answer about a room, and for what it declares of itself and
  the owner's room it names, which the next reading asks again rather than passes by. No reading of a list or of a
  room's opening waits longer than that span on a service. Where none comes in that span for a room's facts, or the
  service cannot be reached, the service is read as not answering and is asked of no room for `road_silent_seconds`:
  a request that walks every room waits for a service that is slow or out of reach once, not once a room, and the
  rooms it would have answered for are read off what the record keeps. Within the span every reader of the facts
  reads the kept answer: the room list and one room, the message page's `by`, the wake, the roads a line goes out
  on.
- **A strict reading takes a chat service that did not answer for unread, not for one that holds nothing.** It reads
  the same kept answers and asks no more often, but where the answer turns on a service that did not come, could not
  be reached or is passed by, it is an error; what another service's answer settles stands. A room's members not
  listed are unread the same way, unless the service refuses to list them. The usage limit's lines alone read so
  (`docs/voiced-notices.md`, 「Rest and a run's fall」), since each lets something go on what it reads.
- **A chat service asking the receiver for a room is answered off what the receiver holds,** and no chat service is
  asked afresh for that answer (`docs/api.md`, 「The chat services」): the room's record and list of providers, the
  owner's private room by its number, what each service declared and said of the room as it is kept, and a service
  with nothing kept read as one that did not answer. A chat service may ask the receiver about a room while it
  answers the receiver's own question about that room, so an answer that asked a service again could start the
  same pair of questions again, with no end while either side can still open a connection. Each such exchange ends
  at the receiver's answer.
- **The agents are kept as the agency's one list,** awake or not, and every reader of an agent's registration reads
  it: the wake, the answerers of a room, the room list, a page asked by an agent, the labels a room is told. The
  room list reads it once for all its rooms. The wake reads an agent's label and call names off this list alone,
  so a label or call names changed at the agency are what the wake matches within ten seconds
  (`docs/wake.md`, 「The names and the window」).
- **What the receiver changes itself is let go at once:** an agent it registers or takes out lets the kept list
  go, and a room added or removed lets go what is kept of that room. A change made elsewhere is read once the span
  has passed.
- **What a chat service lists is kept longer than a moment, in the store, and read beside the call.** A room's
  members and an account's rooms and contacts are the store's rows, not this span's answers, and a reading of one
  never waits on the service it is listed by (「A listing is read beside the call」 below).

## A listing is read beside the call

- **A list a chat service gives, a room's members or the rooms or contacts of an account, is answered off what
  that service last listed, kept in the store, and is asked again beside the reading that needs it.** The
  reading answers from the row, with the moment the service listed it; the ask goes in a task of its own, and what
  it brings back stands for every reading after. So a room whose service takes ten seconds to answer is read in
  the time a row takes, and one chat service that is slow, or reads through a person's node, holds up no screen,
  no wake and no round. The spans are the policy's (`kept.toml`): a minute for a room's members, thirty seconds for
  a page of an account's rooms or contacts, each listing measured on its own. A page of an account stands keyed
  beside the messenger account it was read through, as the sender that account attaches as stands keyed beside its
  own setting: a person setting another account to read through is given a page of its own, and never the rooms
  and contacts the old account stood on.
- **One listing is asked once, and once a span.** What stands kept within its span answers with no ask at all.
  Past it the ask starts beside the reading, and no second reading starts another while the first still runs: one
  ask stands per listing, and every reading waiting on it is told the moment it ends, each for the bound it names
  itself and none longer. A reading that waits on nothing takes what stands kept or answers with no list at all.
  The answer is written before the ask is let go, so the next reading never starts a second ask for what is
  already kept. The same holds of the sender a person's messenger account attaches as, which is asked beside the
  call that reads the account and whose failure is kept with it (「A person's messenger account」).
- **No chat service is waited on without a bound.** One listing ask runs `listing_ask_seconds` and no longer; past
  that the service is read as not answering and the ask is let go. A reading waits for a listing only where it
  cannot answer without it: the first listing a room ever had, a new one where the reading answers off a listing of
  its own span alone (below), or a screen's own listing where nothing usable stands kept. The bound it waits is the
  one it names itself: `road_answer_seconds` for a room's members, `listing_wait_seconds` for a screen's own
  listing. No reading waits longer, none waits at all where a listing stands that answers it, and none waits where
  the road refused the listing in earnest, since that refusal is itself the narrow answer. A screen asking for a
  list nothing usable is kept of is answered with the plain sentence that the list is being read once it has waited
  that bound, and its next reading takes what came in.
- **A listing that failed is kept a while before it is asked again,** `failed_ask_seconds`, whether the service
  refused it or answered nothing. While that span stands the listing is not asked again at all, whatever the age of
  the list standing kept beside it, so a road that fails fast is asked once that span and not once a reading, a
  room or a screen; what stands kept answers meanwhile, within its own bound. Past the span the ask goes out again
  beside the next reading, whatever the row has been answering with in the meantime, so no road is left unasked for
  good and no refusal outlasts the service that changed its mind.
- **A refusal the service means takes its own list away with it.** Where a road answers a listing with a refusal
  that will stand until something changes — its account no longer stands in the room, the room is not its, it lists
  no such thing — what it listed before answers nobody from then on, and every reading is given that refusal as it
  stands until a listing comes after it. What fails after it and says only that the road cannot answer right now
  takes nothing over the refusal: it is the refusal that answers, and the room is not read off the list from before
  it nor off its own record, until a listing comes. The refusal is the answer, not the end of the asking: the
  listing is asked about again each `failed_ask_seconds`, so a service that takes listing up again, its account let
  back into the room, is listed and the room answers off that list again. A refusal that says only that the road
  cannot answer right now, being busy, still reading, asked too often or fallen over, is read as the road answering
  nothing at all, and what stands kept goes on answering within the bound below.
- **Where a room's members were never listed, the wake reads it off the room's own record, and so does the send
  answering there.** That is the people whose words its record keeps there on that road, a set wider than the
  service's list, since it holds whoever spoke there and has since left. Only a reading that carries words into the
  room reads it so, so that the first message in a room never listed is not lost and the supervisor the wake called
  in by its account answers there in that account rather than the owner's; the record calls nobody in to lead a
  room, to govern one or to read one, and it answers nothing of a room whose listing has stood while its road was
  quiet past the bound below. A room on the record alone has no members to list and is read as one.
- **A listing never widens what a room lets anyone do.** Who may read a room, who leads it, who answers it and who
  sits in its audience are judged from what the room's record says beside the last listing, and where no listing
  stands the narrow reading holds: the supervisors the room names answer it, none is called in by its account, and
  the room reads external to every audience. A member who leaves a room keeps what the list gave them for no longer
  than its span, and once its asks have gone on bringing nothing across `listing_stale_seconds` what is kept
  answers nothing at all: a chat service out of reach that long takes back what its list had let, and grants
  nothing new. That bound is measured between the asks, from the first one that brought nothing after the last
  listing to the last of them, and not from the listing nor from the present moment, so the asks themselves have to
  go on bringing nothing across the whole bound. One ask that brought nothing is no quiet however long ago it was
  answered, and a room or a page nobody has read has not been asked against meanwhile, so it holds a list that is
  only old, and an old one answers at once beside the ask of a new one. Once the bound is reached the list is taken
  back and stays taken back until a listing comes in, whether or not anybody reads meanwhile, so a road out of reach
  keeps its room narrow rather than opening it again between two readings.
- **A reading that decides who hears a round, or who governs a room, takes nothing from a listing past its span.**
  Whose audience a round is said before, and whether an account governs the room, are judged off a listing within
  its own span alone: the new one is waited for within `road_answer_seconds`, and where none comes the narrow
  answer holds, since a person let in since must not be spoken before, nor a person who left read as standing
  there. The conversation list, a room's leaders, the wake and the send answering there go on answering at once off
  what stands kept, each within the bound above. A round reading another room for the words it hands in is a reading
  of that room and not a carrying of words into it, so it takes what stands kept and no more.
- **The journal says one line for each listing it asks,** naming the list, the room or the account it was read of,
  the road it was read from and what asked for it: a route, a wake, an audience, a send or a start. Nothing is
  said for an answer read from what is kept, so one line a span for each room is the whole of what a chat service is
  asked to list.

## The open-file ceiling

- **The receiver watches how many files it holds open against the ceiling the system sets for the process,** every
  `check_seconds` the policy sets (`open-files.toml`). Every connection it opens or takes is one of those files, so
  at the ceiling every call it makes and every connection it would take fails, each saying there are too many open
  files.
- **The journal says so once as the count reaches `near_percent` of the ceiling,** with the count and the ceiling,
  and once more as it falls back under; between the two it says nothing more. The ceiling is read afresh each
  time, so one raised while the receiver runs is the one the next reading measures against.
- **Where the system does not list a process's open files or does not bound them,** nothing is watched.
- **A chat service is reached through one client per road for the receiver's whole life,** whose connections are
  kept open and used again by the next call (`docs/boundary-api.md`, 「The chat services」); a call that ends hands
  its connection back.

