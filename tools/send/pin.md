# bmo/pin

Pin a message quietly, with no notice to the room, or unpin it.

## Arguments

- `message` (required): the message, by its number in the room, written as a string of digits.
- `unpin`: `true` to unpin it; default: `false`.
- `chat` (required): the room, by chat id, this round's own included.
- `via`: the road to send on; default: the road this round answers on. Pass it only when the room is reached on more
  than one road.

## Examples

    bmo use bmo/pin --json '{"chat": <chat id>, "message": "<message number>"}'
    bmo use bmo/pin --json '{"chat": <chat id>, "message": "<message number>", "unpin": true}'

## The answer

- `pinned message <message>`, or `unpinned message <message>`.
- Outside your own round in that room (a job, a worker, another room's round) the pin is handed to the room's
  supervisor instead, and the answer is `Handed to <agent> to say in chat <room> in its own round (order <id>)`.
  Nothing went out on that call; do not send it again.

## Refusals

An answer with `isError: true` is a refusal; its text says why, and nothing was changed.

| Refusal | What to do |
|---|---|
| `... was reset after this round began ...` | End the round. Make no other call. |
| `name the room with chat: a send goes to no room by default, not even this round's own` | Call again with `chat`. |
| `the road <road> does not perform ...` | That road carries no pins. Pass `via` with another road that reaches the room, or say so in your answer. |
| the road's own sentence (an unknown message, no right to pin) | Correct `message`, or say in your answer that it could not be pinned. |
| `another agent answers this room ...`, `the role of <agent> gives no sending`, `... is read-only ...`, `... has its avatar switch off ...`, `... is archived and locked ...` | Nothing of yours goes into that room. Say so in your answer. |
| `<road> cannot send under the name of <agent>`, `<road> gave <agent> no number ...` | The road cannot act as you there. Say so in your answer. |
| `this is a quiet round ...` | Send nothing into this room. Act on the instructions with your other tools, then say nothing. |
| `ERROR: invalid arguments: ...` | Fix the argument it names and call again. |
| `ERROR: ...` (the receiver did not answer, or its time passed) | It may still have been done. Do not call again for the same message. |
