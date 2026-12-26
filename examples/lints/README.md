# Lints for a port

Clippy settings that look for the mistakes a port makes, not for style: a cast that cuts a number, an order that
changes from one run to the next, a panic where the original gave an error, an error that nobody sees, a port that starts the original.

1. Copy [`clippy.toml`](clippy.toml) next to the `Cargo.toml` of the port.
2. Add the tables of [`Cargo.lints.toml`](Cargo.lints.toml) to that `Cargo.toml`.
3. Commit both **before the first `unit pin`**: from then on `cargo riir gate` fails when they change, so nobody can turn a lint off to pass.

The gate asks for a clean `cargo clippy` and refuses a new `#[allow]` or `#[expect]`, so each of these stops a unit until
the code changes. There is another way to write each: `try_from` for a cast, `div_euclid` or `checked_div` for `/`, a `BTreeMap` or a
sorted `Vec` for a `HashMap`, `get(a..b)` for a slice. Where the original does start another program, a person writes that
function, with its `#[expect(clippy::disallowed_methods, reason = "...")]`, before the pin. Take out first the lints that do not fit your project.

They find places to look at. That the port does the same as the original, only the cases say.
