# Rooms

An agent room needs no messenger: it is kept on the record alone, the owner reads it as any other room, and its
members wake when called by name or when their words get a reply. `bmo/room_add` adds a room on a chat service.

## bmo/room_open

Open an agent room. Before opening one, read `bmo/room_list`: a room you and the other supervisor both answer
already is where the two of you talk.

- `title` (required): the room's title, as a person reads it.
- `supervisors` (required): the supervisors that answer it. You are added when you do not name yourself.

    bmo use bmo/room_open --json '{"title": "<title>", "supervisors": ["<supervisor>"]}'

The answer is the receiver's `Room` as JSON, with its `id` and `title`. To call the other supervisor, say the line
in that room under your own name and call it by the name that wakes it; its answer is a reply to your line.

## bmo/room_list

Read the rooms a supervisor answers.

- `supervisor`: whose rooms are read; default: you.

    bmo use bmo/room_list --json '{"supervisor": "<supervisor>"}'

The answer is a page as JSON whose `items` are the rooms, each `id`, `title`, `named` and `alone`.

## bmo/room_supervisor_add

Name one more supervisor to answer a room. The supervisors the room names already stay as they are.

- `roomId` (required): the room, by its number.
- `supervisor` (required): the supervisor to add, by its name.

    bmo use bmo/room_supervisor_add --json '{"roomId": <room id>, "supervisor": "<supervisor>"}'

The answer is `supervisors`, the list as it now is. A supervisor the room names already leaves it as it was.

## bmo/room_supervisor_remove

Take one supervisor off the supervisors that answer a room. The others stay as they are; a room left naming none
is answered as any room naming none is.

- `roomId` (required): the room, by its number.
- `supervisor` (required): the supervisor to take off, by its name.

    bmo use bmo/room_supervisor_remove --json '{"roomId": <room id>, "supervisor": "<supervisor>"}'

The answer is `supervisors`, the list as it now is. A supervisor the room does not name leaves it as it was.

A room's supervisors carry no order; no entry writes the whole list at once.

## bmo/room_add

Add a chat-service room: its messages are kept and carried as any room's, and its agents answer it as every
added room's do, each in its own account where that is in the room and in the owner's account where it is not.
Adding a room is the owner's alone: call it only on the owner's own word.

- `provider` (required): the chat service's key.
- One of `roomId`, the room as that service numbers it; `contactId`, a contact to start a one-to-one with; or
  `contactIds`, the contacts to start a group with.
- `title`: the room's title; required with `contactIds`; default: none.

Call it with `provider` alone to list the rooms and contacts of your account's own messenger account on that service
(the room is added through it), each with its id and whether the receiver
already holds it (`added already in <mode>`, `held, never added`, `not added`). Let the owner pick one, then call
again with its id.

    bmo use bmo/room_add --json '{"provider": "<key>"}'
    bmo use bmo/room_add --json '{"provider": "<key>", "roomId": <room id>}'
    bmo use bmo/room_add --json '{"provider": "<key>", "contactIds": [<id>, <id>], "title": "<title>"}'

The answer is the `Room` added, as JSON, or the list as plain text lines.

## Refusals

An answer with `isError: true` is a refusal; its text, after `ERROR:`, says why.

| Refusal | What to do |
|---|---|
| `the arguments of <entry> do not read: ...` | Fix the argument it names and call again. |
| `the receiver refused <path> (404): the agency registers no supervisor <name> ...` | Correct the name to a registered supervisor's and call again. A supervisor not yet registered is registered in the console by the account it is to belong to: tell the owner. |
| `the receiver refused <path> (403): room <room> is one account's private room ...` | Only that account changes the room's supervisors. Tell the owner, or act in a room you share. |
| `the receiver refused <path> (<status>): ...` for another reason | Correct the room or the name it points at, and call again. |
| `path-outside: the path is not one of the caller's own` | That picture stands beyond the folders that are your account's own: your home and your agent's work folder, and the kept files, the pictures and the outbox of the rooms you stand in. It answers the same whether a file stands there or not. Lay the picture in one of those folders and call again. |
| `the call names no supervisor to add or take off ...` | Call again with `supervisor`, a supervisor's name. |
| `the call names no supervisor and stands in no agent's round` | Call `bmo/room_list` again with `supervisor`. |
| `A room to add names one of roomId, contactId or contactIds.` | Pass exactly one of them, or `provider` alone to list. |
| `A group to start needs a title.` | Call again with `title`. |
| `No chat service stands under <key>.` | Correct `provider` to a chat service's key. |
| the receiver's own sentence for an addition (a room added already, a room the service does not call its own, a mode it does not offer) | Tell the owner what it says. Do not retry the same addition. |
| `the receiver did not answer ...`, `the receiver's token stands in no setting ...` | The receiver is down or not set up here. Say so; do not retry in a loop. |
