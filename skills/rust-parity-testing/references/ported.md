# Know when an original changed after it was ported

While a port lasts months the original keeps changing. `cargo riir ported add legacy/lex.c legacy/lex.h --to src/lex.rs`
records the original files (full paths from the project, SHA-256 of each) of a ported unit in `riir.ported.toml`, next to
`riir.toml`. Commit it: unlike `.riir/` it is a fact about the project, not a measure of one machine. The file is sorted and
one line per file, so branches that port different units merge cleanly. `ported list` shows each unit and whether its originals
are as they were; `ported remove src/lex.rs` forgets one. `cargo riir status --drift` exits 1 when an original changed, or is
moved or gone (or the Rust side is), names the files and the Rust side to review, and prints the `ported add` to run once the
change is ported (adding the same `--to` again replaces the entry). It exits 2 when nothing is registered, so a CI step
that checks nothing does not pass. A change of line endings only is shown but does not fail. Directories are not
accepted: list the files.
