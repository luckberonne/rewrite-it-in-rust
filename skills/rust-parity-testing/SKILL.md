---
name: rust-parity-testing
description: Prove that a Rust port behaves exactly like the program it replaces - characterization and golden tests, differential testing (cargo riir diff and a riir.toml parity contract for CLIs, proptest/hypothesis/fast-check for libraries), mutation testing with cargo-mutants, differential fuzzing with cargo-fuzz, snapshot tests with insta, shadow traffic, float tolerances, normalising non-determinism, and performance parity with hyperfine/criterion. Use whenever porting code to Rust, reviewing a port, or when someone claims a port "works" without evidence.
license: MIT
metadata:
  version: "0.8.0"
  repository: "https://github.com/luckberonne/rewrite-it-in-rust"
---

# Parity testing: prove nothing changed

A port is done when the evidence says so. "It compiles" and "the happy path works" are not evidence.

## The ladder (use as many rungs as the risk deserves)

1. **Ported unit tests** — move the original tests along with the code, same cases, same expectations.
2. **Characterization / golden tests** — run the *original* on real inputs, store outputs, assert the
   port reproduces them byte for byte (`insta` snapshots or plain files).
3. **Differential tests** — feed the same input to old and new, compare. CLIs: `cargo riir diff`.
   Libraries: a property test calling both implementations.
4. **Differential fuzzing** — `cargo fuzz` target that runs both and asserts equality (and no crash).
5. **Shadow mode** — in production, run the new path alongside the old one, serve the old result,
   log differences. Flip when the diff log stays empty for long enough.

## Build a corpus that means something

- Real-world inputs (anonymised), every file the old test suite uses, every bug reproducer from
  the tracker, and edge cases: empty, one byte, huge, invalid encodings, unicode (combining marks,
  emoji, RTL), CRLF, negative/zero/overflow numbers, NaN/inf, deeply nested data, duplicate keys.
- Keep it in the repo (`tests/parity/`); add each new divergence you find as a regression case.
- Measure coverage of the **Rust** side (`cargo llvm-cov`) while running the corpus; add inputs until
  every branch you ported is hit.
- A handful of inputs proves very little. Aim for every branch covered plus thousands of generated cases.

## CLI / program-level parity

```bash
# {} is replaced by the input path; without {} the file is piped to stdin
cargo riir diff \
  --old 'python3 legacy/tool.py {}' \
  --new './target/release/tool {}' \
  --inputs tests/parity/ --compare-stderr
```

It compares exit codes, stdout (and stderr with `--compare-stderr`), shows the first differing
line per case, reports old vs new wall time (median of `--runs`, "inconclusive" when within the
noise), and exits 1 on any mismatch, so it can gate CI. A program that answers differently from one run
to the next fails too: races, `HashMap` order, unmasked timestamps. Use `--runs 1` only if the commands
keep state between runs, since it turns this check off. Generated inputs (`--fuzz`) run once.
Without the CLI, a shell loop over inputs can approximate it, but it must compare exit codes (and
stderr) as well as stdout.

Hundreds of failing cases are usually a few problems. The report puts together the ones that fail alike (same exit
codes, same error, outputs that start to differ in the same way) and shows the shortest example of each first:

```
  ✓ 10 match   ✗ 37 differ, in 4 ways

  ✗ tests/parity/sigma-marks.txt
     24 cases like this · d79e2069 · stdout: a number
```

Fix one, run again, and see how many are left. `d79e2069` stands for that way of failing on every machine and after
every run, also when the port gets new code around it. It is a guess at the cause: two bugs that show alike share
one. Values don't count, only the kind of change. The Markdown, JUnit and JSON reports (`groups`) carry the same.

### Write the contract down: `riir.toml`

Once the comparison is settled, put it in `riir.toml` next to the code, so CI, the PR and every
laptop run the same check. `cargo riir diff` with no `--old`/`--new` reads `./riir.toml`
(`--config FILE` for another); flags given on the command line override it. Commands run, and
paths start, in the file's directory. Unknown keys are an error, so a typo can't weaken the check.

```toml
[diff]
old = "python3 legacy/tool.py {}"
new = "./target/release/tool {}"
inputs = ["tests/parity"]
# old_recorded = "tests/original.jsonl"  compare with a recording instead of running `old`, see below
# old_sources = ["legacy"]             # a recording made before these files changed is an error
stderr = "strict"                      # compare it too. "warn" (default) reports a difference, "ignore" allows it
clean_env = true                       # the same environment on every machine, see below
# ignore_trailing_whitespace = true    timeout = 10    runs = 3    timeout_factor = 10
float_tolerance = 1e-9                 # relative; absolute below 1. Only if the algorithm changed

[diff.env]                             # for every case; a case's own env wins
TZ = "America/Argentina/Buenos_Aires"  # the zone production runs in

[[diff.replace]]                       # regex applied to both outputs before comparing
pattern = '\d{4}-\d{2}-\d{2}T[\d:.]+Z'
with = "<timestamp>"
# case = "tests/parity/report"         # optional, as in [[diff.compare]]: only these cases
#                                        (an input made by --fuzz counts as the case it was made from)
# output = "stdout"                    # optional: only stdout, stderr or a file
# numbered = true                      # each distinct match becomes <timestamp-1>, <timestamp-2>…

[[diff.case]]                          # cases that are not a corpus file
name = "reads stdin, honours LANG"
args = "--verbose -"                   # appended to the command; no input, so no {}
stdin = "tests/parity/big.csv"
env = { LANG = "C" }                    # and `unset = ["HOME"]` to run without a variable
timeout = 60                           # seconds, for this case only
serial = true                          # never at the same time as another case (see --jobs)

[diff.files]                           # files written where the commands run; see below
compare = ["report.html"]
ignore = ["*.log"]

[[diff.accept]]                        # a difference kept on purpose
case = "tests/parity/legacy-bug.txt"
reason = "the original counts hyphens twice (issue #12); the port fixes it"
difference = "f93e76970bf70eac"        # optional: only this difference, see below
```

Do not write the entry by hand and do not accept on your own: when the user has looked at a difference and says to
keep it, `cargo riir diff --accept CASE --reason "why"` runs that case and appends the entry, pinned. The reason is
the user's. It refuses matching, unknown, broken, unstable or already accepted cases. It is not an MCP tool.

Time zone, language and terminal width change what programs print, so a contract that inherits them can pass
on a laptop and fail in CI. With `clean_env = true` the commands start from `TZ=UTC`, `LANG=C`, `COLUMNS=80`
and `TERM=dumb`, plus the machine's `PATH`, `LD_LIBRARY_PATH`, `HOME` and `TMPDIR` (on Windows, the variables
programs need to start), and nothing else. `[diff.env]` adds or changes variables. Text tools count bytes in the
`C` locale: if production runs in UTF-8, set `LANG` to a UTF-8 locale that every machine has. Without
`clean_env`, set `LC_ALL` instead: a machine's own `LC_ALL` wins over `LANG`.

`timeout_factor = 10` gives the port 10 times what the original took on the same case, within `timeout` and never
less than 2 seconds: a port that hangs or goes quadratic fails soon, and says why. The report also names the cases
where the port took at least twice as long in every run. A faster total hides them, so profile those first.

An accepted difference needs a reason, no longer fails the run, and is reported (with the reason)
on every run; once it stops differing, `cargo riir diff` asks you to remove the entry. Accept
sparingly: each entry is a behaviour change that someone downstream may notice.

An entry without `difference` accepts whatever that case does later, as long as both programs run to the end. So pin
it: the report shows what differs today next to the reason, with the `difference = "…"` line to paste. When the case
differs in another way, the run fails and prints the new line; look at the difference before you paste it. Masked text and
numbers within the tolerance do not change it. No entry covers a port that panics, crashes, times out, is not found
or changes its answer. A crash of the original can be accepted only with `difference`.

Unless stderr is compared (`stderr = "strict"`, the same as `compare_stderr = true` or `--compare-stderr`),
the report says in how many cases it differs and shows the first line. That fails nothing: decide whether
someone reads those messages, and write `"strict"` or `"ignore"` in the contract.
When the only difference is the name the program was called by (`./tool: invalid option` against `./tool-mixed: invalid option`, as a mixed build has to have another file name), the report says so and prints the `[[diff.replace]]` for just those names, in just that output (and that case, if it is one).

When a program changes its answer between runs and the change is a timestamp, a duration, a pid, an address,
a UUID or a temporary path, the report prints the `[[diff.replace]]` entry that masks exactly that. Nothing is
applied: read it and paste it only if that text is not part of the contract. A count or a word that changes
gets no suggestion, because that is a race or an unordered map: fix the program. The entry follows the format of
the original, so a port that prints the same time in another format still differs. The entry covers only the
case and the output where the change was seen (`case` and `output` in it); widen it only for a reason.

A mask written for one report can hide a bug in another, so give it the `case` and `output` that need it. An
entry whose `case` or `output` covers nothing is reported as a typo. For ids that must stay ids, use
`numbered = true`: each distinct match becomes `<id-1>`, `<id-2>` by order of first appearance in the case (stdout,
then stderr, then files), the same across its outputs, so an id that repeats or crosses in the port and not in the
original still fails. `with` is the name (`<id>` gives `<id-1>`), and `$1` has no meaning there. `cargo riir guard`
counts a narrower scope or `numbered = true` as tighter, and a wider one or dropping `numbered` as looser.

When the contract has `replace` or `float_tolerance`, the report counts the matches that needed each rule,
and plants one-character changes in the old outputs, in memory, to see whether the comparison notices them.
"The rules hide everything in N case(s)" means that nothing in those outputs is compared: a mask such as `^error.*`
covers all of it and accepts any text. Narrow the patterns. With `compare_stderr`, stdout and stderr are checked
apart. A rule that no match needs, run after run, can go; "any one of several" means that two rules cover each other.
With a `float_tolerance` it also shows the two numbers furthest apart that were accepted: if they are far below the
tolerance, lower it. A pattern that "matched nothing in any output" is usually a typo.

The first difference is shown so that it can be seen: control and zero-width characters and a blank at the end of a
line are escaped (`\t`, `\r`, `\u{feff}`, `\x20`), a long line starts near the difference, and binary output shows
its size and the first byte that differs, in hexadecimal.

If both programs fail with nothing on stdout on *every* case, the run fails with "nothing compared":
that is what a wrong path or flag looks like. Fix the command, add an input that succeeds, or set
`compare_stderr` when the error text is the contract. If no matching case prints anything, it
passes with a warning: only exit codes were compared. With some output, the report still counts apart the matches
that compare only an exit code, with an example of what each program wrote to stderr: a missing file belongs there,
`not yet implemented` or a usage message does not. If they are most of the matches, the run does not end in "Parity
holds"; for `--fuzz` it says how many inputs both programs reject.

### JSON, and output without an order

Outputs are compared byte for byte. If the contract is the data and not its layout, say so for those outputs:

```toml
[[diff.compare]]
case = "tests/parity/api"              # optional: a case, a directory, or a pattern (`*`, `?`)
output = "stdout"                      # optional: "stdout", "stderr" or a file, such as "{out}/*.json"
as = "json"                            # or "sorted-lines", or "text": byte for byte
ignore = ["$.generated_at", "$.items[*].id"]   # values that may differ
unordered = ["$.items[*].tags"]        # lists in any order; repeated elements count
float_tolerance = 1e-9                 # optional: instead of the one in [diff]
```

- `json` forgives the order of the keys, the blanks, how a string is escaped (`"\u00e9"`, `"é"`) and how a number is
  spelled (`1e16`, `1e+16`). Numbers are never rounded, and `1` is not `1.0`: `float_tolerance = 0` accepts that one. `null`,
  a missing key and `{}` are different. The report shows the path of the first difference: `$.items[2].name (line 14)`.
- `ignore` covers a value, not whether it is there: a port that drops the field still fails. Paths take `.key`,
  `["any key"]`, `[0]`, `[*]` and `..key` (at any depth).
- JSON Lines work, also between lines of text, which have to be equal. `$` is then each document, and their order counts.
  If one side is not JSON, both are compared as text, and the report says where it breaks. `NaN` is not JSON.
- `sorted-lines` compares lines in any order, for a directory listing or a hash map printed line by line.
- The last entry that covers an output decides, alone. Without `case` and `output` an entry covers everything.
- The report counts the matches that needed each part, and plants changes through it. It also lists the paths and entries that
  matched nothing (usually a typo), and the outputs that repeat a key.

Don't use it if someone reads the output byte by byte: a checksum, a snapshot, a `grep`.

### Gate CI before the port is finished

A port fails most of its cases on the first day. Write down which, and gate on the rest:

```bash
cargo riir diff --update-known --allow-new   # writes riir-known.toml: read it, then commit it
cargo riir diff                              # from now on, in CI: fails on anything that is not on the list
cargo riir diff --update-known               # after a fix: takes out what no longer fails, and adds nothing
```

The list says which cases fail and in which way, by the id of the failure. A listed case that fails in another way is a new
failure. One that no longer fails has to come off (exit status 4), so nobody breaks it again unnoticed. The list only grows
with `--allow-new`; limit that with `--case NAME` when a fix turns one failure into the next. The report counts known failures
apart and never says "Parity holds" while the list has entries.

The id stands for the kind of change, not for the output. A second bug in a case that is already listed, one that looks
like the first, passes: a list of known failures does not guard the cases on it. Take them off as soon as you can.

- It is not `[[diff.accept]]`, which is for a difference you keep. Don't list a regression: fix it.
- Another place for the list: `known = "tests/known.toml"` under `[diff]`, or `--known FILE`.
- Cases that change their answer between runs go under `[intermittent]`. Nothing watches them, and only you can remove them.
- A command that can't run, or a run that compares nothing, is never listed.
- Generated inputs are listed by a hash of the input. A new file in the corpus makes `--fuzz` generate others, and their
  failures are new: while the list has entries, run `--fuzz` in a job of its own.
- `--case`, `--failed`, `--fail-fast` and `--inputs` leave the entries of the cases that did not run alone.

### Keep the contract from getting weaker in a pull request

A green `diff` means little if the same pull request widened a `replace`, raised a tolerance or emptied the failing input.
`cargo riir guard --base origin/main` compares `riir.toml` and `riir-known.toml` with the base: one line per loosening,
exit 1 if any, exit 2 if it could not compare (never a pass). Input files, and the files the cases use (`fixture`, `stdin`,
`input`, paths in `args`), that have other content print "changed, review it". The first pull request that adds `riir.toml` has no base: the CI job runs the guard only when the
base has the file. The list of what counts, and the GitHub Actions job: [references/guard.md](references/guard.md).

### Programs that write files

A port can print the right summary and write the wrong file. Tell `diff` where the files go:

- **The command takes the path**: write `{out}` in both commands, as in `tool {} {out}/report.json`. Each
  run gets a new, empty directory, and everything in it is compared. `{out}` also works in `[diff.env]`, and in the `args` and
  `env` of a case. Don't quote it; quote the rest if needed (`{out}/"my file.json"`).
- **The program writes where it runs**: list the files or directories in `[diff.files] compare`. They must not
  be there before the run, and are moved away after each one, so no program sees what another left.
- **Each run in a directory of its own, or a program that remembers** (`git`, a database): `cwd = "fresh"`,
  `fixture`, `{root}`, `before` and `steps`. See [references/fresh-directory.md](references/fresh-directory.md).

What none of this notices, bug by bug, and what case to add: [references/blind-spots.md](references/blind-spots.md).

Missing files, extra files, kinds (file, directory, link), contents, link targets and permissions
have to match; dates and owners are not compared. Text files follow `replace`, `float_tolerance` and
`ignore_trailing_whitespace`, and the report shows the file and the line. Binary files, and any over 16 MiB,
are compared byte for byte. Links are never followed, and a file that can't be read is a failure.

- `ignore` takes `.gitignore` patterns, and `ignore_permissions = true` does what it says. The report counts the
  matches that needed each of them, as with the other rules.
- Both programs get the same path for `{out}`, and reports and `replace` patterns see it as `{out}`. On
  Windows its other forms (`\\?\C:\…`, `/` for `\`) read the same, and the report says when a match needed that.
- If no case writes to `{out}`, or to a path in `compare`, the run fails: it is a typo, or a missing input.
- "Not compared: `out.json` changed while the programs ran" means they wrote something the contract doesn't
  name, next to the inputs or at the top of the directory where they run. Writes anywhere else go unnoticed.
  It does not fail the run: the exit status is still 0 and the case counts as a match, although a port that
  writes another file, or none, looks like this. Name the file, or use `{out}`, before you trust the run. The files
  stay where they were written: delete them, or the next run takes those next to the corpus as inputs.
- A program that edits its input in place (a formatter, `sed -i`) needs nothing special: the original is put back
  after each run, and the edited file is compared like the rest, as `{}`. Inputs over 64 MiB can't be put back,
  and changing one fails the case. Don't interrupt such a run without checking `git status` afterwards.
- Two programs that share a path (`tool {} out.json && cat out.json`) prove nothing: if one of them writes
  nothing, it shows what the other left. Use `{out}`.

### When the original can't run where you compare

It needs a licence, a database or an old runtime that CI doesn't have, or it is about to be switched off. Record it
once, where it runs, and commit the file:

```bash
cargo riir diff --self-check                         # before anything else: is the original steady?
cargo riir diff --save-old tests/original.jsonl      # runs only the original; the port may not exist yet
cargo riir diff --old-recorded tests/original.jsonl  # compares the port with it; the original doesn't run
```

With `old_recorded = "tests/original.jsonl"` under `[diff]`, plain `cargo riir diff` does the same on every machine, and
`--run-old` runs the original anyway. Record before you retire it: add the inputs first, because nobody can ask it later.

- Each case runs at least twice, in another second and with another `{out}`. If the original changes its answer, crashes,
  times out or is not found in one case, nothing is recorded, and the report says which. A crash is recorded only when the contract
  accepts that difference with its `difference`.
- The file has the exact bytes the original printed and wrote, one JSON line per line of output, so a git diff shows what
  changed. Masks and tolerances apply when comparing: you can change them without the original. That also means that the file holds what
  the masks hide, so **check it for secrets and personal data before you commit it**.
- It stands only for the contract it was made with. Another `old`, input, argument or variable, a case that is missing
  or gone, a file cut short or edited by hand: the comparison stops with exit status 2, says what changed, and compares
  nothing. Nothing is ever recorded again on its own. Mark the corpus `-text` in `.gitattributes`, or git on Windows
  changes the inputs.
- The original may still get fixes while you port it. List its files, `old_sources = ["legacy"]`, and a recording made
  before they changed is an error too. Where the original runs, `cargo riir status --check-old` runs it again and shows
  the cases where it answers something else than its recording (exit status 1). Then record again and read the git diff.
- Nothing sees what else the original depends on, such as a database or the version of its runtime. Run
  `--check-old` now and then.
- Set `clean_env = true`, or the port runs with another time zone and language than the original did. Two systems still
  differ in line endings, path separators and permissions: the report names both when they are not the same.
- There is no speed, since times from another machine prove nothing, and `--fuzz` is refused: a recording has no answer
  for new inputs. Run `cargo riir diff --run-old --fuzz 200` where the original runs, move what it finds into the corpus, and
  record again.

While you fix the port, run less: `--case 'tests/parity/gen-*'` (repeatable; `*` is any text, `?` one character),
`--failed` (what failed last time, from `.riir/failed.json`) and `--fail-fast` (stop at the first difference).
None of them is a verdict. The report says `12 of 340 inputs` and never "Parity holds", `--record` refuses them,
and the exit status is 3, not 0, when nothing that ran differs. Status 0 means that every case ran and none differs,
1 that a case differs, 2 that the comparison could not run, 4 that a known failure has to come off its list. Finish with a full run, and quote that one.
`--jobs N` runs N cases at a time for a big corpus; the report and exit status are those of a run in order. It never
runs together two cases with the same input file, nor any case when `[diff.files] compare` lists paths. If your programs
share anything else (a fixed output file in the working directory, a port, a database, a folder they watch), put
`serial = true` under `[diff]` or in the `[[diff.case]]` that needs it: the tool can't see that from the contract.
A timeout or an unstable answer under load is confirmed by running the case alone, and no speed is claimed from
cases that ran together, so measure speed with the default. `--fail-fast` ignores `--jobs`.
To find the commit that broke one case:

```bash
git bisect start HEAD <a commit where it matched>
git bisect run sh -c 'cargo build --release || exit 125
  cargo riir diff --case NAME; case $? in 0|3) exit 0;; 1) exit 1;; *) exit 125;; esac'
```

- `cargo riir diff --markdown` prints a summary to paste into the PR; `--junit FILE.xml` writes a
  JUnit report for CI (accepted differences are skipped tests, generated inputs a suite of their
  own). `examples/github-actions/riir.yml` in this repository is a complete workflow, and
  `uses: luckberonne/rewrite-it-in-rust@<tag>` installs the CLI in a job.
- `cargo riir diff --record` appends the result, with the git commit, to `.riir/history.jsonl`;
  `cargo riir status` shows parity over time and the commit where it broke (`--json` for scripts). A recorded run that did not compare everything (its `unverified` field says what) is no parity.
  The record also keeps `conditions` (the `LC_ALL`, `LANG` and `TZ` the run saw) and `replaced` (what `--inputs`, `--old` or `--new` replaced of the contract). `status` marks where either changed, with `│` in the trend: runs made under other conditions are not one series. A verdict under the machine's locale may differ elsewhere: fix it with `clean_env` or `[diff.env]`.
  Commit the history to share it (but not `.riir/failed.json`), or add `.riir/` to `.gitignore`. A CI runner starts without it:
  the example workflow keeps it in the Actions cache.
- While a port lasts months the original keeps changing: `cargo riir ported add <originals> --to <rust>` records them with their
  SHA-256 in a committed `riir.ported.toml`, and `cargo riir status --drift` fails when one changed or moved. See
  [references/ported.md](references/ported.md).
- `cargo riir diff --fuzz 200` also runs 200 inputs made by mutating the corpus (bit flips, unicode
  and invalid UTF-8, dropped/duplicated/swapped lines, CRLF, edge numbers, splices, repeats, the empty
  input). They run once each and don't count toward the speed. A port fitted to the corpus, down to
  Options to combine, generators and shrinking: [references/fuzz.md](references/fuzz.md).

### Drivers written by hand

A driver per side is a second port that nothing checks: what it prints differently looks like a bug of the port,
and what both drivers drop is never compared. Keep each one thin (read the input, call the unit, print the result
and the error, in one shape on both sides) with no logic of its own, or test the driver itself, error inputs
included.

## Library-level differential property test (Rust calling both)

```rust
// legacy = bindings to the original (bindgen / FFI), mylib = the port
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(10_000))]
    #[test]
    fn slugify_matches_legacy(s in "\\PC{0,64}") {
        prop_assert_eq!(mylib::slugify(&s), legacy::slugify(&s));
    }
}
```

From the original language instead, parametrize the existing suite over both implementations:

```python
# Python: run every existing test against both
@pytest.fixture(params=["python", "rust"])
def impl(request):
    return legacy_module if request.param == "python" else rust_module

@given(st.text())                      # hypothesis
def test_same(s):
    assert legacy_module.slugify(s) == rust_module.slugify(s)
```

```js
// JS: fast-check
fc.assert(fc.property(fc.string(), s => legacy.slugify(s) === native.slugify(s)));
```

## Do the tests catch bugs? Mutation testing

A green run says the outputs matched on *these* inputs. [cargo-mutants](https://mutants.rs) asks the
other question: if the port's code were wrong, would a test fail? It plants one small bug at a time
(`>` becomes `>=`, `&&` becomes `||`, a function returns `Default::default()`) and runs the tests.

```bash
cargo install --locked cargo-mutants
cargo mutants --list            # what it will try
cargo mutants                   # or: -f src/parse.rs (one file), -p mycrate, -j 4, --in-diff git.diff
```

- **caught**: a test failed. **missed**: no test noticed; look at `mutants.out/missed.txt` and add the
  input that exposes it to the corpus (or accept that the mutant is equivalent). **unviable**: did not
  compile. **timeout**: the tests hung. Exit code 2 means something was missed; 0, all caught.
- It only sees Rust tests, so turn the parity corpus into one: an integration test that runs the
  original and the port on every file in `tests/parity/` and asserts equal stdout and exit code
  (see `examples/wordfreq/tests/parity.rs`). Without it, every mutant is "missed".
- Exclude code no test should defend (generated code, a deliberately wrong demo) with
  `exclude_globs` in `.cargo/mutants.toml`, or `#[mutants::skip]` on one function.

Read the score with care. In `examples/wordfreq`, the correct port has 15 of 15 mutants caught. But the
naive ASCII-only port, tested only on an English sample, *also* scores 7 of 7, while it fails 37 of
47 parity cases. Mutants change the code you wrote; they never invent the input your code didn't
consider. Use mutation testing to find blind spots in the tests, and a diverse corpus to find the
inputs. A port needs both.

## One verdict for a loop: `cargo riir gate`

`cargo riir gate --base <commit where the cases were pinned> --original <original dir> --json` runs the whole diff with `--fuzz`, the guard, the
audit, build, clippy and tests, and compares them with that commit. Read `checks`, `look_first` and `fingerprint`; the same fingerprint twice
means the change did not touch the problem. Do not edit the contract, the cases, the original or the tests to get green: it fails on that.
Only the gate marks a unit done (`--record <original files> --to <rust path>`). Over a whole migration, `cargo riir next` picks the unit and
`gate --unit <id>` compares with the commit it was pinned at (`cargo riir unit pin <id>`) and records the attempt in `riir.migrate.toml`;
after a lost context, `cargo riir next --resume` says where the work stands. More: docs/in-depth.md.
Two checks look for what an agent leaves undone to reach green. `gaps` fails on `todo!()`, panics that say "not implemented", comments that admit a stub, and empty or constant
bodies where the original works; it lists, with file and line, what is only suspicious: read that list, it does not fail. `assertions` compares the text of the base's tests: an assertion removed or loosened,
a test emptied, `#[ignore]`, `#[cfg(..)]`, `#[should_panic]` or an early `return` that is new all fail. Fix the port, never the test. A base with no tests says so ("NOTHING WAS PROTECTED"): write tests before porting. A file under `tests/`, `testdata/` or `snapshots/` that the base had, and that was edited or removed, fails too: it is what the tests expect.
`[gate] original_tests = "<command>"` runs the original's own suite against the port (no skips, as many as `original_tests_count`; tests the suite marks as expected to fail need `original_tests_expected_failures = <how many>`).
A port of a program that starts others (`git`, `tput`) needs `runs = ["git", "tput"]` in `[gate]`, committed with the cases: added later, it fails. `cargo riir audit --max-gaps 0` gates the certain gaps alone.

## Differential fuzzing

```rust
// fuzz/fuzz_targets/parse_parity.rs   (cargo fuzz init; cargo fuzz add parse_parity)
#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let old = legacy::parse(data);   // via FFI
    let new = mylib::parse(data);
    assert_eq!(old, new, "divergence on {:?}", data);
});
```

cargo-fuzz needs nightly. Seed it with the parity corpus:
`cargo +nightly fuzz run parse_parity fuzz/corpus/parse_parity tests/parity/` (new inputs are written to
the first directory, so the committed corpus stays clean). Minimise a failure with
`cargo fuzz tmin parse_parity <artifact>`, and add every crash or divergence to the parity corpus.

## Normalise what is legitimately different

Decide explicitly, write it down, normalise in the comparison — never "eyeball" it:

- Timestamps, PIDs, temp paths, random seeds, hash-map ordering → mask or sort (`[[diff.replace]]`, `[[diff.compare]]`).
- Floats → compare with a tolerance (`approx`/`float-cmp`) only when the algorithm genuinely changed;
  for a straight port, expect bit-identical results.
- Error messages → decide whether text is part of the contract (it often is for CLIs and logs that
  someone parses).
- CRLF against LF → `cargo riir diff --ignore-crlf`; any trailing whitespace → `--ignore-trailing-whitespace`. Only if
  it is not part of the contract. Both are also keys of `riir.toml`.
- In `riir.toml`: `[[diff.replace]]` masks, `float_tolerance` compares decimals
  (integers and numbers beyond `f64`, such as `1e309`, must be equal, and whitespace still counts, except the padding of a fixed-width column
  whose number changed), and `[[diff.accept]]`
  records each difference you keep, with its reason. Never mask what the contract covers.

## A port that runs the original

A Rust program that starts `python3 legacy.py` matches on every input, fuzzed ones included. So does one that
embeds the script and an interpreter, and one that knows the corpus by heart matches all of it.

```bash
cargo riir audit . --original ../legacy --max-original 0 --max-spawns 0
```

- **Processes**: the places that start one. `--max-spawns 0` fails on them; read the ones a port legitimately needs.
- **Other runtimes**: dependencies that run Python, JavaScript, Lua, C… (`--max-runtimes`).
- **The original's code** (`--original`): long pieces of its files in the port's strings and in the files it includes
  (`include_str!`, `include_bytes!`, `rust-embed`…), with file, line and length. Pieces that were strings, comments or
  data files in the original (usage texts, messages, licences, SQL, tables) are counted apart: they are usually the
  same on purpose, and `--max-original` ignores them. Look at the longest one all the same. A language the tool does
  not know counts as data.
- **Answers**: pieces of the corpus of `riir.toml` in the port. Add expected outputs with `--corpus <dir>`
  (`--max-answers`).

These gates also fail when they had nothing to look at: an original in a language riir does not know, a corpus
of very short files, no `Cargo.toml` under the path, or something that could not be read.

It is a text search over the code that ships (tests are left out), and it says what it could not read, such as binary
files. It does **not** see an original that was compressed, encoded or had its names changed, one read from disk or
called over the network, or answers looked up by a hash of the input. Fuzzing (`diff --fuzz`) catches the last one.
A port that reads the original from disk or calls it fails when you compare it with a recording on a machine that has
neither.

## When a diff shows up

1. Minimise the input (`--fuzz` shrinks its own). 2. Decide who is "right" — but default to the original's behaviour.
3. If the original has a bug, keep it in the port (`// PARITY: matches legacy bug #123`) and file
   an issue to fix both later. 4. Add the input to the corpus.

## Performance parity

A passing comparison says nothing about time: it has hidden quadratic paths. Time both on inputs that grow, say 40,
80 and 160 kB, made of what the program treats specially (a long run of one marker, deep nesting, one huge line).
Where doubling the input takes the port about four times as long and the original not, that is a bug of the port.

- `hyperfine --warmup 3 'old < input' 'new < input'` for programs; `criterion` or `divan` for
  functions. Release builds only.
- Record numbers in the PR. Don't claim "blazingly fast" without them; if the port is slower,
  profile (`cargo flamegraph`, `perf`) before shipping.

## PR evidence template

```
Parity: 2,314 inputs (tests/parity + 10k proptest cases), 0 diffs
Fuzz: parse_parity 15 min, 0 crashes, 0 divergences
Coverage of ported module: 94% lines (cargo llvm-cov)
Mutants: 212 caught, 3 missed (equivalent, listed in the PR), 9 unviable (cargo mutants)
Perf: hyperfine median 41 ms → 6 ms (6.8x) on tests/parity/large.json
unsafe added: 0 (boundary unchanged)
```
