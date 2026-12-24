# bmo/file

Send one file from this machine for the room to save or open, or several files as one album. A picture the room is
to look at goes with `bmo/photo`. What you say of the files goes into your answer.

## Arguments

- `files` (required): the files, in order. One goes as a document, several as one album. Each is
  `{"path": ..., "name": ...}`:
  - `path` (required): the absolute path of a file on this machine, inside the folders that are your account's
    own: your home and your agent's work folder, and the kept files, the pictures and the outbox of the rooms you
    stand in. A temporary folder your session alone sees stands elsewhere on this machine and is not reached, so
    lay a file you mean to send in your work folder first.
  - `name`: the name the room reads it under; default: the file's own name.
- `asIs`: phrases of the caption that stay in the language they are in, a translation that was asked for or a quoted
  original, each written exactly as the caption holds it; default: none. It matters where your messages are held to one language.
- `chat` (required): the room, by chat id, this round's own included.
- `replyTo`: the message this send replies to, by its number in that room, written as a string of
  digits; default: none.
- `ownerMessage`: only for a file another room keeps: the number, as a string of digits, of the owner's own
  message that asked for it or said it is fine, one this round holds (usually a number in this round's room,
  where `replyTo` is one in the room the send goes into); default: none. Never name a message in which the owner
  did neither, or somebody else's.
- `via`: the road to send on; default: in this round's own room the road this round answers on, in any other room
  that room's own road. Pass it only when the room is reached on more
  than one road.
- `caption`: words with the files. In your own round's room a caption is refused; leave it out and put the words
  in your answer.

## Examples

    bmo use bmo/file --json '{"chat": <chat id>, "files": [{"path": "/path/to/report.pdf"}]}'
    bmo use bmo/file --json '{"chat": <chat id>, "files": [{"path": "/path/to/a.csv", "name": "march.csv"}, {"path": "/path/to/b.csv"}]}'

## The answer

Plain text lines:

- `sent <name> to chat <chat>` for one file.
- `sent N of M files as an album to chat <chat>` for several, after `not sent as files (N):` with each file and why
  when some did not go.
- Outside your own round (a job, a worker), or with a `caption` for a room another supervisor answers, the files
  are handed to the room's supervisor instead, and the answer is `Handed to <agent>, the supervisor of chat <room>
  (order <id>); nothing went out on this call, so do not send it again.`

## Refusals

An answer with `isError: true` is a refusal; its text says why, and nothing more was sent.

| Refusal | What to do |
|---|---|
| `nothing was sent into the room <room>: these words came there that you had not read ...` | Answer them together with what you were saying, once. Where they have nothing to do with it, make the same call again unchanged. |
| `what goes out here is written in <language> ...` | Write the sentence it names again in that language. A translation that was asked for or a quoted original goes in `asIs`; code and commands go in backticks. |
| `the words do not hold ... as asIs names it` | Write each `asIs` phrase exactly as the caption holds it, or drop it. |
| `... was reset after this round began ...` | End the round. Make no other call. |
| `name the room with chat: a send goes to no room by default, not even this round's own` | Call again with `chat`. |
| `a file to send and the room to send it to` | Pass at least one `path` that is not empty. |
| `<path> is no file on this machine ...` | Check the path with `ls`, then call again with the right one. |
| `path-outside: the path is not one of the caller's own` | That path stands beyond your account's own folders, which is answered the same whether a file stands there or not. Lay the file in your work folder or your home, or name one in the room's own folders, and call again; a temporary folder only your session sees is not reached. |
| `<name> is <size> bytes, past the <largest> bytes <provider> takes a file at` | Send a smaller file, such as a compressed one or a part, or say in your answer that it is too large for this room. |
| `<path> is kept for room <room>, and a room's file goes into another room (chat <chat>) only on the owner's own word ...` | Where the owner asked for that file here or allowed it, call again with their message's number as `ownerMessage`. Where they may not know it is another room's, ask them once and do as they answer. Where somebody else asked, say it stays in its room. Send nothing else in its place. |
| `a job never sends a file a room keeps ...` | Make the material yourself and send that file. |
| `the road <road> does not perform ...` | That road carries no files. Pass `via` with another road that reaches the room, or say so in your answer. |
| `another agent answers this room ...`, `the role of <agent> gives no sending`, `... is read-only ...`, `... has its avatar switch off ...`, `... is archived and locked ...` | Nothing of yours goes into that room. Say so in your answer. |
| `<road> cannot send under the name of <agent>`, `<road> gave <agent> no number ...` | The road cannot send as you there. Say so in your answer. |
| `this is a quiet round ...` | Send nothing into this room. Act on the instructions with your other tools, then say nothing. |
| `ERROR: invalid arguments: ...` | Fix the argument it names and call again. |
| `ERROR: ...` (the receiver did not answer, or its time passed) | The files may still have gone. Look at the room before calling again. |
