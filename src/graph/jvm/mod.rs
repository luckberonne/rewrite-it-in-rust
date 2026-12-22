//! Java, Kotlin and Scala: files name each other by package and type, and need no import inside
//! their own package. `extract` reads both, `resolve` finds the file that declares each name.

mod resolve;

pub(super) use resolve::Resolver;

use super::RawImport;
use crate::lang::Lang;
use regex::{Captures, Regex};
use std::collections::{BTreeSet, HashSet};
use std::sync::LazyLock;

/// What a file declares and uses, besides its imports.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JvmScope {
    pub package: String,
    /// `import a.b.*`, and the packages around this one in Scala.
    pub wildcards: Vec<String>,
    /// Types and functions at the top level.
    pub declares: Vec<String>,
    /// Functions inside a type: a call with this name may be to one of them.
    pub members: Vec<String>,
    /// Capitalised names in the code that no import explains, with their package when they have it.
    pub refs: Vec<String>,
    /// Functions called by their name alone, and that this file does not declare.
    pub calls: Vec<String>,
    /// Functions called on a value.
    pub methods: Vec<String>,
}

static NOISE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?s)""".*?"""|"(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*'|//[^\n]*|/\*.*?\*/"#)
        .unwrap()
});
static INTERPOLATED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\$\{([^}]*)\}").unwrap());
static PACKAGE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*package\s+(?:(object)\s+)?([\w.]+)").unwrap());
static IMPORT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^[ \t]*import\s+(?:static\s+)?([\w.`*]+(?:\{[^}]*\})?[^\n;]*)").unwrap()
});
/// Starts at column 0, so nested types are not included.
static TYPE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^(?:(?:public|protected|private|internal|abstract|final|sealed|non-sealed|strictfp|static|open|data|case|enum|annotation|value|inline|expect|actual|fun|implicit|override|lazy|opaque|package)(?:\[\w+\])?\s+|@\w+(?:\([^)\n]*\))?\s+)*(?:class|interface|object|enum|record|trait|@interface|typealias|type)\s+(\w+)")
        .unwrap()
});
/// A Kotlin function or property, or a Scala one: its indentation, receiver and name.
static FUNCTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^([ \t]*)(?:(?:public|protected|private|internal|abstract|final|override|open|inline|infix|operator|tailrec|suspend|external|expect|actual|const|lateinit|implicit|lazy)(?:\[\w+\])?\s+|@[\w:.]+(?:\([^)\n]*\))?\s+)*(?:fun|def|val|var)\s+(?:<[^\n(]*?>\s+)?(?:([\w.<>?, *]+)\.)?(\w+)")
        .unwrap()
});
static NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|[^.\w])((?:[a-z_]\w*\.)*[A-Z]\w*)").unwrap());
/// `name(`, `name {`, `::name`, `.name(`
static CALL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:(::)|(\.)|\b)([a-z_]\w*)(?:\s*[({]|<[^\n<>()]*>\(|\b)").unwrap()
});
static FILE_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"@file:JvmName\("([^"]+)"\)"#).unwrap());

pub(super) fn extract(lang: Lang, rel: &str, content: &str, out: &mut Vec<RawImport>) {
    let code = NOISE.replace_all(content, |text: &Captures| {
        // `"${Util.name()}"` runs code.
        let mut kept = String::from(" ");
        for c in INTERPOLATED.captures_iter(text.get(0).map_or("", |m| m.as_str())) {
            kept.push_str(&c[1]);
            kept.push(' ');
        }
        kept
    });
    let mut scope = JvmScope::default();
    packages(&code, &mut scope);
    // A name imported one by one shadows the one of the same package.
    let mut imported: HashSet<String> = HashSet::new();
    for import in IMPORT.captures_iter(&code) {
        for (path, name) in imports(&import[1]) {
            match path.strip_suffix(".*") {
                Some(package) => scope.wildcards.push(package.to_string()),
                None => {
                    imported.insert(name);
                    out.push(RawImport::Jvm(path));
                }
            }
        }
    }
    let body = PACKAGE.replace_all(&code, "");
    let body = IMPORT.replace_all(&body, "");
    declarations(&body, lang, rel, content, &mut scope);
    uses(&body, lang, &imported, &mut scope);
    out.push(RawImport::JvmScope(scope));
}

fn packages(code: &str, scope: &mut JvmScope) {
    for c in PACKAGE.captures_iter(code) {
        if c.get(1).is_some() {
            // `package object util` declares what `import a.util._` brings.
            scope.declares.push(c[2].to_string());
        } else if scope.package.is_empty() {
            scope.package = c[2].to_string();
        } else {
            // Scala: `package a` and then `package b` sees both `a` and `a.b`.
            let inner = format!("{}.{}", scope.package, &c[2]);
            let outer = std::mem::replace(&mut scope.package, inner);
            scope.wildcards.push(outer);
        }
    }
}

/// The paths of one import and the name each one brings; `a.b.*` when it brings them all.
fn imports(text: &str) -> Vec<(String, String)> {
    let text = text.replace('`', "");
    let one = |path: &str| -> Option<(String, String)> {
        let mut words = path.split_whitespace();
        let path = words.next()?.trim_end_matches('.');
        let path = path
            .strip_suffix("._")
            .map_or_else(|| path.to_string(), |package| format!("{package}.*"));
        // `import a.B as C`
        let alias = words.last();
        let name = alias.or(path.rsplit('.').next())?.to_string();
        Some((path, name))
    };
    let mut out = Vec::new();
    let mut rest = text.as_str();
    // Scala: `import a.{B, C => D, _}, e.F`
    while let Some((before, after)) = rest.split_once('{') {
        let (group, next) = after.split_once('}').unwrap_or((after, ""));
        let mut paths: Vec<&str> = before.split(',').collect();
        let package = paths.pop().unwrap_or("").trim();
        out.extend(paths.into_iter().filter_map(one));
        for name in group.split(',') {
            let name = name.replace("=>", " as ").replace("given", "");
            let words: Vec<&str> = name.split_whitespace().collect();
            // `{Q => _}` hides `Q`.
            if !words.is_empty() && !words.ends_with(&["as", "_"]) {
                out.extend(one(&format!("{package}{}", words.join(" "))));
            }
        }
        rest = next;
    }
    out.extend(rest.split(',').filter_map(one));
    out
}

fn declarations(body: &str, lang: Lang, rel: &str, content: &str, scope: &mut JvmScope) {
    scope
        .declares
        .extend(TYPE.captures_iter(body).map(|c| c[1].to_string()));
    if lang == Lang::Java {
        return;
    }
    let mut functions = false;
    for c in FUNCTION.captures_iter(body) {
        let name = c[3].to_string();
        if c[1].is_empty() {
            functions = true;
            scope.declares.push(name);
        } else {
            scope.members.push(name);
        }
    }
    // Java sees the functions of `Util.kt` as a class called `UtilKt`.
    if functions && lang == Lang::Kotlin {
        let stem = super::paths::file_name(super::paths::strip_ext(rel));
        let class = FILE_NAME
            .captures(content)
            .map_or_else(|| format!("{stem}Kt"), |c| c[1].to_string());
        scope.declares.push(class);
    }
    scope.members.sort_unstable();
    scope.members.dedup();
}

fn uses(body: &str, lang: Lang, imported: &HashSet<String>, scope: &mut JvmScope) {
    let known = |name: &str| imported.contains(name) || scope.declares.iter().any(|d| d == name);
    let refs: BTreeSet<&str> = NAME
        .captures_iter(body)
        .filter_map(|c| c.get(1))
        .map(|m| m.as_str())
        .filter(|name| !known(name))
        .collect();
    let mut calls = BTreeSet::new();
    let mut methods = BTreeSet::new();
    if lang != Lang::Java {
        for c in CALL.captures_iter(body) {
            let (Some(whole), Some(name)) = (c.get(0), c.get(3)) else {
                continue;
            };
            let called = whole.end() > name.end() || c.get(1).is_some();
            let name = name.as_str();
            if !called || known(name) {
                continue;
            }
            if c.get(2).is_some() {
                methods.insert(name);
            } else if scope
                .members
                .binary_search_by(|m| m.as_str().cmp(name))
                .is_err()
            {
                calls.insert(name);
            }
        }
    }
    let owned = |names: BTreeSet<&str>| names.into_iter().map(String::from).collect();
    (scope.refs, scope.calls, scope.methods) = (owned(refs), owned(calls), owned(methods));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(lang: Lang, rel: &str, src: &str) -> (Vec<String>, JvmScope) {
        let mut out = Vec::new();
        extract(lang, rel, src, &mut out);
        let Some(RawImport::JvmScope(scope)) = out.pop() else {
            panic!("no scope");
        };
        let imports = out.iter().map(|i| i.written().to_string()).collect();
        (imports, scope)
    }

    #[test]
    fn reads_scala_imports() {
        let src = "package a.b\npackage c\nimport x.y.{Z, W => V, Q => _}\nimport p.One, q.{Two, _}\nimport r._\nimport s.*\nobject M { def f = Near }\npackage object u {}\n";
        let (imports, scope) = read(Lang::Scala, "M.scala", src);
        assert_eq!(imports, ["x.y.Z", "x.y.W", "p.One", "q.Two"]);
        assert_eq!(scope.package, "a.b.c");
        assert_eq!(scope.wildcards, ["a.b", "q", "r", "s"]);
        assert_eq!(scope.declares, ["u", "M"]);
        assert_eq!(scope.refs, ["Near"]);
    }

    #[test]
    fn reads_kotlin_functions() {
        let src = "@file:JvmName(\"Tools\")\npackage p\nimport q.helper as h\nimport q.Type\n\ninternal inline fun <T> List<T>.twice(x: T) = near(x).also { h() }\nprivate const val LIMIT = 1\nval String.size2: Int get() = length\nclass K {\n  fun own() = own2(\"${Far.x} no()\") // Not\n  private fun own2(s: String) = s.trimmed().let(::other)\n}\n";
        let (imports, scope) = read(Lang::Kotlin, "u.kt", src);
        assert_eq!(imports, ["q.helper", "q.Type"]);
        assert_eq!(scope.declares, ["K", "twice", "LIMIT", "size2", "Tools"]);
        assert_eq!(scope.members, ["own", "own2"]);
        assert_eq!(scope.refs, ["Far", "Int", "JvmName", "List", "String", "T"]);
        assert!(scope.calls.contains(&"near".to_string()), "{scope:?}");
        assert!(scope.calls.contains(&"other".to_string()), "{scope:?}");
        assert!(!scope.calls.contains(&"own2".to_string()), "{scope:?}");
        assert!(scope.methods.contains(&"trimmed".to_string()), "{scope:?}");
    }

    #[test]
    fn reads_java_names() {
        let src = "package p;\nimport static q.Util.max;\nimport static r.Consts.*;\nimport x.Skip;\npublic final class A { B b; Skip s; o.C c; D.E e; // Z\n  String t = \"Y\"; }";
        let (imports, scope) = read(Lang::Java, "A.java", src);
        assert_eq!(imports, ["q.Util.max", "x.Skip"]);
        assert_eq!(scope.wildcards, ["r.Consts"]);
        assert_eq!(scope.refs, ["B", "D", "String", "o.C"]);
    }
}
