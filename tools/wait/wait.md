# bmo/wait

A reminder or a watch: the call waits for a moment, or runs a shell check until it exits 0, then answers with your
note. Run it with `bmo use --async` so the round goes on and the call's end wakes you in the room with the note and
the memory you gave it.

Name the room the wake is for with `--room <room>` and yourself with `--agent <name>`. A call that names no room,
from a shell that carries no round room, is kept with no room: its wake goes to the private room of your agent's owner account, and the
console cannot show it under the room it was for.

A deployment of the tool host ends every wait as it restarts, and you are woken with the failure saying the host
stopped: set the same reminder or watch again.

## Arguments

- `note` (required): what the answer says when the wait is over or the check holds.
- Exactly one of:
  - `seconds`: how many seconds to wait.
  - `until`: the moment to wait until, a date and time with its offset from UTC, such as
    `2026-10-24T09:00:00+09:00`. A moment already past is answered at once.
  - `check`: the shell command of a watch, run through `sh -c` at once and then again after each run. It holds when
    it exits 0. Use absolute paths: it does not run in your working directory.
- `every`: seconds from one run of the check ending to the next starting; only with `check`; default: 60. Each run
  is waited on until it exits, however long it takes.

## Examples

Remind yourself in ten minutes, in this room:

    bmo use bmo/wait --async --room <chat id> --agent <your name> --memory "They asked to be told before lunch" --json '{"seconds": 600, "note": "Ask whether the build finished"}'

A moment days away is set the same way; nothing but the moment or a stop ends the wait:

    bmo use bmo/wait --async --room <chat id> --agent <your name> --json '{"until": "2026-10-26T09:00:00+09:00", "note": "The meeting starts in an hour"}'

Wake when a file appears, checking every minute:

    bmo use bmo/wait --async --room <chat id> --agent <your name> --json '{"check": "test -e /path/to/done", "every": 60, "note": "The export is done"}'

## The answer

- A wait answers its note on the first line, then `waited until <moment>`.
- A watch answers its note on the first line, then `the check held on run <n>; it wrote` and the last 2000
  characters of what the check wrote. A watch ends only when its check holds or it is stopped; to hear at a moment
  whether it has held by then, set a reminder for that moment beside it.
- The wake comes once, in the room `bmo use` names or the round's own. To repeat, set the next one when it wakes you.
- To cancel, stop the unit `bmo use --async` answered: `systemctl --user stop bmo-use-<id>`. Its stop wakes you once
  more, saying the call failed.

## Refusals

An answer with `isError: true` is a refusal; its text says why, and nothing waits.

| Refusal | What to do |
|---|---|
| `give seconds or until`, `give seconds or until, not both`, `give check or seconds or until, not both` | Pass exactly one of `seconds`, `until` and `check`. |
| `every goes with check` | Leave `every` out, or pass `check` with it. |
| `until is not a date and time with its offset from UTC ...` | Write `until` as `YYYY-MM-DDTHH:MM:SS+HH:MM`. |
| `<n> seconds is past any clock` | Pass a smaller `seconds`, or `until`. |
| `check names no command` | Pass the command in `check`. |
| `ERROR: the check could not be started ...` or `... could not be read ...` | Fix the command so `sh -c` runs it, and set the watch again. |
| `ERROR: invalid arguments: ...` | Fix the argument it names and call again. |

## Work longer than moments

- Your reply ends the run: never do minutes-long work inline while the room waits for it.
- Say nothing in the room while work runs. Your words reach the room only as your round's message: answer first
  in a few words saying what you will do, put the work behind the reply, end the reply, and say what came of it
  when the work wakes you.
- Put the work behind the reply in one of four ways:
  1. A command, a script or a look on another machine you run yourself: start it apart with its output written to
     a log, then set this tool with a `check` on that log, through `bmo use --async`. It wakes you after your round,
     after a fold and after a fresh session, in the room it was asked in.
  2. A hosted tool that takes longer than moments: call it with `bmo use <tool> --async`; its end wakes you the
     same way.
  3. Work that ends within your session: a shell command or a subagent of your own program put in its own
     background. Its end wakes you in the room it started in. A fresh session, your program's end or a stop of your
     round loses it, and the room is told once that it was lost, so anything that must outlive your session goes the
     first way.
  4. Work whose result is code or a document: a job item.
- Every `--async` call names `--room`, the room the work is for, and `--agent`, your own name. A call without them
  wakes you outside the room it was asked in.
- A background task's wake that lands inside a round opened for something else is not answered there: answer it in the
  round it opens. The wake reaches its own room as a round of its own. A round opened by a wake alone reaches no
  room: answer it in one line.
- Never wait by a `pgrep -f` or `pkill -f` pattern your own command line also holds: the loop matches itself and
  never ends. Wait on your own command's output file or its process id (`$!`), with a bound.
- A line for another BMO goes with `bmo use bmo/relay --async`: tell the room in one line that it was handed over,
  and answer now. Its answer comes back as a wake, and you carry it to the room it was asked in.

## Promises

- A promise to act once something happens ("I will tell you when it is done") is kept only where something wakes
  you when it happens: this tool's wait or watch, an item's event, or the end of a `bmo use … --async` call. Where
  nothing will wake you, do not make the promise.
- A promise about how you act from now on is made only in a run that writes it down in that same run: a note on
  the item (`job_note_add`) or a rewrite of its brief where every launch must read it, a new item for work to do
  later, or a memory, with the situation that brings it back and the condition that ends it. What is not written
  is not kept, so never promise to behave some way for this session alone.
