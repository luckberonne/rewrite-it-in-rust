//! A bug-for-bug port of the npm `semver` package (valid, compare, satisfies,
//! validRange). It follows node-semver's own design on purpose: ranges are
//! desugared by rewriting strings with the same regular expressions, because
//! that is what defines the behaviour (`1.x`, `~>1`, `^0.0.x`, hyphen ranges,
//! prerelease gating...). The `semver` crate cannot be configured to do this.

use regex::{Captures, Regex, RegexBuilder};
use std::cmp::Ordering;
use std::fs;
use std::sync::OnceLock;

const MAX_LENGTH: usize = 256;
const MAX_SAFE_INTEGER: u128 = 9_007_199_254_740_991;
const MAX_SAFE_BUILD_LENGTH: usize = MAX_LENGTH - 6;

// --- JavaScript whitespace -------------------------------------------------

/// JS `\s` and `String.prototype.trim` use the same set.
fn is_js_ws(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r' | ' ' | '\u{A0}' | '\u{1680}'
            | '\u{2000}'..='\u{200A}' | '\u{2028}' | '\u{2029}' | '\u{202F}' | '\u{205F}'
            | '\u{3000}' | '\u{FEFF}'
    )
}

fn js_trim(s: &str) -> &str {
    s.trim_matches(is_js_ws)
}

const WS_CLASS: &str = r"\t\n\x0B\x0C\r \x{A0}\x{1680}\x{2000}-\x{200A}\x{2028}\x{2029}\x{202F}\x{205F}\x{3000}\x{FEFF}";

/// Translate a JavaScript regex source to the `regex` crate: `\s` and `\d`
/// are ASCII/JS-specific in JS but Unicode-wide in Rust.
fn js_to_rust(pat: &str) -> String {
    let mut out = String::new();
    let mut in_class = false;
    let mut it = pat.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\\' => match it.next() {
                Some('s') if in_class => out.push_str(WS_CLASS),
                Some('s') => {
                    out.push('[');
                    out.push_str(WS_CLASS);
                    out.push(']');
                }
                Some('d') if in_class => out.push_str("0-9"),
                Some('d') => out.push_str("[0-9]"),
                Some(n) => {
                    out.push('\\');
                    out.push(n);
                }
                None => out.push('\\'),
            },
            '[' if !in_class => {
                in_class = true;
                out.push(c);
            }
            ']' if in_class => {
                in_class = false;
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

fn compile(pat: &str) -> Regex {
    RegexBuilder::new(&js_to_rust(pat))
        .size_limit(1 << 30)
        .build()
        .unwrap_or_else(|e| panic!("bad regex {pat}: {e}"))
}

// --- Tokens (internal/re.js) ----------------------------------------------

const LDN: &str = "[a-zA-Z0-9-]";

/// `makeSafeRegex`: bound the greedy quantifiers the way node-semver does.
fn safe(value: &str) -> String {
    let mut v = value.to_string();
    for (tok, max) in [(r"\s", 1), (r"\d", MAX_LENGTH), (LDN, MAX_SAFE_BUILD_LENGTH)] {
        v = v
            .replace(&format!("{tok}*"), &format!("{tok}{{0,{max}}}"))
            .replace(&format!("{tok}+"), &format!("{tok}{{1,{max}}}"));
    }
    v
}

struct Re {
    full: Regex,
    build: Regex,
    build_strip: Regex, // unbounded source, global use
    tilde: Regex,
    tilde_trim: Regex,
    caret: Regex,
    caret_trim: Regex,
    xrange: Regex,
    hyphen: Regex,
    comparator: Regex,
    comparator_trim: Regex,
    star: Regex,
    gte0: Regex,
    ws: Regex,
}

fn re() -> &'static Re {
    static RE: OnceLock<Re> = OnceLock::new();
    RE.get_or_init(|| {
        let numeric = r"0|[1-9]\d*".to_string();
        let numeric_loose = r"\d+".to_string();
        let non_numeric = format!(r"\d*[a-zA-Z-]{LDN}*");
        let mainv = format!(r"({numeric})\.({numeric})\.({numeric})");
        let mainv_loose = format!(r"({numeric_loose})\.({numeric_loose})\.({numeric_loose})");
        let pre_id = format!("(?:{non_numeric}|{numeric})");
        let pre_id_loose = format!("(?:{non_numeric}|{numeric_loose})");
        let prerelease = format!(r"(?:-({pre_id}(?:\.{pre_id})*))");
        let prerelease_loose = format!(r"(?:-?({pre_id_loose}(?:\.{pre_id_loose})*))");
        let build_id = format!("{LDN}+");
        let build = format!(r"(?:\+({build_id}(?:\.{build_id})*))");
        let fullplain = format!("v?{mainv}{prerelease}?{build}?");
        let full = format!("^{fullplain}$");
        let looseplain = format!(r"[v=\s]*{mainv_loose}{prerelease_loose}?{build}?");
        let gtlt = "((?:<|>)?=?)".to_string();
        let x_id = format!(r"{numeric}|x|X|\*");
        let xrangeplain = format!(
            r"[v=\s]*({x_id})(?:\.({x_id})(?:\.({x_id})(?:{prerelease})?{build}?)?)?"
        );
        let xrange = format!(r"^{gtlt}\s*{xrangeplain}$");
        let lonetilde = "(?:~>?)";
        let tilde_trim = format!(r"(\s*){lonetilde}\s+");
        let tilde = format!("^{lonetilde}{xrangeplain}$");
        let lonecaret = r"(?:\^)";
        let caret_trim = format!(r"(\s*){lonecaret}\s+");
        let caret = format!("^{lonecaret}{xrangeplain}$");
        let comparator = format!(r"^{gtlt}\s*({fullplain})$|^$");
        let comparator_trim = format!(r"(\s*){gtlt}\s*({looseplain}|{xrangeplain})");
        let hyphen = format!(r"^\s*({xrangeplain})\s+-\s+({xrangeplain})\s*$");
        let star = r"(<|>)?=?\s*\*";
        let gte0 = r"^\s*>=\s*0\.0\.0\s*$";
        Re {
            full: compile(&safe(&full)),
            build: compile(&safe(&build)),
            build_strip: compile(&build),
            tilde: compile(&safe(&tilde)),
            tilde_trim: compile(&safe(&tilde_trim)),
            caret: compile(&safe(&caret)),
            caret_trim: compile(&safe(&caret_trim)),
            xrange: compile(&safe(&xrange)),
            hyphen: compile(&safe(&hyphen)),
            comparator: compile(&safe(&comparator)),
            comparator_trim: compile(&safe(&comparator_trim)),
            star: compile(&safe(star)),
            gte0: compile(&safe(gte0)),
            ws: compile(r"\s+"),
        }
    })
}

// --- SemVer (classes/semver.js) --------------------------------------------

#[derive(Clone, Debug)]
enum Id {
    Num(u64),
    Str(String),
}

#[derive(Clone, Debug)]
struct SemVer {
    major: u64,
    minor: u64,
    patch: u64,
    pre: Vec<Id>,
    version: String,
}

fn is_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// `+s` checked against MAX_SAFE_INTEGER; `None` when out of range.
fn safe_int(s: &str) -> Option<u64> {
    if s.len() > 20 {
        return None;
    }
    let n: u128 = s.parse().ok()?;
    (n <= MAX_SAFE_INTEGER).then_some(n as u64)
}

impl SemVer {
    fn parse(version: &str) -> Result<SemVer, ()> {
        if version.chars().count() > MAX_LENGTH {
            // JS compares UTF-16 length; non-BMP chars count twice.
            return Err(());
        }
        if version.encode_utf16().count() > MAX_LENGTH {
            return Err(());
        }
        let m = re().full.captures(js_trim(version)).ok_or(())?;
        let major = safe_int(&m[1]).ok_or(())?;
        let minor = safe_int(&m[2]).ok_or(())?;
        let patch = safe_int(&m[3]).ok_or(())?;
        let pre: Vec<Id> = match m.get(4) {
            None => vec![],
            Some(p) => p
                .as_str()
                .split('.')
                .map(|id| match safe_int(id) {
                    Some(n) if is_digits(id) && (n as u128) < MAX_SAFE_INTEGER => Id::Num(n),
                    _ => Id::Str(id.to_string()),
                })
                .collect(),
        };
        let mut version = format!("{major}.{minor}.{patch}");
        if !pre.is_empty() {
            let ids: Vec<String> = pre
                .iter()
                .map(|i| match i {
                    Id::Num(n) => n.to_string(),
                    Id::Str(s) => s.clone(),
                })
                .collect();
            version.push('-');
            version.push_str(&ids.join("."));
        }
        Ok(SemVer { major, minor, patch, pre, version })
    }

    fn compare(&self, other: &SemVer) -> i32 {
        if self.version == other.version {
            return 0;
        }
        let main = ord(
            (self.major, self.minor, self.patch).cmp(&(other.major, other.minor, other.patch)),
        );
        if main != 0 {
            main
        } else {
            self.compare_pre(other)
        }
    }

    fn compare_pre(&self, other: &SemVer) -> i32 {
        match (self.pre.is_empty(), other.pre.is_empty()) {
            (false, true) => return -1,
            (true, false) => return 1,
            (true, true) => return 0,
            _ => {}
        }
        let mut i = 0;
        loop {
            match (self.pre.get(i), other.pre.get(i)) {
                (None, None) => return 0,
                (Some(_), None) => return 1,
                (None, Some(_)) => return -1,
                (Some(a), Some(b)) => {
                    let same = match (a, b) {
                        (Id::Num(x), Id::Num(y)) => x == y,
                        (Id::Str(x), Id::Str(y)) => x == y,
                        _ => false,
                    };
                    if !same {
                        return compare_identifiers(a, b);
                    }
                }
            }
            i += 1;
        }
    }
}

fn ord(o: Ordering) -> i32 {
    match o {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}

fn id_text(i: &Id) -> String {
    match i {
        Id::Num(n) => n.to_string(),
        Id::Str(s) => s.clone(),
    }
}

fn compare_identifiers(a: &Id, b: &Id) -> i32 {
    if let (Id::Num(x), Id::Num(y)) = (a, b) {
        return ord(x.cmp(y));
    }
    let (at, bt) = (id_text(a), id_text(b));
    let (anum, bnum) = (is_digits(&at), is_digits(&bt));
    if anum && bnum {
        // JS converts with `+`, so very long ids lose precision exactly like f64.
        let (x, y): (f64, f64) = (at.parse().unwrap(), bt.parse().unwrap());
        return if x == y { 0 } else if x < y { -1 } else { 1 };
    }
    if anum {
        -1
    } else if bnum {
        1
    } else if at == bt {
        0
    } else if at < bt {
        -1
    } else {
        1
    }
}

// --- Comparator (classes/comparator.js) ------------------------------------

#[derive(Clone, Debug)]
struct Comparator {
    operator: String,
    semver: Option<SemVer>, // None = ANY
    value: String,
}

impl Comparator {
    fn new(comp: &str) -> Result<Comparator, ()> {
        let t = js_trim(comp);
        let comp = re().ws.split(t).collect::<Vec<_>>().join(" ");
        let m = re().comparator.captures(&comp).ok_or(())?;
        let mut operator = m.get(1).map_or("", |x| x.as_str()).to_string();
        if operator == "=" {
            operator.clear();
        }
        let semver = match m.get(2).map(|x| x.as_str()).filter(|s| !s.is_empty()) {
            None => None,
            Some(s) => Some(SemVer::parse(s)?),
        };
        let value = match &semver {
            None => String::new(),
            Some(v) => format!("{operator}{}", v.version),
        };
        Ok(Comparator { operator, semver, value })
    }

    fn test(&self, v: &SemVer) -> bool {
        let Some(s) = &self.semver else { return true };
        let c = v.compare(s);
        match self.operator.as_str() {
            "" | "=" => c == 0,
            ">" => c > 0,
            ">=" => c >= 0,
            "<" => c < 0,
            "<=" => c <= 0,
            _ => unreachable!("regex only yields these operators"),
        }
    }
}

// --- Range (classes/range.js) ----------------------------------------------

fn is_x(id: Option<&str>) -> bool {
    match id {
        None => true,
        Some(s) => s.is_empty() || s == "x" || s == "X" || s == "*",
    }
}

/// `+n + 1` for the values that can still end up in a valid comparator. Anything
/// above MAX_SAFE_INTEGER is rejected later by SemVer, so a sentinel is enough.
fn plus1(n: &str) -> String {
    match (n.len() <= 30).then(|| n.parse::<u128>().ok()).flatten() {
        Some(v) => (v + 1).to_string(),
        None => "9".repeat(40),
    }
}

fn g<'a>(c: &'a Captures, i: usize) -> Option<&'a str> {
    c.get(i).map(|m| m.as_str())
}

fn truthy(s: Option<&str>) -> bool {
    s.is_some_and(|s| !s.is_empty())
}

fn replace_tildes(comp: &str) -> String {
    re().ws
        .split(js_trim(comp))
        .map(replace_tilde)
        .collect::<Vec<_>>()
        .join(" ")
}

fn replace_tilde(comp: &str) -> String {
    re().tilde
        .replace(comp, |c: &Captures| {
            let (mj, mn, p, pr) = (g(c, 1), g(c, 2), g(c, 3), g(c, 4));
            if is_x(mj) {
                String::new()
            } else if is_x(mn) {
                format!(">={}.0.0 <{}.0.0-0", mj.unwrap(), plus1(mj.unwrap()))
            } else if is_x(p) {
                let (a, b) = (mj.unwrap(), mn.unwrap());
                format!(">={a}.{b}.0 <{a}.{}.0-0", plus1(b))
            } else if truthy(pr) {
                let (a, b, cc) = (mj.unwrap(), mn.unwrap(), p.unwrap());
                format!(">={a}.{b}.{cc}-{} <{a}.{}.0-0", pr.unwrap(), plus1(b))
            } else {
                let (a, b, cc) = (mj.unwrap(), mn.unwrap(), p.unwrap());
                format!(">={a}.{b}.{cc} <{a}.{}.0-0", plus1(b))
            }
        })
        .into_owned()
}

fn replace_carets(comp: &str) -> String {
    re().ws
        .split(js_trim(comp))
        .map(replace_caret)
        .collect::<Vec<_>>()
        .join(" ")
}

fn replace_caret(comp: &str) -> String {
    re().caret
        .replace(comp, |c: &Captures| {
            let (mj, mn, p, pr) = (g(c, 1), g(c, 2), g(c, 3), g(c, 4));
            if is_x(mj) {
                return String::new();
            }
            let a = mj.unwrap();
            if is_x(mn) {
                return format!(">={a}.0.0 <{}.0.0-0", plus1(a));
            }
            let b = mn.unwrap();
            if is_x(p) {
                return if a == "0" {
                    format!(">={a}.{b}.0 <{a}.{}.0-0", plus1(b))
                } else {
                    format!(">={a}.{b}.0 <{}.0.0-0", plus1(a))
                };
            }
            let cc = p.unwrap();
            let lower = if truthy(pr) {
                format!(">={a}.{b}.{cc}-{}", pr.unwrap())
            } else {
                format!(">={a}.{b}.{cc}")
            };
            let upper = if a == "0" {
                if b == "0" {
                    format!("<{a}.{b}.{}-0", plus1(cc))
                } else {
                    format!("<{a}.{}.0-0", plus1(b))
                }
            } else {
                format!("<{}.0.0-0", plus1(a))
            };
            format!("{lower} {upper}")
        })
        .into_owned()
}

fn replace_xranges(comp: &str) -> String {
    re().ws
        .split(comp)
        .map(replace_xrange)
        .collect::<Vec<_>>()
        .join(" ")
}

fn replace_xrange(comp: &str) -> String {
    let comp = js_trim(comp);
    re().xrange
        .replace(comp, |c: &Captures| {
            let whole = c.get(0).unwrap().as_str().to_string();
            let mut gtlt = g(c, 1).unwrap_or("").to_string();
            let (mj, mn, p) = (g(c, 2), g(c, 3), g(c, 4));
            // invalidXRangeOrder
            if (is_x(mj) && !is_x(mn)) || (is_x(mn) && truthy(p) && !is_x(p)) {
                return comp.to_string();
            }
            let xm_major = is_x(mj);
            let xm = xm_major || is_x(mn);
            let xp = xm || is_x(p);
            let any_x = xp;
            if gtlt == "=" && any_x {
                gtlt.clear();
            }
            let mut pr = "";
            if xm_major {
                if gtlt == ">" || gtlt == "<" {
                    "<0.0.0-0".to_string()
                } else {
                    "*".to_string()
                }
            } else if !gtlt.is_empty() && any_x {
                let mut a = mj.unwrap().to_string();
                let mut b = if xm { "0".to_string() } else { mn.unwrap().to_string() };
                let mut cc = "0".to_string();
                if gtlt == ">" {
                    gtlt = ">=".into();
                    if xm {
                        a = plus1(&a);
                        b = "0".into();
                        cc = "0".into();
                    } else {
                        b = plus1(&b);
                        cc = "0".into();
                    }
                } else if gtlt == "<=" {
                    gtlt = "<".into();
                    if xm {
                        a = plus1(&a);
                    } else {
                        b = plus1(&b);
                    }
                }
                if gtlt == "<" {
                    pr = "-0";
                }
                format!("{gtlt}{a}.{b}.{cc}{pr}")
            } else if xm {
                let a = mj.unwrap();
                format!(">={a}.0.0 <{}.0.0-0", plus1(a))
            } else if xp {
                let (a, b) = (mj.unwrap(), mn.unwrap());
                format!(">={a}.{b}.0 <{a}.{}.0-0", plus1(b))
            } else {
                whole
            }
        })
        .into_owned()
}

fn hyphen_replace(c: &Captures) -> String {
    let from = g(c, 1).unwrap_or("");
    let (fm_, fm, fp, fpr) = (g(c, 2), g(c, 3), g(c, 4), g(c, 5));
    let to = g(c, 7).unwrap_or("");
    let (tm_, tm, tp, tpr) = (g(c, 8), g(c, 9), g(c, 10), g(c, 11));
    let from = if is_x(fm_) {
        String::new()
    } else if is_x(fm) {
        format!(">={}.0.0", fm_.unwrap())
    } else if is_x(fp) {
        format!(">={}.{}.0", fm_.unwrap(), fm.unwrap())
    } else {
        let _ = fpr;
        format!(">={from}")
    };
    let to = if is_x(tm_) {
        String::new()
    } else if is_x(tm) {
        format!("<{}.0.0-0", plus1(tm_.unwrap()))
    } else if is_x(tp) {
        format!("<{}.{}.0-0", tm_.unwrap(), plus1(tm.unwrap()))
    } else if truthy(tpr) {
        format!("<={}.{}.{}-{}", tm_.unwrap(), tm.unwrap(), tp.unwrap(), tpr.unwrap())
    } else {
        format!("<={to}")
    };
    js_trim(&format!("{from} {to}")).to_string()
}

fn parse_comparator(comp: &str) -> String {
    let comp = re().build.replace(comp, "").into_owned();
    let comp = replace_carets(&comp);
    let comp = replace_tildes(&comp);
    let comp = replace_xranges(&comp);
    // replaceStars
    re().star.replace(js_trim(&comp), "").into_owned()
}

fn parse_range(range: &str) -> Result<Vec<Comparator>, ()> {
    let range = re().build_strip.replace_all(range, "").into_owned();
    let range = re().hyphen.replace(&range, hyphen_replace).into_owned();
    let range = re().comparator_trim.replace_all(&range, "${1}${2}${3}").into_owned();
    let range = re().tilde_trim.replace_all(&range, "${1}~").into_owned();
    let range = re().caret_trim.replace_all(&range, "${1}^").into_owned();

    let joined = range.split(' ').map(parse_comparator).collect::<Vec<_>>().join(" ");
    let list: Vec<String> = re()
        .ws
        .split(&joined)
        .map(|c| re().gte0.replace(js_trim(c), "").into_owned())
        .collect();

    let comparators = list.iter().map(|c| Comparator::new(c)).collect::<Result<Vec<_>, _>>()?;
    let mut map: Vec<(String, Comparator)> = Vec::new();
    for comp in comparators {
        if comp.value == "<0.0.0-0" {
            return Ok(vec![comp]);
        }
        match map.iter_mut().find(|(k, _)| *k == comp.value) {
            Some(slot) => slot.1 = comp,
            None => map.push((comp.value.clone(), comp)),
        }
    }
    if map.len() > 1 {
        map.retain(|(k, _)| !k.is_empty());
    }
    Ok(map.into_iter().map(|(_, c)| c).collect())
}

struct Range {
    set: Vec<Vec<Comparator>>,
}

impl Range {
    fn new(range: &str) -> Result<Range, ()> {
        let raw = re().ws_js_collapse(js_trim(range));
        let mut set: Vec<Vec<Comparator>> = Vec::new();
        for part in raw.split("||") {
            let c = parse_range(js_trim(part))?;
            if !c.is_empty() {
                set.push(c);
            }
        }
        if set.is_empty() {
            return Err(());
        }
        if set.len() > 1 {
            let first = set[0].clone();
            set.retain(|c| c[0].value != "<0.0.0-0");
            if set.is_empty() {
                set = vec![first];
            } else if set.len() > 1 {
                if let Some(any) = set.iter().find(|c| c.len() == 1 && c[0].value.is_empty()) {
                    set = vec![any.clone()];
                }
            }
        }
        Ok(Range { set })
    }

    fn format(&self) -> String {
        self.set
            .iter()
            .map(|comps| {
                comps.iter().map(|c| js_trim(&c.value).to_string()).collect::<Vec<_>>().join(" ")
            })
            .collect::<Vec<_>>()
            .join("||")
    }

    fn test(&self, version: &str) -> bool {
        if version.is_empty() {
            return false;
        }
        let Ok(v) = SemVer::parse(version) else { return false };
        self.set.iter().any(|set| test_set(set, &v))
    }
}

impl Re {
    /// `range.trim().replace(/\s+/g, ' ')`
    fn ws_js_collapse(&self, s: &str) -> String {
        self.ws.replace_all(s, " ").into_owned()
    }
}

fn test_set(set: &[Comparator], v: &SemVer) -> bool {
    if !set.iter().all(|c| c.test(v)) {
        return false;
    }
    if !v.pre.is_empty() {
        for c in set {
            let Some(s) = &c.semver else { continue };
            if !s.pre.is_empty() && s.major == v.major && s.minor == v.minor && s.patch == v.patch {
                return true;
            }
        }
        return false;
    }
    true
}

// --- CLI ------------------------------------------------------------------

fn json(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\u{8}' => o.push_str("\\b"),
            '\u{c}' => o.push_str("\\f"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn run(op: &str, a: Option<&str>, b: Option<&str>) -> String {
    match op {
        "valid" => a
            .and_then(|a| SemVer::parse(a).ok())
            .map_or("null".into(), |v| v.version),
        "cmp" => match (a.map(SemVer::parse), b.map(SemVer::parse)) {
            (Some(Ok(x)), Some(Ok(y))) => x.compare(&y).to_string(),
            _ => "error".into(),
        },
        "sat" => {
            let Some(r) = b.and_then(|b| Range::new(b).ok()) else { return "false".into() };
            a.is_some_and(|a| r.test(a)).to_string()
        }
        "range" => match a.and_then(|a| Range::new(a).ok()) {
            None => "null".into(),
            Some(r) => {
                let f = r.format();
                if f.is_empty() { "*".into() } else { f }
            }
        },
        _ => "unknown-op".into(),
    }
}

fn main() {
    let path = std::env::args().nth(1).expect("input file");
    let bytes = fs::read(path).expect("read input");
    let text = String::from_utf8_lossy(&bytes);
    let mut out = Vec::new();
    for line in text.split('\n') {
        if line.is_empty() {
            continue;
        }
        let mut it = line.split('\t');
        let op = it.next().unwrap_or("");
        let (a, b) = (it.next(), it.next());
        out.push(format!(
            "{op}\t{}\t{}\t=> {}",
            a.map_or("undefined".to_string(), json),
            b.map_or("null".to_string(), json),
            run(op, a, b)
        ));
    }
    println!("{}", out.join("\n"));
}
