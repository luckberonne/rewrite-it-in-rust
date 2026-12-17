<p align="center">
  <img src="assets/banner.svg" alt="Have you considered REWRITE IT IN RUST? Skills, plugin and CLI to migrate any codebase to Rust" width="100%">
</p>

<p align="center">
  <a href="https://github.com/luckberonne/rewrite-it-in-rust/actions/workflows/ci.yml"><img src="https://github.com/luckberonne/rewrite-it-in-rust/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT license"></a>
  <a href="#install"><img src="https://img.shields.io/badge/Claude_Code-plugin-f74c00" alt="Claude Code plugin"></a>
  <a href="#whats-inside"><img src="https://img.shields.io/badge/Agent_Skills-13-f74c00" alt="13 Agent Skills"></a>
  <img src="https://img.shields.io/badge/unsafe-forbidden-success" alt="unsafe forbidden">
  <img src="https://img.shields.io/badge/crab_purity-94%2F100-f74c00" alt="crab purity 94/100">
  <a href="https://github.com/luckberonne/rewrite-it-in-rust/stargazers"><img src="https://img.shields.io/github/stars/luckberonne/rewrite-it-in-rust?style=social" alt="GitHub stars"></a>
</p>

<p align="center"><b>English</b> · <a href="README.es.md">Español</a> · <a href="README.zh-CN.md">简体中文</a></p>

> **Have you considered rewriting it in Rust?**
> — someone in every comment section, ever

Now your coding agent can say it too, except **this one brings a plan, a parity test suite and an
exit strategy**.

**rewrite-it-in-rust** is a field kit for migrating *any* codebase to Rust — C, C++, Python,
JavaScript/TypeScript, Go, Java/Kotlin, C#, Ruby, PHP, Elixir, shell scripts, even COBOL — **incrementally**,
one module at a time, with proof that nothing broke. It ships as:

- 🧠 **13 Agent Skills** (work in Claude Code, Codex, Cursor, Gemini CLI, Copilot, OpenCode, Windsurf and
  anything that reads `SKILL.md`)
- 🔌 **A Claude Code plugin** with slash commands (`/riir:scan`, `/riir:plan`, `/riir:port`, …) and
  three subagents (porter, parity checker, unsafe auditor)
- 🦀 **`cargo riir`**, a tiny CLI that scans a codebase, plans migration waves, maps 1,200+ libraries
  to Rust crates, diffs old vs new behaviour and grades your `unsafe`

It's a meme on the outside and a migration playbook on the inside.

<p align="center">
  <img src="assets/demo.gif" alt="Demo: cargo riir scans jq (BLAZINGLY JUSTIFIED), catches a naive Rust port that is fast but wrong, and finds nothing to oxidize in ansuz/RIIR" width="100%">
</p>

## The meme vs. the method

| The meme | What this repo actually does |
|---|---|
| "Rewrite it in Rust" 🦀 | Rewrite *the right parts*, leaf-first, behind the existing interface |
| "Just rewrite everything this weekend" | Waves. Each one ships, each one can be rolled back |
| "Blazingly fast 🚀" | `cargo riir diff` runs old and new on the same inputs: identical output first, speed second |
| "Fearless concurrency" | *Fearful* parity testing: golden files, property tests, differential fuzzing |
| "Memory safe by default" | `cargo riir audit` counts the `unsafe` you smuggled in |
| "Rust is always the answer" | `/riir:should-i` says **no** when the answer is no |
| "Convince your boss" | `/riir:convince-my-boss` writes a sober business case — with sources, no memes |

## Install

**Claude Code (plugin: skills + commands + agents)**

```text
/plugin marketplace add luckberonne/rewrite-it-in-rust
/plugin install riir@riir
```

**Any coding agent ([skills.sh](https://skills.sh): Claude Code, Codex, Cursor, Gemini CLI, Copilot, OpenCode, Windsurf, …)**

```bash
npx skills add luckberonne/rewrite-it-in-rust
```

**Just tell your agent**

```text
Install the Agent Skills from https://github.com/luckberonne/rewrite-it-in-rust (instructions in AGENTS.md)
```

**Manually**

```bash
git clone https://github.com/luckberonne/rewrite-it-in-rust
cp -r rewrite-it-in-rust/skills/* ~/.claude/skills/      # or your agent's skills directory
```

**The CLI** (optional — the skills work without it, they're just faster with it)

```bash
cargo install --locked --git https://github.com/luckberonne/rewrite-it-in-rust
cargo riir --help
```

Or grab a prebuilt binary for Linux (x86_64, ARM64), macOS (Apple Silicon) or Windows from
[Releases](https://github.com/luckberonne/rewrite-it-in-rust/releases/latest) and put `cargo-riir` on your `PATH`.

## 60-second tour

Point it at a codebase. Here's [jq](https://github.com/jqlang/jq), a C project:

```console
$ cargo riir scan ./jq
🦀 cargo riir scan — ./jq

  Language         Files       Code      Tests
  C                   49     22,183        719
  C++                  2          0        319
  Python               5        315          0
  Shell                2         74          2
  JavaScript           1         34          0

  Build:  Autotools, Pipenv
  Deps:   6 runtime, 5 with known Rust equivalents (83%) · 6 seen in imports
  Route:  C → bindgen, cbindgen, cc, corrosion (CMake), c2rust (first draft only)

  Crab score: 89/100 🦀🦀🦀 BLAZINGLY JUSTIFIED
  Strong case for Rust. Go incremental anyway: seam first, leaf modules, parity at every step.
   + 98% of the code is C/C++/Objective-C: memory-safety bugs are the textbook reason to rewrite it in Rust
   + Some tests (4%): grow them into characterization tests before porting
   + 5/6 runtime dependencies have known Rust equivalents
   − Large (22,606 lines): incremental only, no big-bang rewrite

  First targets (leaf-first):
    1. src/jv_utf8_tables wave 0 · 37 lines · used by 1
    2. src/jv_thread wave 0 · 66 lines · used by 2
    3. src/opcode_list wave 0 · 42 lines · used by 1
    4. src/iso8601 wave 0 · 239 lines · used by 1
    …

  ! 2 dependency cycle(s) to break first, e.g. src/jq ↔ src/jv ↔ src/jv_alloc ↔ src/jv_dtoa ↔ src/jv_dtoa_tsd ↔ src/util

  Next: cargo riir plan -o RIIR_PLAN.md  · the /riir:plan command does this inside Claude Code
```

Verdicts range from `🦀🦀🦀 BLAZINGLY JUSTIFIED` to `🛑 PLEASE DON'T (yet)`. A tidy, well-tested Go
service will *not* get a green light just because it's not Rust.

```console
$ cargo riir plan ./jq -o RIIR_PLAN.md          # waves, boundaries, crate map, checklist
$ cargo riir crates requests express github.com/spf13/cobra libcurl
✓ requests (Python (PyPI))
  → reqwest, ureq
✓ express (JavaScript / TypeScript (npm))
  → axum, actix-web
✓ github.com/spf13/cobra (Go)
  → clap
✓ libcurl (C / C++ libraries)
  → reqwest, ureq, curl
```

Then prove the port. From [`examples/wordfreq`](examples/wordfreq) — a Python script and two Rust ports:

```console
$ cargo riir diff --old 'python3 legacy/wordfreq.py {}' --new './target/release/wordfreq {}' --inputs tests/parity/
🦀 cargo riir diff — 42 inputs

  ✓ 42 match   ✗ 0 differ

  ⏱  old 0.83s · new 0.15s → 🚀 5.7x faster

  Parity holds on every input. Ship the PR, keep the corpus. 🦀
```

```console
$ cargo riir diff --old 'python3 legacy/wordfreq.py {}' --new './target/release/wordfreq-naive {}' --inputs tests/parity/
🦀 cargo riir diff — 42 inputs

  ✓ 9 match   ✗ 33 differ

  ✗ tests/parity/gen-01-es.txt
     stdout differs at line 1
       old:     143 corazón
       new:     529 n
  …
  ⏱  old 0.66s · new 0.11s → 🚀 5.8x faster

  Blazingly fast and blazingly wrong. Fix the diffs before you post the benchmark.
```

The naive port assumed ASCII. It passed the author's quick manual test in English. It failed on the
first accented word. That's the whole point of this repo.

Finally, grade the result:

```console
$ cargo riir audit --fail-under 75      # crab purity score, unsafe/unwrap/clone hotspots; exit 1 below 75
```

From `🦀 CERTIFIED CRAB` to `☢️ C WITH EXTRA STEPS`. Yes, we ran it on ourselves: 94/100, zero `unsafe`.

## ⚖️ The RIIR Tribunal

Since 2016, [ansuz/RIIR](https://github.com/ansuz/RIIR) has collected reports from victims of the
"RIIR agenda": almost 200 issues titled *Rewrite X in Rust*, and they keep coming. We took the
defendants to court: a shallow clone of each default branch, one `cargo riir scan`, no appeals.

| Defendant | Charges filed | Code | Verdict |
|---|---|---|---|
| GNU coreutils | [#156](https://github.com/ansuz/RIIR/issues/156) | 82k lines · C 100% | 🦀🦀🦀 BLAZINGLY JUSTIFIED (90) |
| atop | [#155](https://github.com/ansuz/RIIR/issues/155) | 42k · C 100%, no test suite found | 🦀🦀 STRIKE FORCE APPROVED (65) |
| Git | [#174](https://github.com/ansuz/RIIR/issues/174) | 337k · C 91% | 🦀🦀 STRIKE FORCE APPROVED (62) |
| CPython | [#178](https://github.com/ansuz/RIIR/issues/178) | 1.2M · C 73%, Python 27% | 🦀🦀 STRIKE FORCE APPROVED (62) |
| Neovim | [#173](https://github.com/ansuz/RIIR/issues/173) | 368k · C 76%, Lua 23% | 🦀 HOT PATHS ONLY (58) |
| pytest | [#176](https://github.com/ansuz/RIIR/issues/176) | 32k · Python 100% | 🦀 HOT PATHS ONLY (45) |
| Homebrew | [#157](https://github.com/ansuz/RIIR/issues/157) | 135k · Ruby 96% | 🦀 HOT PATHS ONLY (40) |
| Kubernetes | [#168](https://github.com/ansuz/RIIR/issues/168) | 1.46M · Go 98% | 🛑 PLEASE DON'T (yet) (30) |
| mold | [#192](https://github.com/ansuz/RIIR/issues/192) | 67k · Rust 99% | ✅ ALREADY RUST |
| pnpm | [#191](https://github.com/ansuz/RIIR/issues/191) | 846k · Rust 99% | ✅ ALREADY RUST |
| Codex CLI | [#166](https://github.com/ansuz/RIIR/issues/166) | 1.27M · Rust 97% | ✅ ALREADY RUST |
| librsvg | [#146](https://github.com/ansuz/RIIR/issues/146) | 41k · Rust 91% | ✅ ALREADY RUST |
| ansuz/RIIR itself | [#165](https://github.com/ansuz/RIIR/issues/165) | a README and a PNG | 🤷 NOTHING TO OXIDIZE |

Findings of the court:

- Being written in C is not a crime, but it is a motive. coreutils walks out with the strongest case.
- Git didn't wait for the verdict: the scan already found Rust in its tree.
- A 42k-line C program with no test suite should start by writing tests, not Rust.
- A well-tested Go monolith with 404 declared dependencies is not improved by a rewrite. Case dismissed.
- Four defendants had already confessed. ansuz/RIIR itself could not be tried: there is nothing to oxidize.

Scanned on 2026-12-16. Verdicts are a heuristic over languages, tests, size, dependencies and the
import graph: a conversation starter, not legal advice. Reproduce any of them:

```bash
git clone --depth 1 https://github.com/git/git && cargo riir scan git
```

Know another defendant? Send a PR with its verdict.

## What's inside

### Skills

| Skill | What it's for |
|---|---|
| [`rewrite-it-in-rust`](skills/rewrite-it-in-rust/SKILL.md) | The orchestrator: phases, ground rules, port loop, end states |
| [`should-i-rewrite-it-in-rust`](skills/should-i-rewrite-it-in-rust/SKILL.md) | Honest go/no-go scoring, scope options, a business case with sources |
| [`rust-ffi-boundary`](skills/rust-ffi-boundary/SKILL.md) | C ABI, ownership across the boundary, panics, cbindgen/bindgen, build integration |
| [`rust-parity-testing`](skills/rust-parity-testing/SKILL.md) | Golden files, differential tests, differential fuzzing, shadow traffic, perf parity |
| [`idiomatic-rust-cleanup`](skills/idiomatic-rust-cleanup/SKILL.md) | From c2rust output / transliterated code to safe, idiomatic Rust |
| [`rust-crate-equivalents`](skills/rust-crate-equivalents/SKILL.md) | 1,200+ libraries from pip, npm, Go, Maven, NuGet, gems, Composer, C/C++ → crates |
| [`c-to-rust`](skills/c-to-rust/SKILL.md) | Leaf-first replacement, c2rust, Make/CMake/Meson linking, C traps |
| [`cpp-to-rust`](skills/cpp-to-rust/SKILL.md) | cxx/autocxx, corrosion, RAII/templates/inheritance mapping, C++ traps |
| [`python-to-rust`](skills/python-to-rust/SKILL.md) | PyO3 + maturin hot paths or whole-program ports, Python traps |
| [`js-ts-to-rust`](skills/js-ts-to-rust/SKILL.md) | napi-rs, WebAssembly, Node service rewrites, JS traps |
| [`go-to-rust`](skills/go-to-rust/SKILL.md) | Strangler fig over gRPC/HTTP, cgo, goroutines/channels mapping, Go traps |
| [`java-kotlin-to-rust`](skills/java-kotlin-to-rust/SKILL.md) | UniFFI, Panama FFM, JNI, Spring → axum, JVM traps |
| [`other-languages-to-rust`](skills/other-languages-to-rust/SKILL.md) | C#, Ruby, PHP, Elixir, Swift, Dart, Lua, R, Fortran, shell, COBOL… |

### Slash commands (Claude Code plugin)

| Command | Does |
|---|---|
| `/riir:scan [path]` | Languages, dependencies, verdict, first targets |
| `/riir:plan [path]` | Writes and refines `RIIR_PLAN.md` (waves, boundaries, crates, parity gates) |
| `/riir:port <unit>` | Ports one unit with the **rust-porter** agent, verified by the **parity-checker** |
| `/riir:verify <old> <new>` | Differential testing of old vs new |
| `/riir:audit [path]` | Crab purity score + unsafe review by the **unsafe-auditor** agent |
| `/riir:crates <libs…>` | Rust equivalents for any library |
| `/riir:should-i` | The honest answer |
| `/riir:convince-my-boss` | One-page business case, evidence only |
| `/riir:evangelize` | The Rust Evangelism Strike Force reviews your repo in character… then tells you the truth |

## The method

```mermaid
flowchart LR
    A[Should I?] -->|yes, this part| B[Scan & plan waves]
    B --> C[Pin behaviour:<br/>tests + corpus]
    C --> D[Seam / boundary<br/>FFI · extension · service]
    D --> E[Port one leaf unit]
    E --> F{Parity?}
    F -->|diffs| E
    F -->|identical| G[Ship behind a switch]
    G --> H[Clean up & audit]
    H -->|next unit| E
```

The rules the skills enforce:

1. **Never a big-bang rewrite.** The old system keeps running until each piece is proven.
2. **Leaf-first.** Port modules nothing else depends on, so every step is small and reversible.
3. **Behaviour first, idioms later.** Port bugs too; mark them `// PARITY:` and fix them in a separate change.
4. **Evidence, not vibes.** Every PR carries parity numbers. "It compiles" is not a test.
5. **Narrow boundaries.** One owner per allocation, no panics across FFI, generated headers.
6. **Know when to stop.** "Hot paths only" and "don't" are valid outcomes.

## Languages

| From | Usual bridge | Skill |
|---|---|---|
| C | Rust `staticlib` behind the C header, cbindgen/bindgen, corrosion, c2rust as a first draft | `c-to-rust` |
| C++ | cxx / autocxx, corrosion, cxx-qt for Qt | `cpp-to-rust` |
| Python | PyO3 + maturin native extension | `python-to-rust` |
| JavaScript / TypeScript | napi-rs addon, wasm-bindgen | `js-ts-to-rust` |
| Go | gRPC/HTTP strangler fig (tonic, axum), cgo | `go-to-rust` |
| Java / Kotlin | UniFFI, Panama FFM + jextract, JNI | `java-kotlin-to-rust` |
| C#, Ruby, PHP, Elixir, Swift, Dart, Lua, R, Fortran, Zig, shell, COBOL… | csbindgen, magnus, ext-php-rs, rustler, UniFFI, flutter_rust_bridge, mlua, extendr, C ABI, process boundary | `other-languages-to-rust` |

## FAQ

**Is this a joke?** The README is. The skills aren't: they're built from published migration
experience (incremental replacement, FFI ownership rules, differential testing, c2rust cleanup) and
they tell you when *not* to migrate.

**Will it rewrite my whole project automatically?** No, and you shouldn't want that. It helps you (and
your agent) decide, plan, port one unit at a time and prove each step.

**Does `cargo riir` send my code anywhere?** No. No network access, no telemetry. It reads files
locally and prints text.

**Is `cargo riir` written in Rust?** Obviously. `#![forbid(unsafe_code)]`, and it audits itself.

**My language isn't listed.** If it can call C or talk over stdin/HTTP, there's a route — see
`other-languages-to-rust`, and open an issue or PR.

**Is this affiliated with the Rust project or the Rust Foundation?** No. This is an independent
community project. "Rust" is a trademark of the Rust Foundation. The crab is our own drawing.

## Contributing

PRs welcome, especially:

- crate mappings in [`data/crate-map.toml`](data/crate-map.toml) (then regenerate the skill table, see
  [CONTRIBUTING.md](CONTRIBUTING.md)),
- behaviour traps you hit in a real migration (the more specific, the better),
- new language routes and real-world before/after examples.

## Standing on the shoulders of crabs

[c2rust](https://github.com/immunant/c2rust) ·
[cxx](https://cxx.rs) ·
[PyO3](https://pyo3.rs) & [maturin](https://www.maturin.rs) ·
[napi-rs](https://napi.rs) ·
[UniFFI](https://mozilla.github.io/uniffi-rs/) ·
[corrosion](https://github.com/corrosion-rs/corrosion) ·
[cbindgen](https://github.com/mozilla/cbindgen) & [bindgen](https://github.com/rust-lang/rust-bindgen) ·
[cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz) ·
[Miri](https://github.com/rust-lang/miri) ·
[Agent Skills](https://agentskills.io)

## Star history

<a href="https://star-history.com/#luckberonne/rewrite-it-in-rust&Date">
  <img src="https://api.star-history.com/svg?repos=luckberonne/rewrite-it-in-rust&type=Date" alt="Star history chart" width="600">
</a>

If this saved you from a big-bang rewrite (or convinced you to do a small one), a ⭐ helps other
people find it.

## License

[MIT](LICENSE)
