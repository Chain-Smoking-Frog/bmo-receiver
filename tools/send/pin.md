# bmo/pin

Pin a message quietly, with no notice to the room, or unpin it.

## Arguments

- `message` (required): the message, by its number in the room, written as a string of digits.
- `unpin`: `true` to unpin it; default: `false`.
- `chat`: the room, by chat id; default: the room this turn answers.
- `via`: the road to send on; default: the road this turn answers on. Pass it only when the room is reached on more
  than one road.

## Examples

    bmo use bmo/pin --json '{"message": "<message number>"}'
    bmo use bmo/pin --json '{"message": "<message number>", "unpin": true}'

## The answer

- `pinned message <message>`, or `unpinned message <message>`.
- Outside your own round in that room (a job, a worker, another room's turn) the pin is handed to the room's
  supervisor instead, and the answer is `Handed to <agent> to say in chat <room> in its own turn (order <id>)`.
  Nothing went out on that call; do not send it again.

## Refusals

An answer with `isError: true` is a refusal; its text says why, and nothing was changed.

| Refusal | What to do |
|---|---|
| `... was reset after this turn began ...` | End the turn. Make no other call. |
| `this call was made outside any room's turn ...` | Call again with `chat`. |
| `the road <road> does not perform ...` | That road carries no pins. Pass `via` with another road that reaches the room, or say so in your answer. |
| the road's own sentence (an unknown message, no right to pin) | Correct `message`, or say in your answer that it could not be pinned. |
| `another agent answers this room ...`, `the role of <agent> gives no sending`, `... is read-only ...`, `... has its avatar switch off ...`, `... is archived and locked ...` | Nothing of yours goes into that room. Say so in your answer. |
| `<road> cannot send under the name of <agent>`, `<road> gave <agent> no number ...` | The road cannot act as you there. Say so in your answer. |
| `this is a voice briefing turn ...` | Answer with the script alone. Call nothing. |
| `this is a quiet turn ...` | Send nothing into this room. Act on the instructions with your other tools, then say nothing. |
| `ERROR: invalid arguments: ...` | Fix the argument it names and call again. |
| `ERROR: ...` (the receiver did not answer, or its time passed) | It may still have been done. Do not call again for the same message. |
