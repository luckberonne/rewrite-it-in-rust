//! Ruby: files name each other with `require`, and much more often just by using a constant that
//! somebody else loaded. `extract` reads both, `resolve` finds the file that each one means.

mod resolve;
mod source;

pub(super) use resolve::Resolver;

use super::RawImport;
use regex::Regex;
use source::{Line, lines};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

/// `require 'x'`, where a statement can start. `params.require(:x)` is a method of Rails.
static REQUIRE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:^\s*|[;{|=]\s*|\b(?:do|then|begin|and|or)\s+)(require|require_relative|load)\b\s*\(?\s*([^\s:=.,)].*)$").unwrap()
});
static LITERAL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r##"^(?:"([^"#]*)"|'([^']*)')"##).unwrap());
/// `File.expand_path("../x", __FILE__)`, `File.join(__dir__, "x")`
static NEXT_TO_FILE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^File\.(?:expand_path|join)\s*\(\s*(?:(__dir__)\s*,\s*["']([^"'#]+)["']|["']([^"'#]+)["']\s*,\s*(__FILE__|__dir__))\s*\)"#).unwrap()
});
/// `autoload :Name, "path"`; Rails leaves the path out.
static AUTOLOAD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^\s*autoload\s*\(?\s*:(\w+)(?:\s*,\s*["']([^"']+)["'])?"#).unwrap()
});
static NAMESPACE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*(?:class|module)\s+(?:::)?([A-Z]\w*(?:::[A-Z]\w*)*)").unwrap()
});
static CONSTANT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*([A-Z]\w*)\s*(?:\|\|)?=[^=~>]").unwrap());
static REFERENCE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|[^\w:.@$])((?:::)?[A-Z]\w*(?:::[A-Z]\w*)*)").unwrap());
/// `belongs_to :user`, `has_many :posts, class_name: "Article"`
static ASSOCIATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*(?:belongs_to|has_one|has_many|has_and_belongs_to_many)\s*\(?\s*:(\w+)")
        .unwrap()
});
static CLASS_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\bclass_name:\s*["'](?:::)?([A-Z][\w:]*)["']"#).unwrap());

/// A class, module or constant that a file defines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RubyConstant {
    pub name: String,
    /// It only wraps other definitions, as every file of a gem does with the name of the gem.
    pub wraps: bool,
}

/// What a class or module has directly inside.
#[derive(Default)]
struct Body {
    code: bool,
    names: bool,
}

#[derive(Default)]
struct Reader {
    /// The classes and modules around the current line: how far each is indented, its full name.
    scope: Vec<(usize, String)>,
    defines: BTreeMap<String, Body>,
    refs: BTreeSet<(String, String)>,
}

impl Reader {
    fn read(&mut self, line: &Line, out: &mut Vec<RawImport>) {
        let text = line.bare.trim_start();
        // `end` does not tell which block it closes, but the indentation does.
        if !text.starts_with([')', ']', '}', '.']) {
            self.scope.retain(|(indent, _)| *indent < line.indent);
        }
        if let Some(c) = NAMESPACE.captures(&line.bare) {
            self.open(line, &c[1]);
            return;
        }
        if text != "end"
            && let Some((_, name)) = self.scope.last()
            && let Some(body) = self.defines.get_mut(name)
        {
            body.code = true;
        }
        if let Some(c) = CONSTANT.captures(&line.bare) {
            let name = self.full_name(&c[1]);
            self.defines.entry(name).or_default().code = true;
        } else if let Some(c) = AUTOLOAD.captures(&line.code) {
            match c.get(2) {
                Some(path) => out.push(RawImport::RubyLib(path.as_str().to_string())),
                None => self.refer(&c[1]),
            }
        }
        for name in REFERENCE.captures_iter(&line.bare).filter_map(|c| c.get(1)) {
            // `{ Authorization: key }` is a symbol.
            let after = &line.bare[name.end()..];
            if !after.starts_with(':') || after.starts_with("::") {
                self.refer(name.as_str());
            }
        }
        if let Some(class) = association(line) {
            self.refer(&class);
        }
    }

    /// `class Name < Parent` or `module Name`.
    fn open(&mut self, line: &Line, name: &str) {
        let parent = line.bare.split_once('<').map_or("", |(_, parent)| parent);
        for c in REFERENCE.captures_iter(parent) {
            self.refer(&c[1]);
        }
        if let Some((_, around)) = self.scope.last()
            && let Some(body) = self.defines.get_mut(around)
        {
            body.names = true;
        }
        let name = self.full_name(name);
        self.defines.entry(name.clone()).or_default().code |= !parent.is_empty();
        // `class A < B; end` on one line opens nothing.
        if !line.bare.trim_end().ends_with("end") {
            self.scope.push((line.indent, name));
        }
    }

    fn full_name(&self, name: &str) -> String {
        match self.scope.last() {
            Some((_, around)) => format!("{around}::{name}"),
            None => name.to_string(),
        }
    }

    fn refer(&mut self, name: &str) {
        let scope: Vec<&str> = self.scope.iter().map(|(_, name)| name.as_str()).collect();
        self.refs.insert((scope.join(" "), name.to_string()));
    }
}

pub(super) fn extract(content: &str, out: &mut Vec<RawImport>) {
    let mut reader = Reader::default();
    for line in lines(content) {
        out.extend(require(&line));
        reader.read(&line, out);
    }
    if !reader.defines.is_empty() || !reader.refs.is_empty() {
        let declares = reader.defines.into_iter().map(|(name, body)| RubyConstant {
            name,
            wraps: body.names && !body.code,
        });
        out.push(RawImport::RubyScope {
            declares: declares.collect(),
            refs: reader.refs.into_iter().collect(),
        });
    }
}

fn require(line: &Line) -> Option<RawImport> {
    let call = REQUIRE.captures(&line.code)?;
    let argument = call[2].trim();
    if let Some(literal) = LITERAL.captures(argument) {
        let spec = literal.get(1).or(literal.get(2))?.as_str().to_string();
        return Some(match &call[1] {
            "require_relative" => RawImport::RubyRel(spec),
            _ => RawImport::RubyLib(spec),
        });
    }
    if let Some(path) = NEXT_TO_FILE.captures(argument) {
        let spec = path.get(2).or(path.get(3))?.as_str();
        // `__FILE__` counts as a folder there, so the first `..` only leaves the file.
        let from_file = path.get(4).is_some_and(|m| m.as_str() == "__FILE__");
        let spec = if from_file {
            spec.strip_prefix("../")?
        } else {
            spec
        };
        return Some(RawImport::RubyRel(spec.trim_start_matches('/').to_string()));
    }
    // `load` is a common name for a method.
    (&call[1] != "load").then(|| {
        RawImport::Computed(format!(
            "{} {}",
            &call[1],
            super::one_line(argument.trim_end_matches([')', '}', ' ']), 60)
        ))
    })
}

/// The class that a Rails association means, going by its name.
fn association(line: &Line) -> Option<String> {
    let name = &ASSOCIATION.captures(&line.code)?[1];
    if let Some(class) = CLASS_NAME.captures(&line.code) {
        return Some(class[1].to_string());
    }
    let singular = if line.code.contains("has_many") || line.code.contains("has_and_belongs") {
        singular(name)
    } else {
        name.to_string()
    };
    Some(singular.split('_').map(capitalized).collect())
}

fn singular(name: &str) -> String {
    for (plural, one) in [
        ("ies", "y"),
        ("sses", "ss"),
        ("uses", "us"),
        ("xes", "x"),
        ("s", ""),
    ] {
        if let Some(stem) = name.strip_suffix(plural) {
            return format!("{stem}{one}");
        }
    }
    name.to_string()
}

fn capitalized(word: &str) -> String {
    let mut chars = word.chars();
    chars
        .next()
        .map(|first| first.to_ascii_uppercase().to_string() + chars.as_str())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn imports(src: &str) -> Vec<RawImport> {
        let mut out = Vec::new();
        extract(src, &mut out);
        out.retain(|i| !matches!(i, RawImport::RubyScope { .. }));
        out
    }

    fn scope(src: &str) -> (Vec<RubyConstant>, Vec<(String, String)>) {
        let mut out = Vec::new();
        extract(src, &mut out);
        match out.pop() {
            Some(RawImport::RubyScope { declares, refs }) => (declares, refs),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn reads_every_require() {
        let rel = |s: &str| RawImport::RubyRel(s.to_string());
        let lib = |s: &str| RawImport::RubyLib(s.to_string());
        let src = "require 'a/b' # require 'no'\nrequire_relative(\"../c\")\nbegin; require \"d\"; end\nautoload :E, 'x/e'\nrequire File.expand_path('../../lib/f', __FILE__)\nrequire File.expand_path(\"g\", __dir__)\nrequire File.join(__dir__, 'h')\nparams.require(:user)\nvalidates :x, require: true\nputs \"require 'z'\"\n";
        assert_eq!(
            imports(src),
            [
                lib("a/b"),
                rel("../c"),
                lib("d"),
                lib("x/e"),
                rel("../lib/f"),
                rel("g"),
                rel("h")
            ]
        );
        assert_eq!(
            imports("Dir[x].each { |f| require f }\nrequire \"a/#{b}\"\nload config\n"),
            [
                RawImport::Computed("require f".to_string()),
                RawImport::Computed("require \"a/#{b}\"".to_string()),
            ]
        );
    }

    #[test]
    fn reads_definitions_and_uses() {
        let src = "module Gem\n  class Error < StandardError; end\n  class Tool < Base::X\n    LIMIT = 3\n    def run\n      Helper.new(\"No #{Yes}\", Key: 1)\n    end\n  end\nend\nclass A::B\n  has_many :user_stories\n  belongs_to :owner, class_name: 'Admin::User'\nend\n";
        let (declares, refs) = scope(src);
        let declares: Vec<(&str, bool)> = declares
            .iter()
            .map(|d| (d.name.as_str(), d.wraps))
            .collect();
        assert_eq!(
            declares,
            [
                ("A::B", false),
                ("Gem", true),
                ("Gem::Error", false),
                ("Gem::Tool", false),
                ("Gem::Tool::LIMIT", false),
            ]
        );
        let refs: Vec<(&str, &str)> = refs.iter().map(|r| (r.0.as_str(), r.1.as_str())).collect();
        assert_eq!(
            refs,
            [
                ("A::B", "Admin::User"),
                ("A::B", "UserStory"),
                ("Gem", "Base::X"),
                ("Gem", "StandardError"),
                ("Gem Gem::Tool", "Helper"),
                ("Gem Gem::Tool", "LIMIT"),
                ("Gem Gem::Tool", "Yes"),
            ]
        );
    }
}
