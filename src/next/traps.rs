//! What changes in a port from each language: the few behaviours a faithful port gets wrong first.
//! The skill of the language has the long list; these are the ones to keep in mind while reading.

use crate::lang::Lang;

/// What holds for any language.
pub const ANY: &[&str] = &[
    "keep the observable behaviour first, the idioms later: the gate compares behaviour",
    "integer width and overflow, string encoding and ordering of maps or sets",
];

pub fn of(lang: Lang) -> &'static [&'static str] {
    match lang {
        Lang::Python => &[
            "ints never overflow, `//` floors and `%` takes the sign of the divisor",
            "`round` is half-to-even; `str(float)` is the shortest text that round-trips",
            "`str` indexes by code point, Rust by byte; dicts keep insertion order",
            "an empty list, dict or string is false; exceptions carry the message that is printed",
        ],
        Lang::C | Lang::Cpp => &[
            "signed overflow, shifts and uninitialised reads are undefined: decide what the program means",
            "`char` signedness and integer promotion; strings end in NUL, `&str` does not",
            "`printf` rounding and `%g` differ from `format!`; stdout buffering changes interleaving",
            "global and static state becomes a struct that is passed around",
        ],
        Lang::JavaScript | Lang::TypeScript => &[
            "numbers are all `f64`: `42` prints as `42`, big ids lose digits",
            "`sort()` compares as text; object keys that are integers come first",
            "string length counts UTF-16 units; `undefined` and `null` are two values",
            "`==` coerces, and a rejected promise is an exit code",
        ],
        Lang::Go => &[
            "integers wrap on overflow; slices share memory and `append` may or may not copy",
            "map iteration order is random: sort where output depends on it",
            "`nil` interfaces and errors; goroutines and channels need a plan, not a transliteration",
        ],
        Lang::Java | Lang::Kotlin | Lang::Scala => &[
            "integers wrap; `char` and `String` are UTF-16; `HashMap` order is not insertion order",
            "`null` and checked exceptions become `Option` and `Result`: decide each by what callers see",
            "equals/hashCode semantics and floating-point `toString` differ",
        ],
        _ => ANY,
    }
}
