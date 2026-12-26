---
name: java-kotlin-to-rust
description: Migrate Java or Kotlin code to Rust - native libraries called through JNI (jni crate), the Foreign Function & Memory API (Panama, jextract) on Java 22+, UniFFI for Kotlin/Android and Swift, cargo-ndk for Android builds, strangler-fig replacement of Spring/Ktor services with axum, mapping JVM concepts (classes, interfaces, generics, exceptions, null, streams, coroutines, Lombok, Jackson, JPA) to Rust, and JVM behaviours that change in a port (UTF-16 strings, Math.round, integer wrap-around, BigDecimal, hashCode/equals). Use when moving JVM or Android code to Rust or when cargo riir recommends the java-kotlin-to-rust skill.
license: MIT
metadata:
  version: "0.11.0"
  repository: "https://github.com/luckberonne/rewrite-it-in-rust"
---

# Java / Kotlin → Rust

The JVM is fast and memory-safe; reasons to move are usually startup time and memory (CLIs,
serverless, sidecars), GC tail latency, sharing one core library across Android/iOS/desktop/server,
or replacing existing JNI C/C++ code with a safe equivalent.

## Routes

| Route | When | Tooling |
|---|---|---|
| **Shared core for mobile** | Logic shared by Android (Kotlin) and iOS (Swift) | `uniffi` generates Kotlin + Swift bindings; `cargo-ndk` builds `.so` per ABI |
| **Panama FFM (Java 22+)** | Server/desktop Java calling a Rust library | Rust `cdylib` + cbindgen header → `jextract` generates Java bindings; no JNI glue |
| **JNI** | Older Java, Android without UniFFI, existing JNI code | `jni` crate, `extern "system"` functions named `Java_<pkg>_<Class>_<method>` |
| **Strangler fig** | Spring Boot / Ktor / Micronaut services | Route by route to an `axum` service sharing the OpenAPI/proto contract |
| **Binary swap** | CLIs | Same contract, verify with `cargo riir diff`; startup time usually drops dramatically |

### UniFFI (Kotlin + Swift from one crate)

```rust
// src/lib.rs
uniffi::setup_scaffolding!();

#[derive(uniffi::Record)]
pub struct Quote { pub symbol: String, pub price_cents: i64 }

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum QuoteError { #[error("bad symbol: {0}")] BadSymbol(String) }

#[uniffi::export]
pub fn parse_quote(line: &str) -> Result<Quote, QuoteError> { /* port */ todo!() }
```

```bash
cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 -o app/src/main/jniLibs build --release
cargo build --release     # a build for this machine, only to read the interface from
cargo run --bin uniffi-bindgen generate target/release/libquotes.so --language kotlin --out-dir out/
```

(`crate-type = ["cdylib", "staticlib"]`; the `uniffi-bindgen` binary is a tiny bin target in your
crate as shown in the UniFFI docs; it needs `uniffi = { version = "…", features = ["cli"] }`.) The Kotlin code calls the library through JNA: add
`net.java.dev.jna:jna` to the app. Kotlin gets a `QuoteException` sealed class; Swift gets `throws`.

### JNI (shape of an export, `jni` 0.22)

```rust
use jni::errors::ThrowRuntimeExAndDefault;
use jni::objects::{JClass, JString};
use jni::sys::jlong;
use jni::EnvUnowned;

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_example_Native_wordCount<'local>(
    mut env: EnvUnowned<'local>, _class: JClass<'local>, text: JString<'local>,
) -> jlong {
    env.with_env(|env| -> jni::errors::Result<jlong> {
        let text = text.try_to_string(env)?;
        Ok(text.split_whitespace().count() as jlong)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}
```

`with_env` catches errors and panics, and `ThrowRuntimeExAndDefault` throws them as a Java `RuntimeException`: no
panic unwinds into the JVM. Code written for `jni` 0.21 (`mut env: JNIEnv`, `env.get_string`) does not compile with
0.22; keep it on 0.21 until you migrate it, and catch panics there yourself. Cache class/method IDs; minimise crossings.

## Concept map

| Java / Kotlin | Rust |
|---|---|
| class with fields + methods | `struct` + `impl` |
| interface / abstract class | trait (with default methods) |
| inheritance | composition + traits; `enum` for closed hierarchies |
| Kotlin `sealed class` / Java sealed interfaces + records | `enum` with data |
| `data class` / record / Lombok `@Data` | `#[derive(Debug, Clone, PartialEq, Eq, Hash)]` struct |
| generics (erased) | generics (monomorphised) + trait bounds |
| checked / unchecked exceptions | `Result<T, E>` / `panic!` for bugs |
| `null`, `Optional`, Kotlin `T?` | `Option<T>` |
| streams / Kotlin collection ops | iterators (`map`, `filter`, `collect`, `group_by` via `itertools`) |
| `synchronized`, `ReentrantLock` | `Mutex<T>` (lock owns the data) |
| `ExecutorService`, `CompletableFuture` | `rayon`, threads, `tokio` tasks |
| Kotlin coroutines / Flow | `async`/`await` on `tokio`, `Stream` (`futures`, `tokio-stream`) |
| extension functions | extension traits |
| Spring Boot / Ktor | `axum` + `tower` (+ `tower-http`) |
| Spring DI | plain constructors + an `AppState` struct in the router |
| Jackson / Gson / kotlinx.serialization | `serde` |
| JPA / Hibernate / Exposed | `sea-orm`, `diesel`, `sqlx` |
| JUnit / Kotest / Mockito | `#[test]`, `rstest`, `mockall` |
| SLF4J / Logback | `tracing` |
| `BigDecimal` | `rust_decimal` / `bigdecimal` |
| `java.time` | `jiff` (or `time`) |

`cargo riir crates com.fasterxml.jackson.core:jackson-databind org.springframework.boot:spring-boot-starter-web`.

## Behaviour traps (mark kept quirks with `// PARITY:`)

- **Strings are UTF-16:** `length()`, `charAt`, `substring` indices count UTF-16 units; `char` is 16-bit.
- **`Math.round` rounds half up:** `Math.round(-2.5) == -2`, `Math.round(2.5) == 3`; Rust `f64::round`
  gives `-3.0`. Port as `let f = x.floor(); (if x - f >= 0.5 { f + 1.0 } else { f }) as i64` with a
  `// PARITY:` note (`(x + 0.5).floor()` is wrong for some inputs).
- **Integer overflow wraps** (`Integer.MAX_VALUE + 1 == Integer.MIN_VALUE`); Rust debug builds panic.
  `>>>` is an unsigned shift → cast to `u32`/`u64` first.
- **`Double.toString`/`String.format`** output differs from Rust's `format!` (`1.0E10`, locale-specific
  decimal separators).
- **`hashCode`/`equals`** contracts and `HashMap` iteration order: derive `Hash`/`Eq` consistently;
  use `IndexMap`/`BTreeMap` if output order is observable. `LinkedHashMap` → `IndexMap`.
- **`BigDecimal` scale** (`2.0` vs `2.00` are not `equals`) — `rust_decimal` keeps scale too; test it.
- **Kotlin `==` is structural** (calls `equals`), `===` is identity — identity has no direct Rust
  equivalent; introduce IDs if code relies on it.
- **Exceptions as control flow** (e.g. `NumberFormatException` to detect non-numbers) → explicit `parse` results.
- **Default charset and locale** (`String.toUpperCase()` with Turkish locale, `getBytes()` with the
  platform charset before Java 18, UTF-8 since): make them explicit before porting.
