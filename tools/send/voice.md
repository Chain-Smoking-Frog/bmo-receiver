# bmo/voice

Send a voice note, an OGG/Opus file on this machine, into a room. In the room this round answers it goes out at once
as your message. In any other room, even one you answer yourself, it reaches that room's own session as a handed
order, which acts on it in its own round, and nothing goes out on this call. That is how work is handed to another
room's session. To say words aloud in the room this round answers, call `bmo/speak`.

## Arguments

- `path` (required): the absolute path of an OGG/Opus file on this machine.
- `chat` (required): the room, by chat id, this round's own included.
- `caption`: the words the room reads under the note; default: none.
- `said`: what the note says, when the caption is not it; default: none.
- `transcript`: what was actually read out, when it differs from the caption; default: none.
- `replyTo`: the message the note replies to, by its number in that room, written as a string of
  digits; default: none.
- `via`: the road to send on; default: that room's own road. Pass it only when the room is reached on more than one
  road.

## Example

    bmo use bmo/voice --json '{"chat": <chat id>, "path": "/path/to/note.ogg", "caption": "The build is done."}'

## The answer

In the room this round answers: `Said to chat <room> as message <id>.` In another room: `Handed to <agent> in chat
<room> (order <id>); that room's own session takes it up in its own round, nothing went out on this call, so do not
send it again.`

## Refusals

An answer with `isError: true` is a refusal; its text says why, and nothing was handed.

| Refusal | What to do |
|---|---|
| `... was reset after this turn began ...` | End the turn. Make no other call. |
| `name the room with chat: a send goes to no room by default, not even this round's own` | Call again with `chat`. |
| `this is a quiet round ...` | Send nothing into this room. Act on the instructions with your other tools, then say nothing. |
| any other sentence (the room's supervisor could not be found or handed the note) | Read the reason; correct the room in `chat`, or say in your answer that the note could not be handed. |
| `ERROR: invalid arguments: ...` | Fix the argument it names and call again. |
| `ERROR: ...` (the receiver did not answer, or its time passed) | It may still have been handed. Do not call again in this round; say what you tried. |
