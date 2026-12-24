# Find the options nobody runs

To find the options nobody runs, put `help = "--help"` in `[diff]` (or `{ old = "-h", new = "--help" }`) and run
`cargo riir options`: it reads both programs' help and lists the options the port does not document, the ones only
it documents, and those of the original that no `[[diff.case]]` (`-abc` counts as three) and no `[diff.fuzz] args`
runs (`steps` count, and with `cwd = "fresh"` the help runs there, with `{root}` set), with a `[diff.fuzz] args` list to paste. Read the list before pasting: entries marked as writing or
deleting would run on your corpus. The parser is conservative and reports how many lines it could not read, and
that it found no option at all; a help command that can't start (`command not found`) says "the help command failed" and exits 2, except the port's before it exists: then only the original is read, and a note says so. `--json` has the same facts, and `--fail-on-untested-options` fails a build (exit 2 when the port can't start).
If the contract is not `./riir.toml`, name it with `--config FILE`, as `cargo riir diff` does (a path argument works too).
