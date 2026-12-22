# Working in this repository

This repository is the chat receiver, `bmo-receiver`: what becomes of a message whichever chat service hands
it over. It owns the rooms and their messages, the rights and windows of each room, the envelope a round
goes out in (the room's context, the round's scope, the queue and the quiet instructions), and the waking of the
agents a room's words, a quiet instruction or a job's end calls for. It reaches every chat service through the
base library `bmo-chat-client`, hands rounds' sends to the agency's sessions, reads the gate's index and writes judgements to it, and is
read by the brain, bmo-job and the console over HTTP. The tools bound to it, `send` and `wait`, are this
repository's, under `tools/`, each with its `tool.toml`.

## Rules

- **A document is optional.** Where one is written, it states concise structural facts and goals only, as
  "feature A works through B"; an existing one that says far more may be cut down to that.
- **No `bmo-*` dependency but the base libraries** `bmo-app-transport`, `bmo-chat`, `bmo-chat-client`,
  `bmo-chain`, `bmo-secret-shapes` and `bmo-ui`. Another unit is reached through a port in this repository,
  over HTTP on the road the transport gives it; a
  helper an old shared crate held is copied into a crate here. The testbed's `dependencies` check fails on any other `bmo-*` dependency, and
  `tests/repository.rs` on the old shared crate names (`docs/checks.md`).
- **A base never knows its consumers.** A port, a crate or a route supplies the mechanism and a safe
  default; no code here names the unit or agent that calls it, and nothing branches on a chat service's
  name: what differs between them is asked of what each declares.
- **English only** in code, comments, strings, tests and documents, and in commit messages. Messages the
  service answers with are English sentences; what a machine reads, and every fact a room is to be told, is
  a code with parameters, which the web unit's language packs render or the agent puts in its own words.
  Korean words the code reads or matches on are data, kept in `policy/*.toml` files and under
  `tests/fixtures/`, never in `.rs` files.
- **No personal data in a tracked file.** A mail address, a home path, a telephone number, a token or a
  private network address stands in no file and no commit; `docs/PERSONAL-DATA.md` states the rule, and the
  testbed's `personal-data` check fails on one.
- **No agent names, owner names or host names** in code, documents or commits. An agent is named by its
  registration and the service's configuration; tests use neutral names such as `agent-a` and `agent-b`. No
  list of forbidden names is kept in the repository; the names check reads one from outside it
  (`docs/checks.md`).
- **Tests live in `tests/`.** Each crate's integration tests are one test target, the harness
  `tests/main.rs` named `main` (bmo-chat's `docs/conventions.md`, 「Rust builds」), each file of tests a module
  of it. The root `tests/` holds the checks that span the repository and the service's own tests, a module
  per file, and the integration tests as the module `tests/integration/`. One file's tests run as
  `bmo-testbed cargo test -p <crate> --test main <module>::`. No test module sits in `src/`; a private
  function a test needs becomes public in its own module.
- **No directory named after its parent** (no `x/x`), and **only Cargo manifests at the root**: the root
  `Cargo.toml` is the workspace and also the service's package.

## Checks

A change moves through three stages in order:

1. Writing: `cargo check --workspace --all-targets`.
2. Review: read the whole diff against what the change is for and the document governing it, then
   `cargo clippy --workspace --all-targets -- -D warnings` and `cargo fmt --all --check` (108 columns,
   2-space indentation, as `rustfmt.toml` sets).
3. Verification: the test targets the change touched, then `cargo test --workspace` once, the Cargo suite
   `testbed.toml` declares.

Cargo runs through the testbed's Cargo verb, `bmo-testbed cargo <cargo arguments…>`, which builds in the
one shared build directory; no checkout keeps a `target/` of its own.

The version is the set's, read off the git tags when a build is made: the testbed hands it to the build as
`BMO_VERSION`, as bmo-chat's `docs/conventions.md` 「Versions」 states, and the manifests' version fields are
placeholders that never move. A release only tags a commit, so a commit, a deploy, a fix or a contract change
moves none, and a deployment is told apart by its commit. The testbed's declaration, `testbed.toml`, carries none; it states how the testbed tests, checks, builds and
deploys the repository.
