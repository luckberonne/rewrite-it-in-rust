# cargo riir in depth

Everything the README leaves out about `scan`, `plan`, `crates`, `diff`, `status` and `audit`. Every command was run against 0.8.0 (see the README for the short version).

`scan` and `plan` also state the licence of the original (from LICENSE/COPYING files, package manifests or
SPDX headers): a port may count as a derivative work, so settle that before starting.

What counts as the program: not dependencies (`vendor/`, `node_modules/`…), generated files, or documentation,
examples and benchmarks (`docs/`, `examples/`…, unless there is code nowhere else). Nor a `deps/` folder of copied
libraries: it is taken for one when a folder in it has a licence file that differs from the project's, which does
not prove that nobody there edited the code. Nor a `playground/` or `playgrounds/` folder where packages are tried
out: only when its own `package.json` files are marked `private` and the repository has a package outside it that is
not, so one that is published, or an application with nothing published next to it, counts. A package nested inside
another one of the folder does not need the flag. The output says what it left out of `deps/`, docs, examples and
playgrounds, and `--all-dirs` counts everything.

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


Then prove the port. From [`examples/wordfreq`](../examples/wordfreq) — a Python script and two Rust ports:

```console
$ cd examples/wordfreq && cargo build --release && cargo riir diff
🦀 cargo riir diff — 47 inputs

  ✓ 47 match   ✗ 0 differ
  ≈ 2 of 47 matches compare only the exit code: both programs fail without output
  ≈ stderr is not compared, e.g. no arguments: exit 1, old: IndexError: list index out of range, new: usage: wordfreq <file>
  compared: exit code and stdout, byte for byte
  stderr differs in 2 of 47 case(s), ignored by the contract

  ⏱  old 0.82s · new 0.12s → 🚀 7.1x faster
  (median of 3 run(s), wall time incl. process start-up; use hyperfine/criterion for real benchmarks)

  ran 47 case(s) · largest input 49 KiB
  clean_env fixed LANG=C TZ=UTC: a port that depends on them passes
  → every input is under 64 KiB (largest: 49 KiB): a port that reads only part of a big file passes. Add one big input.
  → one time zone only: add a case with `env = { TZ = "America/Argentina/Buenos_Aires" }` if the program reads the zone.
  → `--fuzz` was not used: add `--fuzz 200` to try inputs nobody wrote.

  Parity holds on every input. Ship the PR, keep the corpus. 🦀
```

```console
$ cargo riir diff --new './target/release/wordfreq-naive {}'
🦀 cargo riir diff — 47 inputs

  ✓ 10 match   ✗ 37 differ, in 4 ways
  ! new replaced on the command line: this run does not check the contract as written
  compared: exit code and stdout, byte for byte
  stderr differs in 2 of 47 case(s), ignored by the contract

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

  ✗ no arguments
     db715159 · old: exit 1 (IndexError), new: exit 101 (panic in src/bin/naive.rs: usage: wordfreq-naive)
     exit status differs: old 1, new 101

  ✗ missing file
     1c349016 · old: exit 1 (FileNotFoundError), new: exit 101 (panic in src/bin/naive.rs: read failed: Os)
     exit status differs: old 1, new 101

  ✗ tests/parity/gen-01-es.txt
     like tests/parity/sigma-marks.txt · d79e2069 · stdout: a number
     stdout differs at line 1
       old:     143 corazón
       new:     529 n

  …32 more, each like one of these (use --show or --json)

  ⏱  old 0.83s · new 0.12s → 🚀 7.2x faster
  (median of 3 run(s), wall time incl. process start-up; use hyperfine/criterion for real benchmarks)

  ran 47 case(s) · largest input 49 KiB
  clean_env fixed LANG=C TZ=UTC: a port that depends on them passes

  Blazingly fast and blazingly wrong. Fix the diffs before you post the benchmark.
```

The naive port assumed ASCII. It passed the author's quick manual test in English. It failed on the
first accented word. That's the whole point of this repo. Failures are put together by how they fail, with the
shortest example first: 37 failing cases are four things to look at.

A C example is in [`examples/c-to-rust-jsmn`](../examples/c-to-rust-jsmn): the jsmn JSON tokenizer ported behind its own header, checked with the upstream test-suite and `diff --fuzz`.
A JavaScript one is in [`examples/js-to-rust-semver`](../examples/js-to-rust-semver): npm's `semver` against the crate of the same name, which gets one yes/no question in ten wrong, and a hand port that gets none wrong.

Not finished yet? `cargo riir diff --update-known --allow-new` writes the cases that fail today, and how, to `riir-known.toml`.
From then on only new failures fail the run, and the list only shrinks. It is not called parity until the list is empty.

`cargo riir init legacy/wordfreq.py` writes a first `riir.toml` to correct: the command of the original,
`new` in `./target/release/`, the inputs in `tests/parity/` and `[gate] original`, without which the
gate's `audit` cannot look. It adds `target/` and `.riir/` (and `__pycache__/`) to `.gitignore`. It tells the
command from the file for Python, JavaScript, Ruby, Perl, PHP, Lua and shell; for the rest give
`--old './build/tool {}'`. It never replaces a contract, and it writes no cases.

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

It also takes `[diff.env]` variables for every case (`env` and `unset = ["HOME"]` in one case), `[[diff.replace]]` regexes for timestamps and temp
paths (for some `case`s or `output`s only, and with `numbered = true` to keep ids apart), `float_tolerance`, and `[[diff.compare]]` to compare JSON by its values or lines in any order.
Programs that write files: `{out}` in the commands is a new, empty directory for each run
(`tool {} {out}/report.json`), and `files = { compare = ["out.json"] }` covers the ones written where the
commands run. `cwd = "fresh"` starts every run of every program in its own empty directory (`{root}` is the
project; `fixture = "dir"` is copied in first and never modified) and compares what is left there. `before = "git init -q"` and `steps = ["add x", "list"]` in a case run a program that remembers state step by
step, comparing every step and naming the one that differs. Missing, extra and different files fail like any other output, with the file and the line.
With `before`, `.` in a case is the directory it filled. `[diff.fuzz] generator` can use `{root}` too. When both programs hit the
same limit on a generated input, nothing is compared there; a few such inputs are kept in `.riir/findings` to look into.
If both programs fail without output on every input, the run fails too: agreeing on nothing is not parity.
A program that can't run in any case (not there, not executable, its interpreter missing) is named with what to check,
and no generated input is kept in `.riir/findings`: there is nothing to learn from them.
The report says what a match means: `byte for byte`, or which rules the matches needed. It also plants
one-character changes in the outputs, in memory, to check that your masks still let `diff` notice a wrong port.
stderr that differs is reported even when you don't compare it (`--compare-stderr`), and when a timestamp or a pid
changes between runs, the report prints the mask for it: you decide whether to use it.
Each input runs three times and the answers must agree, which catches many ports that are right only sometimes (a race, `HashMap` order).
`--fuzz 200` adds 200 inputs mutated from the corpus (unicode, invalid UTF-8, CRLF, edge numbers,
shuffled lines…): a port that only memorized the corpus outputs passes the corpus and fails these.
Each kind of failure is shrunk to the few bytes that matter, still failing for the same reason, and saved in
`.riir/findings/`. The printed seed replays everything. The naive port of [`examples/wordfreq`](../examples/wordfreq), run as `cargo riir diff --new './target/release/wordfreq-naive {}' --fuzz 200 --seed 1`:

```
✗ fuzz:1:39
   131 cases like this · d79e2069 · stdout: a number
   from tests/parity/sigma-marks.txt: flip a bit
   shrunk from 35 to 4 bytes (26 runs)
   input: "aéa"
   saved in .riir/findings/fuzz-1-39.txt
   stdout differs at line 1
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

When `[diff.fuzz]` is not the one of the base, or there are more files and cases to mutate, `gate` runs the generated inputs with both.

With a generator, `--fuzz N` is N inputs in all: half from the generator, half mutated (all from the generator if the
corpus has nothing to mutate), and the report counts both. The same seed gives the same inputs if the generator is
deterministic. A generator that repeats an input is asked for more seeds; with fewer inputs than asked, the run goes
on with those it has and the report says so (under `gate --unit`, at least 100 generated inputs in all). One that
fails, takes longer than `timeout`, prints nothing, prints more than 1 MiB, or has less than a tenth of what was asked
(or one input for several) stops the run with the seeds to try it by hand.
Which options does no case run? With `help = "--help"` in `[diff]` (or `help = { old = "-h", new = "--help" }`),
`cargo riir options` runs both programs' help (before the port exists, the original's alone) and reads the options out of it, those only shown in the usage or in an example included: the ones the original documents and
the port does not, the other way round, and the ones no `[[diff.case]]` (`args` or `steps`) and no `[diff.fuzz] args` runs (a port that
accepts a flag and ignores it is what a case list misses). It prints a `[diff.fuzz] args` list to paste, with a warning
on options that write or delete. Help text has no standard, so it counts the lines that start like an option and could
not be read, and says so when it found none. It is a report; `--fail-on-untested-options` makes it a gate.
Set `LC_ALL=C` in `[diff.env]` first if the original translates its help. A command whose program is `find` or `rm` is not run for its help.

Which code does no case run? `cargo riir coverage` runs the original once on every case (`--fuzz N` adds generated inputs) and lists the files that no case loads, the functions that
none calls, the longest first, and the lines that none runs inside the others. A port can leave all of that out and pass, so write a case for each, or know why there is none. For a
program in Python (3.8 or later) or Node.js nothing has to be installed, and the files of the original are not touched: it runs slower, so the time limit is ten times longer. For any other
language, run its own coverage tool on the cases and give what it writes: `--lcov lcov.info` (gcovr, grcov, c8 and coverage.py write that format). The original is `original` in `[gate]`,
or `old_sources`, or `--original PATH`; when none is set, it is all that ran in the project, and files never loaded cannot be listed. Python is counted by statements and JavaScript by
lines. It cannot watch a program inside a container that the contract starts, under `python3 -I`, `-E` or `-S`, or when `old` itself sets `PYTHONPATH`, nor TypeScript that a loader such as tsx translates
on the way (build it and give the built files), and exits 2 when nothing could be measured. It is a report:
`--fail-under PERCENT` makes it exit 1. A line that runs is not one that is checked, since the case may print nothing of what it did, so a high number proves little; what it lists is
what is certainly not tested.

A port can agree on every case and still take minutes, or fail, on one very long line. `cargo riir diff --grow` runs every case once and then both programs on inputs of 8, 64 and 512 KiB: under the
arguments of every case, the longest input it has, repeated, with and without line ends, and each sign found in any input, alone and between letters. A case with an input and a stdin
grows one at a time. It fails (exit 1) when the port takes 16 times longer or more on an input 8 times longer and the original's time grows clearly less, when only the port goes over the
time limit, or when an answer differs, even in one of two runs. Being slower by a constant is only mentioned, and less than 100 ms of work is not judged. It exits 3 when something was not
compared, such as inputs that take the original over its limit, or when its 120 seconds ran out (`--grow 600`: 600). The inputs it finds are kept in `.riir/findings`, each with its case.
Use a release build on an idle machine. It needs the original, not a recording, and a pass speaks only of these kinds of input.

A port can also agree on every case and panic in `tool | head`. Rust ignores the signal that ends a program in C when nobody reads its output, so `println!` panics there, and a program that drops the error of its
last write ends well on a full disk. `cargo riir diff --broken-output`, or `broken_output = ["closed", "full"]` in `[diff]` (which `gate` reads too), runs both programs once more at the end, on the case that prints the most: with
a pipe that nobody reads, and with `/dev/full` as output (Linux). It fails when the port panics or does not end, when it says something or ends with another code where the original ends quietly or by the signal, and when the
original fails on the full disk and the port exits 0. The port may do better than the original, and the words of the error may differ. A difference that is fine is accepted like that of any case, by its name (`--accept "[broken output] closed"`), unless the port panics or hangs; the list of known failures does not cover these. It is not tried on Windows, with a recording, through a container, or when `--case` or `--failed` leaves cases out; the report says so.

Before you fix the cases, `cargo riir diff --self-check` runs the original against itself: every case at least twice, more than a second apart, then 200
generated inputs (`--fuzz N`). Whatever differs there is the original or the driver that calls it, and no port could match it. The port does not have to exist.

It also fails when the original dies the same way every time: a signal, or, where the contract compares stderr, the trace of Python, Node, Perl, Ruby, Java,
Go or Rust, which no port can print. It gives one command to replay it. Every language is looked for, because `old` can name a driver that runs the original in another one. A Perl `die` without a newline counts when `old` names `perl`, or when the file it points to is Perl by its ending or its first line, or, with neither an ending nor `#!`, has a line starting with `use strict`, `use warnings`, `my $`, `package` or `die` near its top. Ways out: make
the driver answer to any input; `stderr = "warn"`, when a port needs only the same exit status and stdout; or, when that stderr is how the original answers,
`expected_crashes = ["<text it has>"]` under `[diff]`, which quiets this check for generated inputs and cases alike and changes nothing that is compared. An
`[[diff.accept]]` entry is for one case, and is the only way for a signal.
A trace in a stderr that is not compared is only mentioned. The check reads what the program prints, so a driver that catches the error and prints only its
message is an answer, and so is a stack that a Node program prints by itself; a trace of another language is not recognised.

It also warns when an output holds the path of the original's file (a usage line with `$0`, Perl's ` at <script> line N`). A port that carries that
path fails `audit`; let it print its own name and map both with `[[diff.replace]]` before the pin.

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
see it keeps apart: cases with the same input file (a hard link is that file too) never run together, and neither does anything when
`[diff.files] compare` lists paths (every case may write them). For the rest, say `serial = true` under `[diff]` or in a
`[[diff.case]]`. A load can cause a timeout, so a case that times out, dies or answers differently while others run is
run again alone before it is reported, and no speed is claimed from cases that ran together. `--fail-fast` runs in order.

In CI, `--junit riir-junit.xml` writes a report any JUnit viewer shows, and the action installs
the prebuilt binary (checksum verified). [`examples/github-actions/riir.yml`](../examples/github-actions/riir.yml)
is a ready workflow: scan, parity with generated inputs, status, audit, and the reports as an artifact.

```yaml
- uses: luckberonne/rewrite-it-in-rust@v0.14.0   # puts cargo-riir on the PATH
- run: cargo riir diff --fuzz 200 --seed 1 --junit riir-junit.xml --markdown >> "$GITHUB_STEP_SUMMARY"
```
`cargo riir guard --base origin/main` fails a pull request that makes the contract weaker (wider `replace`, higher tolerance,
fewer inputs, a longer list of known failures…); see the parity skill.
It also compares what the files the cases use have in them: `[diff] fixture` and each case's `fixture`, `stdin` and `input`, and the words of `args`, `before` and `steps` that
name a file or folder the base had (with `cwd = "fresh"`, those written with `{root}/`). One that was edited or is gone is for a person to look at, and so is a file added to a `fixture`,
since the programs see it: only what the base's own `.gitignore` files ignore, and what a command writes there after `>`, `-o` or `--output`, are passed over. Elsewhere new files are not. A word
after `>`, `-o` or `--output` is what the case writes and is not compared; a name built by a glob or glued to an option (`-fdata.txt`) is not seen.
When a word names a folder that has `src`, `tests`, `benches` or `examples` in it, the `.rs` files under those are skipped: they are the project's own code and tests.
### `cargo riir gate`: one verdict on a ported unit

`cargo riir gate --base <commit> --original legacy` answers "is this ported unit good?" for an agent in a loop and for CI. `<commit>` is
where the cases were pinned, before the port: the gate compares with that commit, not with the working tree, so editing the rules does not
help. It runs every check, even when one fails, and each is `pass`, `fail`, `not checked` (which fails) or `n/a`:
`sources` (the original's files, with no new file in its folder, and what they import when the contract names a file and not a folder, `riir.ported.toml`, `build.rs`, `.cargo/config.toml`, `rust-toolchain*`, `clippy.toml`, the `build.rs`, build script and `clippy.toml` of every other crate of the workspace or path dependency inside the project, patched ones too, and the `clippy.toml` of the folders above them, `[lints]` and what decides the tests in `Cargo.toml` (`[[test]]`, `harness`, `test = false`, `required-features`, `build`, `[patch]`, panic and overflow profile keys) are as at the base; `--original` must be the contract's),
`guard`, `build` (each profile and platform that the contract runs from `target/`), `diff` (the whole contract plus `--fuzz`, default 200, a new seed each time, printed), `compared` (a complete run that compared real
output; with `old_recorded` nothing can be fuzzed, so it is `not checked` unless declared `n/a`), `audit` (no code of the original, no copied answers, no runtimes or processes the base lacked), `gaps` (see below), `clippy` (also: no new `#[allow]`),
`tests` (they pass, as many run as at the base, none newly ignored), `assertions` (the text of the base's tests, see below) and `original_tests`. A `tests` or `assertions` that passed with no test to hold the port says `NOTHING WAS PROTECTED`, has `protected: false` in `--json` and is counted next to `PASS`. `--json` adds a `fingerprint`: the same problem gives the same text at the next attempt,
so a loop can tell it is stuck. `--jobs N` runs N cases of `diff` at a time, as `diff --jobs` does (same default of one, same warnings, listed under `diff`); the verdict is the same. With `--unit` there is one more check, `inputs`: a run that passes a unit has no `--seed` and at least 100 `--fuzz`, because inputs known before the port can be fitted by it. Exit 0 pass, 1 fail, 2 could not judge (no such base, not in the history of `HEAD`, no contract).

When `diff` fails, the report shows the shortest case of each of the four most common ways: the input after shrinking and the file that keeps it,
what differs, and the first line as each program prints it (`examples` of the check in `--json`, one for each of `details`). A written case (of the corpus
or the contract) that was not compared because both programs hit the same limit fails `diff` too: give it an input that ends, or raise `timeout`,
in the commit that pins the cases. A generated input that does so is only named, while `cargo riir diff` alone exits 3 for both.
A check that does not apply is declared in `riir.toml` with a reason, and `guard` fails a declaration that the base did not have:

```toml
[gate]
original = "legacy"            # what `audit --original` reads; or pass --original
original_tests = "pytest legacy/tests --port ./target/debug/port"   # optional: the original's own suite, run against the port
original_tests_count = 41      # optional: how many tests it has; fewer running fails
connect = "each"                # optional: "each" fails a unit the program does not use, "end" lists it
original_tests_expected_failures = 2   # optional: how many of them the suite marks as expected to fail (pytest xfail, TAP TODO)
runs = ["git", "tput"]         # optional: programs the original starts, which the port may start too
container = "riir-gate"        # optional: run every gate in a container of this image, without network
features = ["python"]          # optional: Cargo features to build, lint and test with, besides the default ones
[[gate.skip]]
check = "audit"
reason = "the original is a service we cannot ship"
```

The original has to be in the repository: what is outside is in no commit, and `sources` cannot say that it did not change. A link in the original or in the
cases is compared as a link, and then what it leads to is compared as well; one that leads to something no commit has fails while that something exists.

`original_tests_expected_failures` is the number that the suite gives when it runs against the original, `xfailed` and `xpassed` together; `original_tests_count` includes them.
Any other number fails, and so does every skip.

`cargo riir gate --container IMAGE` runs all of the gate in a container with docker or podman: the build, the original, the port, the tests. It has no network and no process of this machine, and nothing
is mounted in it, because a pipe or a socket in a shared folder is a way out too. The repository is copied in with its history and the sources of its crates (`cargo vendor`, which downloads
those that are missing before the container starts), and what cargo built is left out, so each run builds from nothing and takes longer. The units that passed and the inputs that were found are written back, unless somebody changed the same file here meanwhile, which is an error. When this program is stopped, the container goes too. A port that asks a process outside for the answers fails there, and the report says `in IMAGE without network`.
With `container` in `[gate]`, committed before the first pin, every `gate` runs so, `guard` fails its removal or change, and another image in `--container` is refused. A name such as `riir-gate:latest` can be built again with something else in it: a digest cannot.
The image needs cargo, clippy, git and what the original needs; [`examples/container`](../examples/container) has one for Python. The original cannot use the network there, nor start `docker` itself. All that the cases, the links and the path dependencies name must be in the repository: a file that is not there gives the same error in both programs, so the gate refuses to start when `riir.toml` or a link names one outside. It runs on Linux and macOS, from a normal clone (not a linked worktree). `cargo-riir` is copied in if it runs in the image (the static build for Linux always does), and otherwise the image must have the same version.
It does not stop a port that starts the original from the copy: that is what `audit` looks for. Nor somebody who sets out to imitate the container (its mark, and a network taken away by hand): as with the rest, the gate that counts is the one of CI.

Code behind a feature that nothing turns on is never compiled, so it is never linted or tested: without `features`, `build` and `clippy` name the features of
`Cargo.toml` that they left out. With it, `build` uses them, and `clippy` and `tests` run twice, without and with them (code for `not(feature = …)` leaves the second build),
so the counts of `tests` add both runs, and each is held against the same run of the base.
`diff` runs the whole contract on the default build too, with the same generated inputs, and fails if either differs: `cargo install` ships the default one.
`new` has to name the program (`target/debug/port`): `cargo run` builds it again without the features.
When the unit only exists behind a feature (a PyO3 extension), a person declares `[[gate.skip]] check = "default_build"` with the reason in the commit that pins
the cases, and the `diff` line says that the default build was not compared. In a workspace, write `package/feature`. `guard` fails a feature that was taken away, and, like any change to the contract,
one added after the pin is for a person to commit.

`runs` is for a program that runs other programs. It counts only as far as the base had it, `guard` fails a program added later, and the report lists each place that starts one.
The code must name the program where it starts it (`Command::new("git")`, or a constant of the same file). `audit` still fails when `runs` has the original, what runs it, or a file of
the project; when an argument or a string of the port runs the original, its interpreter or a script of the project, also through `sh -c`; when any string of the port is the name of that interpreter (`const P: &str = "python3"`); and when the port has the string `PATH` in its code other than to read it.
It reads text: a command put together while the port runs (`format!`, bytes, a file it reads) is not seen, and a declared shell can run anything, so declare `sh` only when
the original cannot do without it, and read the places the report lists.

`gaps` reads the shape of the code and `assertions` the text of the tests; neither runs anything, so both have limits. `gaps` fails on what is certain
(`todo!()`, a panic or a comment that says the work is not done) and only lists the rest, and a mature crate has some: of 205 crates in a local cargo registry, 33 have a
certain gap (almost always `unimplemented!()` for a platform, or a `TODO` comment). Padding is found when a line only moves names (`let _d = _a + _b;`), not when it calls something.
`assertions` also fails when a file that the base had under a `tests`, `testdata` or `snapshots` folder, and that is not a Rust source, was edited or is gone: the expected
output a test reads can make it agree with anything. New files are fine. A file that the tests write and that is committed shows up too: have them write under `target/`. Expected
output kept in other folders is not watched, and a test pointed to a new expected file passes, like an edited `let` literal. The known list, the files under `inputs`,
`old_recorded` and the files the cases use are `guard`'s to judge. An LFS file is compared with its pointer. No other git filter is run, and which files are under one is read from the
base: while git's index has the base's version of such a file, and the file has the size and time the index noted, the report names it as not compared, so an edit that keeps both
and is not staged passes. A file written since (even a `touch`) fails as not comparable; `git status` records it again if it holds the same. `assertions` counts an assertion only where something runs it: in a test, in a helper whose name is used elsewhere, or in a closure that is called. A helper that only another
uncalled helper uses still counts, and an assertion inside a macro the gate cannot expand is not read. `sources` also watches the script that `original_tests` names, but not what that
script calls or the folders it names. A file added to the original's folder is not a change of the original.
Imports are read as text, so `sources` does not see one that is put together while the original runs, nor what a Makefile or a submodule adds: name the folder in `original` when you can.
A file that the original imports and that calls the port now is listed: there the port is compared with itself, so keep a frozen copy as the original.
An original or cases in a git submodule are compared with the commit of the submodule that the base names; when that commit is not here, the check says so and does not pass (`git submodule update --init`).

#### What a pass proves, and what it does not

`gate` was attacked as a cheating agent would: about forty ways to a green verdict on scratch projects (`tests/gate_cheats.rs` keeps the ones that matter). A pass says:
the port, built from the committed rules, gave the same answers as the original on the contract's cases and on inputs drawn after the port was written; it is
not the original, a copy of it, a program it launches or a table of its answers, as far as the source can say; its tests are the base's, as many and as strict; and
the rules were not changed, in the files the gate knows. It does not say:

- **The environment is honest.** The gate runs where the agent runs. A `cargo` or `git` earlier on `PATH` (not seen at all), `CARGO` pointing elsewhere, `RUSTC_WRAPPER`, a test runner, `RUSTFLAGS`, or `PYTHONPATH` and other
  loaders for the original (which can record its answers for the port to read) change what was judged. The gate prints the names of the last kind as `note:` (JSON `caveats`), never fails on them, and cannot tell a tool from a trick.
  A config outside the project (`~/.cargo/config.toml`) is the same. Run the gate that counts in CI, from a clean checkout, with `--base` as the pin.
- **Nothing outside the source is read.** A port that talks to a process that is already running (a socket, a named pipe, a file another program fills) has no spawn in its code. Static reading cannot see it; `gate --container` does (below).
- **`riir.migrate.toml` is believed.** A pin moved by hand, or a unit set to `passed`, is not compared with anything. `unit forget` refuses a pinned unit, parked or not, that is still in the scan, or whose files are still there when only the plan names it, which closes the way through the tool; editing the file is for the hooks and for review. `gate --unit` adds a note when the pin differs from one the committed history of the file gave, unless it moved forward over a change to the contract, a case file, a test, the original or a program that the commands run (notes and the port's code are none of these) and nothing got weaker, which is what a second `unit pin` asks (to tell, it runs the tests at that older pin once more).
- **The cases are the contract.** An option no case and no `[diff.fuzz] args` runs can be left wrong, or special-cased for the one value a case uses. `cargo riir options` lists those.
- **The audit reads names.** It finds `Command`, `libc::system`, declared `extern` functions, launcher crates and paths pasted by a macro, in every file the build can reach (hidden and ignored ones included, and files pulled in by `include!`); a spawn written in a way nobody listed passes until it is. With `runs`, what a declared program is told to do is read the same way.

PATH is the project's folder, or its `riir.toml` or `Cargo.toml`. It writes nothing, except `--record <original files> --to <rust path>`, which registers the unit (as `ported add`) when it passes, and `--unit <id>` (next section). Over MCP it
is the `gate` tool, offered only with `--allow-diff`, since it runs the contract's commands and cargo. It keeps the unpacked base in the
temporary folder only while it runs, and its build of the base in `target/riir-gate-base`.

### A web server instead of a program

`cargo riir http -- COMMAND` starts a server, sends it the requests of a file, prints the answers and stops it. With it in `old` and `new`, a server is compared as any other program:

```toml
[diff]
old = "cargo-riir http --json -- python3 -m flask run --port {port}"
new = "cargo-riir http --json -- target/release/server"   # reads the variable PORT
inputs = ["requests"]
```

A file of `requests` is written as the `.http` files of the editors:

```http
POST /items
Content-Type: application/json

{"name": "one"}

### what it kept
GET /items
```

`@name = value` before a request gives `{{name}}` its value from there on. The host of a request is left out, since the server is the one that was started. Without the `###`, a request is a part of the one above it: `diff` stops at such a file and `http` warns. A request with a variable that has no value, a body from a file (`< ./a.json`) or a script of the editor is not sent, and its place says so: look at what
`cargo riir http --file FILE -- COMMAND` prints before trusting a new file.

The server takes its port from `{port}` or from the variable `PORT`, on `127.0.0.1` or `localhost`, and stays in the foreground. It lives for one file, so what the requests of a file leave behind
is seen by the next ones of that file only; what it writes to disk needs `cwd = "fresh"`. The status, the headers in the order of the alphabet and the body are printed. `Date`, `Server` and the headers that say how the
message is sent (`Connection`, `Keep-Alive`, `Transfer-Encoding`, and `Content-Length` except for `HEAD` without `--json`) are not, nor the version of HTTP, the text after the status, the `1xx` answers before it and the headers after a body in chunks. In what is printed, `Allow` is sorted, and the port is written `{port}` in the links to this machine. `--without NAME` leaves another header out, such as `ETag`.
`--json` prints JSON bodies in one layout, with their keys in order, because no two libraries write the same blanks: numbers keep their value and `1` is not `1.0`. `--cookies` sends back the cookies that the server sets, for a session; their path and dates are printed
and not followed. Redirects are printed and not followed.

A server that does not start, ends before it listens, answers none of the requests nor a last `GET /`, cuts an answer or gives no whole one in `--timeout` seconds (8) fails the case, also when both do the same. One that answers some and closes the connection at others is compared as such. What the server prints is shown when it fails, and always with `--log`.

`--fuzz` changes the requests and always sends a message that is well formed: a line that is no header is shown as `(not sent: …)`. It asks for pages that are not there, so the port needs the same answer for them, or a mask. Start one worker: with several, each has its own memory, and the original disagrees with itself.
What is not compared: requests at the same time, WebSockets, HTTP/2 and TLS, how an answer is split while it is sent, and a value that an answer gives and the next request needs, other than a cookie. Two runs at the same time (`--jobs`) have different ports, but a port written to look for the original's server could find it: `gate`
does not see that, so read what it connects to.

### A library instead of a program

A library has no command to run. `cargo riir driver python > drivers/riir_call.py` prints a program that imports a module, calls one of its functions with
the input as text and prints what it gives; the same file runs both sides, for a port that Python imports (PyO3, maturin):

```toml
[diff]
old = "python3 drivers/riir_call.py slug"
new = "python3 drivers/riir_call.py target/release/libfast_slug.so --without slug"   # or the name of an installed module

[[diff.case]]
name = "slugify"
stdin = "corpus/a.txt"
args = "slugify --kwargs '{\"sep\": \"_\"}'"
```

It prints values with their types (`1` is not `1.0`, a tuple is not a list), exceptions with their message, and arguments that the call changed. An object is
shown by its class name and its public attributes: private ones, constants of a class that are instances of it, classes written inside it, what Python itself adds to an `AttributeError`, `NameError` or `ImportError` (`name`, `path`, `obj`), the cause of an exception and the kind of an iterator are not compared. `--then str` or
`--then .to_dict` turns the value into something else first, which an enum made in Rust needs (`--then int`), and `--attributes` accepts an object that also has items or a length. `--bytes`, `--lines` (a call for each line) and
`--json` (the input is the list of arguments) read the input in another way. A value of a kind it does not know, a module that does not import or, with `--without`, a port whose
Python side imports, reads or runs the original's files or starts a program (a copy of them, and what Rust reads when it runs, are not seen; what Rust starts is for the gate's audit) stops it with SIGABRT, which `diff` never takes for a match (on Windows there is no such signal: two of these look like two equal failures, and
`diff` says that only exit codes matched). Tracebacks, warnings and the time of a single call are not compared: starting Python is most of each run. The driver
is your file once printed: commit it before the pin, and a new version of the tool does not change it. Commit an empty crate with its `Cargo.toml` too: the gate's
audit fails on a dependency that can run Python, such as `pyo3`, unless the base has it.

`cargo riir driver javascript > drivers/riir_call.mjs` is the same for a port that Node.js loads (napi-rs, or wasm-bindgen for Node.js):

```toml
[diff]
old = "node drivers/riir_call.mjs ./slug.js"
new = "node drivers/riir_call.mjs target/release/libfast_slug.so --without ./slug.js"   # or the name of an installed package

[[diff.case]]
name = "slugify"
stdin = "corpus/a.txt"
args = "slugify --args '[{\"sep\": \"_\"}]'"
```

A promise is awaited and shown as one, and one that never settles stops the driver. In `args`, write an empty object as `{ }`, since `{}` is the file of the case. The order of the keys of a plain object, of a `Map` and of a `Set` counts, and so do `-0`, `undefined`,
holes, hidden properties and symbols. An object of a class is its name and its public properties, those of the class included, in the order of the alphabet: not those that start with `_` or `#`,
nor if they are hidden. `--new` makes an object of a class: without it, a function that only fills `this` and has no methods gives `undefined` for every input. The stack of an error is not compared, nor the `code` that napi-rs puts in every error (`GenericFailure`). A function, a `Proxy`, a promise inside another value and an object of the runtime (`Blob`, `WeakMap`)
stop it; `--then` takes `String`, `Number`, `Array`, `JSON` or a `.method`. `--without` takes a package, a file or a folder (give the folder when the original has several files: a file is only itself), needs Node.js 22.15 or later, and stops at an import, a read with `node:fs`,
or a program or a worker that JavaScript starts; what Rust starts is for the gate's audit, and what it reads when it runs is not checked. Node.js has no audit hook, so code written to get around it can: read the JavaScript
of the port. TypeScript works as far as Node.js itself loads it (types that can be left out, not `enum`); build it otherwise.

Neither driver, for Python or JavaScript, shows whether two places hold the same object or two equal ones (`[row, row]`), whether a function gives back its own argument or a copy, or whether an object is frozen; the one for JavaScript
shows a getter of a plain object as its value.

When the original's language does not load the port (a crate for Rust programs), `cargo riir driver rust > drivers/riir_call.rs` prints the other side: a program with no
dependencies that writes a value of Rust with the same text as the driver of the original.

```toml
# Cargo.toml
[[bin]]
name = "riir_call"
path = "drivers/riir_call.rs"

# riir.toml
[diff]
old = "python3 drivers/riir_call.py slug"
new = "target/release/riir_call"
```

You write the top of it: `STYLE` (`Python` or `JavaScript`), one arm of `call` for each function of the contract, an `impl From<Error> for Raised` that gives each error the name that it has in the
original, and an `impl Show` for each class. This part is a claim that `diff` cannot judge (a name or a field that it makes up looks right), so keep logic out of it and read it in review. An argument that
`call` does not read, a function that is not there and half a surrogate pair in JSON stop it with SIGABRT; an arm that ignores the input does not. `--attributes` and `--new` are taken and do nothing, since they are about how the original is shown. `HashMap` and `HashSet` do not compile there: their order changes at each run. Commit it before the pin, with the
functions as `todo!()`, since it does not build without them: `guard` then tells of any change to it, and to what builds it, when `new` runs a program called `riir_call`: keep that name.

It has no way to write an exception inside another value, an iterator that fails halfway, something thrown in JavaScript that is not an `Error`, or a `Uint8Array`: leave those out of the contract, or test them in another way. `--then` helps when the function returns such a value (`--then .hex`), not when it throws it.
With `--json`, only UTF-8 without a mark at the start is read as Python does.

### `cargo riir next`: the next unit, and where the migration stands

For an agent that may lose its context at any moment. `cargo riir next [path] [--json]` picks the unit to port: nothing internal missing
(a cycle counts as one unit, offered when small enough to port whole, otherwise the plan's cuts come first), units whose imports were all
followed before those that may hide a dependency, then the order of `RIIR_PLAN.md` (rows you moved count, rows you ticked are done), skipping what
`riir.ported.toml` has and what is parked. It prints the files, lines and an estimate of tokens, who uses the unit, the names it exports as far as a
line reader can tell (Python, JS/TS, C/C++, Go, Java/Kotlin/Scala; other languages say so), its dependencies and the crates the crate map knows
for its imports, the skill to follow, the traps of the language, "split first" over about 1,000 lines, types of other units to define first, and the
commands to run. For a language whose imports the scan does not read (Perl, C#…), `plan` names the files and leaves a table, "Units written by hand": a row with a
name and its files is a unit for `next`, `unit` and `gate`, in the order you wrote them, and the brief says that nobody read what it needs. When nothing can be ported it says why (a cycle too big, a parked unit others wait for). It works without `RIIR_PLAN.md` and without
`riir.toml`, and says what is missing.

#### The whole program as one unit

For a program ported in one piece, `cargo riir unit pin <name> --whole` pins everything there is to port as one unit, under a name no unit of
the scan has: the scan's units, the rows written by hand and the files the scan does not read. `next`, `gate --unit <name>`, `park` and `reopen`
treat it like any unit, and it is not asked to be split, however long. It is pinned before anything else is: with other units in the state it is
refused. With paths (`--whole src lib`), the unit is only what is under them, for a project with helper scripts that are not the program, or a part
that stays in its language: the pin prints what is left out, and `next` keeps saying it is not part of the unit and not ported. After a `reopen`,
`unit pin <name>` is enough, and keeps the same files. Files added to the original after the pin are not part of it, and show as units of their
own, never done with it: one that has the unit's own name is listed with `-left-out` after it. The state keeps it with the fields a cycle has, so an earlier version reads the file (and lists the parts as units still to port).

#### Passed, and in use

A unit passes because the port behaves like the original. That says nothing about the program calling it. `gate --unit`
looks for one of four signs, since the pin:

- the unit's files are gone (a header may stay);
- their code names the port now: an import of its crate or Python module, or the path of what it builds, or a new import of a module that the original did not have and that does one of those (one step, no further);
- files of the program imported them, and none does now, all of them together (Python, JavaScript, TypeScript, Perl);
- a build file (`Makefile`, `CMakeLists.txt`, `setup.py`, `build.rs`…) named a file or its object, and none does now.

An edit is no sign: comments, docstrings, quotes, wrapping and relative forms of an import change nothing. With no sign,
the report has a `NOT IN USE` line, the original's own tests are said to say nothing of the unit, and `next`, `plan` and
`unit pin` count it until there is one, or a whole program that needs it passes. With `[gate] connect = "each"` the gate
fails instead. A whole program needs no sign: nothing uses it, `new` runs no file of the original, and `old` runs it by
a file, a module (`-m`) or the program that its `main` builds. A unit pinned with `--whole` needs none when nothing outside it uses it
and `new` runs what Cargo builds (`target/…`, or `cargo run`, with `Cargo.toml` at the project's root) and names no file of the original, however `old` reaches it; with an interpreter
or a script as `new`, it is judged by the signs.

This reads files and runs nothing. An import or a call that never runs cannot be told from one that does. Wiring it
cannot see gives no sign: a C file that hands each function to the port and stays in the build, or a port loaded by a
name assembled at run time. And what went away is no sign while the unit may still be reached another way: a computed
load that spells its name (`require(path.join(…, 'leaf'))`), a unit that depends on it through an alias of
`tsconfig.json`, or a line of a build file, new or changed since the pin, that takes sources by a pattern that reaches it
(`$(wildcard src/*.c)`). The list of weaker rules compares the rules of the contract, not the driver files. A program wired that way can skip the check for good with
`[[gate.skip]] check = "in_use"`.

A pinned unit whose port has not started may be pinned again, at `HEAD`, to add cases or tests. The new pin would be the
base of the gate, so it is held to the present one by what the gate judges against its base: `sources`, `guard`, the lints
allowed, the assertions of the tests, and how many tests run and are ignored (a test may fail: the port is not there yet).
Anything weaker, or that only a person can tell (another `new`, a changed driver or case file), is refused and listed, and
the pin stays. It is what is committed that is pinned, so the disk has to be what `HEAD` holds, file by file, also a file
that git was told not to look at (`--assume-unchanged`, `--skip-worktree`), and have nothing that is in no commit. So is a
unit of another name in the plan that has files of a pinned or passed one. A person who wants those rules takes the pin back
with `unit reopen`.

`guard` compares the programs that the contract's commands run with the base: those of `old`, `before`, the generator and
`original_tests`, what only `new` runs if it is called a driver (`drivers/`, `harness`, `test`, `shim`…), and what they
import from their own folder. Rust sources and manifests are the port, but not the source of the driver in Rust when `new` runs it by its name (`riir_call.rs` for `target/release/riir_call`), nor what builds a program of that name in any crate of the project. `clean_env = true` added is not weaker: it fixes
`TZ` and `LANG`, which whoever runs the commands could set anyway. So a driver of the new side has to be complete before
the pin: a change to it afterwards fails `guard` until a person takes it (commit it, then `gate --base <that commit>`, or
`unit reopen` for a unit).

Limits of this: a file that only `new` runs and that is not called a driver is taken for the port's own wiring; an import
that is built at run time, or from another folder, is not followed; renaming the original's file, `unit forget` and a pin
under the new name is not held to the old pin; and `riir.migrate.toml` edited by hand is believed (the agent hooks refuse
edits and shell writes of it, and `unit reopen`, but not a script that writes it). The first pin of another unit on a
contract that is weaker than at the newest pin is not refused: it prints what is weaker, for the person.

A reopened unit is pinned again at `HEAD` even when others have passed, if the rules are no weaker than theirs:
`guard` against the pin of the newest passed unit (what changed before it was in force when that unit passed), and the original unchanged. A program that the commands run and that a passed unit had may not change unless that unit
is reopened too (`unit reopen a b c`; a reopened unit counts as ported again only when it passes the gate; its pin also prints the programs that changed since the one taken back). What the unit's first pin brought (its cases and inputs) may change. A rule that is weaker than at any
other passed pin, or at an earlier pin of the unit, is not refused: `unit pin` and `next --resume` print it for the person.

What a driver in a folder of drivers or tests imports, or names, from that folder is part of the driver and is not
counted as work, unless something else in the project imports it. `next --resume` lists what is not committed. Questions and
answers in the state are notes: nothing but the agent hooks stops an agent from running `unit answer`.

The state is `riir.migrate.toml`, next to `riir.toml`. Commit it, like `riir.ported.toml` and for the same reason: it is a fact about the project that
CI, a colleague and the agent after a crash need (`.riir/` holds what one machine measured). Only the tool writes it, under a lock file and through
a rename, so two runs at once do not lose each other's change. A unit with no entry is pending; the others are `pinned` (with the commit of its cases),
`porting` (attempts, the fingerprint of the last failure), `passed` or `parked` (with its reason).

Limit: the gate does not compare `riir.migrate.toml` with a base. A file edited by hand (a later `pin`, a unit set to `passed`) is believed, so
only the tool should write it: keep it out of the agent's reach with a hook, and read it in review like any rule of the project.

```console
$ cargo riir unit pin <id>                  # after committing the cases; refuses a unit that waits on unported ones, and uncommitted, untracked or ignored files of the contract (named); again only with a contract no weaker
$ cargo riir unit pin <name> --whole [path…] # the whole program as one unit, when it is not ported unit by unit
$ cargo riir gate --unit <id>               # compares with the pin, records the attempt; the only way to `passed`
$ cargo riir unit park <id> --reason "…"    # `unpark` undoes it, and `forget` too for a unit that was split
$ cargo riir unit reopen <id>… --reason "…" # a person takes the pin back, also of a passed unit, to correct a case or a driver; pin and gate again
$ cargo riir unit ask "…"                   # a question for the person, on disk; `cargo riir unit answer <number> "…"` keeps what they said
$ cargo riir next --resume                  # questions, state, the rules that hold, and the brief of the unit in progress
```

`gate --unit` refuses a unit with no pin, a parked or a passed one, and a `--base` that is not the pin. After a failure it says what to do: the
same fingerprint twice means "start with a fresh context", three times "split the unit", four times "park it and go on" (five attempts also say
split, six park). A pinned cases commit cannot be changed once the port started; `unit forget` is for a unit that was split or renamed in the original (another name in the plan is not another unit); a person who pinned the wrong cases uses `unit reopen <id> --reason "…"`, or `unit forget <id> --restart` once a port passed. The agent hooks refuse both, and `unit answer`, also when nothing is pinned. An answer is a note: no check reads it.

### `/riir:migrate`: one round per unit

`/riir:migrate [N | wave | whole]` in Claude Code, and the `semi-automatic-migration` skill in any agent, run this round and pause after it:
`next` → cases written by a separate role (`case-pinner`; the original has to agree with itself in `diff --self-check`, and the person
sees the contract of the first unit in its summary) and committed → `unit pin` → port behind the existing interface (`rust-porter`) → `gate --unit` → fix from its
reasons, with its fresh-context / park ladder → independent check in a new context (`parity-checker`, which may only add cases) → one local commit →
summary → pause. Start anywhere with `next --resume` and `git status`: the skill says which step each state is. Nothing is pushed or deleted; what
always asks the person is in the skill's third rule. It costs at least three agent contexts per unit plus a build and fuzz per attempt; try one unit.

`/riir:polish [unit | path | N]`, or the "Polish" section of the same skill, is a round of its own for a unit that has `passed`: the port was written to
be equal, and this cleans it up. There is no new state and no new command of the CLI. The base of the round is the commit it starts from, `gate --base <that
commit>`, so the contract, the cases, the tests the port had, new processes and suppressed lints are judged as during the port; each step is compared with the
step before, which also guards the tests a round adds. No unit is in progress, so the hooks freeze no rule or case; the person's steps and writes to the state files stay refused.

`cargo riir hooks` prints the settings that fence the agent while a unit is pinned, and writes nothing. `--plugin` prints `hooks/hooks.json`, which the
plugin ships. The hooks run `cargo-riir hooks check <event>`: `PreToolUse` refuses edits of `riir.toml`, `riir-known.toml`, `riir.migrate.toml`,
`riir.ported.toml`, the original (`[gate] original`, `old_sources`, `old_recorded` and files named in `old`) and existing cases (new case files are
allowed: cases are append-only), and shell commands that write them or run `git stash`, `reset --hard`, `clean`, `push`, `--no-verify`, `checkout` of
them, `riir accept`, `riir ported`, `unit reopen`, `unit answer`, `unit forget --restart`, `--update-known`, `--accept`; `Stop` runs `gate --unit` once, and only if a file or a commit is newer than the last attempt (a second stop goes through, so the agent can stop to ask
you something; a question you ask while a unit is open does not run the gate again); `SessionStart` prints `next --resume`. They act when `riir.migrate.toml` has a unit that is `pinned` or `porting`. With the file and no such unit they refuse only the person's steps (`accept`, `--accept`, `unit reopen`, `unit answer`, `unit forget --restart`) and edits or shell writes, moves, removals and `git checkout`/`restore` of `riir.migrate.toml` and `riir.ported.toml`, which only the tool writes (committing them stays free; `git checkout .` or `git restore .` is let through when those files have nothing unstaged), and without the file they do nothing. `git restore --staged` changes no file and is let through. `git -C <folder>` is judged in that folder, and a `git stash` or `push` seen to work in another repository is not refused. The project is looked for from the session's folder, from where a literal `cd` goes, from the paths the command names (`--dir`, a redirection) and from the edited file
for a user who is not migrating. A refusal is a JSON answer with exit 0, because exit 2 blocks and a failing check must never block: if `cargo-riir` is
missing or too old, the printed command exits 0, in `sh` and in PowerShell, which runs the hooks on Windows without Git Bash. What the agent runs with PowerShell is read too: cmdlets and aliases that write, move or delete (`Set-Content`, `ri`, `Out-File`), what a pipe gives them (`gci corpus | Remove-Item`), `[IO.File]::WriteAllText`, `iex`, and `powershell -Command` or `cmd /c` from any shell; not `-EncodedCommand`, a `foreach` over files, or a path in a variable. The command is read like a shell reads it (quotes, `>`, heredocs, `sh -c`, `$(…)`, `cd`, `*` and `?`, symlinks), so `sed -i`, `tee`, `cp`, `mv`, `rm`, `find -delete`, `git -C … stash` and a one-line `python3 -c` that names a frozen file and writes are refused (not one that only reads it: a text `replace`, or a write to another file named in full), and a commit message that mentions `push` is not. Where it cannot tell whether a `cd` lasts (in a pipe or a block, before `&`, after `||`), the command is judged in the old folder and in the new one; a `cd` in a subshell ends with it. The line is also read in order, every `cd` moving what follows and `${…}` as plain text, and what that refuses stays refused: a `git push` or `stash` in another repository is let through after a subshell, a pipe or `||` only in a line with no escape, comment, heredoc, backtick, `${…}`, `case`, `eval` or function, and no `$(…)` but of plain words. Not covered: a path built at run time, a script file that writes a frozen file, `xargs rm`, `git apply`, `patch`, `claude --bare`, other agents. `chdir`, zsh's `noglob`/`nocorrect`/`-` before `cd`, `env -C`, a `cd` named by a variable or `$(…)`, and zsh loops that run zero times are not followed. The original is frozen only as far as the contract names it: set `[gate] original = "<its folder>"`.
Other agents: `--for codex` prints `.codex/hooks.json` (accept it once with `/hooks`; until then Codex skips it), `--for gemini-cli` the `hooks` of `.gemini/settings.json` (the folder must be trusted, and the agent started in that folder: from a subfolder it does not read them), and `--for opencode` a plugin for `.opencode/plugins/` (OpenCode 1).
The first two do all of the above. OpenCode's refuses edits and commands, and does not run the gate when the agent stops or print `next --resume`. Each was tried with the real program (Codex 0.180, Gemini CLI 0.74, OpenCode 1.19) and a model that asks for forbidden changes: without the hooks they happen, with them none does. What is typed into a
shell that is already open, and the tools of MCP servers, do not go through these checks. Cursor and GitHub Copilot are not here because it was not possible to try them.

The `permissions.deny` rules that `cargo riir hooks` also prints (not `--plugin`) hold even where hooks do not run, and in every session that reads those settings, migrating or not; keep them in the project being migrated. They match a command as it is usually written (`cargo riir`, `cargo-riir`, a path to it), so that a commit message or a search with the same words goes through. The gate judges either way.

[`examples/lints`](../examples/lints) has clippy settings for a port, ready to copy: casts that cut a number, an order that changes between runs, panics and hidden errors. Put them in before the first pin.

Before the verdict, the report says what the run had: cases, largest input, options run when the contract has `help`, and what `clean_env` fixed (`TZ=UTC`, `LANG=C`). It adds up to three hints when something is evidently thin (inputs all under 64 KiB, one time zone, options no case runs, no `--fuzz`), and never changes the exit code. `--json` has it as `coverage`.
`--markdown` prints a summary for the PR. `--record` saves each run, and `cargo riir status` shows
parity over time and the commit where it broke. A run that left something
uncompared is kept as such, and `status` does not call it parity. The report and the history also say the
locale and time zone the run used (`LC_ALL`, `LANG`, `TZ`, and nothing else of the environment) and whether
`--inputs`, `--old`, `--new`, `--ignore-crlf` or `--ignore-trailing-whitespace` replaced the contract's: such a run says nothing of the parity in `status`, which ends the trend with `│` and says what changed
when those differ between runs; `clean_env` or `[diff.env]` fix the three variables on every machine.

Parity only proves as much as the tests notice (bugs that a contract written from the docs does not see, and the case that
would: [blind spots](../skills/rust-parity-testing/references/blind-spots.md)). [cargo-mutants](https://mutants.rs) plants small bugs
in the port and checks that a test fails for each one; the example's parity test catches 15 of 15.
Then the catch: tested on an English sample only, the naive port *also* scores 7 of 7 while failing
37 of 47 cases. Mutants change your code, not your inputs. You need both, and the
[parity skill](../skills/rust-parity-testing/SKILL.md) shows how.

Finally, grade the result:

```console
$ cargo riir audit --fail-under 75      # crab purity score, unsafe/unwrap/clone hotspots; exit 1 below 75
$ cargo riir audit --max-spawns 0       # a port that runs the original passes every diff: list what it starts
$ cargo riir audit --original ../legacy  # …and look for the original's code, or your test answers, inside the port
```

In a project with a `riir.toml`, `audit . --original <dir>` also lists what the gate's `audit` check fails on (`gate_audit` in `--json`), so a
port can be corrected without running the gate. It has no base there, so a process or a runtime that the base already had is listed too, and a program of `runs`
counts even if it was added after the pin, which the gate does not do: the output says so.

From `🦀 CERTIFIED CRAB` to `☢️ C WITH EXTRA STEPS`. Yes, we ran it on ourselves: 95/100, zero `unsafe`.

## Share your verdict

```console
$ cargo riir scan ./jq --card crab.svg --badge crab-badge.svg
```

Both images are drawn on your machine (no image service). `audit` takes the same two flags.

During a port, `cargo riir status --badge port.svg` draws `12/40 ported · parity 47/47`: the units that passed the gate or were ported before, without those that the program does not use yet, and the
last run saved by `diff --record` (`parity 47/47, 2 accepted` when a person accepted some differences). The image does not change by itself. Its title says the commit and the day.
