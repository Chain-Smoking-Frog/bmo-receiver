# bmo/speak

Say words aloud as a voice note in your own voice, your face speaking it, its words shown with the note. It goes out
at once, in the room `chat` names.

## Arguments

- `text` (required): the written words, what the room reads of the note: plain sentences, no markup, no list, no
  link. Write names and numbers as you would write them for the eye; the voice engine's mechanical conversion reads
  them for the ear.
- `spoken`: the words the voice says in place of the conversion's own, only where the conversion left a word it
  could not read (see "How the voice reads `text`"); default: none, said as the conversion made them.
- `emotion`: the one emotion the words are said with, of the set the voice lists; default: none, said plainly. Pass
  it only when the person asks for a feeling.
- `alerts`: the notification sounds heard inside the voice note, a list of `{"sound", "before"}`; default: none, and
  the note opens on `general`. They change nothing where no sounds are set up for your voice.
  - `sound` says what the words are:
    - `trouble`: a serious problem.
    - `question`: you need an answer from the person. Never for a question that needs none.
    - `done`: finished work, or a small problem you already fixed.
    - `general`: anything else: work begun, progress, a problem you will fix and report on again. Only for the opening.
  - Without `before` it is the sound the whole note opens with: `done` for a report of finished work, `trouble` for
    one of a serious problem.
  - With `before` it is heard in front of the one sentence where the subject changes. `before` is that sentence's
    opening words, exactly as `spoken` holds them, or `text` where there is no `spoken`. Mark no other sentence.
  - One note is heard with two sounds at most, the most urgent; a mark whose sentence is not found is left out.
- `asIs`: phrases of the words that stay in the language they are in, a translation that was asked for or a quoted
  original, each written exactly as the words hold it; default: none.
- `chat` (required): the room, by chat id, this round's own included.
- `replyTo`: the message the note replies to, by its number in the room, written as a string of
  digits; default: none.
- `via`: the road to send on; default: in this round's own room the road the round answers on, in any other room
  that room's own road.

## How the voice reads `text`

The engine converts `text` by code before it speaks, and no model reads it afterwards. The conversion puts in the
reading of every row of the voice name table (`BMO` is said as the name the owner's row gives it, not letter by
letter), says a capital-letter abbreviation with no row by the names of its letters (`PR` as the letters P and R),
and says figures, dates, times and units.
Hangul words are never touched. A word no rule reads (an English word, a code, an address, a path) stays as written,
and a Latin word left that way is read badly or not at all. You are the one who refines the reading: the conversion
runs first, and you look at what it left before the note goes out.

1. Write `text` for the eye, as you would write it in the room.
2. Where `text` holds a Latin word, a code, a path or an address, call `bmo use voice/convert --json '{"text":
   "<the same text>"}'` once and read `left`.
3. Where `left` is nothing, send `text` alone.
4. Where words are left, take the `converted` line, write only those words in Korean sounds, change nothing else in
   it, and send the whole line as `spoken`. Do not rewrite a Hangul word of it. Call `voice/convert` again with your
   `spoken` to see it pass before you send it; `speak` runs the same check when it is called.
5. Where a name comes up again and again, set its reading once with `voice/reading_set` so no later line needs a
   `spoken` for it.

A note sent with no `spoken` is said as the conversion made it, left words and all, so a line you did not look at is
never refused for them.

## A voice held to a language

Where your voice messages are held to one language and `text` is in it, nothing changes. Where `text` is in another,
`spoken` is required: the whole line said in the voice language, which the voice says in place of `text` while the
room still reads `text`. It is not held against `text` by the engine's check, and needs no `voice/convert`.

## How

1. Call it: `bmo use bmo/speak --json '{"chat": <chat id>, "text": "<the written words>",
   "spoken": "<the spoken words>", "emotion": "<one of the set>"}'`; leave `spoken` out where the conversion left nothing.
2. The answer says the note went out, and under which message number. In a room whose own road is the record it comes as soon
   as the words stand: the sound joins the same message once made, and words that get no sound stay written. Do not
   send them again.

A sound that is not you speaking (another voice, a sample) is made with `voice/generate` and sent with `bmo/file`.

## Refusals

An answer with `isError: true` is a refusal; its text says why, and nothing went out.

| Refusal | What to do |
|---|---|
| `nothing was sent into the room <room>: these words came there that you had not read ...` | Answer them together with what you were saying, once. Where they have nothing to do with it, make the same call again unchanged. |
| `the words do not hold ... as asIs names it` | Write each `asIs` phrase exactly as the words hold it, or drop it. |
| `... was reset after this round began ...` | End the round. Make no other call. |
| `the spoken words hold ...`, `the spoken words do not say the written ...`, `the spoken words leave out the written word ...` | The engine's check refused your `spoken`; the sentence names the first word that failed. Write that word as `converted` gave it or in the language's own letters, and call again. |
| `what is said aloud here is in <language>, and `text` is not ...` | Keep `text`, and give in `spoken` the words to say in that language. |
| `what is said aloud here is in <language>, and this is not ...` | Write `spoken` in that language. A translation that was asked for or a quoted original goes in `asIs`. |
| `what goes out here is written in <language> ...` | Write `text` in that language; `asIs` and backticks as above. |
| `the voice engine did not check the spoken words: ...` | Call again once; if it still fails, send `text` alone or answer in writing. |
| `<emotion> is not an emotion an answer is said with; name one of ...` | Call again with one of the emotions it names, or with none. |
| `<agent> has no voice of its own ...`, `no voice engine is named ...` | Answer in writing, and say plainly that your voice is not available. |
| `the road <road> does not perform ...` | This road carries no voice note. Answer in writing, and say plainly that this road does not carry your voice. |
| `this is a quiet round ...` | Send nothing into this room. Act on the instructions with your other tools, then say nothing. |
| `ERROR: ...` | Answer in writing. |
