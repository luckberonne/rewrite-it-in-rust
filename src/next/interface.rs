//! The names a unit gives to the rest of the project, as far as a line reader can tell.
//!
//! It is a reading aid, not a parser: it looks at the shape of top-level lines, and says so when
//! the language is one it does not read. The agent still has to open the file; this tells it what
//! the callers are likely to use, so that the port keeps those names and signatures.

use crate::lang::Lang;

/// Signatures shown before "…and N more".
const SHOWN: usize = 14;
const WIDTH: usize = 100;

/// What a unit exports, or `None` when this language is not read.
pub struct Interface {
    pub names: Vec<String>,
    pub more: usize,
}

fn clip(line: &str) -> String {
    let line = line.trim().trim_end_matches('{').trim();
    if line.chars().count() <= WIDTH {
        return line.to_string();
    }
    let cut: String = line.chars().take(WIDTH - 1).collect();
    format!("{cut}…")
}

/// A signature that goes on over several lines, joined into one.
fn joined(lines: &[&str], at: usize) -> String {
    let first = lines[at].trim_end();
    if !first.ends_with(['(', ',']) {
        return first.trim_end_matches(':').to_string();
    }
    let mut text = first.to_string();
    for next in lines.iter().skip(at + 1).take(8) {
        text.push(' ');
        text.push_str(next.trim());
        if next.trim_start().starts_with(')') || next.trim_end().ends_with(':') {
            break;
        }
    }
    text.trim_end_matches(':')
        .replace("( ", "(")
        .replace(", )", ")")
}

fn python(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let rest = line
            .strip_prefix("async def ")
            .or_else(|| line.strip_prefix("def "))
            .or_else(|| line.strip_prefix("class "));
        let Some(rest) = rest else { continue };
        if !rest.starts_with('_') {
            out.push(clip(&joined(&lines, i)));
        }
    }
    // After the functions: when there are too many to show, those say more.
    let mut quote = None;
    for line in &lines {
        let text = quote.is_some();
        in_text(line, &mut quote);
        if !text && is_public_value(line) {
            out.push(clip(line));
        }
    }
    out
}

/// Follow the text in triple quotes that `line` opens or closes: `Note: a=1` in it is no value.
fn in_text(line: &str, quote: &mut Option<&'static str>) {
    let mut rest = line;
    loop {
        let next = match *quote {
            Some(q) => rest.find(q).map(|at| (at, q)),
            None => ["\"\"\"", "'''"]
                .into_iter()
                .filter_map(|q| Some((rest.find(q)?, q)))
                .min(),
        };
        let Some((at, q)) = next else { return };
        if quote.is_none() && rest[..at].contains('#') {
            return;
        }
        *quote = if quote.is_some() { None } else { Some(q) };
        rest = &rest[at + q.len()..];
    }
}

/// `Json: TypeAlias = ...`, `type Json = ...` or `LIMIT = 10`: callers import these too. A name in
/// lower case is usually a logger or a working value, unless it says that it is a type.
fn is_public_value(line: &str) -> bool {
    if let Some(rest) = line.strip_prefix("type ") {
        return rest.starts_with(|c: char| c.is_alphabetic()) && rest.contains('=');
    }
    let end = line
        .find(|c: char| !c.is_alphanumeric() && c != '_')
        .unwrap_or(line.len());
    let (name, rest) = line.split_at(end);
    let rest = rest.trim_start();
    let assigned = rest.starts_with('=') && !rest.starts_with("==")
        || rest.starts_with(':') && rest.contains('=');
    let alias = rest.starts_with(':') && rest.contains("TypeAlias");
    let variable = ["TypeVar(", "ParamSpec(", "TypeVarTuple("]
        .iter()
        .any(|v| rest.contains(v));
    let named = name.starts_with(|c: char| c.is_uppercase());
    assigned && !variable && (named || alias && name.starts_with(|c: char| c.is_alphabetic()))
}

fn javascript(text: &str) -> Vec<String> {
    text.lines()
        .filter(|l| l.starts_with("export ") || l.starts_with("module.exports"))
        .map(clip)
        .collect()
}

/// Prototypes of headers, or the non-static functions a `.c` file defines.
fn c_family(path: &str, text: &str) -> Vec<String> {
    let header = path.ends_with(".h") || path.ends_with(".hpp") || path.ends_with(".hh");
    let mut out = Vec::new();
    for line in text.lines() {
        let plain = line
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
        if !plain || line.starts_with("static ") || line.starts_with("typedef ") && !header {
            continue;
        }
        let call = line.contains('(') && !line.starts_with(['#', '}']);
        let keyword = [
            "if ", "if(", "for ", "while", "return", "else", "switch", "case ",
        ];
        if keyword.iter().any(|k| line.starts_with(k)) {
            continue;
        }
        let prototype = header && call && line.trim_end().ends_with(';');
        let definition = !header && call && !line.trim_end().ends_with(';');
        let typedef = header && line.starts_with("typedef struct");
        if prototype || definition || typedef {
            out.push(clip(line.trim_end_matches(';')));
        }
    }
    out
}

fn go(text: &str) -> Vec<String> {
    text.lines()
        .filter(|l| l.starts_with("func "))
        .filter(|l| {
            let name = match l.strip_prefix("func (") {
                Some(rest) => rest.split_once(") ").map_or("", |(_, n)| n),
                None => &l["func ".len()..],
            };
            name.starts_with(|c: char| c.is_uppercase())
        })
        .map(clip)
        .collect()
}

fn java(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| {
            l.starts_with("public ")
                && (l.contains('(') || l.contains(" class ") || l.contains(" interface "))
        })
        .map(clip)
        .collect()
}

/// `files` are `(path, text)` of the unit.
pub fn read(lang: Lang, files: &[(String, String)]) -> Option<Interface> {
    let each = |f: &dyn Fn(&str, &str) -> Vec<String>| -> Vec<String> {
        files.iter().flat_map(|(p, t)| f(p, t)).collect()
    };
    let mut names = match lang {
        Lang::Python => each(&|_, t| python(t)),
        Lang::JavaScript | Lang::TypeScript => each(&|_, t| javascript(t)),
        Lang::C | Lang::Cpp => each(&c_family),
        Lang::Go => each(&|_, t| go(t)),
        Lang::Java | Lang::Kotlin | Lang::Scala => each(&|_, t| java(t)),
        _ => return None,
    };
    // A header and its source say the same thing twice.
    let mut seen = std::collections::HashSet::new();
    names.retain(|n| seen.insert(n.clone()));
    let more = names.len().saturating_sub(SHOWN);
    names.truncate(SHOWN);
    Some(Interface { names, more })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(lang: Lang, path: &str, text: &str) -> Vec<String> {
        read(lang, &[(path.into(), text.into())]).unwrap().names
    }

    #[test]
    fn python_skips_private_and_nested() {
        let text = "def keep(a, b=1):\n    def inner(): pass\n\ndef _hidden(): pass\nclass Tok:\n    def m(self): pass\nasync def go(x):\n";
        assert_eq!(
            one(Lang::Python, "a.py", text),
            ["def keep(a, b=1)", "class Tok", "async def go(x)"]
        );
    }

    #[test]
    fn python_gives_its_types_and_constants_after_its_functions() {
        let text = "Json: TypeAlias = dict[str, int]\ntype Pair = tuple[int, int]\nLIMIT = 10\nWait: float = 1.5\n_Hidden = int\nT = TypeVar(\"T\")\nlogger = get()\n__all__ = []\nX == 1\nD[\"a\"] = 1\nif LIMIT: pass\n    INNER = 1\ndef f(): pass\nmessage: str\nÑandú = 1\n";
        assert_eq!(
            one(Lang::Python, "a.py", text),
            [
                "def f(): pass",
                "Json: TypeAlias = dict[str, int]",
                "type Pair = tuple[int, int]",
                "LIMIT = 10",
                "Wait: float = 1.5",
                "Ñandú = 1"
            ]
        );
    }

    #[test]
    fn python_text_in_triple_quotes_gives_no_names() {
        let text = "\"\"\"One line.\"\"\"\nA = 1\n\"\"\"\nUsage: b.py [--level=3]\nIt's '''so'''.\nNote: with debug=True\n\"\"\"\nHELP = '''\nLimit: x=2\n'''\n# \"\"\"\nB = 2\n";
        assert_eq!(
            one(Lang::Python, "a.py", text),
            ["A = 1", "HELP = '''", "B = 2"]
        );
    }

    #[test]
    fn c_reads_prototypes_of_headers_and_non_static_definitions() {
        let h = "#include <x.h>\nint add(int a, int b);\nstatic int hidden(void);\ntypedef struct node node;\n";
        assert_eq!(
            one(Lang::C, "a.h", h),
            ["int add(int a, int b)", "typedef struct node node"]
        );
        let c = "static int helper(void) {\n}\nint add(int a, int b) {\n  if (a) {\n  }\n}\n";
        assert_eq!(one(Lang::C, "a.c", c), ["int add(int a, int b)"]);
    }

    #[test]
    fn go_keeps_exported_names_only() {
        let text = "func Public(a int) int {\nfunc private() {\nfunc (s *S) Method() {\nfunc (s *S) other() {\n";
        assert_eq!(one(Lang::Go, "a.go", text).len(), 2);
    }

    #[test]
    fn a_language_it_does_not_read_is_none() {
        assert!(read(Lang::Ruby, &[]).is_none());
    }
}
