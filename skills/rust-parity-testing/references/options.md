# Find the options nobody runs

To find the options nobody runs, put `help = "--help"` in `[diff]` (or `{ old = "-h", new = "--help" }`) and run
`cargo riir options`: it reads both programs' help and lists the options the port does not document, the ones only
it documents, and those of the original that no `[[diff.case]]` (`-abc` counts as three) and no `[diff.fuzz] args`
runs, with a `[diff.fuzz] args` list to paste. Read the list before pasting: entries marked as writing or
deleting would run on your corpus. The parser is conservative and reports how many lines it could not read, and
that it found no option at all; `--json` has the same facts, and `--fail-on-untested-options` fails a build.
