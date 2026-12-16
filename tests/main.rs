//! The repository's one test harness (bmo-chat's docs/conventions.md, 「Rust builds」): the checks that span the
//! repository and the service's own tests a module per file, the integration tests a module of their own. Every
//! module shares the process; a test that sets what stands for the whole of it runs alone in a process of its own
//! (`integration::common::alone`).

mod archived;
mod ask;
mod backlog;
mod cli;
mod config;
mod conversation;
mod dashes;
mod designed;
mod draws;
mod events;
mod file_sends;
mod fixed_lines;
mod form;
mod integration;
mod js;
mod lane;
mod line;
mod open_files;
mod openings;
mod parity;
mod presence;
mod progress;
mod promises;
mod quiet;
mod quiet_frame;
mod records;
mod relay;
mod repository;
mod room_files;
mod shape;
mod talk;
mod text;
mod tool_env;
mod web_address;
