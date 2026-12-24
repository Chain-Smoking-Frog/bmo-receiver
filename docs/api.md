# The receiver's fixed API

This document is the receiver's contract: every route it serves, in the one common wire format, grouped by the
resource each acts on. `docs/openapi.json` is the same contract in machine form, generated from the types in
`crates/receiver-client`, and the Rust crate and the TypeScript package beside it are written from that one
document. Where this document and another disagree, this one and the OpenAPI document stand.

The wire format, the API design and the rules between units are bmo-chat's (`docs/conventions.md`); this document
states only what is the receiver's.

## What the receiver is

The receiver owns the rooms and their messages, each room's rights and windows, the envelope a send goes out
in, and the waking of the agents a room's words, a quiet instruction or a job's end calls for. It reaches every chat
service through `bmo-chat-client`, hands rounds' sends to the agency's sessions, sends the envelope to the gate, and is read
by the brain, bmo-job and the console over this API.

It serves one API to every caller. No route, field, section or list here names a caller, and no caller has a shape
of its own.

## The wire

- **Keys** are camelCase. **Times** are integers of epoch milliseconds. **Rooms, messages, senders, instructions and
  every other id** are signed 64-bit integers.
- **A list is a page**, `{"items": [...], "more": boolean}`, walked by `before` or `after` (an id) and `limit`. A
  member has one shape wherever it is answered.
- **A failure is a non-2xx status** whose body is `{"code": ..., "error": ...}`. A refusal is answered by status
  too; no success carries a refusal flag.
- **Auth.** Every route needs `Authorization: Bearer <token>` and answers 401 without it. Two tokens are taken:
  the receiver's own, which every unit calling it and every shell of the machine holds, and the console's, the
  credential the configuration names under `[console]` for the console relay alone (`docs/boundary-api.md`,
  「Configuration」). Either reaches every route but the routes that file a person's words: `POST /rooms/{roomId}/words`,
  `POST /rooms/{roomId}/word-files`, an edit (`PATCH /rooms/{roomId}/messages/{messageId}`), a forward
  (`POST /rooms/{roomId}/messages/{messageId}/forwards`) and the three of 「The live talk」 that open a talk, let it go and take a part. Those take the console's token, or the key of a unit that
  holds `receiver/words:*`, and a call under the receiver's own is refused 403 `forbidden` before anything is read or written, so no shell holding the receiver's
  token speaks in a room as a person; a deployment naming no console token refuses them to every caller. The cache
  warmer's ping is one of the routes outside the bearer check, with the federation's: its URL carries the receiver's token as `token`, since
  the warmer sends no header. A unit calling under a key of its own sends it as the bearer, and the receiver asks the
  web unit whether the unit holds the relation the route needs (`docs/receiver.md`, 「Who may call the
  receiver」): 403 `forbidden` where it does not, 503 `not-ready` where the service does not answer.
- **Who a call acts for is the account it names,** as `by` or `account` in its query or body or as the console
  relay's `Owner-Key`, each written as the account's number; one of them holding anything else is refused 400
  `bad-request`. A call naming no account is the deployment's own platform grant (`docs/receiver.md`, 「Who governs
  a room」).
- **What that account may do is the relation store's answer** (`docs/receiver.md`, 「Who may do what」): `admin`
  on the object the call acts on, and `admin` on `platform:root` for a platform administrator's act; the call's own
  headers say nothing of either. A store that does not answer is 502 `upstream-failed`.
- **No sentence a person reads goes out of the receiver.** What a room is told is a code and its fields, which the
  agent speaking for the room puts in its own words. Error sentences are English and are for a machine's reader.

### Codes

| Status | `code` | When |
|---|---|---|
| 400 | `bad-request` | the body or the query is not the shape the route takes; the sentence names what is wrong |
| 401 | `unauthorized` | the token is missing or wrong |
| 403 | `forbidden` | the asker may not do this, as the account model says |
| 404 | `no-route` | no route answers this method and path |
| 404 | `not-found` | the room, message, instruction, run or agent named does not exist |
| 404 | `private-room-missing` | the person a call concerns keeps no private room; nothing is sent to another room in its place |
| 409 | `conflict` | the request contradicts what stands; the answer carries the refusal's own code |
| 413 | `too-large` | a file is past the largest file a chat provider of the room declares it takes |
| 429 | `limit` | a talk's provider limit is reached |
| 502 | `upstream-failed` | a call the route needed on another unit failed; the sentence names it |
| 503 | `not-ready` | the service is up but a part it needs does not stand yet |
| 503 | `outage` | a talk's provider is out |
| 503 | `stopping` | the service was told to stop while the request waited on work that could not end first |
| 500 | `failed` | the service failed while answering |

A route's own refusals, the facts the receiver hands a room's agent and the fixed lines a room hears are the codes
of `docs/codes.md`, each with its status and its fields.

## The clients

`docs/openapi.json` is one document, and both clients are written from it.

- **The Rust crate** `receiver-client`, in this workspace, holds every body and member as a type and one call for
  each route.
- **The TypeScript package** `@bmo/receiver-client`, in `crates/receiver-client/ts`, holds the same types and one
  call for each route. `receiverClient({ baseUrl, token })` makes a client; a call answers the route's type, and
  a refusal throws `ReceiverError` carrying its status and code. The generated types stand at
  `@bmo/receiver-client/schema`.

A downstream installs the package from a tarball: `bun pm pack` in `crates/receiver-client/ts` writes it, and
the downstream keeps it under `vendor/` named by the commit it was packed from,
`bmo-receiver-client-<commit>.tgz`, depending on it as
`"@bmo/receiver-client": "file:vendor/bmo-receiver-client-<commit>.tgz"`. The package's version field is a
placeholder that never moves; the package is never taken from a registry, and no downstream pins it.

## Health

| Route | Answers |
|---|---|
| `GET /health` | `ready`, `reason` (null when ready) and `version` |

## Private rooms

| Route | Answers |
|---|---|
| `GET /owner` | `sender`, the owner as a sender, the number every road knows him by, which a line of words names him by (`[user:<sender>]`), and `senders`, every sender of his: that number first, then the others the web unit links to his account, that number alone where the web unit cannot be read |
| `GET /accounts/{account}/private-room` | `account` and `room`, the account's private room; `private-room-missing` (404) where none is found, `upstream-failed` (502) where the web unit or a chat service could not be read |
| `GET /senders/{sender}/private-room` | `account`, the account the web unit links the sender to, and `room`, its private room; `private-room-missing` (404) where no account is linked or no room is found |

- **Every person's private room is found one way:** the room the receiver keeps as the account's
  (`private_rooms`) where the relation store says the account owns it, else a one-to-one a chat service answers for
  one of the account's senders and that is private to the account, kept from then on. No room is configured or
  marked as anyone's in particular.
- **Of several rooms kept as one account's, the one a notice can reach is its private room:** a room no chat
  service holding it speaks in with an account of its own, only in a person's account or only read, is passed
  over; among the rest a room of the person's own comes before a BMO's own room, and the lower number first. Where
  every one is such a room, the first of them stands.
- **A notice goes to the private room of the person it concerns;** where that person keeps none it goes nowhere
  and the journal says so, and a call that asks for it is refused `private-room-missing`. Whose account an agent's
  verbs act as is `GET /acting-account` (「Supervisors」).

## Rooms

| Route | Body or query | Answers |
|---|---|---|
| `GET /rooms` | | a page of `Room`, the pinned ones first |
| `POST /rooms` | `provider`, a chat service's key; and one of `roomId`, the room as that service numbers it, `contactId`, a contact to start a one-to-one with, or `contactIds`, the contacts to start a group with; `title`, optional, and required with `contactIds` as the group's title; `accountId`, optional, the person's account the room is added through: the room of their messenger account `roomId` names, or the conversation started in it with `contactId` or `contactIds` (`docs/receiver.md`, 「Adding a room」); with a `provider`, the relay's `Owner-Key` names the account adding it, which owns it, and an addition naming none is refused 400 `bad-request`. The adding account becomes a member of a shared room, and a room already added is added again by an account that is no member where it owns the room or the room is in its own messenger account's rooms; one that is a member is refused 409 `room-added`. With no `provider`, `title` and `supervisors`, the agents that answer it, make an agent room on the record alone, with no chat service behind it, `openedBy`, optional, the account that opens it and is its first member, `ownPrograms`, optional, the agents of `supervisors` that keep a program of their own there from its start (another name, or `ownPrograms` with a `provider`, is refused 400 `bad-request`), and `listed`, optional, false to add it off the console's room list; a `listed` with a `provider` is refused 400 `bad-request` | 201, the `Room` added |
| `GET /rooms/{roomId}` | | one `Room` |
| `GET /rooms/{roomId}/registration` | `by` (a platform administrator, in a room they govern) | the room's registration: `added`, `providers` and `chosen`, `answerers`, `readOnly`, and `readOnlyBy`, the chat services reading it in the owner's account alone |
| `GET /rooms/{roomId}/own-room` | | `supervisor`: the supervisor whose default one-to-one room this is, null for any other room and for a room whose supervisor the agency no longer lists; asks the agency, which the room reads do not, and a 502 `upstream-failed` where it does not answer (`docs/receiver.md`, 「Removing a room's registration」) |
| `DELETE /rooms/{roomId}/messages` | `by` (an account that governs the room) | `messages` and `files`, how many went; 409 `round-running` while a round stands in the room (`docs/receiver.md`, 「Clearing a room's record」) |
| `GET /rooms/{roomId}/leaders` | | `room`, `leaders`, the accounts that own a supervisor answering the room, and `units`, the organisation units one is filed under, each once, in order; the supervisors are those governing reads (`docs/receiver.md`, 「Who governs a room」): the ones the room names and the ones present through their chat account, less the ones the room turned off; standing through a chat account is read off the last listing of the room's members, which no reading of this route waits on, and off nothing else: the people a room's own record names there stand it in no leader (`docs/receiver.md`, 「A listing is read beside the call」) |
| `GET /rooms/{roomId}/archive` | | `room`, `archivedAt` and `archivedBy`, both null for a room that is not archived |
| `PUT /rooms/{roomId}/archive` | `by` (an account that governs the room, by the relation store's rules); `archived` | the archive as it now stands; `not-room-leader` (403) for anyone else, `not-found` (404) for a room the receiver does not hold |
| `GET /rooms/{roomId}/title` | | `title`, or null |
| `PUT /rooms/{roomId}/title` | `title`, the name the room is to stand under | the `title` it now stands under; `bad-request` (400) for an empty one, `not-found` (404) for a room the receiver does not hold, `titled-by-service` (409) for a room a chat service carries, whose title is its service's |
| `GET /rooms/{roomId}/answerers` | | `default`, `voice`, and a page of `Answerer`, every supervisor standing in the room, named or by its account there, the ones turned off among them: `agentName`, `defaultAnswerer` (whether it is the supervisor the receiver's default answerer setting names), `named` (the room names it), `byAccount` (one of its accounts is a member of the room, read off the last listing of its members), `on` (it answers there) and `voice` (`own-account` where its words go out through its own account in the room or in the service's own voice, the account the service answers the room by being one it holds, `owner-account` where they go in the account of the person who owns it, `none` where it has neither and so speaks and is woken nowhere there, with `voiceless` saying why: `no-owner-account` where its registration names no owner account, `avatar-off` where its words would go in a person's own account and the room's avatar switch is off, `unregistered` where the agency registers no such agent and `agency-unread` where the agency's list could not be read, `record` in a room on the record alone, where no chat account carries them and they stand under the agent's own number) and `ownProgram` (whether it keeps a program of its own there: its own choice, else the room's); and `ownerVoice`, whether an agent with no account of its own in the room can answer it in the owner's account: null where it can, else why not, `code` and the chat service's `provider`, `label` and `reason` (below) |
| `PUT /rooms/{roomId}/supervisors/{supervisorName}/answering` | `on` | `agentName`, `on`; `unknown-supervisor` (404) for a name the agency does not register |
| `POST /rooms/{roomId}/supervisors` | `supervisor`, one supervisor's name, named beside those the room names already | `supervisors`, the list as it now stands, and `runningWork` (below); `unknown-supervisor` (404) for a name the agency does not register |
| `DELETE /rooms/{roomId}/supervisors/{supervisorName}` | | `supervisors`, the list as it now stands, the others the room names left as they were, and `runningWork` (below) |
| `PUT /rooms/{roomId}/supervisors` | `supervisors`, the whole list, each a supervisor's name | `supervisors`, the list as it now stands, and `runningWork` (below); `unknown-supervisor` (404) for a name the agency does not register |
| `GET /answerers` | `room` (optional) | a page of `{room, agents}`: every room's agents answering it, or one room's |
| `GET /rooms/{roomId}/roads` | | `privateTo`, the sender the room is private to (null for a room of several or one whose person is not known), and `oneToOne` |
| `GET /rooms/{roomId}/own-number` | `agentName` | `number` (or null), the sender an agent's own words stand under: the number the room's road gave it, else the sender its newest own words in the room's record are archived under |
| `GET /rooms/{roomId}/spoke-between` | `person`, `from`, `to` (epoch milliseconds) | `spoke`, whether the person spoke in that span |
| `GET /rooms/{roomId}/people` | `ids`, comma-separated | a page of `Person`: those among `ids` who have stood as a sender in the room |
| `GET /rooms/{roomId}/owner-spoke` | `person`, `before`, `windowMs` | `owner` and `spoke`: whether the person is the owner, and whether the owner spoke in the span |
| `GET /rooms/{roomId}/situation` | | `text`, the room's situation note as it stands, and `updatedAt`, when it last changed in epoch milliseconds, both null where the room has none |
| `GET /rooms/{roomId}/window` | | `openForMs`, the default answerer's window left, and `closesAt` in epoch milliseconds, or null |
| `GET /providers` | | a page of `Provider` (`key`, `label`, `can`, `listsRooms`, `listsContacts`, `findsPeople`, `startsChats`, `startsGroups`, `fileBytes`, `registration`, the app registration a person's own account needs on it as it declares one, `url` and `fields`, or null, `nodeProbe`, how a person's node is asked whether it holds what the provider reads an account through there, or null, `signIn`, what a person's own account signs in with on it, `secret` and `fields`, or null, and `accountWays`, the ways a person's messenger account on it is read, empty where both are): every chat provider a room may be on |
| `GET /providers/{key}/rooms` | `after` (a room number), `limit`, `accountId` | a page of `AccountRoom` (`id`, `title`, `privateTo`, `held`, `added`, and `keep`, the room's own keeping choice or null where it follows its readers' and its service's), `more`, and `listedAt`, the moment in epoch milliseconds the provider last listed that page: the rooms the provider's account is in, or, where `accountId` names a person, the rooms of the messenger account they set on it, listed through it as their contacts are. What stands last listed answers at once and the page is read again beside the call. The page stands per the messenger account it was read through, and where the provider refuses the listing and means it, that refusal is answered rather than a page it listed under another standing |
| `GET /providers/{key}/keeping` | `account?` | `keep`, whether the service's rooms that stand on no list are kept, or, where `account` names a person, the rooms their messenger account reads there, their own choice else the service's (`docs/receiver.md`, 「Keeping a room never added」) |
| `PUT /providers/{key}/keeping` | `account?`; `keep` | `keep`, as it now stands: the service's choice, or the person's own where `account` names one |
| `PUT /rooms/{roomId}/keeping` | `keep`, true, false or null to follow its readers' and its service's | `keep`, the room's own choice as it now stands |
| `PUT /rooms/{roomId}/own-program` | `ownProgram`, true or false | `ownProgram`, as it now stands; `bad-request` (400) for a body without a boolean `ownProgram`, `private-room` (403) in another account's private room |
| `GET /rooms/{roomId}/program-room` | | `programRoom`, the room whose program the room is linked to, or null, and `shared`, whether its program serves several rooms: it is linked, or rooms are linked to it |
| `PUT /rooms/{roomId}/program-room` | `programRoom`, the room to link to; `brief`, what the linked room's rounds are told, or none; `by`, an account that governs the room. Under a unit's key holding `receiver/program-room:*`; where permissions are judged the receiver's token and the console relay's credential are refused | `programRoom` and `shared`, as they now stand; `bad-request` (400), `forbidden` (403), `private-room` (403), `not-room-leader` (403), `not-found` (404) for either room the receiver does not hold, `same-room`, `room-held`, `linked-room-archived`, `room-linked` and `program-room-linked` (409) |
| `DELETE /rooms/{roomId}/program-room` | `by`, an account that governs the room, or no account and `programRoom`, the room it is linked to | `programRoom` and `shared`, as they now stand; `bad-request` (400) for a call naming neither, `private-room` (403), `not-room-leader` (403), `not-found` (404), `program-room-differs` (409) |
| `GET /rooms/{roomId}/program-rooms` | | a page of the rooms linked to the room's program, each `id` and `title` |
| `GET /program-rooms` | `by`, the account that would link a room | a page of the rooms it may link, each `id` and `title`: on the console's room list, neither held, archived nor linked, open to the account and governed by it; `bad-request` (400) for no `by`, or an `Owner-Key` naming another account |
| `PUT /rooms/{roomId}/avatar-mode` | `by` (an account that governs the room, by the relation store's rules); `avatarMode`, true or false | `avatarMode`, as it now stands, turning it on also making the room listened to and naming a supervisor where none answers; `bad-request` (400) for a body without a boolean `avatarMode`, `not-room-leader` (403) for anyone else, `not-found` (404) for a room the receiver does not hold (`docs/receiver.md`, 「A room's avatar switch」) |
| `PUT /rooms/{roomId}/listed` | `listed`, true or false | `listed`, as it now stands; `bad-request` (400) for a body without a boolean `listed`, `private-room` (403) in another account's private room |
| `PUT /rooms/{roomId}/holder` | `holder`, the unit that holds the room; names no account | `holder`, as it now stands; `bad-request` (400) for a blank or missing `holder`, or a call that names an account |
| `PUT /rooms/{roomId}/brief` | `brief`, the room's brief, or null to take it away | `brief`, as it now stands, null where the room has none; `bad-request` (400) for a `brief` that is neither text nor null, `private-room` (403) in another account's private room |
| `GET /providers/{key}/contacts` | `after` (a contact number), `limit`, `accountId` (the account whose contacts are listed) | a page of `AccountContact` (`id`, `name`, `kind`, `roomId`, `held`, `added`), `more`, and `listedAt`, the moment the provider last listed that page: the contacts of the provider's account, or of the account `accountId` names, answered off the last listing the same way the rooms of it are, per the messenger account the page was read through and by the provider's own refusal in place of a page it listed before |
| `GET /providers/{key}/people` | `name` (the name searched for, not blank), `accountId` (the account the search is for) | a page of `AccountContact` (`id`, `name`, `kind`, `roomId`, `held`, `added`) with `more` false: the people the provider finds on its platform under the name beyond the contacts, asked now in that account through the messenger account its person set, waited on within the search's bound and kept nowhere; each is a contact `POST /rooms` starts a one-to-one with, and an empty page found nobody |
| `GET /rooms/{roomId}/providers` | | `providers`, the keys of the room's chat providers in order, `chosen`, whether the list was set, and `fileLimit`, the largest file the room takes |
| `PUT /rooms/{roomId}/providers` | `providers`, the whole list | `providers`, `chosen` and `fileLimit`, as the list now stands |
| `GET /rooms/{roomId}/members` | | `members`, the people in the room as its own chat service lists them, each `person` (the sender number the room's messages carry, or null where the service gave the person none), `name` and `statusMessage` (or null), and `listedAt`, the moment in epoch milliseconds the service listed them: what it last listed answers at once and the room is listed again beside the call, so a screen may say the list is being read again (`docs/receiver.md`, 「A listing is read beside the call」). A list nobody has asked for a long while is only old and answers; one whose asks have gone on bringing nothing across `listing_stale_seconds` answers neither until a new listing comes, and the route is 503 `not-ready`. Where the service refuses the listing and means it, as a road whose account no longer stands in the room does, its own refusal is answered (`members-unheld`) and nothing it listed before is, until the road lists it again; a refusal that says only that the road cannot answer right now is read as the road answering nothing, and what stands listed answers |
| `GET /rooms/{roomId}/audience` | `agent`, a supervisor's name | `room`, `agent` and `audience`: `internal` where everyone in the room stands in the company of the supervisor's owner, `external` otherwise (`docs/receiver.md`, 「Whether someone outside the company sits in a room」); `bad-request` (400) for a blank `agent`, `not-found` (404) for a room the receiver does not hold |
| `GET /rooms/{roomId}/accounts` | | `accounts`, the room's members by account, each `account`, `addedBy` and `addedAt` (both null for a private room's own account, which nobody let in) |
| `PUT /rooms/{roomId}/accounts/{account}` | `by`, the account letting it in | the member, `account`, `addedBy` and `addedAt`; the same member where it already is one |
| `POST /rooms/{roomId}/accounts` | `accounts`, the keys of the accounts to let in, at least one; `by`, the account letting them in | `accounts`, each account asked as a member as it now stands, and `letIn`, the keys of those this call let in |
| `POST /rooms/{roomId}/unit-accounts` | `unit`, an organisation unit's number in the web unit; `by`, the account letting its members in | `unit`, `unitName`, `accounts`, each of the unit's members as a member of the room as it now stands, and `letIn`, the keys of those this call let in |
| `DELETE /rooms/{roomId}/accounts/{account}` | `by`, the account taking it out, the member itself where it leaves | 204 |
| `GET /rooms/{roomId}/accounts/{account}/entry` | `by`, the account that would act; `act`, `let-in` or `take-out` | `room`, `account`, `by`, `act` and `allowed`, whether the web unit's entry check lets `by` let the account in or take it out; nothing written; `not-found` (404) for a room the receiver does not hold, `bad-request` (400) for a key that is none or another `act` |
| `GET /rooms/{roomId}/accounts/{account}/grants` | `by`, the account asking | `account`, its rights `letIn` and `takeOut` over the room's people (each false where none is granted), and `mayWrite`, whether `by` governs the room and so writes such rights; `not-found` (404) for a room the receiver does not hold, `bad-request` (400) for a key that is none |
| `PUT /rooms/{roomId}/accounts/{account}/grants` | `by`, the account granting; `right`, `let-in` or `take-out` | the member's rights as they now stand, `letIn` and `takeOut`; the same rights where it holds the right already; `not-room-leader` (403) where `by` governs the room no way named, `not-found` (404), `bad-request` (400) for no `right` or another one |
| `DELETE /rooms/{roomId}/accounts/{account}/grants` | `by`, the account taking back; `right`, `let-in` or `take-out` | 204; `not-room-leader` (403) where `by` governs the room no way named, `not-found` (404), `bad-request` (400) for no `right` or another one |
| `GET /rooms/{roomId}/accounts/{account}/mutes` | `by`, the account asking | `muted`, whether the account's words wake no agent in the room, `mutable`, false for the owner, whom no room mutes, and `mayWrite`, whether `by` governs the room and so writes mutes there; `not-found` (404) for a room the receiver does not hold, `bad-request` (400) for a key that is none |
| `PUT /rooms/{roomId}/accounts/{account}/mutes` | `by`, the account muting | `muted`, true; the same where the account is muted already; `owner-not-muted` (403) for the owner's account, `not-room-leader` (403) where `by` governs the room no way named, `not-found` (404), `bad-request` (400) |
| `DELETE /rooms/{roomId}/accounts/{account}/mutes` | `by`, the account lifting it | `muted`, false; the same where the account was not muted; refused as the `PUT` is |
| `GET /rooms/{roomId}/members/{person}/mutes` | `by`, the account asking | `muted`, `mutable` and `mayWrite`, as for an account, of the person the room's lines carry under that number; refused as for an account |
| `PUT /rooms/{roomId}/members/{person}/mutes` | `by`, the account muting | `muted`, true; refused as for an account, `owner-not-muted` (403) for the owner's number |
| `DELETE /rooms/{roomId}/members/{person}/mutes` | `by`, the account lifting it | `muted`, false; refused as the `PUT` is |
| `PUT /accounts/{account}/identity` | `name?`, the name the identity goes by from then | `account` and `sender`, the account's record identity, made where it does not stand; the account's own tuple written where the relation store does not hold it, `upstream-failed` (502) where the store does not answer |
| `GET /accounts/{account}/rooms` | | `rooms`, the numbers of the rooms the account is a member of in the console, its private rooms among them |
| `GET /accounts/{account}/linked-rooms` | | `rooms`, the numbers of the rooms the account's linked messenger identities reach: each room one of them has a message in, and each one's one-to-one the receiver holds, another account's private room and a sealed room left out; `senders`, those identities as the web unit links them; `upstream-failed` (502) where the web unit does not answer |
| `GET /accounts/{account}/voices` | | `voices`, the voices claimed in the account's live talks and the print under its own number (`docs/messages.md`, 「Claiming a voice」), each `key`, `name`, `seconds` of speech and `consentedAt`, one the voice engine keeps no print of left out; `upstream-failed` (502) where the engine does not answer |
| `DELETE /accounts/{account}/voices/{key}` | | 204: the link ended in each agent's brain, the print deleted and the record removed; `not-found` (404) for a key that is not the account's, `upstream-failed` (502) where the brain or the engine does not answer, which may be asked again |
| `GET /accounts/{account}/removal` | `Owner-Key` the relation store names a platform administrator | `counts`, what the account's removal would take now, by kind; nothing written |
| `DELETE /accounts/{account}` | `Owner-Key` the relation store names a platform administrator | `removed`, what the removal took, by kind |
| `GET /org-units/{unit}/removal` | `company`; `Owner-Key` the relation store names a platform administrator | `counts`, empty: the receiver keys nothing by an organisation unit |
| `DELETE /org-units/{unit}` | `company`; `Owner-Key` the relation store names a platform administrator | `removed`, empty |
| `GET /rooms/{roomId}/figures` | `zone`, an IANA time zone name, `UTC` where none | the room's figures: `room`, `messages`, `fromPeople`, `speakers`, `firstAt`, `lastAt`, `lastAnswerAt`, `top`, `byHour`, `agents` |
| `PUT /pinned-rooms` | `roomIds`, the whole order; `account?` | `roomIds`, the order as it now stands |
| `POST /pinned-rooms` | `room`, one room stood last; `account?` | `roomIds` |
| `DELETE /pinned-rooms/{roomId}` | `account?` | `roomIds` |
| `PUT /room-holders/{holderName}` | `address`, `holdings` (each `name` and `effect`: `kept` or `warns`) | 204 |
| `DELETE /rooms/{roomId}` | `by` (a platform administrator, in a room they govern; needed without `holder`), `holder` (the unit that holds the room, removing it as itself; names no account), `dryRun` | what the removal would do, or what it took |

- **A change of a room's supervisors cuts no round running in it.** A round of a supervisor the room named before
  the change, or names after it, finishes as it started, and the list holds from the room's next round. So the
  answer of `POST`, `DELETE` and `PUT` on a room's supervisors carries `runningWork`, `run-to-end`, where such a
  round is running in the room, and none where none is; `runningWork` is one of `run-to-end`, `graceful-resume`
  and `stop`, the three branches a change may take for running work.
- **A `Room`** is `id`, `title` (or null), `messageCount`, `lastMessageAt` (or null), `pinned`, `senders`, the
  people that have stood as a sender, `supervisors`, the names of the supervisors the room names to answer it, in
  name order, empty where it names none, `privateOf`, `personAndSupervisor`, `registered`, `listened`, whether the receiver
  listens to the room: it stands on the console's room list, being an added room, a room
  naming supervisors, a pinned room, or a room on the listen list (`allowed_chats`, `docs/store.md`), one the owner
  allowed with his allow command and has not denied since, and the owner has not denied it (`denied_chats`). Every room's messages are kept whether it is
  listened to or not; a room that is not wakes no agent and starts no session (`docs/wake.md`, 「Who reaches the
  session」), and a chat service asking about it is answered that it is not listened to; `workRoom`, where the news,
  questions and answers of work filed from it are told, the room itself, or null once its registration is gone, and `added`, whether it was added from a chat service
  (`docs/receiver.md`, 「Adding a room」). Every room is answered by the one rule, added or not: each agent in its
  own account where that is in the room, and in its owner's account where it is not (`docs/receiver.md`, 「A room's
  chat providers」). It also carries `ownProgram`, whether the room keeps a program of its own, `listed`, whether it
  stands on the console's room list, `avatarMode`, whether an agent's words may go out in a person's own messenger
  account there (`docs/receiver.md`, 「A room's avatar switch」), `federated`, whether it is shared with other
  servers (`docs/federation.md`), `brief`, the room's brief or null (below), `pair`
  (below), and `holder`, the unit that holds the room, or null (below).
- **`pair`** is the two sender numbers a room's last kept member list holds, in the order its chat service listed
  them, where it holds exactly two people and each has a number; null for a room of any other count, one whose
  members were never kept or no longer stand (`docs/receiver.md`, 「A listing is read beside the call」), and one on
  no chat service. It is read off the store alone and asks the chat service nothing, however many rooms a list
  names. It says who a one-to-one is between, which `GET /rooms/{roomId}/roads` does not: that route marks only a
  room with an agent's account. The reader who is one of the two is told the other by the sender numbers they
  hold.
- **`privateOf`** is the key of the account whose private room the room is, or null for every other room: a BMO's
  own room on the record is its supervisor's owner account's, and a one-to-one or the room `owner-room` stood up
  the account's the web unit links to its person's sender, the two private rooms `docs/receiver.md`, 「Console rooms and accounts」, states, where it also states who reads
  one and how the record keeps it. **`sealed`** is true for a private room whose account is not known yet, a
  one-to-one before the web unit links an account to its person's sender, and false for every other room; its
  `privateOf` is null. A room is written in for account A only where it is not `sealed` and its `privateOf` is null
  or A. The receiver answers both from the room's record, confirmed by the relation store (the account must hold `owner`
  on the room; a store that does not answer finds none), never from a room's members or providers, so a group room
  every other member has left reads null and not sealed. No read asks the agency for them.
- **`personAndSupervisor`** is true where the room holds one person and one supervisor, the room a console shows as a
  one-to-one and whose read counts are the receiver's own mark (`docs/messages.md`, 「Read counts」). Every private
  room, of an account or sealed, does. Any other room does only where the receiver holds it alone, one account is its
  member and it names at most one supervisor, a supervisor turned off among them and the default answerer standing
  where it names none. It is read apart from `privateOf`, which says who may write. A room a chat service carries is
  never judged by its member list.
- **A room may keep a program of its own** (`docs/unified-bmo.md`, 「A room with a program of its own」).
  `PUT /rooms/{roomId}/own-program` sets it for the room, false where it was never set, and
  `PUT /rooms/{roomId}/supervisors/{supervisorName}/own-program` sets one supervisor's own choice, which holds over
  the room's. A supervisor's rounds where it keeps one go on a session and a serial lane of the room's own, beside
  its rounds in its other rooms, so a round there never waits on a round of another room and none of another room
  waits on it. A change holds from the room's next round and cuts no round running. The service that holds the room
  writes it, as it writes the room's supervisors and its keeping choice.
- **A room may be linked to another room's program** (`docs/unified-bmo.md`, 「A room linked to another's
  program」). Every room answer carries it as `programRoom`, null for a room linked to none.
- **A room may stand off the console's room list.** `PUT /rooms/{roomId}/listed` sets it, true where it was never
  set; a room off the list belongs to another unit's screen, which shows it in a page of its own. Every room answer,
  the room list's among them, still carries the room, with `listed` false, and the console leaves it out.
- **A unit may hold a room.** `PUT /rooms/{roomId}/holder` sets the holder, a unit's own call naming no account.
  Every room answer carries it as `holder`, null for a room no unit holds. A held room's removal is refused 409
  `held-room`, and `DELETE /rooms/{roomId}?holder=` is the holder's own removal.
- **A room's brief** is a text the service that holds the room sets for it with `PUT /rooms/{roomId}/brief`: what
  the room is for. It is the room's record, and a round's `[room-brief]` line tells it to a session that does not
  hold it as it stands (`docs/bmo-window.md`, 「What every round carries」). A blank brief is none.
- **Every write in a room names the account it acts for** where the console acts for a person: `account`, a number,
  in the body or the query; `by` where a route takes one; or the relay's `Owner-Key`. Wherever it is named it is one
  account, and two that differ are refused 400 `bad-request`. Every route that changes a room, a message in it or
  what is kept of it is judged so (`docs/receiver.md`, 「Console rooms and accounts」): the acts on a message, a
  sticker, a forward (its own room and `to` both), a line's reading, the pinned order, a room's picture, its
  registration, archive, providers, supervisors, own program, brief, notices, read marks and file fills, its removal, its members by
  account, an account's words and files (`account` there, required), and the owner's routes, which act for the
  owner's account. In a room whose `privateOf` is set, a write for any other account, a platform administrator's
  among them, is refused 403 `private-room` (`room`, `account`) before anything is written; the room's own account's go
  through. A sealed private room, `privateOf` null though it is one (a one-to-one while no account is linked to its person's
  sender), refuses every account's write, the room's removal among them. The whole pinned order is a write in each room it pins or unpins. A write naming no account is a unit
  acting as itself and is refused nowhere.
- **A room's registration is read by a platform administrator alone,** `by` naming them by their account's number,
  and only in a room they govern (`docs/receiver.md`, 「Who governs a room」). `GET /rooms/{roomId}/registration` answers
  `room`, `added`, `providers`, `chosen`, `answerers`, `readOnly`, whether every chat service on the list reads
  the room in the owner's account alone,
  and `readOnlyBy`, those services. A room the receiver does not hold is 404 `not-found`; anyone the
  relation store names no platform administrator 403 `not-administrator`; and a read in a room the caller does not govern 403
  `not-room-leader`. Nothing on a registration is written: who answers a room is the supervisors standing in it,
  and whether its words wake anyone is the listen list's.
- **A room's `ownerVoice` says who may be called into it** (`docs/receiver.md`, 「A room's chat providers」): an agent
  whose own account is not in the room answers it in its owner's account, so where that cannot go out the agent
  cannot be called there, and a screen shows why rather than offering it. It is null for a room on the record
  alone and for a room every chat service on its list answers in the owner's account; else it names the first
  chat service on the list that does not: `code` `owner-voice-inactive` where the service's `human-avatar` mode
  does not stand active, with the service's own `reason` for it, or `room-read-only` where its answer for the room
  states modes without `human-avatar`, the room read in the owner's account alone or never answered in that
  account; where no service blocks it and the room's avatar switch is off (`docs/receiver.md`, 「A room's avatar
  switch」), `code` is `avatar-off`, `provider` and `label` are the first chat service of the list's and `reason` is
  null. `provider` is the service's key and `label` its label.
- **Any chat reads as a room.** One never registered reads as one whose registration is gone, and an instruction
  for it reaches the private room of the account owning the agent that queues it instead (「Instructions」).
- **The answerers** listed are the awake agents the room names; `default` is the default answerer setting, and
  `voice` is the agent that speaks for the room (`docs/voiced-notices.md`, 「The rule」).
- **The figures' `agents`** hold each answering agent's `agentName`, messages, `lastAnswerAt`, the session it keeps
  for the room, the agency's row for it and the state of that session; `runs`, `lastRunAt`, `weekTokens` and
  `totalTokens` stand null until the agency answers a tally by agent and room.
- **A room's chat providers** are one setting of its registration: the providers whose rooms it is on, the web
  console's among them as any other's. A `Provider` is the room's record, the receiver's own road that every
  screen reading the archive shows, and each chat service the configuration lists, each named by its key and
  called by its label. A room whose list was never set is on every provider that has handed it a message or kept
  one in it and on the chat service that holds it, and `chosen` is false; a list set is the room's from then on.
  A list that is empty, names a key no provider stands under or names one twice is refused 400 `bad-request`,
  a room the receiver does not hold 404 `not-found`, and an added room 409 `providers-fixed`, its list being the one
  its addition set: the chat service it was chosen on and the record. Every message kept in the room goes to each of its providers, and a
  set list rules both ways: a chat service it does not name has its messages for the room not taken and is sent
  nothing of it (`docs/receiver.md`, 「A room's chat providers」).
- **Adding a room** is three choices made in turn, each offered by what the chat service declares and never by
  its name (`docs/receiver.md`, 「Adding a room」): a provider, a room among those `GET /providers/{key}/rooms`
  relays from that service's own list or a conversation started with contacts among those
  `GET /providers/{key}/contacts` relays.
  - A `Provider`'s `listsRooms` is whether it declares `roomList` (bmo-chat's `docs/contract.md`, 「The rooms of
    the account」), `listsContacts` whether it declares `contactList`, `findsPeople` whether it declares `findPeople`, `startsChats` whether it declares
    `startChat` and `startsGroups` whether it declares `startGroup` (「Starting a conversation」 there). The record
    lists nothing and starts nothing.
  - A `Provider`'s `can` is every chat verb it declares it performs, by bmo-chat's names for them (its
    `docs/contract.md`, 「Capabilities」), the record's own verbs for the record and none for a chat service that
    does not answer its declaration. It is the one read of what a provider performs, whatever room it is asked
    for, so a screen tells two providers of one room apart by it.
  - An `AccountRoom` is the room as the service answers it, `id`, `title` (or null) and `privateTo`
    (or null), the one person of a one-to-one, with `held`, whether the receiver already holds the room (its own, one it
    keeps a message of, one kept as an account's private room, or one added; a title alone is not held), and `added`, whether the receiver added it. A room held and never
    added is `held` and not `added`. The page and its `more` are the service's; `after` and
    `limit` are handed to it as they came.
  - An `AccountContact` is the contact as the service answers it, `id`, `name`, `kind` (`person` or `bot`) and
    `roomId`, the one-to-one the service's account already has with it (or null), with `held` and `added` of that
    room as an `AccountRoom` carries them, both false where it has none. The page is the service's, as above,
    and `accountId` is handed to it as it came (bmo-chat's `docs/contract.md`, 「The account a call is for」), with
    the messenger account that account's person set on the service, never one the query names
    (`docs/receiver.md`, 「A person's messenger account」).
  - `POST /rooms` with `roomId` keeps the room under the service's number: its title (the one given, else the one
    the service gives, else none) and its list of providers set to that service and the record, so its messages
    stand in the archive. With `contactId` or with `contactIds` and `title` it first asks
    the service to start the conversation, in the account `accountId` names where it names one and through the
    messenger account that account's person set there, and keeps the
    room it comes to the same way; a one-to-one the account
    already has comes to that room. It answers 201 with the room as `GET /rooms/{roomId}` reads it.
  - `GET /providers/{key}/rooms` and `GET /providers/{key}/contacts` for a key no provider stands under are
    refused 404 `not-found`; the first for one that does not declare `roomList` 409 `rooms-unlisted`, the second
    for one that does not declare `contactList` 409 `contacts-unlisted`. `GET /providers/{key}/people` is refused the
    same 404 for such a key, 409 `people-unsearched` for a provider that does not declare `findPeople`, 400
    `bad-request` for a blank or missing name, and 502 `upstream-failed` where the service fails or does not answer
    within the search's bound. `POST /rooms` with a body not of one of
    its three shapes or a key no chat service stands under is refused 400 `bad-request`; a start of a shape the service does not
    declare 409 `chats-unstarted`; a contact the service does not know 409 `contact-unknown`; a start the service
    refuses 409 `start-refused` with its sentence; a room the service does not say is its own 409 `room-unknown`;
    and a room already added 409 `room-added`. A service that does not answer is 502 `upstream-failed` on each
    route, and a page or a member list nothing usable is kept of — none listed yet, or the one listed taken back
    while its road stayed out of reach — 503 `not-ready` with the sentence that says the list is being read, once
    the reading has waited `listing_wait_seconds` for it (`docs/receiver.md`, 「A listing is read beside the
    call」).
- **A room's members are read off what the room's own road last listed** (`docs/receiver.md`, 「A room's chat
  providers」 and 「A listing is read beside the call」), its first provider where its list was chosen, listed over
  bmo-chat's `GET /rooms/{roomId}/members` beside the call rather than inside it, and answered as that service
  lists them with the moment it listed them; nothing is written and the room is not changed. A person is named by the number the room's road gives
  that person, the number the room's messages carry as their sender, never by a platform's own identifier, so a
  screen links an account and a kept picture by that number; a sender the road numbered otherwise before is
  matched to the member of its nickname as the service starts (`docs/messages.md`, 「A sender matched to the room's
  members」). A room the receiver holds nothing of is refused 404 `not-found`; a room on the record alone 409
  `record-only-room`; a room whose service does not declare `memberList`, or serves no members route at all, 409 `members-unlisted`; a room whose
  service holds no members of it, or refuses, 409 `members-unheld`, its sentence carrying the service's own;
  and a service that does not answer 502 `upstream-failed`.
- **A body naming no `provider`, a `title` and the `supervisors` that answer it** makes an agent room: the
  receiver numbers it in the record's own range, sets its one provider to the record, writes its title and its
  answering agents, and answers the room as it stands. No chat service stands behind it, and its members wake
  by a call by name or a reply to their words as those of any room do. `openedBy` names the account that opened
  it, which stands as its first member, let in by itself, with no line written.
- **A room's members by account** are the console's (`docs/receiver.md`, 「Console rooms and accounts」), beside
  the members a chat service lists (`GET /rooms/{roomId}/members`), whom the console links to accounts itself. An
  account is a key of the web unit's, as decimal text in a path and a number in a body. `PUT` lets an account in,
  writing a line into the room naming who let whom in (the fixed line `account-let-in`, its fields `account` and
  `by`); `DELETE` takes one out, writing `account-left` (its field `account`) where `by` is the member itself and
  `account-taken-out` (`account` and `by`) otherwise; a member let in again, or one not a member taken out,
  writes nothing and answers as it stands. The receiver judges no right of `by`: the console asks the web unit who
  may before it calls. A room the receiver does not hold is refused 404 `not-found`, a `by` missing 400
  `bad-request`, and a change in a private room 403 `private-room`.
- **Several accounts are let in by one call,** `POST /rooms/{roomId}/accounts`, each as `PUT` lets one in, and the
  room hears one line for all of them: `accounts-let-in` (its fields `accounts`, the keys this call let in, and
  `by`), or `account-let-in` where it let in only one; an account already a member is left as it stands and
  named in no line, and a call that let nobody in writes nothing. A list naming no account, or an account twice,
  is refused 400 `bad-request`.
- **An organisation unit's members are let in by one call,** `POST /rooms/{roomId}/unit-accounts`: the receiver
  asks the web unit for the unit (`GET /units/{unit}`) and lets in, as above, the users whose home unit it is and
  those holding a post in it, as they stand at that moment, and the room hears one line naming the unit:
  `unit-let-in` (its fields `unit`, `unitName`, `accounts`, the keys this call let in, and `by`). An account the
  web unit marks as having left (`GET /users/{user}/node`, its `left`) still stands in its unit there, and is
  left out: it is neither let in nor named in `accounts`, `letIn` or the line, and one that is already a member
  stays as it stands. The room keeps no link to the unit: a person who joins it later is not let in by it, and
  one who leaves it stays a member. A unit the web unit does not hold is refused 404 `not-found`, and a web unit
  that does not answer, for the unit or for whether one of its people has left, 502 `upstream-failed`, with
  nobody let in. `GET /rooms/{roomId}/accounts` of a
  private room answers its own account alone. `GET /accounts/{account}/rooms` answers the rooms the account is a
  member of now with its private rooms: those of the supervisors it owns and every other room kept as its
  private room. The rooms it reaches through a chat service's identities are
  `GET /accounts/{account}/linked-rooms`'s, read from the senders the web unit links to the account
  (`GET /users/{account}/senders`): the receiver keeps no such link of its own, and refuses the read where the web
  unit does not answer rather than read it as no senders. The agent verbs put the two together (`docs/verbs.md`);
  the console composes its own reading from the same senders.
  `PUT /accounts/{account}/identity` answers the same sender every time it is asked for one account. A `name` in
  its body is the name the identity goes by from then, the same field an account's words carry, and each of the
  account's words, files or forwards that carries a `name` names it again: every reading of the person's name
  (`GET /people`, `GET /rooms/{roomId}/people`, a forward that names none) answers the latest, so a name the console
  changes reaches the record with no words sent. A missing body, or one with no `name`, names nothing; a `name`
  that is blank is refused 400 `bad-request`.
- **The entry check is the web unit's, relayed.** `GET /rooms/{roomId}/accounts/{account}/entry` asks the web
  unit's `POST /checks/entry` whether `by` may let the account into the room or take it out, the check the console
  asks before it calls the membership routes, and answers it as it came, writing nothing; a web unit that does not
  answer is 502 `upstream-failed`. The agent verbs ask it before a member is let in or taken out
  (`docs/verbs.md`, 「Who may act」).
- **A room member's rights over its people** stand beside its membership, kept by the receiver and read by the web
  unit's entry check. `GET /rooms/{roomId}/accounts/{account}/grants` answers the member's `letIn` and `takeOut` (each
  false where none is granted) and `mayWrite`, whether the asking `by` governs the room; `PUT` grants and `DELETE`
  takes back the one `right` named, `let-in` or `take-out`, the `PUT` answering the rights as they now stand and the
  `DELETE` answering 204. Who may write is whoever governs the room, the standing that locks it: whoever holds `admin` on the room in the relation store (`docs/receiver.md`, 「Who governs a room」). Anyone else is
  refused 403 `not-room-leader`; the room is no one's private room, the guard every write in a room meets among them.
  These roads stand outside the published client, the console asking them on the receiver's address.
- **A member's mute** is the one `docs/rooms.md` 「Mute」 states, read and written over HTTP by either of the two
  numbers a room's member stands under. `/rooms/{roomId}/accounts/{account}/mutes` reaches an account the console
  let in by its record identity, the same number `PUT /accounts/{account}/identity` answers, which a `PUT` makes
  where it does not stand; a read or a `DELETE` of an account with none answers it unmuted and makes none.
  `/rooms/{roomId}/members/{person}/mutes` reaches a person a chat service lists by the number the room's lines
  carry them under, the `person` of `GET /rooms/{roomId}/members`. Every call carries `by`, the asking account, in
  the query of a `GET` and a `DELETE` and in the body of a `PUT`. A `GET` answers `muted`; `mutable`, false for the owner alone;
  and `mayWrite`, whether `by` governs the room, read from `by` alone and never from the member asked about. A `PUT` mutes and a `DELETE`
  lifts the mute, each answering `muted` as it now stands, and the same answer where it stood so already. The
  owner is muted nowhere: a write naming the owner's account or the owner's number is refused 403
  `owner-not-muted` before anything else is asked of `by`; any other write by an account that does not govern the
  room is refused 403 `not-room-leader`, on the same standing the grants are written with. These roads stand
  outside the published client too.
- **A room's removal** asks the record what it would take, each declared holder and the agency, and is a
  platform administrator's in a room they govern (`by` names who removes it by their account's number;
  `docs/receiver.md`, 「Who governs a room」). In another account's private room or a sealed one every caller is
  refused 403 `private-room` first, as every write is; then anyone the relation store names no platform
  administrator 403 `not-administrator`, and one in a room they do not govern 403 `not-room-leader`. The refusals
  of `docs/codes.md` (`RoomRemovalRefusal`) stand for them too, a supervisor's default room among them (409
  `own-room`) and a room a unit holds (409 `held-room`). The holding unit removes its own room with `holder`, naming
  no account (400 `bad-request` where one is named): neither the administrator nor a leader is asked for, the hold
  refuses nothing and every other refusal stands, and a room that unit does not hold is 404 `not-found`.
  `dryRun=true` answers the preview and writes nothing; the answer names
  `goes`, `stays`, `pictures`, `settings`, `folders`, `warned` (each a `RoomRemovalWarning` of `docs/codes.md`, its
  `code` beside its fields), `warns` (each declared holder's answer), `units` and, for the removal itself, `taken`,
  `cleared`, `holders` and `couldNot` (each a `RemovalLeft` of `docs/codes.md`). No field of either answer carries a
  sentence a screen shows; a holder's or a unit's `failure` is the English sentence for the log.
- **An account's removal** is a platform administrator's alone (`docs/receiver.md`, 「An account's removal」): each of the
  four routes is answered only under the console's token, or a key holding `receiver/removal:*`, with an `Owner-Key`
  the relation store names a platform administrator (`docs/receiver.md`, 「Who may do what」); no header the caller sets stands in for the
  store. Any other caller is refused 403 `forbidden`, and a store that does not answer 502 `upstream-failed`. `{account}`, `{unit}` and `company` are positive decimal
  numbers, anything else refused 400 `bad-request`. `GET /accounts/{account}/removal` answers
  `{"counts": {kind: n}}` and writes nothing; `DELETE /accounts/{account}` answers `{"removed": {kind: n}}`. Both
  name every kind, 0 where there is none, and the count is what the removal would take at that moment:
  - `private-rooms`: the rooms the record keeps as the account's private rooms, each removed as a room's removal
    removes it;
  - `memberships`: the account's rows as a member of every other room, those rooms standing;
  - `identities`: the account's record identity;
  - `names`: the name its record identity goes by;
  - `mutes`: its record identity muted in a room;
  - `pictures`: the pictures set on its record identity, each with its file.

  A second call takes nothing and answers every kind 0. A private room whose removal is refused stops the call 409
  with the refusal's own code, an agency that does not answer for one 502 `upstream-failed`, and a file or folder of
  one that could not be removed 500 `failed`, each sentence naming the room; a picture's file that could not be
  taken down once the identity's rows went answers 500 `failed` naming the file. What was taken before stays taken,
  and calling again goes on from there. Nothing of a room or a row that names no account, or names another, is touched.
  The receiver keys nothing by an organisation unit, so `GET /org-units/{unit}/removal` answers `{"counts": {}}`
  and `DELETE /org-units/{unit}` `{"removed": {}}`.

### Rooms given another number

What becomes of the two rooms is `docs/receiver.md`, 「A room given another number」.

| Route | Query | Answers |
|---|---|---|
| `GET /room-moves` | | a page of moves in the order they were told, each `fromRoomId`, `toRoomId`, `via` (the chat service that told it), `askedAt`, `movedAt` (null while the receiver's own rows have not moved), `undoneAt`, `stopped` (why they have not, a plain sentence, or null) and `owed` (the units not told of it as it stands now) |
| `GET /room-moves/{roomId}` | `messageId?` | `fromRoomId`, `toRoomId` and `messageId`, the number that message carries in the new room, null where none was asked about; 404 `not-found` where the number leads nowhere, a room that stands among them |
| `DELETE /room-moves/{roomId}` | `by` | the move undone, as `GET /room-moves` lists it; 403 `private-room` as every write in one, 403 `not-administrator`, 404 `not-found` where no move of the room stands, 409 `at-work` while a round stands in either room |

- **An old number leads.** Every route under `/rooms/{roomId}/…`, whatever the method, asked of a number that leads to
  another room answers as that room, and `POST /instructions` naming such a number queues for it. `GET` and `DELETE
  /rooms/{roomId}` are the old number's own: it is registered no longer.

## Messages

| Route | Body or query | Answers |
|---|---|---|
| `GET /rooms/{roomId}/messages` | `before`, `after`, `limit`, `agentName`, `since`, `marked`, `unread`, `by`, `q`, `holding` | a page of `Message` |
| `GET /supervisors/{supervisorName}/rooms/{roomId}/messages` | `before`, `after`, `limit` | a page of `Message` |
| `GET /rooms/{roomId}/messages/{messageId}` | | one `Message` |
| `GET /rooms/{roomId}/pins` | | `items`, the room's pinned messages, newest pin first, each a `Message` |
| `PUT /rooms/{roomId}/messages/{messageId}/reactions/mine` | `emoji`, `account?` | the `Message` as it now stands, `notCarried` where a chat service did not take the act (`docs/messages.md`, 「What an agent can send back」) |
| `DELETE /rooms/{roomId}/messages/{messageId}/reactions/mine` | `account?` | the `Message` as it now stands, `notCarried` as above |
| `PUT /rooms/{roomId}/messages/{messageId}/pin` | `on`, `account?` | the `Message` as it now stands, `notCarried` as above |
| `PATCH /rooms/{roomId}/messages/{messageId}` | `text`, `account?` | the `Message` as it now stands, `notCarried` as above |
| `PUT /rooms/{roomId}/messages/{messageId}/speaker` | `agentName` | the `Message` as it now stands, filed as that agent's line on the record alone (`docs/messages.md`, 「The archive」); `message-not-agents` where it stands under another sender than the agent's own number in the room |
| `DELETE /rooms/{roomId}/messages/{messageId}` | `account?` | the `Message` as it now stands, `notCarried` as above |
| `POST /rooms/{roomId}/messages/{messageId}/resends` | `account?` | the `Message` as it now stands, each held send of it taken up once and tried behind the answer; `message-forbidden` for one who did not write it, `room-archived` in an archived room |
| `GET /stickers` | | `items`, each `emoji`: the stickers the record keeps |
| `POST /rooms/{roomId}/stickers` | `emoji`, `account?` | 201, the `Message` the sticker was kept as |
| `GET /rooms/{roomId}/messages/{messageId}/metadata` | | `metadata`, what the chat service handed over beside it, or null |
| `GET /rooms/{roomId}/messages/{messageId}/sender-is-owner` | | `owner` |
| `GET /rooms/{roomId}/messages/{messageId}/files` | | a page of `FileEntry` |
| `GET /rooms/{roomId}/messages/{messageId}/files/{place}` | `download` | the file's bytes |
| `GET /rooms/{roomId}/messages/{messageId}/picture` | `place?` (from 0, the first where absent) | the bytes of the picture at that place among the message's pictures |
| `POST /rooms/{roomId}/file-fills` | `FileFill`: `rows`, `dryRun` | `FileFills` |
| `POST /rooms/{roomId}/line-mends` | `LineMend`: `dryRun`, `fetchFiles` | `LineMends` |
| `GET /rooms/{roomId}/day-start` | `from` (epoch milliseconds) | `messageId`, the first message a person said at or after it, or null |
| `GET /rooms/{roomId}/message-hits` | `q` | `items`, the numbers of every message of the room carrying `q`, oldest first |
| `GET /rooms/{roomId}/pictures` | `at`, `before`, `after`, `limit` | a page of `Picture`, `before` and `total` |
| `GET /avatars` | `after`, `limit` | a page of `Avatar`: the profile pictures kept, oldest taken first |
| `GET /rooms/{roomId}/avatar` | | the room's kept profile picture, as its bytes |
| `GET /people/{personId}/avatar` | | the person's kept profile picture, as its bytes |
| `PUT /avatars/{kind}/{subject}` | a form with one `picture`; `kind` is `room`, `person` or `agent` | `items`, each `kind`, `id` and `takenAt`: the picture set; for an agent, kept under its name and worn under every number it stands under now, none where it stands under no number yet |
| `DELETE /avatars/{kind}/{subject}` | | `items`, each `kind` and `id` whose console-set picture went; for an agent, every number that wore its picture, its own kept picture going with them |

- **`q` searches the room:** the page holds only the messages whose words carry the text, case set aside and
  read as given (no pattern), newest page first and walked by `before`, each in the one message shape; `by`
  narrows it as it narrows any page, and a deleted message's cleared words carry nothing.
- **`message-hits` finds a phrase in the whole room:** `q`, the space around it set aside, is read as given (no
  pattern), case set aside, in a message's words, its sender's name, the name that person goes by, its agent's name,
  what was heard in a voice note and its kept files' names. Every message carrying it is answered by number, with
  no page and no bound; a blank `q` answers none. A message whose words a deletion cleared is left out, and so is
  a client's opening in a one-to-one.
- **`holding` lists what the room's messages hold:** the page holds only the messages holding that kind, one of
  five (`docs/room-files.md`, 「A room's files by kind」):
  - `media`, a picture the message stored that is no sticker, a kept file of kind `video` or `animation`, or a
    kept `document` whose name implies a video's type;
  - `file`, a kept `document` whose name implies neither a video's type nor a sound's, a name with no ending among
    them;
  - `voice`, a kept file of kind `audio` on a voice note: a message whose hearing is marked on it (`voiceState`
    not null), whose words, leading whitespace set aside, open with the receiver's own voice mark, or whose sound
    came with no name of its own and stands under the name the receiver gives such a sound;
  - `music`, a kept file of kind `audio`, or a kept `document` whose name implies a sound's type, on a message that
    is no voice note by the same test;
  - `link`, words that carry `http://` or `https://`, case set aside. The receiver filters on the words alone and
    leaves reading the addresses out of them to the reader.

  The type a name implies is the one a message's files are served with, its first guess by the name's ending. A
  message holding several kinds stands under each. The page is walked by `before` and `limit` as the search is,
  newest page first and each page oldest first, with `more` where older ones stand; `by` and the leaving out of
  a client's opening apply as on any page. A `holding` that is none of the five, or one asked together with `q`,
  `after`, `unread` or `marked`, is refused 400 `bad-request`.
- **A supervisor reads a group room's messages through its own route,** `GET
  /supervisors/{supervisorName}/rooms/{roomId}/messages`, newest page first and walked by `before` or `after`.
  The room's answerers read it, and so does a member's own supervisor: one whose `ownerAccount` is a member of
  the room by account, or one where the account model links that account to a sender that has stood in the room,
  its record identity among them; a member's read writes nothing, so it
  opens no window, wakes nobody and makes no answerer of the reader. A room that is the owner's private chat or
  a one-to-one is refused 403 `not-a-group`, and a supervisor that is neither its answerer nor a member's is
  refused 403 `not-a-member`; an unregistered name is 404 `unknown-supervisor`.
- **A `Message`** is `id`, `room`, `senderId` (or null), `senderName`, `sentAt`, `text`, `imagePath` (or null),
  `pictures` (every picture the record keeps of the message, its first as `imagePath` names it and an album's later
  pictures kept beside it, in their order: an album an agent sent is one message holding them all), `albumPictures`
  (how many pictures the album the message went out in holds, every message of it counted, the same number on a
  received album's every message and on an agent's album's one; on a message in no album, how many it holds where
  that is more than one; null on any other),
  `replyToMessageId` (or null), `quotedPassage` (the part of the answered message the reply quotes, where its sender chose it; null for a reply to the whole message), `answerSeconds`, `round`, `album`, `via`, `readerAccount` (the person's account whose messenger account carried the line in, or null for every line a service read through its own account: `docs/receiver.md`, 「A room read through a person's account」), `agentName` (or null), `voice` (or null),
  `transcript` (the words heard in a voice note, or null), `voiceSeconds` (how long the recording ran, or null),
  `voiceState` (`heard`, `failed`, or null), `heardSpeaker` and `heardUnknown` (on a voice message of a live talk, the shown name of the person whose voice it sounded like, and the number of an unrecognised voice within the talk; null where none is shown: `docs/messages.md`, 「Who spoke」), `sounds` (on a message of kind `live-sound`, its labels, each `name`, `code` and `score`; null on any other), `fileState` (`gathering` while the message's file is on its way, `failed` where it cannot arrive, or null: `docs/room-files.md`, 「Message files」), `kind` (`live-sound` for a sound of a live talk that is no speech, `sticker` for a sticker the record sent and for a message a chat service handed a sticker over on, as its picture or as a file of any type (`docs/room-files.md`, 「What the console reads of them」), `thinking` for a thinking block a record holds as a message, `fixed-line` for a fixed line the receiver said into the room itself (`docs/voiced-notices.md`, 「Lines that stay fixed」) and for a line a chat service handed over (「The chat services」), or null for any other), `line` (on a message of kind `fixed-line`, the line it was said from, its `code` and its `fields`: as `docs/codes.md`, 「Fixed lines」, names them on the receiver's own, and as the chat service handed them over on a provider's, a code the receiver does not know among them, and null on any other), `place` (the place the message shares, its `latitude`, `longitude`, `live` and, where the chat service names the place, `title` and `address`, as the latest edit left them; null where it shares none), `editedAt`, `deletedAt` and
  `pinnedAt` (epoch milliseconds, or null), `reactions`, each `emoji` with `by`, who put it there (an agent's name
  or a person's number), `forwardedFrom` (`room`, `messageId` and `senderName` of the message it copies, or null),
  `situation` (the room's situation note as it stood when the round that judged this message opened — its `text`,
  and `changed`, which is false since no round writes the note, the owner's private chat's messages included — or
  null on a message no round judged under a note; `docs/instruction.md`, 「The situation note」), and `files`, each a `KeptFile` (`kind`, `source`,
  `storedPath`, `summary`, `collectedAt`). `readCount` is how many people other than its sender have read the message, every read teller of
  its room counted together — the chat services that tell reads, or the receiver's own mark where the room holds
  one person and one supervisor (`docs/messages.md`, 「Read counts」) — or null where none of them tells one.
  `undelivered` is the chat services a message said on this side did not go
  to, empty on any other message: each entry its `provider` key, empty where no road of the room carries words; its
  `reason` (`refused` where the service turned it down or did not answer, `no-voice` where it has no voice to say the
  words in, `no-service` where no chat service stands under that provider, `no-road` where no road carries the room);
  the refusal's `code` — one of the chat protocol's codes, `unreached` where the service did not answer, or `partly`
  where it took the message but left some of what it carries out — or null where none was given; the sentence that
  says why, `detail`, which is for the log and never for a screen, or null; and the `files` it did not take, empty
  where the message carried none or none was named. Each is an `UnsentFile`: its `name`, as its writer called it,
  and its `bytes`, where the receiver measured the file. No bound of the service's stands here, since no service
  tells the receiver what it holds a file to; the code is what says a size was the reason. Whoever shows these
  words them in its own language; no service's sentence reaches a screen. An `undelivered` entry also says its
  `state` (`waiting` to be tried again, `sending` now, `held` for its writer), `unsure` where the send got no answer
  and the service may hold the message, and `resend` where its writer may send it again
  (`docs/receiver.md`, 「Sending again」). `notCarried` stands on the answer of an act on a message alone, and only where one of the
  room's chat services did not take that act: each entry its `provider` key, its `reason` (`no-copy` where the service holds no number
  for the message, `refused` where the service turned the act down in the voice named and in the room's own voice where that was tried,
  `no-service` where the room's list names a provider no chat service stands under, `no-voice` where it has no voice to act in), the
  refusal's `code` as in `undelivered`, the service's own `detail` sentence where it gave one, and the
  `files` it did not take, each an `UnsentFile` as in `undelivered`, empty where the act carried none. The record keeps the act all the same, and where every provider it was carried to took it, the answer names no `notCarried`.
- **An `Avatar`** is `kind` (`room` or `person`), `id`, `takenAt` (epoch milliseconds) and `set`, whether the
  picture standing under that number is the one set from the console rather than one its chat service handed over
  (`docs/pictures.md`, 「Profile pictures」); the page is walked by `after`, a `takenAt`, and `limit`. The bytes
  routes answer 404 `not-found` where no picture is kept for the number or its file is gone
  (`docs/pictures.md`, 「Profile pictures」). A picture set or let go is refused 403 `picture-forbidden`
  to an account the call names that does not govern its room, or does not edit its agent or person
  (`docs/pictures.md`), 400 `unknown-kind`
  for a kind other than the three, 400 `no-picture-given`
  where the form holds no `picture`, and 400 `not-a-picture` where it cannot be read as one. A picture of any size
  is taken: it is kept by the receiver alone and handed to no chat service, so no provider's limit bears on it. An agent's picture is kept under its name whether or not it stands under any
  number yet, and every number it takes later wears it (`docs/pictures.md`, 「Profile pictures」).
- **These picture routes are the console's one source of profile pictures,** every chat service's among them: a
  room's, a person's and the owner's own account's. The receiver takes each chat service's pictures from that
  service's avatar routes and serves them here under the number the service gave the subject, so the console
  never asks a chat service for one and a new chat service adds no route the console reads (`docs/pictures.md`,
  「Profile pictures」). A message's face and a member row ask under the same number, the one a message's sender
  carries: a sender a road numbered otherwise before is matched to the room's member of its nickname, so the
  message moves to the number the picture is kept under and the picture stays where it is (`docs/messages.md`,
  「A sender matched to the room's members」).
- **`agentName` and `voice`** stand on a send the receiver archived itself, naming the agent whose words these are
  and the voice the send went out in (`bot-account`, `human-avatar`, `human-reader`), and on a line a provider
  handed over under the room's own number, which is the default answerer's in the voice the provider handed it
  over in (`docs/messages.md`, 「The archive」). Both are null on any other message that came in from a provider;
  the provider's echo of the receiver's own send keeps them, since that message is the one already kept with its
  fields. So an answer sent in the owner's `human-avatar` account is read as the
  agent's with its voice named, not guessed from the number it went out under.
- **The message page** holds whose messages `by` names, told apart by the record alone: `by=agent` holds the
  messages whose `agentName` names an agent, whatever name they stand under, and `by=person` those whose
  `agentName` is null. With no `by`, it holds both. The opening a client sends for a person (`/start` in a
  one-to-one room) stands on no page but the one `by=any` asks, which holds every message. It is walked by
  `before` or `after`, a message the reader holds, and ends on the side it walked from. With `agentName`,
  `unread=true` answers the messages past that agent's read marks, oldest first, from `since` where given; with
  `marked=true` it answers the messages the agent has marked, after `after`. This is the one message read: there is
  no second route for the same message.
- **The bytes** answer as a file does over HTTP: `Content-Type`, `Content-Length`, `Accept-Ranges`, and `Range`
  answered 206 or 416. `download=true` adds `Content-Disposition: attachment`. Only bytes inside the room's own
  folder are served; anything else is 404 `not-found`.
- **A file fill** asks the room's chat service again for the files of placeholder rows that kept none
  (`docs/room-files.md`, 「Files filled in later」). `FileFill` is `rows` (how many rows the pass may ask, or
  null for the policy's default; more than the policy's ceiling is read as the ceiling) and `dryRun` (list the
  rows, ask nothing). `FileFills` is `room`, `rows`, each a `FilledRow` the pass reached, newest first, and
  `unreached`, the sentence of a road that could not be reached and ended the pass there, or null. A
  `FilledRow` is `message`, `sentAt`, `outcome` (`filled`, `none`, `unavailable`, `refused`, or null on a dry
  run), `reason` (the road's own sentence, or null) and `files`, each `kind` (`image` for a picture, else the
  kind its `collected_items` row names) and `bytes` (what the store holds of it). A room whose road declares no
  `fetchMedia` is refused 409 `room-fetches-no-files`, and one where a pass already runs 409 `room-files-filling`.
- **A line mend** takes back lines the record misfiled as an agent's, from the record alone
  (`docs/messages.md`, 「The archive」). `LineMend` is `dryRun` (answer the list, write nothing) and `fetchFiles`
  (after the mending, ask what the room was left holding nothing of: each mended row that holds no file of the
  room's chat service by the number its delivery there was answered under, every row of the room that holds
  neither words nor file, and every voice note whose hearing the record says failed). `LineMends` is `room`,
  `dryRun`, `rows`, `refilled` and `reheard`, each `rows` entry a `MendedRow`: `message`, `sentAt`,
  `sender`, `agent` (the agent taken off it), `name` (the person's name the row takes: the name the room's record
  last showed that sender by on a line of nobody's agent, else the name it holds for them, else the web unit's
  user of it, else its number), `files` and `outcome` as a
  `FilledRow` has them, and `unworn` where the sender no longer stands as that agent's anywhere and the agent's
  picture was taken off the number. A dry run writes nothing, files and hearing included, and answers each row
  with the name it would take and each row and note it would take up. `refilled` is one `Refilled` per empty row
  asked of the road: `message`, `sentAt`, `files` and `outcome` as a `FilledRow` has them, and `reason`. `reheard`
  is one `Reheard` per note the pass took up: `message`, `sentAt`, `state` (`heard` or `failed`, null on a dry
  run), `seconds` where it was heard, and `reason` where it could not be.
- **The metadata is opaque:** it is kept and handed back unread, so what it holds is the chat service's to state.
- **A quoted part is kept beside the reply's number:** a chat service that hands a reply over with `context.quotedPassage` (bmo-chat's `docs/contract.md`) has that part kept as the row's `quotedPassage`, with `replyToMessageId` naming the message it was taken from; a reply to the whole message keeps none, and an edit leaves it as it was.
- **A `Picture`** is `id`, `album`, `pictures` (how many the message holds), `senderName`, `sentAt`, `text` and `file` (`name`, `bytes`, `type`), null where
  the stored picture is gone. `at` answers that picture alone, `before` the stretch ending before it, `after` the
  stretch past it, and none the newest.
- **A sticker is no picture of the room's:** a message of kind `sticker` stands in no page, in no `before` and in
  no `total`, though it stores a picture (`docs/pictures.md`, 「The console's picture viewer」), and `at` on one
  answers an empty page.

## Read marks

| Route | Body or query | Answers |
|---|---|---|
| `GET /rooms/{roomId}/read-marks` | `agentName` | `count`, the agent's marks on the room's messages that still stand |
| `POST /rooms/{roomId}/read-marks` | `agentName`, `messageIds` | 204 |
| `DELETE /rooms/{roomId}/read-marks` | `agentName` | `forgotten`, the count of marks let go |
| `POST /read-mark-counts` | `agentName`, `since` (each `room` and `since`, epoch milliseconds) | a page of `{room, count}` |

## People

| Route | Body or query | Answers |
|---|---|---|
| `GET /people` | `ids`, comma-separated | a page of `Person` (`id`, `name` or null): each with the name they last went by: an account's record identity by the name it was last given (`PUT /accounts/{account}/identity`, or its words, files or forwards), anyone else by the name their latest words carried |

## Notices

| Route | Body or query | Answers |
|---|---|---|
| `GET /rooms/{roomId}/notices` | `before`, `after`, `limit`, `kind`, `from`, `to` | a page of `Notice` |
| `POST /rooms/{roomId}/notices` | `fact`, `kind?`, `events?`, `ridesUntil?` | 201, `{id}`: the instruction it was queued as; the fact is the row's text, as its string or its compact JSON |

- **A `Notice`** is `id`, `kind`, `summary`, `text` and `createdAt`. The list is walked by `before` or
  `after`, an instruction id, and narrowed by `kind` and by the span it was queued in, both ends included.

| Route | Body | Answers |
|---|---|---|
| `GET /notice-switches` | `Owner-Key` | `restart` and `rest`, the two notice switches of the account's private room as they stand |
| `PUT /notice-switches/{kind}` | `Owner-Key`; `on`, a boolean | `restart` and `rest`, as they now stand |

- **The notice switches** are each account's own, kept on its private room (`docs/voiced-notices.md`, 「Operating
  notices per chat」): `restart`, the going-down line and the back notice, and `rest`, the line a rest begins with
  and the line or notice of its lifting. Every other room holds its own `rest` switch, thrown inside the room
  (`docs/rooms.md`). The account is the one `Owner-Key` names; a call naming none is refused 400
  `bad-request`, and an account keeping no private room 404 `private-room-missing`. Each is on unless it was set
  off. A kind that is neither is refused 404 `not-found`, and a body whose `on` is not a boolean 400
  `bad-request`.

## Instructions

| Route | Body or query | Answers |
|---|---|---|
| `POST /instructions` | `agentName?`, `room?`, `said` (`fact` or `order`), `sort`, `summary?`, `kind?`, `cause?` (`reply` or `housekeeping`), `events?`, `agentOnly?`, `ridesUntil?`, `ridesForGood?`, `via?`, `run?`, `publisher?`, `once?`, `line?` | 201, `{id}` |
| `GET /instructions/{instructionId}` | | `id`, `state` (`pending`, `handed` or `delivered`); 404 where the row was let go — withdrawn, replaced, or ended without a send carrying it (`docs/bmo-window.md`, 「Quiet instruction」) — though the row stays kept |
| `DELETE /instructions/{instructionId}` | | 204 |

- **An instruction** is queued for the agent's session in the room, and a `kind` replaces the pending instruction
  of the same kind there. **A job's status notice** — an order under the sort `job` — goes to the supervisor
  its `agentName` names, the one that ordered the item, a name the agency registers no supervisor under read as
  the default answerer's: in the room it names where that supervisor answers it;
  else in a room the supervisor answers, its owner's private room first, which wakes it there, turned off in
  the item's room or not; else, where it answers no room, to its owner account's private room in that room's voice. It
  never goes to another supervisor because the one named does not answer the room. One that names no
  `agentName` goes to the room's voice where the room names an answerer, else to the private room of the default
  answerer's owner account; where no room stands for it, it is refused `private-room-missing`. Every
  other instruction keeps the room it names, and its voice is the room's answerer or the default answerer. One marked
  `agentOnly` is a record the agent reads and no room hears: a round carrying only such rows sends no room
  message (`docs/bmo-window.md`, 「Quiet instruction」). A `said.fact` is handed as its string, or as its compact JSON
  where it is no string; a `said.order` as it was given. An instruction for a room whose registration is gone
  goes instead to the private room of the account owning the agent its `agentName` names, naming the room, and never
  into the platform room. One that names no room goes to that same private room. Where it names no agent or that
  account keeps none, it is refused `private-room-missing`.
- **Its `publisher`** names the unit or source that published the row, kept with it and carried into every round
  it rides, as the tag its line opens on. A row that names none is read by the first word of its `kind`; one that
  names neither stands as `system` (`docs/bmo-window.md`, 「Quiet instruction」).
- **Its `cause`** says whether somebody waits on it (`docs/wake.md`, 「Quiet instructions」). `reply`, the default,
  is a room reply: it answers something a room or the owner asked or set going — a research run's result, a
  delegate's or a worker's answer, a job's ending and report, the end or loss of background work an agent's
  program launched in the room (`docs/instruction.md`, 「Long work in a round」), a reminder or a watch come due —
  and opens the agent's round as soon as it is queued, on a session past its cache lifetime too, which that round
  replaces.
  `housekeeping` is a record for the agent alone that nobody waits on, and waits for a round something else opens
  where the session is past its cache lifetime; one marked `agentOnly` is housekeeping whatever it names.
- **A quiet instruction** is one with `sort` `watch` or `reminder` and a `said.order`: it is queued under its
  `kind` and opens the agent's round there.
- **A rider** waits for the next round its room opens for something else and goes in with it, never opening a round
  of its own while it rides (`docs/bmo-window.md`, 「Rows that ride」): `ridesUntil` names the moment after which it
  opens one itself, and `ridesForGood` (`true`) has it ride its room's rounds with no such moment.
- **Its `line`** is a fixed line (`docs/codes.md`, 「Fixed lines」), its `code` beside its fields, that the room the
  row names hears at once, said by the receiver as its own and kept as a `fixed-line` message
  (`docs/voiced-notices.md`, 「Lines that stay fixed」): for a fact a person must not wait for a round to hear, such
  as a run of theirs finding no supply left while no send can go out in the room. It is said once, as the row is
  written: an instruction repeated says nothing again, and a row for a room whose registration is gone says no line.
  Only a line a unit composes is said, `supply-closed` and `research-failed`; one that is the receiver's own to say
  is refused 400 `bad-request`. A line that does not read (an unknown code, or fields its code cannot take) is
  logged and left unsaid, and the instruction is queued all the same, so a notice is never dropped for a line the
  receiver cannot say.
- **An instruction repeated is not queued again** (`docs/bmo-window.md`, 「Quiet instruction」): one whose agent,
  room, publisher, kind, sort, events, run and words are those of a row still waiting, or of a row let go as
  failed within the instruction policy's `repeat_minutes`, writes nothing and is answered 201 with that row's id.
- **One marked `once`** is queued a single time for its `publisher` and `kind`: any row already written under the
  two, delivered or let go, is answered 201 with its id, whatever the words, room and agent of the call. It names
  both, else it is refused 400 `bad-request`, and it keeps its `kind` where it goes to a private room for a removed
  one.
- **A withdrawn instruction** that was handed or is gone is no refusal; it is simply no longer pending.

## The live talk

| Route | Body | Answers |
|---|---|---|
| `POST /rooms/{roomId}/live-talks` | `account`, `name` (the account's shown name), `since` (the moment the talk was switched on, epoch milliseconds), `tellsSounded?` (whether its listener tells `sounded`) | `talk`, the talk's name, `<roomId>-<since>`; `voices`, `[{key, name}]`, the print under the account's number and the voices claimed in its talks; `names`, the words the talk's hearing is to be told of, the most wanted first: the call names of the agent talked with, then those voices' names, a voice with no shown name left out, and no call names where the agency does not list its agents |
| `DELETE /rooms/{roomId}/live-talks` | `account`, `since` | nothing; the account's talk switched on then is let go, and no other |
| `POST /rooms/{roomId}/live-parts` | a form: `talk`, `part` (the `part` event of the voice engine's hearing stream, as JSON), `passing?` (words separated by commas), `lag?` (the milliseconds the caller held the event before this request), `cut?` (`{messageId, seconds}` as JSON, the agent's voice the part was said over) and one `file`, the part's sound | `messageId`, the message the part is kept as, or null where it left nothing; `speaker`, the name of the voice recognised, and `unknown`, the number of an unrecognised one, each or null; `withdrawn`, `[{messageId}]`, the lines of the talk's agent the part took back before they sounded |
| `PUT /rooms/{roomId}/live-parts/{messageId}/claim` | `asker`, as `POST /sends` takes it, `name?` | nothing; the voice that spoke the part is saved (`docs/messages.md`, 「Claiming a voice」) |
| `POST /rooms/{roomId}/live-sounds` | a form: `talk`, `sound` (the `sound` event of the voice engine's hearing stream, as JSON), `lag?` as a part's and one `file`, the sound | `messageId`, the message of kind `live-sound` the sound is kept as (`docs/messages.md`, 「Sounds」) |
| `PUT /rooms/{roomId}/live-hearing` | `talk`, `agoMs?` (how long before this call the speech began), `on`: true as speech begins (the hearing's `speaking`), false once every part of it is posted (its `speaking` false); a part or a sound told ends it too | `{}` |
| `POST /rooms/{roomId}/live-rests` | `talk`, `messageId`, a part of it told with more to come after which nobody has spoken (the hearing's `rested`) | `woke`, whether the talk's session was told to answer it |
| `PUT /rooms/{roomId}/live-lines/{messageId}/sounded` | `talk`, `agoMs?` (how long before this call the line began to sound), `playMs?` (how long the listener held its first sound before playing it) | `messageId`, `sentAt`, the moment the line is timed by from here on, and `stages`, null but for the first line that answers a part; `no-line` for no line the talk's agent said lately |
| `POST /rooms/{roomId}/talk-reports` | `asker`, as `POST /sends` takes it, `kind` (`ask`, `correction` or `cancel`), `content` | nothing; what the talk's own session hands its supervisor's working session, sent at once with the talk's lines. Refused to any other session (`not-talk-session`) and where the exchange is off (`exchange-off`) |

- **Who answers a talk is the supervisor's setting** (`liveAnswer`, `liveExchange`; `docs/messages.md`, 「The live
  talk」), read as the talk opens.
- **A talk is opened in a supervisor's own room, answered by that supervisor, or in the speaker's own private room or
  a shared room of one person and one supervisor whose one person is the speaker (`personAndSupervisor`), answered by
  the agent that speaks there**, 403 `not-own-room` anywhere else. It is checked there once and held by the running
  service.
- **A part is taken under the held talk of the room in the path,** and speaks as that talk's account; 404 `no-talk`
  where none is held, after which the caller opens the talk again. 500 `unkept` where the part was not kept.
- **A part is answered once it is in the room and handed to its agents,** with no answer of theirs waited on
  (`docs/messages.md`, 「The live talk」). A part of no words, or whose every word is among `passing` (case and
  punctuation aside), leaves nothing.
- **A claim is taken from the part's own supervisor in a working round of its own:** 403 `not-own-round` or
  `not-their-part` otherwise, 404 `no-part` for a part the running service no longer holds, 409 `unjudged` where the
  voice was not judged and 409 `not-saved` where it was not saved.

## Sends

| Route | Body or query | Answers |
|---|---|---|
| `POST /sends` | `asker` (`room?`, `via?`, `agentName?`, `began?`, `by?`, `session?`, `job`, `from?`), `tool`, `input`; the `say`, `photo`, `file`, `voice`, `sticker` and `talk` acts take an optional `replyTo`, the message in the room the send replies to; `photo` and `file` take an optional `ownerMessage` (「A photo send」) | `lines`, what the act said, and `refusal` where it ended in one; `handed`, the instruction's number, where it was handed to the room's supervisor. A `say` or `speak` of a working session into a room whose live talk another session answers is handed to that session (`docs/messages.md`, 「The live talk」) |
| `GET /rooms/{roomId}/send-verbs` | `via` | a page of the verbs of the road a send naming `via` goes out on in the room |
| `POST /rooms/{roomId}/words` | `account`, `name` (the account's shown name), `text`, `replyTo?`, `mentions?` (people the text names, each `{ offset, length, person }`: a span of `text` as written, in UTF-16 units, and the person's number; the spans are moved to the trimmed text, one that falls outside it or is empty is dropped, and the rest go to the room's chat services as the send's mentions), `quotedPassage?` (the part of the message `replyTo` names that the words quote, one passage; refused 400 `bad-request` without `replyTo`, a blank one is none; the row keeps it as `quotedPassage`, and a chat service that declares `quote` is handed it as the quote of its answer where it holds the message, any other has it put before the words as a block quote, one `> ` line to each line. More quotes than that one stand in `text` as block quotes of their own) | 201, `id`, the message kept |
| `POST /rooms/{roomId}/word-files` | a form: `account`, `name`, `text?` (the caption), `replyTo?`, up to ten `file` fields, and `voice?` (`true` to send the one file as a voice note) | `id`, `sent` (each `name`, `id`), `checking`, `failed` (each `name` and `reason`, a `FileUnsent` of `docs/codes.md`) |
| `POST /rooms/{roomId}/messages/{messageId}/forwards` | `to`, the room it is forwarded into; `account`, the account forwarding it, and `name?`, its shown name | 201, `room` and `id`, the copy kept there, its stored picture kept again under it |

- **A route that takes files sets no ceiling of its own** on a file's size, on how many files a form carries or
  on the body. `POST /rooms/{roomId}/word-files` reads their form as it arrives,
  each file written to the disk as its bytes come rather than held whole in memory (`docs/store.md`, 「The data
  root's folders」); `PUT /avatars/{kind}/{subject}` reads its one picture whole, since the picture is drawn anew.
  The one limit is the room's: **the largest file a room takes is the smallest `fileBytes` any chat service on its
  list of providers declares** (bmo-chat's `docs/contract.md`, the dialect's `limits`), and a room none of whose
  chat services declares one, a room on the record alone among them, takes a file of any size. A file past the
  room's limit is turned away by its name, and refused 413 `too-large` where no file of the form stood, its
  sentence naming the file, its size, the largest the room takes and the provider that declares it
  (`docs/codes.md`, `OwnerSendRefusal`). Every other route takes a body of words and reads at most two mebibytes of it; the chat services'
  hand-overs the base library serves are bound by no ceiling of the receiver's.
- **The console reads the limit before it sends:** each `Provider` on `GET /providers` carries the `fileBytes` its
  declaration gives, null where it declares none, and `GET /rooms/{roomId}/providers` answers the room's
  `fileLimit`, `{provider, bytes}`, the chat service whose limit is the smallest and that limit, or null where the
  room takes a file of any size.
- **`send-verbs`** answers what a send could do in the room, never what one provider declares: the road it reads is
  the one `POST /sends` chooses for the same `via`, the road `via` names where the room answers on it and the
  room's own road otherwise, and the road a send naming none goes out on where `via` is absent
  (`docs/receiver.md`, 「A room's chat providers」). So every `via` the room does not answer on, a provider it is
  not on among them, answers the room's own road's verbs. A room no road answers is refused 409 `conflict`. One
  provider's own verbs are its `can` on `GET /providers`.
- **`tool` and `input`:** `say`, `photo`, `file`, `voice`, `speak`, `brief`, `react`, `pin`, `sticker` and
  `random_draw`, each the arguments its tool takes (`docs/chat-mcp.md`), and `talk`, a spoken talk asked by its
  `voice`, its written `text` and its `spoken?` words. Any other tool is refused 400 `bad-request`. An act that
  holds no words (a picture or a file with no caption, a reaction, a pin, a sticker, a draw, a `brief`) goes out as
  the asker's agent, on the road the round names, only where that agent's round is working in the room `by` names and
  no job asks; `brief` is handled there alone, for the agent's own line, and is never handed. An act that holds
  words (`say`, `voice`, `speak`, a `photo` or `file` with a `caption`) asked in that round for a room the agent
  answers goes out at once as the agent's own line, and anywhere else it is handed; a spoken `talk` is always
  handed (`docs/voiced-notices.md`, 「An answer said aloud」). Every send not carried or refused is handed to the room's supervisor as a quiet instruction and
  nothing goes out (`docs/messages.md`, 「Words handed to the room's supervisor」). `from` names the command or
  unit the words came through, which the handed words carry.
- **A path an act names is judged by the account the asker's supervisor acts as**, the one rule every caller
  naming a path is held to (`docs/room-files.md`, 「Tools that take a path」): the folders this route answers for
  that account, and the whole machine for an account the relation store names a platform administrator. A send
  naming a path and no supervisor acts as no account and is refused `no-agent`. A path beyond the ground is answered in the `refusal` line with the one sentence, saying
  nothing of whether the file stands, and a supervisor the agency registers with no owner account is refused the
  send outright (`docs/codes.md`, `SupervisorRefusal`).
- **`began`** is the moment the asking round took its words, in epoch milliseconds. A send whose
  `began` is at or before its agent's reset point, the agency's as the receiver reads it then, is refused before
  anything else, its `refusal` (code `overtaken`, 409) telling the round to end (`docs/wake.md`,
  「An agent's reset」).
- **A quiet round sends nothing.** While a round of an agent works in a room that no room's words opened and that
  holds only agent-only rows, a send that agent asks into that room, of any act and from no job, is refused
  `quiet` (`docs/bmo-window.md`, 「Quiet instruction」). Words a push puts into its send make it a room's round.
- **A `say` that does not go straight out** is handed. With `reply`, asked from a round of another room,
  the room it is handed to is armed to relay its answer back once the round carrying it has sent its message
  (`docs/messages.md`, 「Words handed to the room's supervisor」).
- **A photo send** is one picture or several as one album: each `url` is a web address or a file under the data
  root, with an optional `label` drawn into it, and an optional `caption`. A web address goes as it stands for the
  road to fetch; a file goes from the disk it stands on, read only as the send carries it, and one with a label
  drawn into it goes as the drawn bytes. An address that is neither is refused before anything
  goes, and every picture that did not go is named with why. A picture kept in the room is filed under its
  message (`docs/pictures.md`, 「A picture an agent sent」). A picture another room keeps is refused unless
  `ownerMessage` names the owner's message in the asking round that asked for it or allowed it
  (`docs/room-files.md`, 「The owner's word」).
- **A file send** is one document, or several files as one album: each file a `path` on this machine and an
  optional `name`, with an optional `caption`. The files go to the verb the room's road declares, `document` for
  one file and `album` for several, each from the disk it stands on and read only as the send carries it
  (bmo-chat's `docs/protocol.md`, 「Files carried as parts」), never whole in the receiver's memory; a file a room's
  folder holds goes into another room only on the owner's word, named by `ownerMessage` as for a photo send, and a
  job sends none.
  A file past the largest the room takes (「A route that takes files」 above) is refused before anything goes, as
  is a voice note's. Each file that went is filed under its message (`docs/room-files.md`, 「Message files」).
- **A voice note** is an OGG/Opus file at `path`, with its `caption`, what it `said` and the `transcript` read out,
  sent as the chat protocol's `voice` kind from the disk it stands on; only its first bytes are read here, to tell
  it is OGG.
- An owner's file send is the form above.
- **An owner's voice note** is the same form with `voice` true: one `file` that is a sound. The room keeps it
  as one message under the policy's voice word and the caption beside it, its file the recording, and hands it to
  the room's other providers as the chat protocol's `voice` kind with the caption. A call with no file, more than
  one, or one that is no sound is refused 400 `bad-request`; a file past the largest the room takes is refused 413
  `too-large`.
- **An account's words** (`POST /rooms/{roomId}/words`, `POST /rooms/{roomId}/word-files`) are filed under the
  owner's sender for the owner's account and under the account's record identity for any other, under the name the
  call gives, and from there are kept, woken on and carried as any message, whether they are the owner's read off
  the sender (`docs/receiver.md`, 「Console rooms and accounts」, 「Words from the console」). On a messenger they go
  in the account's own messenger account where its person set one there and the service declares the mode, the
  owner's as anyone's; where there is no such way the words are not carried and the console is told the reason
  beside the message, never in the provider's own voice naming the account. Words from any account but its own in a private room are refused 403
  `private-room`, an `account` or `name` missing 400 `bad-request`, and a web unit that cannot say which account is
  the owner's 502 `upstream-failed`. Every one of these routes is the console
  relay's alone, under the console's token or a key holding `receiver/words:*` (`docs/receiver.md`, 「Who may call the receiver」), and refused 403
  `forbidden` under the receiver's own.
- **Words from the console** are archived in the room under a console number. A file past the largest the room takes is refused 413
  `too-large`; a `replyTo` the archive does not hold is refused 409.
- **Words the room kept are answered with their number.** `POST /rooms/{roomId}/words`
  answers the `id` the words stand under once the room has kept them, whatever follows: a wake of the agents they
  call for, or their carry to the room's other providers, that then fails is written to the service's log and never
  into the answer, and is not tried again. So a send the console repeats on a failure never puts the words into the
  room twice. A setting command among the owner's words is settled with the keep, and a failure in settling it is
  answered as any failure is.
- **A file the room kept is answered as sent.** `POST /rooms/{roomId}/word-files`
  keeps the files that stood as one message, the caption once on it and every file in the order the form gave
  them, and wakes the agents it calls for once, judged on the caption as a voice note is. Each file that stands in the room is answered under `sent` with that
  message's number whatever follows it: a wake of the agents it calls for, or its carry to the room's other
  providers, that then fails is written to the service's log and never into the answer, and is not tried again. So a
  send the console repeats on a failure never puts a second copy of a file into the room. A file past the room's
  limit is answered under `failed`, its `name` and the `reason`, a `FileUnsent` naming its kind, beside the files it
  did keep; a form whose message the room could not keep is refused as the keeping failed, and carries nothing.
- **The signed-in person's acts on a message** come through the console relay, which names the caller by
  `Owner-Key`, the login's user id, as a picture's setting does (`docs/pictures.md`, 「Profile pictures」), so a
  person acts only as themselves. The account an act is for is the `account` the call names, else
  the one `Owner-Key` names, and a call naming an account `Owner-Key` does not is refused 400 `bad-request`; in
  another account's private room every act is refused 403 `private-room`, a delete by one who governs the room
  among them. The
  caller's senders are those the web unit links to the user, and the caller acts under the one of them the room
  already holds, else the first. The record keeps each act as the agent-side acts are kept (`docs/messages.md`,
  「What an agent can send back」) under that number and tells `message.changed`. The act goes on in the caller's own
  voice, `human-reader` naming the caller's account, to the room's other providers wherever the message stands
  under a number of theirs: the owner's to each, and another caller's to each they set a messenger account on
  (`docs/receiver.md`, 「A person's messenger account」). The account is the caller's, whatever supervisors the room
  names. A provider that refuses the act in that voice is handed it again in the voice it answers the room by,
  still naming the caller's account, unless it reads the room in the owner's account alone, so a reaction or its
  removal reaches the room's chat service even where a person's account sends only words and files. On every other
  provider a member's act stands on the record alone. Where the act was carried, every provider that did not take
  it is named in the answer under `notCarried` and said in the service's log, and the act stands on the record all
  the same: the answer is still the message as it now stands, and the screen reads that row as it does for any act.
  A reaction is the caller's own, one to a reactor; a pin anyone signed in sets or takes off; an edit is the
  caller's on a message one of their senders said, and a delete the same, or on any message of a room the caller
  governs (`docs/receiver.md`, 「Who governs a room」); a sticker is a message of the caller's own, its kind
  `sticker`, carried as the caller's words are (`docs/receiver.md`, 「Console rooms and accounts」). A caller the
  relay names no user for, or whose user holds no sender, is refused 403 `no-caller`; a message the room does not
  keep 404 `message-unknown`; a deleted one 409 `message-deleted`; another person's message to edit, or to delete
  in a room the caller does not govern, 403 `message-forbidden`; an emoji the record's set does not hold
  400 `unknown-sticker`; a reaction with no emoji or an edit with no words 400 `bad-request`. The record's set is the policy's (`roads.toml`, `[record]`,
  `stickers`), and a road the sticker goes on picks its own sticker for the emoji.
- **A room's pinned messages** are the ones whose pin stands on the record, a deleted message none of them, newest
  pin first.
- **A forward** copies a message into another room: kept there under a console number as the forwarding
  account's, under the sender it speaks as (the owner's for the owner's account, its record identity for any other)
  and the `name` given, else the name that identity last went by, its words the message's own (a spoken line's
  without the voice mark), marked `forwardedFrom` with the room, the message and who said it, and carried to that
  room's providers as every kept message is, so it goes out on the room's own road. It wakes nobody. A message or a room the receiver does not hold is refused
  404 `not-found`, a forward that names no account or into the room it stands in 400 `bad-request`, a deleted message 409 `conflict`, and a
  forward out of or into another account's private room 403 `private-room`.

## Talks

| Route | Body | Answers |
|---|---|---|
| `POST /talks` | `topic`, `messages` (each `owner`, `text`), `said` | `answer`, or null where the agent said nothing |

- **A topic is the caller's:** `kind` names what it is about, `heading` is the paragraph the round opens on, and
  `fields` are the values that head carries. The receiver enumerates no kind; `item` and `document` are read as the
  talks they name, and any other kind is read from the heading and fields as given.
- **A talk that comes back with nothing is refused:** `conflict` with `busy` where the talk is being answered,
  `not-ready` where the default answerer's conversations do not stand, `conflict` with `resting` where the rest
  closes the default answerer's road — before any send goes out, or as the reason a send that went out failed —
  429 `limit` where its provider's limit is reached, and 503 `outage` where its provider is out. A send that was
  stopped, or that failed with the road open, comes back `unanswered`.

## Events and the live board

| Route | Body or query | Answers |
|---|---|---|
| `GET /events` | `after`, `run`, `kinds`, `roomId` | a server-sent stream |
| `POST /events` | `kind`, `data` | 204, the event published |
| `GET /live` | | the live board: `at`, `rounds`, `compacting`, `queued` |

- **The stream** opens with `event: run`, replays the ring of the last 500 events after the cursor, a reader
  naming no run being handed none and starting at the present, then the picture and each working round's present
  `run-progress`, then the typing marks, the presence known in the rooms and the loops that run, then sends each as an
  event
  named for its kind, a `: ping` comment every fifteen seconds, and `event: stopping` when the service stops on
  purpose.
- **What goes into the stream:** a message the receiver kept or wrote again — its words edited, its files filed
  under it, or the file a chat service's `gathering` promised failing — as `message.created`, a room's window
  opened or restarted as `window.opened`, a room's window for an agent closed as `window.closed`, carrying the room,
  the agent and the moment it closed, a verdict the receiver wrote of a round as `judgement.created`, carrying the
  room, the message it stands under or null, the stage, the verdict and its detail, a room whose registration was
  removed as `room.deleted`, a room whose messages and files were cleared as `room-cleared`, carrying `chatId`, a room that is another one now as `room-moved`, carrying `chatId`, the number it was
  under, and `toRoomId`, the one it is, an act the record kept on a message, a reaction, a pin, an edit or a delete, or a
  chat service's new read count of it, as `message.changed`, carrying the room and the message, the picture
  whenever it changes as `live.changed`, a typing mark as `typing` and a presence as `presence` (「Typing and
  presence」 below), and what `POST /events` says: `message.created`, `briefing.created` or `avatars.changed`.
- **`loop` says a supervisor's loop runs**, one event a room and supervisor, with no id and standing for a screen
  opened late: `chatId`, `messageId` null, `speaker` `{id: null, name}`, `on`, `since` and `movedAt` in epoch
  milliseconds; `here`, true where all the loop works on is this room's; `alone`, true where the room holds the
  supervisor and the person it serves and no one else; `state`, one of `thinking`, `writing`, `command`,
  `reading`, `editing`, `searching`, `web`, `tool` and `working`; `tokens`, what the loop wrote; and `work`,
  `{said: string | null, tools: [{name, text, state}]}`, only where `here` or `alone` is true and there is
  something to show, `state` null while a call runs (`docs/receiver.md`, 「The event stream」). A reader that does
  not read `alone` takes it as false.
- **A round's events name whose round it is.** Every event a conversation tells of its room's round — `run-started`,
  `run-progress`, `sent`, `run-failed` and `waited` among them — and the round as the picture holds it
  carry `speaker`, `{id, name}`: `name` is the registration name of the agent whose round it is, the default
  answerer's as much as any other agent's, and `id` is the number that agent's words are filed under in the room —
  the room's own identity for the default answerer, the number the room's road or the record gave any other
  agent — or null where the room gives it none. The speaker is read as each round begins, so an event told of a
  room no round has begun in yet carries none.
- **A round ends as one of `sent`, `skipped`, `waited`, `run-stopped`, `run-failed` or `run-cut`.** `run-cut` is a
  round whose send the agency lost or the rest cut before it ended, which the room's next round continues
  (`docs/bmo-window.md`, 「Quiet instruction」); it carries `cut`, `agency` or `rest`, and `detail`, what the round
  read of it. `run-failed` is a round that broke.
- **`run-progress` carries the working round's picture** as `progress`, with `chatId` and `messageId`, sent only
  where the picture changed (`docs/receiver.md`, 「The event stream」): its
  `phase`, `tool`, token counts and `spent`, its last `actions` with `droppedActions` and `droppedContext`, and
  `said`, the round's one progress line — `[{text, before}]` while the round stands at a step and `[]` where it
  stands at none, the line ending with the call it led — the words it wrote and then
  went on working, run into one line and cut at 240 characters, never its answer
  (`docs/receiver.md`, 「The event stream」) — and `thinking`, the last thinking block the run wrote, cut at the
  policy's ceiling, on a round working in the owner's private chat and null on every other
  (`docs/messages.md`, 「A working round's thinking」) — and `waitingOn`, what the send waits for while the agency
  holds its program back, as the agency's own reason code read off its session's `session.changed` (`server-concurrency`, a
  model server already serving all of its runs at once, among them), whatever the `phase`, and null once the
  agency says the wait cleared or a re-attachment reads the run waiting on nothing; a screen says a code it has
  words for and passes over one it has none for.

## Typing and presence

| Route | Body | Answers |
|---|---|---|
| `PUT /accounts/{account}/presence` | `state` (`online`, `away`, `offline`, or null), `lastSeenAt` (epoch milliseconds, or null) | 204 |
| `POST /rooms/{roomId}/typing` | `account`, `on` | 204; `private-room` (403) in another account's private room, `not-found` (404) for a room the receiver does not hold |

- **Nothing of either is filed,** wakes anybody, raises an unread count, moves a read mark or stands in a round
  (`docs/receiver.md`, 「Typing and presence」).
- **`PUT /accounts/{account}/presence`** holds the account's presence as the console tells it, one source among the
  account's; a `state` of null takes the console's word back.
- **`POST /rooms/{roomId}/typing`** holds the account's mark in the room for the base's six seconds unless told
  again, tells it on the stream, and hands it to the room's chat services as a `typing` send in the writer's own
  voice; a service that refuses is let go.
- **`typing` on the stream** carries `chatId`, `who`, `on` and `lastsMs` (the mark's life in milliseconds, null for
  the answerer's mark, which stands until told off); **`presence`** carries `chatId`, `who`, `state` (null where
  unknown) and `lastSeenAt`. Both carry `id` null: neither enters the ring nor is replayed, and what stands is
  handed after the replay as the stream opens.
- **`who`** is `{kind: "account", account}`, `{kind: "person", via, personId}` for a chat service's person linked to
  no account, or `{kind: "answerer"}` for the room's answerer, whose event carries the round's `speaker`.

## Hooks

| Route | Body | Answers |
|---|---|---|
| `POST /hooks/{point}` | the agency's `{point, ask}` | `answer` |
| `POST /warmer/ping?token=` | `consumerName`, `targetName`, `subjectName`, `kind?`, `dueAt`, `boundMs` | `outcome` (`warmed`, `busy`, `skipped` or `failed`), `code?`, `reason?` |

- **The points** are `room-title` (the room's title, or null), `typed-line` (the context a typed line goes on
  with, or null) and `road-verbs` (the verbs the road performs).
- **The warmer's ping** is one of the routes outside the bearer check, with the federation's; the token stands in the URL the receiver
  registered. Its body is the warmer's own published body, `kind` among it optional, and a `skipped` answer
  carries its code (`docs/codes.md`, 「SkipReason」), which the warmer requires of every skip.

## Federation

What another server of a federated room reaches (`docs/federation.md`). These stand outside the bearer check: each
but the first is answered only to a request signed with the asking server's key, and a server with no address
answers `federation-off`.

| Route | Takes | Answers |
|---|---|---|
| `GET /federation/v1/server` | | this server's signed key document |
| `PUT /federation/v1/events` | `events` | `kept`, how many were new and truly signed |
| `POST /federation/v1/rooms/{room}/missing` | `have`, the newest events the asker holds | `events` not among or before them, oldest first, and `more` |
| `POST /federation/v1/rooms/{room}/join` | `token`, or `join`, the signed join event | `prev` and `depth` the join follows, or the room's `events` |
| `GET /federation/v1/media/{hash}` | | the encrypted file's bytes |

A person's own federated rooms are made and come into behind the bearer, under the console relay's credential or
a key that holds a person's words, the `account` named being the one `Owner-Key` names.

| Route | Takes | Answers |
|---|---|---|
| `POST /federation/rooms` | `account`, `title` | `room`, the new room with the account its owner |
| `POST /federation/joins` | `account`, `code` | `room`, the room the code names, joined |
| `POST /rooms/{roomId}/federation/invites` | `by`, and `grants`, `hours` (24, at most 720) where given | `code`, `tokenId` and `expiresAt` |

A federated room's members and rights are read and changed under `/rooms/{roomId}/federation`. A change names
who makes it, as `by` or `Owner-Key`, is judged by the room's rules before it is signed and answers 204; a member
is named by its user id. An account taken out of the room (`DELETE /rooms/{roomId}/accounts/{account}`) leaves
it for every server; the owner cannot be taken out.

| Route under `/rooms/{roomId}/federation` | Takes | Does or answers |
|---|---|---|
| `GET` | | `room`, `server`, `owner`, `admins`, `members` (`user`, `name`, `server`, `sponsor`, `grants`, `permissions`), `settings`, `transfer`, `succession` (`claims`, `open`, `votes`, `voters`), `servers`, `behind` |
| `PUT /settings` | the settings to change | changes them; those of succession and history by the owner alone |
| `PUT`, `DELETE /admins/{user}` | | appoints or dismisses an admin |
| `PUT /grants/{user}` | `permissions` | the member holds those from now on |
| `POST /kicks` | `user` | puts the member out |
| `POST /leave` | | leaves |
| `DELETE /invites/{tokenId}` | | takes the code back, for its issuer, the owner or an admin |
| `POST /ownership` | `to` | offers the ownership |
| `POST /ownership/accept` | | takes it up |
| `POST /votes` | `candidate` | votes in an open succession |

## The voice briefing

| Route | Body | Answers |
|---|---|---|
| `GET /voice-briefing` | | `on` and `autoplay`, the two switches as they stand |
| `PUT /voice-briefing` | `on` or `autoplay`, exactly one, a boolean | `on` and `autoplay`, as they now stand |
| `POST /rooms/{roomId}/messages/{messageId}/reading` | `account?` | `state` (`making` or `ready`) and `briefingId`, the engine's briefing of the line's full reading, made from the line's own words |

- **The switches** are the whole briefing's and whether a summary plays by itself (`docs/voiced-notices.md`, 「The
  voice briefing」); each is on unless it was set off. A body naming neither switch, or both, or a value that is not
  a boolean, is refused 400 `one-switch`. `on` governs only the summaries the receiver speaks unasked: setting
  it to false asks the voice engine to stop every summary it holds, and no full reading; the answer waits on none
  of it, and a stop that failed is asked again until it is made.
- **A line's full reading** is made in the voice engine from the line's own words where none stands, or answered
  as it stands there, whichever way `on` stands. It answers at once with the engine's `briefingId` and `making`
  while the engine speaks it, or `ready` once it can be heard; no round writes a script. It is refused 409
  `voiceless` where the line's agent has no voice, 404 `not-found` where the message is no agent's line with
  words, 502 `unreachable` where no voice engine is configured or the engine did not answer, and 502 `untranslated`
  where the line could not be put into the agent's briefing language. The sound is
  the engine's: the console reads it there by the briefing's id. Making one writes a briefing the engine keeps
  for the room in the line's room, so another account's ask in a private room is refused 403 `private-room`.

## Handoffs

| Route | Body | Answers |
|---|---|---|
| `POST /handoffs/{sessionId}` | `reason`, `room?`, `cause?`, `by?`, `clean?`, `ask?` | 200 `path`, `bytes`: the handoff file the standing session wrote; 204 where there is no session to ask, it wrote nothing, was asked to start clean, or was not asked |

- **`sessionId` names the session asked about, as the agency names it:** the supervisor's name for its main
  session, its one session across rooms or its sessions of the rooms it keeps one in, and
  `<supervisor>@own-<room>` for the session of a room that keeps a program of its own (「Rooms」), which is
  asked in that room's own lane and answers that room alone, never the owner's private chat. A session id is read
  at its last `@`: what follows `own-` there is the room's number, a negative one among them.
- **The agency asks this before it opens a fresh session for an agent that had one** (`docs/unified-bmo.md`,
  「Replacing the session」). The receiver asks the agent's standing session — its one session, or the session of
  `room` where it keeps one in each room — for its handoff file as a replacement does, waited on until its send
  ends however long it takes, and keeps the file for the next fresh session's first send, which opens on it. The
  asking stands behind the agent's round: a round doing its own work between two of its sends is waited for,
  while one that itself waits on the agency for a send is not, since that send cannot end before the handoff is
  answered; and the agent's send is held while the handoff is asked, so words that arrive meanwhile, and words a failed
  round gave back, go to the fresh session's first send in their room. A session already in a send the receiver
  did not send is waited for: the receiver waits for that send's end on the agency's event stream and asks again,
  however long it takes. The handoff send answers `room`, carrying its block, and where none is named the
  room of a room's own session, else the agent's own room or the private room of the account owning it. `reason` names why a fresh session is coming, for the receiver's journal.
- **`clean: true` starts the fresh session clean.** The standing session is asked one send, the line `clean close`,
  in which it consolidates its brain and tells the brain it folds exactly as the handoff send does, and writes
  no handoff file and nothing else; it writes no owed situation note either. Nothing is kept for the fresh
  session: a note kept for it before is let go, and its first send opens on no handoff, no transcript and no word
  that nothing was recovered, even where the agency's state names the handoff lost, and the owner is told of no
  lost memory (`docs/unified-bmo.md`, 「Replacing the session」). The asking waits, stands in line and answers
  `stopping` as a handoff's does, and is answered 204. `clean` absent or false asks for the handoff.
- **`ask: false` asks no session at all.** The agency sends it where no standing program is left to ask, or where it
  made the handover itself, as it does for a room's own session: the receiver writes the room's line alone, at
  once, waiting on no round and no asking in line, and answers 204; with `clean: true` it also lets go whatever
  was kept for the fresh session and has its first send open on no note, as a clean asking does. `ask` absent
  or true asks.
- **A room is told of it in one line,** `session-handed-over`, kept in the record alone of one room and sent to no
  chat service (`docs/unified-bmo.md`, 「The room's line」). `cause`, one of the `HandoverCause` kinds
  (`docs/codes.md`), is the cause the line names, and a word that is none, or none given, names `other`; `by`,
  the account key of the person who asked, is named by the line where given. An asking of the agent's one
  session across rooms tells it once the asking is done, whether or not a standing session was there to ask
  and whether or not it wrote anything: in `room`, else the room of the round under way the asking stood behind,
  else the agent's own room or the private room of the account owning it. An asking with `ask: false` tells it for either kind of session: in `room`,
  else the agent's own room or the private room of the account owning it. An asking of a room's own session with `ask` true tells nothing, since the
  agency tells that handover with `ask: false` once it has made it. An asking answered by the handoff kept within
  `again_minutes`, and one made from inside the handoff under way, tell nothing. Nothing of the room's record is
  deleted or hidden.
- **The agency lets its record of the session go before it asks,** so the session's state names no generation
  while its program still stands. The receiver reads no generation to decide whether to ask: it asks the standing
  session, and the asking itself tells whether there was one to ask.
- **An asking never outlasts the service's stop.** However long it waits — in line, behind a round, on the
  handoff send — it is answered 503 `stopping` as the receiver is told to stop, so a stop never waits on it;
  the agency opens its fresh session without the handoff.
- **An asking while a handoff of the same agent is under way waits in line** behind it, and is then answered as
  an asking again within `again_minutes` is. One made while that handoff's own send waits on the agency comes
  from inside that send, which cannot end before it is answered, so it is answered 204 at once, and the
  handoff under way writes the note the fresh session opens on.
- **An asking within `again_minutes` of the last one asked** (`handover.toml`) does not reach the standing
  session: it answers 200 with the file that one kept where it is still kept, else 204, and the journal counts
  the askings in a row. A clean one answers 204 and keeps nothing for the fresh session all the same.
- **A failure to reach the agency** answers 502 `upstream-failed`, and tells no room.

## Handovers

| Route | Body | Answers |
|---|---|---|
| `POST /handovers/{agentName}` | `reason`, `room?`, `by?` | 202 `agentName`, `sessionReason` (`asked`): the agent's one session hands over once the agent is quiet |

- **A handover is asked for the agent's one session across its rooms** (`docs/unified-bmo.md`, 「Replacing the
  session」). The route writes the word to start that session afresh with the reason `asked` and answers at once;
  it waits on no send, so an agent may ask it of its own session from inside its own send. The session is
  replaced once the agent is quiet — at once where it is in no round, else as the round it is in ends — as every
  replacement is: the old session writes its handoff file, is ended, and the new session's first send opens on
  the note.
- **`reason`** is a non-empty sentence saying why, in the asker's words; an empty one is refused 400
  `bad-request`. The journal holds one line naming the agent and the reason, and the room's line names it.
- **The room is told once the replacement is made,** in one `session-handed-over` line with the cause `asked`, kept
  in the room's record alone and sent to no chat service (`docs/unified-bmo.md`, 「The room's line」): in `room`, a
  room number, where the asking names one, else the room of the round behind which the replacement is made, else
  the agent's own room or the private room of the account owning it. `by`, the account key of the person who asked, is the line's `by`; an asking that
  names none, as the `handoff` command's, names no one. A `room` the receiver holds no road for is refused 404
  `not-found`. A second asking before the replacement replaces the first's words, room and asker.
- **Only the session is replaced.** No message, file or minutes of any room is deleted or hidden.
- **An agent with no opened session** is given the word all the same, and its next send spends it in the one
  replacement. A second asking before that send writes the same word again, so one replacement answers both.
- **An agent the agency does not register** is refused 404 `not-found`, **one that keeps a session in each room**
  409 `conflict`, since a room's own session is the agency's to resume, and **a failure to reach the agency** 502
  `upstream-failed`.

## Kept lines

| Route | Body | Answers |
|---|---|---|
| `POST /lines/{agentName}` | `line` (a fixed line: its `code` and its fields) | 201 `room`, `messageId` (its number in the room's record, null where no sentence could be made of it) |

- **A line another unit composes, kept in a room's record alone.** The line is one a unit asks to be kept (the
  fixed lines that say so in `docs/codes.md`, `slept` alone today); any other, or one that does not read, is refused
  400 `bad-request`. It is kept as every record-only line is (`docs/voiced-notices.md`, 「Lines that stay fixed」): in
  the road's own voice, with the kind `fixed-line` and the line it was said from, the screens reading the room told,
  and nothing sent to any chat service, so no person is messaged and no session is woken.
- **The room is the agent's owner's private room:** the agent's own room on the record, where one was made for it
  (「Supervisors」), else the private room of the account that owns the agent; where that account keeps none, it
  is refused `private-room-missing`. An archived room, or one no road holds, keeps nothing and is
  answered 409 `conflict`; a road that fails is answered 502 `upstream-failed`.

## Rounds

| Route | Query | Answers |
|---|---|---|
| `GET /rounds/openings` | `room`, `rounds` (comma-separated; a round is named by the number its room had then) | a page of `{round, instructions}`, each instruction `id`, `sort`, `summary`, `createdAt` |
| `GET /rounds/openings/{instructionId}` | `room` | `id`, `text`: one quiet instruction whole |

## Supervisors

| Route | Body or query | Answers |
|---|---|---|
| `POST /supervisors` | `name`, `label`, `repository` (optional), `room`, and the road: `provider`, `model`, and `effort`, `thinking` and `answerTokens` (each optional), and `ownerAccount` (optional), the account it belongs to, or `ownerUnit` (optional), the organisation unit it is filed under | 201, `supervisor`, the agency's read of it, `brain`, what became of its brain, and `room` (`id`, `takenBack`, `said`) |
| `DELETE /supervisors/{supervisorName}` | `by`, `forgetBrain`, `force` | 204; `unknown-supervisor` (404), `seeded` (409), `default-answerer` (409), `running` (409), `action` (400) |
| `POST /supervisors/{supervisorName}/resets` | `conversation`, `person`, `dryRun`, `by` | the agency's answer to the reset as it came; `unknown-supervisor` (404) |
| `GET /supervisors/{supervisorName}/rooms` | | a page of `SupervisorRoom` (`id`, `title`, `named`, `alone`): the rooms it answers |
| `GET /supervisors/{supervisorName}/watches` | `chat` (optional), one room's alone | a page of `AnswerWatch` (`id`, `agent`, `chat`, `person`, `asked`, `awaited`, `why`, `then`, `madeAt`): the supervisor's standing answer watches, oldest first |
| `POST /supervisors/{supervisorName}/watches` | `chat`, `person`, the sender the awaited person's lines stand under, `asked`, `awaited`, `why` and `then`, none blank | 201, the `AnswerWatch`; `not-found` (404) for a room the receiver does not hold (`docs/wake.md`, 「Who reaches the session」) |
| `DELETE /supervisors/{supervisorName}/watches/{watchId}` | | `closed`, true; `not-found` (404) where the supervisor keeps no watch of that number |
| `GET /acting-account` | `supervisor`, the agent; `room` (optional), the room the call comes from | `supervisor`, `account`, the account the agent's verbs act as, `administrator`, whether the relation store names that account a platform administrator, `personalRound`, whether the round that agent carries now answers that account's own words and nobody else's, false where the room named is not the one a supervisor of one room is held to, `room`, the one room a supervisor of one room is held to and absent otherwise, and `folders`, the folders that are that account's own ground on this machine; `unknown-supervisor` (404), `no-agent` (409), `units-supervisor` (409), `no-owner-account` (409) |
| `GET /rooms/{roomId}/speaking` | `supervisor` (optional), one supervisor's rounds alone; `message` (optional), a message the rounds hold | `accounts`, the accounts of the people whose words the rounds carried in the room hold, or of who said the message, and `unknown`, whether some word is brought in from elsewhere, has no sender or is of a speaker linked to no account, or the message is held by no round, and `carried`, whether any round is carried there |
| `GET /acting-ground` | `supervisor`, the agent | `supervisor`, `subject`, the relation store's subject the agent's ground is judged as (`user:<account>` or `unit:<unit>`), `account` and `unit`, the one of them it acts as and null for the other, and `folders`, that ground's folders on this machine; `unknown-supervisor` (404), `no-agent` (409), `no-owner-account` (409) |
| `GET /default-answerer` | | `supervisor`, the platform's own BMO, the agent the configuration names |

- **Every supervisor is alike to the receiver.** Its rounds are the same rounds (`docs/wake.md`); what tells one from another is its own row at the
  agency and the rooms that name it here.
- **A room names the supervisors that answer it,** the room's `supervisors`. A room that names none is answered by
  the supervisor the user it is a one-to-one with owns, where one stands, and otherwise by the default answerer;
  a room is added naming none, so the default answerer is also the supervisor a new room gets. The list holds
  each name once and carries no order: it is read by name. `POST /rooms/{roomId}/supervisors` names one more
  supervisor, one the agency registers, and a name the room names already leaves the list as it stands;
  `DELETE /rooms/{roomId}/supervisors/{supervisorName}` takes one name off, and a name the room does not name
  leaves the list as it stands; neither touches a name it does not name. These two are how an agent changes
  the list. `PUT /rooms/{roomId}/supervisors` writes the whole list, each name one the agency registers, and is
  the console's alone: no hosted tool offers it. A list left empty hands the room back to the supervisor its
  user owns where one stands, and otherwise to the default answerer. Each of the three is a write on the room,
  refused `private-room` in another account's private room, whose own account alone changes its list, and in a
  sealed one. In a room added `avatar` the list is also the whole of who its words may wake there: the member's
  call of their own supervisor reaches no supervisor outside the list, and an empty list is that setting left
  unset (`docs/wake.md`, 「Who reaches the session」).
- **The account an agent's verbs act as** (`GET /acting-account`) is the account the agency registers as the
  named supervisor's owner, its `ownerAccount`, or the named agent's where it is no supervisor, and never
  another's: a supervisor the agency registers with no owner
  account is refused, not handed some other account to act as. One it files under an organisation unit and no
  account is refused 409 `units-supervisor` (it is its unit's, which no account stands for, and never the
  platform's), and one it registers with neither an owner account nor a unit 409 `no-owner-account`. A call
  naming no agent acts as no account and is refused 409 `no-agent`: it is called from an agent's own round.
  `administrator` is the relation store's answer for that account (`admin` on `platform:root`), never a header
  the caller sets. A supervisor the agency does not register is
  refused 404 `unknown-supervisor`. The agent verbs act as the account the route answers on every route they ask
  (`docs/verbs.md`).
- **A supervisor of one room** (the agency's `boundRoom`) is held to that room everywhere the receiver answers for
  it (`docs/wake.md`, 「A supervisor of one room」). `GET /acting-account` answers its `room`, which it leaves out for any
  other agent, `administrator` false whatever its owner is, and in `folders` that room's three alone, which
  `GET /acting-ground` and the reach of a path answer too. It reads no other room's messages. Seating it in another
  room or in a new one, a watch on another room, an instruction naming another room and an answer asked back from
  its room to another are refused `room-bound` (409), and its send to another room answers the same refusal in
  words. Its removal takes its rows of rooms turned off, windows and watches with it.
- **The folders that are an account's own ground** (`folders`) are answered for every account, a platform
  administrator's as any other's. They are what the agency answers of the account, its isolation home and the work folder of every
  agent whose owner account it is (its `GET /person-ground/{ownerAccount}`), and beside them the three folders of
  every room the account stands in here, its kept files, its pictures and its outbox, each named by the room's
  number. A folder is answered whether or not it stands yet: the ground says where the account's work may stand.
  A unit opening a path a caller names hands these to the one opening of bmo-app-transport (`Ground`) and judges
  the path by nothing of its own (the agency's `docs/account-isolation.md`, 「A hosted entry's path」).
- **Whose ground an agent stands on** (`GET /acting-ground`) is read the same way for every agent, and no agent
  keeps the machine whole. A supervisor or an agent the agency registers with an owner account stands on that
  account's ground, the folders above. One it files under an organisation unit stands on the unit's: the work
  folder of every agent the unit owns (the agency's `GET /unit-ground/{unit}`), then the three folders of every
  room that names the agent. A name the agency registers as no agent is a worker, and the job running on it now
  stands on the ground of the account its run acts as, the one the agency hands the run itself: the folders the
  agency answers for the run (its `GET /run-ground/{worker}`, that account's ground with the worker's own work and
  workbench folders), then the rest of that account's ground here; a worker no job runs on is refused 404
  `unknown-supervisor`. `subject` is what a unit asks the relation store with, so which nodes and records the
  agent reaches is the store's answer for that account or unit.
- **`personalRound` says whether the round a supervisor carries now answers one person's own words,** the ground a
  tool of that person's own data acts on. It is read off the round the receiver is carrying for the named supervisor
  at the moment it answers.
  - A call naming its `room` is judged by the rounds carried in that room alone: true where there is at least one
    and every one of them is the account's own, whatever other rooms carry and whatever is typed into the program.
    A call naming none is judged by every round the supervisor carries, as below.
  - Where the round holds people's words, it is that account's own only where every one of them is of that person, by
    whichever of his sender numbers the web unit links to the account, in a private room and in a group alike. A
    speaker the web unit links to no account is somebody else, and a web unit answering nothing links nothing. A
    people's word the record gives no sender number to names a speaker no account answers for, so it is somebody
    else's too, and the round is nobody's own whatever else it holds.
  - Where it holds no person's words, a notice, a quiet instruction or an agent's line, it is his own only where the
    room is his own private room.
  - A round holding an answer relayed out of another room, or a line the record keeps under another agent's name, is
    nobody's own in any room, for its words came across from somewhere else. So is a round whose lines' agents the
    record could not answer for, whether the answer never came or a row it keeps as an agent's line gave back no
    name: whose each line is stays unsettled, and an unsettled round is nobody's own rather than one person's.
  - Words taken into the round while it works join its record as they are taken, before they can reach the round, so
    no call reads a round already holding another person's words as one person's own. Nothing leaves the record
    before the round ends, so a round that once held another's words is nobody's own to its end. A push the round
    refused, or that never went in at all, leaves the record closed the same way.
  - A console talk is one person's own words in his own room, and is carried as his round.
- **A line typed straight into the supervisor's program is the typist's own round while the program is on it.**
  The receiver asks the agency afresh on every call (its `GET /supervisors/{supervisorName}/typed-line`), which
  reads the line off the program's record and its pane: open from the typed line until the send ends, is cut off
  or its program is gone, and never for words the system put into the program. `personalRound` answers true for it only where
  the agency names the account acting as the one that alone reaches the pane, and no room's own program of the
  supervisor carries a round at the same time; a round the receiver carries into the same program must be that
  account's own as well. A typist the agency names no account for opens nothing, and an agency that does not
  answer reads as no typed line.
- **The session's own sends are recorded only from the words pushed into them:** a consolidation, the warmer's
  touch and a situation note's send answer false until a push puts words in, and from then on hold the record those
  words make in their room, judged as a round's is.
- **A round the receiver does not carry answers false:** a handoff, a voice briefing and a line read aloud. A supervisor carrying no round now, typed or
  carried, answers false, and so does the same supervisor to another receiver process than the one carrying the
  round, which holds no record of it.
- **Every answer carries `personalRound`,** and every supervisor is judged the same way for the account it acts
  as; nothing here is a platform administrator's alone.
- **The default answerer is the platform's own BMO,** the agent the receiver's configuration names, which no route
  moves: the one that answers every room
  naming none that is no user's own private chat, and every such chat whose user owns no awake supervisor; it
  says the system's own lines there, takes the console's talks, the warmer's touch and a line typed into its
  program, and is told the owner's facts in his private room (`docs/wake.md`, 「Who reaches the
  session」). Another supervisor answers a room by being named there or by its messenger account carrying it.
- **Adding a supervisor writes both halves at once.** The receiver writes its console room, its number there, the
  room's one provider, the record, and the room's `supervisors`, naming it alone; the supervisor's half is the
  agency's `POST /supervisors`, and its gate options are copied from the default answerer's as they stand. What a
  name may be is the agency's to say. A field the agency refuses comes back as the refusal of that field (`name`,
  `label`, `provider`, `model`, `repository`; a name the agency holds already as `name-taken`; any other as
  `upstream-failed`). A name the agency registers already is refused `name-taken` before anything is written, and
  so is a name whose room the record keeps as another account's private room, which stays that account's. With
  `ownerAccount` the room is kept on its record as that account's private room from the start. A call whose
  `Owner-Key` names an account other than `ownerAccount` adds it only where that caller holds `admin` on
  `receiver/person:<ownerAccount>` (`docs/receiver.md`, 「Who may do what」), else 403 `not-owners-account` before
  anything is written; a call naming no caller is the deployment's own and is not judged. With
  `ownerUnit` the
  agency files the supervisor under that unit, and its room is no one's private room; whether the caller may file
  under the unit is judged by the console before it calls, the unit's heads alone, so the receiver passes the unit on
  as the console sends it.
- **Its road is added with it, in one ask.** A supervisor stands on one road: `provider` and `model`, with
  `effort` (a level of the reasoning policy), `thinking` (`on` or `off`) and `answerTokens` (the answer ceiling,
  on the registry's provider) where the console names them, each left to the provider's own where it does not.
  The receiver hands the road to the agency's add as it came, and the agency judges it as a road is judged and
  writes the row with it; a road it refuses, an effort the model does not take among them, comes back as
  `provider`. A supervisor holds no provider order: the add reads no `order` and no `quotaShare`, and a
  body naming either is added without it.
- **`repository` names the repository** the supervisor's items go to, where it names one: a repository the agency
  does not hold (`GET /repositories`) is refused as `repository` before anything is written.
- **Removing a supervisor asks the agency for its half and takes the receiver's.** Before it asks the agency
  anything, the receiver reads the supervisor (`GET /supervisors/{supervisorName}`): one the agency does not
  register is refused `unknown-supervisor`, one the deployment seeds `seeded` with its `label`, and the
  platform's own BMO, the agent the configuration names, `default-answerer` with its `label`. It then asks the agency's
  `DELETE /supervisors/{supervisorName}` with `rooms`, every room that names it, read there as rooms it shares so
  each keeps its record, and `forgetBrain` and `force` as the console gave them; the agency's `running` comes back
  as `running` with the `label`. Once the agency has taken its half, the receiver lets go of every number it gave
  the supervisor that no kept message is filed under, with its picture, and of every room's naming of it; a room left naming none is
  the default answerer's.
- **A reset is the agency's, with the rooms the receiver names.** `POST /supervisors/{supervisorName}/resets`
  hands the agency's reset (the agency's `docs/supervisors.md`, 「Starting it afresh」) `conversation`, `person`,
  `dryRun` and `by` as they came, with `alone`, the rooms that name the supervisor alone, and `shared`, those that
  name it beside another; a room that names none is handed in neither list, so its record stays whole. The
  agency's answer is the route's, and a body it refuses comes back as `bad-request` with the agency's sentence.
- **A `SupervisorRoom`** is a room the supervisor answers: `id`, `title` (or null), `named`, true where the room
  names it and false where it answers as the default answerer of a room naming none, and `alone`, whether it
  answers there alone.

## The chat services

The receiving side of bmo-chat's protocol (`docs/protocol.md`), served through `bmo-chat-client` under `/chat`, so
a provider's base address names that prefix. Every route here is the protocol's and its `openapi/receiver.json`
states it; it is repeated here only so one document holds every route the receiver serves.

| Route | What a provider does |
|---|---|
| `PUT /chat/rooms/{roomId}/messages/{messageId}` | hands over a message, live, edited or read back; one handed over with a `line` (bmo-chat's `docs/contract.md`, 「Lines」), live or read back, is kept as kind `fixed-line` with the line's `code` and `fields` as they came, beside its words (「Messages」); one whose query names `accountId` was read through that person's messenger account, and is taken and kept as theirs, or not taken, as `docs/receiver.md`, 「A room read through a person's account」 says |
| `PATCH /chat/rooms/{roomId}/messages/{messageId}` | hands over the files a gathering message promised |
| `GET /chat/rooms/{roomId}` | asks the room as the receiver holds it; `read` is true for a room added on the asking provider and still on its list, and false for every other room (`docs/receiver.md`, 「A read-only room」); `listened` is the room's own, as a `Room` answers it (「Rooms」); the answer is read off what the receiver holds, and no chat service is asked for it (`docs/receiver.md`, 「What is kept for a moment」) |
| `GET /chat/rooms` | asks the rooms whose past it may read back |
| `GET /chat/accounts` | asks every person messenger account the asking provider is to read, a page in ascending order of account: everyone who set an account on it, each with the way they set it and the rooms of theirs the receiver holds (`docs/receiver.md`, 「A person's messenger account」) |
| `GET /chat/accounts/{accountId}` | asks whether the asking provider is to read that person's messenger account, answered with the way they set it and the rooms of theirs the receiver asks read, or refused `not-found` where it asks nothing of the account (`docs/receiver.md`, 「A person's messenger account」); a unit reading a service on a person's node that is no chat service (bmo-web's `docs/accounts.md`, 「Node services」) asks it the same way under that service's key, answered with the node the person chose for it |
| `GET /chat/accounts/{accountId}/own-node` | asks for the node a person's own PC stands as, for the asking provider's look on their own sign-in alone, reading nothing of their chats: the machine their account is bound to at the web unit where they set no account on that provider, refused `not-found` where they set one, are bound to none or left (docs/receiver.md, 「A person's messenger account」) |
| `POST /chat/room-moves` | tells that a chat has another number than the one the receiver may hold it under (bmo-chat's `docs/contract.md`, 「A room given another number」); the receiver keeps the move and carries it out beside the answer (「Rooms given another number」) |
| `POST /chat/avatar-changes` | tells of kept profile pictures that changed; the receiver takes each subject named from the provider's avatar routes before it answers (`docs/pictures.md`, 「Profile pictures」) |
| `POST /chat/reaction-changes` | tells one message's reactions as the platform shows them now |
| `POST /chat/deletions` | tells of messages of one room deleted on the platform |
| `POST /chat/typing-marks` | tells that a person is writing in a room, or has stopped; the receiver holds the mark and tells it on the stream, and passes over one about a room it holds nothing of or whose chosen list does not name the service, answering each as taken (「Typing and presence」) |
| `POST /chat/presence-changes` | tells whether people are reachable; the receiver holds each person's presence and tells it on the stream in the rooms the person stands in, and passes over a person it holds in no room, answering the change as taken (「Typing and presence」) |
| `POST /chat/read-changes` | tells how many people other than each message's sender have read messages of a room; the receiver keeps each service's newest count beside the message, found by the number the service gave its copy where it was carried there, passes over a message it does not hold, and tells each changed one as `message.changed` (`docs/messages.md`, 「Read counts」) |

The receiver serves the protocol's shapes as `bmo-chat-client` defines them: the client is the published one, and
the receiver holds no hand-written copy of them. What differs between providers is read from what each declares.

## Calls the receiver makes

Each call goes to the serving unit's published client, at the configured base address with that unit's token. The
receiver's ports are its own vocabulary; where an upstream publishes a client, that client is the one the port
calls, and where an upstream has not fixed a part, the gap is stated in `docs/boundary-api.md`, 「Contract gaps」,
and in this repository's delivery report.

| Unit | What the receiver reaches it for |
|---|---|
| the agency | supervisors, roles and repositories, sessions and their sends, events and hooks, the rest and whether a supervisor's road answers through it, a room's holdings, the supervisors added and removed, a supervisor's reset, a run's log, a room forgotten, a session's loaded documents, the deployment's documents |
| bmo-job | the questions the owner answers in his chat, the queue moved |
| the gate | the brain's index, a room's judgements, a new supervisor's gate options |
| the brain | the agent's brain, a session's fold reported |
| the web unit | a sender's user, a user's senders, a fixed line rendered |
| the cache warmer | the consumer and its one target, the chat touch |
| each chat service | every provider route of the protocol, through `bmo-chat-client`, its avatar routes among them for the profile pictures the receiver keeps and serves |

A call is offered again only where the connection was refused, every two seconds until the unit listens; a call
that reached a listener is never offered again, and nothing bounds how long a unit takes to answer. A call on the
brain is offered once, a refused connection ending it (`docs/boundary-api.md`, 「The brain」).
