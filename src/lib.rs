//! # cargo-riir
//!
//! *Have you considered rewriting it in Rust?* This crate powers the `cargo riir`
//! command and the agent skills in the
//! [rewrite-it-in-rust](https://github.com/luckberonne/rewrite-it-in-rust) repository:
//!
//! - [`scan`] — inventory any codebase, find leaf modules, score the case for Rust
//! - [`plan`] — render a leaf-first migration plan in Markdown
//! - [`cratemap`] — "what's the Rust equivalent of X?"
//! - [`init`] — a first `riir.toml` for one program
//! - [`diff`] — differential (old vs new) parity testing
//! - [`evidence`] — what a `diff` match proves, and what the contract hides
//! - [`contract`] — the `riir.toml` parity contract
//! - [`gate`] — one verdict on a ported unit, against the commit where its cases were pinned
//! - [`hooks`] — the rules of a migration as Claude Code settings
//! - [`status`] — parity over time, from recorded `diff` runs
//! - [`card`] — shareable SVG card and badge
//! - [`audit`] — spot `unsafe`, `unwrap` and transliterated-C smells in a Rust port
//! - [`mcp`] — all of the above as tools for coding agents, over the Model Context Protocol

#![forbid(unsafe_code)]

pub mod accepting;
pub mod audit;
pub mod card;
pub mod cli;
pub mod contract;
pub mod cover;
pub mod cratemap;
pub mod deps;
pub mod diff;
pub mod driver;
pub mod evidence;
pub mod fuzz;
pub mod gaps;
pub mod gate;
pub mod graph;
pub mod guard;
pub mod history;
pub mod hooks;
pub mod http;
pub mod init;
pub mod lang;
pub mod mcp;
pub mod next;
pub mod options;
pub mod plan;
pub mod ported;
pub mod profile;
pub mod scan;
mod sha256;
pub mod shebang;
pub mod shrink;
pub mod status;
pub mod ui;
pub mod verdict;
