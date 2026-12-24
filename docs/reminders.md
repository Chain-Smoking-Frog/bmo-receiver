# Reminders and watches

A promise to act at a time or once something happens is a memory with a `schedule` in the agent's brain, which
keeps it and wakes the agent through `POST /instructions` (the brain's `docs/design.md`, 「Schedules」). The wait tool
is for the check of a command and for a short wait inside the work under way: a reminder of it wakes an agent in its
room at a moment, a watch once a check holds, and neither the receiver nor the brain holds one. Each is a call of the wait tool, `wait`, under `tools/wait/`, that bmo-cli's `bmo use`
runs on its own (bmo-cli's `docs/api.md`, 「The tool verb」): the call waits for its moment or its condition, and
its end wakes the agent through the receiver with what the call answered and the memory the agent gave it to
carry. The receiver keeps no reminder table, serves no reminder route, and its send tool holds no reminder entry.

## The wait tool

The tool host places it and serves its one entry to every session whose role holds `room.tools`, beside the
send tool's (`docs/chat-mcp.md`). A session reaches it through the toolbook and `bmo use`, not by name.

- **`bmo/wait`**: waits `seconds`, or until the moment `until` names (a date and time with its offset from UTC,
  in RFC 3339), and answers with the `note` it was given: the note on its first line, the moment it waited until
  after it. Exactly one of `seconds` and `until` is given; a moment already past is answered at once.
- **A watch is the same entry with `check`:** it runs the shell command at once and then `every` seconds after
  each run ends (60 where none is given), and answers once a run of it ends with 0: the `note` on its first line,
  then how many runs it took and what the last run wrote, cut to its last 2,000 characters. Each run is waited on
  until it exits, however long it takes, and nothing but the check holding or the call being stopped ends a
  watch. An agent that wants to hear at a moment whether the check has held by then sets a reminder for that
  moment beside the watch. A call naming `check` with `seconds` or `until` is refused, and so is one naming
  `every` without it.
- **It is reached by `act`,** since its check is a command of the caller's where one is named. It is declared
  unbounded: the host sets no limit on a call of it. The unit `bmo use --async` runs the call in ends it as
  bmo-cli's document states. It carries a manual, which `bmo use <tool> --describe` answers whole.
- **A check runs as a call of the tool does:** in the tool's placed folder, with the tool host's clean
  environment, so it names what it reads by absolute paths.
- **The tool reads nothing of the round.** The room and the agent the end wakes are the ones `bmo use` was given or
  read from the line's variables, and the memory is the `--memory` it was given.

## Setting one

- **A reminder** is `bmo use bmo/wait --async` with `seconds` or `until`, the `note`, and `--memory` saying what
  the agent meant to do then. It names no span however far away its moment is: the call runs until the moment
  comes or someone stops it, whether the tool host keeps it (the pocket unit's `docs/api.md`, `POST /use`) or the
  caller's own unit does (bmo-cli's `docs/api.md`, 「The caller's own unit」).
- **A watch** is `bmo use bmo/wait --async` with the `check`, the `note`, and `every` as it needs.
- **A wait on a person's answer in a room is the answer watch** (`bmo/answer_watch_open`, `docs/chat-mcp.md`,
  「The rooms tool」), not a `check`.
- **Either names its room and its agent,** `--room` and `--agent`. A session that spans several rooms carries no
  room of its round in its shell, so a call naming none is kept with no room: the receiver queues its wake in the owner's
  private chat, and the console's list of what waits for a room stands it there rather than under the room it was
  for.
- **A repeating reminder** is one reminder at a time: the round its end opens sets the next.
- **Cancelling one** is stopping its unit, `bmo-use-<id>` as `bmo use --async` answered it; the stop is that
  unit's end, and its last word wakes the agent with the failure, so the agent learns the wait is gone.

## A wait across the tool host's restart

- **A call of the wait never holds the tool host's stop.** Its entry is `ends_at_stop` (the pocket unit's
  `docs/api.md`, 「The manifest」): a deployment of the tool host waits for no wait to end before its flip, and the
  stop ends every call of it as it begins.
- **A call the tool host keeps is taken up again at its next start,** its entry being `idempotent` too: the stop
  wakes nobody, and the call runs again from its record under the same id, handed `first_asked_at`.
- **`seconds` count from the first asking,** and a moment past by then is answered at once. A watch runs its check
  at once and counts its runs from 1 again.
- **A call whose session has expired by then is cancelled,** and the agent is woken with that.

## Its end wakes the agent in its room

- **The end is an instruction,** `POST /instructions` with the sort `use-ended` and the call's answer as a fact,
  for the agent in the room `bmo use` names. Queued with no kind and as a room reply, it opens the agent's round there
  at once, on a session past its cache lifetime too, which that round replaces (`docs/wake.md`, 「Quiet
  instructions」), and at the instruction pass's next tick at the latest (`docs/bmo-window.md`, 「Quiet instruction」). The agent looks at how things stand
  and writes what the room hears then, in that room's manner, or says nothing where nothing needs saying.
- **The wake is kept until it is taken:** once the instruction stands in the receiver's instruction table it
  survives a restart until the room's session takes it.
