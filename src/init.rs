//! `cargo riir init`: a first `riir.toml` for one program. Written by hand, the usual misses are a
//! `new` that points at no binary and no `[gate] original`, without which the gate cannot pass.

use crate::contract;
use anyhow::{Context, Result, bail};
use std::path::{Component, Path, PathBuf};

const INPUTS: &str = "tests/parity";

pub struct Request {
    /// The project's folder, where `riir.toml` goes.
    pub dir: PathBuf,
    /// The original program's file, or its folder with `old`. From `dir`.
    pub original: PathBuf,
    /// The command that runs the original, when the file's name does not tell.
    pub old: Option<String>,
}

pub fn run(req: &Request) -> Result<()> {
    let target = req.dir.join(contract::FILE);
    if target.symlink_metadata().is_ok() {
        bail!(
            "{} is already there: `init` writes a first contract and never replaces one",
            target.display()
        );
    }
    let original = inside(&req.dir, &req.original)?;
    let path = req.dir.join(&original);
    if !path.exists() {
        bail!(
            "there is no {} in {}",
            original.display(),
            req.dir.display()
        );
    }
    let shown = slashed(&original);
    let old = match &req.old {
        Some(old) => old.clone(),
        None => command(&path, &shown)?,
    };
    let name = binary(&req.dir, &original);
    let text = contract_text(&old, &name, &shown);
    std::fs::write(&target, &text).with_context(|| format!("cannot write {}", target.display()))?;
    let new = format!("./target/release/{name}");
    println!("Wrote {}", target.display());
    println!("  old  {old}");
    println!("  new  {new} {{}}   (`cargo build --release` of a package named `{name}`)");
    let python = shown.ends_with(".py") || old.starts_with("python");
    let added = ignore(&req.dir, python)?;
    if !added.is_empty() {
        println!("Added to .gitignore: {}", added.join(", "));
    }
    if std::env::var_os("CARGO_TARGET_DIR").is_some() {
        println!(
            "CARGO_TARGET_DIR is set: `cargo build` puts the binary there and `diff` will not find it at {new}. Unset it for this project (the gate builds into ./target whatever it says)."
        );
    }
    let pin = first_pin(&req.dir, &name, &shown);
    println!(
        "\nRead it: it is a guess. If the program takes arguments instead of a file, write them in [[diff.case]] entries (riir.toml shows one).\n\
         Next, before writing any Rust:\n  \
         1. put real inputs in {INPUTS}/, one per file, at least one of 40 characters or more\n  \
         2. cargo riir diff --self-check   (the original against itself)\n  \
         3. commit riir.toml, .gitignore and the inputs\n  \
         4. {pin}\n\
         Without `cargo` on this machine, write `cargo-riir` instead of `cargo riir`."
    );
    Ok(())
}

/// `original` as a path from `dir`: the cases are pinned with git, so it has to be in the project.
fn inside(dir: &Path, original: &Path) -> Result<PathBuf> {
    let relative = if original.is_absolute() {
        let base = std::path::absolute(dir)?;
        original.strip_prefix(&base).ok()
    } else {
        Some(original)
    };
    let parts: Option<PathBuf> = relative.and_then(|p| {
        p.components()
            .filter(|c| *c != Component::CurDir)
            .map(|c| match c {
                Component::Normal(name) => Some(name),
                _ => None,
            })
            .collect()
    });
    match parts {
        Some(p) if !p.as_os_str().is_empty() => Ok(p),
        _ => bail!(
            "{} is not a file or folder under {}: put a copy of the original in the project (for example `legacy/`) and name that",
            original.display(),
            dir.display()
        ),
    }
}

/// With `/` on every system, as the contract is committed.
fn slashed(path: &Path) -> String {
    let parts: Vec<_> = path.iter().map(|p| p.to_string_lossy()).collect();
    parts.join("/")
}

/// The command for a script, by its extension or its first line. `{}` is the input.
fn command(path: &Path, shown: &str) -> Result<String> {
    use crate::lang::Lang;
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let lang = match extension {
        "" if path.is_file() => crate::shebang::sniff(path),
        _ => None,
    };
    let python = if cfg!(windows) { "python" } else { "python3" };
    let program = match (extension, lang) {
        ("py", _) | (_, Some(Lang::Python)) => python,
        ("js" | "mjs" | "cjs", _) | (_, Some(Lang::JavaScript)) => "node",
        ("rb", _) | (_, Some(Lang::Ruby)) => "ruby",
        ("pl", _) | (_, Some(Lang::Perl)) => "perl",
        ("php", _) | (_, Some(Lang::Php)) => "php",
        ("lua", _) | (_, Some(Lang::Lua)) => "lua",
        ("sh", _) => "sh",
        _ => bail!(
            "cannot tell how to run {shown}: give the command, for example `cargo riir init {shown} --old './build/tool {{}}'`"
        ),
    };
    Ok(format!("{program} {} {{}}", quoted(shown)))
}

/// A path as one word of the shell that runs the contract's commands.
fn quoted(path: &str) -> String {
    let plain = |c: char| c.is_alphanumeric() || "/._-+".contains(c);
    if path.chars().all(plain) && !path.starts_with('-') {
        path.to_string()
    } else if cfg!(windows) {
        format!("\"{path}\"")
    } else {
        format!("'{}'", path.replace('\'', r"'\''"))
    }
}

/// The binary that the port will build: the one `Cargo.toml` names, or the original's name.
fn binary(dir: &Path, original: &Path) -> String {
    let manifest = std::fs::read_to_string(dir.join("Cargo.toml"))
        .ok()
        .and_then(|t| toml::from_str::<toml::Table>(&t).ok());
    let named = manifest.as_ref().and_then(|m| {
        let bins = m.get("bin").and_then(|b| b.as_array());
        let one = bins.filter(|b| b.len() == 1).and_then(|b| b[0].get("name"));
        one.or_else(|| m.get("package")?.get("name"))?.as_str()
    });
    if let Some(name) = named {
        return name.to_string();
    }
    let stem = original.file_stem().unwrap_or_default().to_string_lossy();
    let name: String = stem
        .chars()
        .map(|c| match c {
            c if c.is_ascii_alphanumeric() || c == '_' => c,
            _ => '-',
        })
        .collect();
    match name.chars().next() {
        Some(c) if c.is_ascii_alphabetic() => name,
        _ => format!("port-{name}"),
    }
}

fn contract_text(old: &str, name: &str, original: &str) -> String {
    let string = |s: &str| toml::Value::String(s.to_string()).to_string();
    format!(
        "# What `cargo riir diff` and `gate` compare. Correct it before the cases are pinned.\n\
         [diff]\n\
         # The original. `{{}}` is the path of the input; without it the input is piped to stdin.\n\
         old = {}\n\
         # The port: what `cargo build --release` makes.\n\
         new = {}\n\
         # Real inputs, one case per file. [[diff.case]] entries run the programs with arguments:\n\
         # add them at the end of this file. `args` stands where `{{}}` is.\n\
         #   [[diff.case]]\n\
         #   name = \"two options\"\n\
         #   args = \"--count 2 sample.txt\"\n\
         # Does it write files? `cwd = \"fresh\"` runs each case in an empty folder and compares them:\n\
         # then the paths of `old` and `new` start with {{root}}/, which is this folder.\n\
         inputs = [\"{INPUTS}\"]\n\
         \n\
         [gate]\n\
         # The original's file or folder: the gate looks for its code in the port. Name the folder\n\
         # when the program is more than this file.\n\
         original = {}\n",
        string(old),
        string(&format!("./target/release/{name} {{}}")),
        string(original),
    )
}

/// The lines that `.gitignore` lacks of what a port leaves behind. Returns what was added.
fn ignore(dir: &Path, python: bool) -> Result<Vec<&'static str>> {
    let file = dir.join(".gitignore");
    let mut text = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e).with_context(|| format!("cannot read {}", file.display())),
    };
    let mut wanted = vec!["target/", ".riir/"];
    if python {
        wanted.push("__pycache__/");
    }
    wanted.retain(|w| {
        let bare = w.trim_end_matches('/');
        !text
            .lines()
            .any(|l| l.trim().trim_start_matches('/').trim_end_matches('/') == bare)
    });
    if wanted.is_empty() {
        return Ok(wanted);
    }
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    for line in &wanted {
        text.push_str(line);
        text.push('\n');
    }
    std::fs::write(&file, text).with_context(|| format!("cannot write {}", file.display()))?;
    Ok(wanted)
}

/// The command that pins what this contract compares: the program `original` with what it imports.
/// The only unit there is, or all of them as one, as a part of the program needs commands that
/// call only it. Another program of the folder is not run by this contract, so it stays out.
fn first_pin(dir: &Path, name: &str, original: &str) -> String {
    let units = crate::scan::scan(dir, &crate::scan::ScanOptions { all_dirs: false })
        .map_or_else(|_| Vec::new(), |r| r.units);
    let holds = |u: &&crate::scan::Unit| u.files.iter().any(|f| f == original);
    let Some(main) = units.iter().find(holds) else {
        return "cargo riir unit pin <unit>   (`cargo riir next` says which)".to_string();
    };
    let mut program = vec![main];
    let mut at = 0;
    while let Some(unit) = program.get(at) {
        for id in unit.depends_on.iter().chain(&unit.types_from) {
            let found = units.iter().find(|u| u.id == *id);
            program.extend(found.filter(|u| !program.iter().any(|p| p.id == u.id)));
        }
        at += 1;
    }
    if program.len() == 1 {
        return format!(
            "cargo riir unit pin {}   (`cargo riir next` says what to port)",
            main.id
        );
    }
    let mut whole = name.to_string();
    while units.iter().any(|u| u.id == whole) {
        whole.push_str("-program");
    }
    let (paths, what) = if program.len() == units.len() {
        (String::new(), "the program")
    } else {
        let files = program.iter().flat_map(|u| &u.files);
        let paths = files.map(|f| match f.contains(' ') {
            true => format!(" \"{f}\""),
            false => format!(" {f}"),
        });
        (paths.collect(), "the program and what it imports")
    };
    format!(
        "cargo riir unit pin {whole} --whole{paths}   ({what} as one unit, which is what this riir.toml compares)\n     \
         or unit by unit: `cargo riir next` says which is first, and `old` and `new` have to call that unit alone (`cargo riir driver` prints a program for that)"
    )
}
