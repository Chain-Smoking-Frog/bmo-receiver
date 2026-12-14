# bmo/sticker

Send one of the deployment's stickers, picked by its emoji. The stickers are those of the road the room is answered
on.

## Arguments

- `emoji` (required): the sticker's emoji.
- `chat`: the room, by chat id; default: the room this turn answers.
- `replyTo`: the message this sticker replies to, by its number in that room, written as a string of
  digits; default: none.
- `via`: the road to send on; default: the road this turn answers on. Pass it only when the room is reached on more
  than one road.

## Example

    bmo use bmo/sticker --json '{"emoji": "😄"}'

## The answer

- `sent the <emoji> sticker to chat <chat>`.
- Outside your own round in that room (a job, a worker, another room's turn) the sticker is handed to the room's
  supervisor instead, and the answer is `Handed to <agent> to say in chat <room> in its own turn (order <id>)`.
  Nothing went out on that call; do not send it again.

## Refusals

An answer with `isError: true` is a refusal; its text says why, and nothing was sent.

| Refusal | What to do |
|---|---|
| `... was reset after this turn began ...` | End the turn. Make no other call. |
| `this call was made outside any room's turn ...` | Call again with `chat`. |
| the road's sentence that the emoji is no sticker, ending `(--list shows the stickers there are)` | Pick another emoji once, or leave the sticker out. The `--list` it names is the shell command's, not this tool's. |
| `the road <road> does not perform ...` | That road carries no stickers. Leave the sticker out. |
| `another agent answers this room ...`, `the role of <agent> gives no sending`, `... is read-only ...`, `... has its avatar switch off ...`, `... is archived and locked ...` | Nothing of yours goes into that room. Leave the sticker out. |
| `<road> cannot send under the name of <agent>`, `<road> gave <agent> no number ...` | The road cannot send as you there. Leave the sticker out. |
| `this is a voice briefing turn ...` | Answer with the script alone. Call nothing. |
| `this is a quiet turn ...` | Send nothing into this room. Act on the instructions with your other tools, then say nothing. |
| `ERROR: invalid arguments: ...` | Fix the argument it names and call again. |
| `ERROR: ...` (the receiver did not answer, or its time passed) | It may still have gone. Do not send it again. |
