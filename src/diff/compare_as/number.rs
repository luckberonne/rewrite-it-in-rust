//! JSON numbers as they were written. An `f64` would take `9007199254740993` for
//! `9007199254740992`, and `1e999` for infinity.

/// The exact value of a number, and whether it is an integer.
///
/// `1` and `1.0` are not the same here: a program that reads them gets an `int` and a `float`, or an
/// error where it expects the other one. `1e16`, `1e+16` and `1.0E16` are the same.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Decimal {
    integer: bool,
    /// Zero has a sign too: `-0.0` is not `0.0`.
    negative: bool,
    /// Without zeros at either end. Empty: zero.
    digits: Vec<u8>,
    /// The value is `digits` times ten to this.
    exponent: i64,
}

impl Decimal {
    /// `None` when the exponent does not fit in 64 bits: then only the text can be compared.
    pub(super) fn of(raw: &[u8]) -> Option<Self> {
        let (negative, rest) = match raw.strip_prefix(b"-") {
            Some(rest) => (true, rest),
            None => (false, raw),
        };
        let mark = rest.iter().position(|b| matches!(b, b'e' | b'E'));
        let (mantissa, exponent) = rest.split_at(mark.unwrap_or(rest.len()));
        let point = mantissa.iter().position(|b| *b == b'.');
        let (whole, fraction) = mantissa.split_at(point.unwrap_or(mantissa.len()));
        let fraction = fraction.strip_prefix(b".").unwrap_or(fraction);
        let mut power = match exponent.get(1..) {
            Some(text) => std::str::from_utf8(text).ok()?.parse::<i64>().ok()?,
            None => 0,
        };
        let mut digits: Vec<u8> = whole
            .iter()
            .chain(fraction)
            .copied()
            .skip_while(|d| *d == b'0')
            .collect();
        power = power.checked_sub(i64::try_from(fraction.len()).ok()?)?;
        while digits.last() == Some(&b'0') {
            digits.pop();
            power = power.checked_add(1)?;
        }
        Some(Decimal {
            integer: mark.is_none() && point.is_none(),
            negative,
            exponent: if digits.is_empty() { 0 } else { power },
            digits,
        })
    }

    /// The same text for every spelling of the same number.
    pub(super) fn text(&self) -> Vec<u8> {
        let mut text = vec![if self.integer { b'i' } else { b'd' }];
        text.push(if self.negative { b'-' } else { b'+' });
        text.extend_from_slice(&self.digits);
        text.extend_from_slice(format!("e{}", self.exponent).as_bytes());
        text
    }
}

/// The same number, whatever its spelling.
pub(super) fn same(a: &[u8], b: &[u8]) -> bool {
    a == b
        || match (Decimal::of(a), Decimal::of(b)) {
            (Some(a), Some(b)) => a == b,
            _ => false,
        }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn equal(a: &str, b: &str) -> bool {
        same(a.as_bytes(), b.as_bytes())
    }

    #[test]
    fn the_spelling_does_not_matter() {
        for (a, b) in [
            ("1e16", "1e+16"),
            ("1e16", "1.0E16"),
            ("1.50", "1.5"),
            ("0.001", "1e-3"),
            ("0.0", "0e5"),
            ("120.0", "1.2e2"),
            ("1e999", "10e998"),
        ] {
            assert!(equal(a, b), "{a} {b}");
        }
    }

    #[test]
    fn different_numbers_stay_different() {
        for (a, b) in [
            ("9007199254740992", "9007199254740993"),
            ("0.1", "0.10000000000000000555"),
            ("1e999", "1e998"),
            ("1", "1.0"),
            ("100", "1e2"),
            ("0", "-0"),
            ("0.0", "-0.0"),
            ("1.2", "12.0"),
            // Out of reach for the exponent, so the text decides.
            ("1e99999999999999999999", "1e+99999999999999999999"),
        ] {
            assert!(!equal(a, b), "{a} {b}");
        }
        assert!(equal("1e99999999999999999999", "1e99999999999999999999"));
    }
}
