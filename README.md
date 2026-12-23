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

**Agent skills, a Claude Code plugin and a CLI to move a codebase to Rust one module at a time, and prove
nothing changed.** It also tells you when not to.

<p align="center">
  <img src="assets/demo.gif" alt="Demo: cargo riir scans jq (BLAZINGLY JUSTIFIED), catches a naive Rust port that is fast but wrong, and finds nothing to oxidize in ansuz/RIIR" width="100%">
</p>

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
- 🦀 **`cargo riir`**, a tiny CLI that scans a codebase, plans migration waves, maps more than 1,200
  library names to Rust crates, diffs old vs new behaviour and grades your `unsafe`

It's a meme on the outside and a migration playbook on the inside.

**What it's for: deciding *whether* to move a codebase to Rust, and *how*.** `cargo riir scan` reads
36 languages and their manifests, maps more than 1,200 library names to crates, finds the leaf
modules to start with and gives a go/no-go verdict; `/riir:should-i` and `/riir:convince-my-boss` turn
that into a decision and a business case. Then the parity tools (a `riir.toml` contract, generated
inputs, mutation testing) check each step on the inputs you give them, and say exactly that much.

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

The plugin adds 13 skills, 9 `/riir:*` commands and 3 agents (start with `/riir:scan`); `npx skills add`
installs the skills only.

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
npm install -g cargo-riir           # prebuilt binary, no Rust toolchain needed
cargo binstall cargo-riir           # same binary, through cargo-binstall
cargo install --locked --git https://github.com/luckberonne/rewrite-it-in-rust cargo-riir   # from source
cargo riir --help                   # or cargo-riir --help
```

Or grab a prebuilt binary for Linux (x86_64, ARM64), macOS (Apple Silicon) or Windows from
[Releases](https://github.com/luckberonne/rewrite-it-in-rust/releases/latest) and put `cargo-riir` on your `PATH`.
On Linux, npm and the GitHub action install the static build (`-musl`), which runs on any distribution, Alpine
included; cargo-binstall takes it where the `-gnu` one does not run. The `-gnu` archives scan a little faster
and need glibc 2.34 or newer (Ubuntu 22.04+, Debian 12+). Releases up to v0.5.3 only have those.

After v0.5.3, each file of a release comes with a signed record of the commit and the workflow that built it.
To check a download with the [GitHub CLI](https://cli.github.com):

```bash
gh attestation verify cargo-riir-vX.Y.Z-x86_64-unknown-linux-musl.tar.gz --repo luckberonne/rewrite-it-in-rust
```

**As an MCP server** (for agents that prefer tools to shell commands)

```bash
claude mcp add --scope user riir -- cargo-riir mcp   # `cargo riir setup` prints the line for Codex, Cursor, Gemini CLI and OpenCode
```

The agent gets `scan`, `plan`, `crates`, `status` and `audit` as tools: JSON for `scan`, `crates`,
`status` and `audit`, and Markdown for `plan`. Without `--allow-diff` the server only reads files
and opens no socket. `diff` always runs `./riir.toml`, so it is off unless you start the server
with `cargo-riir mcp --allow-diff`; even then the agent cannot pass commands, inputs or another
contract, only comparison flags.

## 60-second tour

Point it at a codebase. Here's [jq](https://github.com/jqlang/jq), a C project:

```console
$ cargo riir scan ./jq
🦀 cargo riir scan — ./jq

  Language         Files       Code      Tests
  C                   45     15,866        719
  Shell               14        110      1,184
  C++                  2          0        319
  Python               5        315          0
  JavaScript           1         34          0
  ! Not counted, language unknown: 1 .prebuilt file (130 kB), 7 .test files (92 kB), 8 .m4 files (34 kB), 1 .y file (23 kB), 6 .j2 files (17 kB), 23 .jq files (11 kB)

  Build:  Autotools, Pipenv
  Deps:   0 runtime, 0 with known Rust equivalents (0%) · 6 dev-only, 6 seen in imports
  Route:  C → bindgen, cbindgen, cc, corrosion (CMake), c2rust (first draft only)

  Crab score: 94/100 🦀🦀🦀 BLAZINGLY JUSTIFIED
  Strong case for Rust. Go incremental anyway: seam first, leaf modules, parity at every step.
   + 97% of the code is C/C++/Objective-C: memory-safety bugs are the textbook reason to rewrite it in Rust
   + Tests are 12% of all lines: you already have a parity oracle
   + Medium (16,325 lines): a few incremental iterations

  First targets (leaf-first):
    1. src/iso8601 wave 0 · 239 lines · used by 1
    2. src/inject_errors wave 0 · 97 lines · used by 0
    3. scripts/gen_utf8_tables wave 0 · 20 lines · used by 0
    …

  ! 1 dependency cycle(s) to break first, e.g. src/jq ↔ src/jv ↔ src/jv_alloc ↔ src/jv_dtoa ↔ src/jv_dtoa_tsd ↔ src/util

  ! 3 imports in 3 modules are missing from the graph: the modules above them may depend on more than it shows.

  4 generated files left out (--all-dirs counts them); port src/lexer.l, src/parser.y instead.
  Next: cargo riir plan -o RIIR_PLAN.md  · the /riir:plan command does this inside Claude Code
```

Verdicts range from `🦀🦀🦀 BLAZINGLY JUSTIFIED` to `🛑 PLEASE DON'T (yet)`. A tidy, well-tested Go
service will *not* get a green light just because it's not Rust.

`scan` and `plan` also state the licence of the original (from LICENSE/COPYING files, package manifests or
SPDX headers): a port may count as a derivative work, so settle that before starting.

`plan` also names the cheapest edge to cut in each dependency cycle (or says to port a small cycle whole), marks
modules of over 1,000 lines "split first" and starts with a "Resume here" section. `--profile FILE` (rows of
`file,function,seconds`, for example a cProfile table exported to CSV, or py-spy's `--format raw`) adds how much of the time each module
holds and the most a port of it could speed the program up: a ceiling, not a promise. Time that cannot be put on a
module is listed, not dropped.

`plan --history` reads the local git history (read-only, newest 20,000 commits, at most 15 seconds) and adds the files that
change most and the pairs that change together without importing each other, as counts. It says so when the clone is shallow,
when the folder has no git, and when it stopped early; commits that touch over 50 files are left out.

`plan` draws the import graph as a Mermaid diagram that GitHub shows in place: modules in their waves, or, when the
project is too big for that (over 60 modules or 150 imports), directories, or the most connected part of it. The text above
the diagram says which. It stays under 40,000 characters, GitHub's limit being 50,000.

```console
$ cargo riir plan ./jq -o RIIR_PLAN.md          # waves, boundaries, crate map, checklist
$ cargo riir crates requests express github.com/spf13/cobra libcurl
✓ requests (Python (PyPI))
  → reqwest, ureq
  reqwest for async/full-featured clients, ureq for simple blocking calls
✓ express (JavaScript / TypeScript (npm))
  → axum, actix-web
✓ github.com/spf13/cobra (Go)
  → clap
✓ libcurl (C / C++ libraries)
  → reqwest, ureq, curl
  curl crate if you must keep libcurl behaviour
```

Tick the boxes and write in the plan as you go: running `plan -o` over it again updates the numbers and
keeps your ticks, notes and edits, and names the modules the scan no longer finds. `--force` starts over.

Then prove the port. From [`examples/wordfreq`](examples/wordfreq) — a Python script and two Rust ports:

```console
$ cargo riir diff --old 'python3 legacy/wordfreq.py {}' --new './target/release/wordfreq {}' --inputs tests/parity/
🦀 cargo riir diff — 45 inputs

  ✓ 45 match   ✗ 0 differ
  compared: exit code and stdout, byte for byte

  ⏱  old 0.67s · new 0.12s → 🚀 5.5x faster
  (median of 3 run(s), wall time incl. process start-up; use hyperfine/criterion for real benchmarks)

  ran 45 case(s) · largest input 49 KiB
  → every input is under 64 KiB (largest: 49 KiB): a port that reads only part of a big file passes. Add one big input.
  → `--fuzz` was not used: add `--fuzz 200` to try inputs nobody wrote.

  Parity holds on every input. Ship the PR, keep the corpus. 🦀
```

```console
$ cargo riir diff --old 'python3 legacy/wordfreq.py {}' --new './target/release/wordfreq-naive {}' --inputs tests/parity/
🦀 cargo riir diff — 45 inputs

  ✓ 10 match   ✗ 35 differ, in 2 ways
  compared: exit code and stdout, byte for byte

  ✗ tests/parity/sigma-marks.txt
     24 cases like this · d79e2069 · stdout: a number
     stdout differs at line 1
       old:       1 a
       new:       2 a

  ✗ tests/parity/gen-19-ja.txt
     11 cases like this · 5fb9c59a · stdout: a symbol became text
     stdout differs at line 1
       old:      16 錆
       new: total: 0 words, 0 unique
  …
  ⏱  old 0.67s · new 0.10s → 🚀 6.5x faster
  (median of 3 run(s), wall time incl. process start-up; use hyperfine/criterion for real benchmarks)

  ran 45 case(s) · largest input 49 KiB

  Blazingly fast and blazingly wrong. Fix the diffs before you post the benchmark.
```

The naive port assumed ASCII. It passed the author's quick manual test in English. It failed on the
first accented word. That's the whole point of this repo. Failures are put together by how they fail, with the
shortest example first: 35 cases to fix are two things to look at.

A C example is in [`examples/c-to-rust-jsmn`](examples/c-to-rust-jsmn): the jsmn JSON tokenizer ported behind its own header, checked with the upstream test-suite and `diff --fuzz`.
A JavaScript one is in [`examples/js-to-rust-semver`](examples/js-to-rust-semver): npm's `semver` against the crate of the same name, which gets one yes/no question in ten wrong, and a hand port that gets none wrong.

Not finished yet? `cargo riir diff --update-known --allow-new` writes the cases that fail today, and how, to `riir-known.toml`.
From then on only new failures fail the run, and the list only shrinks. It is not called parity until the list is empty.

Write the check down once, next to the code, so CI, the PR and every laptop run the same thing.
`cargo riir diff` with no `--old`/`--new` reads `riir.toml`:

```toml
[diff]
old = "python3 legacy/wordfreq.py {}"
new = "./target/release/wordfreq {}"
inputs = ["tests/parity"]
clean_env = true               # same time zone, language and width on every machine

[[diff.case]]                  # not a file: args, stdin and env vars
name = "missing file"
args = "does-not-exist.txt"

[[diff.accept]]                # a difference you keep, and why
case = "tests/parity/legacy-bug.txt"
reason = "the original counts hyphens twice (#12); the port fixes it"
difference = "f93e76970bf70eac"  # this difference and no other; the report prints it
```

Once you have looked at a difference, `cargo riir diff --accept tests/parity/legacy-bug.txt --reason "the original
counts hyphens twice"` runs that case, shows it, and appends the entry above, pinned to what it just saw. The rest
of the file is left as it was. It refuses a case that matches, is unknown, did not run properly or is already
accepted, and takes one case at a time. It is not offered through MCP: a person decides.

It also takes `[diff.env]` variables for every case, `[[diff.replace]]` regexes for timestamps and temp
paths (for some `case`s or `output`s only, and with `numbered = true` to keep ids apart), `float_tolerance`, and `[[diff.compare]]` to compare JSON by its values or lines in any order.
Programs that write files: `{out}` in the commands is a new, empty directory for each run
(`tool {} {out}/report.json`), and `files = { compare = ["out.json"] }` covers the ones written where the
commands run. `cwd = "fresh"` starts every run of every program in its own empty directory (`{root}` is the
project; `fixture = "dir"` is copied in first and never modified) and compares what is left there. `before = "git init -q"` and `steps = ["add x", "list"]` in a case run a program that remembers state step by
step, comparing every step and naming the one that differs. Missing, extra and different files fail like any other output, with the file and the line.
If both programs fail without output on every input, the run fails too: agreeing on nothing is not parity.
The report says what a match means: `byte for byte`, or which rules the matches needed. It also plants
one-character changes in the outputs, in memory, to check that your masks still let `diff` notice a wrong port.
stderr that differs is reported even when you don't compare it (`--compare-stderr`), and when a timestamp or a pid
changes between runs, the report prints the mask for it: you decide whether to use it.
Each input runs three times and the answers must agree, which catches many ports that are right only sometimes (a race, `HashMap` order).
`--fuzz 200` adds 200 inputs mutated from the corpus (unicode, invalid UTF-8, CRLF, edge numbers,
shuffled lines…): a port that only memorized the corpus outputs passes the corpus and fails these.
Each kind of failure is shrunk to the few bytes that matter, still failing for the same reason, and saved in
`.riir/findings/`. The printed seed replays everything. The naive port of [`examples/wordfreq`](examples/wordfreq):

```
✗ fuzz:1:72
   shrunk from 1,724 to 4 bytes (78 runs)
   input: "aéa"
     old:       1 aéa
     new:       2 a
```
Mutated files never reach the code that reads options, so `riir.toml` can list the ones to combine:

```toml
[diff.fuzz]
args = [["-l"], ["--max", "{number}"], ["--sep", "{word}"], ["-g", "{input_word}"]]
```

Each generated input also gets some of those options, in that order, and about one in ten gets one wrong on
purpose (an unknown option, a missing value, an odd value, an option twice). `{number}` and `{word}` take
edge values, and `{input_word}` a word of that case's own input (sometimes in another case, cut to a prefix or with one
character changed), so a filter or a search finds something; an input with no word gets a `{word}`, and the report counts
those. Every pair of listed options also runs together at least once when the cases allow it (the report says how many
pairs did); with few cases that can change which options a case gets. Any other word is literal. Values never go through the shell, so `$HOME` or an apostrophe arrive as they
are. The same seed makes the same arguments, and a failure is shrunk to the fewest options that still fail the same
way. It is saved with `fuzz-S-N.ext.case.toml`: a `[[diff.case]]` that replays it, also for a case of your own with `args`.
Options choose what the programs do: one that writes files or changes state will do it on every generated case, so list
only options you are happy to run hundreds of times (or give the programs a scratch directory with `[diff.env]`).
Values can't be empty or have a `"`, a line break or a final backslash, and `{word}` never makes a `%`: cmd and sh read those differently.

For inputs with a format that mutations rarely keep valid, give a program that prints one for a seed:

```toml
[diff.fuzz]
generator = "python3 tests/gen.py"   # prints one input; the seed is in $RIIR_SEED (%RIIR_SEED% on Windows)
```

With a generator, `--fuzz N` is N inputs in all: half from the generator, half mutated (all from the generator if the
corpus has nothing to mutate), and the report counts both. The same seed gives the same inputs if the generator is
deterministic. A generator that fails, takes longer than `timeout`, prints nothing, prints more than 1 MiB or repeats an
input stops the run with the seed to try it by hand: less would be covered than the run says.
Which options does no case run? With `help = "--help"` in `[diff]` (or `help = { old = "-h", new = "--help" }`),
`cargo riir options` runs both programs' help and reads the options out of it: the ones the original documents and
the port does not, the other way round, and the ones no `[[diff.case]]` (`args` or `steps`) and no `[diff.fuzz] args` runs (a port that
accepts a flag and ignores it is what a case list misses). It prints a `[diff.fuzz] args` list to paste, with a warning
on options that write or delete. Help text has no standard, so it counts the lines that start like an option and could
not be read, and says so when it found none. It is a report; `--fail-on-untested-options` makes it a gate.
Set `LC_ALL=C` in `[diff.env]` first if the original translates its help.

If the original can't run in CI, or is about to be retired, record it once: `cargo riir diff --save-old
tests/original.jsonl` runs only the original, and `old_recorded = "tests/original.jsonl"` in `riir.toml`
compares the port with that file. It is text, one line per line of output, so a git diff shows what changed. A
recording made for another command, input, argument or variable is an error, never a match, and the report
says when and where the original ran. With `old_sources = ["legacy"]`, so is one made before the original changed;
`cargo riir status --check-old` runs the original again and shows what it answers now.

A port takes months and the original keeps changing. `cargo riir ported add legacy/lex.c --to src/lex.rs` records which
originals a Rust unit came from (`riir.ported.toml`, committed), and `cargo riir status --drift` exits 1 when one changed
since, naming the files and the Rust side to review. After porting the change, run `ported add` again.

While you fix the port, `--case 'tests/parity/gen-*'`, `--failed` and `--fail-fast` run less. A partial run never
passes for a full one: the report says `12 of 340 inputs`, `--record` refuses it, and it exits with 3, not 0.

A big corpus can run `--jobs 4`: four cases at a time, and a report, JSON, JUnit, history and exit status that are
those of `--jobs 1` for the same `--seed`, apart from times. The default stays at one case at a time, because the
tool can't know that your programs share nothing: a port that writes `./out.txt` would race with itself. What it can
see it keeps apart: cases with the same input file never run together, and neither does anything when
`[diff.files] compare` lists paths (every case may write them). For the rest, say `serial = true` under `[diff]` or in a
`[[diff.case]]`. A load can cause a timeout, so a case that times out, dies or answers differently while others run is
run again alone before it is reported, and no speed is claimed from cases that ran together. `--fail-fast` runs in order.

In CI, `--junit riir-junit.xml` writes a report any JUnit viewer shows, and the action installs
the prebuilt binary (checksum verified). [`examples/github-actions/riir.yml`](examples/github-actions/riir.yml)
is a ready workflow: scan, parity with generated inputs, status, audit, and the reports as an artifact.

```yaml
- uses: luckberonne/rewrite-it-in-rust@v0.6.1   # puts cargo-riir on the PATH
- run: cargo riir diff --fuzz 200 --seed 1 --junit riir-junit.xml --markdown >> "$GITHUB_STEP_SUMMARY"
```
`cargo riir guard --base origin/main` fails a pull request that makes the contract weaker (wider `replace`, higher tolerance,
fewer inputs, a longer list of known failures…); see the parity skill.
Before the verdict, the report says what the run had: cases, largest input, options run when the contract has `help`, and what `clean_env` fixed (`TZ=UTC`, `LANG=C`). It adds up to three hints when something is evidently thin (inputs all under 64 KiB, one time zone, options no case runs, no `--fuzz`), and never changes the exit code. `--json` has it as `coverage`.
`--markdown` prints a summary for the PR. `--record` saves each run, and `cargo riir status` shows
parity over time and the commit where it broke. A run that left something
uncompared is kept as such, and `status` does not call it parity. The report and the history also say the
locale and time zone the run used (`LC_ALL`, `LANG`, `TZ`, and nothing else of the environment) and whether
`--inputs`, `--old` or `--new` replaced the contract's. `status` ends the trend with `│` and says what changed
when those differ between runs; `clean_env` or `[diff.env]` fix the three variables on every machine.

Parity only proves as much as the tests notice (bugs that a contract written from the docs does not see, and the case that
would: [blind spots](skills/rust-parity-testing/references/blind-spots.md)). [cargo-mutants](https://mutants.rs) plants small bugs
in the port and checks that a test fails for each one; the example's parity test catches 15 of 15.
Then the catch: tested on an English sample only, the naive port *also* scores 7 of 7 while failing
37 of 47 cases. Mutants change your code, not your inputs. You need both, and the
[parity skill](skills/rust-parity-testing/SKILL.md) shows how.

Finally, grade the result:

```console
$ cargo riir audit --fail-under 75      # crab purity score, unsafe/unwrap/clone hotspots; exit 1 below 75
$ cargo riir audit --max-spawns 0       # a port that runs the original passes every diff: list what it starts
$ cargo riir audit --original ../legacy  # …and look for the original's code, or your test answers, inside the port
```

From `🦀 CERTIFIED CRAB` to `☢️ C WITH EXTRA STEPS`. Yes, we ran it on ourselves: 95/100, zero `unsafe`.

## Share your verdict

```console
$ cargo riir scan ./jq --card crab.svg --badge crab-badge.svg
```

<p align="center"><img src="assets/card-example.svg" alt="Crab score card for jq: 94 out of 100, blazingly justified" width="600"></p>

Both images are drawn on your machine (no image service). `audit` takes the same two flags.

## ⚖️ The RIIR Tribunal

Since 2016, [ansuz/RIIR](https://github.com/ansuz/RIIR) has collected reports from victims of the
"RIIR agenda": about 190 issues, most titled *Rewrite X in Rust*. It is a joke repo, and so is this section. We took the
defendants to court: a shallow clone of each default branch, one `cargo riir scan`, no appeals.

| Defendant | Charges filed | Commit | Code | Verdict |
|---|---|---|---|---|
| GNU coreutils | [#156](https://github.com/ansuz/RIIR/issues/156) | `e7ac33c` | 74k lines · C 98% | 🦀🦀🦀 BLAZINGLY JUSTIFIED (89) |
| xz | [#123](https://github.com/ansuz/RIIR/issues/123) | `59fe283` | 31k · C 97% | 🦀🦀🦀 BLAZINGLY JUSTIFIED (89) |
| atop | [#155](https://github.com/ansuz/RIIR/issues/155) | `2d4efb8` | 39k · C 99%, no test suite found | 🦀🦀 STRIKE FORCE APPROVED (65) |
| Linux | [#51](https://github.com/ansuz/RIIR/issues/51) | `204d9a620` | 28.3M · C 99%, 116k lines of Rust | 🦀🦀 STRIKE FORCE APPROVED (65) |
| CPython | [#178](https://github.com/ansuz/RIIR/issues/178) | `35585a0` | 1.06M · C 70%, Python 29% | 🦀🦀 STRIKE FORCE APPROVED (61) |
| Git | [#174](https://github.com/ansuz/RIIR/issues/174) | `dec13ab` | 375k · C 81% | 🦀 HOT PATHS ONLY (59) |
| Neovim | [#173](https://github.com/ansuz/RIIR/issues/173) | `d30edbe` | 367k · C 76%, Lua 23% | 🦀 HOT PATHS ONLY (58) |
| Bitcoin Core | [#23](https://github.com/ansuz/RIIR/issues/23) | `8261ea5` | 221k · C++ 80%, C 16% | 🦀 HOT PATHS ONLY (54) |
| Blender | [#29](https://github.com/ansuz/RIIR/issues/29) | `c424b0da` | 3.26M · C++ 85%, Python 11% | 🦀 HOT PATHS ONLY (52) |
| pytest | [#176](https://github.com/ansuz/RIIR/issues/176) | `35ace93` | 33k · Python 100% | 🦀 HOT PATHS ONLY (50) |
| Homebrew | [#157](https://github.com/ansuz/RIIR/issues/157) | `56fb96c` | 137k · Ruby 96% | 🦀 HOT PATHS ONLY (40) |
| Kubernetes | [#168](https://github.com/ansuz/RIIR/issues/168) | `be76cbd3` | 680k · Go 97% | 🛑 PLEASE DON'T (yet) (30) |
| TypeScript | [#150](https://github.com/ansuz/RIIR/issues/150) | `fa381208a` | 282k · Go 83%, TypeScript 16% | 🛑 PLEASE DON'T (yet) (30) |
| Bun | [#187](https://github.com/ansuz/RIIR/issues/187) | `eb769f9e4` | 2.61M · mostly Rust | ✅ ALREADY RUST |
| mold | [#192](https://github.com/ansuz/RIIR/issues/192) | `9b7bdb2` | 72k · mostly Rust | ✅ ALREADY RUST |
| pnpm | [#191](https://github.com/ansuz/RIIR/issues/191) | `d9e57c5` | 853k · mostly Rust | ✅ ALREADY RUST |
| Codex CLI | [#166](https://github.com/ansuz/RIIR/issues/166) | `7012841` | 1.29M · mostly Rust | ✅ ALREADY RUST |
| librsvg | [#146](https://github.com/ansuz/RIIR/issues/146) | `96cfcc3` | 40k · mostly Rust | ✅ ALREADY RUST |
| fish | [#94](https://github.com/ansuz/RIIR/issues/94) | `c2fefc1` | 86k · mostly Rust | ✅ ALREADY RUST |
| ansuz/RIIR itself | [#165](https://github.com/ansuz/RIIR/issues/165) | `202710a` | a README and a PNG | 🤷 NOTHING TO OXIDIZE |

Findings of the court:

- Being written in C is not a crime, but it is a motive. coreutils and xz share the
  strongest case (89), and [uutils](https://github.com/uutils/coreutils) is already rewriting coreutils.
- Git didn't wait for the verdict: there is Rust in its tree, and
  [gitoxide](https://github.com/GitoxideLabs/gitoxide) reimplements it separately.
- A 39k-line C program with no test suite should start by writing tests, not Rust.
- xz is small, tested C. Its 2024 backdoor hid in build scripts and test files, though,
  and no rewrite would have caught that.
- Linux has 28 million lines of C and already 116k of Rust: the Strike Force is inside the building.
- A well-tested Go monolith with 112 declared runtime dependencies is not improved by a rewrite. Case dismissed.
- TypeScript was rewritten after all: in Go. The court has no jurisdiction over Go.
- Six defendants had already confessed, Bun, fish and pnpm among them. ansuz/RIIR itself could not be tried: there is nothing to oxidize.

Scanned on 2026-12-22 with cargo-riir 0.6.1: it leaves out
amalgamations and bundled scripts. Verdicts are a heuristic over languages, tests, size, dependencies and the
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
| [`rust-crate-equivalents`](skills/rust-crate-equivalents/SKILL.md) | More than 1,200 library names from pip, npm, Go, Maven, NuGet, gems, Composer, C/C++ → crates |
| [`c-to-rust`](skills/c-to-rust/SKILL.md) | Leaf-first replacement, c2rust, Make/CMake/Meson linking, C traps |
| [`cpp-to-rust`](skills/cpp-to-rust/SKILL.md) | cxx, corrosion, RAII/templates/inheritance mapping, C++ traps |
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
- **What matters isn't in the output.** HTTP calls, database writes and GUIs are not compared, nor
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
