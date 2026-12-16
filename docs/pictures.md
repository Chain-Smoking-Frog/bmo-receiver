# Pictures

Pictures an agent sends, pictures it receives and keeps, the profile pictures the console shows, and whether an
agent opens a picture at all. How a chat service fetches, uploads and re-encodes a picture is that service's; the
receiver keeps the pictures and decides what a session is shown.

## Photos

- **An agent can put pictures in a chat, not just text,** with the send tool's `photo` entry or
  `bmo photo [--chat <chatId>] [--via <road>] --url <imageUrl> [--label <word>] [--url ... [--label ...]]
  [--caption <text>]` (the owner's chat when `--chat` is absent).
- **A picture carries no words of the agent's.** In the agent's own round a picture goes without a caption, and
  what the agent says of it is its own `say`; a caption is words, which go out as `say` sends them
  (`docs/messages.md`, 「What an agent can send back」), and pictures asked from outside that round, or for another
  supervisor's room, are handed to the room's supervisor (`docs/messages.md`, 「Words handed to the room's
  supervisor」).
- **One picture goes as a photo and several as one album**, as many to an album as the room's chat service
  declares and no more, on the road `via` names where that road reaches the room: a group larger than that number is
  divided at it, its words standing once. A service declaring no album takes each picture as a send of its own, in
  the order they were given, its words once with them. Every
  picture is archived like any message the agent sent. The pictures of one album are never broken up into sends of
  their own, and no picture is sent again because another of them did not go.
- **A `--label` after a `--url` is drawn into that picture** on a dark band along its bottom edge, so pictures of
  different things are told apart by the pictures alone.
- **A picture with transparency goes laid on white,** since the diagrams a search keeps are black lines on a
  transparent ground, and a labelled picture is laid on white before its band is drawn.
- **A chat service may refuse a picture;** each picture that did not go is printed with why, and a call that sent
  none fails on a refusal naming each.
- **If nothing can go, nothing is sent:** no text stands in for the pictures, and the call's refusal names each
  picture with why, for the agent to say.
- **A `--url` that is neither a web address nor a file under the data root is refused** before anything goes. A
  relative path is read against the folder that holds the data root, the data root itself and the working folder,
  in that order. A web address goes as it stands and the chat service fetches it; a file is handed over as a
  file on this machine's disk, read from it only as the send carries it (bmo-chat's `docs/protocol.md`, 「Files
  carried as parts」), so a chat service needs no reach into this machine's data root and the receiver never holds
  the file whole. A picture with a label drawn into it is read here to be drawn, and goes as the drawn bytes.

## A picture an agent sent

- **A picture an agent sent is kept like a picture it received.** The bytes handed over with the send are filed
  under the message the send is kept as, the first as `images/<chatId>/<messageId>.jpg` and an album's later
  pictures as `<messageId>-1.jpg` and on, and the row points at the first.
- **A picture sent as a file is kept as a picture too.** A file send's file of an image type is filed in the
  picture store under the message the file is kept as, so the console draws it as that message's picture; every
  other file of a send goes to the message-file store (`docs/room-files.md`, 「Message files」).
- **A web address is the chat service's to fetch:** nothing of it is read here, so it is not filed unless the
  picture is handed over with the send.
- **A picture the road said did not go is left out of the archive,** and keeping never fails a send: the picture
  is already in the room by the time it runs. An album keeps the pictures that went, in their order.
- **A row that holds an address and no picture** is repaired by `bmo archive photo-repair`, which reads the
  address out of each such row, redraws what it finds as JPEG laid on white and files it under the message. It
  prints what it would try and writes nothing without `--write`, and it leaves the text of a repaired row alone.

## Pictures received

- **Photos posted in an allowed room are kept**, as the chat service hands them over or fetches them, as
  `images/<chatId>/<messageId>.jpg` under the data root, a later picture of the same message as
  `<messageId>-1.jpg` and on. An image the chat service hands over as a document of an image type goes down the
  same path.
- **A picture the chat service did not carry with its message** is filed the same way when a pass fills the row
  later (`docs/room-files.md`, 「Files filled in later」).
- **A picture larger than the resize threshold** is downscaled to the maximum dimension and re-encoded as JPEG
  before it is stored, so a session always reads a file it can afford to open; a picture that is not a JPEG and has
  transparency is laid on white and stored as JPEG whatever its size. A sticker keeps its transparency, as the two
  points below state.
- **A sticker or an animation that moves is kept as it came.** A picture the chat service hands over as a sticker
  or an animation (bmo-chat's `docs/contract.md`, 「Files」) whose bytes are an animated WebP or a GIF of more than
  one frame is filed byte for byte under the extension of its own type, `<messageId>.webp` or `<messageId>.gif`,
  and served with that type: a redraw keeps the first frame alone, so neither the threshold nor its transparency
  redraws it. A still animation is kept as any picture is.
- **A still sticker keeps its transparency,** since the console draws a sticker on the page's own ground, light or
  dark. A sticker that does not move and has transparency is never laid on white: a PNG or a still WebP no larger
  than the resize threshold is filed byte for byte as `<messageId>.png` or `<messageId>.webp`, and any other one,
  or one larger than the threshold, is brought inside the maximum dimension, each pixel weighed by its own alpha as
  it is brought down, and written as PNG, `<messageId>.png`. Each is served with the type of its own extension. A
  still sticker with no transparency is kept as any picture is.
- **A message whose picture came as a sticker is marked a sticker:** its `kind` is `sticker` (`docs/api.md`,
  「Messages」), as a sticker the record sends is, so the console draws it as a sticker rather than a photo. A sticker
  of any other type marks its message the same way (`docs/room-files.md`, 「Message files」).
- **The message is archived like any other,** with the caption as its text or the picture placeholder when there
  is none, and the archive row keeps the stored path plus the id of the message it replies to.
- **A picture with no caption still reaches the session with its note.** The line stands its sender's words, empty
  where there were none, then the note naming the saved path (`image: <path>` where the room
  looks at pictures, the note that it does not look where it does not). A picture that could not be written says
  it was not stored rather than leaving a line with nothing in it; the round reads the message after the file is
  kept, never the hand-over that came before it.
- **Several photos sent at once reach the agent as one message.** The archive keeps a row for each picture of an
  album, each naming the album's first message, and every list of a room's messages a session reads (the new
  messages, the archived stretch, the messages waited on, a push mid-round, the recent lines the gate reads) stands
  an album as one line: under its first message's number, its words once, a note for each picture, a note of how
  many pictures it holds and a note naming the other messages it went out with, so an answer can still be pinned
  to any of them. An album an agent sent stands the same way: its one row's later pictures, kept beside its first
  (「A picture an agent sent」), each take a note of their own and are counted with it.
- **Stored pictures are kept for good:** nothing deletes them but the room's removal.

## The console's picture viewer

- **A message's picture is served by its message** (`docs/boundary-api.md`, 「A message's files and picture」),
  and only from inside the room's own folder of the picture store, its stored path followed through its links
  first. A message of several pictures serves each by its `place` among them, from 0, the first where none is
  named.
- **The viewer walks a room's pictures across the whole room** (`docs/api.md`, 「Messages」): the messages a person
  said that stored a picture, in the order the room's line stands them, asked for by a picture the reader holds,
  with how many stand before the stretch and how many the room holds, so the viewer can say where it stands among
  them. Each message of the walk says how many pictures it holds, and the counts count every picture of a message
  of several.
- **A sticker is left out of that walk:** a message of kind `sticker` (「Pictures received」) is drawn as a sticker
  and never opened in the viewer, so the room's pictures, their pages and their count hold none, and stepping from
  one photo lands on the next photo.

## Profile pictures

- **Every room and every person the archive knows wears, in the console, the picture its chat service shows for
  it**: a room's, a person's and the owner's own account's, from whichever chat service carries it.
- **The receiver is the console's one source of them.** Every chat service's pictures reach the console through
  the receiver's picture routes alone; a chat service's own picture routes are the receiver's to read and never
  the console's, so a chat service never decides how the console learns a picture, and one more chat service
  adds no path to the console. A profile picture is the first of the elements every chat service has in common,
  keyed by its kind and its subject; a further common element takes the same shape.
- **The receiver takes each chat service's pictures from that service,** through bmo-chat's avatar routes
  (`GET /avatars`, `GET /rooms/{roomId}/avatar`, `GET /people/{personId}/avatar`), on every road the
  configuration lists. This pull is the one road a picture takes. bmo-chat's contract already has every provider
  keep its own pictures, serve them on those routes and tell the receiving side which subjects changed, so the
  receiver reads them on that word and no provider carries a picture to the receiver by a road of its own or is
  changed for it. A picture is taken three ways:
  - **on word that pictures changed** (`POST /chat/avatar-changes`, its `roomIds` and `personIds`): each subject
    the word names is asked of the road that sent it before the word is answered. A picture the road serves is
    kept, one it answers `not-found` for is let go, and a road that does not answer leaves the kept one standing;
  - **as the service starts**, each road's list is walked whole, and every picture on it taken later than the one
    kept is asked for, so a word missed while the receiver was down is caught up;
  - **then every room and person whose words came on a road and that holds no picture from a chat service** is
    asked of that road by its subject, so a picture a road serves but leaves off its own list still reaches the
    console.
- **A picture is kept under the number the road gave its subject,** the number the room's and the person's lines
  are kept under, the owner's own account being the person his words on that road stand under. It is laid on white
  and filed as a JPEG under the data root as `avatars/room/<roomId>.jpg` or `avatars/person/<personId>.jpg`; one
  that cannot be read as a picture is said in the log and not kept. Taking a picture never stops a room's words.
- **The console asks one number for one person:** a message's face by the number its sender is archived under,
  and a member sheet's row by the number the members route answers. Both are the number the road gives the person
  now, so a picture is found under it from either surface. A sender kept under a number the road gave before is
  matched to the room's member of the same nickname as the service starts (`docs/messages.md`, 「A sender matched
  to the room's members」), so the message moves to the person's number and a kept picture never moves for it; a
  sender left unmatched keeps the first letter of its name.
- **The `avatars` table** keeps each subject's stored path and when its picture was taken: the `takenAt` the
  road's list gave, else the moment the receiver fetched it. Every room and person the archive numbers has its
  row there once a road serves its picture, the supervisors added on the console and their rooms among them.
- **The receiver serves the kept pictures** on the shape every chat service's protocol gives them, with one field of
  its own, `set`: `GET /avatars` is a page of the pictures kept, each `kind`, `id`, `takenAt` and `set`, oldest taken
  first; `GET /rooms/{roomId}/avatar` and `GET /people/{personId}/avatar` are the picture's bytes, typed by
  `Content-Type`, 404 `not-found` where none is kept or its file is gone. Only a file inside the data root's
  `avatars/` folder goes out. The console reads these routes for every picture it shows, and carries `takenAt` in
  the address, so a browser reuses the picture it holds until the picture itself changes. Every picture taken, let
  go, set or unset tells the console with `avatars.changed`. Wherever there is no picture, a name's first letter
  stands in for one.
- **A picture is set from the console too,** on one route shape for three kinds of subject:
  `PUT /avatars/{kind}/{subject}`, the body a form with one `picture`, where `kind` is `room` (a room's number),
  `person` (a person's number, the owner's own among them) or `agent` (an agent's registration name). The picture
  is laid on white, filed as a JPEG under the data root's `avatars/set/` and kept in `avatar_sets`, beside the
  picture a chat service hands over, never in its place.
- **An agent's picture is kept under its name,** in `agent_avatar_sets`, its file under `avatars/set/agent/`
  named by the name's bytes in hexadecimal, whether or not the agent stands under any number yet, so a new agent
  wears its picture from its first line. It is worn at once under every number the agent stands under in the
  rooms (each a road or the record gave it, and each its own words are archived under), and later under each
  number the agent takes: the moment the receiver first files the agent's words under a number (a send it
  archives, a line under the room's own number, a speaker set on a kept message) or gives the agent a number in a
  room added for it. Each number then holds a `person` row in `avatar_sets` naming the agent's file, set at that
  moment, so the console is told with `avatars.changed` and the picture stands over one a chat service handed over
  before. A number whose own picture was set from the console after the agent's keeps its own. A number a person
  speaks under never wears it: the deployment's owner's, an account's record identity, a sender the web unit links
  or one it cannot be asked about now, and one the record holds a person's line under (in the room the agent's
  words were filed in, where they were filed in one). So in a room read through a person's own account, where
  the agent's answers stand under that person's number, the person keeps their face. Setting the agent's picture
  sets it anew under every number that wears it or that the agent stands under, a person's number left out;
  letting it go lets the console-set picture go under each of those numbers, a person's number giving up the
  agent's file alone, and drops the agent's row and file. Letting a person's picture go never removes the file an
  agent's picture holds.
- **The newer one stands:** a room's and a person's picture is the newer of the one its chat service handed over
  and the one set from the console, on every route that serves one (`GET /rooms/{roomId}/avatar`,
  `GET /people/{personId}/avatar`) and in `GET /avatars`, which lists each subject once, `takenAt` the moment its
  standing picture was taken. Where the two were taken at the same moment the console-set one stands, so the bytes
  route and the list never name a different picture for one number. `set` on a listed row says which of the two
  stands there: true where the picture is one set from the console, false where a chat service handed it over. Only
  the receiver can answer that, since it alone holds both the picture a chat service gave and the one set here.
  `DELETE /avatars/{kind}/{subject}` lets the console-set picture go, so the chat service's stands where one is
  kept and the row's `set` goes back to false.
- **Who may set one** is the account the call names, as `account` or the console relay's `Owner-Key`, the
  signed-in login's user id, judged as a room is governed (`docs/receiver.md`, 「Who governs a room」), by whether
  the relation store gives it `admin` on the subject's object: a room's picture by whoever governs
  `receiver/room:<chat>`, in no other account's private room; a supervisor's by whoever holds `editor` on
  `agency/supervisor:<name>`, another agent's on `agency/agent:<name>`, which its owner holds, as do its editors
  and whoever governs it; a person's by whoever holds `editor` on `receiver/person:<account>`, the account the web
  unit links the person's sender to, which that account holds on itself, as does whoever governs it, and a person
  linked to no account by nobody. Anyone else is refused 403 `picture-forbidden`. A call naming no account is the deployment's own platform grant and is judged by no
  standing.

## Whether an agent looks

- **Looking is a switch of its own, off by default, and it belongs to the room.** Opening a picture costs a full
  read of the file in the session, and the pictures are not spread evenly: one room may carry a hundred in a week
  where the next carries a handful.
- **A room says its own word and keeps it whatever the rest do;** a room that has said nothing follows the
  default.
- **Where it is switched:** the owner switches a room from inside it (`photos:on`, `photos:off` or the words of
  the policy, the way the operating notices are switched) and from the shell for any room:
  `bmo room photos look on|off --chat <id>`, `look default --chat <id>` to take a room's word off again,
  `look on|off` with no room for the default, and `status` for what every room is doing and why.
- **Where it is kept:** a room's word is a row in the receiver's `photo_chats` table and the default is the
  `photos_look` setting; every run reads them as it builds its prompt.
- **While it is off,** a message with a picture reaches the session carrying only the one-line note that the image
  is not looked at in this room, with no path, and an older picture is never fetched either.
- **While it is on,** the message's line in the prompt carries a note naming the absolute path of the image file,
  `image: <path>`. A reply names the message it answers by number alone (`[reply:<id>]`); its picture is read from
  that message and is never fetched for the line.
- **A failed download is logged,** the message is still archived and answered without the image, and the receiver
  keeps running.
