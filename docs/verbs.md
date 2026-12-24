# The room and message verbs

The rooms, their members and their messages are reached by an agent the way a person reaches them in the
console. Each is a noun, worked through one grammar on two roads: an entry of the hosted tool `rooms`, and a `bmo`
command on the operations machine. Both roads call the receiver's own routes as the account the call acts as, so
every refusal a route makes for the console stands for them unchanged, and what the console judges before it calls
the receiver, the verb judges the same way before it calls.

## One grammar for every noun

- **A noun is worked through five steps of one shape:** `list` the rows, `show` one, `add` one, `set` the fields of
  one, `remove` one. A step a noun does not take is refused with the steps it takes and the step that does the
  work instead.
- **A change names only what it changes.** `set` names fields and their values; `add` and `remove` name one member
  of a list field, or several as a list. A `set` naming nothing, or a field the noun does not take, is refused
  before anything is asked. A `set` naming several fields makes one call for each, in the order the noun lists
  them; where one is refused, the calls before it stand and the refusal names the route it was.
- **A step answers the route's answer as it came,** and a step of several calls answers each call's answer under
  the field it changed.
- **A refusal carries who may act and the next step:** the route's status, code and sentence where the receiver
  refused, else why the verb refused, then who may do the step and the step that does the work, a console screen,
  another tool, or asking a person.

## The nouns

| Noun (tool, command) | Room, key | Steps |
|---|---|---|
| room (`bmo/room`, `bmo room list/show/set/remove`) | key: the room | `list`, the rooms the account reads; `show`, the room, its archive and, for a platform administrator, its chat services; `set` `title`, `archived` and `pinned`; `remove`, a preview unless `dryRun` is false (`--confirm` on the command). `add` is refused: an agent room is opened with `bmo/room_open`, a chat-service room added with `bmo/room_add` |
| room member (`bmo/room_member`, `bmo room member`) | room; key: an account | `list`, the room's members by account; `show`, one member's rights over the room's people; `add`, one account or a list of them; `remove`, a member taken out, or the account itself leaving; `set` the list `rights`, each member `let-in` or `take-out` |
| room answerer (`bmo/room_answerer`, `bmo room answerer`) | room; key: a supervisor | `list`, every supervisor standing in the room and whether it answers there; `set` `on` |
| picture (`bmo/avatar`, `bmo avatar`) | key: `room/<room>`, `person/<number>` or `agent/<name>` | `set` `path`, a picture file the caller's own ground holds (`docs/room-files.md`, 「Tools that take a path」); `remove` |
| notice switch (`bmo/notice_switch`, `bmo notice-switch`) | key: `restart` or `rest` | `list`; `set` `on` |
| default answerer (`bmo/default_answerer`, `bmo default-answerer`) | | `show` |
| message (`bmo/message`, `bmo message`) | room; key: a message | `list`, narrowed by `before`, `after`, `limit`, the words `q`, or `pinned` for the pinned ones alone, newest pin first; `show`; `remove`. `add` and `set` are refused (「What no step takes」) |

A room's supervisors are named one at a time by `bmo/room_supervisor_add` and `bmo/room_supervisor_remove`
(`docs/chat-mcp.md`, 「The rooms tool」), and its mode by `bmo room registration`; no step of these nouns writes
either.

## Who may act

- **A call acts as one account, never as the deployment.** The receiver answers whose account an agent's verbs
  act as (`GET /acting-account`, `docs/api.md`, 「Supervisors」): the account the agency registers as that
  supervisor's owner, or the named agent's where it is no supervisor, and never another's. An agent the agency
  registers with no owner account is refused rather than handed another account to act as: one filed under an
  organisation unit is its unit's, which no account stands for, so its calls are refused `units-supervisor`, and
  one with neither a unit nor an owner account is refused `no-owner-account`. A call naming no agent acts as no
  account and is refused `no-agent`. The tool and the command act only inside an agent's round.
  Whether the account is a platform administrator is the relation store's answer, never a header the call sets.
- **A supervisor of one room acts in that room alone:** the same answer names its `room`, and a step reads and
  changes no other, whatever its owner account reads.
- **The same answer says how far the caller reaches on this machine:** `folders`, the folders that are that
  account's own ground, which is what every step of a noun taking a path opens its path against
  (`docs/room-files.md`, 「Tools that take a path」). A platform administrator's account is answered none and
  reaches every path. A step is judged by the account the route answers and never by
  a folder the call names.
- **A verb of a person's own data acts only where the round is his own.** The same answer carries `personalRound`: whether the round it is on now, one the receiver is carrying for it or a line typed
  straight into its program, answers that account's own words and nobody else's; a call that names its room is judged by that room's rounds alone (`docs/api.md`, 「Supervisors」).
- **Every step names that account to the route that reads who acts:** `by`, `account` and `Owner-Key` as the
  console names the signed-in person, so the receiver's own judgements stand: the private room guard, who governs a
  room for its lock, its removal, a member's rights, a picture and a message's delete.
- **What the console judges before it calls, the step judges the same way:**
  - a room is read and changed only where the account reads it, by the rule the console holds for every account
    alike (web's `docs/web.md`, 「Access」): a room it is a member of, its own private room, a room one of its
    linked messenger identities has spoken in and the one-to-one each such identity is, another account's private
    room and a sealed room never among them, and for a platform administrator the platform's own rooms, those no
    account and no unit leads that are no one's private room. Which senders are linked to the account is the web unit's
    (`GET /users/{account}/senders`); the receiver keeps no such link and reads them from it as it answers
    `GET /accounts/{account}/linked-rooms`, which the step asks beside the memberships of
    `GET /accounts/{account}/rooms`;
  - a member is let in or taken out only once the web unit's entry check lets the account do it
    (`GET /rooms/{roomId}/accounts/{account}/entry`), and only into a room on the record alone, whose members are
    the console's; leaving is the account's own and asks no check;
  - a room's pinned place, its removal, a supervisor turned on or off in it and the default answerer are a
    platform administrator's alone, as the console leaves them; a room's chat services are shown to platform
    administrators alone;
  - the notice switches are the acting account's own, those of its private room, named by `Owner-Key`.

## What no step takes

Each is refused with where it is done:

- **New words and a forward.** Words reach a room only as the agent's own sends (`docs/messages.md`, 「What an agent
  can send back」), handed with `bmo/say`; a forward files a person's words, which the receiver takes from the
  console and never under its own token (`docs/api.md`, 「The wire」), so a person forwards from the console.
- **An edit.** A message's words are changed by the person who said them, from the console, for the same reason.
- **A read mark.** What a person has read is their own, kept by the console for each person; the person opens the
  room in the console.
- **An organisation unit let in whole.** The console judges which units a person may reach, so a unit is let in
  there, or its people named one by one.
- **Reading a picture.** A picture is read in the console.

## The two roads

- **The hosted tool** is `rooms` (`docs/chat-mcp.md`, 「The rooms tool」), one entry for each noun under the
  namespace `bmo`, each taking one object: `step`, `room?`, `key?` (one value, or a list of accounts for a member
  added), `set?`, `add?`, `remove?`, `filter?` and `dryRun?`. Its schema is `tools/rooms/verb.json` and its manual
  `tools/rooms/verbs.md`. It answers the step's answer as JSON text, and a refusal as an error carrying the
  sentence above. The account is the round's agent's, and a call standing in no agent's round is refused.
- **The command** is `bmo-receiver`, whose nouns `room list`, `room show`, `room set`, `room remove`,
  `room member`, `room answerer`, `avatar`, `notice-switch`, `default-answerer` and `message` stand beside its
  sends (`docs/boundary-api.md`, 「The unit command」). The step is the noun's last word or the first word after
  it, then the room where the noun lives in a room, then the key, several accounts as several words; `--set`,
  `--add`, `--remove` and `--filter` each take one `field=value`, the value read as JSON where it reads as JSON
  and as text otherwise, and a list field named twice holds both members. `bmo room member add -9001 9 10` lets
  accounts 9 and 10 into room -9001. It prints the answer as JSON, and a refusal on its error stream, ending 1.
