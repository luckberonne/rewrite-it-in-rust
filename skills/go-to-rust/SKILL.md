---
name: go-to-rust
description: Migrate Go code to Rust - deciding whether it is worth it, strangler-fig service replacement over HTTP/gRPC (axum, tonic), cgo with a Rust static library, mapping Go concepts (goroutines, channels, select, context, interfaces, errors, defer, struct tags) to Rust, and the Go behaviours that change in a port (encoding/json HTML escaping and sorted map keys, byte strings, integer wrap-around, time layouts, unbuffered channels). Use when rewriting Go services, CLIs or libraries in Rust, or when cargo riir recommends the go-to-rust skill.
license: MIT
metadata:
  version: "0.11.0"
  repository: "https://github.com/luckberonne/rewrite-it-in-rust"
---

# Go → Rust

Go is already memory-safe (apart from data races) and fast. Good reasons to move: GC pauses or
memory footprint at scale, tail latency, data races in practice, embedding into other runtimes,
FFI-heavy code, or a team standardising on Rust. "Rust is faster" alone rarely pays for a rewrite —
run `should-i-rewrite-it-in-rust` first.

## Routes

| Route | When | How |
|---|---|---|
| **Strangler fig (default for services)** | HTTP/gRPC services | Proxy in front, move endpoint by endpoint to a Rust service; same `.proto`/OpenAPI |
| **Binary swap** | CLIs, batch jobs | Same flags/stdin/stdout/exit codes; verify with `cargo riir diff` |
| **cgo + Rust staticlib** | One CPU-heavy library inside a Go program | Rust `staticlib` + cbindgen header, called via cgo; batch calls (each crossing costs far more than a Go call) |
| **Library-first** | Go modules used by other teams | Port packages bottom-up (`cargo riir plan` orders `dir/*.go` units by imports) |

### HTTP parity

`cargo riir http -- <command of the server>`, in `old` and `new` of `riir.toml`, starts each server, sends it the same requests (files as the `.http` ones of the editors) and compares the answers.
Add `--json` when the bodies are JSON, and compare endpoint by endpoint: a file of requests for each.

### gRPC parity

```rust
// build.rs — generate from the same .proto the Go service uses. Cargo.toml: tonic, tonic-prost and prost,
// and tonic-prost-build under [build-dependencies]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    tonic_prost_build::compile_protos("proto/orders.proto")?;   // older tonic: tonic_build::compile_protos
    Ok(())
}
```

Run the Go service's integration tests against both implementations, then shift traffic gradually.

### cgo calling Rust

```go
/*
#cgo LDFLAGS: -L${SRCDIR}/rust/target/release -lmylib_ffi -lm -ldl -lpthread
#include "mylib.h"
*/
import "C"
```

Rules: Go memory passed to Rust must not be retained after the call (cgo pointer rules); Rust
allocations are freed by a Rust `*_free` function; no Rust panic may cross (see `rust-ffi-boundary`).

**Not the other way round on Alpine:** a Rust or C program that links Go code (`-buildmode=c-archive` or `c-shared`)
crashes with musl while the Go runtime starts, which expects the program's arguments the way glibc passes them. Keep
the Go part as a separate process, or ship on glibc. A Go program that links a Rust `staticlib` built for
`x86_64-unknown-linux-musl` works.

## Concept map

| Go | Rust |
|---|---|
| `struct` + methods | `struct` + `impl` |
| interface (implicit) | trait (explicit `impl Trait for T`); `dyn Trait` or generics |
| embedding | composition (+ `Deref` sparingly) |
| `error` + `if err != nil` | `Result<T, E>` + `?`; `fmt.Errorf("…: %w", err)` → `thiserror` `#[from]` / `anyhow::Context` |
| `panic`/`recover` | `panic!` for bugs only; no recover-as-control-flow |
| `defer` | `Drop` guards, `scopeguard` |
| zero values | `Default`; `Option<T>` when "unset" is meaningful |
| `nil` slices/maps/pointers | `Vec::new()`, `HashMap::new()`, `Option<Box<T>>` |
| goroutines | OS threads / `rayon` for CPU work; `tokio::spawn` for I/O concurrency |
| channels | `std::sync::mpsc`, `crossbeam-channel`, `tokio::sync::mpsc`/`oneshot`/`broadcast`/`watch` |
| unbuffered channel (rendezvous) | `std::sync::mpsc::sync_channel(0)` / `crossbeam_channel::bounded(0)` |
| `select` | `tokio::select!`, `crossbeam_channel::select!` |
| `context.Context` cancellation/deadline | `tokio_util::sync::CancellationToken`, `tokio::time::timeout` |
| `sync.Mutex`, `sync.WaitGroup`, `sync.Once` | `Mutex<T>`, `JoinSet`/scoped threads, `OnceLock` |
| `net/http` | `axum` / `hyper` server, `reqwest` client |
| `encoding/json` + struct tags | `serde` attributes (`rename`, `skip_serializing_if`, `default`) |
| `flag` / `cobra` / `urfave/cli` | `clap` |
| `log/slog`, `zap`, `zerolog` | `tracing` |
| `database/sql`, `sqlx`, `gorm` | `sqlx`, `sea-orm`, `diesel` |
| `go test`, table tests | `#[test]`, `rstest` cases, `insta` |
| `go generate` | `build.rs`, macros |

`cargo riir crates github.com/spf13/cobra google.golang.org/grpc` maps more modules.

## Behaviour traps (mark kept quirks with `// PARITY:`)

- **`encoding/json` escapes `<`, `>`, `&`** as `\u003c`, `\u003e`, `\u0026` by default and **sorts map
  keys**; serde_json does neither (use `BTreeMap` for sorted keys and a custom formatter for escaping).
  `omitempty` drops zero values (0, "", false, empty slices/maps) — `skip_serializing_if` per field.
  Unknown fields are ignored by default in both.
- **More `encoding/json` output:** a nil slice or map is `null` (an empty one is `[]` or `{}`), `[]byte` is a base64
  string, and `float64(42)` is `42` where serde_json writes `42.0`.
- **Decoding matches field names case-insensitively** in `encoding/json`; serde is exact (add
  `#[serde(alias = "…")]` for the spellings real inputs use).
- **`encoding/json/v2` has different defaults.** Check which package the code imports before copying behaviour.
- **Strings are byte sequences** that may hold invalid UTF-8; `range` over a string yields runes and
  U+FFFD for bad bytes. Use `Vec<u8>`/`bstr` where Go code didn't validate.
- **Integer overflow wraps silently** in Go; Rust panics in debug. `int` is 64-bit on 64-bit platforms.
- **Map iteration order is random** in Go — code that "works" may depend on luck; decide on an order.
- **`fmt` verbs** (`%v`, `%+v`, `%q`, `%x` on slices) have specific formats; reproduce explicitly.
- **`time.Format`** uses reference layouts (`2006-01-02T15:04:05Z07:00`); `time.Duration` prints as
  `1h2m3.5s`. Port formatting with tests.
- **Slices alias:** `append` may or may not reuse the backing array — the Go code may depend on
  aliasing (often a latent bug); Rust's borrow rules force an explicit choice.
- **Goroutine leaks and unbounded concurrency:** Rust won't hide them either; add bounds (`Semaphore`).
- **`http.Server` defaults** (timeouts, header limits, keep-alive) differ from hyper/axum — set them explicitly.
