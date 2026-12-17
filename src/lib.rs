//! # cargo-riir
//!
//! *Have you considered rewriting it in Rust?* This crate powers the `cargo riir`
//! command and the agent skills in the
//! [rewrite-it-in-rust](https://github.com/luckberonne/rewrite-it-in-rust) repository:
//!
//! - [`scan`] — inventory any codebase, find leaf modules, score the case for Rust
//! - [`plan`] — render a leaf-first migration plan in Markdown
//! - [`cratemap`] — "what's the Rust equivalent of X?"
//! - [`diff`] — differential (old vs new) parity testing
//! - [`contract`] — the `riir.toml` parity contract
//! - [`status`] — parity over time, from recorded `diff` runs
//! - [`card`] — shareable SVG card and badge
//! - [`audit`] — spot `unsafe`, `unwrap` and transliterated-C smells in a Rust port

#![forbid(unsafe_code)]

pub mod audit;
pub mod card;
pub mod cli;
pub mod contract;
pub mod cratemap;
pub mod deps;
pub mod diff;
pub mod graph;
pub mod lang;
pub mod plan;
pub mod scan;
pub mod status;
pub mod ui;
pub mod verdict;
