# Room switches

The per-room switches the owner throws from inside a chat (muting, the notices, pictures) and the
infrastructure room. Default access and owner-only work are `docs/unified-bmo.md` (「Default
access」). The words each command is matched by are data, in `policy/commands.toml`; each
command also has a plain form that is the same in every language, given below.

## A room's number

- **The receiver owns the room numbers below the platforms' own, and gives each allocator a range of its own,** so
  two never hand out one number: the record keeps -9000000000001 down to -9000999999999, and each chat service
  that numbers rooms of its own is given the next block of a thousand million, named here:

  | Allocator | Range, from the top down |
  |---|---|
  | the record | -9000000000001 to -9000999999999 |
  | the KakaoTalk provider | -9001000000000 to -9001999999999 |
  | the next chat service that numbers its own rooms | -9002000000000 to -9002999999999 |

- **A room number given is never given again,** to a room standing or one gone: an allocator numbers within its
  range, below every number of that range the store holds anywhere — a registration, a title, a message, a list
  of providers — and below the lowest it ever gave, which it keeps, the record's as `record_room_mark` in the
  settings, so a retired room's number stays retired. A range spent is refused rather than left.
- **A number already given keeps its room,** wherever in the band it stands: a room an allocator numbered before
  its range was named keeps that number, and the record numbers below it.

## The infrastructure room

- **The configuration may name one room as the infrastructure room,** the owner's board for the machines and
  services the deployment stands on.
- **What stands there is a report on work done to one of them,** put there by whoever did that work through a
  send; the receiver writes none of it by itself.
- **What may never stand there is the agent's own news.** A job's report and a job that died without reporting go
  to the owner instead of that room, a session's folding is not said in any room, the outage and restart
  notices are the owner's, and a usage limit's lines are said in no infrastructure room.
- **A person speaking in the room is another matter:** the agent answers there as it answers anywhere.


## Mute

- **Anyone's words wake the agent in a room it answers,** the owner's and every member's alike, on the grounds in
  `docs/wake.md` (「Who reaches the session」); a muted member's do not.
- **The owner silences a member inside a chat** with `member:mute` and lifts it with `member:unmute` (or the
  mute words of the policy), naming the target either by replying to one of that member's messages or by putting
  the member's numeric user id in the text.
- **Whoever governs the room mutes a member from the console** over HTTP (`docs/api.md`, 「Rooms」): whoever holds
  `admin` on the room in the relation store (`docs/receiver.md`, 「Who governs a room」). An account the console let in is muted by its record identity, a person a chat service lists
  by the number the room's lines carry them under.
- **The owner is muted nowhere.** The chat command naming him changes nothing, and the HTTP write naming his
  account or his number is refused.
- **A muted member's messages are still archived** but never wake an agent or join a conversation, so they cost
  nothing.
- **The mute is stored per chat and per sender in the receiver's database,** the number a member's words go
  under, whichever way it was written.

## Operating notices and pictures

- **A notice and a picture go only where the room's providers say:** kept in the room's record and carried to the
  messengers its list names, never out on one the list does not name (`docs/receiver.md`, 「A room's chat
  providers」).
- **The owner switches the room's restart notice** on and off with `notice:restart:on|off`, and whether the
  agent opens the pictures the room stores with `photos:on|off` (or the words of the policy for each).
- **The owner switches the room's usage limit notices** with `notice:rest:on|off` (or the rest words of the
  policy): the line an agent says there when a usage limit kept it from answering a person, and its lifting's
  (`docs/voiced-notices.md`, 「Rest and a run's fall」). A room with no row for it is on.
