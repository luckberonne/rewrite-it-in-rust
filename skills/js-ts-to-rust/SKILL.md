---
name: js-ts-to-rust
description: Migrate JavaScript or TypeScript code to Rust - native Node.js addons with napi-rs (also loaded by Bun and Deno), WebAssembly with wasm-bindgen for browsers and edge runtimes, or full rewrites of Node CLIs and Express/Fastify/Nest services in Rust (axum), with npm-to-crate mapping and the JS behaviours that change in a port (f64 numbers, UTF-16 strings, default sort, object key order, Date months). Use when speeding up a Node/TS project with Rust, replacing an npm package with a native module, compiling Rust to WASM, or when cargo riir recommends the js-ts-to-rust skill.
license: MIT
metadata:
  version: "0.11.0"
  repository: "https://github.com/luckberonne/rewrite-it-in-rust"
---

# JavaScript / TypeScript → Rust

Three routes; pick per module:

| Route | Use when | Tooling |
|---|---|---|
| **Native addon** | Node/Bun/Deno server or CLI, CPU-bound hot path | `napi-rs` (Node-API), prebuilt binaries per platform |
| **WebAssembly** | Browser, edge workers, or one portable artifact | `wasm-bindgen` (+ `wasm-pack` or `wasm-bindgen-cli`) |
| **Full rewrite** | Small CLI or service where Node's memory/startup/latency is the problem | `clap`, `axum`, `tokio`, `serde` |

The JS tooling ecosystem itself shows the pattern: SWC, Rspack, Rolldown, Biome, Oxc, Turbopack and
Lightning CSS are Rust cores exposed to JS.

`cargo riir scan` follows `paths` and `baseUrl` of `tsconfig.json`, and `exports` and `imports` of the
packages of a monorepo. It does not read the aliases of a bundler (`vite.config.ts`, webpack), and only
guesses the usual `@/` and `~/`. An alias it does not know, `import(variable)` and the names Nuxt brings
into scope leave a module "not certain".

## Route A — napi-rs addon

```bash
npx -p @napi-rs/cli napi new fastslug --no-interactive   # Cargo.toml, package.json, CI for prebuilt binaries
cd fastslug && npm install
npm run build               # napi build --platform --release → index.js + index.d.ts + .node
```

```rust
use napi::bindgen_prelude::*;
use napi_derive::napi;

/// Exposed as slugify(text: string, sep?: string): string — types are generated into index.d.ts
#[napi]
pub fn slugify(text: String, sep: Option<String>) -> Result<String> {
    let sep = sep.unwrap_or_else(|| "-".into());
    if sep.is_empty() {
        return Err(Error::new(Status::InvalidArg, "sep must not be empty"));
    }
    Ok(text.to_lowercase().split_whitespace().collect::<Vec<_>>().join(&sep))
}

/// Buffer/Uint8Array avoid per-element conversion: prefer them for bulk data.
#[napi]
pub fn checksum(data: Buffer) -> u32 {
    data.iter().fold(0u32, |acc, b| acc.wrapping_mul(31).wrapping_add(*b as u32))
}
```

- CPU-heavy work must not block the event loop: implement napi's `Task` trait and return an
  `AsyncTask` (runs on the libuv pool), or use `#[napi] async fn` (add `async` to the features of `napi` in
  `Cargo.toml`: the scaffold leaves it out, and the build fails without it).
- Callbacks from other threads into JS: `ThreadsafeFunction`.
- Classes: `#[napi]` on a struct + `#[napi] impl` with `#[napi(constructor)]`.
- Compare the addon with the original function by function: `cargo riir driver javascript > drivers/riir_call.mjs` prints
  the program that calls both, for `old` and `new` in `riir.toml`. Give the new side `--without <original>`: it stops if
  the port imports it. Commit an empty crate with `napi` before the pin, or the gate's audit fails on that dependency.
- Ship prebuilt binaries as per-platform optional dependencies (the scaffold's CI does this), so users
  never need a Rust toolchain.
- Keep the JS facade: `module.exports = require('./native')` behind the same API, with a JS fallback
  during the transition. Run the existing Jest/Vitest/Mocha suite against both.

## Route B — WebAssembly

```rust
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn slugify(text: &str) -> String { text.to_lowercase().replace(' ', "-") }
```

```bash
wasm-pack build --target web      # or --target bundler / nodejs
```

- Crossing JS ↔ WASM copies strings (UTF-16 ↔ UTF-8); batch work per call.
- `serde-wasm-bindgen` for structured data; `js-sys`/`web-sys` for JS and DOM APIs.
- No threads or filesystem by default in browsers; keep the core free of I/O.
- Measure: for small functions, a JIT-ed JS function can be as fast as WASM plus marshalling.

## Route C — full rewrite

| npm | Rust |
|---|---|
| `express` / `fastify` / `koa` / Nest | `axum` + `tower-http` (cors, compression, tracing, static files) |
| `commander` / `yargs` | `clap` |
| `axios` / `node-fetch` / `got` | `reqwest` |
| `zod` / `joi` / `yup` | `serde` + `garde`/`validator` |
| `prisma` / `typeorm` / `knex` / `sequelize` | `sqlx`, `sea-orm`, `diesel` |
| `ws` / `socket.io` | `tokio-tungstenite`, axum WebSockets, `socketioxide` |
| `dotenv` | `dotenvy` |
| `winston` / `pino` | `tracing` + `tracing-subscriber` |
| `lodash` | std iterators + `itertools` |
| `moment` / `dayjs` / `date-fns` | `jiff` (or `time`) |
| `jest` / `vitest` | `#[test]`, `insta`, `proptest` |
| `chalk` / `ora` / `inquirer` | `owo-colors`/`anstyle`, `indicatif`, `inquire`/`dialoguer` |

For a server: `cargo riir http -- <command of the server>`, in `old` and `new` of `riir.toml`, starts each server, sends it the same requests (files as the `.http` ones of the editors) and compares the answers. Add `--json` for JSON bodies.

`cargo riir crates <package>` covers many more; `@types/*` packages need no equivalent.

TypeScript maps well: interfaces/type aliases → structs/enums; discriminated unions → `enum` with
`#[serde(tag = "type")]`; `T | undefined` → `Option<T>`; `Promise<T>` → `async fn` / `Future`;
generics → generics; `any` → a real type (or `serde_json::Value` at the edges).

## Behaviour traps (mark kept quirks with `// PARITY:`)

- **Numbers are f64:** integers above 2^53 lose precision; `0.1 + 0.2` semantics; `-0`; `NaN !== NaN`.
  Bitwise operators coerce to **i32** (`x | 0`, `>>>` to u32). Choose Rust types per variable deliberately.
- **Strings are UTF-16:** `length`, `charCodeAt`, `slice` and regex positions count UTF-16 code units;
  emoji are 2 units. Rust indexes UTF-8 bytes. Port index arithmetic carefully (`encode_utf16`).
- **`Array.prototype.sort()`** without a comparator sorts as **strings** (`[10, 9, 1] → [1, 10, 9]`).
- **Object key order:** integer-like keys come first in ascending order, then string keys in insertion
  order — affects `JSON.stringify`, `Object.keys`, `for…in`.
- **`Date`:** months are 0-based; parsing is engine-lenient; local time zone by default.
- **`parseInt("12px") === 12`**, `Number("") === 0`, `==` coercions, `undefined` vs `null` vs missing.
- **Whole numbers kept as `f64`:** `JSON.stringify(42)` is `42`, but serde_json writes an `f64` as `42.0`, which a client
  that expects an integer rejects. Use an integer type, or `#[serde(serialize_with = "…")]` with a function that calls
  `serialize_i64` when `x.fract() == 0.0` and `x.abs()` is below 2^53.
- **`toFixed`, `toString()` and `JSON.stringify` number formatting** differ from Rust's `format!`:
  `(2.5).toFixed(0)` is `"3"`, `format!("{:.0}", 2.5)` is `"2"`. The `ryu-js` crate formats as JS does.
- **`Either<i32, f64>` in napi-rs** takes the `i32` branch for every number: `2.21` arrives as `2` and `4294967297` as
  `1`. A plain `i32` parameter cuts them the same way. Take an `f64` and decide in Rust.
- **Regex:** JS `\w`, `\d`, `\b` are ASCII even with the `u`/`v` flags (`\s` is Unicode-aware); Rust
  `regex` is Unicode by default — use `(?-u:\d)`, `(?-u:\w)`, `(?-u:\b)` to match JS.
- **Truthiness:** `0`, `""`, `NaN`, `null`, `undefined` are falsy.
- **`a || b` is not `unwrap_or`:** it also replaces `""`, `0`, `NaN` and `false`, while `Some("")` stays. Port it as
  `a.filter(|s| !s.is_empty()).unwrap_or(b)`. `a ?? b` is the one that matches `unwrap_or`.
- **Event loop ordering** (microtasks vs timers) may be part of observable behaviour in servers.
