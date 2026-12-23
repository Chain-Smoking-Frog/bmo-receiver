# bmo/brief

Make a voice briefing for one of your own lines, in your voice: a summary of a notice turn's line, or the whole
reading of a line written as a spoken script. A briefing goes to no room and is no message: it is kept by the voice
engine and told with the line on its chip. It is made only in your own round, for your own line, and is never handed
to another room's supervisor.

## When to call

- **`summary`**: in a notice turn of the room your owner account is reached in, after you said the line with `say`,
  call it once for that last line while the turn still works. The briefing tells the turn's notices in their newest
  state, not the line read out. If you do not call it, the line's opening (its first sentence, or its first two where
  the first is short) is spoken when the round ends, with no title and no emotion. A summary needs the voice
  briefing switched on; with it off, the answer says so and nothing is made.
- **`full`**: in your own round for a line of yours that should be read aloud whole with a script you wrote, call it
  ahead of a person's chip request. Once made, the chip answers that briefing instead of making one from the line's
  words. A line with no `full` briefing ahead of the chip is read from its own words as it stands.

## Arguments

- `kind` (required): `summary` or `full`.
- `message` (required): the line's number in the room, as a string of digits.
- `text` (required): the words the voice reads aloud.
- `title`: for a `summary`, one line saying what the briefing is about, in your own words for this briefing.
- `emotion`: the one emotion the briefing is said with, one of `neutral`, `happy`, `sad`, `surprised`, `angry`,
  `sleepy`, `laughing`, `worried`, `hurt`, `straining`; omit it to be said plainly.
- `asIs`: phrases of the words that stay in the language they are in, a translation that was asked for or a quoted
  original, each written exactly as the words hold it; default: none.
- `chat` (required): the room, by chat id, this round's own included.

## How to write

- **Write `text` as sentences a person would say aloud:** no markup, symbol, list or quotation. Write names,
  acronyms, numbers, dates, times and units as you would write them; the voice unit works out how each is said.
  An emotion is one of the English words listed above only, never another language's word.
- **A summary is one or two sentences of the line's gist** (or of the notices the turn told), never the line read
  out, every notice of the turn covered in its newest state, with a `title` of one line.
- **A full reading keeps the whole line:** every figure, name and conclusion, then the emotion that fits it.

Where your voice briefings are held to one language, write `text` and `title` in it.

## Example

    bmo use bmo/brief --json '{"chat": <chat id>, "kind": "summary", "message": "412", "title": "Backup done", "emotion": "happy", "text": "The nightly backup finished."}'
    bmo use bmo/brief --json '{"chat": <chat id>, "kind": "full", "message": "412", "emotion": "neutral", "text": "The nightly backup finished at 3 AM, with nothing else changed."}'

## The answer

- Made: `Made the <kind> briefing <id> for message #<message>.`
- A line already has a full reading: `Message #<message> already has the full reading <id>.`
- Switched off: `The voice briefing is switched off, so no summary was made for message #<message>.` This is a
  normal answer: the line already went out, so say nothing about it in the room.

## Refusals

An answer with `isError: true` is a refusal; its text says why, and no briefing was made except where it says one
is kept.

| Refusal | What to do |
|---|---|
| `what goes out here is written in <language> ...` | Write the sentence it names again in that language. A translation that was asked for or a quoted original goes in `asIs`. |
| `the words do not hold ... as asIs names it` | Write each `asIs` phrase exactly as the words hold it, or drop it. |
| `... was reset after this turn began ...` | End the turn. Make no other call. |
| `a briefing is made only in the agent's own round ...` | Call it only from your own round; a job, a shell or another room's turn cannot make one. |
| `no line <message> of <agent> stands in chat <chat> to brief` | Use a line of your own with words, by its number in its room. |
| `message <message> is not the last line of a notice turn ...` | For `summary`, call only after `say` in a notice turn, for that last line. |
| `the briefing has no words to say ...` | Write the sentences the voice reads aloud in `text`. |
| `<emotion> is not an emotion a briefing is said with; name one of ...` | Call again with one of the emotions it names, or with none. |
| `<agent> has no voice of its own ...`, `no voice engine is named ...` | Answer in writing, and say plainly that your voice is not available. |
| `ERROR: invalid arguments: ...` | Fix the argument it names and call again. |
| `ERROR: ...` (the receiver or the voice engine did not answer) | The briefing was not made; answer in writing. |
