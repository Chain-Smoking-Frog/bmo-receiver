# bmo/voice

Send a voice note, an OGG/Opus file on this machine, into a room. In the room this round answers, or any
other room you answer, it goes out at once as your message. Only a room another supervisor answers gets it
as a handed order for that supervisor, and nothing goes out on this call. To say words aloud in the room
this round answers, call `bmo/speak`.

## Arguments

- `path` (required): the absolute path of an OGG/Opus file on this machine.
- `chat` (required): the room, by chat id, this round's own included.
- `caption`: the words the room reads under the note; default: none.
- `said`: what the note says, when the caption is not it; default: none.
- `transcript`: what was actually read out, when it differs from the caption; default: none. Where your voice
  messages are held to one language it is required, and it and `said` are in that language.
- `asIs`: phrases of the words that stay in the language they are in, a translation that was asked for or a quoted
  original, each written exactly as the words hold it; default: none. It matters where your messages are held to one language.
- `replyTo`: the message the note replies to, by its number in that room, written as a string of
  digits; default: none.
- `via`: the road to send on; default: in this round's own room the road the round answers on, in any other room
  that room's own road. Pass it only when the room is reached on more than one
  road.

## Example

    bmo use bmo/voice --json '{"chat": <chat id>, "path": "/path/to/note.ogg", "caption": "The build is done."}'

## The answer

In a room you answer: `Said to chat <room> as message <id>.` In a room another supervisor answers: `Handed
to <agent>, the supervisor of chat <room> (order <id>); nothing went out on this call, so do not send it
again.`

## Refusals

An answer with `isError: true` is a refusal; its text says why, and nothing was handed.

| Refusal | What to do |
|---|---|
| `nothing was sent into the room <room>: these words came there that you had not read ...` | Answer them together with what you were saying, once. Where they have nothing to do with it, make the same call again unchanged. |
| `what goes out here is written in <language> ...` | Write the sentence it names again in that language. A translation that was asked for or a quoted original goes in `asIs`; code and commands go in backticks. |
| `what is said aloud here is in <language>: give in `transcript` ...` | Give what the sound says in `transcript`, or say the words with `bmo/speak`. |
| `what is said aloud here is in <language>, and this is not ...` | Say it in that language with `bmo/speak`. A translation that was asked for or a quoted original goes in `asIs`. |
| `the words do not hold ... as asIs names it` | Write each `asIs` phrase exactly as the words hold it, or drop it. |
| `... was reset after this turn began ...` | End the turn. Make no other call. |
| `name the room with chat: a send goes to no room by default, not even this round's own` | Call again with `chat`. |
| `this is a quiet round ...` | Send nothing into this room. Act on the instructions with your other tools, then say nothing. |
| any other sentence (the room's supervisor could not be found or handed the note) | Read the reason; correct the room in `chat`, or say in your answer that the note could not be handed. |
| `ERROR: invalid arguments: ...` | Fix the argument it names and call again. |
| `ERROR: ...` (the receiver did not answer, or its time passed) | It may still have gone out or been handed. Do not call again in this round; say what you tried. |
