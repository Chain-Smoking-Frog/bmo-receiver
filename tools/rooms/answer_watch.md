# Answer watches

An answer watch is your wait on one person's answer in one room. While it stands, every message that person writes
there wakes you, however long after your window closed, and brings an `[answer-watch]` line with what you opened it
with. No message, reset or time closes it: you do. It wakes you only in a room you answer.

The person may first be talking to somebody else. Close the watch only when their words are the answer you awaited,
then do what you opened it to do; otherwise leave it open.

## bmo/answer_watch_open

Open a watch, after asking what you are waiting to hear.

- `person` (required): the awaited person, the id in the `[user:…]` of their lines.
- `asked` (required): what you asked.
- `awaited` (required): the answer you await.
- `why` (required): why you wait.
- `then` (required): what to do once it comes. Write it so a session that remembers nothing of this can do it.
- `chat`: the room; default: the round's own.

    bmo use bmo/answer_watch_open --json '{"person": "<user id>", "asked": "<asked>", "awaited": "<answer>", "why": "<why>", "then": "<next step>"}'

The answer is the watch as JSON, with its `id`.

## bmo/answer_watch_list

Read the watches you keep, after a new session too.

- `chat`: one room's alone; default: every room's.

    bmo use bmo/answer_watch_list --json '{}'

The answer is a page as JSON whose `items` are the watches, oldest first.

## bmo/answer_watch_close

- `id` (required): the watch, by its number.

    bmo use bmo/answer_watch_close --json '{"id": <watch id>}'

The answer is `closed`, true.

## Refusals

An answer with `isError: true` is a refusal; its text, after `ERROR:`, says why.

| Refusal | What to do |
|---|---|
| `the arguments of <entry> do not read: ...` | Fix the argument it names and call again. |
| `an answer watch is the round's agent's own, and this call stands in no agent's round` | Call it from your own round. |
| `this call was made outside any round, so it has no room to act in: name one with chat` | Call again with `chat`. |
| `the receiver refused <path> (404): Nothing stands under room <room>.` | Correct `chat` to a room you read. |
| `the receiver refused <path> (404): Nothing stands under watch <id>.` | The watch is closed already, or the number is wrong: read `bmo/answer_watch_list`. |
| `the receiver refused <path> (400): <field> is empty.` | Fill the field and call again. |
| `the receiver did not answer ...`, `the receiver's token stands in no setting ...` | The receiver is down or not set up here. Say so; do not retry in a loop. |
