# bmo/talk_report

In a live talk's own session, hand the working session what was asked of you there. Answer the person first,
then call this. The working session is told what was said and answered without you; this is for what it must act
on.

## Arguments

- `kind` (required): `ask` for work asked, `correction` for something set right, `cancel` for work called off.
- `content` (required): what it is to do, set right or call off, in words that stand on their own.
- `chat`: the talk's room, by chat id; default: the room this round answers.

## How

1. Answer the person, then call it: `bmo use bmo/talk_report --json '{"kind": "ask", "content": "<the work>"}'`.
2. Say it is handed over, never done or stopped, until a later line shows it.

## Refusals

An answer with `isError: true` is a refusal; its text says why, and nothing was handed over.

| Refusal | What to do |
|---|---|
| `Only a live talk's own session hands words over` | You are not the talk's session. Do the work yourself. |
| `The exchange with the working session is off, so nothing is passed to it` | Say that you cannot pass it on. |
