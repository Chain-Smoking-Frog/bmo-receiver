# bmo/photo

Send one picture, or several as one album, into a room. What you say of the pictures goes into your answer.

## Arguments

- `pictures` (required): the pictures, in order. Each is `{"url": ..., "label": ...}`:
  - `url` (required): a web address, or a file under the data root that stands in the folders that are your
    account's own: the kept files, the pictures and the outbox of the rooms you stand in. Pass a relative path
    such as `data/collected/<file>.png`; it is read against the folder that holds the data root, then the data
    root, then the working folder.
  - `label`: a word drawn on a dark band along the lower edge of that picture; default: none.
- `asIs`: phrases of the caption that stay in the language they are in, a translation that was asked for or a quoted
  original, each written exactly as the caption holds it; default: none. It matters where your messages are held to one language.
- `chat` (required): the room, by chat id, this round's own included.
- `replyTo`: the message this send replies to, by its number in that room, written as a string of
  digits; default: none.
- `ownerMessage`: only for a picture another room keeps: the number, as a string of digits, of the owner's own
  message that asked for it or said it is fine, one this round holds (usually a number in this round's room,
  where `replyTo` is one in the room the send goes into); default: none. Never name a message in which the owner
  did neither, or somebody else's.
- `via`: the road to send on; default: in this round's own room the road this round answers on, in any other room
  that room's own road. Pass it only when the room is reached on more
  than one road.
- `caption`: words under the pictures. In your own round's room a caption is refused; leave it out and put the words
  in your answer.

## Examples

    bmo use bmo/photo --json '{"chat": <chat id>, "pictures": [{"url": "<url>"}]}'
    bmo use bmo/photo --json '{"chat": <chat id>, "pictures": [{"url": "data/collected/<a>.png", "label": "before"}, {"url": "data/collected/<b>.png", "label": "after"}]}'

## The answer

Plain text lines:

- `sent` for one picture, `sent N of M pictures as an album` for several.
- `not sent as pictures (N):` with each address and why, when some did not go.
- `sent without the label drawn in (N):` with each address, when a label could not be drawn.
- Outside your own round (a job, a worker), or with a `caption` for a room another supervisor answers, the pictures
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
| `a picture to send and the room to send it to` | Pass at least one `url` that is not empty. |
| `<url> is neither a web address nor a file of the data root`, `... is not a file on this machine`, `... is outside the data root of <agent>` | Pass a web address or a path of a file under the data root. |
| `path-outside: the path is not one of the caller's own` | That picture stands beyond your account's own folders, which is answered the same whether a file stands there or not. Lay the picture in the room's outbox or pass a web address, and call again. |
| `<path> is kept for room <room>, and a room's file goes into another room (chat <chat>) only on the owner's own word ...` | Where the owner asked for that picture here or allowed it, call again with their message's number as `ownerMessage`. Where they may not know it is another room's, ask them once and do as they answer. Where somebody else asked, say it stays in its room. Send nothing else in its place. |
| `a job never sends a file a room keeps ...` | Make the picture yourself and send that file. |
| `no picture was sent`, after the `not sent as pictures` lines | Read why each failed; fix those addresses, or say in your answer that the pictures could not be sent. |
| `the road <road> does not perform ...` | That road carries no pictures. Pass `via` with another road that reaches the room, or say so in your answer. |
| `another agent answers this room ...`, `the role of <agent> gives no sending`, `... is read-only ...`, `... has its avatar switch off ...`, `... is archived and locked ...` | Nothing of yours goes into that room. Say so in your answer. |
| `<road> cannot send under the name of <agent>`, `<road> gave <agent> no number ...` | The road cannot send as you there. Say so in your answer. |
| `this is a quiet round ...` | Send nothing into this room. Act on the instructions with your other tools, then say nothing. |
| `ERROR: invalid arguments: ...` | Fix the argument it names and call again. |
| `ERROR: ...` (the receiver did not answer, or its time passed) | The pictures may still have gone. Look at the room before calling again. |
