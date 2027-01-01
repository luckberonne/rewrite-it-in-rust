# Changelog

## Unreleased

- **`gate` can fail where it passed**, when what it compared was not the code of the project, or not with the original:
  - It builds each profile and platform that the contract runs from `target/` (`target/release`, `target/<platform>/release`, a `[profile]` of `Cargo.toml`), and the profiles that a script in `new` names. It built only release when `riir.toml` had `target/release` anywhere, even in a comment, and then judged whatever was in `target/debug`.
  - A program of `target/` that `new` names and `cargo build` does not make (an example, a member of the workspace that is not built by default) is not judged, unless `before` or `new` copies there one that it makes. Name in `new` one that it makes.
  - With `features` in `[gate]`, `new` can't be `cargo run`, which builds the port again without them. Write the path of the program.
  - Files and cases added after the pin no longer take the place of the old ones in `--fuzz`: the generated inputs also run from only those that the base had.
  - When `[gate] original` or `old` names a file, what it imports (Python, JavaScript, C, Perl) must be as at the base too. A file edited to call the port is only listed.
- `diff` stops when a file of requests for `cargo riir http` has a request without `###` above it: it was sent as a part of the one before, on both sides, and matched. `http` alone warns.
- `diff --runs` with fewer runs than the contract is noted in the report and in the history like `--new` or `--inputs`, and is no run of the contract for `status`. If your CI records runs with `--runs 1`, put `runs = 1` in `riir.toml`.
- The first steps have fewer dead ends:
  - `init` says to pin the whole program as one unit when it has more than one, which is what the `riir.toml` it writes compares, and with which files when the folder has other programs too. It named the unit of the file you gave, which can't be pinned before the ones it needs. The file it writes tells about `cwd = "fresh"`.
  - `next` and `unit pin` say so when `old` runs the program and the unit is another part of it: each unit needs commands that call it alone.
  - `unit pin` refuses a contract with nothing that `--fuzz` can change, such as one with only `steps`: `gate --unit` could never pass, and after the pin only a person can correct it.
  - `status` in a migration where no run of `diff` was recorded says how many units are ported, instead of an error.
  - With `inputs` missing or empty and `[[diff.case]]` entries, `diff` says what to do.
  - `--help` groups the commands by what they are for and starts with `scan`.
  - `next` gives the reason that several units are not in use only once.
- The guides install from crates.io with `cargo install --locked cargo-riir`.

## 0.14.0 — 2026-12-31

Every step of a case is judged, the hooks refuse more ways around the frozen files, and the guides say how to start without Rust.

- **A case with steps can fail where it passed.** Only the exit of the last step was judged like that of any case. Now a port that crashes or panics in an earlier step can't be accepted nor stay under a known failure of another kind, and both programs crashing in the same step is no match. An accept entry without `difference` does not cover an original that crashes in an earlier step. When a `replace` hides the exit of a step (`\d+`), the `difference` of an entry and the list of known failures now hold it: if that exit differs, accept the case again. The list of known failures names a crash in an earlier step too: one that is already listed shows as new once (`--update-known --allow-new`).
- `gate` also runs `--fuzz` with the `[diff.fuzz]` of the base when the contract has another one now. Options added after the pin that both programs reject left few inputs that reached the port, and a wrong one could pass.
- `diff --ignore-trailing-whitespace` and `--ignore-crlf`, when the contract does not have them, are noted in the report and in the history like `--new` or `--inputs`. `status` (and `latest` in the one of MCP) no longer says that parity holds, or broke, because of a run with something replaced on the command line; the badge already left those out. If your CI records runs with one of these options, put it in `riir.toml`.
- With `float_tolerance`, versions, addresses and the number of a file name (`1.10.0`, `10.0.0.1`, `dump.20261231`) must be equal: they are no decimals. `python.3.10` against `python.3.1` at the end of a line still counts as a decimal.
- `--broken-output` says that it does not try a command that goes through `cargo riir http`, and what it finds is not counted among the inputs at the top of the report.
- The hooks refuse more of what undoes the frozen files: in PowerShell, `$_` after another command or an `if` in the same block (`gci corpus | % { (gc $_) -replace 'a','b' | sc $_ }`), writes to what `-Recurse` lists, `$out=git stash` without spaces and `$pwd` in any case; in any shell, `git restore` or `checkout` of a folder that holds the cases, `git commit -anm`, `--no-verif` and `-c core.hooksPath=`, `curl -o`, `wget -O`, `sort -o`, `sponge`, `ed`, and a script that deletes the folder of the cases. They no longer refuse `git clean --dry-run`, nor `gci -Recurse -Filter *.tmp | Remove-Item`.
- The badge of `cargo riir status --badge` counts the differences that a person accepted, and says how many: `parity 47/47, 2 accepted`. It said `45/47` in green.
- When the hooks refuse to write a frozen file, they say `writing riir.toml` instead of naming `tee`, which the agent had not run if it used `Set-Content`.
- `scan` of a single file names it: the module came with an empty name, in `--json` and over MCP too.
- `scan` and `plan` read more of what is around a program: `typing_tests/` counts as tests, a Ruby project's top-level `yard/` and `typecheck/` come after the program in the first targets, and the packages of PHP's `vendor-bin/` and of a Gemfile's `group :typecheck` are development ones. A module with no code, such as an empty `__init__.py`, is no longer a first target, and `next` neither offers it nor counts it.
- `next` shows a Python module's public constants and type aliases, after its functions and classes.
- The commands `/riir:scan`, `/riir:plan` and `/riir:audit` and the README say what to run where there is no `cargo`: `cargo-riir`, from npm.
- `examples/lints/clippy.toml` refuses `std::env::args` and `String::from_utf8_lossy`, which panic on or change bytes that are not UTF-8. The skill says so too, and that a translated test asserts what the original asserts.
- The crate map knows JGit.

## 0.13.0 — 2026-12-30

Hooks that work in PowerShell, a port tried with a broken output, and scores that count only the program.

- **`gate` can fail where it passed**: a case of the corpus or the contract in which both programs hit the same limit (the timeout, or too much output) was never compared, and now fails `diff`. Give it an input that ends, or raise `timeout`. A generated input that does so is only named, as it can happen by chance.
- A first port has fewer dead ends. `plan -o` says that `init` comes next when there is no `riir.toml`; the file that `init` writes shows a `[[diff.case]]` with arguments; `gate` in a folder without `Cargo.toml` says to make the package instead of suggesting to declare `build` not applicable, and `next` names it in its steps; after a pass, `gate --unit` says to commit `riir.migrate.toml`; "1 units" is now "1 unit". The README lists the steps for your own program.
- When `old` or `new` can't run in any case (not there, not executable, its interpreter missing, or a `before` that always fails), `diff` says which one, its command and what to check, instead of advising to fix findings. `--fuzz` keeps no input in `.riir/findings` then; a program that runs in some cases and not in others keeps them as before. `--json` has it in `never_ran`, and `--grow` says the same. In `gate`, `diff` asks to check that command instead of offering a replay, and `compared` fails: it passed with both programs missing. Exit codes are as they were.
- On Windows, a program that `cmd` does not find is told from one that ends with 1: it shows as exit 9009. A list of known failures that had such a case no longer covers it.
- `scan` and `plan` no longer count the playgrounds of a monorepo as the program: a `playground/` or `playgrounds/` folder whose `package.json` files are private, in a repository that publishes a package outside it. Their code is outside the line counts, the units and the score, what they depend on is not a runtime dependency, and their tests still count as tests. vite goes from 1,119 modules and 56 runtime dependencies to 198 and 39. A playground that is published, or that has no published package next to it, counts as before. `__benchmarks__/` is now left out like `benchmarks/`; scores can change (Vue goes from 40 to 35: without the benchmarks, more than 30% of its modules sit in cycles).
- `cargo riir mcp` speaks MCP revision 2026-07-28 too, which has no handshake: `server/discover`, the version in the `_meta` of each request, and the errors it defines. Clients that open with `initialize` work as before.
- MCP: `scan` without `max_units` lists fewer than 100 units when the report would not fit one result, and counts the rest in `units_omitted`. On a large repository it came cut into two pages of broken JSON. With `max_units` it is as before.
- The website says to screen readers when a scan of "Try it on a repository" starts and how it ends, with the score or the reason it failed, and not the progress file by file. The buttons keep the keyboard focus while it runs.
- On phones, the website's button to try it on a repository is on the first screen: the longer description moved below the buttons.
- `scan` and `plan` no longer count copied libraries and material around the program as the program. A `deps/` folder is left out when one of its folders brings a licence file that the project does not have (the name alone is not enough), and includes of its headers show as vendored, not as missing imports. `docs/`, `examples/`, `benchmarks/` and the like, which were already outside the plan, are now outside the line counts and the score too, unless there is no code anywhere else; their tests still count as tests. The output says how many lines it left out and where, `--json` lists them in `folders_left_out`, and `--all-dirs` counts everything. Scores can change: redis goes from 266,919 lines and 74 to 167,381 and 84, express from 2,393 lines and 60 to 1,123 and 65.
- The crate map knows many more Python and Go dependencies of well-known applications, with notes where the replacement behaves differently (file formats, defaults, what is missing). Where nothing in Rust does the job, there is still no entry.
- `gate` shows why `diff` fails without a second run: under each of the four most common ways, its shortest case, with the input after shrinking and the file that keeps it, what differs, and the first line as the original and the port print it. `--json` has the same in `examples` of the check, one for each of `details`.
- Trying one of the website's examples, or opening a shared link to one, no longer uses one of the visitor's 60 requests an hour to GitHub: the site is built with their lists of files, renewed each week. The result says the day; typing the repository and scanning asks GitHub for the latest.
- The crate map knows many more C and C++ libraries, under the names CMake, pkg-config, vcpkg and `#include` give them, with notes on whether the replacement is pure Rust or binds the same C library. Where nothing in Rust does the job, there is still no entry. `scan` can now show more dependencies for the same project.
- On Windows, the hooks of a migration also read what the agent runs with PowerShell: `Set-Content riir.toml`, `Remove-Item` of a case or `git stash` are refused as in Bash, and the `permissions.deny` rules cover both. They only knew Bash. The hooks also work where Git Bash is not installed: their command was written for `sh`, and there it failed, which blocks the call, or let everything through. If you pasted the output of `cargo riir hooks` in your settings, print it again.
- Added `cargo riir diff --broken-output`, and `broken_output = ["closed", "full"]` in `[diff]`: at the end of a run, both programs run once more on the case that prints the most, with an output that nobody reads (`| head`) and on a full disk. It fails when the port panics there, complains where the original ends quietly, or says that all went well where the original fails. Nothing changes for a contract without it. The first works on Linux and macOS, the second only on Linux.
- Added `cargo riir status --badge port.svg`: a small image for a README with how many units are ported and how the last recorded run went, and in its title the commit and the day.

## 0.12.0 — 2026-12-30

Scan a repository in the browser, and start a migration with one command.

- Added `cargo riir init <program>`: writes a first `riir.toml` (the original's command, the port's binary, where the cases go and `[gate] original`) and the lines that `.gitignore` lacks. `diff` and `next` point to it when there is no contract.
- `unit pin` and `next` warn when `[gate]` names no `original`: the gate's `audit` cannot pass like that.
- `next --resume` no longer lists the files in `.riir/` as work to commit.
- `scan` runs in the browser too: paste a public GitHub repository in [the website](https://luckberonne.github.io/rewrite-it-in-rust/#try) to get its score, the reasons, the crates for its libraries, the plan and the card, without installing anything. It also takes a folder of your computer, which is not uploaded.
- `scan` and `plan` tell a program from what helps with it. The first targets start with the program: top-level `scripts/`, `tools/`, `hack/`, `ci/`, `cmake/`, `website/`, `playground/`, example apps and Java's `package-info`/`module-info` come after it, unless the program imports them. `docs_src/` is documentation, outside the plan. The dependencies of a `website/` or `playground/` next to a program with its own, and the tool requirements under `cmake/` or `ci/`, are development ones: they no longer count as runtime dependencies or as a GUI.
- The website also opens a ZIP of the code, on a phone too, without uploading it. When GitHub's limit of requests is used up, or a repository has too many files to download one by one, it offers the ZIP that GitHub gives, and says at what time the limit starts again.
- The crate map knows 225 Ruby gems instead of 36, with notes where the replacement behaves differently.
- The crate map knows the dependencies of well-known JavaScript, PHP, .NET and Java projects: the three of axios, for example, had no answer and now have one. Where nothing in Rust does the job, there is still no entry.

## 0.11.0 — 2026-12-26

Compare web servers, with the same requests for both.

- Added `cargo riir http -- COMMAND`: starts a web server on a free port of this machine, sends it the requests of a file (as in the `.http` files of the editors) and prints its answers. In `old` and `new`, it compares two servers with all that works on programs: `diff`, `--fuzz`, known failures and `gate`.

## 0.10.0 — 2026-12-26

Hooks for three more agents, and a gate that runs in a container without network.

- `cargo riir hooks --for codex`, `gemini-cli` or `opencode`: the hooks that keep the rules of a migration, for those agents. OpenCode's only refuses changes; the other two also run the gate when the agent stops and say where the work stands in a new context.
- Added `cargo riir gate --container IMAGE` and `[gate] container`: the whole gate in a container without network or anything of the machine, where a port that asks another process for the answers no longer passes. `examples/container` has an image to start from.
- `gate` no longer takes a base whose crates cannot be downloaded for one without tests: `tests` is `not checked`.
- Added `examples/lints`: clippy settings, ready to copy, for the mistakes a port makes.

## 0.9.0 — 2026-12-26

Compare libraries and not only programs, find the inputs that make a port slow, and see what the cases leave out.

- Added `cargo riir diff --grow [SECONDS]`: runs both programs on inputs that get longer, up to 512 KiB, and fails when the port's time grows faster than the input and than the original's, or when an answer differs.
- Added `cargo riir driver python`: prints a program that calls a function of a Python module and shows what it gives, with types and exceptions, to compare a library with a port that Python imports. It is the same file for `old` and `new`.
- Added `cargo riir driver javascript`: the same for a JavaScript module and a port that Node.js loads (napi-rs, or wasm-bindgen for Node.js).
- Added `cargo riir driver rust`: the other side of those two for a port that the original's language does not load. It writes the values of Rust with the same text.
- Added `cargo riir coverage`: runs the original on the cases and lists its files, functions and lines that none runs, which a port could leave out and still pass. Python and Node.js need nothing installed; for others, `--lcov` reads what their coverage tool writes.
- The case kept next to a finding of `diff --fuzz` has the `fixture` and the `before` of the case it comes from.
- `guard` and `unit pin` watch a driver in Rust that the contract runs as `riir_call`, and what the `Cargo.toml` files say to build it from.

## 0.8.1 — 2026-12-25

What porting four real programs whole showed (diff-so-fancy, marked, codespell and sqlparse), and a hole in `unit pin`.

**Checks that passed with 0.8.0 and can fail now**

- `unit pin` refuses a second pin of a unit when its contract, build rules, lints or tests are weaker than at the present pin, or when something is not committed. It lists what is weaker; a person takes the pin back with `unit reopen`. 0.8.0 took the weaker contract without a word.
- `guard` compares the drivers and generators that the contract's commands run, and what they import from their own folder. Complete a driver before the pin.
- The gate's `sources` check fails on a new or changed `build.rs`, `clippy.toml` or `.clippy.toml` in any crate of the port, not only at the project's root.
- The first `gate` run fails when the run itself writes a new file into a fixture; before, only the next one did.

**The migration**

- Added `cargo riir unit pin <name> --whole [PATH...]` and `/riir:migrate whole`: port a whole program as one unit.
- Pinning a unit prints what is weaker than at the newest pin of another unit.
- The hooks no longer allow a write to a frozen file after a `cd` that did not move the shell, such as one in a subshell or a pipe, and they judge `git -C` and `--work-tree` in their folder.
- The hooks refuse less where nothing is at risk: `git restore --staged`, scripts that only read, a finished migration, other repositories. The `permissions.deny` rules for the person's steps are narrower.
- Fewer false "in use" claims in `next` and `gate --unit`. `unit reopen` says how many gate runs the pin had taken.
- Fixed: on Windows, runs at the same time could fail with "Access is denied" on the state lock. A run no longer spins forever on an old lock that it cannot remove.
- Skills and agents say what a port may not add, and how to check drivers, generators and speed on long inputs: a passing gate can hide a slow path.

**The gate and the comparison**

- A generator that repeats inputs no longer fails the run at random: it is asked for more, and the run goes on with the distinct ones, says how many and prints the seed. The gate says how many inputs were the generator's own.
- `--json` has `protected: false` on a pass of `tests` or `assertions` that had nothing to protect, and the text counts them. The MCP `gate` tool takes `jobs`.
- Inputs on which both programs hit a limit are kept in `.riir/findings`, and the cases not compared show their arguments (`limit_args` in JSON).
- `diff --jobs` keeps apart cases whose inputs are hard links of the same file (Unix).
- An output file that cannot be read is reported as such, not as an unstable program.
- `diff --self-check` points out interpreter warnings that name the original's file, names the case that printed the original's path, and says more exactly what of stderr is compared.
- With `cwd = "fresh"`, a case with `before` may use `.`; `{root}` works in `[diff.fuzz] generator`; `--case` works with `--old-recorded` when cases were added.
- `diff --save-old` warns about today's date also where the local date is not the UTC one.

**Other fixes**

- `options` reads usage texts made of calls and wrapped argparse lines, passes no output path to the help command, and never runs a `find` or `rm` command for its help.
- `plan` and `scan` find the licence under `[gate] original`.
- A project folder whose name ends in a space no longer stops with "git cannot list".

## 0.8.0 — 2026-12-24

Semi-automatic migration: the tool says which unit comes next, an agent ports it, and a gate compares it with the original under a contract fixed beforehand. A person answers the questions and reviews.

**Checks that passed with 0.7.1 and can fail now**

- `guard` fails when a file that the cases use (`fixture`, `stdin`, `input`, paths in `args`, `before` and `steps`) was edited or removed since the base, or a file was added to a fixture. Files kept in Git LFS are compared by their pointer.
- `audit` finds more ways of starting a process (crates such as `duct` or `xshell`, `nix`, `fork`, functions declared in `extern` blocks), so `--max-spawns` can fail.
- `options` reads the options that only the usage line or an example shows, so `--fail-on-untested-options` can report options it missed before.

**The gate**

- Added `cargo riir gate --base <commit>`: one verdict (pass, fail or could not judge) on a ported unit, against the commit where its cases were pinned. It checks the original and the build rules, the contract, build, comparison with the original, processes and copied code, gaps, clippy, tests, assertions and, with `[gate] original_tests`, the original's own tests. `--json`, a stable fingerprint of the failure, `--record`, `--jobs N`. Also as a tool of `cargo riir mcp --allow-diff`.
- The base is read as git stores it: a planted folder, `export-ignore` or `git replace` do not change it. Submodules and links are compared by what they hold.
- It fails on new files in the original's folder, on changes to the keys of `Cargo.toml` that decide which tests run, and on expected-output files under `tests/`, `testdata/` or `snapshots/` that were edited or removed.
- `[gate]` in `riir.toml`: `original`, `runs` (programs that the original starts, so that the port may too), `original_tests`, `original_tests_count`, `original_tests_expected_failures`, `features` (build, lint and test with them, and compare the default build as well), `connect` and `[[gate.skip]]`. `guard` reports a change that loosens them.
- It names environment variables that change what was judged, and says when a check protected nothing.
- docs: what a pass proves, and what it does not.

**The migration**

- Added `cargo riir next [--json] [--resume]`: the next unit to port, with what an agent needs to do it, and where the migration stands. It works with languages the scan does not read (Perl, C#…): write the units in the table that `plan` leaves for them.
- Added `cargo riir unit pin|park|unpark|reopen|forget|ask|answer` and `gate --unit <id>`, with the state in `riir.migrate.toml` (commit it). `reopen` takes back a pin, also of units that passed: they need a new pin and a new gate. A pin with looser rules than an earlier one lists them for the person.
- `next` and `gate --unit` say when a passed unit shows no sign of being used by the program; `[gate] connect` decides whether that fails.
- Added `cargo riir hooks`: the Claude Code settings that hold the rules of a migration. They freeze the contract, the cases and the original while a unit is in progress, run the gate before the agent stops, resume after a compaction, and always leave reopening, answering and accepting to a person. The plugin ships them.
- Added `/riir:migrate`, the `semi-automatic-migration` skill and the `case-pinner` agent.
- Added `/riir:polish`: clean up a ported unit in small steps, under the same gate.

**Comparing, scanning and auditing**

- `diff --self-check` runs the original against itself, on the cases and on generated inputs, before you pin them. It fails when the original dies instead of answering (`[diff] expected_crashes` accepts it) and warns when it prints its own path.
- `unset = ["HOME"]` in `[[diff.case]]` runs a case without a variable.
- `diff --save-old` shows how far it is, says when the recording is very large and why, and does not warn about today's date when the case itself has it.
- `scan`, `plan` and `next` leave out what only judges the port: the frozen copy of the original when a live one is there, drivers, helpers, generators and the corpus. Each one is named; `--all-dirs` counts them.
- Python: a name imported through a package's `__init__` leads to the module it comes from, so a package that imports its extension there is no longer one big cycle.
- `audit` lists gaps (`--max-gaps N`, `gaps` in `--json`). With `--original` in a project with a `riir.toml` it shows what the gate's audit check fails on.
- `options` works before the port exists. With `--fail-on-untested-options`, a port that does not start is still an error.
- `guard`: fixed every input reported as gone when `inputs` points outside the contract's folder; a CRLF checkout is no longer an edit.

## 0.7.1 — 2026-12-23

- `plan` shows units registered with `cargo riir ported` as done. A box you ticked yourself stays when the tool unticks its own.
- MCP: `scan` and `plan` take `profile`, `diff` takes `jobs`.
- `cargo riir options --config FILE`.
- Clearer wording when `clean_env` fixed a single variable.
- The demo GIF is recorded from `scripts/demo/` with 0.7.0 output.
- The README is shorter; the reference moved to `docs/` (install, in-depth, tribunal). README.es.md and README.zh-CN.md follow the same structure.
- The site shows 0.7.0: what the tool does and that it does not translate code, the CLI first in the install section, and tabs for steps, options, guard and JSON. It says the port is checked against the original on the inputs you run, not proved equivalent. Phones: the Copy button no longer hides the end of a command, and the menu links stay visible without JavaScript.
- A Nix flake: `nix run github:luckberonne/rewrite-it-in-rust` and `nix profile install` give `cargo-riir` on x86_64 and aarch64 Linux and macOS.
- docs: the `c-to-rust` skill explains the header check (a `cbindgen.toml` that works on a header you did not write), mixed builds and what the command-line diff cannot see, with the `free(NULL)` trap.
- `diff`: cases where both programs hit the same limit (timeout, more than 16 MiB of output) are reported as not compared, not as differences; exit status 3. `--fuzz` does not blame them on the port nor shrink them, and `status` does not call such a run parity.
- `options`: BITS, LEVEL, LEN, THREADS… and "Number of …" help lines give `{number}`.
- `scan` leaves out vendored test frameworks (greatest, munit, unity, catch, doctest, acutest) and `stb_*.h` libraries, names them, and lists the stb ones as dependencies to replace. Headers without code come after the modules in the first targets.
- `diff` says when outputs differ only in the name the program was called by, and suggests the narrowest mask.

## 0.7.0 — 2026-12-23

- The report and the history record the locale and time zone of a run, and whether the command line replaced the contract's inputs or commands; `status` marks where they changed.
- JSON: `conditions` in the report; `conditions` and `replaced` in history lines.
- `cargo riir guard --base <ref>`: fails a pull request that makes the parity contract weaker (wider replace, higher tolerance, fewer inputs or files, input files with other content, new accept/ignore/unordered/compare, lower stderr level, longer known-failures list, changed old command or recording). CI example in the parity skill.
- `cargo riir diff --accept CASE --reason "…"` adds the `[[diff.accept]]` entry, pinned to the difference it just ran, without touching the rest of riir.toml. It refuses a read-only file; `cargo riir guard` reports the entry it adds.
- `[diff.fuzz] args` in `riir.toml` lists options that `--fuzz` combines with the generated inputs (some of them wrong on purpose); failures are shrunk to the fewest options and saved with a `.case.toml` that replays them. Without the key the generated inputs are the same as before. JSON: `fuzz.args`, `fuzz.invalid_args` and `fuzz.shrunk.args`.
- `[diff.fuzz] generator = "cmd"`: a program that prints one input for the seed in `RIIR_SEED`. `--fuzz N` takes half of its inputs from it; a generator that fails, hangs, prints nothing or repeats an input stops the run and names the seed.
- `plan`: names the cheapest cut for each dependency cycle (or says to port a small one whole), marks units over 1,000 lines as "split first", and adds a "Resume here" section. `scan --json` gains `cycle_advice`.
- `plan` and `scan` accept `--profile FILE` (`file,function,seconds` rows, or py-spy `--format raw`): time per module, and the most a port could speed the program up, as a ceiling. Time that cannot be put on a module is shown.
- Added `cargo riir ported add|list|remove` and `cargo riir status --drift`: tell when an original changed after it was ported.
- Added `cargo riir options` and the `[diff] help` key: lists the options the port does not document, and those no case or `[diff.fuzz] args` entry runs, with a ready-to-paste `[diff.fuzz] args` list.
- `cargo riir diff --jobs N` runs N cases at a time with the report, exit status and history of a run in order; cases that share an input never run together, `serial = true` keeps others apart, a timeout under load is confirmed alone, and no speed is claimed from cases that ran together. An interrupted run now ends the programs it started and puts back the inputs they edited (Unix).
- `[diff] cwd = "fresh"`, `fixture` and `{root}`: run each program in its own empty directory, compare what it writes there.
- `[[diff.replace]]` accepts `case` and `output`, and `numbered = true` to keep ids apart (`<id-1>`, `<id-2>`).
- Suggested masks cover only the case and output where the change was seen.
- `cargo riir guard`: a narrower or numbered replace is tighter, a wider or un-numbered one is looser.
- `plan` draws the import graph as a Mermaid diagram, collapsed by directory when it is big, always under 40,000 characters. A diagram you edited, or wrote, stays when the plan is written again.
- `before` and `steps` in `[[diff.case]]`: run several commands in one fresh directory, compare the exit code and output of every step, and name the step that differs. A line a program prints that looks like the one that names a step is shown with a backslash, so it cannot move the exit status of a step or hide a difference.
- `plan --history` lists the files that change most and the files that change together without importing each other, from the local git history, with the limits of what was read.
- `cargo riir diff` states what the run covered (cases, largest input, options run, what `clean_env` fixed) and up to three hints when it is thin; JSON has a new `coverage` field.
- No "blazingly wrong" tagline nor speed when the differing cases are commands that could not run; no speed for `docker`/`podman` commands (`speed_note`).
- `cargo riir options` understands `{root}`, `cwd = "fresh"` and `steps`, and exits 2 with "the help command failed" when the help cannot be run.
- A step in `steps` may be empty, and `before` sees `{}` and `$RIIR_INPUT`.
- Added: `{input_word}` in `[diff.fuzz] args`, a word of the case's own input (changed in case, cut, or with a character altered), falling back to `{word}`; the report counts the fallbacks (`args.no_input_word`).
- Added: every pair of listed options runs together at least once when `--fuzz N` allows it; the report and `--json` (`args.pairs`, `args.pairs_run`) say how many pairs ran. For a contract with `[diff.fuzz] args` and very few cases, the options of some cases change to make this so; with enough cases the generated cases for a seed are the same as before.
- Docs: what a green parity run does not cover, bug by bug, and the case that would catch it.

## 0.6.1 — 2026-12-22

- `scan` leaves out amalgamations and JavaScript bundles and names them, and no longer holds a small
  web front end in sub-packages against a whole repository.
- The README tribunal and the jq example show current figures.

## 0.6.0 — 2026-12-22

- `diff` fails when both programs end in an error with nothing on stdout on every case. It used to
  report parity, so a wrong path or flag in the contract passed CI. The report shows both error
  messages; `--compare-stderr` makes the error text the thing compared.
- `diff` compares each program with itself across `--runs`: one that changes its answer on the same
  input fails. Only the first run used to be looked at. Mask timestamps with `[[diff.replace]]`, or
  use `--runs 1` for commands that keep state.
- `diff` says so when no matching case printed anything, so that only exit codes were compared,
  instead of "Parity holds".
- `diff` says what a match means: `byte for byte`, or how many matches needed each `replace` pattern,
  the `float_tolerance` or `ignore_trailing_whitespace`. With such rules it also plants one-character
  changes in the outputs, in memory, and names the cases where none was noticed.
- `audit` lists the code that starts other processes, and `--max-spawns N` gates it: a port that runs
  the original matches on every input. The score does not change.
- `riir.toml`: `clean_env = true` runs both programs in the same small environment on every machine
  (UTC, `C` locale, 80 columns), and `[diff.env]` sets variables for every case.
- `cargo riir diff --case GLOB`, `--failed` and `--fail-fast` run part of a contract. The reports say
  how much was left out, `--record` refuses such runs, and they exit with status 3 when nothing that
  ran differs.
- On Windows, `[[diff.accept]]` entries match a case written with `/` or with `\`.
- `riir.toml`: `timeout` per case, and `timeout_factor` to stop a port that takes many times what the
  original does. The reports name the cases where the port is much slower, also when the total is faster.
- `riir.toml`: `ignore_crlf`, also `--ignore-crlf`, accepts CRLF against LF without hiding other
  trailing blanks.
- `diff` escapes what a terminal hides, starts long lines near the difference, and shows binary output
  in hexadecimal with its size and offset. In `--json`, `first_diff` holds the escaped text.
- `diff` reports `replace` patterns that match nothing.
- `diff` reports when stderr differs and is not compared, and `stderr = "ignore" | "warn" | "strict"`
  in `riir.toml` says what to do about it.
- When a program changes its answer between runs, `diff` prints the `[[diff.replace]]` entry that would
  mask a timestamp, duration, pid, address, UUID or temporary path. It is never applied.
- `diff` reports the largest difference that `float_tolerance` accepted.
- `float_tolerance` no longer matches a number too large for an `f64` with any other number.
- `diff` checks that the contract leaves something of stderr to compare, not only of stdout, and
  recognises masks such as `^error.*` that accept any text.
- `diff` counts apart the matches that compare only an exit code, with an example, and does not say
  "Parity holds" when they are most of the matches.
- `diff` compares the files the programs write: `{out}` in the commands is an empty directory for each
  run, and `[diff.files]` takes `compare`, `ignore` and `ignore_permissions`.
- `diff` puts an input back after a program edits it in place, and compares the edit.
- `diff` points out files that changed while the programs ran and that nobody compared, and no longer
  recommends `tool {} out.json && cat out.json`, which a port that writes nothing passed.
- `[[diff.accept]]` no longer covers a port that panics, crashes, times out, is not found or changes
  its answer: those cases fail now.
- `[[diff.accept]]` takes `difference`, which limits the entry to the difference that was looked at. The
  reports print it, and show what differs next to the reason.
- `diff` recognises a crash behind a shell (exit codes such as 139), and crashes on Windows.
- `audit` leaves out test code behind `#[cfg(all(test, …))]`, `#[test]` functions outside a test module
  and files that only tests bring in, and it audits modules that ship from directories called `fuzz`,
  `examples` or `tests`.
- `audit` lists the processes started through a renamed `Command` or a renamed `process` module, and no
  longer lists `clap::Command`.
- `diff --fuzz` shrinks failing inputs to the few bytes that matter, still failing for the same reason,
  and saves one example of each kind of failure, the first as soon as it appears. `--no-shrink` saves
  them all as they were.
- `scan` and `plan` follow `tsconfig.json` paths and the packages of a monorepo, ignore imports that only
  bring types, and mark the modules whose imports could not all be followed instead of calling them leaves.
- `audit --original <path>` looks for the original's code inside the port, with file, line and length,
  and tells it from usage texts, licences and data. `--max-original` gates it.
- `audit` lists the dependencies that can run code that is not Rust (`--max-runtimes`) and the pieces of
  the parity corpus found in the port (`--corpus`, `--max-answers`). A gate with nothing to look at fails.
- `scan` and `plan` find what Python, Ruby, Kotlin, Scala, Java, Go, C and C++ modules really depend on:
  Python imports by when they run and where Python looks, Ruby constants and requires across gems, Kotlin
  top-level functions, Scala import groups, nested Go modules and headers included with `<…>`.
- `scan` follows `-r` in requirements files and reads setuptools dynamic files, `setup.cfg` and
  `build.sbt`. Version pins (Gradle constraints and BOMs, NuGet central versions) and modules of the same
  repository are no longer dependencies.
- `scan` sees scripts without extension, and leaves out what only serves the crates of a started port. It
  reads files in parallel: about twice as fast on a large project.
- `scan` names the languages it does not know and the files it could not read, reads Tcl, `.perl` and
  files of up to 64 MB, and leaves out code from Bison, flex, SWIG and others, naming the grammar to port.
- Skills: corrected the FFI template (crate names, `cbindgen.toml`, `panic = "abort"`), the `c2rust` and
  napi-rs commands and the corrosion bridge call. The JNI export uses `jni` 0.22, and `autocxx` is no
  longer recommended by default.
- Skills: new behaviour traps for `debug_assert!`, JS `||` and whole numbers, napi-rs `Either`, bindgen
  enums, Go libraries on musl, the MSVC debug runtime and Python type stubs.
- Static Linux binaries for x86_64 and ARM64: npm and the GitHub action install them, so `cargo-riir`
  runs on Alpine and on distributions with a glibc older than 2.34. The glibc archives are still there.
- The GitHub action fails when the binary it installed does not start.
- Release files have build provenance attestations: `gh attestation verify <file> --repo
  luckberonne/rewrite-it-in-rust` checks which commit and workflow they come from.
- `cargo riir diff` groups the failing cases by how they fail, with the shortest example first and an
  id that lasts: "35 differ, in 4 ways". In every report; `groups` in the JSON.
- Without a `riir.toml`, `cargo riir diff` names the cases from the current directory again, not by
  their absolute path.
- `cargo riir diff --save-old FILE` records what the original answers, and `old_recorded` in
  `riir.toml` (or `--old-recorded FILE`) compares the port with it where the original can't run. A
  recording that no longer fits the contract is an error. `--run-old` runs the original anyway.
- `old_sources` in `riir.toml` makes a recording out of date when the original changes, and `cargo riir
  status --check-old` runs the original to tell whether it still answers what its recording says.
- `cargo riir diff --update-known --allow-new` lists the cases that fail for now, and how, in
  `riir-known.toml`. After that only new failures fail the run, a fixed case has to come off the list
  (exit status 4), and `--update-known` only shrinks it. Also `--known FILE` and `known` in
  `riir.toml`.
- `[[diff.compare]]` in `riir.toml` compares outputs as JSON or as lines in any order, with paths to
  ignore and lists without an order. The report counts what each match needed.
- `plan` and the crate map no longer recommend `autocxx` by default: Google archived it, and a
  community fork continues it.
- `scan` and `plan` state the licence of the original and note that a port may be a derivative work.
  New `license` field in the JSON report.
- `plan -o` updates an existing plan instead of overwriting it: ticked boxes, notes and edits are kept,
  and vanished modules are reported. New `--force` to start over.
- Skills: the parity testing skill says what known failures, files reported as not compared and `--fuzz`
  leave out.
- `status` no longer reports parity for a recorded run that did not compare everything: the records of
  the history have a new `unverified` field that says what was left out.
- `diff` says that files written into a folder of inputs become inputs, and names them from the
  directory of the project.
- `diff` on systems without procps (slim Debian images): a timeout left the program's children
  running, and a process left writing into `{out}` went unnoticed.
- The wordfreq example port matches the original on combining marks and on symbols that Rust counts as
  alphabetic, and takes file names that are not UTF-8.
- `float_tolerance` applies to decimals only: two integers must be equal, so ids, counts and years
  no longer pass for being close.
- `diff` on Windows: programs got the `{}` path with literal quotes in it, and `riir.toml` commands
  ran in `C:\Windows`. CI now runs the tests on Windows.
- `float_tolerance` no longer ignores whitespace: indentation and spacing count again, except the
  padding of a fixed-width column next to a number that changed.
- `diff --fuzz` does not mutate cases with an `[[diff.accept]]` entry, whose mutants failed for the
  reason already accepted. With such entries, a `--seed` gives different inputs than before.
- `audit`: a function that takes an `extern "C" fn(…)` callback is no longer counted as FFI from
  top to bottom, which hid its `unsafe` from `--max-unsafe`.
- `scan` ignores commented-out dependencies in CMake, Gradle, Meson, Conan, Makefiles and .NET
  projects, and reads `PackageReference` with its attributes in any order.
- The example workflow keeps the parity history between runs, so `cargo riir status` has one.
- The crate map and the skills no longer recommend crates that RustSec lists as unmaintained: `chrono`
  and `chrono-tz` (now `jiff` or `time`), `humantime` (`jiff`), `im` (`imbl`) and `rustybuzz`
  (`harfrust`). A weekly CI job checks them against the advisory database.
- The crate map warns that npm `semver` does not map 1:1 to the `semver` crate (no `||`, hyphen ranges or `v` prefix; comparators need commas) and lists `nodejs-semver`.
- `examples/js-to-rust-semver`: npm `semver` ported to Rust two ways, checked against node-semver's fixtures and 40,000 generated cases. The crate the map recommended disagrees on 10% of the yes/no questions; the hand port on none.
- `examples/c-to-rust-jsmn`: a real C library (jsmn) ported to Rust behind its own header, with the upstream tests and a differential fuzz run in CI.

## 0.5.3 — 2026-12-18

- The tribunal has seven new defendants: Linux, xz, fish, Blender, Bitcoin Core, TypeScript and Bun.
- `scan` skips Qt Linguist translations (`.ts` files that are XML) instead of counting them as
  TypeScript. Bitcoin Core was reported as 56% TypeScript.

## 0.5.2 — 2026-12-17

- `scan --card`, `--badge` and `plan -o` end with a one-line, stderr-only reminder that a star helps
  others find the project. Nothing is sent anywhere, and `--json` and stdout are untouched.
- `scan` no longer calls Zig or Pascal code "C/C++/Objective-C": it names the languages present.

## 0.5.1 — 2026-12-17

- `scan` counts block comments properly: the lines inside `/* … */` are no longer code, and a `/*`
  inside a string does not open one. C-like line counts drop (GNU coreutils: 81k → 72k lines);
  the tribunal table has the new numbers, with the same scores and verdicts.
- `scan` detects Xcode projects, and build files count even when they are very large.
- `plan`: the "list everything" suggestion repeats the path and `--all-dirs`; names with `|` or
  backticks no longer break the tables.
- `crates`: `--from` also applies to `--all --format json|markdown`, and `--format markdown` works
  with names.
- `setup --client cursor`: the snippet includes `"type": "stdio"`, as Cursor's field table asks.
- npm: the Windows binary is published as `@luckb/cargo-riir-win32-x64`; installing `cargo-riir`
  is unchanged.
- Arguments that are not UTF-8 no longer crash the CLI.

## 0.5.0 — 2026-12-17

- `cargo riir mcp`: a Model Context Protocol server on stdio. Agents get `scan`, `plan`, `crates`,
  `status` and `audit` as tools: JSON for `scan`, `crates`, `status` and `audit`
  (`structuredContent` for clients on the 2025-06-18 revision or later) and Markdown for `plan`.
  Results longer than `--max-output` bytes (40,000 by default) come in pages, each ending with the
  `offset` of the next one; pages are served from a cached result, so `diff --record` runs once.
  Without `--allow-diff` the server only reads files and opens no socket. `diff` always runs
  `./riir.toml` and is offered only with `--allow-diff`; the agent can pass comparison flags but no
  commands, inputs or contract path.
- `cargo riir diff --fuzz N`: also runs N inputs made by mutating the corpus files (or the stdin
  files of cases): bit flips, unicode and invalid UTF-8, deleted, duplicated and swapped lines, CRLF,
  edge numbers, splices, repeats and the empty input. They run once and stay out of the speed
  measurement; arguments and environment carry over from the case they came from. Failing inputs are
  saved in `.riir/findings/`. Every input comes from one seed, printed in the report (`--seed N`
  replays it). The report, `--json`, `--markdown` and the MCP `diff` tool show where each failing
  input came from and how it was mutated.
- `cargo riir diff --junit FILE.xml`: a JUnit report for CI test views. Corpus and contract cases
  are one suite, generated inputs another (named with the seed). Accepted differences are skipped
  tests with their reason, and out-of-date accept entries go to `system-out`.
- `action.yml`: `uses: luckberonne/rewrite-it-in-rust@<tag>` installs the prebuilt `cargo-riir`
  from a release (Linux x86_64/ARM64, macOS Apple Silicon), after checking it against `SHA256SUMS`.
  `examples/github-actions/riir.yml` is a complete workflow: scan, parity with 200 generated
  inputs, status, audit, and the reports uploaded as an artifact. CI runs the action on Linux
  (x86_64 and ARM64) and macOS.
- npm: `npm install -g cargo-riir` installs the prebuilt binary for Linux x64/arm64, macOS on Apple
  Silicon or Windows x64, as an optional dependency, through a small launcher; nothing is downloaded
  at run time. `npm/build.mjs` builds the packages from a release's archives after checking
  `SHA256SUMS`, and `publish-npm.yml` publishes them after each release (once `NPM_PUBLISH` is
  set), then `server.json` to the MCP Registry as `io.github.luckberonne/riir`. CI installs the
  packages on Linux x64/arm64, macOS and Windows.
- README and site: what the kit is for (deciding whether and how to migrate) and a "When not to use
  this" section: no translator, evidence rather than proof, side effects outside the output,
  algorithmic or I/O slowness, nobody to maintain the Rust, and a score that doesn't decide for you.
- `cargo binstall cargo-riir` downloads the release archive instead of compiling.
- A test plants a port that only replays the corpus outputs: it passes the corpus and must fail
  under `--fuzz`. CI also runs the `wordfreq` example with 200 generated inputs.
- `cargo riir setup`: prints how to register the server with Claude Code, Codex, Cursor, Gemini CLI
  and OpenCode, and how to add the skills. It writes nothing.

## 0.4.1 — 2026-12-17

- `cargo riir diff`: an input that can't be read fails its case. It used to be piped as empty to
  both programs, which then agreed on nothing and reported parity.
- `cargo riir diff --inputs`: each directory and file once, by its real path. A symlink back up the
  tree no longer recurses forever, and overlapping inputs no longer run a case twice.
- `cargo riir scan`: declared dependencies count once per name. `requests`, `httpx` and `urllib3`
  share a crate-map row but are three dependencies; an import guess still adds nothing when a
  declared package already covers its row.
- `cargo riir scan`/`plan`: first targets never wait on a dependency cycle, not even through other
  units; `src/foo.py` next to `src/foo.js` are two units (C/C++ sources and headers, and JS/TS
  files, still pair up).
- `cargo riir plan`: a project that is already Rust gets a short checklist instead of a migration
  strategy for its leftover scripts.
- Python and Maven manifests: URL, VCS and path lines in `requirements.txt` and `setup.py` no longer
  become packages (`name @ url` and `#egg=name` still count), and `pom.xml` ignores
  `dependencyManagement`, plugin dependencies and comments.
- `cargo riir audit`: finding FFI items is linear (10,000 `no_mangle` functions took seconds).
- `cargo riir audit`: hotspot paths are aligned, and each line shows its `as` casts, so files that
  are there only for casts no longer look clean.
- Site: `riir.toml` and `cargo riir status` tabs, a FAQ entry on mutation testing, the current
  `audit` and `crates` output, and copy buttons that copy commands without the `$ ` prompt.
- Docs: the `rewrite-it-in-rust` skill says stderr is compared only with `--compare-stderr`, and
  CONTRIBUTING runs fmt, clippy and tests over the whole workspace with `--locked`.

## 0.4.0 — 2026-12-17

- `riir.toml`, the parity contract: `cargo riir diff` without `--old`/`--new` reads it (`--config FILE`
  for another path; flags override it). It holds the commands, corpus, `[[diff.case]]` entries with
  args, stdin and env vars, `[[diff.replace]]` regexes, `float_tolerance`, and `[[diff.accept]]`
  differences kept on purpose, each with a reason. Accepted differences don't fail the run; entries
  that no longer differ, or name no case, are reported. Unknown keys are an error.
- `cargo riir diff --markdown`: a summary to paste into a pull request.
- `cargo riir diff --record` and `cargo riir status`: parity over time, per commit, with a sparkline,
  the commit where parity broke, and `--json`.
- Mutation testing in the `rust-parity-testing` skill, the `parity-checker` agent and `/riir:verify`:
  wire the corpus into a Rust test and run `cargo mutants`, and why a perfect score is not enough.
- `examples/wordfreq`: a `riir.toml` with two extra cases (no arguments, missing file), a parity test
  for `cargo test` and `cargo mutants`, and CI that uses both.
- Add the GitHub Pages site (English, Spanish, Simplified Chinese), generated by the dependency-free
  `riir-site` binary and deployed by Actions.
- Site: localize the mobile menu labels, keep transcripts accessible without JavaScript, and improve
  muted-text contrast.
- Site: embed the stylesheet and script as Rust string constants, so `site/src/` stays Rust-only.
- CI: run the MSRV check over the whole workspace and rebuild Pages when `Cargo.toml` or `Cargo.lock`
  changes.

## 0.3.2 — 2026-12-17

- Release workflow: pass the repository explicitly when uploading `SHA256SUMS`, since the checksums
  job does not check out the repository.

## 0.3.1 — 2026-12-16

- Release workflow: refuse tags that do not match `Cargo.toml`, and publish `SHA256SUMS` with the
  binaries.
- READMEs: document the glibc 2.34 requirement for Linux binaries and refresh the tribunal commits.

## 0.3.0 — 2026-12-16

- `diff`: speed is measured over several runs (`--runs`, default 3; median, alternating order) and
  only claimed beyond the noise; otherwise it says "inconclusive". `--runs 1` runs each side once and
  claims nothing.
- `scan` and `audit`: `--card FILE.svg` and `--badge FILE.svg` draw a shareable card or badge locally.
- `crates`: npm micro-libraries (`left-pad`, `is-odd`…) answer "std: no crate needed".

## 0.2.5 — 2026-12-16

- `scan`: Perl `t/*.t` tests are counted.
- `scan`: from 80% Rust the verdict is "ALREADY RUST", with the rest listed as what is left.
- `scan`: CMake build tools (PkgConfig, Threads, Java, Doxygen…) are not dependencies.
- `scan`: a `Gemfile` in a non-Ruby project counts as development only.
- `scan`: `Example/` and other auxiliary folders are matched regardless of case.

## 0.2.4 — 2026-12-16

- `scan`: counts Haskell, Zig, OCaml, Clojure, F#, Visual Basic, Pascal, Crystal, Nim, Julia and
  Groovy. Before, a verdict could ignore most of a project.
- `scan`: C++ headers named `.h` are C++ even when the repository also has C files.
- `scan`: compiled `requirements.txt` files (pip-compile, uv) count direct dependencies only.
- `scan`: `dist/` and tool configs next to a `package.json` are not port targets.

## 0.2.3 — 2026-12-16

- `scan`: reads Android version catalogs written with `group` and `name`.
- `scan`: generated files (EF designers, protobuf, `@generated`, "DO NOT EDIT") are left out and counted.
- `scan`: build scripts and tool configs are no longer port targets.
- `scan`: a repository's own npm and Python packages are not counted as dependencies.
- `scan`: `dev` and `test` extras in `pyproject.toml` count as development only.
- `scan`: warns when the main code has no import graph (C#, for instance); `test-*` files are tests.

## 0.2.2 — 2026-12-16

- `scan`: Java and Kotlin packages named `example`, `samples`, `demo`, `testing`, `spec`… are no
  longer mistaken for example or test folders (`com.example` projects showed zero modules).
- `scan`: quoted `a:b` strings in Gradle files (compiler flags, task paths) are not dependencies.
- `scan`: a `requirements.txt` under `utils/` counts as development only.

## 0.2.1 — 2026-12-16

- `scan`: Java, Kotlin and Scala now link same-package references and wildcard imports.
- `scan`: reads dependencies from `setup.py` and `*.gemspec`; a repository's own gems are not counted.
- Skills: 14 factual fixes (JS regex, Go JSON, Java `Math.round`, c_char, PyO3 free-threading, cxx
  `build.rs`, jni and UniFFI commands, cargo-fuzz, C# / Rustler / `stdcall` notes).
- Crate map: `bincode` removed (RUSTSEC-2025-0141); `bcrypt` listed before `argon2`.

## 0.2.0 — 2026-12-16

Verdicts and dependency counts change in this release.

- `diff`: no more false "parity holds" (missing commands, crashes, non-UTF-8 output), file names are never
  run by the shell, `--timeout` kills the whole process tree, captured output is capped. A quoted `'{}'`
  is now rejected.
- `audit`: keeps auditing after a `#[cfg(test)]` item, discounts only `extern` items, and fails when there
  is no Rust to audit.
- `scan`: keeps source packages named `build`/`coverage`; ignores docs, tooling and indirect dependencies;
  resolves `<project/header.h>`, parenthesised Python imports and Ruby `require`; skips TypeScript type
  imports; ranks header-only units last.
- Fix the documented `cargo install` command. Linux binaries are built on an older glibc.

## 0.1.1 — 2026-12-16

- `scan`: top-level `t/` directories (Git, Perl) count as tests.
- `scan`: the language table header lines up when colours are on.
- `scan`: friendlier verdict for repositories with no source code.
- README: demo GIF, the RIIR Tribunal (verdicts for projects reported in ansuz/RIIR), 简体中文 translation.
- CI: optional crates.io publishing with Trusted Publishing.

## 0.1.0 — 2026-12-16

First release. 🦀

- 13 Agent Skills: `rewrite-it-in-rust`, `should-i-rewrite-it-in-rust`, `rust-ffi-boundary`,
  `rust-parity-testing`, `idiomatic-rust-cleanup`, `rust-crate-equivalents`, `c-to-rust`, `cpp-to-rust`,
  `python-to-rust`, `js-ts-to-rust`, `go-to-rust`, `java-kotlin-to-rust`, `other-languages-to-rust`.
- Claude Code plugin `riir` with 9 slash commands and 3 subagents (`rust-porter`, `parity-checker`,
  `unsafe-auditor`).
- `cargo riir` CLI: `scan`, `plan`, `crates` (1,200+ library names), `diff`, `audit`, `ferris`.
- `examples/wordfreq`: Python → Rust port with a 42-file parity corpus and a deliberately naive port.
