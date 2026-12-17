# wordfreq — a tiny port, done properly

`legacy/wordfreq.py` prints the 10 most frequent words of a UTF-8 file. Two Rust ports:

- `src/main.rs` — the real port. Same output, same exit codes, `// PARITY:` notes where Rust and Python differ.
- `src/bin/naive.rs` — the port people write at 2 a.m.: ASCII-only. It looks right on English text.

```bash
cargo build --release
python3 gen_inputs.py        # regenerates tests/parity/ (already committed, deterministic)

cargo riir diff --old 'python3 legacy/wordfreq.py {}' --new './target/release/wordfreq {}' --inputs tests/parity/
cargo riir diff --old 'python3 legacy/wordfreq.py {}' --new './target/release/wordfreq-naive {}' --inputs tests/parity/
```

The first command reports 42/42 matches. The second fails on 33 inputs, starting with the first
accented word. The corpus mixes English, Spanish, German, French, Greek, Russian and Japanese text,
emoji, CRLF line endings, underscores, digits, ties and empty files — the kind of inputs a quick
manual test never covers.

## The contract: `riir.toml`

The same check, written down once. [`riir.toml`](riir.toml) holds the two commands, the corpus and
two cases that are not files: no arguments, and a file that does not exist.

```bash
cargo riir diff                                              # 44/44 match
cargo riir diff --new './target/release/wordfreq-naive {}'   # 35 differ: it also panics without a file
cargo riir diff --markdown                                   # a summary for the PR
cargo riir diff --record && cargo riir status                # parity over time, per commit
```

## Do the tests catch bugs?

[`tests/parity.rs`](tests/parity.rs) runs the same corpus and cases as a Rust test (it needs
`python3`), so `cargo test` checks parity and [cargo-mutants](https://mutants.rs) can use it:

```console
$ cargo install --locked cargo-mutants
$ cargo mutants
Found 9 mutants to test
ok       Unmutated baseline in 0s build + 0s test
9 mutants tested in 8s: 9 caught
```

Every planted bug in `src/main.rs` makes the parity test fail. (`.cargo/mutants.toml` leaves out the
naive port: it is wrong on purpose and no test defends it.)

Now the catch. Give the naive port a test with only the English sample and it scores 7 of 7 caught,
a perfect mutation score, while it fails 35 of the 44 parity cases. Mutants change the code you
wrote; they never invent the input you didn't think of. The score tells you the tests are awake.
The corpus tells you they're looking at the right things.
