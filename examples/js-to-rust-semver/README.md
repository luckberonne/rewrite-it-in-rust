# JavaScript → Rust: npm `semver`

The crate map used to say `semver (npm) → semver (crate)`. This example tests that claim
against the real thing: [npm/node-semver](https://github.com/npm/node-semver) (ISC), the package
every npm install runs through.

The crate is the Cargo flavour of semver, not npm's. So the question is how much a port that
follows the map gets wrong, and what it takes to get it right.

## Setup

`old/cli.js` runs node-semver behind a line protocol: each input line is `op<TAB>args`, each
output line says what happened. Four operations: `valid`, `cmp` (compare), `sat` (satisfies),
`range` (validRange). Every Rust port speaks the same protocol, so `cargo riir diff` can compare them.

`corpus/` has 1,716 cases taken from node-semver's own test fixtures (20 per file).
`gen_grammar.js` adds generated ones: ranges composed from operators, `x`-ranges, prereleases,
build metadata, Unicode whitespace and numbers around 2^53.

```sh
npm install --no-save semver@7.8.6
for d in naive faithful alt/nodejs-semver alt/node-semver; do (cd $d && cargo build --release); done
cargo riir diff --old 'node old/cli.js {}' --new './faithful/target/release/semver-faithful {}' --inputs corpus
node gen_grammar.js 40000 5 corpus_mild mild
node tally.js './faithful/target/release/semver-faithful {}' corpus_mild match
```

## Results

Cases where the port disagrees with npm on the fixtures (1,716). `valid`, `cmp` and `sat` are
yes/no questions; `range` compares the normalised text, so it also counts formatting.

| Port | valid | cmp | sat | range |
|---|---:|---:|---:|---:|
| [`naive/`](naive): the `semver` crate | 13/32 | 23/68 | 41/224 | 1072/1392 |
| [`alt/nodejs-semver`](alt/nodejs-semver): `nodejs-semver` 8.0.1 | 9/32 | 8/68 | 4/224 | 540/1392 |
| [`alt/node-semver`](alt/node-semver): `node-semver` 2.2.0 | panics | | | |
| [`faithful/`](faithful): hand port, no crate | 0/32 | 0/68 | 0/224 | 0/1392 |

On 40,000 generated cases the faithful port disagrees on none. The naive port disagrees on 10% of
the yes/no questions (`valid`, `cmp`, `sat`), and on 30% of all cases once `range` formatting counts.

What goes wrong with the crate, one case at a time (npm / crate):

| Input | npm | crate |
|---|---|---|
| `satisfies('1.2.3', '>=1.2.0 <1.3.0')` | `true` | `false` (the crate wants a comma between comparators) |
| `satisfies('1.2.3', '1 \|\| 5')` | `true` | `false` (no `\|\|`) |
| `satisfies('1.2.3', '1.0.0 - 2.0.0')` | `true` | `false` (no hyphen ranges) |
| `satisfies('1.2.3', '~> 1')` | `true` | `false` |
| `satisfies('v1.2.3', '^1.0.0')` | `true` | `false` (a `v` prefix is an error) |
| `compare('1.2.3+a', '1.2.3+b')` | `0` | `-1` (build metadata is ordered, and printed by `valid`) |

`1.x` and `1.*` do work in the crate.

Neither crate that claims npm compatibility matches on every input. `nodejs-semver` is close on
`sat` but prints build metadata and accepts forms npm rejects (`v 2.2.0`). `node-semver` 2.2.0
**panics** on `~x`, which npm reads as `*`:

```console
$ printf 'range\t~x\n' > one.tsv && alt/node-semver/target/release/alt-node-semver one.tsv
thread 'main' panicked at node-semver-2.2.0/src/range.rs:982:18:
internal error: entered unreachable code: This should not have parsed: ~x
```

(`^x` and `^*` return an error instead of `*`.)

## The port that matches

[`faithful/src/main.rs`](faithful/src/main.rs) does not use a semver crate. It copies node-semver's
design: a range is desugared by rewriting the string with the same regular expressions (`~`, `^`,
hyphen, `x`-ranges, stars), then each piece is a plain comparator. That is what defines npm's
behaviour, and the `semver` crate has no equivalent. Three details are where a port goes wrong:

- JavaScript `\s` and `String.trim()` include `U+FEFF` and not `U+0085`; Rust's `\s` is the other
  way round. `\d` is ASCII in JavaScript and Unicode in Rust. The port rewrites both.
- Numbers are doubles: anything above 2^53 − 1 is rejected, and long numeric prerelease ids compare
  with `f64` precision.
- `valid`, `cmp`, `sat` and `range` are ported. `inc`, `coerce`, `intersects`, `loose` and
  `includePrerelease` are not.

A control matters here. To check the tests can fail, a bug was injected: dropping the "same patch"
condition of the prerelease gate. The fixtures catch it in 2 of 1,716 cases, and a first, hostile
generator caught nothing in 6,000, because 85% of its ranges were invalid and 91% of its `sat`
answers were `false`. The `mild` generator (small numbers, mostly valid ranges) catches it in 12 of
16,062 `sat` cases. A zero from a corpus that never reaches the code proves nothing.

Not measured: speed. A pass covers these inputs, not every input.
