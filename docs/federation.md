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
