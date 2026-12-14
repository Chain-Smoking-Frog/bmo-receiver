# bmo/speak

Say words aloud as a voice note in your own voice, your face speaking it, its words shown with the note. It goes out
at once, in the room this turn answers or in the room `chat` names.

## Arguments

- `text` (required): the words the voice says, as you would say them aloud: plain sentences, no markup, no list, no
  link. Write names and numbers as you would write them; the voice unit works out how each word is said.
- `emotion`: the one emotion the words are said with, of the set the voice lists; default: none, said plainly. Pass
  it only when the person asks for a feeling.
- `chat`: the room, by chat id; default: the room this turn answers.
- `replyTo`: the message the note replies to, by its number in the room, written as a string of
  digits; default: none.
- `via`: the road to send on; default: the one this turn answers on.

## How

1. Call it: `bmo use bmo/speak --json '{"text": "<the words>", "emotion": "<one of the set>"}'`.
2. The answer says the note went out, and under which message number.

A sound that is not you speaking (another voice, a sample) is made with `voice/generate` and sent with `bmo/file`.

## Refusals

An answer with `isError: true` is a refusal; its text says why, and nothing went out.

| Refusal | What to do |
|---|---|
| `... was reset after this turn began ...` | End the turn. Make no other call. |
| `<emotion> is not an emotion an answer is said with; name one of ...` | Call again with one of the emotions it names, or with none. |
| `<agent> has no voice of its own ...`, `no voice engine is named ...` | Answer in writing, and say plainly that your voice is not available. |
| `the road <road> does not perform ...` | This road carries no voice note. Answer in writing, and say plainly that this road does not carry your voice. |
| `this is a voice briefing turn ...` | Answer with the script alone. Call nothing. |
| `this is a quiet turn ...` | Send nothing into this room. Act on the instructions with your other tools, then say nothing. |
| `ERROR: ...` | Answer in writing. |

A turn marked VOICE BRIEFING or VOICE READING is not a voice note to send: answer with the script alone and call
nothing.
