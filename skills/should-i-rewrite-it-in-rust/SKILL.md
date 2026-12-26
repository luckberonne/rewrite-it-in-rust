---
name: should-i-rewrite-it-in-rust
description: Honest go/no-go assessment for rewriting or porting a codebase to Rust, plus the business case to pitch it to a team or manager. Use when the user asks "should we rewrite this in Rust?", "is Rust worth it here?", wants pros and cons, risks, scope or effort for a Rust migration, or asks to "convince my boss". Produces a crab score, a scoped recommendation (full port, incremental, hot paths only, or don't) and evidence. It is allowed - expected - to say no.
license: MIT
metadata:
  version: "0.11.0"
  repository: "https://github.com/luckberonne/rewrite-it-in-rust"
---

# Should I rewrite it in Rust?

The Rust Evangelism Strike Force, with a conscience. Your job is to give an answer the user can
defend in a design review a year from now — including "no".

## 1. Gather facts (don't guess)

- `cargo riir scan <path>` (or `--json`) if available. Otherwise collect by hand:
  languages and line counts (`tokei`/`scc` if installed), test suites and how much they cover,
  manifests and third-party dependencies, build system, platforms, entry points, UI code.
- **Pain evidence** — search the issue tracker / git log for: `segfault`, `crash`, `use-after-free`,
  `double free`, `overflow`, `data race`, `deadlock`, `memory leak`, `OOM`, `CVE`, `latency`, `GC pause`.
  Count them. This is the strongest argument either way.
- **Licence of the original** — `scan` states it (`license` in `--json`), from LICENSE/COPYING
  files, package manifests or `SPDX-License-Identifier` headers. A port may count as a derivative
  work: the new code's licence has to be settled before anyone ports a line. This is not legal
  advice; say who should decide.
- **Performance evidence** — is there a profile? Which functions are hot? "Python is slow" is not
  a profile.
- **People** — who will maintain the Rust code? Does anyone on the team know Rust? Bus factor of
  the current code?

## 2. Score it

`cargo riir scan` prints a 0–100 crab score with every reason listed. By hand, start at 50 and:

| Signal | Effect |
|---|---|
| Share of C/C++/Objective-C/Zig/Pascal code (from 10 %) | + up to 30 (memory safety is the textbook case) |
| ≥ 10 % is already Rust | +5 (from 80 % on, the verdict is "already Rust") |
| Mostly Go, Java, Kotlin, Scala, C#, F#, Swift, Haskell or OCaml (already memory-safe, fast) | −10 |
| Mostly Python/JS/Ruby/PHP (dynamic) | −10 for a full port (but hot paths are a great fit) |
| ≥ 30 % shell scripts | +15 (typed CLI, real error handling) |
| Any COBOL | −5 |
| Tests ≥ 10 % of lines / some / none | +10 / +5 / −15 |
| Size < 2k / < 20k / < 200k / bigger lines | +10 / +5 / 0 / −10 |
| ≥ 80 % of runtime deps have Rust equivalents / < 50 % | +5 / −10 |
| GUI/frontend code | −10 |
| > 30 % of modules in dependency cycles | −5 |

Tiers: **80+ blazingly justified** · **60–79 approved, incrementally** · **40–59 hot paths only** ·
**< 40 please don't (yet)**.

The score is a conversation starter, not an oracle. Adjust with what the numbers cannot see.

### Green flags (push toward yes)

- Parses or decodes untrusted input (files, network, media, protocols) in C/C++.
- History of memory-safety or concurrency bugs; fuzzers keep finding crashes.
- Measured CPU-bound hot spots in Python/JS/Ruby (a native extension often removes them).
- Tail latency or memory footprint problems from a GC or runtime.
- Deployment pain that a single static binary solves.
- One core needed by many languages/platforms (mobile, WASM, server) — write it once in Rust.
- Embedded/firmware where memory safety and no runtime both matter.

### Red flags (push toward no or "not yet")

- No tests and no way to observe behaviour → write characterization tests first, decide later.
- The real problem is architecture, unclear requirements or missing ownership — a new language won't fix it.
- Mostly UI code (web frontends, desktop GUIs) → keep the UI, move logic.
- Hard deadline in weeks, or nobody will own Rust code after the migration.
- Critical dependencies with no Rust equivalent (`cargo riir crates <name>`) and no appetite to wrap them.
- Code is stable, well-tested, rarely changes and has no incidents ("if it ain't broke").

## 3. Recommend a scope

Pick exactly one and say why:

1. **Full incremental port** (end state: replacement) — strong case, decent tests.
2. **Rust core + bindings** — keep the host language, move the engine.
3. **Hot paths only** — profile, port the top 1–3 functions as an extension, stop and re-measure.
4. **Not now** — list the blockers and what would change the answer (tests, profiling, a Rust owner).

Estimate effort from evidence, never from vibes: port one representative leaf module, measure the
time including tests and review, extrapolate per line or per module, and add a buffer for the
boundary and build work.

## 4. Output format

```markdown
## Should we rewrite <project> in Rust?

**Verdict:** <tier> (crab score NN/100) — <one sentence>
**Recommended scope:** <one of the four>
**Licence:** <original's licence> — <what the port's will be, or who has to decide>

**Why**
- ✅ <evidence-backed pro>
- ⚠️ <evidence-backed con>

**First 3 targets:** <module> — <why>; …
**Risks and mitigations:** …
**What would change this verdict:** …
```

## 5. "Convince my boss" (business case)

When asked for a pitch, write one page for a non-Rust audience:

1. **Problem in their terms** — incidents, CVEs, crash rates, on-call pages, cloud cost, latency SLOs
   from *this* project. Numbers first.
2. **Why Rust specifically** — memory safety without a GC; performance comparable to C/C++;
   strong tooling (cargo, clippy, rustdoc); interop with existing code so nothing is thrown away.
3. **Industry evidence** (cite as such, don't inflate):
   - Microsoft (2019) and the Chromium project have both reported that roughly 70 % of their serious
     security bugs are memory-safety issues.
   - Google reported (2024) that memory-safety vulnerabilities in Android fell from 76 % of the total
     in 2019 to 24 % in 2024 as new code shifted to memory-safe languages, Rust included — without
     rewriting old code.
   - Google engineering leadership has reported Rust teams being about as productive as Go teams
     and more than twice as productive as C++ teams.
   - US CISA, NSA and partner agencies urge vendors to publish memory-safety roadmaps.
4. **Plan that limits risk** — incremental, leaf-first, parity-tested, each step shippable and
   reversible; first milestone small and measurable (one module in production in N weeks).
5. **Cost and exit criteria** — people, training, CI time; what result after milestone 1 means
   "continue", "hot paths only" or "stop".

Never overclaim: if the honest verdict is "hot paths only", the pitch is for hot paths only.
