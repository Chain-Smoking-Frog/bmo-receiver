# The readings an answer is held to

The readings the code holds a chat answer and the owner's words to: the answer's own sentences, with code and
anything it quotes set aside, and whether a text waits for something to happen before it can be done. Nothing
on the send path asks the session again over what these two readings find.

## Where the readings stand

- **Two things read an answer's own sentences.** The situation note is refused where it copies a sentence a shown
  message carried, or makes a first-person claim that a reply, a fix, an attachment or a send happened; only a
  message the room's record holds counts (`docs/instruction.md`, 「The situation note」). The brain refuses a promise
  row whose action waits on a happening and names nothing to wait on, and answers whether a text waits at
  `POST /promises/waits` (`docs/api.md`).
- **What the readings use stands in the receiver's policy** (`policy/answer-reading.toml`, `[reading]`): the syllables a
  sentence of an answer ends on, beside the marks that end one wherever it stands, and the words of something that has
  to happen first — a job's end, a unit on another machine, a deployment, a result. The Hangul syllable block a word is
  told by stands in `policy/scripts.toml`. These are words of the room's language the code matches on, and so data.

## The language an answer goes out in

- Everything the machine itself says to a chat session is English: the round's system lines, a quiet instruction
  and the result it carries, and the note a replaced session holds of its own past.
- English is the language this machine talks to its agents in; it is not the language of the room.
- **With no setting, the language an answer is written in is the agent's own judgement.** No round names a
  language and nothing reads one off a message: the agent answers each person in the language it knows for that
  person, and the agent's manual states the rule. Nothing on the send path reads such an answer's language.
- **A supervisor's `messageLanguage` holds its written words** (`GET /supervisors/{name}` of the agency, one of
  `ko`, `en`, `ja` and `zh-CN`), over the person's and the account's language. It is read afresh for each send; while
  the agency does not answer, the value last read holds, and none where none was read.
- **What is judged** is a `say`'s words, a `speak`'s `text` and the caption of a picture, a file or a voice note,
  where they go straight into a room. A handed order goes out as the words of the supervisor it is handed to, under that one's setting.
- **What is set aside:** code, quotations, quoted lines, shell lines, links, paths, mentions, and the phrases the
  call names in `asIs`.
- **How a sentence is told** (`policy/output-language.toml`): by the scripts its words are written in. A few
  foreign words in a row are read as a name, as is a row of capitalised Latin words; words of another script also
  refuse a sentence they outnumber. A text with no word of the chosen language passes only as a few Latin words.
  For English, a long sentence in Latin letters is told apart from other languages by `whatlang`; a short one is
  not.
- **A sentence in another language refuses the send** `output-language` and nothing goes out; the session writes it
  again. Nothing is translated on the way.
- **`voiceLanguage` holds what is said aloud** (`ko` or `en`). A `speak` whose `text` is in it is said as ever, the
  engine told the language. One whose `text` is not names `spoken` in that language, which the voice says in its
  place with no check against `text` (`speak-other-language`, `spoken-language`). A sound file goes out only with a
  `transcript`, it and `said` in that language (`voice-untranscribed`): the receiver hears none of the sound.
- **`briefingLanguage` holds voice briefings** (`docs/voiced-notices.md`, 「The language a briefing is read in」).
- **Words that stand in a language only by their `asIs` phrases name the engine no language,** so it reads theirs
  off the words.
- **A session is told of the three** by one `[language]` line at the head of a round's prompt, on the first round
  of a session or a generation of it where one is set, and on the first after they change, lifting included. What
  was told is kept in the settings table under the agent and the session's scope once the round's send is taken.

## A promise stands on a record

- **A session's memory is gone the next time it is replaced**, so a promise to do something later stands only where
  the same round wrote it down, as an item or as a memory. A fault is never answered with a promise to act otherwise:
  it is mended in that round or by an item filed in it, and a memory alone is no prevention of it.
- **Recording a promise is the agent's own**, with its tools, in the round that made it. A supervisor that wants a room
  held to it chains a stage whose text asks whether the promise was recorded; no item round of the receiver's asks.
  Where a promise was filed as a row that waits on a happening with nothing set to wake it, the brain refuses the row
  and names what it waits on.

## A rule the owner sets stands on a row

- **Words that set what is to be done from a situation on** stand as a situation memory, filed by the agent with its
  tools in the round that read them: `memory_add` with the room, a condition and an action, `by` and `message` naming who
  said it and where, `replaces` taking the place of a rule already standing, `slug` naming it, and `global` for a rule
  tied to no room at all. The condition is the half a later situation is judged against, so it is written as the
  situation rather than as this one round.
- **No round of the receiver files it and none asks after it**: filing is the agent's own, and a supervisor that wants
  the room held to it chains a stage whose text asks.
