# Federated rooms

A federated room has no host server: each member server holds the room's signed events and answers the same
room from the same events.

- `crates/federation` holds the rules every server must answer alike, with no IO, clock or randomness.
- A server is named by its console's public address without the scheme; a person is `@<account>:<server>`, a
  supervisor `@<name>-agent:<server>`.
- Signed bytes are canonical JSON: keys sorted, no white space, integers alone. Each signature names its
  purpose.
- An event points at the events before it and those that allow it. Its id is the hash of its body, and the
  room's id is the create event's.
- A server has an ed25519 signing key and an x25519 sealing key. A create and a join carry them into the room,
  and a change is signed with the key it replaces.
- An invite token is signed by the issuer's server, travels in a code with member server addresses, and is
  taken in by a member server's countersignature on the join.
- A request between servers is signed over its method, path, origin, destination and body.
- A room's state comes out of its set of events alone: they stand in `prev` order, concurrent ones by power
  event, role and id, and each counts where the state of the counting events before it permits it.
- Removal is strong: a removal takes back its target's concurrent events that rest on what it takes, and a
  removal does not take back another.
- The owner stands above the admins. Ownership moves by a transfer its receiver accepts, or by a succession
  that a majority of the voters claims and that any unseen event of the owner cancels.
- Messages are end-to-end encrypted. An epoch_key event seals one key to the sealing key of each server in the
  room; a server draws the next one when the servers change, and hands earlier keys to a server without them
  where the room shows its history. A message is bound to its room, sender and epoch, and each file has its
  own key.
- Servers reach each other at `https://<server name>/api/federation/v1/…`, which the console passes on to the
  receiver's `/federation/v1/…`, the path a request is signed over. Only public addresses are called.
- A server keeps every truly signed event, whether or not it counts now, so that servers come to hold the same
  events. It sends the events it writes to each other server of the room, waiting twice as long after each
  failure, to an hour, and asks for what follows its newest events once a server answers again.
- Its keys are files under the data root's `federation` folder. `bmo-receiver federation rotate-key` makes new
  ones; each room is told under the key it knows, and the replaced keys are kept.
- A federated room is a room of the record on the `federation` road alone. A message kept in it is encrypted and
  written as its author's event; another server's event is opened and kept as words that arrived in the room, its
  author standing under a number of the record. A deletion here is a redaction there, and a removal that arrives
  late takes its sender's messages out.
- A server that takes a join in draws the next key at once, so the newcomer reads what the room shows it.
- A code names the room, the token and up to three of its servers; any of them takes the join.
- The console passes on `/api/federation/v1/…` alone; a person's own `/federation/…` routes are the relay's.
- An account that makes or comes into a room brings the supervisor it owns where the room's settings and its
  grants allow, and the room here names it. Another server's supervisor wakes nobody unless the room's
  supervisors answer each other. Past the room's count of ten minutes a supervisor's words stay on its server,
  and without `supervisor_tools` it sends nothing but its own line to the room its round works in.
- A change to the room is an event judged by the same rules before it is signed. What it leaves to do on a
  server, a title, an account or a supervisor to take out of the kept room, is done from the events.
- A server's voters claim where the owner sent no event for the room's wait, and close a succession that has
  stood its period.
