// SPDX-License-Identifier: MPL-2.0
//! The C number formats and parsers the mod's files and menus were made with (`%g`, `strtod`), so that
//! thief_mousefix.cfg, the menu pages and the values handed to the game stay as 3.x wrote them.

/// C's `%g`: six significant digits, trailing zeros dropped, exponent form below 1e-4 and from 1e6.
#[must_use]
pub fn g(v: f64) -> String {
    if v.is_nan() {
        return "nan".into();
    }
    if v.is_infinite() {
        return if v < 0.0 { "-inf" } else { "inf" }.into();
    }
    if v == 0.0 {
        return if v.is_sign_negative() { "-0" } else { "0" }.into();
    }
    let sci = format!("{v:.5e}"); // the exponent after rounding to six digits, as C picks the form by
    let (mantissa, exp) = sci.split_once('e').unwrap_or((&sci, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    if !(-4..6).contains(&exp) {
        let sign = if exp < 0 { '-' } else { '+' };
        return format!("{}e{sign}{:02}", trim_zeros(mantissa), exp.unsigned_abs());
    }
    let decimals = usize::try_from(5 - exp).unwrap_or(0);
    trim_zeros(&format!("{v:.decimals$}")).to_owned()
}

/// C's `%+g`.
#[must_use]
pub fn g_signed(v: f64) -> String {
    let s = g(v);
    if s.starts_with('-') { s } else { format!("+{s}") }
}

fn trim_zeros(s: &str) -> &str {
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.') } else { s }
}

/// C's `strtod` on decimal input: the number at the start of `s` (after white space) and the bytes it
/// took, or `None` where strtod takes none. Takes "inf", "infinity" and "nan" in any case.
/// shortcut: hexadecimal floats ("0x1p3") read as 0 followed by more text; no file or menu writes them.
#[must_use]
pub fn strtod(s: &str) -> Option<(f64, usize)> {
    let b = s.as_bytes();
    let mut i = b.iter().take_while(|c| matches!(c, b' ' | b'\t' | b'\n' | b'\x0b' | b'\x0c' | b'\r')).count();
    let start = i;
    if matches!(b.get(i), Some(b'+' | b'-')) {
        i += 1;
    }
    let rest = s.get(i..).unwrap_or("").to_ascii_lowercase();
    for word in ["infinity", "inf", "nan"] {
        if rest.starts_with(word) {
            let end = i + word.len();
            let text = s.get(start..end)?.to_ascii_lowercase();
            return text.parse().ok().map(|v| (v, end));
        }
    }
    let digits = |from: usize| b.iter().skip(from).take_while(|c| c.is_ascii_digit()).count();
    let int = digits(i);
    i += int;
    let mut frac = 0;
    if b.get(i) == Some(&b'.') {
        frac = digits(i + 1);
        if int + frac > 0 {
            i += 1 + frac;
        }
    }
    if int + frac == 0 {
        return None;
    }
    if matches!(b.get(i), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(b.get(i + 1), Some(b'+' | b'-')));
        let exp = digits(i + 1 + sign);
        if exp > 0 {
            i += 1 + sign + exp;
        }
    }
    let mut text = s.get(start..i)?.to_owned();
    if text.ends_with('.') {
        text.push('0');
    }
    text.parse().ok().map(|v| (v, i))
}

/// C's `atof`: the number at the start of `s`, 0 if none.
#[must_use]
pub fn atof(s: &str) -> f64 {
    strtod(s).map_or(0.0, |(v, _)| v)
}

/// At most `n` bytes of `s`, cut back to a character boundary (as `%.40s` would, by bytes).
#[must_use]
pub fn cut(s: &str, n: usize) -> &str {
    let mut end = n.min(s.len());
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    s.get(..end).unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn g_matches_c() {
        for (v, want) in [
            (0.25, "0.25"), (1.0, "1"), (100.0, "100"), (1.25, "1.25"), (2.75, "2.75"), (0.1, "0.1"),
            (-0.5, "-0.5"), (-0.25, "-0.25"), (1.0 / 3.0, "0.333333"), (123456.0, "123456"),
            (1234567.0, "1.23457e+06"), (0.0001, "0.0001"), (0.00001, "1e-05"), (999999.5, "1e+06"),
            (0.0, "0"), (-0.0, "-0"), (300.0, "300"), (0.05, "0.05"), (16.0, "16"),
        ] {
            assert_eq!(g(v), want, "{v}");
        }
        assert_eq!(g_signed(3.0), "+3");
        assert_eq!(g_signed(-3.5), "-3.5");
        assert_eq!(g_signed(0.0), "+0");
    }

    #[test]
    fn strtod_matches_c() {
        assert_eq!(strtod("1.0"), Some((1.0, 3)));
        assert_eq!(strtod(" 3x"), Some((3.0, 2)));
        assert_eq!(strtod("abc"), None);
        assert_eq!(strtod(""), None);
        assert_eq!(strtod("."), None);
        assert_eq!(strtod("1."), Some((1.0, 2)));
        assert_eq!(strtod(".5"), Some((0.5, 2)));
        assert_eq!(strtod("-0.5e1z"), Some((-5.0, 6)));
        assert_eq!(strtod("2e"), Some((2.0, 1)));
        assert_eq!(strtod("2e+"), Some((2.0, 1)));
        assert!(strtod("nan").is_some_and(|(v, n)| v.is_nan() && n == 3));
        assert_eq!(strtod("-Infinity"), Some((f64::NEG_INFINITY, 9)));
        assert_eq!(atof("0"), 0.0);
        assert_eq!(atof("4"), 4.0);
        assert_eq!(atof("x"), 0.0);
        assert_eq!(cut("abcé", 4), "abc");
    }
}
