# The one window

Everything that speaks to a supervisor or wakes it reaches the supervisor's chat session through one window. The
window is where every send is composed, from the room's lines and nothing else. There is no second way in.

## The shape

```mermaid
flowchart TB
  R[Room words<br/>every chat service] --> Q1[Room queue]
  P[Other units<br/>jobs, runners, deploys,<br/>waits, notices] --> Q2[Instruction table]
  C[Console instruct] --> Q2
  Q1 --> M[Conversation<br/>per room]
  Q2 -->|instruction pass| M
  T[Console talk] --> M
  K[Cache warmer's touch] --> M
  F[Fold] --> M
  M --> W[The window]
  W --> S[The agent's session<br/>carried by the agency]
```

- **The agent's queue** is two lanes and nothing else:
  - a room's words wait in the room queue and then in that room's conversation;
  - everything else waits as a row of the receiver's instruction table: a quiet instruction.
- **The window** is the one place that asks the agent's session for a send, through the agency's session
  contract, and every send it asks is composed there.
- **The conversation** decides what a round answers and when it runs; the window decides what the round's send is handed.
  The conversation holds no road of its own to the session.

## The agent's queue

- **A unit that wants the agent's attention queues an instruction.** The agency posts `POST /instructions` for
  the job queue: a job's end, and each change of an item or a job told to the
  supervisor that ordered the work or to the owner (the agency's `docs/agent-control.md`, 「An item's change is
  told to its orderer」); bmo-job's service calls no unit, and its `bmo job ask` queues a job's question for the
  supervisor from the job's own process, and reads the row back while the job waits. A unit that tells a person
  a fact as a code and its parameters, with no words of its own, reads that person's private room off
  `GET /accounts/{account}/private-room` and posts `POST /instructions` there, said as a fact, its kind its code. The receiver's own
  producers (its rest and fallback notices, its failure orders, the agency's events) write the row themselves.
  The instruction store is the one writer of the table.
- **One pass delivers the table.** The instruction pass reads the pending rows and hands each to its room's
  conversation; it is the only caller of the conversation's instruct. The console's instruct writes a row and
  brings the pass forward like any other producer.
- **When the pass runs.** On a regular tick of fifteen seconds, at once when a row is queued through a route or
  by the receiver itself, at once each time the agency's event stream opens and when the agency ends a session
  (`docs/wake.md`, 「What the agency's events wake」), and as the receiver starts. Each pass reads every pending
  row afresh.
- **A row may carry events**: what happened, in a form the memories can wait on (「Events」 below). The events
  travel with the row into the round that takes it.
- **A room's words** reach the conversation from the chat services through the room queue, from the start-up
  backlog, and from the web console's own chat service.
- **A room's words do not wait for the round that is working.** Words the room queue hands over while a send of
  the lane's round works go into that send as they arrive, from the working room or any other room of the same
  lane, each line keeping its own room tag, in one paragraph with any quiet instruction pushed with them from the
  working room alone (「The openings」, `push`), and the agent judges each itself; what no push puts in waits for
  its own room's next round (`docs/instruction.md`, 「What came in meanwhile」).

## Every road into the agent

Each road, where it starts, which lane of the queue it waits in, which opening of the window it takes and
whether it opens a round of its own. A road not in this table does not exist; a new one is added here before it
is written.

| Road | Starts in | Lane | Opening | Round | Events |
|---|---|---|---|---|---|
| A room's words, any chat service | the chat service's hand-over | room queue | `round` | opens | — |
| The owner's words from the web console | the console's chat service | room queue | `round` | opens | — |
| Unread words at start-up, every room's | backlog | room queue | `round` | opens | — |
| A quiet instruction arriving while a send of its room works | instruction pass | instruction table | `push` | joins the working one | the pushed rows' |
| A room's words arriving while a round's send works, its own room's or another room's of the same lane | room queue | room queue | `push` | joins the working one, each line keeping its room tag and the agent judging each message | — |
| A room's words no push put in: refused by the send, or for a send that takes no words while it works | room queue | room queue | `round` | opens its own room's next round (`docs/instruction.md`, 「What came in meanwhile」) | — |
| A job's end and its report, a dead pane's among them | the agency's `POST /instructions` | instruction table | `round` | opens | `job-ended` |
| A change of an item or a job told to the supervisor that ordered it, where the change asks something of it: an item awaiting a launch or an approval, an item its paused queue holds or one no checkout takes, a job waiting for a road or a slot, an ended job's item left unclosed, an idle agent, a job's question past its due time or settled on its recommendation because the owner did not answer in time, a job that failed in another room, told in the orderer's owner account's private room as well | the agency's `POST /instructions` | instruction table | `round` | opens | the item's own, named by its kind (the agency's `docs/agent-control.md`, 「An item's change is told to its orderer」) |
| The same change where nothing is asked of the orderer by it: an item opened or its lease moved by somebody else, and an item closed by another with nothing kept to do after that close (the orderer's own close rides too where a job worked the item); a lease that ran out, which the orderer must take up again, opens | the agency's `POST /instructions` | instruction table | `round` | rides, for good | the item's own, named by its kind |
| A job's start, naming its agent and model | the agency's `POST /instructions` | instruction table | `round` | rides, for good | `job-started` |
| An item's queue that stopped giving leases giving them again | the agency's `POST /instructions` | instruction table | `round` | rides, for good | `item-queue-resumed` |
| The machine's room free again after a shortage was told to the owner | the agency's `POST /instructions` | instruction table | `round` | rides, for good | `machine-room-returned` |
| A job's question for the supervisor to judge — settle it itself, talk it over with the job or put it to the owner — withdrawn once it is settled or put to the owner | `POST /instructions`, from `bmo job ask` in the job's own process | instruction table | `round` | opens | `question-for-supervisor` |
| A question put to the owner that he has not been told of, for the supervisor to put to him, withdrawn once a reply settles it | `POST /instructions`, from `bmo job ask` for a question whose notice to the supervisor was let go untaken, or from the agency for one asked any other way | instruction table | `round` | opens | `question-awaits-answer` |
| A fact a unit tells a person as a code and its parameters, with no words of its own: a chat service's road standing down, an event of the testbed's | that unit's `POST /instructions` in the private room `GET /accounts/{account}/private-room` names | instruction table | `round` | opens | the unit's own, named by its kind |
| A failure order for a broken chat round, the default answerer's: in the room the round broke in where it answers that room and a chat service speaks there with its own account, else in the private room of the account owning the agent, naming the agent and the room, and nowhere where that is the room itself (`docs/voiced-notices.md`, 「What each path says」) | the conversation's failure check | instruction table | `round` | opens | `failure-order`, and `failure-order:<room>` in that private room for another room's |
| The back-up line after a deployment | start-up | instruction table | `round` | rides, for good | — |
| The back-up line after a restart no deployment announced | start-up | instruction table | `round` | opens | — |
| The deployment briefing: the deployments since the owner was last briefed, asking the agent to brief him (`docs/wake.md`, 「Quiet instructions」) | the start of a round of the owner's private room | instruction table | `round` | rides, for good, the owner's rounds | — |
| Rest, outage, recovery, downgrade and fallback notices | the agency's events | instruction table | `round` | opens | — |
| A continuation of a round whose send the agency's loss of it or the rest cut (「Quiet instruction」) | the round's failure | instruction table | `round` | opens, once the agency answers or the rest lifts | — |
| A document reload | the agency's `document-move.created` | instruction table | `round` | rides, for good | — |
| A deployment gone live whose items still wait on a commit of another repository — a part of one item's work is live, and the orderer has nothing to put live yet | the testbed's deployment | instruction table | `round` | rides, for good | `deployed` |
| A deployment gone live that completes an item it carries, and every way one stops short | the testbed's deployment | instruction table | `round` | opens | `deployed` |
| A tool call `bmo use` ran on its own come to its end: a reminder's moment, a watch's check holding, a long draw (`docs/reminders.md`) | bmo-cli's `use` unit | instruction table | `round` | opens | — |
| A search's, a browse's and a remote browser's result | bmo-artifact's instructions | instruction table | `round` | opens | — |
| An answer relayed back to the room that asked | the receiver's sends, the conversation | instruction table | `round` | opens | — |
| Words handed to the room's supervisor: a send asked outside its own round, or words asked in it for another supervisor's room (`docs/messages.md`, 「Words handed to the room's supervisor」) | `POST /sends` | instruction table | `round` | opens | — |
| Voice and digest notices | the units that run them | instruction table | `round` | opens | — |
| A run past its clock | the agency's events | instruction table | `round` | opens | — |
| A talk from the console about an item or a document | `POST /talks` | — | `talk` | opens | — |
| The keepalive touch | the cache warmer's ping | — | `keepalive` | opens | — |
| The consolidation before a fold: the session asked, tools on, to consolidate its brain and say nothing (`docs/unified-bmo.md`, 「The brain's consolidation」) | the conversation's fold | — | none: the handover policy's `consolidate` line, composed by no window | opens, waited on before the fold | — |
| A line a person types into the agent's program | the agency's `typed-line` hook | — | none: composed, never asked | the person's own line in the program | — |

- **The session handover** is not a round. The note a replaced session leaves rides at the head of whichever
  send first goes out on the new session, and that send came through the window like every other: it goes whole,
  the room's messages archived since the agent last answered there with it, up to the catch-up cap
  (「What every round carries」).
- **Not rounds at all:**
  - Another agent's wait come due or memory event never reaches the default answerer: it wakes its own agent
    in its own room.
  - Words in a room the default answerer does not answer, one other agents answer alone, never reach it: the
    receiver wakes those agents and no lane of this queue. A room the owner shares with another agent is a
    room's words like any other, in the first row.
  - The fold itself is a command to the agent's program, not words to the agent. It goes after the consolidation
    send, and goes whether or not that send could be carried.
  - A line a person types into the agent's program is that person's line, which the receiver does not ask for;
    the window only composes what goes with it (「A line typed into the program」 below).
  - The owner's answer to a job's question, taken in his private chat before anybody is woken (「The owner's
    answer to a job's question」 below).

## A message and an instruction

- **What reaches an agent is one of two things, and the window says which.** A **message** is a room's words, sent by
  a person through a chat service: the agent answers it with its own sends. An **instruction** is the system speaking
  into the agent's own session; nobody sent it, and none of it goes out as words a person wrote.
- **An instruction divides.** A **quiet instruction** is a row of the instruction table handed to the chat's own
  session (「Quiet instruction」 below): the system telling that session something without the room hearing it, kept in
  its own block with its publisher and its words. A **system instruction** is a send the session's own work opens in
  that session: the situation note, a handoff and a consolidation. Each is one line of the system's own naming what it
  asks, never the shape of a person's message, so a screen that shows the round at all shows an instruction and not a
  message received.
- **Both kinds of instruction reach the session the rooms' words reach,** hold the round's rules and go through the
  same roads. What differs is what each does with an answer: a quiet instruction's, a note's and a consolidation's
  reach no room.

## The owner's answer to a job's question

- **A question a job put to the owner is answered in his private chat before anybody is woken.** While bmo-job
  holds a question of that chat waiting for him, his words there are read against it first, against the one
  asked last where several wait. What is taken there is no round: it costs no run, wakes nobody, is taken during a
  rest too, and tells the queue's standing as moved, since the console reads the questions beside the queue.
- **A choice settles it:** a line of one line naming exactly one of its options, by the option's number as it
  stands or with the suffix the policy allows after it, or by a piece of text standing in that option alone.
- **Talk over it is a reply to an agent's words, and nothing else.** A line that chooses nothing is written onto
  the question as talk only where the owner sent it as a reply to a message an agent wrote in that chat, the
  message that put the question to him among them, and only where it carries words; bmo-job stops the question's
  clock on a talk, as its port states. Every other line is an ordinary message, woken on as any words are, so
  words written about something else while a question waits leave its clock running.
- **The port names no message for a question,** so the receiver cannot tell the agent's message that put the
  question apart from the agent's other messages in the chat: a reply to any of them while a question waits is
  talk over the one asked last. A chat service that cannot point a message at another carries no talk at all.
- **A talk the question refuses,** because it is gone, takes no talk or is settled already, leaves the line an
  ordinary message.

## Quiet instruction

A quiet instruction is a row of the instruction table handed to a chat's own session: the system speaking to
that session without the room hearing it.

- **One line to a row,** in the system's own grammar (`docs/messages.md`, 「The line grammar」): the tag of the unit
  that published it, then `[room:<id>]` where the row's room is not the agent's own private room, `[again]` where a
  round that took it did not end, `[time:MM-DD HH:MM]` of the moment it was queued, and its words after the colon.
  Nobody in the room sent it or sees it.
- **The row keeps its publisher.** A row's `publisher` names the unit or source that published it; a row that
  carries none is named by the first word of its `kind`, and a row that names neither is `system`
  (`chat-round.toml`, `[instructions]`, `unknown_publisher`). That name is the tag; the rows of one round stand in
  the order they were queued, each its own line, a repeated notice as often as it arrived.
- **A notice repeated is queued once.** A row whose agent, room, publisher, kind, sort, events, run and words are
  those of a row still waiting — pending or handed, not yet settled — is not written: the producer is answered
  with the row that waits, which says it once. Nor is one whose like was let go as failed within the instruction
  policy's `repeat_minutes`: a notice no round could take is not handed to the next round to fail again, so a
  producer that tells the same failure on every failed send does not wake the agent round after round.
- **Some are for the agent alone.** A row marked `agent_only` is a record the agent reads and no room hears: a
  round carrying only such rows is a quiet round whose reply is dropped, and no room message is sent. The tool
  list's notes, a failure order of a broken run, a run past its clock and a document reload are marked so; a
  notice meant for the room is not, and a round carrying one sends its answer as any room notice does. A round
  that also read a room's words answers those words, with the agent-only record read as part of the round. While
  such a quiet round works, a send its agent asks into the room is refused (`quiet`), until a push puts words
  into it.
- **A round no room's words opened answers its instructions alone.** It carries none of the room's words that
  called nobody, which wait past the read mark for the next round somebody's words open; a send of it that opens
  a session or returns to a room shows them as background under a head saying the send answers none of them.
- **A row waits for a round to take it.** A row carries no expiry: it is delivered with the round it is handed
  to, however long it waited, and a newer row of the same kind in the chat replaces one not yet handed.
- **A row moves through one lifecycle, and no row is ever deleted.** It is pending until the pass hands it to a
  room's conversation (`handed_at`). It is carried once a send holds its text: the round's own send where the row
  stands in its prompt, or the working send a push put it into, the send's session and attempt written on the row as
  the send carries it. It is settled (`delivered_at`, and the round that settled it) only once its round
  ended, after the send that carried it ended answered in the session that received
  its text. Every other end returns the row to pending with its carrying cleared: a round that failed, a restart
  of the receiver, a round that ended before any send carried the row. A row that is not to be carried is let go: kept
  on the table, settled with the reason it went (`let_go`) and no round — a newer row of its kind replaced it,
  its producer withdrew it, no send could ever take it, a stop asked of its round ended it, a reset cut its agent
  off, or its failures reached the limit. No send could ever take a row whose agent the agency registers no
  supervisor of, whose room its agent does not answer, whose room is read-only or archived, or whose agent's account
  has left. An agent the receiver has not woken since it started holds no conversations yet, and that is no reason:
  its row makes them and is handed as any other.
- **A row carries its cause:** a room reply, which answers something a room or the owner asked and opens its
  round on a session past its cache lifetime too, or housekeeping, a record for the agent alone that waits there
  for a round something else opens (`docs/wake.md`, 「Quiet instructions」). The producer names it on the row; a
  row marked `agent_only` is housekeeping whatever it names, and a row that names none is a room reply.
- **A round that failed gives back every row it took, whatever its cause, and the words it took.** A row whose
  text a session received before the round failed is counted as handed before (`restarts`), so the round that takes
  it next shows its line with `[again]`, and the session looks at what is already done before it repeats anything. A
  failure the agency answered — the send ended failed, a call refused, a step of the receiver's own failing — is
  counted on each row the round took (`failures`), and a row counted the policy's `failure_limit` times is let go
  as `failed` with the round that failed last, whose failure order still stands. A failure where the agency was
  unreachable, cut the send's connection or holds no record of the send counts nothing: no row and no word is
  ever let go for it, and the instruction pass holds the agent's rows until the agency answers again.
- **The journal says why a round failed with the rows it gives back.** It names those rows, or the rows it lets go
  once the failures reached the limit, with the round that took them and the reason the failure gave, or
  `none given` where it gave none; the round log keeps the same words on the row of the send whose run failed
  (`docs/instruction.md`, 「The round log」), and the event stream tells the round's end with the failure's own
  words (`docs/api.md`, 「Events and the live board」).
- **A round whose send was cut is continued, never ordered.** A send is cut, not broken, where the agency went
  away under it — the agency unreachable past the re-attachment's while, holding no record of the send or no end
  of it, or the send's connection or stream cut while it worked and the send then ending failed, as a restart or a
  deployment of the agency leaves it among other causes, the one the agent started itself among them — or where it failed while the
  rest closes its agent's road. Such a round counts nothing on its rows or its words, raises no failure order, and
  gives back what it took as every failed round does; the receiver then queues a continuation for its agent in the
  room the round ran in (`policy/chat-round.toml`, `[cut]`): one line under the tag `session`, naming the moment the send was cut and the cause: the reason the send
  ended with, folded to one line, or the rest's words where the rest cut it. It is a room
  reply under the kind `round-cut`, so a later cut in the same room replaces one not yet handed, and the pass hands
  it once the agency answers again or the rest lifts, the words and rows the cut round gave back opening the same
  round with it. The round's end is told as `run-cut`, naming what cut it (`docs/api.md`, 「Events and the live board」).
- **A send refused because its session is in another send is no failure.** The agency refuses a send put into a
  session already working (409); whatever holds the session — a handoff, a replacement, a send the agency runs of
  its own — the round waits for that send's end on the agency's event stream, however long it takes, and asks for its
  own send again, counting nothing on its rows or its words. The end of the other send is never read as the
  round's own: an end heard before the refusal was answered, while the round's send is still unnamed, is kept
  aside until the send says whose it was. A stop
  asked of a round raises no order at all and lets its rows go as `stopped`. The words a failed round took go
  back to wait the same way and are counted the same way (`docs/messages.md`, 「Read marker」).
- **A send is a resource the round re-attaches to, never one held call.** The round asks for its send under a key of
  its own (`docs/boundary-api.md`, 「The agency」) and follows its session's `session.changed` events on the
  agency's event stream. A look that carried no words to the named run reads its output at the agency instead,
  so no end the stream loses stands unlearned past one look: an output read as running is followed on, and one
  read as ended with nothing carrying its end, or answered with no record of the run, cuts the following; a send
  answered whose run was never named at all, so no read has a run to name, is cut at the next look likewise, since
  only the kept events or the run itself can still say what stands. Such a look cuts the following only once the
  send's own request has answered or been lost: while that request is open the agency holds the round, and its
  answer or its loss is what ends the wait.
  A cut — the stream ending or failing, the send's connection closing, the agency answering words offered to the
  working run that no such run is going, or such a read finding the run gone — is no end of the send, and one
  told while the round is re-attaching is heard once that re-attachment is done, never cutting it short:
  the round opens the
  stream again and reads the events the agency kept since the last one heard before the send went out, where the
  send's end, once it came, stands. Where none does it reads the output: one still running is followed on; one
  read as ended, or as another run, has its kept events read once more, since the agency tells a run ended only
  once its end is published; one ended with no end in that second reading either, and one the agency holds no
  record of, fail the round, uncounted,
  so the round runs again rather than settle its rows on an answer it never read. A run the round never heard named,
  and which no kept event names, is sent again under the same key, which the agency attaches to the send
  standing under it. While
  the agency answers nothing the round keeps asking, and only after the round policy's `reattach_ms` without an
  answer does it fail, uncounted.
- **A round does not outlive its run.** Beside a send being carried, the output of its named run is read every
  `stalled_look_seconds`. A round whose run has read as over for `stalled_seconds` and still goes on is cut as a
  lost send is, uncounted, with the session, the run and the time said in the journal and the round log. A read
  the agency did not answer says nothing either way. A read that finds another run going counts as over, except
  while the agent's handoff is asked, when the session is lent to the handoff's sends and the round's run waits.
- **An unanswered read holds no round.** The reads that follow and re-attach to a send, the run's log and open block
  read for its picture, the session's state read and the reads the round ends on are each waited on for the round
  policy's `answer_ms` and then read as no answer: a re-attachment asks again as above, a picture waits for its next
  look, and a read at the end counts as unread. Once the run has ended, words still being offered and a send still
  unanswered are waited on that long too: the words go back to wait, and what was delivered is read off the send's
  end. Words offered while the run works are not bounded.
- **Acted on as the owner's word in that chat.** The session may say nothing of an instruction in any chat, the
  owner's private chat included, when acting on it needs nothing said. The permission covers the instruction and not
  the round it rides in, so where the same round also read the owner's own words in the owner's own chat those words
  are answered along with the instruction.
- **Prompt scaffolding is cut from a send's text** the moment the send's text comes back from the session, before
  anything reads it: a session sometimes writes on past its text and invents the next prompt, a block carrying words
  nobody sent. A text that was nothing but such scaffolding is no text, and the round ends in silence.
- **A chat already talking takes it into that conversation,** and it runs as soon as the reply in flight is
  done; otherwise it opens a conversation of its own, carrying the archived messages since the last reply as an
  ordinary wake would, and consumes nothing: the read marker never moves for it.
- **It never holds a room open.** An instruction nobody says anything for opens no window, and a conversation opened for
  an instruction closes as soon as it is done, so a room is never listened to on an instruction's account; an
  answer to the room's own messages is the one thing that keeps the room open.
- **The pass skips the rows of an agent whose road the usage rest closes,** in every chat, the owner's private
  chat among them, until the rest lifts at its known end or the agency answers that the agent's road takes a send
  again: a round on that road could only fail, so none of those rows is handed, counted as failed or let go
  meanwhile. It skips the rows of an agent whose last round failed with the agency unreachable until the agency
  answers a read again.
- **Cold wakes are paced.** Handing an instruction to a chat that is not talking resumes its session and
  prefills its whole context again, so a reload that queues one row per room would re-prefill every room at
  once. So the pass lets a cold wake through only when the launch gap has passed since the last one, the same
  launch gap a chat's first runs keep after a restart; a row for a chat that is already talking joins the send
  in flight and prefills nothing, so it goes at once, and a lone wake in a quiet stretch goes at once too. Only a
  burst is spread out, and while wakes are held back the pass comes round at the gap rather than the full tick,
  so the queue drains one wake at a time.
- **A chat's first run since the receiver started is spaced from every other chat's first run** by the same
  launch gap: each first launch takes the next free moment on one schedule, the gap after the last moment taken,
  and waits for that moment alone. Nothing else waits on the schedule: a run of a chat already launched goes at
  once, and a first launch never holds back another chat's round while it waits.
- **A job's status notice reaches the supervisor that ordered the item, not the launcher:** it is queued for
  that supervisor in the item's room where it answers there, else in a room it answers, else in the owner's
  private room in that room's voice (`docs/api.md`, 「Instructions」); the room's voice speaks it only where it
  names no supervisor. The report stands whole on the item, and the requester hears its relay in
  its room. The launcher still gets the queue fact — a worker free, an item's state — in its own room, without
  the report's relay. None of them says what to do. The session reads the queue and the running state and
  chooses, as its procedure for the queue says; it runs another item where the owner tells it to.
- **Each row says what it is, as whoever wrote it puts it.** The producer that queues a row names its sort, a
  short key such as the machine's state, a document update or a watch, which the console words through its
  language pack and shows as the key itself where the pack has no word for it, and may give a one-line summary
  of it; a row with no summary is summed up by its own first line, and a row with no sort stands as a quiet
  instruction and nothing more. The queue keeps no list of sorts: a new producer brings its own key.
- **A row names the round that settled it.** The round that took it, as the row's own or as words pushed into
  its working send, writes its name on the row as it settles it, which is the name its judgements carry; so the
  console shows on a round's verdicts the instructions it carried (`GET /rounds/openings`). A row still handed and
  not settled names none yet.

## Rows that ride

A row that nearly always ends in a skip, or that only makes sense beside the row that follows it, does not
open a round of its own. It waits for the next round its room opens for something else and goes in with that
round.

- **The producer decides, per row.** A row is queued either to open a round or to ride, and a rider names how
  long it rides (for good, or until a moment after which it opens a round itself) and whose rounds may carry it:
  its own room's alone, or any room's its session answers. The queue keeps no list of which roads ride; each
  producer says so on the row it writes (`ridesUntil` or `ridesForGood` on the routes that queue one).
- **What rides:**
  - A document reload rides for good, in a round of any room its session answers. The new text is read with the
    session's next send, which is when it is first needed; a session that never speaks again never needs it. A
    reload still waiting is folded into the next one for its room, so a quiet room carries one row, naming
    every document changed since the last round.
  - The back-up line after a deployment rides for good, so it opens no round of its own: the deployment's own
    outcome fact, which follows within seconds, opens the one round and the line goes in with it.
  - A change of the tool host's tools rides for good, in a round of any room the default answerer's session answers
    (`docs/wake.md`, 「Quiet instructions」).
  - A fact of a person's supply the agency tells their own supervisor — a run moved to another source, a key the
    provider refused, no source left — rides for good, in its own room's rounds: while no source is left a send of
    that supervisor can only fail, so the fact never opens one, and the supervisor reads it at the next round that
    goes out. No source left is not left to that round: its instruction carries the `supply-closed` fixed line,
    which the room hears at once as the service's own, saying why (`docs/voiced-notices.md`, 「Lines that stay
    fixed」).
  - A job's start rides for good: the orderer is asked nothing by a job having begun, and reads its first word
    when the next round goes out.
  - An item opened or its lease moved by somebody else rides for good — the orderer is asked nothing by the move.
    A lease that ran out opens: only that wake tells the orderer to take the item up again.
  - An item closed by somebody else with nothing kept to do after the close rides for good, as does the orderer's
    own close where a job worked the item, since the orderer knows it went on. A close that leaves the orderer
    something to do, where no job worked the item, opens.
  - An item's queue that stopped giving leases and gives them again rides for good: the orderer was already waiting
    on it and is asked nothing new by its resuming.
  - A deployment that went live rides for good where every item it carries still waits on a commit of another
    repository: the orderer has nothing to put live yet, and the run that completes the item opens the round. Where
    one of its items has nothing left waiting, or the items could not be read, the line opens, since closing the
    item is asked there.
  - The machine's room free again after a shortage was told to the owner rides for good: the owner is asked nothing
    by the return, and each free seat asks for its item on its own. The shortage itself opens, once it has lasted.
  - The deployment briefing rides the owner's next round, written just before that round asks for its riders, for
    good, so it never opens a round of its own. A round of another room writes no row. Only an agent
    that answers that room, as the wake reads who answers a room (`docs/wake.md`, 「Who reaches the session」), writes
    the briefing; a round of an agent that does not, a person's own supervisor in their room among them, writes none.
- **What never rides:** anything the owner must not hear late (a job's ending, a failure, a road that moved or
  closed, a question or a stop, a deployment's outcome that completes an item it carries, a result somebody asked for) and anything that is the machine's only wake for work to
  move: an item awaiting its launch or its approval, a job waiting for a road or a slot, an item's lease that ran
  out. Those rounds often do their work in tool calls and say nothing, so a skip there is not an idle round.
- **How a rider gets in.** The instruction pass hands a rider over at the start of a round that may carry it
  (the round asks the pass for its riders before it takes anything) and never on its own tick while the rider
  still rides. A rider past its while is handed like any other row.
- **Owner-only lines keep to the owner's room.** The restart's back line and the deployment
  briefing ride only the owner's own rounds, since a line for the owner said in a group room is said to the
  wrong people.
- **What stays the same for a rider:** it is still a row of the instruction table, it carries its events like any
  row, it waits until a round takes it, and it is settled with the round that took it.
- **A rider is not waiting behind a round.** Only a row that would open a round waits behind one, and no round
  counts those rows now.

## What every round carries

A send is lines and nothing else (`docs/messages.md`, 「The line grammar」): no scope line, no head naming the room,
no block with a count or an end line, no room block, no reference, no queue line and no closing rule. The receiver
composes it from what the room brought and hands the gate nothing: what the brain holds of the room and its people is the agent's to
read from the brain itself.

- **The room's brief, where its session does not hold it.** A room with a brief (`docs/api.md`, 「Rooms」) opens
  the send with a `[room-brief]` line, after a `[language]` one, once to a session and generation, and again when
  the brief changes or the session folds (`docs/messages.md`, 「The line grammar」).
- **The words, in the order they arrived.** One chat line to each message of the batch and one system line to each
  quiet instruction, by the time each carries (`chat-round.toml`, `[line]`); a round of two messages and one
  instruction is three lines.
- **A watched sender's words bring the watch with them.** Where a message of the batch is from a sender the agent
  keeps an answer watch on in that room, the watch's `[answer-watch]` line follows the batch's lines, one to a watch,
  whatever woke the agent: the watch, an open window or a reply.
- **A round that opens or returns is preceded by what the agent missed.** The room's window opening again, a session
  that holds nothing (a handover, whether the session was replaced or the agency opened it fresh) and the first round
  in a room the agent's one session has not answered in carry every message after the room's read marker, the agent's
  own left out, as chat lines of their own ahead of the batch's.
- **An ordinary round carries only what its session was never handed:** the messages after the read marker that no
  send put into the session, words that called nobody said in a group room before someone called the agent, the
  agent's own left out. A round with none such carries no catch-up lines, and a round no room's words opened carries
  none (「Quiet instruction」).
- **At most a set number of them:** the catch-up is the newest unread messages in their order, as many as the
  policy sets (`archived_messages`, 100 by default). Older ones stand in the room's archive, where the agent's own
  tools read them; no line counts them.
- **A job's report is not among them.** It is no message of any room: the agent is handed it with the job's
  ending and tells the requester in its own words (`docs/voiced-notices.md`, 「What each path says」).
- **The room's situation note** is the receiver's own note, one row a room (`docs/instruction.md`, 「The situation
  note」), written when the session leaves the room, before a handoff and on a touch. No round carries it: the agent
  keeps what it knows of a room in the brain, and the note send writes it there.

## The openings

- **`round`**: a room's words, its quiet instructions, or both, as lines in the order they arrived.
- **`push`**: what came for the lane's rooms while a send of its round works, put into that send as it arrives,
  where the agent's program takes it between tool calls.
  - **What it carries.** The waiting words of every room on the lane the room queue handed over since the send
    went out, the working room's first, and the quiet instructions delivered meanwhile for the working room, in one
    paragraph: the lines a round's own send is made of, chat lines and system lines in the order they arrived, with
    no marker, count or scope line of their own, then the `[answer-watch]` lines of the watched senders among them
    (「What every round carries」). Each chat line keeps its own room's tag, and a stored file the words
    name is looked up in every room they came from.
  - **Every room of the lane's words, and the working room's instructions alone.** The push takes its messages from
    every conversation of the lane, the working room's own and the other rooms' buffers alike, and its quiet
    instructions from the working room's rows alone. A room that keeps a program of its own is a lane of its own, so
    its words wait for its own round. A word the send is shown leaves its own conversation's buffer; its read mark,
    window and batch stay its own room's.
  - **Which sends take it.** The round's own send takes the lane's waiting words and the working room's quiet
    instructions, and so do the keepalive touch, the situation note's send and the consolidation before a fold,
    each carried as a quiet round of its room: until a push puts words in, nothing goes into the room and a `say`
    into it is refused (「Quiet instruction」); from then on the agent's `say` calls are answered, and what the send
    took is settled as a round's is. A send of a room whose round is
    already pushing into a run opens nothing of its own (`docs/instruction.md`, 「What came in meanwhile」).
  - **Put in is not read.** A program queues what was pushed and reads it between tool calls, so a word that went
    in can still be unread while a call of the round runs; the round's sends into its room are judged on that
    (`docs/messages.md`, 「Words handed to the room's supervisor」).
  - **Only while the send works.** Words and quiet instructions are pushed as they arrive, and the round looks at
    its working send every `look_ms` (`chat-round.toml`, `[pushing]`) besides, offering again what the send did not
    take. A push awaiting its answer stops neither the send's events nor the look, and the round settles only once
    it is answered. A `waiting` or `refused` answer is written to the journal when it changes. The agency decides
    twice whether the send still works and puts the words in only where the send's provider declares that it
    takes words mid-send; a provider that does not answers every push refused, and its words wait for the next
    round. A push that went in is waited on, bounded, until the session's record holds it.
  - **All waiting words join.** Every waiting word of the lane goes into its working send (`docs/instruction.md`,
    「What came in meanwhile」), whatever its sender and room; each line names the room and sender it came under,
    and the agent judges who spoke.
  - **How the round settles each pushed message.** A message pushed into the send is the round's own once the agency
    says it was delivered. When the working send ends successfully, the working room's own messages join its batch
    and move its read mark past them; each other room's messages are consumed in that room's own conversation,
    advancing its read mark, marking it answered and clearing its queued mark, and that room opens no round for
    them. The agent answers each or leaves it unanswered as it judges, with its own sends. A send whose run failed
    or a round that is stopped gives each pushed message back to its own room's buffer, and that room's round
    opens next.
  - **How the round settles each pushed instruction.** An instruction pushed into the round's own send joins the
    rows the round took and is settled with the round, under its name.
  - **What the agency answers.** Words it answers `delivered` are the round's from then on; words it answers
    `waiting` or `refused` go back to the front of what waits in their own rooms and are offered to the send again
    at the next look, and what it has not taken by its end waits for the next round (`docs/boundary-api.md`,
    「The agency」). Until the agency answers, the words a push took stand with the
    working send rather than with the push alone, so an agent's reset reaches them: a cut-off heard meanwhile
    lets them go unread with everything else waiting for the agent (`docs/wake.md`, 「An agent's reset」), a push
    it overtook before it went out does not go out, and whatever the agency answers one already sent, nothing
    of it joins the round or goes back to wait.
- **`talk`**: one round of a console talk. The window selects over what the owner said and the subject.
- **`keepalive`**: the touch that keeps the prefix warm while nothing is happening. Where a room is owed its
  situation note, the touch is that note's update send, one a room (`docs/instruction.md`, 「The situation note」).
  Where none is, it is composed like any send,
  so a row that has come due while the room was quiet is in front of the agent, and it carries the keepalive
  prompt alone. Its answer goes to no room.

## The touch

- **The cache warmer pings the chat touch** (`docs/boundary-api.md`, 「The cache warmer」): a quiet room's
  session touched before its cached prefix cools, so its next word is answered from a warm cache.
- **The touch is a send of the room the session last stood in,** opened as `keepalive` with the keepalive
  prompt.
- **A touch writes the notes the session owes.** Where the agent answered in rooms whose situation note has not
  been updated since (`docs/instruction.md`, 「The situation note」), the touch updates each room's note with one
  send of the session, in that room, and those sends are what keeps the prefix warm: the keepalive prompt
  goes in only where no room is owed a note. The touch answers `warmed` where a send of either kind went in.
- **It is never beside another send:** while any room is in a conversation or a compaction it answers `busy`;
  while the default answerer keeps a session per room, or its provider is off, resting or down, it answers `skipped`.
- **A session past its cache lifetime is not touched:** once its last send is older than the lifetime its provider
  declares (`providers.toml`, `cache_minutes`, else `keepalive_idle_minutes`), waking it would pay its whole prefix again for nothing, so
  the touch answers `skipped` with `expired`, no fold is started for it, and no housekeeping instruction opens a
  round of its own on it (`docs/wake.md`, 「Quiet instructions」). It stays as it stands; the next round a room's own
  words or a room reply open replaces it through the handoff (`docs/unified-bmo.md`, 「Replacing the session」).

## A line typed into the program

```mermaid
flowchart TD
  P[A person types a line] --> H[The program's submit hook]
  H -->|the place names a run of the system's| L[Left as it is]
  H -->|a person's line| C[The agency's typed-line hook]
  C --> W[The receiver tags the line]
  W --> X[Hook context<br/>beside the line]
  X --> M[The model]
```

- **What it is:** a line a person types into the program standing in the default answerer's pane, rather than words
  the system puts in. It holds on whichever road the program is on.
- **Whose it is:** the owner's. The line carries no sender, and only the owner reaches the agent's program. While
  the program answers it, the line is the owner's own for his own data's tools, as the agency reads it
  (`docs/api.md`, 「Supervisors」).
- **Which room:** the private room of the account owning the agent, the room a console talk runs as.
- **What it is handed:** one system line under the tag `typed` (`chat-round.toml`, `[typed]`), the line as typed and
  the moment it was typed (`[typed][time:…]: <line>`). Nothing else rides it: no reference, no room block and no
  scope; the program's own session already holds what a round would add.
- **How it reaches the model:** the agency asks the `typed-line` hook with the line and the session, and the
  program puts the composition beside the line as the hook's added context; the model reads the line as typed
  and the composition carrying it, never the composition alone.
- **Once for each typed line:** the hook runs when a prompt is submitted and at no other time, and the context
  is written into the session's record with the line, so it is never composed twice and the prefix cache holds.
- **What is left alone:** a prompt submitted while the agent's place names a run of the system's (every round,
  fold and touch the system puts in, which carries its own composition), a word the system pushed into its
  round that the program took only after the round had ended, a slash command, and every other agent's program:
  only the default answerer's typed lines are composed.
- **Its size:** the program hands the model a hook's context whole up to 10,000 characters; a longer one it
  saves to a file beside the session and hands over the path and the first 2 KB, so the model reads the rest
  with a tool call.
- **What does not follow:** the answer stays on the program's screen. Nothing the receiver does with a round's
  sends reaches it (the output gates, formatting, sending to a room) and the line is not archived.
- **When the receiver cannot compose it** (down, failing, or slower than the hook's bound) the hook answers no
  context and the line goes on as typed.

## Document reload

- **The agency publishes `document-move.created`** when a reload names documents. The receiver tells the sessions it
  concerns by a riding instruction for each room, folded into the one still waiting there, which rides for good
  in a round of any room the session answers.
  - Where the event names rooms, the named agent's sessions in those rooms are told, the default answerer's where it
    names no agent, and only the rooms holding a session of that agent. A reload that names an agent and rooms is
    the brain's, so a relative path it names stands under the brain root (`docs/boundary-api.md`,
    「Configuration」).
  - Where it names none, each document concerns the default answerer's sessions it reads in: a room's own documents
    that room's, a person's the rooms they speak in, the shared ones every session; a document of a session's own
    system prompt, or of its round, is read with its next send and told to nobody.
- **A chat told within the last hour** gets the documents with its next reload; one whose reload says `now` is
  told at once. Which rooms were told when is the receiver's record (its reload tables), kept for the default answerer's
  sessions; another agent's session is told at once, folded into its own row still waiting in the room.

## Events

- **An event is a fact of the machine** that a memory can wait on, where a condition would ask a model to guess
  it. Three kinds:
  - `deployed:<item>`: the deployment carrying item `#<item>` went live.
  - `job-ended:<item>`: a job of item `#<item>` ended, however it ended.
  - `queue-changed`: the queue changed in a way the agent is told of: a worker standing open with work waiting,
    the queue told again, a row raised.
- **A row's event names a kind, with or without an item.** `deployed` waits for any deployment, `deployed:773`
  for the one carrying #773.
- **The producer names the event,** on the instruction it queues, from what it knows.
- **An event is met where it passes the window.** Once a send carries it, the gate hands the rows waiting on it:
  an errand stands from then on until it is checked off, and a situation row attaches on that send and waits for
  its event again.

## Timing is the agent's

- **The agent chooses when to answer.** The fixed system prompt states the choice once. A send no longer counts what
  waits behind it.
- **No content judgement stands between the agent and any room.** A send goes out as the agent wrote it, held only
  to the code's own items and checks below and the words' form.

## What keeps the window the only way in

The tests fail when any of these breaks:

- Nothing but the window asks the agency for a send of the agent's session.
- Nothing but the instruction pass hands a row to a conversation.
- Nothing but the instruction store writes the instruction table.
- The window asks only with a selection it made itself: an opening cannot be sent without one.
- Every opening the window knows is a row of the table above, and each is checked to carry the room's standing
  memory.
