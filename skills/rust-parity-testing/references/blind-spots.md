# What a green run does not cover

"Parity holds on every input" is about the inputs, arguments, steps and environment the contract runs. A port that is
wrong somewhere else passes, and the report only says "Only N inputs". These were found by porting a Python todo-list
CLI that keeps its state in files and planting twelve bugs one at a time. Each row says whether the contract, as the
docs tell you to write it, noticed, and what to add when it did not. Check the rows that fit your program.

| A bug like this | Seen by | What to add |
|---|---|---|
| An option is ignored in one combination (`-g` is skipped when `--done` is given) | Not seen | A case that runs the pair. `[diff.fuzz] args` picks options at random but its values know nothing of the input: `-g {word}` finds a task by chance only |
| Two options given together, and the port decides the other way round (`-f` with `-r`) | Not seen | A case with both: `args` or `steps` |
| Off by one on a prefix, a count, a limit | Not seen | A case just under, on and over the limit; for a state that grows, `steps` |
| Text handling that differs only for non-ASCII (`lower()` of `Ñ`) | Not seen | Put the value in the case itself (`-g ÑANDÚ` on a fixture that has it); the corpus and the options are not matched to each other |
| Depends on the time zone or language | Not seen with `clean_env = true`, which fixes both to `UTC`/`C` | Run the contract again from a copy with `[diff.env] TZ = "<production zone>"` (`cargo riir diff --config riir-tz.toml`) |
| Wrong on a big input | Not seen: nothing in the report says how big the inputs were | Add one input as big as production's (a file of a few MiB) |
| State lost or kept in the wrong file between runs | Seen, if a case runs two steps and `cwd = "fresh"` compares the files | `steps`, with the same list of tasks read back at the end |
| Wrong exit code on a write that fails | Seen only by a case that makes it fail (a directory that does not exist) | One case per way the program can fail |
| A different error message, same exit code and stdout | Seen with `stderr = "strict"`; with the default (`warn`) the run is green and the report prints the first line that differs | Choose `strict` or `ignore` in the contract: someone decides |
| A file with other permissions | Seen: with `cwd = "fresh"` or `{out}` the modes are compared | |
| A race, or an order that depends on a `HashMap` | Seen when the answer changes between the runs (`--runs` 3 by default) or the file differs; not seen if it happens once in a thousand | Use `IndexMap`, sort, and run `--fuzz` more than once with other `--seed`s |
| A missing last newline in a file or in stdout | Seen: bytes are compared | |

Two things only show up with `--fuzz`, and only for some seeds: a port that reads a file of hand-written ids with
other lengths than the ones the program makes (it panicked on a slice), and one whose answer depends on the order of a
hash map. Run `--fuzz` with two or three seeds before you call a port done, and put every failure it saves in the corpus.

- Speed: when the original runs in a container (`docker run`), its time is mostly start-up. "41x faster" in such a report
  measures `docker`, not the port.

## Setting up a program that keeps state

- `before` and the commands in `steps` do not see the corpus file: `{}` is empty in `before`, and `$RIIR_INPUT` is not
  set. To use a corpus file as the state the program starts from, give each case a `fixture` directory, or have a
  small wrapper script copy its stdin to the state file (a command without `{}` gets the corpus file on stdin):
  `cat > tasks`, then `exec the-real-program "$@"`.
- A step cannot be empty. A program that lists when it gets no arguments needs one of its own spellings for it
  (`--`, a `--list` option), or a case of its own that has `args` and a `fixture`.
- `{root}` is replaced in `old` and `new` only when `cwd = "fresh"` runs them. `cargo riir options` runs the help
  commands as written, so give it commands that are on the `PATH` (a wrapper script) instead of `{root}/…`.
