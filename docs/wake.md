# When an agent wakes

How the receiver decides who wakes an agent of a room and the window a room keeps, and how a woken session takes
its rounds.

## Who reaches the session

- **A room's designated agents are the supervisors it names,** its `supervisors` (`docs/api.md`,
  「Supervisors」). A room that names none is answered by the supervisor whose registration names, as its
  `ownerAccount`, the user the account model links the person's sender to, where the room's road says it is a
  one-to-one with a person; the first by name answers where more than one supervisor names that user. The
  owner's private chat and every room on the record alone naming none are answered by the default answerer, the
  platform's own BMO: the agent the receiver's configuration names, whose account is the road's own voice that
  carries those rooms. No setting moves it; a room answered by another names it or carries its account. A chat service's group room naming none is answered by the supervisors
  whose accounts stand in it (below), and by nobody where none does: the default answerer would answer it in the
  owner's own account, and a room is kept from that by naming nobody. A room naming none is answered alone in the owner's private chat
  and in a user's own private chat.
- **A supervisor whose account stands in a chat service's room answers it, named or not.** A room whose
  member list on its chat service holds one of a supervisor's accounts there (the agency's `docs/supervisors.md`,
  「Its accounts on chat services」), matched by the service's key and the member's number, has that supervisor
  among its designated agents beside the ones it names: inviting the account is calling the supervisor in. Such a
  supervisor's words go out through its account; a named supervisor whose account stands nowhere in the room
  answers in its owner's own account, behind its name tag (`docs/receiver.md`, 「A room's chat providers」). The
  member list is read off the last listing kept in the store, and the room is listed again beside the weighing of
  a message rather than inside it: a wake waits on the first listing of a room no longer than
  `road_answer_seconds` and on nothing after it (`docs/receiver.md`, 「A listing is read beside the call」). A
  service that cannot list its members adds no supervisor. Where a room's members were never listed at all the wake
  reads the room off its own record, the people whose words it keeps there on that road, a set wider than any list
  of the room's members, since it holds whoever spoke there and has since left. Only the wake and the send
  answering there read a room so: what the record names leads no room, governs none and reads none. The send judges
  itself by that same evidence, so a supervisor the wake called in by its account answers in that account and not
  the owner's (`docs/receiver.md`, 「A room's chat providers」). Once a listing has stood and its asks have then gone
  on bringing nothing across `listing_stale_seconds`, the record answers nothing either, and the room stays shut
  until a listing comes in.
- **In a one-to-one, a supervisor's own account is the room's alone.** A person's private chat with a supervisor's
  own account holds that account, and its supervisor answers the room alone, as a user's own private chat is
  answered; the room is listened to as the room list's rooms are, since starting it called that supervisor. The
  default answerer's account is the service's own, which every person's private chat with the service holds, so
  it calls nobody into a one-to-one: the person's own supervisor, or the default answerer, answers that one as
  ever.
- **A supervisor standing in a room may be turned off there,** named or by its account, and on again
  (`PUT /rooms/{roomId}/supervisors/{supervisorName}/answering`): it stays in the room, its account a member still,
  and answers nothing there while it is off. A room whose every supervisor is off is answered by nobody, never by
  the default answerer in their place. The supervisors that answer a room are those standing in it that are on.
- **A user's own private chat whose person owns no awake supervisor falls back to the default answerer,** and
  the journal says once for the room that the fallback was taken.
- **A supervisor answers through a chat service only where the delegation chain lets its account use it.** Words a
  chat service handed over wake a supervisor whose registration names an account, its `ownerAccount`, only where
  the web unit's delegation chain resolves the setting `chat.services` for that account to a list holding the
  service's key (the web unit's `docs/accounts.md`, 「A person's messenger accounts」; bmo-chat's `docs/chain.md`).
  The chain is asked as the words are weighed and nothing of its answer is kept. Until a link narrows the setting
  every chat service stands for everyone: a resolution in which no link of the account's chain says a word, which
  answers the default the setting was declared with, narrows nothing, nor does a chain that declares no such
  setting or on which the account does not stand, so no room changes until a value is set. A chain that cannot be read keeps the
  supervisor out as a narrowing would. The rule holds however the supervisor would be woken: named by the room,
  through its account standing there, as a one-to-one's own supervisor or by a member's call, and the journal
  names why a supervisor was kept out beside the room's other reasons. It holds as well for what the supervisor
  says through such a service, whatever opened its round (a quiet instruction, a job's end, the agency's news): an
  answer its round writes for a room answered on that service is not sent, the round ending as a silent one does
  and the journal saying why, and a send its tools ask there is refused with the same reason. The fixed lines an
  agent says of a usage limit and its lifting are judged so before each send, and their copies to the room's other
  chat services too (`docs/voiced-notices.md`, 「Rest and a run's fall」). A supervisor whose
  registration cannot be read is kept out of both as the chain would keep it. A supervisor of no account is the
  platform's own and is not judged, and words on the record alone come through no chat service.
- **A chat service's group room is never answered alone.** Whoever it names, one supervisor or several, a person's
  words there wake on the four grounds below alone: a call, a reply to the agent's own words, the room's open
  window, or an answer watch on the sender. A room on the record alone that names one supervisor, and that no other
  agent answers, is answered by it alone as a private chat is, every person's words reaching its session with no
  name.
- **A group room is answered by its leader's BMO where it names one.** The console makes a group room naming the
  supervisor of the person who made it, so that supervisor alone answers the room and no other member's does; a
  group room naming none carries none, and the default answerer answers it. The journal says once for a group
  room which BMO answers it. A member's own BMO reads the room without answering it (`docs/api.md`,
  「Messages」).
- **A member calls their own supervisor into a group room by name: membership is the call right.** A person whose
  sender the account model links to a user, a messenger's identity or an account's record identity alike, and who
  is a member of the room wakes the awake supervisor that user owns by calling it by its name, though the room does
  not name it: that call reaches the supervisor's session as a call does, and opens its window in the room. A
  member is a person whose words came over a chat service carrying the room, which holds them among the room's
  people, or an account the room holds among its console members (`docs/receiver.md`, 「Console rooms and
  accounts」); no grant is asked of either, and nobody who is neither calls it. Without membership, or without the
  name, the person's own supervisor only reads the room.
- **One rule for every designated agent.** The receiver decides for every designated agent of a room by one
  rule, every supervisor alike, over every word filed in the room, a person's or an agent's, and never wakes an
  agent with its own words.
- **A user's own private chat needs no name and no open window,** the owner's and every other user's alike.
  - Every account's private chat is its private room, found as anyone's is; no room is marked a platform
    administrator's (`docs/receiver.md`, 「Identity, and whose account acts」).
  - A user's own private chat is a room its chat service says is a one-to-one with the agent (its `privateTo`),
    with a person whose sender is linked to that user (`GET /senders/{sender}/user` on the web unit), so it holds
    only once the account model links them. The owner's own one-to-one on a messenger is such a chat, his sender
    being linked to his user like anyone's.
  - A BMO's private room in the console is such a chat too: the record room written as the supervisor was added,
    one-to-one with the supervisor's owner account by that account's record identity (`docs/receiver.md`,
    「Console rooms and accounts」), so that account's words wake it with no name and no open window.
  - A room its chat service answers as a group with no `privateTo` is no one's private chat, whoever is in it, a
    room only the owner's own account is in among them: words there reach the session on the four grounds below
    alone.
  - The round tells the agent which of the two a room is (a user's own chat or a group)
    since in a group most words are not for it.
- **A private chat needs no name for a person's words alone.** An agent's words filed there, another agent's
  answer in the owner's private chat among them, wake an agent on the four grounds below and not because the chat
  is private, so two agents answering one private chat do not wake each other on every answer.
- **A room that names supervisors never reaches the default answerer** unless it names it among them.
- **A supervisor of an account that has left is woken nowhere; its machine decides nothing.** Every supervisor's
  session stands on this machine, the administrator's in his own user and every other account's in its isolation
  node here, and a person's PC is only a resource its programs reach (the agency's `docs/account-isolation.md`,
  「The scope」), so whether the PC bound to an account is attached never keeps its supervisor from being woken or
  its quiet instructions from being handed. An account the web unit says has left is woken nowhere again, and its
  quiet instructions are let go; a web unit that cannot be asked leaves the supervisor standing.
- **A supervisor with no voice a room's services take is woken nowhere there.** A supervisor with no account of its
  own in a chat service's room answers it in its owner's account, and one whose registration names no owner account
  has no voice there at all (`docs/receiver.md`, 「A room's chat providers」); a person's own account is spoken in
  only where the room's avatar switch is on (「A room's avatar switch」), so in a room with it off a supervisor with
  no account of its own is woken nowhere. Where it has no voice, or where a service
  on the room's list does not take its owner's account, its `human-avatar` mode not standing or the room read in
  the owner's account alone, words that would wake it are kept and wake nothing there, and the journal names why.
  A supervisor holding the account the service answers the room by is not held by it. The room's answerers say
  which voice each one has (`docs/api.md`, 「Rooms」).
- **A supervisor of an account that left is woken nowhere again,** as the same answer of the web unit says
  (`left`): words that would wake it are kept and wake nothing, and a quiet instruction for it is let go.
- **A read-only room wakes no agent at all** (`docs/receiver.md`, 「A read-only room」): its messages are kept
  and stand in the archive, and no ground below is weighed for them, a call by name, a reply to an agent's words,
  an open window and a picture alike. The owner's answer to a job's open question is still handed to bmo-job,
  since that wakes no agent.
- **Only a room the receiver listens to wakes an agent.** It listens to the rooms the console's room list
  holds: an added room, a room naming supervisors, a pinned
  room, and a room on the listen list (`docs/store.md`, `allowed_chats`), less every room the owner denied
  (`denied_chats`), which is how a room is kept and never answered. The private room of the account linked to the
  deployment's own sender is listened to by the same lists and nothing more; the receiver's start puts it on the
  listen list once, the first time it is found, unless it was denied, so a deployment that listened to it goes on
  hearing it. Every other
  room's messages are kept and stand in the archive, and nothing past that is decided for them: no ground below
  is weighed, no session starts, and the start-up backlog passes the room by. The owner's answer to a job's
  open question in his private chat is still handed to bmo-job.
- **Four grounds, decided before any gate or session.** In any other chat the receiver itself decides, and a
  message reaches the agent's session on exactly four grounds: it calls the agent by name, it replies to a
  message of the agent's own, that room's window is open, or the agent keeps an answer watch on its sender there.
- **An answer watch is a supervisor's wait on one person in one room** (`docs/store.md`, `answer_watches`). Every
  message there whose line stands under that sender wakes it, a filed agent's line among them, whether or not the
  window is open. It opens no window, and only the supervisor closes it: no message, reset or time does. It wakes
  only a supervisor among the room's answerers.
- **A message of the agent's own is one the room's record holds as its words:** the row names the agent whose
  words it keeps, set there by the one decision that settles whose every line is (`docs/messages.md`, 「The
  archive」), on its answers, every message its tools put in the room and the lines the receiver says itself in
  the room's voice alike (`docs/messages.md`, 「What an agent can send back」). No ground is weighed off a
  sender's number, the answer watch excepted, which is matched by the sender a line stands under: in a room read
  through a person's own account the agent's lines and that person's share one number, and the row alone tells them
  apart. A line sent on a messenger is kept under the number the messenger gave it, which is the number a reply
  there names (`docs/unified-bmo.md`, 「The cases」), and a reply a messenger hands over to its copy of a message the
  record numbered answers that message (`docs/receiver.md`, 「A room's chat providers」). So a reply on a messenger
  to an agent's line, a voice note among them, is a reply to that agent's words and wakes it, in a room with
  several answerers too, and a reply to the person whose account carries the agent's lines is no reply to the
  agent.
- **A file is held to the same grounds as words,** read off its caption (`docs/room-files.md`, 「Who a file
  wakes」): its caption calls the agent, it replies to a message of the agent's own, the room's window is open,
  it stands in a private chat that needs no name, the owner's file in the owner's own chat among them, or an
  answer watch is kept on its sender. A picture with no caption in a group whose window is closed wakes only an
  agent watching its sender.
- **Everything else is cut at the receiver** (no queue, no gate, no round) whoever sent it, files and words
  alike: nothing outside the grounds above wakes an agent. A rule the brain holds for a situation is no ground
  either — what it asks done with a person's pictures is read within a round the grounds above opened. A quiet
  instruction is a wake of its own that opens nothing for the room (`docs/bmo-window.md`,
  「Quiet instruction」).
- **A conversation already running in the room is no ground:** it admits nothing the window would not.
- **A person's message the room keeps and no agent takes says why in the journal, once for that message.** The
  line names the room and the message and the one stop that held it before every agent: a room not listened
  to, archived or read-only, a message at or before the room's read position, a muted sender. Where the room was weighed agent by agent, it names each
  designated agent with what kept it out: no call, no reply to its words, its window closed and no answer watch on
  its sender, its road closed by the rest, its account left, no conversations standing. A message an agent filed,
  or one the room's record keeps as an agent's line, is no word owed an answer and says nothing; the owner's answer
  to a job's question, handed to bmo-job, says nothing either.
- **A conversation that took a person's words and lets them go unanswered says so the same way**, once with
  the messages it held: a round its agent's road cannot take under the rest (「The room's queue and the round」),
  words a restart left unread in a room whose answerer's road the rest closes, and words given back by rounds
  that failed the policy's limit. Words the rest held stay unread, the owner's private chat's among them, and
  are answered as the rest lifts (`docs/messages.md`, 「Backlog」).

## A supervisor of one room

- **It is woken in its room alone** (the agency's `boundRoom`), is never the supervisor a person's own private chat
  or a call by name outside its room reaches, and no chat account calls it anywhere.
- **Its words stay there.** It sends to no other room and no other room's answer is brought to or from it: an
  answer of its own is never relayed, and what concerns it that would go to its owner's private room goes to its
  room or nowhere. A job's notice it cannot answer is said there in the room's voice.
- **Where it answers, one agent takes each message.** Of those a ground holds for, the first called by name (the
  longer name where two stand at one place), then the one replied to, then the one whose window opened last, then
  one watching the sender. An agent's line is weighed with its writer among them, its own name in it calling
  nobody, and where the writer comes first nobody is woken. Rooms it does not answer are weighed as ever.

## The names and the window

- **The names matched** are the agent's registered label and its call names, the `aliases` the agency serves on
  `GET /supervisors` as one line, the names separated by commas. A changed label or call name is matched once the
  receiver's kept list of agents is read again, within ten seconds (`docs/receiver.md`, 「What is kept for a
  moment」).
- **A name is matched as a word,** without regard to case where it is written in Latin letters: only where no
  letter stands right before it, and where what follows it is the end of the words, a character that is not a
  letter, or a Hangul letter. So a Korean particle or a punctuation mark may follow a name and still call the
  agent, while a name standing inside a longer word calls nobody: a Latin name followed by a Latin letter, and
  any name with a letter right before it, as a Korean name ending another Korean word.
- **The window is the length the agent's row keeps,** and the policy's three minutes wherever the row names none,
  one length for every room; each room holds its own for each agent that keeps one, stored in the receiver's
  database.
- **A call opens it the moment the receiver sees the call,** so what the caller adds before the answer needs no
  name either.
- **While it runs, new messages keep streaming into the same session.** The agent decides each round whether to
  answer or stay silent because the messages were not addressed to it (group chats only: members talking to each
  other are left alone). It says words only with `say`; a round that says nothing sends nothing.
- **Two things restart the window and no others:** an answer that goes out, and a call. Each answer restarts it,
  so a follow-up needs no name; the conversation ends once the window has run out with nothing left to read.
- **The room merely speaking again does not restart it**: that would let a room that talks among itself hold the
  agent awake with no one ever calling it.
- **A round that ends in silence leaves the time it already had to run out** because passing over
  what a room said is not answering it, and a window that grew every time the agent stayed quiet would hold a
  session open through a conversation it is not in.
- **A round that sends nothing at all is written down.** Its ending is a judgement of the stage `skipped` with the
  verdict `SKIP`, under the last message the round read, or under none where it read nothing of the room, and its
  `detail` is null: the round names no reason. The stream is told the same as `skipped`, with the room, that
  message and the verdict. A round that sent a line writes none.
- **The line the agent says for words handed to it is an answer** (`docs/messages.md`, 「Words handed to the
  room's supervisor」) and opens one as any answer does: the room has been spoken to, so what anyone there says
  back needs no name to reach the session. Words handed to the agent and not yet said open nothing, since nothing
  reached the room.
- **The open window is stored in the receiver's database,** and a round of the room's own that ends while such a
  window is running leaves it alone rather than closing the room behind it. A restart in the middle of a
  conversation does not close it either.
- **Every write of it is told on the event stream** as a `window` event naming the room, so a screen standing
  on the room reads the new time the moment a call opens it or an answer restarts it.
- **Its close is told on the stream too,** as a `window-closed` event naming the room, the agent and `closedAt`,
  the moment it closed, so a screen stops its countdown and a unit reading the stream needs no asking again. A
  window closes by its time, when the end last written for it passes, and early, when the conversation that
  opened it closes it before then. A window an opening restarts before its end has not closed: the opening moves
  its end, and only the end that stands closes it, once. The receiver watches every end it writes, and as it
  starts every end its database holds still to come.

## The owner's own words

- **The owner's own words are those filed under his sender,** on a messenger and in the console alike: words the
  account the web unit links to his sender says in the console stand under it, and another account's words stand
  under that account's record identity (`docs/receiver.md`, 「Console rooms and accounts」).
- **A round is the owner's where every person whose words it took is the owner,** whatever room it is in; an agent's
  line neither grants nor takes that, and a round of no person's words is nobody's. The words that join a working
  round are held to it (`docs/instruction.md`, 「What came in meanwhile」).

## Replies

- **Answers go out as plain messages, and pinning one to a message is the agent's own judgement.** A `say` is sent
  as a reply only where it is pinned: to the message its `replyTo` names, by that message's number in the target room,
  or, where it names none, to the newest message the round took, in a room whose chat service declares it can point
  an answer at a message and through a road that is not a reader's. Where a chat service cannot, the words simply
  land in the room. A round no person's words opened pins nothing by itself.
- **Nothing checks the number beyond the room's record:** the chat service refuses a message it cannot reach, and
  the answer reaches the room either way.
- **A message that replies to another names it** in its line as `[reply:<id>]` (`docs/messages.md`, 「The line
  grammar」); the target's words are read from the room by that number. A reply whose sender chose a part of the
  target to quote carries that part as a `quote:` note under its words, cut at the policy's limit, since the part is
  what the reply answers.

## Folds

- **Answers go out unfolded.** No send asks a fold, whatever its length, and the send carries `fold` false to the chat
  service. A road's dialect declares whether it can fold (its declaration's `foldable`).
- **The copy the room's record keeps carries the same decision** to the room's other providers, and every other
  line the receiver carries to a provider (a person's words, a forwarded copy, a line the record keeps) goes
  unfolded.

## The room's queue and the round

- **A message that is to reach the session goes through its room's queue, which holds it no time:** the round
  policy's `queue_ms` is zero, so the message is handed over the moment it lands, woken or forwarded to the
  conversation already talking, together with whatever else landed in the same instant. Words that land once a
  send of the lane's round works join that send, its own room's or another lane room's (`docs/bmo-window.md`,
  「The openings」, `push`), so nothing is held back to be gathered. A room keeping a program of its own is a lane
  of its own, and its words wait for its own round.
- **A lane that stands still is taken up again.** Where words or quiet instructions wait, or a round stands, the
  round policy's `stalled_seconds` while nothing of the lane is at the agency or folding, its rounds are stopped,
  its round lock renewed and what waits handed on afresh, the rows handed to its rooms pending again.
- **The queues can be held.** Whoever holds an agent's conversations may hold every room's queue: a timer that
  fires while the hold stands waits until it is let go, and everything gathered by then is handed over as one.
- **An empty queue has no timer,** so a quiet room costs nothing, and a busy one's words join the send already
  working rather than each opening a run of its own.
- **Quiet instructions, touches and the start-up backlog do not queue.** The start-up backlog is one round per room
  and agent its unread lines wake, in a room the receiver listens to, handed in room order by the backlog's rule
  (`docs/messages.md`, 「Backlog」); its lines are read as the round goes out, a room with nothing waiting is not
  served, and a line served is not served again.
- **A lane answers one round at a time, and a round is over only once its send has ended.** A supervisor's
  rooms share one lane, but for each room keeping a program of its own, whose rounds go on a lane and a session
  of their own beside the others (`docs/unified-bmo.md`, 「A room with a program of its own」). The agent's sends
  are calls inside the send, each waiting for its road's send, so the next message never starts a second run of the
  same session while the send works.
- **A line that did not go out is sent again.** A `say` of the round is tried on the road the round answers on up to
  the round policy's `[send]` `tries`, `gap_ms` apart; a send that put nothing in the room says why in the journal
  and in the answer the agent's tool gets. A send that failed after it may have reached the chat service, its request
  broken once it could have been read or its success answered in a shape the route does not have, is not tried again,
  so the room never reads the line twice; a road that carried the line and gave it no number has sent it, and the
  record keeps it under its own number (`docs/unified-bmo.md`, 「The cases」). A line that went out restarts the room's
  window; a send that failed fails no round, and what the round read stays read (`docs/messages.md`, 「Read marker」).
- **What arrives while a round is running waits in its room's buffer** and is read when that round hands over or is
  pushed into the working send of its lane.
- **A round goes through the receiver's own parts, every agent's conversations alike:** the send composed by the
  window is carried into the agent's session through the agency (`POST /sessions`, `GET /sessions/{sessionId}`,
  `POST /sessions/{sessionId}/messages`, and its `session.changed` events on the event stream, ending as the send's
  end); every
  agent's round, every supervisor's alike, opens the same way, and what the agent says in it goes out as its own
  sends (`docs/instruction.md`, 「What it is」), each handed back to the receiver as filed. The round's session is
  noted, a failed round of the agent's own raises its failure order, and the failure orders are looked over on the
  conversations' own clock.
- **A room's words go into the working send.** Words the room queue hands over while a send of a lane's round works,
  its own room's or another lane room's, are pushed into that send
  (`POST /sessions/{sessionId}/words`) as they arrive, each line keeping its room
  tag, with the quiet instructions delivered meanwhile where the send is the round's own and for its room
  (`docs/bmo-window.md`, `push`). The agent judges each message and answers it with its own sends
  (`docs/instruction.md`, 「What came in meanwhile」). What the agency says was `delivered` is the round's; another
  room's delivered words settle into that room's own read mark and conversation, and what is `waiting` or `refused`
  goes back to wait in its own room and is offered again at the next look while the send works. A room keeping a
  program of its own is a lane of its own, and waits for its own round.
- **What no push put in opens the next round.** A message pushed into a round opens no round afterwards; only words
  the round did not take open the next.
- **A round folds its session only past the fold share:** once its send has ended, the session is folded as
  work of its own where the context the agency reports it carrying after the round's last send (its session
  state's `context`, `carried` against `window`) has reached the
  session's fold ratio, and not otherwise. The ratio is the agency's, read with the session's state
  (`foldRatio`, the compaction threshold of the supervisor the session runs for); where the state
  names none, the resident-run policy's `fold_ratio` stands in.
- **The fold is the agency's command, and the brain is told of it.** The session is first asked one quiet round to
  consolidate its brain (`docs/unified-bmo.md`, 「The brain's consolidation」), which the fold never waits on
  past its end or its failure. The receiver then asks the fold of the session
  (`POST /sessions/{sessionId}/folds`), the program's own compaction, with no words to the agent and nothing
  said in any room before or after it; once the agency answers that the session folded, the receiver reports the
  fold to the agent's brain
  (`POST /brains/{brainId}/folds`, the session's id as its key, `docs/boundary-api.md`, 「The brain」), so what the
  brain marked as handed to that session may attach to it again. A fold the agency refused is reported to nobody,
  and a session whose program carries its own fold is folded and reported by no one here.
- **A session whose program carries its own fold is never folded by the receiver:** where the session's state
  says so (`foldsItself`), no fold is judged or asked for it, whatever its context; the journal says it once for
  the session, "the program carries its fold".
- **A round whose send ended and whose session does not fold says why** in the service's journal, where
  the reason is other than a context under the share: no session held, no context the session's state names (a
  state that could not be read, with the agency's answer, among them), a fold of the room already under way, or
  the session past its cache lifetime.

## An agent's reset

An agent's reset is the agency's (the agency's `docs/supervisors.md`, 「Starting it afresh」), asked through the
receiver's `POST /supervisors/{supervisorName}/resets` with the rooms the receiver names (`docs/api.md`,
「Supervisors」): it moves the agent's reset point, publishes the cut-off, and then tells each unit holding the
agent's rows to take its own. Both go under the kind `supervisor-reset.created` and are told apart by their
fields: a cut-off names the `point` alone, a reset names its `ranges`.

- **The reset point is the agency's.** The agency answers it as `resetPoint` at its read of the supervisor's
  reset point (`docs/boundary-api.md`, 「The agency」), and a send asked in a round that began at or before
  it is refused (`docs/chat-mcp.md`, 「Call context」). Each such ask reads the agent's reset point afresh and
  judges the round by the later of that point and the one the receiver keeps (`docs/store.md`, 「The settings」),
  keeping the point it read; the kept point alone stands where the agency does not answer or holds no supervisor
  of the name. A reset the receiver did not hear, published while its stream was down and no longer kept by the
  agency, still overtakes the rounds it cut off.
- **The cut-off is the live signal,** heard for as long as the service runs. Its point is kept as the agent's
  reset point, a later point in place of an earlier one. Everything waiting for the
  agent's rounds in every room is let go unread: the words its rooms' queues are gathering, the words its conversations hold or wait on,
  the words a push took for a working send that the agency has not yet answered for, and its quiet instructions,
  among them those such a push took, whose rows are let go as `reset` so no round takes them again. The rows are
  settled as the cut-off is heard, whatever the agency later answers the push; a push it overtook adds nothing to
  its round and gives nothing back to wait (`docs/bmo-window.md`, 「The openings」, `push`). An agent whose
  conversations do not stand in this process has nothing waiting. A send under way is the agency's to stop, and
  a stopped round ends as any stopped round does.

- **The reset** names the ranges it took, the rooms it took them in and the runs its own log named, once the
  cut-off has let go what waited for the agent's rounds. The receiver takes its own rows of the ranges the event
  names, in one write:

  - **The conversation range** takes the whole record of each room the agent answers alone (its messages and
    the receiver's read mark of it) and, in every room, the agent's own quiet instructions and the windows its
    rooms hold for it.
  - **The run records go with them:** every record of a room the agent answers alone, read by the run name
    the room's chat runs open with, and every record written under one of the agent's own runs, whose names
    the event carries from the agency's log. A chat run's name says its room but not the agent that ran it, so a
    shared room keeps the records of the runs its other agents ran and loses only this agent's.
  - **The person range** takes the marks the agent's book of each room has read.
  - **A room counts as answered alone** where the event names it so and the receiver's own record holds the
    agent as its one answerer, so a room another agent also answers keeps its record whatever the event says.
- **What stays, whichever range:** the rooms themselves and who answers them, their titles, their settings, the
  files their messages carried, and the lowest number each room's record has handed out, so a number whose
  message went is never handed out again.

## Quiet instructions

A quiet instruction reaches an agent's session as `docs/bmo-window.md`, 「Quiet instruction」, states.

- **Every instruction carries its cause, and the cause decides whether it waits.** A row is a room reply or
  housekeeping, as its producer declares it (`docs/api.md`, 「Instructions」, `cause`):
  - **A room reply** answers something a room or the owner asked or set going: a research run's result
    (`research-ended`), a delegate's or a worker's answer, a job's ending and report, a reminder or a watch come
    due (`use-ended`), words handed to the room's supervisor, a relayed answer, an
    instruction typed on the console. It starts the agent's round by itself the moment the pass finds it, on a
    session past its cache lifetime too: that round replaces the session through the handoff and the transcript
    exactly as a room's own round does (`docs/unified-bmo.md`, 「Replacing the session」), and no person's words
    are waited for. A row whose producer names no cause is a room reply.
  - **Housekeeping** is a record for the agent alone that nobody is waiting on: every row marked `agent_only`
    (the tool host's changes, a document reload, a failure order, a run past its clock) and the deployment
    briefing. On a session past its cache lifetime (`providers.toml`, `cache_minutes`, else
    `keepalive_idle_minutes`) a housekeeping row that would open a round of its own stays pending and waits for
    the next round anything else opens, which carries it; waking a cold session for it would pay its whole
    prefix again for nothing. The keepalive touch is no row and never wakes such a session either
    (`docs/bmo-window.md`, 「The touch」).
- **A row keeps the unit or source that published it.** `POST /instructions` may name it as `publisher`; where
  the row carries none, the receiver takes the first word of its `kind` and keeps that with the row, and a row
  naming neither stands as `the system`. The round the row reaches names what it kept (`docs/bmo-window.md`,
  「Quiet instruction」).
- **A pending room reply is an obligation the receiver keeps until a round has taken it.** It carries no age and
  nothing lets it go for having waited. The pass looks at every pending row on each tick, at every opening of
  the agency's event stream (「What the agency's events wake」 below) and as the receiver starts, and hands each
  reply it finds. A row handed into a round that fails goes back to pending, its failure counted only where the
  agency answered it (`docs/bmo-window.md`, 「Quiet instruction」), so the next pass hands it again; while the
  agency does not answer, the pass holds the agent's rows rather than handing them into rounds that cannot
  reach it, and hands them once a read of the agency is answered. Housekeeping goes back the same way: a round
  that failed settles nothing it took. A session the agency ended is
  no reason to wait: the reply's round asks the agency for the agent's session, which starts a fresh one where
  none stands, and the agency's `session.deleted` brings the pass forward at once.
- **The deployment briefing is written by the wake itself:** what went live since the owner was last briefed.

- **A deployment is no session event.** The agency relays a send into the session that stands, opening one only
  where none does, so a deployment of any unit, the agency's included, neither reopens nor relaunches the
  agent's session, and no instruction says it did. The session is replaced only as `docs/unified-bmo.md`,
  「Replacing the session」, states.
- **The owner's private room looks for deployments since the last briefing:** every unit whose deployment record
  (`docs/boundary-api.md`, 「The deployments」) went live after the agent's briefing moment, oldest first. The
  moment is one for each agent, whatever sessions it answers on (`docs/store.md`). Where none is kept, the first
  round of any room sets it the restart policy's fresh while ago (`fresh_minutes`). Only a round of that private
  room reads the records and writes the line. Where none went live since, nothing is written.
- **Only an agent that answers its owner account's private room briefs that account,** by the rule 「Who reaches the session」 reads
  who answers a room. A round of any other agent — a person's own supervisor in their room, a group's BMO — looks
  for nothing and writes nothing, and its moment stays unset: a row for an agent that does not answer that
  room would never be handed there. An agent whose owner account keeps no private room writes nothing. Where who answers cannot be read, nothing is written either.
- **One line names them,** in the restart policy's words (`restart.toml`, `briefing`): what went live since the
  last briefing, one clause a unit naming its unit, version, moment, deploy message or subject and commit, as the
  deployment record holds them, the clauses joined by `; ` into the one line the row carries, shown as
  `[deployments][time:…]: <line>`. Its row is of the sort `briefing` and a kind of its own,
  `deployments-briefed:<moment written>`, so it replaces no row still waiting. Writing it moves the agent's moment
  to the latest deployment it names.
- **The line carries facts and nothing else.** What the owner is to be told and in what manner is the chat system
  prompt's rule for the `[deployments]` tag, not part of the row. A round that carries only the line writes the
  brief; a round the owner's own words opened answers him first.
- **It is the owner's own** (`docs/bmo-window.md`, 「Rows that ride」): the row is queued for his private room, and
  only a round of that room carries it. It is written before that round asks for its riders, so the round's own
  send carries it. It rides for good and opens no round of its own.
- **No other room hears of it.** The briefing is said in that private room alone.

### The tool host's changes

- **A tool placed on the tool host or taken from it is told to each supervisor it concerns,** as the host
  publishes it (`docs/boundary-api.md`, 「The tool host」): one notice a supervisor whose standing tool session
  holds one of the event's namespaces, nothing to an agent whose session holds none of them.
- **The notice is one fact line** in the tool host policy's words (`policy/tool-host.toml`): which tool was
  placed or removed, and each entry by its full name. A placing that replaced another version of the tool is told
  to nobody: the change only alters a tool already known.
  It carries no rule: the session opens a tool's page where it needs it.
- **It rides and wakes nobody** (`docs/bmo-window.md`, 「Rows that ride」): it is queued in the private room of the account
  owning the agent, nowhere where it owns none, under the kind `tools-changed:<agent>:<tool>`, so a later change of the same tool replaces the agent's one not
  yet handed over, and rides for good in a round of any room the agent's session answers. It is marked as an
  agent-only notice: a round carrying only it sends no room message (`docs/bmo-window.md`, 「Quiet instruction」).

### A road's change

- **The agency's `road.changed` is told once to the person it concerns,** the account owning the supervisor, else
  the owner for a role, through the session of the voice of that person's private room, and nowhere where that
  person keeps none, as the deployment briefing is (the agency's `docs/api.md`, 「Events」): one instruction an event, in the
  owner facts' words (`policy/owner-facts.toml`, `[road]`), under the kind `road-changed:supervisor:<name>` or
  `road-changed:role:<name>`, so a newer fact of the same supervisor or role replaces one still waiting and none
  is said twice.
- **What it carries:** the supervisor or the role whose work it is, named as such; for `road-moved`, the road it
  moved from and the road it moved to, each its
  provider, model and account, and every provider's reason it passed; for `road-returned`, the road it is back on
  and the one it left; for `road-closed`, every provider's reason, the command the agency names for reopening a
  road, set on a line of its own exactly as the agency wrote it, and the moment the first road reopens by itself.
- **It asks for one sentence to the owner,** in his language and in the agent's own words: what moved from what to
  what and why, or what is closed, what the owner does and when it reopens. A command is passed on character for
  character in a code span, never reworded or translated, since a command reworded does not run. The instruction
  withholds the silence.
- **It is the owner's own and opens his round:** a road that moved or closed is a failure the owner is not to hear
  late, so it never rides. No other room hears of it.

## What the agency's events wake

Each event the receiver reads (`docs/boundary-api.md`, 「The agency」) is heard by the part its effect belongs
to, and those that tell the default answerer something wake it as an instruction in the owner's private chat, which
opens a round there like any instruction:

- **A voiced notice:** a job's run fallen to a lesser model, named by its role and its repository with the
  checkout it ran in beside it (`docs/voiced-notices.md`, 「What each path says」).
- **An order:** a run past its clock, withdrawn where its ask closes first (`docs/voiced-notices.md`, 「A run
  past its clock」).
- **No session at all:** the deployment resting, told in its fixed line, a usage limit's also in the
  rooms where it left a person's words unanswered (`docs/voiced-notices.md`, 「Rest and a run's fall」); it wakes
  nobody and queues no row.
- **A road's change:** `road.changed`, told to the person it concerns as 「Quiet instructions」 above states.
- **A session ended:** `session.deleted` wakes nobody by itself; it brings the instruction pass forward, so a room
  reply owed to the agent starts its round on a fresh session at once.

The stream is heard from where the receiver left it:

- **The last event heard is kept** (`docs/store.md`, 「The settings」, `agency_events_heard`): its number and the
  moment the agency published it, written as each event is handed to its hearers.
- **A stream opened again resumes after it.** Each time the stream opens, the receiver's start among them, the
  live stream is opened first and then the events the agency still keeps are read as a page
  (`docs/boundary-api.md`, 「The agency」): where the page holds the last event heard under the same number and
  moment, every event after it is handed in order; where it does not, the agency numbered its events afresh or
  let the mark go, and every event it keeps is handed as new. The agency's numbers only rise, across its own
  restarts too, so a page that does not hold the mark holds only events after it. A live event numbered at or
  below the last one handed is not handed twice.
- **Then the receiver reconciles its rows with what the agency still holds.** Every row it marked handed whose
  room's conversation no longer stands in this process, and which rides no round of another room, is made
  pending again with its carrying cleared, and the instruction pass runs at once over every pending row. A round
  whose send the agency lost meanwhile ends failed on its own, uncounted (`docs/bmo-window.md`, 「Quiet
  instruction」), giving back everything it took.
- **What the receiver cannot recover** is an event the agency no longer keeps: one published while the receiver
  was away past the newest events the agency keeps in its store. The reconcile and the pass's own rescan stand for
  those, so no reply owed is lost with them.

## Words handed over

- **Words anything but the room's supervisor wants said wake that supervisor as an order** in the room they are
  for (`docs/messages.md`, 「Words handed to the room's supervisor」): one instruction of the sort `handed` each,
  which opens a round there like any instruction and never rides, since somebody is waiting on it to be said.

## A job's end

- **A job's end wakes the default answerer through bmo-job's instruction:** its ending, its report and its state
  facts are queued with `POST /instructions` as a fact for the agent in the room the work was filed from, or
  the private room of the account owning that agent once that room is gone, and open a round there like any instruction
  (`docs/voiced-notices.md`, 「What each path says」).
