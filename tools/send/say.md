# bmo/say

Say words in a room, written only; `bmo/speak` says them aloud. In the room this round answers, or any other room you answer, they go out at once as your
message. Only a room another supervisor answers gets them as a handed order for that supervisor, and nothing goes
out on this call. What you do not say is not sent: a round's closing words reach no room.

## Arguments

- `text` (required): the words.
- `asIs`: phrases of the words that stay in the language they are in, a translation that was asked for or a quoted
  original, each written exactly as the words hold it; default: none. It matters where your messages are held to one language.
- `chat` (required): the room, by chat id, this round's own included.
- `reply`: `true` asks a room another supervisor answers for an answer back; it comes to you as a wake in the
  room you asked from. It does nothing for a room you answer, whose answer reaches you as that room's words;
  default: `false`.
- `replyTo`: the message the words reply to, by its number in the target room, written as a string of
  digits; default: none.
- `via`: the road to send on; default: in this round's own room the road the round answers on, in any other room
  that room's own road. Pass it only when the room is reached on more than one
  road.

## Example

    bmo use bmo/say --json '{"chat": <chat id>, "text": "The build is done.", "reply": true}'

## The answer

In a room you answer: `Said to chat <room> as message <id>.` In a room another supervisor answers: `Handed
to <agent>, the supervisor of chat <room> (order <id>); nothing went out on this call, so do not send it
again.` With `reply: true` a second line may say the answer will not be brought back, because this room has
asked other rooms for several answers in a short stretch; the words were still handed.

## Refusals

An answer with `isError: true` is a refusal; its text says why, and nothing was handed.

| Refusal | What to do |
|---|---|
| `nothing was sent into the room <room>: these words came there that you had not read ...` | Answer them together with what you were saying, once. Where they have nothing to do with it, make the same call again unchanged. |
| `what goes out here is written in <language> ...` | Write the sentence it names again in that language. A translation that was asked for or a quoted original goes in `asIs`; code and commands go in backticks. |
| `the words do not hold ... as asIs names it` | Write each `asIs` phrase exactly as the words hold it, or drop it. |
| `... was reset after this turn began ...` | End the turn. Make no other call. |
| `name the room with chat: a send goes to no room by default, not even this round's own` | Call again with `chat`. |
| `this is a quiet round ...` | Send nothing into this room. Act on the instructions with your other tools, then say nothing. |
| any other sentence (no supervisor answers that room, a road that does not reach it) | Correct `chat` or `via` and call again, or tell the room plainly what could not be sent. |
| `ERROR: invalid arguments: ...` | Fix the argument it names and call again. |
| `ERROR: ...` (the receiver did not answer, or its time passed) | It may still have gone out or been handed. Do not call again in this round; say what you tried. |
