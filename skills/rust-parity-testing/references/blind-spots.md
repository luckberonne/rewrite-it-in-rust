# What a green run does not cover

"Parity holds on every input" is about the inputs, arguments, steps and environment the contract runs. A port that is
wrong somewhere else passes. The report says what the run had (cases, largest input, what `clean_env` fixed) and adds a hint
when that is thin, but it cannot say what the contract left out. These were found by porting a Python todo-list
CLI that keeps its state in files and planting twelve bugs one at a time. Each row says whether the contract, as the
docs tell you to write it, noticed, and what to add when it did not. Check the rows that fit your program.

| A bug like this | Seen by | What to add |
|---|---|---|
| An option is ignored in one combination (`-g` is skipped when `--done` is given) | Seen by `--fuzz` when the options are listed in `[diff.fuzz] args`: every pair runs together once, and the report says `15 of 15 pairs of options ran together`. With `-g {input_word}` the value is a word of the input, so the search finds something. Not seen from `args` cases alone | List the options in `[diff.fuzz] args`, with `{input_word}` for a value taken from the input, and run `--fuzz` |
| Two options given together, and the port decides the other way round (`-f` with `-r`) | Same as above; a case that needs a state first is not modelled | A case with both: `args` or `steps` |
| Off by one on a prefix, a count, a limit | `{input_word}` cuts words to prefixes, so a prefix option is seen when listed; a count or a limit is not | A case just under, on and over the limit; for a state that grows, `steps` |
| Text handling that differs only for non-ASCII (`lower()` of `Ñ`) | Seen by `--fuzz` when the corpus has such words and the option is listed with `{input_word}` (it changes the case of a word); not seen otherwise | Put the value in the case itself (`-g ÑANDÚ` on a fixture that has it) |
| Depends on the time zone or language | Not seen with `clean_env = true`, which fixes both to `UTC`/`C`: the report says `clean_env fixed LANG=C TZ=UTC` and hints at it until a case sets `TZ` | Run the contract again from a copy with `[diff.env] TZ = "<production zone>"` (`cargo riir diff --config riir-tz.toml`), or add a case with `env = { TZ = "…" }` |
| Wrong on a big input | Not seen, but the report prints `largest input` and hints when every input is under 64 KiB | Add one input as big as production's (a file of a few MiB) |
| State lost or kept in the wrong file between runs | Seen, if a case runs two steps and `cwd = "fresh"` compares the files | `steps`, with the same list of tasks read back at the end |
| Wrong exit code on a write that fails | Seen only by a case that makes it fail (a directory that does not exist) | One case per way the program can fail |
| A panic in `tool \| head`, or exit 0 when the output did not fit on the disk | Not seen: the output always arrives | `broken_output = ["closed", "full"]` in `[diff]`, or `--broken-output` once |
| A different error message, same exit code and stdout | Seen with `stderr = "strict"`; with the default (`warn`) the run is green and the report prints the first line that differs | Choose `strict` or `ignore` in the contract: someone decides |
| A file with other permissions | Seen: with `cwd = "fresh"` or `{out}` the modes are compared | |
| A race, or an order that depends on a `HashMap` | Seen when the answer changes between the runs (`--runs` 3 by default) or the file differs; not seen if it happens once in a thousand | Use `IndexMap`, sort, and run `--fuzz` more than once with other `--seed`s |
| A missing last newline in a file or in stdout | Seen: bytes are compared | |

Two things only show up with `--fuzz`, and only for some seeds: a port that reads a file of hand-written ids with
other lengths than the ones the program makes (it panicked on a slice), and one whose answer depends on the order of a
hash map. Run `--fuzz` with two or three seeds before you call a port done, and put every failure it saves in the corpus.

- Speed: when the original runs in a container (`docker run`), its time is mostly start-up. A command that starts with
  `docker`, `podman` or `nerdctl` gets no speed in the report; time the program inside the container.

## Setting up a program that keeps state

- `before` of `[diff]` sees the corpus file of its case: `before = "cp {} tasks"` or `cp $RIIR_INPUT tasks`. A case with
  `steps` cannot have an `input`: give it a `fixture` directory for the state it starts from.
- A step may be empty (`""`): it runs the program with no arguments, and the report calls it `(no arguments)`.
- `{root}` is the project, for `old`, `new` and `before` under `cwd = "fresh"`. `cargo riir options` runs the help the same
  way, in a fresh directory with `{root}` set, and counts the options that `steps` run. A help command that cannot start
  says "the help command failed" and exits 2.

## Drivers written by hand

A driver per side is a second port that nothing checks: what it prints differently looks like a bug of the port,
and what both drivers drop is never compared. Keep each one thin (read the input, call the unit, print the result
and the error, in one shape on both sides) with no logic of its own, or test the driver itself, error inputs
included.

For a Python library whose port is imported from Python (PyO3), don't write one: `cargo riir driver python > drivers/riir_call.py`
prints a tested driver that runs both sides, and `cargo riir driver javascript > drivers/riir_call.mjs` one for a port that Node.js loads (`docs/in-depth.md`, "A library instead of a program"). When that language does not load the port, `cargo riir driver rust` prints the Rust side of
either: you write the call of each function, with its arguments, and the names of its errors and classes.
