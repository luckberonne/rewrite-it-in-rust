//! JavaScript and TypeScript modules: `extract` reads the imports of a file, `resolve` finds
//! the module of this repository that each one means.

mod lexer;
mod package;
mod resolve;
mod tsconfig;

pub(super) use package::Package;
pub(super) use resolve::Resolver;

use super::RawImport;
use lexer::{Kind, Token, lex};
use regex::Regex;
use std::sync::LazyLock;

/// `<script>` blocks of a `.vue` or `.svelte` file. The rest is markup.
static SCRIPT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<script\b([^>]*)>(.*?)</script\s*>").unwrap());
static SCRIPT_SRC: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)\bsrc\s*=\s*["']([^"']+)["']"#).unwrap());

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

pub(super) fn extract(rel: &str, content: &str, out: &mut Vec<RawImport>) {
    if !(rel.ends_with(".vue") || rel.ends_with(".svelte")) {
        if is_classic(content, &lex(content)) {
            out.push(RawImport::ClassicScript);
        }
        extract_module(content, out);
        return;
    }
    for block in SCRIPT.captures_iter(content) {
        out.extend(
            SCRIPT_SRC
                .captures(&block[1])
                .map(|src| RawImport::Js(src[1].to_string())),
        );
        extract_module(&block[2], out);
    }
}

/// A script that neither imports nor exports: it can only share globals, as `<script>` tags do.
fn is_classic(code: &str, tokens: &[Token]) -> bool {
    let module = |t: &Token| {
        t.kind == Kind::Word
            && matches!(
                t.text,
                "import" | "export" | "require" | "module" | "exports" | "define"
            )
    };
    !tokens.is_empty() && !code.starts_with("#!") && !tokens.iter().any(module)
}

fn extract_module(code: &str, out: &mut Vec<RawImport>) {
    let tokens = lex(code);
    for (i, token) in tokens.iter().enumerate() {
        let previous = i.checked_sub(1).and_then(|p| tokens.get(p));
        if token.kind != Kind::Word || previous.is_some_and(|p| p.is(".")) {
            continue;
        }
        let rest = &tokens[i + 1..];
        match token.text {
            "import" => out.extend(import(code, previous, rest)),
            "export" => out.extend(export(rest)),
            // `function require(…)` is somebody's own loader.
            "require" if !previous.is_some_and(|p| p.is("function")) => {
                out.extend(require(code, rest));
            }
            "define" => out.extend(amd(rest)),
            "new" => out.extend(worker(rest)),
            _ => {}
        }
    }
}

fn is(tokens: &[Token], at: usize, text: &str) -> bool {
    tokens.get(at).is_some_and(|t| t.is(text))
}

fn string<'a>(tokens: &[Token<'a>], at: usize) -> Option<&'a str> {
    tokens
        .get(at)
        .filter(|t| matches!(t.kind, Kind::Str | Kind::Template))
        .map(|t| t.text)
}

/// What follows the word `import`.
fn import(code: &str, previous: Option<&Token>, rest: &[Token]) -> Option<RawImport> {
    if let Some(spec) = string(rest, 0) {
        return Some(RawImport::Js(spec.to_string()));
    }
    if is(rest, 0, ".") {
        // `import.meta.glob('./pages/*.ts')`
        let glob = is(rest, 1, "meta") && rest.get(3).is_some_and(|t| t.text.starts_with("glob"));
        let open = rest.iter().position(|t| t.is("(")).filter(|_| glob)?;
        return computed(code, "import.meta.glob", &rest[open..]);
    }
    if !is(rest, 0, "(") {
        return clause(rest);
    }
    match call(code, "import", rest)? {
        RawImport::Js(spec)
            if previous.is_some_and(|p| p.is("typeof")) || names_a_type_of_the_module(rest) =>
        {
            Some(RawImport::JsTypes(spec))
        }
        other => Some(other),
    }
}

/// `import('./x').Type` is a type: a promise only has `then`, `catch` and `finally`.
fn names_a_type_of_the_module(call: &[Token]) -> bool {
    let after = call.iter().position(|t| t.is(")")).map_or(0, |i| i + 1);
    is(call, after, ".")
        && call
            .get(after + 1)
            .is_some_and(|t| !matches!(t.text, "then" | "catch" | "finally"))
}

/// `export … from 'x'`.
fn export(rest: &[Token]) -> Option<RawImport> {
    let list = usize::from(is(rest, 0, "type"));
    if is(rest, list, "{") || is(rest, list, "*") {
        clause(rest)
    } else {
        None
    }
}

/// The names and the `from 'x'` of a static import or export.
fn clause(rest: &[Token]) -> Option<RawImport> {
    let mut depth = 0usize;
    for (i, t) in rest.iter().enumerate() {
        if depth == 0
            && t.is("from")
            && let Some(spec) = string(rest, i + 1)
        {
            let spec = spec.to_string();
            return Some(if only_types(&rest[..i]) {
                RawImport::JsTypes(spec)
            } else {
                RawImport::Js(spec)
            });
        }
        match (t.kind, t.text) {
            (Kind::Punct, "{") => depth += 1,
            (Kind::Punct, "}") => depth = depth.checked_sub(1)?,
            (Kind::Punct, "," | "*") | (Kind::Word, _) => {}
            // `{ "any name" as x }`
            (Kind::Str, _) if depth > 0 => {}
            // `import x = require('./y')`, `export { a };`
            _ => return None,
        }
    }
    None
}

/// Does the clause bring nothing that exists at run time?
fn only_types(clause: &[Token]) -> bool {
    match clause {
        // `import type X`, `import type {…}`; a lone `type` is the name of a value.
        [first, second, ..] if first.is("type") || first.is("typeof") => !second.is(","),
        // `import { type A, type B }`, with nothing before the braces.
        [open, names @ .., _] if open.is("{") => {
            let mut names = names
                .split(|t| t.is(","))
                .filter(|name| !name.is_empty())
                .peekable();
            names.peek().is_some() && names.all(is_type_name)
        }
        _ => false,
    }
}

/// `type A` and `type A as B`; but `type` and `type as b` are values called `type`.
fn is_type_name(name: &[Token]) -> bool {
    match name {
        [first, second] => first.is("type") && !second.is("as"),
        [first, second, _] => first.is("type") && !second.is("as"),
        [first, _, _, _] => first.is("type"),
        _ => false,
    }
}

fn require(code: &str, rest: &[Token]) -> Vec<RawImport> {
    // Webpack's `require.context('./pages', true)`.
    if is(rest, 0, ".") {
        return if is(rest, 1, "context") && is(rest, 2, "(") {
            Vec::from_iter(computed(code, "require.context", &rest[2..]))
        } else {
            Vec::new()
        };
    }
    match list(rest, 1) {
        Some(modules) => modules,
        None => Vec::from_iter(call(code, "require", rest)),
    }
}

/// AMD: `define('name', ['./a', './b'], …)`.
fn amd(rest: &[Token]) -> Vec<RawImport> {
    let named = string(rest, 1).is_some() && is(rest, 2, ",");
    list(rest, if named { 3 } else { 1 }).unwrap_or_default()
}

/// The argument number `at` of a call, when it is a list of modules: `['./a', './b']`.
fn list(call: &[Token], at: usize) -> Option<Vec<RawImport>> {
    if !is(call, 0, "(") || !is(call, at, "[") {
        return None;
    }
    let items = call.get(at + 1..)?;
    let len = items
        .iter()
        .position(|t| t.kind != Kind::Str && !t.is(","))?;
    let closed = is(items, len, "]") && (is(items, len + 1, ",") || is(items, len + 1, ")"));
    let modules = items[..len]
        .iter()
        .filter(|t| t.kind == Kind::Str && !matches!(t.text, "require" | "exports" | "module"))
        .map(|t| RawImport::Js(t.text.to_string()));
    closed.then(|| modules.collect())
}

/// `new URL('./worker.ts', import.meta.url)`: bundlers follow it, so a script there is a module.
fn worker(rest: &[Token]) -> Option<RawImport> {
    let spec = string(rest, 2)?;
    let bundled = is(rest, 0, "URL") && is(rest, 1, "(") && is(rest, 3, ",");
    if !(bundled && is(rest, 4, "import") && resolve::is_script(spec)) {
        return None;
    }
    Some(RawImport::Js(if spec.starts_with(['.', '/']) {
        spec.to_string()
    } else {
        format!("./{spec}")
    }))
}

/// `name('./x')`, or `name(` with anything that has to run to know what it loads.
fn call(code: &str, name: &str, rest: &[Token]) -> Option<RawImport> {
    if !is(rest, 0, "(") || is(rest, 1, ")") {
        return None;
    }
    // `require(/** @type {string} */ ('x'))`
    if is(rest, 1, "(") && is(rest, 3, ")") && string(rest, 2).is_some() {
        return call(code, name, &rest[1..]);
    }
    match string(rest, 1) {
        Some(spec) if is(rest, 2, ")") || is(rest, 2, ",") => Some(RawImport::Js(spec.to_string())),
        _ => computed(code, name, rest),
    }
}

/// Tokens of a call that are read. Nobody writes an argument this long, and reading each of
/// thousands of nested calls to its end would take minutes.
const LONGEST_CALL: usize = 4096;

/// `rest` starts at the `(` of the call.
fn computed(code: &str, name: &str, rest: &[Token]) -> Option<RawImport> {
    let mut depth = 0usize;
    let end = rest.iter().take(LONGEST_CALL).position(|t| {
        if t.is("(") {
            depth += 1;
        } else if t.is(")") {
            depth = depth.saturating_sub(1);
        }
        depth == 0
    });
    let close = match end {
        Some(close) => close,
        // It may load anything: say so.
        None if rest.len() > LONGEST_CALL => {
            return Some(RawImport::Computed(format!("{name}(…)")));
        }
        None => return None,
    };
    // `import(file) { … }` declares a method.
    if is(rest, close + 1, "{") {
        return None;
    }
    // `require('./icons/' + name + '.png')` loads no code.
    let loads_assets = rest[..close].iter().any(|t| {
        matches!(t.kind, Kind::Str | Kind::Template | Kind::ComputedTemplate)
            && resolve::is_asset(t.text)
    });
    if loads_assets {
        return None;
    }
    let args = code.get(rest[0].end..rest[close].start)?;
    Some(RawImport::Computed(format!(
        "{name}({})",
        super::one_line(args, 60)
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn imports(src: &str) -> Vec<RawImport> {
        let mut out = Vec::new();
        extract("a.ts", src, &mut out);
        out
    }

    fn js(spec: &str) -> RawImport {
        RawImport::Js(spec.to_string())
    }

    fn types(spec: &str) -> RawImport {
        RawImport::JsTypes(spec.to_string())
    }

    fn computed(expression: &str) -> RawImport {
        RawImport::Computed(expression.to_string())
    }

    #[test]
    fn a_call_without_end_is_not_read_again_and_again() {
        let nested = "require(a(".repeat(40_000);
        let found = imports(&nested);
        assert!(found.len() > 30_000);
        assert_eq!(found[0], computed("require(…)"));
        assert_eq!(imports("import(x"), []);
    }

    #[test]
    fn reads_every_way_to_import() {
        let src = "import x from './a.js';\nimport {\n  b,\n} from \"../b\";\nconst c = require('./c');\nexport * from './d';\nimport 'side-effect';\nimport d, * as e from './e'\nexport { f as g } from './f';import('./g');\nimport h = require('./h');\nimport {} from './i'; import { 'x y' as z } from './j';\nexport * as k from './k'";
        let expected = [
            "./a.js",
            "../b",
            "./c",
            "./d",
            "side-effect",
            "./e",
            "./f",
            "./g",
            "./h",
            "./i",
            "./j",
            "./k",
        ];
        assert_eq!(imports(src), expected.map(js));
    }

    #[test]
    fn ignores_what_only_looks_like_an_import() {
        let src = "// import a from './a'\n/* require('./b') */\nconst s = \"import c from './c'\";\nconst t = `\nimport d from './d'\n`;\nfoo.require('./e'); x = { import: './f' };\nexport const y = 'from'; export { y };\nrequire.resolve('./g');\nfunction require(x) {}\nclass K { import(file) { return file } }\n";
        assert_eq!(imports(src), []);
    }

    #[test]
    fn a_name_imported_as_type_is_no_import() {
        for src in [
            "import type { A } from './t'",
            "import type A from './t'",
            "import type * as A from './t'",
            "export type { A } from './t'",
            "export type * from './t'",
            "import { type A } from './t'",
            "import { type A, type B as C, } from './t'",
            "export { type A } from './t'",
            "let a: typeof import('./t')",
            "let a: import('./t').A",
        ] {
            assert_eq!(imports(src), [types("./t")], "{src}");
        }
        for src in [
            "import { type A, b } from './v'",
            "import a, { type B } from './v'",
            "import type from './v'",
            "import type, { type B } from './v'",
            "import { type } from './v'",
            "import { type as b } from './v'",
            "import { typeA } from './v'",
            "import('./v').then(m => m.default)",
            "await import('./v', { with: {} })",
        ] {
            assert_eq!(imports(src), [js("./v")], "{src}");
        }
    }

    #[test]
    fn keeps_what_only_running_the_code_can_tell() {
        assert_eq!(imports("import(page)"), [computed("import(page)")]);
        assert_eq!(
            imports("require('./lang/' +\n  name)"),
            [computed("require('./lang/' + name)")]
        );
        assert_eq!(
            imports("import(`./pages/${f(name)}.ts`)"),
            [computed("import(`./pages/${f(name)}.ts`)")]
        );
        assert_eq!(
            imports("import.meta.glob<Page>('./pages/*.ts')"),
            [computed("import.meta.glob('./pages/*.ts')")]
        );
        assert_eq!(
            imports("require.context('./pages', true)"),
            [computed("require.context('./pages', true)")]
        );
        assert_eq!(imports("import(`./a.ts`)"), [js("./a.ts")]);
        assert_eq!(imports("require(/* c */ ('./a'))"), [js("./a")]);
        assert_eq!(imports("require(`./img/${name}.png`)"), []);
    }

    #[test]
    fn reads_amd_and_workers() {
        assert_eq!(
            imports("define('x', ['require', './a', 'b'], function () {})"),
            [js("./a"), js("b")]
        );
        assert_eq!(imports("require(['./a'], f)"), [js("./a")]);
        assert_eq!(
            imports("require(['fs'].join())"),
            [computed("require(['fs'].join())")]
        );
        assert_eq!(
            imports("new Worker(new URL('w.ts', import.meta.url))"),
            [js("./w.ts")]
        );
        assert_eq!(imports("new URL('./logo.svg', import.meta.url)"), []);
    }

    #[test]
    fn a_script_without_modules_shares_globals() {
        assert_eq!(imports("var App = {};"), [RawImport::ClassicScript]);
        for src in [
            "",
            "// nothing",
            "#!/usr/bin/env node\nrun()",
            "module.exports = 1",
            "export {}",
        ] {
            assert_eq!(imports(src), [], "{src}");
        }
    }

    #[test]
    fn reads_only_the_scripts_of_a_component() {
        let vue = "<template><p>Don't import a from './a' `</p></template>\n<script setup lang=\"ts\">\nimport B from './B.vue'\n</script>\n<script src=\"./c.ts\"></script>\n";
        let mut out = Vec::new();
        extract("x.vue", vue, &mut out);
        assert_eq!(out, [js("./B.vue"), js("./c.ts")]);
    }
}
