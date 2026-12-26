# Lints for a port

Clippy settings that look for the mistakes a port makes, not for style: a cast that cuts a number, an order that
changes from one run to the next, a panic where the original gave an error, an error that nobody sees.

1. Copy [`clippy.toml`](clippy.toml) next to the `Cargo.toml` of the port.
2. Add the tables of [`Cargo.lints.toml`](Cargo.lints.toml) to that `Cargo.toml`.
3. Commit both **before the first `unit pin`**: from then on `cargo riir gate` fails when they change, so nobody can turn a lint off to pass.

The gate asks for a clean `cargo clippy` and refuses a new `#[allow]` or `#[expect]`, so each of these stops a unit until
the code changes. For almost all there is another way to write it: `try_from` between integers, `div_euclid` or `checked_div` for `/`,
a `BTreeMap` or a sorted `Vec` for a `HashMap`, `get(a..b)` for a slice. From a float to an integer there is only `as`: if the original does
that, a person writes one function for it, with its `#[expect(clippy::cast_possible_truncation, reason = "...")]`, before the pin.
Take out first the lints that do not fit your project. That the port does not start the original is not here: the `audit` check of the gate looks for it.

They find places to look at. That the port does the same as the original, only the cases say.
