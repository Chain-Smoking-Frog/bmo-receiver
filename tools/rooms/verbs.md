# Rooms and messages

Seven entries work the rooms and their messages the way a person does in the console, each through one grammar of
steps: `list`, `show`, `add`, `set` and `remove`. Every call acts as your account: the account you are registered
to. You never name the account; the receiver says
whose it is. What that account may not do in the console, you may not do here.

Every entry takes one object:

- `step` (required): `list`, `show`, `add`, `set` or `remove`.
- `room`: the room, by its number, for `room_member`, `room_answerer` and `message`.
- `key`: the row: a room's number, an account's key, a supervisor's name, a message's number, a switch's kind, or
  a picture's `<kind>/<subject>`.
- `set`: the fields changed, each to its value. A field you do not name stays as it is.
- `add`, `remove`: list members added or taken off, each list field to one member or a list.
- `filter`: what a list is narrowed by.
- `dryRun`: for a room removed, `false` removes it; otherwise the removal only previews.

## bmo/room

- `list`: the rooms you read.
- `show` with `key`: the room, its archive, and for a platform administrator its chat services.
- `set` with `key` and `set`: `title`, `archived` (true locks the room), `pinned` (the platform administrator's alone).
- `remove` with `key`: the platform administrator's alone. Call it first as it is, read the preview, then again with
  `dryRun: false`.

    bmo use bmo/room --json '{"step": "set", "key": <room>, "set": {"title": "<title>"}}'

To open a room, use `bmo/room_open`; to add a chat-service room, `bmo/room_add`.

## bmo/room_member

- `list` with `room`: the room's members by account.
- `show` with `room` and `key`: one member's rights.
- `add` with `room` and `key`, one account or a list: let in, where the web unit's entry check allows it,
  and only in a room on the record alone.
- `remove` with `room` and `key`: a member taken out, or your own account leaving.
- `set` with `room`, `key` and `add` or `remove` naming `rights`: `let-in` or `take-out`, granted or taken back.

    bmo use bmo/room_member --json '{"step": "add", "room": <room>, "key": [<account>, <account>]}'
    bmo use bmo/room_member --json '{"step": "set", "room": <room>, "key": <account>, "add": {"rights": "let-in"}}'

## bmo/room_answerer

- `list` with `room`: every supervisor standing in the room, and whether it answers there.
- `set` with `room`, `key` (the supervisor) and `set: {"on": false}` or `true`: the platform administrator's alone.

## bmo/avatar

- `set` with `key` (`room/<room>`, `person/<number>` or `agent/<name>`) and `set: {"path": "<picture file>"}`, a
  picture standing in the folders that are your account's own.
- `remove` with `key`.

## bmo/notice_switch

The switches of your owner account's own private room. `list`; `set` with `key` (`restart` or `rest`) and `set: {"on": true}` or `false`.

## bmo/default_answerer

`show`; `set` with `set: {"supervisor": "<name>"}`, the platform administrator's alone.

## bmo/message

- `list` with `room`, and `filter` holding any of `before`, `after` (a message number), `limit`, `q` (words to
  search for) or `pinned: true` (the pinned ones alone).
- `show` with `room` and `key`.
- `remove` with `room` and `key`: your own message, or any in a room your account governs.

    bmo use bmo/message --json '{"step": "list", "room": <room>, "filter": {"q": "<words>", "limit": 20}}'

Words go to a room only as your round's message, or through `bmo/say` for another room. Editing a message,
forwarding one and marking one read are a person's own, in the console: those steps are refused.

## Refusals

An answer with `isError: true` is a refusal. Its text says why, then `Who may:` and `Next:`. Do what `Next:` says;
do not call the same step again unchanged. Where it names a person or a console screen, tell the owner who can do
it and where.

| Refusal | What to do |
|---|---|
| `the arguments of <entry> do not read: ...` | Fix the argument it names and call again. |
| `account <n> does not read room <room>` | Act in a room your account reads, or ask a member to let the account in. |
| `... is the platform administrator's alone ...` | Tell the owner; the administrator does it in the console. |
| `the web unit's entry check does not let ...` | Tell the owner who may let the person in, as the refusal names them. |
| `the receiver refused <route> (<status> <code>): ...` | Read `Who may:` and `Next:`; correct the room, key or field, or tell the owner. |
| `... no-agent ...` | The call stands in no agent's round; say so, do not retry. |
| `... units-supervisor ...` | You are filed under an organisation unit and no account, so these steps are not yours. Tell the owner a head of the unit acts in the console. |
| `... no-owner-account ...` | Your registration names no owner account, so these steps are not yours. Tell the owner to have your owner account registered in the console. |
| `... this call stands in no agent's round ...` | Call it from your own round. |
| `the receiver did not answer ...` | The receiver is down. Say so; do not retry in a loop. |
