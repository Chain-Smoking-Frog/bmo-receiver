# bmo/voice_claim

Save the voice of someone in a live talk who says the voice is theirs. Call it after you have answered them.

## Arguments

- `message` (required): the `[live]` message they said it in, by its number in the room, written as a string of
  digits.
- `name`: the name they gave, only where they are not the account speaking in the talk; default: none, the account's
  own voice.
- `chat`: the room of that message, by chat id; default: the room this round answers. Where the message's line
  names another room in `[chat:…]`, pass it, or the claim finds no part.

## How

1. Call it: `bmo use bmo/voice_claim --json '{"message": "<number>"}'`.
2. The answer says the voice is saved.

A voice that is only recognised grants nothing, and neither does a saved one.

## Refusals

An answer with `isError: true` is a refusal; its text says why, and nothing was saved.

| Refusal | What to do |
|---|---|
| `No part of a live talk is held under that message` | The talk's part is no longer held. Ask them to say it again in the talk, then claim that message. |
| `The part's voice was not judged, so nothing is saved` | The words were too short to judge. Ask them to say more, then claim that message. |
| Another sentence, such as `the voice was recognised as another person's` | Nothing is saved. Say what it says plainly. |
| `The part was said to another supervisor`, `A voice is claimed by a supervisor's own working round` | It is not yours to claim. Do not call again. |
