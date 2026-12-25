//! What a pass does not cover, said next to it. A gate runs in the environment of whoever starts
//! it: a variable that changes the compiler, the test runner or the interpreter of the original
//! changes what was judged, and the gate cannot tell a tool from a trick. It says what it saw.

use super::context::Context;

/// Variables that change how the port is built or tested.
fn builds(name: &str) -> bool {
    matches!(
        name,
        "RUSTC"
            | "RUSTC_WRAPPER"
            | "RUSTC_WORKSPACE_WRAPPER"
            | "RUSTFLAGS"
            | "RUSTDOCFLAGS"
            | "CARGO_ENCODED_RUSTFLAGS"
            | "CARGO_ENCODED_RUSTDOCFLAGS"
            | "CARGO_BUILD_RUSTFLAGS"
            | "CARGO_BUILD_RUSTC"
            | "CARGO_BUILD_RUSTC_WRAPPER"
            | "CARGO_BUILD_RUSTDOCFLAGS"
            | "CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER"
    ) || (name.starts_with("CARGO_TARGET_")
        && ["_RUNNER", "_LINKER", "_RUSTFLAGS"]
            .iter()
            .any(|e| name.ends_with(e)))
        || (name.starts_with("CARGO_PROFILE_")
            && ["_DEBUG_ASSERTIONS", "_OVERFLOW_CHECKS", "_PANIC"]
                .iter()
                .any(|e| name.ends_with(e)))
}

/// Variables that make an interpreter or a loader run code before the original's own.
fn loads(name: &str) -> bool {
    matches!(
        name,
        "PYTHONPATH"
            | "PYTHONSTARTUP"
            | "PYTHONHOME"
            | "PYTHONUSERBASE"
            | "NODE_OPTIONS"
            | "NODE_PATH"
            | "RUBYOPT"
            | "RUBYLIB"
            | "PERL5OPT"
            | "PERL5LIB"
            | "LD_PRELOAD"
            | "LD_LIBRARY_PATH"
            | "DYLD_INSERT_LIBRARIES"
            | "CLASSPATH"
            | "JAVA_TOOL_OPTIONS"
            | "_JAVA_OPTIONS"
            | "BASH_ENV"
            | "PHPRC"
            | "LUA_PATH"
            | "LUA_INIT"
    )
}

/// The names (never the values) of the variables set, and what each can change.
pub(super) fn environment(vars: impl Iterator<Item = (String, String)>) -> Vec<String> {
    let mut set: Vec<(String, String)> = vars.filter(|(_, v)| !v.is_empty()).collect();
    set.sort();
    let mut out = Vec::new();
    for (name, value) in &set {
        if builds(name) {
            out.push(format!(
                "{name} is set: it changes how the port is built or tested here"
            ));
        } else if loads(name) {
            out.push(format!("{name} is set: it can make the original, and what runs beside it, behave differently"));
        } else if name == "CARGO" && !value.ends_with("cargo") && !value.ends_with("cargo.exe") {
            out.push("CARGO is set to a program that is not named cargo".to_string());
        }
    }
    out
}

pub(super) fn of(ctx: &Context) -> Vec<String> {
    let mut out = environment(std::env::vars());
    if let Some(seed) = ctx.req.seed {
        out.push(format!(
            "--seed {seed}: the generated inputs were known before this run"
        ));
    }
    if crate::contract::load(&ctx.contract).is_ok_and(|o| o.inputs_read_only) {
        out.push(crate::diff::read_only_note().to_string());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::environment;

    fn names(pairs: &[(&str, &str)]) -> Vec<String> {
        environment(pairs.iter().map(|(a, b)| (a.to_string(), b.to_string())))
    }

    #[test]
    fn what_changes_the_build_or_the_original_is_named() {
        let found = names(&[
            ("RUSTC_WRAPPER", "/x/w"),
            ("PYTHONPATH", "/x"),
            ("CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER", "/x/r"),
            ("CARGO", "/x/fake"),
        ]);
        assert_eq!(found.len(), 4, "{found:?}");
        assert!(
            found.iter().all(|f| !f.contains("/x")),
            "values are not printed: {found:?}"
        );
    }

    #[test]
    fn an_ordinary_environment_says_nothing() {
        assert!(
            names(&[
                ("PATH", "/bin"),
                ("CARGO", "/home/u/.cargo/bin/cargo"),
                ("PYTHONPATH", ""),
                ("HOME", "/h")
            ])
            .is_empty()
        );
    }
}
