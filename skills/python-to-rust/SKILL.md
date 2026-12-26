---
name: python-to-rust
description: Migrate Python code to Rust - accelerate hot paths with PyO3 and maturin native extensions (keeping the Python API), or port whole CLIs and services, with Python-to-Rust type and library mapping, releasing the GIL, packaging wheels, and the Python behaviours that change in a port (big ints, floor division, round half-to-even, float repr, str indexing, dict order). Use when speeding up Python with Rust, writing a Rust extension module, replacing a Python package with Rust, or when cargo riir recommends the python-to-rust skill.
license: MIT
metadata:
  version: "0.11.0"
  repository: "https://github.com/luckberonne/rewrite-it-in-rust"
---

# Python → Rust

Default: **keep Python, move the hot path.** Profile first (`py-spy record`, `cProfile`, `scalene`);
port only functions where time is spent, behind the same Python API. Whole-program ports make
sense for CLIs, workers and services that are slow, memory-hungry or hard to deploy.

## Route A — native extension with PyO3 + maturin

```bash
pipx install maturin            # or: uv tool install maturin
maturin new -b pyo3 fastslug && cd fastslug
maturin develop -r              # build + install into the active virtualenv
pytest                          # existing tests now hit the Rust code
```

Keep the dependency versions and features that `maturin new` generates (PyO3 changes between minor
versions; check its migration guide when upgrading). `Cargo.toml` needs `crate-type = ["cdylib"]`;
`pyproject.toml` uses `build-backend = "maturin"`.

```rust
// src/lib.rs — declarative module syntax
#[pyo3::pymodule]
mod fastslug {
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;

    /// Same name, same signature, same results as the Python version.
    #[pyfunction]
    #[pyo3(signature = (text, sep = "-"))]
    fn slugify(text: &str, sep: &str) -> PyResult<String> {
        if sep.is_empty() {
            return Err(PyValueError::new_err("sep must not be empty"));
        }
        Ok(core_slugify(text, sep))
    }

    /// CPU-heavy work: release the GIL so other Python threads keep running.
    #[pyfunction]
    fn count_words(py: Python<'_>, text: String) -> usize {
        py.detach(|| text.split_whitespace().count())
    }

    fn core_slugify(text: &str, sep: &str) -> String { /* port */ text.replace(' ', sep) }
}
```

Integration patterns:

- **Drop-in swap:** the package keeps a Python facade; `from ._native import slugify` with a pure-Python
  fallback during the transition (`try/except ImportError`).
- **Parity:** parametrize the existing pytest suite over both implementations and add `hypothesis`
  differential tests (see `rust-parity-testing`).
- **Boundary cost:** converting Python objects is the expensive part. Pass `bytes`/`str`/numpy arrays
  (`numpy` crate) and do whole-batch work per call; don't call Rust per element in a Python loop.
- **Classes:** `#[pyclass]` structs with `#[pymethods]`; keep them thin wrappers around a core Rust type.
- **Async:** expose sync functions and release the GIL; bridge to asyncio only if needed
  (`pyo3-async-runtimes`).
- **Errors:** map each Rust error to the Python exception type callers already catch.
- **Packaging:** `maturin build --release`; CI with `PyO3/maturin-action` (or `cibuildwheel`) for Linux
  (manylinux/musllinux), macOS and Windows wheels. The `abi3` feature gives one wheel per platform
  across Python versions. Publish an sdist too.
- **Type stubs:** an extension has no types that mypy or an editor can read, so a package that had annotations loses them.
  Add the `experimental-inspect` feature to `pyo3` and build with `maturin build --release --generate-stubs`: the wheel
  gets a `.pyi` and `py.typed`. To commit them, `maturin generate-stubs -o stubs`, run with the oldest Python you
  support. PyO3 still calls this feature experimental: read the result, or write the `.pyi` by hand.
- **Free-threaded Python (3.14t+):** PyO3 0.28+ assumes modules are thread-safe: audit shared state and
  `unsafe`, or opt out with `#[pymodule(gil_used = true)]`. `abi3` is ignored on those builds, so they
  need their own wheel (or `abi3t` for 3.15+).

Compare the module with the original function by function: `cargo riir driver python > drivers/riir_call.py` prints the program
that calls both, for `old` and `new` in `riir.toml`. Give the new side `--without <original>`: it stops if the port imports it. Commit an empty crate with `pyo3` before the pin,
or the gate's audit fails on that dependency.

## Route B — whole-program port

| Python | Rust |
|---|---|
| `argparse` / `click` / `typer` | `clap` (derive) |
| `requests` / `httpx` | `reqwest` / `ureq` |
| Flask / FastAPI / Django views | `axum` (+ `tower-http`), `serde` for bodies |
| `pydantic` models | `serde` structs + `validator`/`garde` |
| SQLAlchemy / Django ORM | `sqlx`, `sea-orm`, `diesel` |
| `asyncio` | `tokio` |
| `multiprocessing` / `concurrent.futures` | `rayon`, threads, `tokio` tasks |
| `logging` | `tracing` |
| `pandas` / `polars` | `polars` (Rust-native), `arrow` |
| `numpy` | `ndarray`, `nalgebra`, `faer` |
| `json` / `yaml` / `toml` / `csv` | `serde_json` / `serde_yaml_ng` / `toml` / `csv` |
| `re` | `regex` (`fancy-regex` for lookaround/backrefs) |
| `datetime` / `zoneinfo` | `jiff` (or `time`, without named zones) |
| `pathlib` / `os` / `shutil` | `std::path`, `std::fs`, `walkdir`, `fs_extra` |
| `subprocess` | `std::process::Command` |
| `pytest` | `#[test]`, `rstest`, `insta`, `proptest` |
| dataclasses / NamedTuple | `struct` + `#[derive(Debug, Clone, PartialEq)]` |
| `Enum` | `enum` |
| duck typing / protocols | traits |
| exceptions | `Result<T, E>` with an error enum (`thiserror`) |
| `None` | `Option<T>` |
| generators / itertools | `Iterator` adapters, `itertools` |

For a server: `cargo riir http -- <command of the server>`, in `old` and `new` of `riir.toml`, starts each server, sends it the same requests (files as the `.http` ones of the editors) and compares the answers. Add `--json` for JSON bodies.

`cargo riir crates <package>` covers 300+ PyPI names.

## Behaviour traps (mark kept quirks with `// PARITY:`)

- **Big integers:** Python ints never overflow. Pick a width and prove it's enough, use `checked_*`,
  or `num-bigint`. PyO3 raises `OverflowError` when a Python int doesn't fit the Rust type.
- **Division:** `//` and `%` floor (result sign follows the divisor); Rust `/` and `%` truncate.
  `rem_euclid`/`div_euclid` match only for positive divisors — handle negative divisors explicitly.
- **`round()`** is half-to-even (`round(2.5) == 2`): use `f64::round_ties_even`, not `round`.
  `round(x, 2)` on floats has binary-representation surprises; port the exact algorithm or use `rust_decimal`.
- **Float printing:** `str(1.0) == "1.0"` but Rust `format!("{}", 1.0) == "1"`; `str(1e16) == "1e+16"`
  but Rust prints `10000000000000000`. Write a formatter that reproduces Python's `repr` if output matters.
- **Strings:** `len(s)` and `s[i]` count code points; Rust `len()` is bytes and `&s[i..]` panics off a
  char boundary. Use `chars()`, `char_indices()`.
- **`str.split()`** (no argument) and `strip()` use Python's whitespace definition (includes `\x1c`–`\x1f`);
  Rust `split_whitespace` uses Unicode `White_Space`. `str.split(",")` keeps empty strings — so does Rust's `split`.
- **`dict` keeps insertion order** → `IndexMap`, not `HashMap`. `set` order is arbitrary but may be
  relied upon accidentally in output.
- **`sorted` is stable** and compares mixed types differently; key functions → `sort_by_key`/`sort_by`.
- **Truthiness:** `if x:` is false for `0`, `""`, `[]`, `None` — make each case explicit.
- **Default mutable arguments,** late-binding closures and monkeypatching: find them before porting.
- **`json.dumps`** defaults: `ensure_ascii=True`, `", "`/`": "` separators, `NaN` allowed. serde_json
  differs on all three — reproduce them if output is compared byte-for-byte.
- **Unicode case mapping/normalisation:** `str.lower()`, `casefold()`, `unicodedata.normalize` →
  `to_lowercase`, `caseless`, `unicode-normalization`; verify with non-ASCII test data.
