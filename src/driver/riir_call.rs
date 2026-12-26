//! Call one function of this crate and print what it gives, for `cargo riir diff`.
//!
//! Printed by `cargo riir driver rust`, for a port that the original's language does not load. The
//! original runs under `riir_call.py` or `riir_call.mjs` (`cargo riir driver python` or `javascript`),
//! and this file prints the same text for the same value. Keep it in drivers/riir_call.rs:
//!
//! ```toml
//! # Cargo.toml
//! [[bin]]
//! name = "riir_call"
//! path = "drivers/riir_call.rs"
//!
//! # riir.toml
//! [diff]
//! old = "python3 drivers/riir_call.py slug"
//! new = "target/release/riir_call"
//! [[diff.case]]
//! name = "slugify"
//! stdin = "corpus/a.txt"
//! args = "slugify --kwargs '{\"sep\": \"_\"}'"
//! ```
//!
//! Only `STYLE`, `call` and the `impl`s next to it are yours. Keep them free of logic: what they
//! correct or leave out, the input that they ignore too, is a difference that nobody sees. `cargo riir
//! guard` tells of any change to this file after the pin. An argument that `call` does not read stops
//! the program with SIGABRT, and so does a function that is not there: a crash never is a match.
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::{Read, Write};

/// The language of the original: how its driver writes a value.
const STYLE: Style = Style::Python;

/// One arm for each function of the contract. With `--then WHAT`, the name is `function --then WHAT`.
fn call(name: &str, input: Input, args: &mut Args) -> Option<Answer> {
    let _ = (&input, &args);
    Some(match name {
        "example" => Answer::returns(input.text()),
        // "slugify" => {
        //     let sep = args.named("sep").map_or("-".to_owned(), Json::text);
        //     Answer::from_result(my_crate::slugify(&input.text(), &sep))
        // }
        // "count" => Answer::returns(my_crate::count(&input.text())),
        _ => return None,
    })
}

// An error is the exception that the original gives, by its name there:
//
// impl From<my_crate::Error> for Raised {
//     fn from(e: my_crate::Error) -> Raised {
//         Raised::new("SlugError", "ValueError", e.to_string())
//     }
// }
//
// An object is the name of its class and its public attributes:
//
// impl Show for my_crate::Stats {
//     fn value(&self) -> Value {
//         Value::object("Stats", [("words", self.words.value()), ("chars", self.chars.value())])
//     }
// }

// ---- What follows is the same in every project. ----

#[derive(Clone, Copy, PartialEq, Eq)]
enum Style {
    Python,
    JavaScript,
}

/// What a function gives, in the terms of the original's language.
#[derive(Clone, Debug)]
enum Value {
    /// `None`, or `null`.
    None,
    /// JavaScript only.
    Undefined,
    Bool(bool),
    Int(i128),
    /// JavaScript only.
    BigInt(i128),
    Float(f64),
    Text(String),
    /// `bytes`, or a `Buffer`.
    Bytes(Vec<u8>),
    List(Vec<Value>),
    /// A list in JavaScript.
    Tuple(Vec<Value>),
    /// A `dict`, or a plain object, in its order.
    Dict(Vec<(Value, Value)>),
    /// A `Map`: JavaScript only.
    Map(Vec<(Value, Value)>),
    /// In JavaScript, in its order.
    Set(Vec<Value>),
    Iterator(Vec<Value>),
    /// The member of an enum of Python, such as `Color.RED`, and its value.
    Member(String, Box<Value>),
    /// The name of a class, and its public attributes.
    Object(String, Vec<(String, Value)>),
}

impl Value {
    fn object<const N: usize>(name: &str, fields: [(&str, Value); N]) -> Value {
        Value::Object(name.to_owned(), owned(fields))
    }
}

fn owned<const N: usize>(fields: [(&str, Value); N]) -> Vec<(String, Value)> {
    fields.map(|(n, v)| (n.to_owned(), v)).into()
}

/// There is none for `HashMap` and `HashSet` on purpose: their order changes at each run, and the
/// one of the original can be seen. For bytes, use `Value::Bytes`.
trait Show {
    fn value(&self) -> Value;
}

macro_rules! show_int {
    ($($t:ty)*) => {$(
        impl Show for $t {
            fn value(&self) -> Value {
                Value::Int(i128::try_from(*self).unwrap_or_else(|_| stop("an integer over 128 bits")))
            }
        }
    )*};
}
show_int!(i8 i16 i32 i64 i128 isize u8 u16 u32 u64 u128 usize);

macro_rules! show_tuple {
    ($($t:ident $n:tt),*) => {
        impl<$($t: Show),*> Show for ($($t,)*) {
            fn value(&self) -> Value {
                Value::Tuple(vec![$(self.$n.value()),*])
            }
        }
    };
}
show_tuple!(A 0);
show_tuple!(A 0, B 1);
show_tuple!(A 0, B 1, C 2);
show_tuple!(A 0, B 1, C 2, D 3);
show_tuple!(A 0, B 1, C 2, D 3, E 4);
show_tuple!(A 0, B 1, C 2, D 3, E 4, F 5);

impl Show for Value {
    fn value(&self) -> Value {
        self.clone()
    }
}

/// What a function without a result gives.
impl Show for () {
    fn value(&self) -> Value {
        match STYLE {
            Style::Python => Value::None,
            Style::JavaScript => Value::Undefined,
        }
    }
}

impl Show for bool {
    fn value(&self) -> Value {
        Value::Bool(*self)
    }
}

impl Show for f64 {
    fn value(&self) -> Value {
        Value::Float(*self)
    }
}

impl Show for f32 {
    fn value(&self) -> Value {
        Value::Float((*self).into())
    }
}

impl Show for char {
    fn value(&self) -> Value {
        Value::Text(self.to_string())
    }
}

impl Show for str {
    fn value(&self) -> Value {
        Value::Text(self.to_owned())
    }
}

impl Show for String {
    fn value(&self) -> Value {
        Value::Text(self.clone())
    }
}

impl<T: Show + ?Sized> Show for &T {
    fn value(&self) -> Value {
        (**self).value()
    }
}

impl<T: Show + ?Sized> Show for Box<T> {
    fn value(&self) -> Value {
        (**self).value()
    }
}

impl<T: Show + ?Sized + ToOwned> Show for std::borrow::Cow<'_, T> {
    fn value(&self) -> Value {
        (**self).value()
    }
}

impl<T: Show> Show for Option<T> {
    fn value(&self) -> Value {
        self.as_ref().map_or(Value::None, Show::value)
    }
}

impl<T: Show> Show for [T] {
    fn value(&self) -> Value {
        Value::List(self.iter().map(Show::value).collect())
    }
}

impl<T: Show> Show for Vec<T> {
    fn value(&self) -> Value {
        self.as_slice().value()
    }
}

impl<T: Show, const N: usize> Show for [T; N] {
    fn value(&self) -> Value {
        self.as_slice().value()
    }
}

impl<T: Show> Show for BTreeSet<T> {
    fn value(&self) -> Value {
        Value::Set(self.iter().map(Show::value).collect())
    }
}

impl<K: Show, V: Show> Show for BTreeMap<K, V> {
    fn value(&self) -> Value {
        Value::Dict(self.iter().map(|(k, v)| (k.value(), v.value())).collect())
    }
}

/// An exception of the original.
#[derive(Clone, Debug)]
struct Raised {
    kind: String,
    base: String,
    message: String,
    fields: Vec<(String, Value)>,
}

impl Raised {
    /// The name of its class, the first class of the language that it extends (the same name when it
    /// is one of those) and its message.
    fn new(kind: &str, base: &str, message: impl Into<String>) -> Raised {
        Raised {
            kind: kind.to_owned(),
            base: base.to_owned(),
            message: message.into(),
            fields: Vec::new(),
        }
    }

    /// Its other public attributes. In Python, `args` is one when it is not just the message.
    fn with<const N: usize>(mut self, fields: [(&str, Value); N]) -> Raised {
        self.fields = owned(fields);
        self
    }
}

struct Answer {
    result: Result<Value, Raised>,
    promise: bool,
    changed: Option<Value>,
}

impl Answer {
    fn returns(value: impl Show) -> Answer {
        Answer {
            result: Ok(value.value()),
            promise: false,
            changed: None,
        }
    }

    fn from_result<T: Show, E: Into<Raised>>(result: Result<T, E>) -> Answer {
        match result {
            Ok(value) => Answer::returns(value),
            Err(e) => Answer {
                result: Err(e.into()),
                promise: false,
                changed: None,
            },
        }
    }

    /// The original is an `async function`.
    fn promise(mut self) -> Answer {
        self.promise = true;
        self
    }

    /// The function changed its arguments, as the driver of the original shows them: a list of them
    /// in JavaScript, and `[[arguments], {named ones}]` in Python.
    fn changed(mut self, arguments: Value) -> Answer {
        self.changed = Some(arguments);
        self
    }

    fn text(self) -> String {
        let mut p = Printer(Vec::new());
        let (gives, fails) = match STYLE {
            Style::Python => ("returns ", "raises "),
            Style::JavaScript => ("returns ", "throws "),
        };
        let start = if self.promise { "a promise that " } else { "" };
        match self.result {
            Ok(value) => p.show(&value, 0, &format!("{start}{gives}"), ""),
            Err(e) => p.raised(&e, &format!("{start}{fails}")),
        }
        if let Some(arguments) = self.changed {
            p.show(&arguments, 0, "and changed its arguments to ", "");
        }
        p.0.join("\n")
    }
}

struct Printer(Vec<String>);

impl Printer {
    fn line(&mut self, depth: usize, text: &str) {
        self.0.push(format!("{}{text}", "  ".repeat(depth)));
    }

    fn items(&mut self, items: &[Value], depth: usize, start: &str, end: &str) {
        self.line(depth, start);
        for x in items {
            self.show(x, depth + 1, "", ",");
        }
        self.line(depth, end);
    }

    /// The attributes of an exception. The driver of Python leaves out those that are `None`.
    fn extra(&mut self, fields: &[(String, Value)]) {
        let none = |v: &Value| STYLE == Style::Python && matches!(v, Value::None);
        let kept: Vec<_> = fields.iter().filter(|f| !none(&f.1)).cloned().collect();
        self.fields(&kept, 1);
    }

    fn fields(&mut self, fields: &[(String, Value)], depth: usize) {
        let mut fields: Vec<_> = fields.iter().collect();
        fields.sort_by(|a, b| a.0.cmp(&b.0));
        for (n, x) in fields {
            self.show(x, depth, &format!("{n} = "), ",");
        }
    }

    fn show(&mut self, v: &Value, depth: usize, before: &str, after: &str) {
        let python = STYLE == Style::Python;
        if let Some(atom) = atom(v) {
            return self.line(depth, &format!("{before}{atom}{after}"));
        }
        match v {
            Value::Tuple(items) if python => {
                self.items(items, depth, &format!("{before}("), &format!("){after}"));
            }
            Value::List(items) | Value::Tuple(items) => {
                self.items(items, depth, &format!("{before}["), &format!("]{after}"));
            }
            Value::Iterator(items) => {
                let start = format!("{before}iterator [");
                self.items(items, depth, &start, &format!("]{after}"));
            }
            Value::Set(items) if python => {
                let mut parts: Vec<Vec<String>> = Vec::new();
                for x in items {
                    let mut one = Printer(Vec::new());
                    one.show(x, depth + 1, "", ",");
                    parts.push(one.0);
                }
                parts.sort();
                self.line(depth, &format!("{before}set {{"));
                self.0.extend(parts.into_iter().flatten());
                self.line(depth, &format!("}}{after}"));
            }
            Value::Set(items) => {
                let start = format!("{before}Set {{");
                self.items(items, depth, &start, &format!("}}{after}"));
            }
            Value::Dict(items) => {
                self.line(depth, &format!("{before}{{"));
                let mut items: Vec<_> = items.iter().collect();
                if !python {
                    // JavaScript puts the keys that are an index first, whatever the order.
                    items.sort_by_key(|(k, _)| index(k).unwrap_or(u32::MAX));
                }
                for (k, x) in items {
                    self.entry(k, x, depth + 1);
                }
                self.line(depth, &format!("}}{after}"));
            }
            Value::Map(items) => {
                self.line(depth, &format!("{before}Map {{"));
                for (k, x) in items {
                    self.show(k, depth + 1, "key ", ":");
                    self.show(x, depth + 1, "", ",");
                }
                self.line(depth, &format!("}}{after}"));
            }
            Value::Member(name, x) => self.show(x, depth, &format!("{before}{name} = "), after),
            Value::Object(name, fields) => {
                if fields.is_empty() {
                    stop(&format!("`{name}` has no public attribute to compare"));
                }
                self.line(depth, &format!("{before}{name} {{"));
                self.fields(fields, depth + 1);
                self.line(depth, &format!("}}{after}"));
            }
            _ => stop("a value that this program does not know"),
        }
    }

    fn entry(&mut self, k: &Value, x: &Value, depth: usize) {
        match (STYLE, k, atom(k)) {
            (Style::Python, _, Some(key)) => self.show(x, depth, &format!("{key}: "), ","),
            (Style::Python, _, None) => {
                self.show(k, depth, "key ", ":");
                self.show(x, depth, "", ",");
            }
            (Style::JavaScript, Value::Text(_), Some(key)) => {
                self.show(x, depth, &format!("{key}: "), ",");
            }
            (Style::JavaScript, _, Some(key)) => {
                self.show(x, depth, &format!("{}: ", quoted(&key)), ",");
            }
            (Style::JavaScript, _, None) => {
                stop("the key of a plain object is text: use Value::Map")
            }
        }
    }

    fn raised(&mut self, e: &Raised, before: &str) {
        let (word, extends) = match STYLE {
            Style::Python => ("", e.base != e.kind),
            Style::JavaScript => ("error ", e.base != e.kind),
        };
        let extends = if extends {
            format!(" (a {})", e.base)
        } else {
            String::new()
        };
        let said = quoted(&e.message);
        self.line(0, &format!("{before}{word}{}{extends}: {said}", e.kind));
        // The drivers write this one before the others.
        let first = if STYLE == Style::Python {
            "args"
        } else {
            "name"
        };
        let (first, rest): (Vec<_>, Vec<_>) = e.fields.iter().cloned().partition(|f| f.0 == first);
        self.extra(&first);
        self.extra(&rest);
    }
}

fn index(key: &Value) -> Option<u32> {
    let text = match key {
        Value::Text(t) => t.clone(),
        Value::Int(n) => n.to_string(),
        _ => return None,
    };
    let n: u32 = text.parse().ok()?;
    (n < u32::MAX && n.to_string() == text).then_some(n)
}

/// What takes one line.
fn atom(v: &Value) -> Option<String> {
    let python = STYLE == Style::Python;
    Some(match v {
        Value::None => if python { "None" } else { "null" }.to_owned(),
        Value::Undefined if !python => "undefined".to_owned(),
        Value::Bool(b) if python => if *b { "True" } else { "False" }.to_owned(),
        Value::Bool(b) => b.to_string(),
        // A large one is written as a number of JavaScript, if it is one.
        Value::Int(n) if !python && *n != i128::MAX && (*n as f64) as i128 == *n => {
            float(*n as f64)
        }
        Value::Int(n) => n.to_string(),
        Value::BigInt(n) if !python => format!("{n}n"),
        Value::Float(n) => float(*n),
        Value::Text(t) => quoted(t),
        Value::Bytes(b) if python => bytes(b),
        Value::Bytes(b) => {
            let hex: String = b.iter().map(|b| format!("{b:02x}")).collect();
            format!("Buffer <{hex}>")
        }
        _ => return None,
    })
}

/// As JSON, and what is not ASCII as it is.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if c < ' ' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The `repr` of Python.
fn bytes(data: &[u8]) -> String {
    let quote = if data.contains(&b'\'') && !data.contains(&b'"') {
        '"'
    } else {
        '\''
    };
    let mut out = format!("b{quote}");
    for &b in data {
        match b {
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            b'\t' => out.push_str("\\t"),
            b if char::from(b) == quote => out.push_str(&format!("\\{quote}")),
            b' '..=b'~' => out.push(b.into()),
            b => out.push_str(&format!("\\x{b:02x}")),
        }
    }
    out.push(quote);
    out
}

/// The shortest text that gives the number back, as each language writes it.
fn float(n: f64) -> String {
    let python = STYLE == Style::Python;
    if n.is_nan() {
        return if python { "nan" } else { "NaN" }.to_owned();
    }
    let sign = if n.is_sign_negative() { "-" } else { "" };
    if n.is_infinite() {
        return format!("{sign}{}", if python { "inf" } else { "Infinity" });
    }
    if n == 0.0 {
        return format!("{sign}{}", if python { "0.0" } else { "0" });
    }
    let short = format!("{:e}", n.abs());
    // Halfway between two that are as short, the others take the even one.
    let places = short.find('e').map_or(0, |e| e.saturating_sub(2));
    let even = format!("{:.places$e}", n.abs());
    let short = if even.parse() == Ok(n.abs()) {
        even
    } else {
        short
    };
    let (digits, power) = short.split_once('e').unwrap_or((&short, "0"));
    let digits = digits.replace('.', "");
    let power: i32 = power.parse().unwrap_or(0);
    let (least, most) = if python { (-4, 16) } else { (-6, 21) };
    if power < least || power >= most {
        let dot = if digits.len() > 1 { "." } else { "" };
        let mark = if power < 0 { '-' } else { '+' };
        let width = if python { 2 } else { 1 };
        let power = power.abs();
        return format!(
            "{sign}{}{dot}{}e{mark}{power:0width$}",
            &digits[..1],
            &digits[1..]
        );
    }
    if power < 0 {
        let zeros = "0".repeat(power.unsigned_abs() as usize - 1);
        return format!("{sign}0.{zeros}{digits}");
    }
    let whole = power as usize + 1;
    if digits.len() > whole {
        return format!("{sign}{}.{}", &digits[..whole], &digits[whole..]);
    }
    let zeros = "0".repeat(whole - digits.len());
    format!("{sign}{digits}{zeros}{}", if python { ".0" } else { "" })
}

/// Not an answer, and two of these must not pass for a match: a crash never does.
fn stop(why: &str) -> ! {
    eprintln!("riir_call.rs: {why}");
    std::process::abort()
}

/// The input is no call: both sides refuse it alike.
fn not_a_call(why: &str) -> ! {
    eprintln!("riir_call.rs: {why}");
    std::process::exit(2)
}

/// The first argument, unless the call takes it from JSON or takes none.
struct Input(Option<Vec<u8>>);

impl Input {
    /// What is not UTF-8 is replaced, as the other drivers do.
    fn text(self) -> String {
        String::from_utf8_lossy(&self.bytes()).into_owned()
    }

    fn bytes(self) -> Vec<u8> {
        self.0
            .unwrap_or_else(|| stop("there is no input: with --json, use args.next()"))
    }
}

/// The arguments after the input.
struct Args {
    list: VecDeque<Json>,
    named: Vec<(String, Json)>,
}

impl Args {
    fn next(&mut self) -> Option<Json> {
        self.list.pop_front()
    }

    fn named(&mut self, name: &str) -> Option<Json> {
        let at = self.named.iter().position(|(n, _)| n == name)?;
        Some(self.named.remove(at).1)
    }

    /// The next argument is an object of options: its fields are read with `named`.
    fn options(&mut self) {
        match self.next() {
            Some(Json::Object(fields)) => self.named.extend(fields),
            None => {}
            Some(_) => stop("the options are not an object"),
        }
    }

    fn check_all_read(&self) {
        if !self.list.is_empty() {
            stop(&format!(
                "`call` left {} argument(s) without reading",
                self.list.len()
            ));
        }
        if let Some((name, _)) = self.named.first() {
            stop(&format!("`call` did not read the argument `{name}`"));
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Int(i128),
    Float(f64),
    Text(String),
    List(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    fn text(self) -> String {
        match self {
            Json::Text(t) => t,
            other => stop(&format!("{other:?} is not text")),
        }
    }

    fn flag(self) -> bool {
        match self {
            Json::Bool(b) => b,
            other => stop(&format!("{other:?} is not a boolean")),
        }
    }

    /// An integer that fits in the type.
    fn int<T: TryFrom<i128>>(self) -> T {
        match self {
            Json::Int(n) => T::try_from(n).unwrap_or_else(|_| stop(&format!("{n} does not fit"))),
            other => stop(&format!("{other:?} is not an integer")),
        }
    }

    fn number(self) -> f64 {
        match self {
            Json::Int(n) => n as f64,
            Json::Float(n) => n,
            other => stop(&format!("{other:?} is not a number")),
        }
    }

    fn list(self) -> Vec<Json> {
        match self {
            Json::List(all) => all,
            other => stop(&format!("{other:?} is not a list")),
        }
    }

    /// `null` as nothing.
    fn some(self) -> Option<Json> {
        (self != Json::Null).then_some(self)
    }

    fn parse(text: &str) -> Result<Json, String> {
        let (value, half) = Json::read(text)?;
        if half {
            stop(HALF);
        }
        Ok(value)
    }

    /// Also whether it had half a surrogate pair, which matters once it is known to be a call.
    fn read(text: &str) -> Result<(Json, bool), String> {
        let mut reader = Reader {
            left: text,
            depth: 0,
            half: false,
        };
        let value = reader.value()?;
        reader.blanks();
        if reader.left.is_empty() {
            Ok((value, reader.half))
        } else {
            Err("more than one value".to_owned())
        }
    }
}

const HALF: &str = "JSON with half a surrogate pair, which is no text in Rust";

struct Reader<'a> {
    left: &'a str,
    depth: usize,
    /// It had half a surrogate pair.
    half: bool,
}

impl Reader<'_> {
    fn blanks(&mut self) {
        self.left = self.left.trim_start_matches([' ', '\t', '\n', '\r']);
    }

    fn eat(&mut self, what: &str) -> bool {
        self.blanks();
        match self.left.strip_prefix(what) {
            Some(rest) => {
                self.left = rest;
                true
            }
            None => false,
        }
    }

    fn value(&mut self) -> Result<Json, String> {
        self.depth += 1;
        if self.depth > 500 {
            stop("JSON nested too deep for this program");
        }
        let value = self.one()?;
        self.depth -= 1;
        Ok(value)
    }

    fn one(&mut self) -> Result<Json, String> {
        for (word, value) in [
            ("null", Json::Null),
            ("true", Json::Bool(true)),
            ("false", Json::Bool(false)),
        ] {
            if self.eat(word) {
                return Ok(value);
            }
        }
        if STYLE == Style::Python {
            // The parser of Python takes these.
            for (word, n) in [
                ("NaN", f64::NAN),
                ("Infinity", f64::INFINITY),
                ("-Infinity", f64::NEG_INFINITY),
            ] {
                if self.eat(word) {
                    return Ok(Json::Float(n));
                }
            }
        }
        if self.eat("[") {
            let mut all = Vec::new();
            if self.eat("]") {
                return Ok(Json::List(all));
            }
            loop {
                all.push(self.value()?);
                if self.eat("]") {
                    return Ok(Json::List(all));
                }
                if !self.eat(",") {
                    return Err("a list without its end".to_owned());
                }
            }
        }
        if self.eat("{") {
            let mut all: Vec<(String, Json)> = Vec::new();
            if self.eat("}") {
                return Ok(Json::Object(all));
            }
            loop {
                if !self.eat("\"") {
                    return Err("a key that is not text".to_owned());
                }
                let key = self.text()?;
                if !self.eat(":") {
                    return Err("a key without a value".to_owned());
                }
                let value = self.value()?;
                // The last one counts, in the place of the first.
                match all.iter_mut().find(|(k, _)| *k == key) {
                    Some(old) => old.1 = value,
                    None => all.push((key, value)),
                }
                if self.eat("}") {
                    return Ok(Json::Object(all));
                }
                if !self.eat(",") {
                    return Err("an object without its end".to_owned());
                }
            }
        }
        if self.eat("\"") {
            return self.text().map(Json::Text);
        }
        self.number()
    }

    /// After the first quote.
    fn text(&mut self) -> Result<String, String> {
        let mut out = String::new();
        let mut chars = self.left.chars();
        loop {
            match chars.next().ok_or("text without its end")? {
                '"' => break,
                '\\' => out.push(match chars.next().ok_or("text without its end")? {
                    c @ ('"' | '\\' | '/') => c,
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    'b' => '\u{8}',
                    'f' => '\u{c}',
                    'u' => {
                        let mut unit = || {
                            let mut n = 0;
                            for _ in 0..4 {
                                let digit = chars.next().and_then(|c| c.to_digit(16));
                                n = n * 16 + digit.ok_or("a wrong \\u")?;
                            }
                            Ok::<u32, String>(n)
                        };
                        let first = unit()?;
                        let code = if (0xD800..0xDC00).contains(&first) {
                            let (mut ahead, mut second) = (chars.clone(), 0);
                            if ahead.next() == Some('\\') && ahead.next() == Some('u') {
                                chars = ahead;
                                for _ in 0..4 {
                                    let digit = chars.next().and_then(|c| c.to_digit(16));
                                    second = second * 16 + digit.ok_or("a wrong \\u")?;
                                }
                            }
                            if (0xDC00..0xE000).contains(&second) {
                                0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00)
                            } else {
                                first
                            }
                        } else {
                            first
                        };
                        char::from_u32(code).unwrap_or_else(|| {
                            self.half = true;
                            char::REPLACEMENT_CHARACTER
                        })
                    }
                    _ => return Err("an unknown escape".to_owned()),
                }),
                c if c < ' ' => return Err("a control character in text".to_owned()),
                c => out.push(c),
            }
        }
        self.left = chars.as_str();
        Ok(out)
    }

    fn number(&mut self) -> Result<Json, String> {
        self.blanks();
        let all = self.left.as_bytes();
        let digits = |mut at: usize| {
            while all.get(at).is_some_and(u8::is_ascii_digit) {
                at += 1;
            }
            at
        };
        let start = usize::from(all.first() == Some(&b'-'));
        // No digit follows a zero at the start.
        let mut end = if all.get(start) == Some(&b'0') {
            start + 1
        } else {
            digits(start)
        };
        if end == start {
            return Err("a value was expected".to_owned());
        }
        let mut whole = true;
        if all.get(end) == Some(&b'.') && digits(end + 1) > end + 1 {
            end = digits(end + 1);
            whole = false;
        }
        if matches!(all.get(end), Some(b'e' | b'E')) {
            let sign = usize::from(matches!(all.get(end + 1), Some(b'+' | b'-')));
            if digits(end + 1 + sign) > end + 1 + sign {
                end = digits(end + 1 + sign);
                whole = false;
            }
        }
        let (text, rest) = self.left.split_at(end);
        self.left = rest;
        if STYLE == Style::JavaScript {
            // One kind of number, where 1.0 is 1.
            let n: f64 = text.parse().map_err(|_| "a wrong number".to_owned())?;
            let whole = n.fract() == 0.0 && n.abs() < 1e21 && !(n == 0.0 && n.is_sign_negative());
            return Ok(if whole {
                Json::Int(n as i128)
            } else {
                Json::Float(n)
            });
        }
        if whole && text != "-0" {
            let n = text
                .parse()
                .unwrap_or_else(|_| stop("an integer over 128 bits"));
            return Ok(Json::Int(n));
        }
        if text == "-0" {
            return Ok(Json::Int(0));
        }
        text.parse()
            .map(Json::Float)
            .map_err(|_| "a wrong number".to_owned())
    }
}

/// The options are those of the other drivers, since a case gives the same ones to both sides.
fn main() {
    let mut words = std::env::args().skip(1);
    let (mut name, mut how, mut then) = (None, None, String::new());
    let (mut list, mut named) = ("[]".to_owned(), "{}".to_owned());
    while let Some(word) = words.next() {
        let (word, mut given) = match word.split_once('=') {
            Some((w, v)) if w.starts_with("--") => (w.to_owned(), Some(v.to_owned())),
            _ => (word, None),
        };
        let mut value = || {
            given
                .take()
                .or_else(|| words.next())
                .unwrap_or_else(|| stop(&format!("{word} without a value")))
        };
        match word.as_str() {
            "--bytes" | "--lines" | "--json" | "--no-input" if how.is_none() => how = Some(word),
            "--args" => list = value(),
            "--kwargs" => named = value(),
            "--then" => then += &format!(" --then {}", value()),
            // About how the driver of the original shows a value or calls a class.
            "--attributes" | "--new" => {}
            _ if word.starts_with('-') || name.is_some() => {
                stop(&format!("unknown argument {word}"))
            }
            _ => name = Some(word),
        }
    }
    let Some(name) = name else {
        stop("it takes the name of a function");
    };
    let name = name + &then;
    let list = match Json::parse(&list) {
        Ok(Json::List(all)) => all,
        _ => stop("--args is a JSON list"),
    };
    let named = match Json::parse(&named) {
        Ok(Json::Object(all)) => all,
        _ => stop("--kwargs is a JSON object"),
    };
    let how = how.unwrap_or_default();
    let mut data = Vec::new();
    if how != "--no-input" {
        let read = std::io::stdin().read_to_end(&mut data);
        read.unwrap_or_else(|e| stop(&format!("cannot read the input: {e}")));
    }
    match how.as_str() {
        "--lines" => {
            let text = String::from_utf8_lossy(&data);
            let mut lines: Vec<&str> = text.split('\n').collect();
            if lines.last() == Some(&"") {
                lines.pop();
            }
            for line in lines {
                answer(&name, Input(Some(line.into())), list.clone(), named.clone());
            }
        }
        "--json" => {
            let (mut first, more) = given(&String::from_utf8_lossy(&data));
            first.extend(list);
            let mut all = named;
            for (k, v) in more {
                all.retain(|(n, _)| *n != k);
                all.push((k, v));
            }
            answer(&name, Input(None), first, all);
        }
        "--no-input" => answer(&name, Input(None), list, named),
        _ => answer(&name, Input(Some(data)), list, named),
    }
}

/// The arguments that the input gives with `--json`.
fn given(text: &str) -> (Vec<Json>, Vec<(String, Json)>) {
    let (mut list, mut named) = (Vec::new(), Vec::new());
    let (value, half) = match Json::read(text) {
        Ok(read) => read,
        Err(e) => not_a_call(&format!("the input is not JSON: {e}")),
    };
    match value {
        Json::List(all) => list = all,
        Json::Object(fields) => {
            if fields.is_empty() && STYLE == Style::JavaScript {
                not_a_call("the input is not the arguments of a call");
            }
            for (key, value) in fields {
                match (key.as_str(), value) {
                    ("args", Json::List(all)) => list = all,
                    ("kwargs", Json::Object(all)) if STYLE == Style::Python => named = all,
                    _ => not_a_call("the input is not the arguments of a call"),
                }
            }
        }
        _ => not_a_call("the input is not the arguments of a call"),
    }
    if half {
        stop(HALF);
    }
    (list, named)
}

fn answer(name: &str, input: Input, list: Vec<Json>, named: Vec<(String, Json)>) {
    let mut args = Args {
        list: list.into(),
        named,
    };
    let Some(answer) = call(name, input, &mut args) else {
        stop(&format!("`call` has no `{name}`"));
    };
    args.check_all_read();
    if let Err(e) = writeln!(std::io::stdout(), "{}", answer.text()) {
        stop(&format!("cannot write the answer: {e}"));
    }
}
