# The RIIR Tribunal

Since 2016, [ansuz/RIIR](https://github.com/ansuz/RIIR) has collected reports from victims of the
"RIIR agenda": about 190 issues, most titled *Rewrite X in Rust*. It is a joke repo, and so is this section. We took the
defendants to court: a shallow clone of each default branch, one `cargo riir scan`, no appeals.
The numbers are those of the day of the trial: later versions count some folders differently.

| Defendant | Charges filed | Commit | Code | Verdict |
|---|---|---|---|---|
| GNU coreutils | [#156](https://github.com/ansuz/RIIR/issues/156) | `e7ac33c` | 74k lines · C 98% | 🦀🦀🦀 BLAZINGLY JUSTIFIED (89) |
| xz | [#123](https://github.com/ansuz/RIIR/issues/123) | `59fe283` | 31k · C 97% | 🦀🦀🦀 BLAZINGLY JUSTIFIED (89) |
| atop | [#155](https://github.com/ansuz/RIIR/issues/155) | `2d4efb8` | 39k · C 99%, no test suite found | 🦀🦀 STRIKE FORCE APPROVED (65) |
| Linux | [#51](https://github.com/ansuz/RIIR/issues/51) | `204d9a620` | 28.3M · C 99%, 116k lines of Rust | 🦀🦀 STRIKE FORCE APPROVED (65) |
| CPython | [#178](https://github.com/ansuz/RIIR/issues/178) | `35585a0` | 1.06M · C 70%, Python 29% | 🦀🦀 STRIKE FORCE APPROVED (61) |
| Git | [#174](https://github.com/ansuz/RIIR/issues/174) | `dec13ab` | 375k · C 81% | 🦀 HOT PATHS ONLY (59) |
| Neovim | [#173](https://github.com/ansuz/RIIR/issues/173) | `d30edbe` | 367k · C 76%, Lua 23% | 🦀 HOT PATHS ONLY (58) |
| Bitcoin Core | [#23](https://github.com/ansuz/RIIR/issues/23) | `8261ea5` | 221k · C++ 80%, C 16% | 🦀 HOT PATHS ONLY (54) |
| Blender | [#29](https://github.com/ansuz/RIIR/issues/29) | `c424b0da` | 3.26M · C++ 85%, Python 11% | 🦀 HOT PATHS ONLY (52) |
| pytest | [#176](https://github.com/ansuz/RIIR/issues/176) | `35ace93` | 33k · Python 100% | 🦀 HOT PATHS ONLY (50) |
| Homebrew | [#157](https://github.com/ansuz/RIIR/issues/157) | `56fb96c` | 137k · Ruby 96% | 🦀 HOT PATHS ONLY (40) |
| Kubernetes | [#168](https://github.com/ansuz/RIIR/issues/168) | `be76cbd3` | 680k · Go 97% | 🛑 PLEASE DON'T (yet) (30) |
| TypeScript | [#150](https://github.com/ansuz/RIIR/issues/150) | `fa381208a` | 282k · Go 83%, TypeScript 16% | 🛑 PLEASE DON'T (yet) (30) |
| Bun | [#187](https://github.com/ansuz/RIIR/issues/187) | `eb769f9e4` | 2.61M · mostly Rust | ✅ ALREADY RUST |
| mold | [#192](https://github.com/ansuz/RIIR/issues/192) | `9b7bdb2` | 72k · mostly Rust | ✅ ALREADY RUST |
| pnpm | [#191](https://github.com/ansuz/RIIR/issues/191) | `d9e57c5` | 853k · mostly Rust | ✅ ALREADY RUST |
| Codex CLI | [#166](https://github.com/ansuz/RIIR/issues/166) | `7012841` | 1.29M · mostly Rust | ✅ ALREADY RUST |
| librsvg | [#146](https://github.com/ansuz/RIIR/issues/146) | `96cfcc3` | 40k · mostly Rust | ✅ ALREADY RUST |
| fish | [#94](https://github.com/ansuz/RIIR/issues/94) | `c2fefc1` | 86k · mostly Rust | ✅ ALREADY RUST |
| ansuz/RIIR itself | [#165](https://github.com/ansuz/RIIR/issues/165) | `202710a` | a README and a PNG | 🤷 NOTHING TO OXIDIZE |

Findings of the court:

- Being written in C is not a crime, but it is a motive. coreutils and xz share the
  strongest case (89), and [uutils](https://github.com/uutils/coreutils) is already rewriting coreutils.
- Git didn't wait for the verdict: there is Rust in its tree, and
  [gitoxide](https://github.com/GitoxideLabs/gitoxide) reimplements it separately.
- A 39k-line C program with no test suite should start by writing tests, not Rust.
- xz is small, tested C. Its 2024 backdoor hid in build scripts and test files, though,
  and no rewrite would have caught that.
- Linux has 28 million lines of C and already 116k of Rust: the Strike Force is inside the building.
- A well-tested Go monolith with 112 declared runtime dependencies is not improved by a rewrite. Case dismissed.
- TypeScript was rewritten after all: in Go. The court has no jurisdiction over Go.
- Six defendants had already confessed, Bun, fish and pnpm among them. ansuz/RIIR itself could not be tried: there is nothing to oxidize.

Scanned on 2026-12-22 with cargo-riir 0.6.1: it leaves out
amalgamations and bundled scripts. Verdicts are a heuristic over languages, tests, size, dependencies and the
import graph: a conversation starter, not legal advice. Reproduce any of them:

```bash
git clone --depth 1 https://github.com/git/git && cargo riir scan git
```

Know another defendant? Send a PR with its verdict.
