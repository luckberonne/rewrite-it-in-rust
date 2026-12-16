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
