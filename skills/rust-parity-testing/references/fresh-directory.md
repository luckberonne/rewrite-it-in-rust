# Each run in a directory of its own

- **Each run in a directory of its own**: `cwd = "fresh"` in `[diff]`. Every run of every program starts in a new,
  empty directory, and all it leaves there is compared like `{out}` (the report calls the directory `{out}`). The
  project is `{root}`: `old = "python3 {root}/legacy/tool.py"`. `fixture = "tests/repo"` (or `fixture` in a case)
  is copied in first and never modified; files nobody touched are not counted as compared. A word in a command that
  is a path of the project (`python3 legacy/tool.py`) is an error that names the `{root}` form; one that can't be
  seen from here (`python3 -m tool` finding its module through the directory) fails in both programs, so check
  that the first run prints something. `{}` and `$RIIR_INPUT` are absolute paths; `$RIIR_ROOT` holds the project.
  It can't be combined with `[diff.files] compare`, which would be redundant.
- **Programs that remember** (a repository, a database, a cache): in the fresh directory, `before = "git init -q"`
  (in `[diff]`, or in a case, where it replaces the global one) prepares it for both programs, outside the measured
  time; it must exit 0, or the case fails and never matches. In a case with an input, `before` sees `{}` and `$RIIR_INPUT` like the program does (a corpus file can be the state a run starts from). An empty step (`""`) runs the program with no arguments. `steps = ["add x", "list"]` in a case are arguments of
  the command, run one after the other in the same directory: the exit status and output of every step are compared,
  and the report names the one that differs (``step 3 `list` stdout differs at line 2``). A step that fails does not
  stop the rest; one that times out, can't start or isn't found does. Each step gets the case's timeout; `steps`
  replaces `args` and can't have `input` or `stdin` (use a `fixture`). `--fuzz` skips these cases and says so.
  Files the programs write that differ by nature (`.git/index` keeps timestamps) go in `[diff.files] ignore`.
  The lines that name the steps are never counted as output: "nothing compared", "only exit codes" and the planted
  changes look at what the programs printed. The exit status of each step is read before any `replace`. A
  `[[diff.compare]]` rule for stdout or stderr that reaches a case with steps is an error.
