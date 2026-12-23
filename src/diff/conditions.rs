//! The conditions a run was made under: the locale and time zone the programs saw, and whether the
//! command line replaced parts of the contract.
//!
//! The same contract gives other verdicts under `LC_ALL=C` and under a locale with a decimal comma,
//! and a run over other inputs says nothing about the contract's. So the report and the history
//! say both, and `status` does not draw runs made under different conditions as one trend. Only
//! these three variables are read: nothing else of the environment is shown or stored.

use super::DiffOptions;
use serde::{Deserialize, Serialize};

/// The variables that change what a program prints, and the only ones the report names.
const VARIABLES: [&str; 3] = ["LC_ALL", "LANG", "TZ"];

/// What `clean_env` sets (see `env.rs`).
const CLEAN: [(&str, &str); 2] = [("LANG", "C"), ("TZ", "UTC")];

/// One variable, as the programs see it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Setting {
    pub name: String,
    /// `None`: not set.
    pub value: Option<String>,
    /// `machine`: inherited from the shell. `contract`: fixed by `[diff.env]` or `clean_env`.
    /// `contract, some cases`: some case sets it again, and this is the value of the others.
    pub from: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Conditions {
    pub locale: Vec<Setting>,
    /// What the command line replaced of the contract: `inputs`, `old`, `new`.
    pub replaced: Vec<String>,
}

impl Conditions {
    pub fn of(opts: &DiffOptions) -> Conditions {
        let locale = VARIABLES.iter().map(|name| setting(name, opts)).collect();
        Conditions {
            locale,
            replaced: opts.replaced.iter().map(ToString::to_string).collect(),
        }
    }

    /// Some variable comes from the shell, so another machine may get another verdict.
    pub fn from_machine(&self) -> bool {
        self.locale.iter().any(|s| s.from == "machine")
    }

    /// `LC_ALL=unset LANG=C TZ=UTC`: what runs are compared by.
    pub fn key(&self) -> String {
        self.locale
            .iter()
            .map(|s| format!("{}={}", s.name, s.value.as_deref().unwrap_or("unset")))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Where the values come from, for the line after them.
    pub fn source(&self) -> &'static str {
        let machine = self.locale.iter().filter(|s| s.from == "machine").count();
        match machine {
            0 => "fixed by the contract",
            n if n == self.locale.len() => "from this machine",
            _ => "some from this machine, some fixed by the contract",
        }
    }

    pub fn locale_line(&self) -> String {
        format!("locale and time zone: {} ({})", self.key(), self.source())
    }

    /// `None` when the command line replaced nothing.
    pub fn replaced_line(&self) -> Option<String> {
        if self.replaced.is_empty() {
            return None;
        }
        Some(format!(
            "{} replaced on the command line: this run does not check the contract as written",
            self.replaced.join(", ")
        ))
    }
}

fn setting(name: &str, opts: &DiffOptions) -> Setting {
    let set_by = |vars: &[(String, String)]| {
        vars.iter()
            .rev()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.clone())
    };
    let per_case = opts.cases.iter().any(|c| set_by(&c.env).is_some());
    let fixed = set_by(&opts.env).or_else(|| {
        opts.clean_env
            .then(|| {
                CLEAN
                    .iter()
                    .find(|(n, _)| *n == name)
                    .map(|(_, v)| v.to_string())
            })
            .flatten()
    });
    let (value, from) = match (fixed, opts.clean_env) {
        (None, false) => (
            std::env::var_os(name).map(|v| v.to_string_lossy().into_owned()),
            "machine",
        ),
        (fixed, _) => (fixed, "contract"),
    };
    let from = if per_case {
        "contract, some cases"
    } else {
        from
    };
    Setting {
        name: name.to_string(),
        value,
        from: from.to_string(),
    }
}
