---
name: rust-parity-testing
description: Prove that a Rust port behaves exactly like the program it replaces - characterization and golden tests, differential testing (cargo riir diff for CLIs, proptest/hypothesis/fast-check for libraries), differential fuzzing with cargo-fuzz, snapshot tests with insta, shadow traffic, float tolerances, normalising non-determinism, and performance parity with hyperfine/criterion. Use whenever porting code to Rust, reviewing a port, or when someone claims a port "works" without evidence.
license: MIT
metadata:
  version: "0.3.1"
  repository: "https://github.com/luckberonne/rewrite-it-in-rust"
---

# Parity testing: prove nothing changed

A port is done when the evidence says so. "It compiles" and "the happy path works" are not evidence.

## The ladder (use as many rungs as the risk deserves)

1. **Ported unit tests** — move the original tests along with the code, same cases, same expectations.
2. **Characterization / golden tests** — run the *original* on real inputs, store outputs, assert the
   port reproduces them byte for byte (`insta` snapshots or plain files).
3. **Differential tests** — feed the same input to old and new, compare. CLIs: `cargo riir diff`.
   Libraries: a property test calling both implementations.
4. **Differential fuzzing** — `cargo fuzz` target that runs both and asserts equality (and no crash).
5. **Shadow mode** — in production, run the new path alongside the old one, serve the old result,
   log differences. Flip when the diff log stays empty for long enough.

## Build a corpus that means something

- Real-world inputs (anonymised), every file the old test suite uses, every bug reproducer from
  the tracker, and edge cases: empty, one byte, huge, invalid encodings, unicode (combining marks,
  emoji, RTL), CRLF, negative/zero/overflow numbers, NaN/inf, deeply nested data, duplicate keys.
- Keep it in the repo (`tests/parity/`); add each new divergence you find as a regression case.
- Measure coverage of the **Rust** side (`cargo llvm-cov`) while running the corpus; add inputs until
  every branch you ported is hit.
- A handful of inputs proves very little. Aim for every branch covered plus thousands of generated cases.

## CLI / program-level parity

```bash
# {} is replaced by the input path; without {} the file is piped to stdin
cargo riir diff \
  --old 'python3 legacy/tool.py {}' \
  --new './target/release/tool {}' \
  --inputs tests/parity/ --compare-stderr
```

It compares exit codes, stdout (and stderr with `--compare-stderr`), shows the first differing
line per input, reports old vs new wall time (median of `--runs`, "inconclusive" when within the
noise; use `--runs 1` if the commands have side effects), and exits 1 on any mismatch, so it can gate CI.
Without the CLI, a shell loop over inputs can approximate it, but it must compare exit codes (and
stderr) as well as stdout.

## Library-level differential property test (Rust calling both)

```rust
// legacy = bindings to the original (bindgen / FFI), mylib = the port
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(10_000))]
    #[test]
    fn slugify_matches_legacy(s in "\\PC{0,64}") {
        prop_assert_eq!(mylib::slugify(&s), legacy::slugify(&s));
    }
}
```

From the original language instead, parametrize the existing suite over both implementations:

```python
# Python: run every existing test against both
@pytest.fixture(params=["python", "rust"])
def impl(request):
    return legacy_module if request.param == "python" else rust_module

@given(st.text())                      # hypothesis
def test_same(s):
    assert legacy_module.slugify(s) == rust_module.slugify(s)
```

```js
// JS: fast-check
fc.assert(fc.property(fc.string(), s => legacy.slugify(s) === native.slugify(s)));
```

## Differential fuzzing

```rust
// fuzz/fuzz_targets/parse_parity.rs   (cargo fuzz init; cargo fuzz add parse_parity)
#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let old = legacy::parse(data);   // via FFI
    let new = mylib::parse(data);
    assert_eq!(old, new, "divergence on {:?}", data);
});
```

cargo-fuzz needs nightly. Seed it with the parity corpus:
`cargo +nightly fuzz run parse_parity fuzz/corpus/parse_parity tests/parity/` (new inputs are written to
the first directory, so the committed corpus stays clean). Minimise a failure with
`cargo fuzz tmin parse_parity <artifact>`, and add every crash or divergence to the parity corpus.

## Normalise what is legitimately different

Decide explicitly, write it down, normalise in the comparison — never "eyeball" it:

- Timestamps, PIDs, temp paths, random seeds, hash-map ordering → mask or sort.
- Floats → compare with a tolerance (`approx`/`float-cmp`) only when the algorithm genuinely changed;
  for a straight port, expect bit-identical results.
- Error messages → decide whether text is part of the contract (it often is for CLIs and logs that
  someone parses).
- Trailing whitespace / CRLF → `cargo riir diff --ignore-trailing-whitespace` if not part of the contract.

## When a diff shows up

1. Minimise the input. 2. Decide who is "right" — but default to the original's behaviour.
3. If the original has a bug, keep it in the port (`// PARITY: matches legacy bug #123`) and file
   an issue to fix both later. 4. Add the input to the corpus.

## Performance parity

- `hyperfine --warmup 3 'old < input' 'new < input'` for programs; `criterion` or `divan` for
  functions. Release builds only.
- Record numbers in the PR. Don't claim "blazingly fast" without them; if the port is slower,
  profile (`cargo flamegraph`, `perf`) before shipping.

## PR evidence template

```
Parity: 2,314 inputs (tests/parity + 10k proptest cases), 0 diffs
Fuzz: parse_parity 15 min, 0 crashes, 0 divergences
Coverage of ported module: 94% lines (cargo llvm-cov)
Perf: hyperfine median 41 ms → 6 ms (6.8x) on tests/parity/large.json
unsafe added: 0 (boundary unchanged)
```
