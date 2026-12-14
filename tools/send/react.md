# bmo/react

Put an emoji reaction on a message, or clear your own reaction.

## Arguments

- `message` (required): the message, by its number in the room, written as a string of digits.
- `emoji` (required): the emoji. Pass `""` or `none` to clear your reaction.
- `chat`: the room, by chat id; default: the room this turn answers.
- `via`: the road to send on; default: the road this turn answers on. Pass it only when the room is reached on more
  than one road.

## Examples

    bmo use bmo/react --json '{"message": "<message number>", "emoji": "👍"}'
    bmo use bmo/react --json '{"message": "<message number>", "emoji": ""}'

## The answer

- `reacted <emoji> to message <message>`, or `reaction cleared on message <message>`.
- Outside your own round in that room (a job, a worker, another room's turn) the reaction is handed to the room's
  supervisor instead, and the answer is `Handed to <agent> to say in chat <room> in its own turn (order <id>)`.
  Nothing went out on that call; do not send it again.

## Refusals

An answer with `isError: true` is a refusal; its text says why, and nothing was sent.

| Refusal | What to do |
|---|---|
| `... was reset after this turn began ...` | End the turn. Make no other call. |
| `this call was made outside any room's turn ...` | Call again with `chat`. |
| `the road <road> does not perform ...` | That road carries no reactions. Pass `via` with another road that reaches the room, or leave the reaction out. |
| the road's own sentence (an unknown message, an emoji it does not take) | Correct `message` or pick another emoji, and call again. |
| `another agent answers this room ...`, `the role of <agent> gives no sending`, `... is read-only ...`, `... has its avatar switch off ...`, `... is archived and locked ...` | Nothing of yours goes into that room. Leave the reaction out. |
| `<road> cannot send under the name of <agent>`, `<road> gave <agent> no number ...` | The road cannot act as you there. Leave the reaction out. |
| `this is a voice briefing turn ...` | Answer with the script alone. Call nothing. |
| `this is a quiet turn ...` | Send nothing into this room. Act on the instructions with your other tools, then say nothing. |
| `ERROR: invalid arguments: ...` | Fix the argument it names and call again. |
| `ERROR: ...` (the receiver did not answer, or its time passed) | It may still have gone. Do not call again for the same message. |
