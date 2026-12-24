//! `[gate] features`: what is built, linted and tested besides the default features, and what the
//! report says of the ones that are not.
//!
//! Code behind a feature that nothing turns on is never compiled, so clippy is clean and the tests
//! pass whatever is in it.

use super::context::Context;
use super::project::cargo;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// The `cargo` arguments that turn the features on.
pub(super) fn flags(features: &[String]) -> Vec<String> {
    if features.is_empty() {
        return Vec::new();
    }
    vec!["--features".to_string(), features.join(",")]
}

/// What clippy and the tests run over: the default build, and then the features. Both, because
/// code for `not(feature = "…")` leaves the build when the feature comes in.
pub(super) fn builds(features: &[String]) -> Vec<Vec<String>> {
    let mut builds = vec![Vec::new()];
    if !features.is_empty() {
        builds.push(flags(features));
    }
    builds
}

/// Said after a clean clippy.
pub(super) fn linted(features: &[String]) -> String {
    if features.is_empty() {
        return String::new();
    }
    format!(
        ", with the default features and with `{}`",
        features.join(",")
    )
}

/// The features of the project's packages that no build of the gate turns on, as a note to put
/// after what a check says. Empty when there is none.
pub(super) fn left_out(ctx: &Context) -> String {
    let args = [
        "metadata",
        "--no-deps",
        "--offline",
        "--format-version",
        "1",
    ];
    let out = cargo(&ctx.dir, &args, None);
    // Warnings follow on stderr, after the one line of JSON.
    let json = out.text.lines().find(|l| l.starts_with('{'));
    let Some(found) = json.and_then(|l| serde_json::from_str::<Value>(l).ok()) else {
        return "; which features of Cargo.toml this leaves out could not be read".to_string();
    };
    let names = not_built(&found, &ctx.keys.features);
    if names.is_empty() {
        return String::new();
    }
    format!(
        "; NOT built: feature(s) `{}` of Cargo.toml (name them in `features` of [gate])",
        names.join("`, `")
    )
}

/// From `cargo metadata`: the features that neither `default` nor `asked` reaches. A workspace of
/// several packages has them as `package/feature`.
fn not_built(metadata: &Value, asked: &[String]) -> Vec<String> {
    let packages = metadata["packages"].as_array();
    let packages = packages.map_or(&[][..], Vec::as_slice);
    let mut left = Vec::new();
    for package in packages {
        let name = package["name"].as_str().unwrap_or_default();
        let table: BTreeMap<&str, Vec<&str>> = package["features"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(feature, on)| {
                let on = on.as_array().into_iter().flatten();
                (feature.as_str(), on.filter_map(Value::as_str).collect())
            })
            .collect();
        let mut next: Vec<&str> = vec!["default"];
        next.extend(asked.iter().filter_map(|a| match a.split_once('/') {
            Some((of, feature)) => (of == name).then_some(feature),
            None => Some(a.as_str()),
        }));
        let mut on = BTreeSet::new();
        while let Some(feature) = next.pop() {
            if on.insert(feature) {
                // `x/y` turns `x` on as well; `x?/y` and `dep:x` name no feature of this package.
                next.extend(table.get(feature).into_iter().flatten().filter_map(|f| {
                    let f = f.split_once('/').map_or(*f, |(dependency, _)| dependency);
                    table.contains_key(f).then_some(f)
                }));
            }
        }
        for feature in table.keys().filter(|f| !on.contains(*f)) {
            left.push(match packages.len() {
                1 => (*feature).to_string(),
                _ => format!("{name}/{feature}"),
            });
        }
    }
    left
}

#[cfg(test)]
mod tests {
    use super::not_built;
    use serde_json::json;

    #[test]
    fn names_what_neither_default_nor_the_contract_turns_on() {
        let one = json!({"packages": [{"name": "p", "features": {
            "default": ["std"], "std": [], "python": ["dep:pyo3", "serde/derive"],
            "serde": ["dep:serde"], "extra": [], "lazy": ["extra?/x"],
        }}]});
        assert_eq!(not_built(&one, &[]), ["extra", "lazy", "python", "serde"]);
        assert_eq!(not_built(&one, &["python".into()]), ["extra", "lazy"]);
        let two = json!({"packages": [
            {"name": "a", "features": {"x": []}},
            {"name": "b", "features": {"x": []}},
        ]});
        assert_eq!(not_built(&two, &["a/x".into()]), ["b/x"]);
    }
}
