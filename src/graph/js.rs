//! JavaScript and TypeScript modules.

use super::paths::{dir_of, join, normalize_path};
use super::{Index, RawImport};
use crate::lang::Lang;
use regex::Regex;
use std::sync::LazyLock;

static JS_TYPE_ONLY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:import|export)\s+type\s+(?:\{|\*|[\w$]+\s+from)").unwrap());
static JS_STATIC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?:^|[^\w$.])(?:import|export)\s+(?:[^'";]*?\s+from\s+)?['"]([^'"\n]+)['"]"#)
        .unwrap()
});
static JS_DYNAMIC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?:^|[^\w$.])(?:require|import)\s*\(\s*['"]([^'"\n]+)['"]\s*\)"#).unwrap()
});

const JS_EXTS: [&str; 11] = [
    ".js", ".mjs", ".cjs", ".jsx", ".ts", ".tsx", ".mts", ".cts", ".vue", ".svelte", ".json",
];

/// Blank out `//` and `/* */` comments, leaving strings alone.
pub(crate) fn strip_js_comments(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut chars = src.chars().peekable();
    let mut quote = None;
    while let Some(c) = chars.next() {
        if let Some(q) = quote {
            out.push(c);
            if c == '\\' {
                out.extend(chars.next());
            } else if c == q || (c == '\n' && q != '`') {
                quote = None;
            }
            continue;
        }
        match (c, chars.peek()) {
            ('/', Some('/')) => while chars.next_if(|&n| n != '\n').is_some() {},
            ('/', Some('*')) => {
                chars.next();
                let mut previous = ' ';
                for n in chars.by_ref() {
                    if previous == '*' && n == '/' {
                        break;
                    }
                    previous = n;
                }
                out.push(' ');
            }
            _ => {
                if matches!(c, '"' | '\'' | '`') {
                    quote = Some(c);
                }
                out.push(c);
            }
        }
    }
    out
}

pub(super) fn extract(content: &str, out: &mut Vec<RawImport>) {
    let code = strip_js_comments(content);
    for c in JS_STATIC.captures_iter(&code) {
        // `import type` is erased at compile time: no runtime dependency.
        if !JS_TYPE_ONLY.is_match(&c[0]) {
            out.push(RawImport::Js(c[1].to_string()));
        }
    }
    for c in JS_DYNAMIC.captures_iter(&code) {
        out.push(RawImport::Js(c[1].to_string()));
    }
}

pub(super) fn resolve(index: &Index, from: &str, spec: &str) -> Option<usize> {
    if !spec.starts_with('.') {
        return None;
    }
    let joined = normalize_path(&join(dir_of(from), spec));
    let stem = JS_EXTS
        .iter()
        .find_map(|e| joined.strip_suffix(e))
        .unwrap_or(&joined);
    index
        .unit(Lang::JavaScript, stem)
        .or_else(|| index.unit(Lang::JavaScript, &format!("{stem}/index")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_js_imports() {
        let js = "import x from './a.js';\nimport {\n  b,\n} from \"../b\";\nconst c = require('./c');\nexport * from './d';\nimport 'side-effect';";
        let imps = {
            let mut out = Vec::new();
            extract(js, &mut out);
            out
        };
        for s in ["./a.js", "../b", "./c", "./d", "side-effect"] {
            assert!(imps.contains(&RawImport::Js(s.into())), "missing {s}");
        }
    }
}
