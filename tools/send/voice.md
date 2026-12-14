# bmo/voice

Hand a voice note, an OGG/Opus file on this machine, to another room. That room's own round says its words as its
message; nothing goes out on this call. To say words aloud in the room this turn answers, call `bmo/speak`.

## Arguments

- `path` (required): the absolute path of an OGG/Opus file on this machine.
- `chat`: the room, by chat id; default: the room this turn answers.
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

`Handed to <agent> to say in chat <room> in its own turn (order <id>); nothing went out on this call, so do not send
it again.` That room's supervisor sends it in its own round.

## Refusals

An answer with `isError: true` is a refusal; its text says why, and nothing was handed.

| Refusal | What to do |
|---|---|
| `... was reset after this turn began ...` | End the turn. Make no other call. |
| `this call was made outside any room's turn ...` | Call again with `chat`. |
| `this is a voice briefing turn ...` | Answer with the script alone. Call nothing. |
| `this is a quiet turn ...` | Send nothing into this room. Act on the instructions with your other tools, then say nothing. |
| any other sentence (the room's supervisor could not be found or handed the note) | Read the reason; correct the room in `chat`, or say in your answer that the note could not be handed. |
| `ERROR: invalid arguments: ...` | Fix the argument it names and call again. |
| `ERROR: ...` (the receiver did not answer, or its time passed) | It may still have been handed. Do not call again in this turn; say what you tried. |
