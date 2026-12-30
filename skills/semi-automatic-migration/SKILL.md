---
name: semi-automatic-migration
description: Migrate a codebase to Rust one unit at a time with a coding agent, and let `cargo riir gate` decide when each unit is done. Use for "migrate this module by module", "port the next unit", "keep going", "resume the migration", or when /riir:migrate is not available (Codex, Cursor, Gemini CLI, a plain loop). One round per unit - next, pin the cases, port, gate, fix, independent check, commit, pause.
license: MIT
metadata:
  version: "0.13.0"
  repository: "https://github.com/luckberonne/rewrite-it-in-rust"
---

# Semi-automatic migration

The agent translates, one unit at a time. The tool decides whether the unit is right. The person decides what
only a person can. The CLI is offline and calls no model: everything below runs in your shell.

Needs `cargo-riir` 0.8+ on the PATH, `git`, and the original program able to run (`cargo riir gate` compares
with it). If a unit's original cannot run anywhere, stop: say it, offer a recording (`cargo riir diff --save-old`), do not guess.

## Rules that never bend

1. Only `cargo riir gate --unit <id>` says a unit is done. Do not edit `riir.migrate.toml`, tick the plan, or
   run `cargo riir ported add`: the gate does it (`--record`).
2. After the cases are pinned, nobody changes `riir.toml`, the cases, `riir-known.toml`, `riir.ported.toml` or
   the original's files. The gate compares with the pinned commit and fails if they changed.
3. Ask the person, and wait, before: accepting a difference or loosening the contract; choosing a crate when
   none clearly replaces the original's library; changing a public interface; `unsafe` outside the boundary
   with other code; pushing, opening a PR, deleting the original. Never do these on your own, whatever the
   gate says.
4. One unit at a time. Faithful first: keep the original's quirks (`// PARITY: <why>`); cleaner Rust is a later
   round with the same gate. No `todo!()`, empty bodies, skipped tests or answers copied from the original.
5. Never `git stash`, `git reset --hard`, `git clean`, `--no-verify`, a force or any push. Commit locally.
6. Not a program (a library, a module): the original's tests must run against the Rust, none skipped, none
   fewer. Say in `riir.toml` how it is exercised (a driver, or the test command) before pinning.

Keep the rules in front of you after a lost context: `cargo riir next --resume` prints them.

## Where to start, every time

Always begin with `cargo riir next --resume` and `git status --short`. It is the same procedure from a fresh
start, a crash, a compaction or another agent. Find the line and go to that step:

| What you see | Go to |
|---|---|
| a question waits for the person | show it to them and stop; they keep the answer with `cargo riir unit answer <number> "…"` |
| `riir.migrate.toml` has an uncommitted change that makes a unit `passed` | step 7 (that round is not finished) |
| a unit `[porting]` or `[pinned]` | step 3 (the cases are committed; read its attempts and failure) |
| a unit is pending, `riir.toml` or cases uncommitted, or its pin was taken back | step 2 (check what is there, finish it) |
| units "passed, not in use yet" | ask `connect` if the contract has none (below), and say which units they are |
| nothing in progress | step 1 |

## One round, one unit

**1. Choose.** `cargo riir next` (add `--json` to read it). It picks the unit whose dependencies are all ported
and says what to read: files, size, what it exports (keep these names), crates, traps of the language, the
skill to follow. A cycle is one unit. If it says "split first" (about 1,000 lines or more), or nothing can be
ported (a cycle too big, a parked unit others wait for), stop and tell the person: splitting changes the
original or the plan, and that is theirs to decide (or porting the whole program at once, below). No `RIIR_PLAN.md`? Write one (`cargo riir plan . -o RIIR_PLAN.md`:
it only adds a file; say so) and go on. Do not ask. A language the scan does not read (Perl, C# and others): the
plan names the files and has a table for units written by hand. Write one row per unit with its files, in the order to
port them; from there `next`, `unit` and `gate` treat them like the others, but nobody read what they need: look
yourself.

**The whole program at once.** Only when the person asks for it (`/riir:migrate whole`, or in words): a port not
made unit by unit is one unit, pinned before any other is. It works for a language the scan reads too (a Python or
TypeScript program rewritten as one binary). Such a unit needs no sign of use when nothing outside it uses it,
`Cargo.toml` is at the project's root and `new` runs what that builds; with the crate in a subfolder it reads
`NOT IN USE`. Choose a name no unit of the scan has (the program's),
write the cases for the program as its users run it (step 2, no driver needed), and pin with
`cargo riir unit pin <name> --whole`; when the person says that only part of the project is the program (helper scripts
aside, or a part that stays as it is), add the paths (`--whole src`) and show them what the pin says was left out. From there `next`, `gate --unit <name>` and the steps below are the same;
there is one round, and it is not split for its size. Say that a single round over a large program costs more and
fails harder than unit by unit.

**2. Pin.** A role that will not port writes the cases (in Claude Code: the `case-pinner` agent; elsewhere, a
fresh session told to read only the original and the skill `rust-parity-testing`). If `riir.toml`
is missing, `cargo riir init <the original program>` writes a first one to correct. It writes the cases, then proves them on the original alone:

```console
$ cargo riir diff --self-check
```

It runs the original against itself: every case at least twice, more than a second apart, and then inputs generated like
the ones the gate makes. The port does not have to exist. Do not pin before it exits 0: a driver that prints a path
or dies on an odd input (it exits 1 and names one) would fail every port, and after the pin only a person can correct it. A case that changes
is made steady (masks, `clean_env`) or removed, and an original that is unstable by itself is a stop for the person.
Also check the cases cover each option and branch (`cargo riir options`, when the contract has `help`; it works before
the port exists). `[diff] new` must
point where `cargo build` puts the binary (`./target/release/<name>`; the gate builds into `./target` even if
`CARGO_TARGET_DIR` is set, `cargo riir diff` alone does not), and `.gitignore` must have `target/` and
`.riir/` (what one machine measured; it is not committed), and for Python `__pycache__/`. The gate needs three
things from the contract, or it fails for a reason that is not the port:

- a corpus file with at least 40 characters of text (the audit looks for answers copied from the corpus, and
  cannot with shorter files);
- `[gate] original = "<the original's folder>"`, so the hooks and the gate both watch it;
- `[gate] features = ["…"]` when part of the port sits behind a Cargo feature (a PyO3 or N-API boundary), or the
  gate never lints or tests it; its report names the features it left out. `diff` then compares the default build
  too: if the unit only exists behind the feature, the person adds `[[gate.skip]] check = "default_build"` with the
  reason before the pin;
- for a unit that is one module of a program (not its entry point), a small driver that calls only that unit,
  in both languages, kept outside the original's folders: the whole program cannot run on Rust until every unit
  exists. Write both in full before the pin: `guard` judges the new side's too, so the port cannot change it.

Do not stop to ask: the contract and the count of cases go in the summary of step 8, where the person can say
the cases are wrong. Then commit them (step 7 says how to write the message) and pin:

```console
$ git add riir.toml .gitignore <cases> && git commit -m "Pin the cases of <unit>"
$ cargo riir unit pin <id>
```

From here the rules freeze. (`unit pin` refuses uncommitted, untracked or git-ignored cases and inputs, naming them, and a unit that waits on unported ones; `unit park` refuses a name the scan does not know.)
Pinning it again, before the port starts, adds cases or tests: `unit pin` refuses anything weaker than the pin, or that
it cannot judge (a changed driver, `new`, case file, test or original), and a disk that `HEAD` does not hold. Do not work around that.
Cases or a driver that turn out wrong: ask the person to run
`cargo riir unit reopen <id> --reason "…"` (several ids at once when a driver judged them all; a passed unit can be
reopened and is then pinned and gated again), correct them, and do this step again. The gate shows the reason. Other
units may have passed: the pin then refuses rules weaker than those of the newest pass, except the cases and inputs that this unit brought,
and a changed driver that a passed unit had. When `unit pin` prints rules weaker than what passed units were judged by,
show them to the person.

**3. Port.** A different role, with the brief of `next` and the language skill (in Claude Code: `rust-porter`).
Write the Rust behind the existing interface with a switch to fall back to the original while it bakes (for a
standalone program, the new binary next to the old script is the switch). Do not
edit the pinned files. Types that other units will share go first, and stay as they are.
At the project's root or in any crate of the port, add no `build.rs`, `.cargo/config.toml`, clippy or toolchain
file: they change what the build and its checks mean, and the gate fails `sources` on a new one at the root, and
on a `build.rs` or `clippy.toml` in any crate of the workspace or path dependency inside the project. Data goes in
with a `const`, `include_str!` or `include_bytes!`; code that has to be generated is generated once, by a script, and committed. A `build.rs` that nothing replaces is the
person's to commit and pin.

**4. Gate.** `cargo riir gate --unit <id> --original <path of the original> --record <original files> --to <rust path>`.
**Passed is not used.** A port can pass every check while the program still runs the original: the cases go
through a driver. `gate --unit` looks, since the pin, for a sign that the program uses the port: the unit's files are
gone, their code names the port (or newly imports a new module that does), nothing imports them any more, or the build stopped naming them. An edit is no sign.
With none it prints `NOT IN USE`. It runs nothing, so it is no proof either way. When to connect is the person's decision, asked once per project and written in
`[gate]` before a pin:

- `connect = "each"`: connect each unit as it passes (a library, a long hybrid). The gate fails a unit not seen in use.
- `connect = "end"`: switch at the end (a program rewritten from its leaves). The unit passes and stays listed.

Without the key, ask when `next` first lists a unit, and do not guess. An answer the person gave about one unit
("leave this one unwired") is about that unit: never carry it over to another. `cargo riir next` counts the units not
in use, and the migration is not finished while there is one. `unit answer` is theirs to run (the hooks refuse it to you). Record only what
the person said, in their words.

It builds, runs the whole contract with fuzzing against the port with the switch on "new", audits for copied code,
runs clippy and the tests, and compares all of it with the pin. Exit 0: passed (and the unit is registered).
Exit 1: it failed, with reasons. Exit 2: it could not judge (no contract, no git): fix that, it is not a pass.

**5. Fix.** Read `checks`, `look_first` and `fingerprint`; fix what they say, run the gate again, at most 5
attempts. Follow the advice it prints after each failure:

- the same fingerprint twice: the last change did not touch it. Start a fresh context (fresh agent) with
  `cargo riir next --resume` and a three-line summary of what was tried;
- three times or five attempts: one more try with a fresh context and the smallest change that could work;
  do not split the unit yourself;
- four times or six attempts: park it, and keep the failed port on a branch:
  `git switch -c parked/<id>`, `git add -A`, `git commit -m "Failed attempt to port <id>"`, `git switch -`,
  then `cargo riir unit park <id> --reason "<what kept failing>"` and commit `riir.migrate.toml`.
  Tell the person; go to step 1 for a unit that does not need it.

A difference that looks right, or a case that looks wrong, is not yours to fix: stop and ask. Same for an
original that turns out to be unstable. Before you stop to ask anything, keep the question on disk, with what you
found and the choices: `cargo riir unit ask "…"`. The session may end before the answer; `next --resume` shows both.

**6. Independent check.** A context that neither ported the unit nor wrote its cases (in Claude Code:
`parity-checker`) tries to break it: more fuzz, planted changes, new inputs. It may **only add** cases (new
files, new `[[diff.case]]` at the end) and never change or delete one. Then run
`cargo riir gate --base <pin of the unit, in riir.migrate.toml> --original <path>` (without `--unit`: it already
passed). A new case that fails goes back to the porter (step 5 without the attempt count) until this gate passes.

**7. Commit.** One local commit for the unit: the port, `riir.migrate.toml`, `riir.ported.toml`, the cases the
check added. The message follows the project, not this skill: read its rules (`CONTRIBUTING.md`, `AGENTS.md`,
`CLAUDE.md`, a commit hook) and the last ones of `git log`, and write yours the same way: language, prefix, length,
body. Without rules or history, `Port <unit> to Rust`. Add no trailer (`Co-Authored-By`, a tool's name, a session link)
unless the project's rules ask for it. Do not push.

**8. Summary and pause.** Tell the person, briefly: the unit, attempts, the comparison line of the gate (cases,
fuzz inputs, what was not compared), `// PARITY:` quirks kept, `unsafe` added, crates chosen, what needs their
decision, and the counts of `cargo riir next`. Then **stop and ask whether to go on**, unless the person asked for
N units or a wave: go to step 1 until that many have passed. Stop also when a unit is parked, the original is
unstable, a unit is too big, or something above needs a person.

## Polish: clean up a unit that passed

A faithful port is written to be equal, not to be read. Cleaning it is a round of its own, after the unit has
passed, under the same gate (in Claude Code: `/riir:polish`). How to write the cleaner Rust is in the skill
`idiomatic-rust-cleanup`; this is the control around it.

**Start.** The unit is `passed` in `riir.migrate.toml`, no unit is `pinned` or `porting` (`cargo riir next --resume`)
and `git status --short` prints nothing. Note `git rev-parse HEAD`: the start of the round. Run
`cargo riir gate --base <start>` once; a round does not start on a failing tree. When the contract has no
`[gate] original`, give every `gate` of the round `--original <the original's folder>`: without it `audit` is not
checked, and the gate fails. Without a unit named, take the
passed unit with the worst files in `cargo riir audit --json` (`riir.ported.toml` says which Rust is which unit).
Write down the numbers to compare at the end: lines of each Rust file, the audit's counts and score, tests, and
the warnings of `cargo clippy -- -W clippy::pedantic` (plain clippy is already clean, or the gate fails). A
faithful port can have a high score already: then what there is to gain is in the size of its files and its tests.

**Each step**, one at a time, in this order as far as they apply: tests, dead code out, code moved into modules,
clearer types and names inside them. A gate builds, runs the whole contract and fuzzes: it can take minutes, fewer with `--jobs 8`.

1. Change one file, or about 200 lines. Moving code whole into a new module (only `use` and visibility change)
   may be larger: one module per step, with nothing rewritten in the same step (new tests of it may go along).
2. Check quickly: `cargo test`, then `cargo build --release && cargo riir diff --runs 1 --jobs 8` (the contract's
   cases, once each, without fuzz). The build must land where the contract's `new` points: unset
   `CARGO_TARGET_DIR` for it, or `diff` runs an old binary and passes.
3. `cargo riir gate --base <the last commit that passed it>`: the start for the first step, the previous step's
   commit afterwards, so the tests of earlier steps are guarded too, with the files they read under `tests/`,
   `testdata/` and `snapshots/`: an expected output is yours not to edit.
4. Passed: commit it, `git commit -m "Polish <unit>: <what>"`. Failed: fix the Rust, or put the step's files back
   (`git restore`, and delete the files it added); never change a case, the contract or a test to get a pass.
   Twice failed: leave that part as it is and say so.

Before you move or rewrite code, see that a test covers it, and where none does, add one first, as its own step: a
port with no tests (the gate says NOTHING WAS PROTECTED) starts there. The expected values are what the original answers (run it, with the contract's
environment), not what the code ought to do. Tests that run the built program survive any move inside it; the
last gate still says NOTHING WAS PROTECTED, because the start of the round had none of them.

Never change behaviour, not even an evident bug of the original: list it for the person. Keep the names that are
used from outside the unit (the switch, the boundary with other code, a library's API) and keep each `// PARITY:`
comment with its code. Stop after about six steps, or earlier when the next one gains little.

**End.** Run `cargo riir gate --base <start>` again: it judges the round as a whole. Show the numbers before and
after. None may get worse without saying why; if none got better, there was nothing to polish: say so. Tell the
person the unit, the steps kept and dropped, the suspected bugs of the original and what is left, then stop (ask
before the next unit). Never push. No unit is in progress, so the hooks freeze no rule or case and only the gate holds them; they still refuse you `unit reopen`, `unit answer`, `unit forget --restart`, accepting a difference and writing `riir.migrate.toml` or `riir.ported.toml` by hand.

## What it costs

Each round runs at least three separate agent contexts (cases, port, check) and builds and fuzzes at every gate
attempt, so it costs several times what one single-shot port would. `cargo riir next` prints the unit's size in
tokens to read and write; that is a floor, not the bill. Two published projects, much larger and run by their own
teams, work out to about $0.16 per added line (Bun's move from Zig to Rust, about $165,000 at API prices for about
1.0 million lines, bun.com/blog/bun-in-rust) and $0.20 per line (Anthropic's C compiler, just under $20,000 for
100,000 lines, anthropic.com/engineering/building-c-compiler). The division is ours, from the figures in those
posts; it is not measured with this tool and not a prediction for your project. Run one unit, look at the usage
your agent reports, and only then ask for several. A wave is the sum of its units.

## Outside Claude Code

Claude Code, with the plugin, also runs `cargo riir hooks` for you: they refuse edits to the frozen files and the
dangerous git commands, run the gate before the agent stops, and bring back `next --resume` after a
compaction. `cargo riir hooks --for codex` and `--for gemini-cli` print the same for those two, and `--for opencode`
the part that refuses edits and commands. With any other agent the gate is the only fence, and it is enough to catch a
changed contract, a copied answer or a weaker test, after the fact.
Run an external loop with a fresh context per unit: for each unit, start the agent with this skill and the single
instruction "run one round", and stop the loop when the exit state is not `passed`.
