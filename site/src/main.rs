//! Builds the static site served by GitHub Pages.
//!
//! ```text
//! cargo run -p riir-site                     # writes site/dist/
//! cargo run -p riir-site -- --out /tmp/site  # somewhere else
//! ```
//!
//! No dependencies, no network, no template engine: the site is one Rust binary
//! writing plain HTML with its stylesheet and script embedded as Rust strings.

mod assets;
mod content;
mod render;

use std::env;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// Absolute URL the site is served from; override with `--base-url` for a fork.
const DEFAULT_BASE: &str = "https://luckberonne.github.io/rewrite-it-in-rust/";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("riir-site: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let mut out: Option<PathBuf> = None;
    let mut wasm: Option<PathBuf> = None;
    let mut base = DEFAULT_BASE.to_string();
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--out" | "-o" => {
                out = Some(PathBuf::from(args.next().ok_or("--out needs a directory")?));
            }
            "--wasm" => {
                wasm = Some(PathBuf::from(args.next().ok_or("--wasm needs a file")?));
            }
            "--base-url" => {
                base = args.next().ok_or("--base-url needs a URL")?;
                if !base.ends_with('/') {
                    base.push('/');
                }
            }
            "--help" | "-h" => {
                print_help();
                return Ok(());
            }
            other => return Err(format!("unknown argument {other:?} (try --help)")),
        }
    }

    // `site/` sits next to the shared `assets/`; resolve both from the crate.
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("site/ has no parent directory")?;
    let out = out.unwrap_or_else(|| root.join("site").join("dist"));
    if wasm.is_none() {
        eprintln!("riir-site: without --wasm the page cannot scan (see web/Cargo.toml)");
    }
    let files = render::build(&out, &root.join("assets"), wasm.as_deref(), &base)?;
    println!("🦀 wrote {files} files to {}", out.display());
    Ok(())
}

fn print_help() {
    println!(
        "riir-site — static site generator for rewrite-it-in-rust\n\
         \n\
         Usage: riir-site [--out DIR] [--wasm FILE] [--base-url URL]\n\
         \n\
         Options:\n\
           -o, --out DIR       output directory (default: site/dist)\n\
               --wasm FILE     riir-web.wasm, for the scan in the page\n\
               --base-url URL  canonical URL, trailing slash added (default: {DEFAULT_BASE})\n\
           -h, --help          this text"
    );
}
