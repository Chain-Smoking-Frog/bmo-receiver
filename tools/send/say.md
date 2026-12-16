# bmo/say

Say words in a room. In the room this turn answers they go out at once as your message. In any other room, even one
you answer yourself, they reach that room's own session as a handed order, which acts on them in its own turn, and
nothing goes out on this call. That is how work is handed to another room's session. What you do not say is not
sent: a turn's closing words reach no room.

## Arguments

- `text` (required): the words.
- `chat`: the room, by chat id; default: the room this turn answers.
- `reply`: `true` asks that room for an answer back; it comes to you as a wake in the room you asked from;
  default: `false`.
- `replyTo`: the message the words reply to, by its number in the target room, written as a string of
  digits; default: none.
- `via`: the road to send on; default: that room's own road. Pass it only when the room is reached on more than one
  road.

## Example

    bmo use bmo/say --json '{"chat": <chat id>, "text": "The build is done.", "reply": true}'

## The answer

In the room this turn answers: `Said to chat <room> as message <id>.` In another room: `Handed to <agent> in chat
<room> (order <id>); that room's own session takes it up in its own turn, nothing went out on this call, so do not
send it again.` With `reply: true` a second line may say the answer will not be brought back, because this room has
asked other rooms for several answers in a short stretch; the words were still handed.

## Refusals

An answer with `isError: true` is a refusal; its text says why, and nothing was handed.

| Refusal | What to do |
|---|---|
| `... was reset after this turn began ...` | End the turn. Make no other call. |
| `this call was made outside any room's turn ...` | Call again with `chat`. |
| `this is a voice briefing turn ...` | Answer with the script alone. Call nothing. |
| `this is a quiet turn ...` | Send nothing into this room. Act on the instructions with your other tools, then say nothing. |
| any other sentence (no supervisor answers that room, a road that does not reach it) | Correct `chat` or `via` and call again, or tell the room plainly what could not be sent. |
| `ERROR: invalid arguments: ...` | Fix the argument it names and call again. |
| `ERROR: ...` (the receiver did not answer, or its time passed) | It may still have been handed. Do not call again in this turn; say what you tried. |
