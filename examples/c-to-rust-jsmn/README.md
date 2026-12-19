# C → Rust: jsmn

A real C library ported to Rust behind its own header, with parity proven by the
original test-suite and by `cargo riir diff`.

[jsmn](https://github.com/zserge/jsmn) (MIT, ~4k★) is a 470-line JSON tokenizer
distributed as a single header. `jsmn.h`, `LICENSE`, `Makefile` and `test/` are
the upstream files at commit `25647e6`; `Makefile` only gained the `test_rust*`
targets. Everything new is in [`rust/`](rust) and [`parity/`](parity).

```console
$ cargo riir scan jsmn
  C   6 files   524 code   407 tests
  Crab score: 100/100 🦀🦀🦀 BLAZINGLY JUSTIFIED
```

## The seam

jsmn has no `.c` file, so the seam is its public ABI: `jsmn_init` and
`jsmn_parse`. [`rust/src/lib.rs`](rust/src/lib.rs) exports both with the same
signature. C code compiles with `-DJSMN_HEADER` (declarations only) and links
`libjsmn_rs.a`; nothing else changes.

`JSMN_STRICT` and `JSMN_PARENT_LINKS` change the grammar and the layout of
`jsmntok_t`, so they are Cargo features (`strict`, `parent_links`) and each
combination is its own library.

It is a bug-for-bug port: same return codes, same parser state after an error,
same quirks. The one deliberate difference is that an out-of-range token index
aborts instead of being undefined behaviour.

## Proof

```sh
make test_rust       # upstream C test-suite against the Rust library: 16/16 in 4 variants
parity/run.sh 5000   # cargo riir diff, C vs Rust, 4 variants
```

`parity/dump.c` feeds a file to the parser in four modes (count only, full,
a pool of 3 tokens to force `NOMEM`, and a half-then-whole incremental run) and
prints every return code, the parser state and every field of every token. The
same source is built against the C header and against the Rust library, and
`cargo riir diff` compares the two outputs. The corpus is 108 seeds taken from
the test-suite; `--fuzz` mutates them.

Result: 20,108 inputs per variant, 0 differences. As a control, deleting one
line (the `pos` rewind on an invalid `\u` escape) makes it report 176
differences.

Not measured: speed. And a pass covers these inputs, not every input.
