# jsmn-rs

A Rust implementation of `jsmn_init` / `jsmn_parse`, ABI-compatible with
`jsmn.h`. It is a bug-for-bug port: same return codes, same parser state after
errors, same quirks (including the `FIXME` cases in `test/tests.c`).

Cargo features mirror the C macros and change the ABI, so build one library per
combination:

| C macro | Cargo feature |
|---|---|
| `JSMN_STRICT` | `strict` |
| `JSMN_PARENT_LINKS` | `parent_links` |

Link it by compiling your code with `-DJSMN_HEADER` (declarations only) and
adding `libjsmn_rs.a`.

## Check parity

```sh
make test_rust          # the original C test-suite against the Rust library
parity/run.sh 5000      # differential fuzzing C vs Rust, all four variants
```

`parity/run.sh` needs [`cargo riir`](https://github.com/luckberonne/rewrite-it-in-rust).
Out-of-range token accesses abort instead of being undefined behaviour.
