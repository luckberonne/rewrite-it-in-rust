<p align="center">
  <img src="assets/banner.svg" alt="Have you considered REWRITE IT IN RUST? Skills, plugin and CLI to migrate any codebase to Rust" width="100%">
</p>

<p align="center">
  <a href="https://github.com/luckberonne/rewrite-it-in-rust/actions/workflows/ci.yml"><img src="https://github.com/luckberonne/rewrite-it-in-rust/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://luckberonne.github.io/rewrite-it-in-rust/"><img src="https://img.shields.io/badge/website-live-f74c00" alt="Website"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT license"></a>
  <a href="#install"><img src="https://img.shields.io/badge/Claude_Code-plugin-f74c00" alt="Claude Code plugin"></a>
</p>

<p align="center"><b>English</b> · <a href="README.es.md">Español</a> · <a href="README.zh-CN.md">简体中文</a></p>

**Agent skills, a Claude Code plugin and a CLI to move a codebase to Rust one module at a time, and check
that nothing changed.** It also tells you when not to.

<p align="center">
  <img src="assets/demo.gif" alt="Demo: cargo riir scans jq, catches a naive Rust port that is fast but wrong, and finds nothing to oxidize in ansuz/RIIR" width="100%">
</p>

> **Have you considered rewriting it in Rust?**
> — someone in every comment section, ever

Now your coding agent can say it too, except **this one brings a plan, a parity test suite and an
exit strategy**.

It's a meme on the outside and a migration playbook on the inside.

## What it does, and what it does not

- **It decides.** `cargo riir scan` reads 36 languages, finds the leaf modules to start with and gives a
  go/no-go verdict. A tidy, well-tested Go service does *not* get a green light just because it isn't Rust.
- **It plans.** `cargo riir plan` writes the migration in waves, with the boundaries, the crates to use
  (more than 1,200 library names mapped) and a checklist.
- **It checks each step.** `cargo riir diff` runs the old and the new program on the same inputs, plus generated
  ones, and compares them. `cargo riir init <program>` writes the first contract for it.
- **It does not translate code.** Your agent, [c2rust](https://github.com/immunant/c2rust) or you do that. The 14
  skills say how, language by language.
- **Green means "on what was run".** Same exit code and stdout on those inputs is evidence, not a proof, and the
  report lists what it did not compare. Read [When not to use this](#when-not-to-use-this).
- **Offline.** No network, no telemetry; it reads files and prints text. `cargo riir http` talks to the server that it starts, on this machine.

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

```text
/plugin marketplace add luckberonne/rewrite-it-in-rust      # Claude Code: skills + commands + agents
/plugin install riir@riir
```

```bash
npx skills add luckberonne/rewrite-it-in-rust               # any agent that reads SKILL.md (skills only)
npm install -g cargo-riir                                   # the CLI: prebuilt binary, no Rust toolchain
cargo binstall cargo-riir                                   # same binary; or `cargo install --locked --git https://github.com/luckberonne/rewrite-it-in-rust cargo-riir`
cargo riir --help                                           # without Rust there is no `cargo`: write `cargo-riir --help`
```

The skills work without the CLI; they are just faster with it. The plugin adds 14 skills, 11 `/riir:*` commands, 4 agents and hooks that only act during a migration (start with `/riir:scan`); `npx skills add` installs the skills only.
Binaries for Linux, macOS (Apple Silicon) and Windows, checksum and attestation checks, the MCP server and the manual
install are in [docs/install.md](https://github.com/luckberonne/rewrite-it-in-rust/blob/main/docs/install.md).

## First command

To see a verdict without installing anything, paste a GitHub repository in [the web version](https://luckberonne.github.io/rewrite-it-in-rust/#try): the same scan, in your browser. It also opens a ZIP of the code, such as the one of "Download ZIP" on GitHub.

Point it at a codebase. This is [jq](https://github.com/jqlang/jq), a C project (shortened with `…`):

```console
$ cargo riir scan jq
  Language         Files       Code      Tests
  C                   45     15,866        719
  Shell               14        110      1,184
  …
  Build:  Autotools, Pipenv
  Deps:   0 runtime, 0 with known Rust equivalents (0%) · 6 dev-only, 2 seen in imports
  Route:  C → bindgen, cbindgen, cc, corrosion (CMake), c2rust (first draft only)

  Crab score: 95/100 🦀🦀🦀 BLAZINGLY JUSTIFIED
  Strong case for Rust. Go incremental anyway: seam first, leaf modules, parity at every step.
   + 99% of the code is C/C++/Objective-C: memory-safety bugs are the textbook reason to rewrite it in Rust
   + Tests are 12% of all lines: you already have a parity oracle
   + Medium (15,996 lines): a few incremental iterations

  First targets (leaf-first):
    1. src/iso8601 wave 0 · 239 lines · used by 1
       leaf: depends on nothing internal
    2. src/inject_errors wave 0 · 97 lines · used by 0
       leaf: depends on nothing internal
  …
  ! 1 dependency cycle(s) to break first, e.g. src/jq ↔ src/jv ↔ src/jv_alloc ↔ src/jv_dtoa ↔ src/jv_dtoa_tsd ↔ src/util
  Next: cargo riir plan -o RIIR_PLAN.md  · the /riir:plan command does this inside Claude Code
```

Verdicts go from `🦀🦀🦀 BLAZINGLY JUSTIFIED` to `🛑 PLEASE DON'T (yet)`. Then:

```console
$ cargo riir plan jq -o RIIR_PLAN.md       # waves, boundaries, crate map, checklist
$ cargo riir crates requests express libcurl
$ cargo riir scan jq --card crab.svg       # a shareable score card, drawn on your machine
```

<p align="center"><img src="assets/card-example.svg" alt="Crab score card for jq: 95 out of 100, blazingly justified" width="600"></p>

## Prove the port

From [`examples/wordfreq`](examples/wordfreq): a Python script and two Rust ports (`cargo build --release` there first). `cargo riir diff` reads
the contract in `riir.toml` and runs both programs on every input. The good port, then a naive one (shortened):

```console
$ cargo riir diff
  ✓ 47 match   ✗ 0 differ
  compared: exit code and stdout, byte for byte
  ⏱  old 0.82s · new 0.12s → 🚀 7.1x faster
  → every input is under 64 KiB (largest: 49 KiB): a port that reads only part of a big file passes. Add one big input.
  → `--fuzz` was not used: add `--fuzz 200` to try inputs nobody wrote.
  Parity holds on every input. Ship the PR, keep the corpus. 🦀

$ cargo riir diff --new './target/release/wordfreq-naive {}'
  ✓ 10 match   ✗ 37 differ, in 4 ways
  ✗ tests/parity/sigma-marks.txt
     24 cases like this · d79e2069 · stdout: a number
       old:       1 a
       new:       2 a
  ✗ tests/parity/gen-19-ja.txt
     11 cases like this · 5fb9c59a · stdout: a symbol became text
       old:      16 錆
       new: total: 0 words, 0 unique
  …
  Blazingly fast and blazingly wrong. Fix the diffs before you post the benchmark.
```

The naive port assumed ASCII. It passed a quick manual test in English and failed on the first accented
word. On your own program: `cargo riir init <file>`, add inputs, `cargo riir diff --self-check`, commit,
`cargo riir unit pin <unit>`, port it, `cargo riir gate --unit <unit>`. `cargo riir audit`
grades the port's `unsafe`, `unwrap` and `clone` (from `🦀 CERTIFIED CRAB` to `☢️ C WITH EXTRA STEPS`; this repo
gets 95/100 and zero `unsafe`).

Everything else (`plan --history`, `--profile`, the `riir.toml` contract, fuzzing, `options`, `coverage`, `status`, `guard`,
recorded originals, CI and the GitHub action) is in [docs/in-depth.md](https://github.com/luckberonne/rewrite-it-in-rust/blob/main/docs/in-depth.md).
More examples: [C](examples/c-to-rust-jsmn), [JavaScript](examples/js-to-rust-semver) and a
[ready CI workflow](examples/github-actions/riir.yml).

## Programs ported with it

Four well-known programs, each ported whole and compared with the original by `cargo riir`, on written
cases and generated inputs. The original stays in each fork, with its history and licence.

| Program | From | What the port is |
|---|---|---|
| [diff-so-fancy](https://github.com/luckberonne/diff-so-fancy-rust) | Perl | the command |
| [marked](https://github.com/luckberonne/marked-rust) | TypeScript | a library and the command |
| [codespell](https://github.com/luckberonne/codespell-rust) | Python | the command |
| [sqlparse](https://github.com/luckberonne/sqlparse-rust) | Python | a library and the `sqlformat` command |

They are unofficial and experimental, and each README lists what is missing or different. They also showed where this tool
was wrong: much of [0.8.1](CHANGELOG.md) comes from them. In two of the four, a passing gate had hidden slow paths
on long inputs, found by timing both programs apart.

## ⚖️ The RIIR Tribunal

Since 2016, [ansuz/RIIR](https://github.com/ansuz/RIIR) has collected reports from victims of the "RIIR agenda".
We took 20 of the defendants to court: one `cargo riir scan` each, no appeals. coreutils and xz get 🦀🦀🦀
(89), Git and Neovim get 🦀 HOT PATHS ONLY, Kubernetes gets 🛑 PLEASE DON'T, and Bun, fish and pnpm
had already confessed (✅ ALREADY RUST). Table, findings and how to reproduce: [docs/tribunal.md](https://github.com/luckberonne/rewrite-it-in-rust/blob/main/docs/tribunal.md).

## What's inside

### Skills

| Skill | What it's for |
|---|---|
| [`rewrite-it-in-rust`](skills/rewrite-it-in-rust/SKILL.md) | The orchestrator: phases, ground rules, port loop, end states |
| [`should-i-rewrite-it-in-rust`](skills/should-i-rewrite-it-in-rust/SKILL.md) | Honest go/no-go scoring, scope options, a business case with sources |
| [`rust-ffi-boundary`](skills/rust-ffi-boundary/SKILL.md) | C ABI, ownership across the boundary, panics, cbindgen/bindgen, build integration |
| [`rust-parity-testing`](skills/rust-parity-testing/SKILL.md) | Golden files, differential tests, differential fuzzing, shadow traffic, perf parity |
| [`idiomatic-rust-cleanup`](skills/idiomatic-rust-cleanup/SKILL.md) | From c2rust output / transliterated code to safe, idiomatic Rust |
| [`rust-crate-equivalents`](skills/rust-crate-equivalents/SKILL.md) | More than 1,200 library names from pip, npm, Go, Maven, NuGet, gems, Composer, C/C++ → crates |
| [`c-to-rust`](skills/c-to-rust/SKILL.md) | Leaf-first replacement, c2rust, Make/CMake/Meson linking, C traps |
| [`cpp-to-rust`](skills/cpp-to-rust/SKILL.md) | cxx, corrosion, RAII/templates/inheritance mapping, C++ traps |
| [`python-to-rust`](skills/python-to-rust/SKILL.md) | PyO3 + maturin hot paths or whole-program ports, Python traps |
| [`js-ts-to-rust`](skills/js-ts-to-rust/SKILL.md) | napi-rs, WebAssembly, Node service rewrites, JS traps |
| [`go-to-rust`](skills/go-to-rust/SKILL.md) | Strangler fig over gRPC/HTTP, cgo, goroutines/channels mapping, Go traps |
| [`java-kotlin-to-rust`](skills/java-kotlin-to-rust/SKILL.md) | UniFFI, Panama FFM, JNI, Spring → axum, JVM traps |
| [`other-languages-to-rust`](skills/other-languages-to-rust/SKILL.md) | C#, Ruby, PHP, Elixir, Swift, Dart, Lua, R, Fortran, shell, COBOL… |
| [`semi-automatic-migration`](skills/semi-automatic-migration/SKILL.md) | One unit at a time with your agent, `gate` as the judge: pin cases, port, gate, check, commit, pause. For agents without slash commands |

### Slash commands (Claude Code plugin)

| Command | Does |
|---|---|
| `/riir:scan [path]` | Languages, dependencies, verdict, first targets |
| `/riir:plan [path]` | Writes and refines `RIIR_PLAN.md` (waves, boundaries, crates, parity gates) |
| `/riir:port <unit>` | Ports one unit with the **rust-porter** agent, verified by the **parity-checker** |
| `/riir:migrate [N \| wave]` | One round per unit: next unit, cases pinned by a separate agent, port, `gate --unit`, independent check, one local commit, pause. See [below](#semi-automatic-migration) |
| `/riir:polish [unit \| path \| N]` | After a unit has passed: clean up its Rust in small steps, `gate` before each commit, numbers before and after |
| `/riir:verify <old> <new>` | Differential testing of old vs new |
| `/riir:audit [path]` | Crab purity score + unsafe review by the **unsafe-auditor** agent |
| `/riir:crates <libs…>` | Rust equivalents for any library |
| `/riir:should-i` | The honest answer |
| `/riir:convince-my-boss` | One-page business case, evidence only |
| `/riir:evangelize` | The Rust Evangelism Strike Force reviews your repo in character… then tells you the truth |

### Semi-automatic migration

`/riir:migrate` (or the `semi-automatic-migration` skill, in any agent) migrates one unit per round and stops after it; `/riir:migrate 3` does three, `wave` the plan's wave. The agent translates; `cargo riir gate --unit` decides. Resumable at any point (`cargo riir next --resume`). It always asks you before accepting a difference, loosening the contract, picking a crate with no clear replacement, changing a public interface, using `unsafe` outside the boundary, pushing, or deleting the original. It never pushes and never deletes. Cost: at least three agent contexts per unit plus a build and fuzz per attempt, several times a single-shot port; run one unit first.

A faithful port is written to be equal, not to be read. `/riir:polish` (or the "Polish" section of the same skill) is the clean-up round after a unit has passed: small steps, each committed only when `cargo riir gate` passes, never a change of behaviour.

`cargo riir hooks` prints (never writes) settings for Claude Code, and with `--for codex`, `gemini-cli` or `opencode` for those agents, that refuse edits to `riir.toml`, the pinned cases, `riir-known.toml`, `riir.migrate.toml`, `riir.ported.toml` and the original, refuse `git stash`, `reset --hard`, `clean`, pushes and `--no-verify` (in Bash and in PowerShell), run `gate --unit` before the agent stops and print `next --resume` after a compaction. The plugin ships them (`hooks/hooks.json`); they act while a unit is pinned or being ported, and otherwise, where there is a migration, refuse only the person's steps (`unit reopen`, `unit answer`, `unit forget --restart`, `diff --accept`) and writes to `riir.migrate.toml` and `riir.ported.toml`, which only the tool writes; they do nothing for anyone else (the `permissions.deny` rules that `cargo riir hooks` also prints do hold always: keep them in the project you migrate). They are a fence, not the judge: `--bare` and any other agent skip them, and a script file can write a file a hook never sees. `gate` compares with the pinned commit whether they ran or not. OpenCode's only refuses changes; Cursor, Copilot and aider have none from this tool: use the skill and the gate. `gate --container IMAGE` runs all of it without network, where a port that asks another process for the answers fails. [examples/lints](examples/lints) has clippy settings for a port, ready to copy.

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
| C++ | cxx, corrosion, cxx-qt for Qt | `cpp-to-rust` |
| Python | PyO3 + maturin native extension | `python-to-rust` |
| JavaScript / TypeScript | napi-rs addon, wasm-bindgen | `js-ts-to-rust` |
| Go | gRPC/HTTP strangler fig (tonic, axum), cgo | `go-to-rust` |
| Java / Kotlin | UniFFI, Panama FFM + jextract, JNI | `java-kotlin-to-rust` |
| C#, Ruby, PHP, Elixir, Swift, Dart, Lua, R, Fortran, Zig, shell, COBOL… | csbindgen, magnus, ext-php-rs, rustler, UniFFI, flutter_rust_bridge, mlua, extendr, C ABI, process boundary | `other-languages-to-rust` |

## When not to use this

- **You want a translator.** Nothing here translates code. For C, [c2rust](https://github.com/immunant/c2rust)
  writes a mechanical first draft; the `c-to-rust` and `idiomatic-rust-cleanup` skills take it from there.
- **You need proof for every input.** `cargo riir diff` compares exit codes, stdout and (if asked)
  stderr on the inputs it runs: the corpus, the contract's cases and the generated ones. That is
  evidence, not a proof. Formal equivalence and replaying production traffic are out of scope.
- **What matters isn't in the output.** The HTTP calls it makes, database writes and GUIs are not compared, nor
  files written outside the places your contract names. Make the side effect show up in the output
  (dump the table, log the request) or test it another way.
- **It's slow because of the algorithm or the I/O.** Profile first. A Rust port of a quadratic loop
  is a fast quadratic loop, and a service waiting on its database waits just as long in Rust.
- **Nobody will maintain the Rust.** A port nobody on the team can change is a liability. The
  `should-i-rewrite-it-in-rust` skill asks about people before it asks about code.
- **You want the score to decide for you.** The crab score is a heuristic over languages, tests,
  size, dependencies and the import graph. It starts the conversation; it doesn't read your code.

## FAQ

**Is this a joke?** The README is. The skills aren't: they cover incremental replacement, FFI
ownership rules, differential testing and c2rust cleanup, and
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

## License

[MIT](LICENSE)
