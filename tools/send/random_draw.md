# bmo/random_draw

Make a fair draw, post its line (the result, the seed and the method) in the room, and answer with the result.
Speak only of results this tool drew.

## Arguments

- `shape` (required): `dice`, `range`, `pick` or `shuffle`. Pass only the fields of that shape; a field of another
  shape is refused.
- `dice`: `sides` (required), faces on each die, 2 to 1000; `count`, how many dice, 1 to 100, default: 1;
  `modifier`, added to the total, within ±10000, default: 0.
- `range`: `min` and `max` (both required), both included; `min` not above `max`, at most 2^32 values.
- `pick`: `items` (required), the entries, at most 1000 of at most 200 characters each; `take`, how many to pick,
  none twice, 1 to the number of items, default: 1.
- `shuffle`: `items` (required), 2 to 1000 entries, put in a fair order.
- `label`: what the draw decides, at the head of the room line; default: none.
- `chat` (required): the room, by chat id, this round's own included.
- `via`: the road to send on; default: the road this round answers on. Pass it only when the room is reached on more
  than one road.

## Examples

    bmo use bmo/random_draw --json '{"chat": <chat id>, "shape": "dice", "sides": 6, "count": 2}'
    bmo use bmo/random_draw --json '{"chat": <chat id>, "shape": "range", "min": 1, "max": 100, "label": "the winning number"}'
    bmo use bmo/random_draw --json '{"chat": <chat id>, "shape": "pick", "items": ["Ann", "Ben", "Cho"], "take": 1, "label": "who goes first"}'
    bmo use bmo/random_draw --async --room <chat id> --agent <your name> --json '{"chat": <chat id>, "shape": "shuffle", "items": ["A", "B", "C"]}'

With `--async` the round goes on and the draw's end wakes you in the room with the same answer.

## The answer

Plain text lines:

- `draw <id>: <result>`
- `asked: <what was asked>`, with ` · <label>` when given
- `seed <seed> · method <method> · ...`, naming the commitment the seed answers, or that it is the room's first draw
- Then two lines for you: the room line is out already, so state the result without repeating the seed, and do not
  draw again for the same thing; a person who asks whether it was fair can be told it is checked with
  `bmo draw verify <id>`.

Outside your own round in that room (a job, a worker, another room's round) the draw is handed to the room's
supervisor instead, and the answer is `Handed to <agent> to say in chat <room> in its own round (order <id>)`.
Nothing was drawn on that call; do not call again.

## Refusals

An answer with `isError: true` is a refusal; its text says why.

| Refusal | What to do |
|---|---|
| `... was reset after this round began ...` | End the round. Make no other call. |
| `name the room with chat: a send goes to no room by default, not even this round's own` | Call again with `chat`. |
| a sentence naming a field (`a dice draw needs sides`, `... not belong to a <shape> draw`, a value out of its limits) | Fix that field and call again. Nothing was drawn. |
| `draw <id> is recorded, but its line did not go out ...`, or `... no sentence in the rooms' language could be made of its line ...` | The draw is kept: do not draw again. Give the result from the line the refusal shows above it, where it shows one; otherwise say that the draw's line did not go out. |
| `the road <road> does not perform ...` | That road carries no text line, so nothing was drawn. Pass `via` with another road that reaches the room, or say so in your answer. |
| `another agent answers this room ...`, `the role of <agent> gives no sending`, `... is read-only ...`, `... has its avatar switch off ...`, `... is archived and locked ...` | Nothing of yours goes into that room. Say so in your answer. |
| `this is a quiet round ...` | Send nothing into this room. Act on the instructions with your other tools, then say nothing. |
| `ERROR: invalid arguments: ...` | Fix the argument it names and call again. |
| `ERROR: ...` (the receiver did not answer, or its time passed) | The draw may have been made. Do not draw again; look at the room for its line. |
