//! 算式预览: the arithmetic a note can do in place. With the caret right after
//! a `=` that ends an equation (`3.14*100=`), the editor shows the result as
//! grey text; Tab writes it in. The rules live here, pure and free of GPUI:
//! which characters count as an equation, how a result is written, and when
//! there is no result at all. The grey glyphs and the Tab key live in the UI.
//!
//! Arithmetic itself is the data tables' 公式 language (`table::formula`), so
//! `2^3^2`, `-2^2` and `1/3` mean the same thing in a note and in a table. What
//! this module adds is the entry prose needs: `x` and `÷` as operators when the
//! settings allow them, the 数字写法 of the numbers in and out, and the way a
//! result is written (six places, trailing zeros dropped).

use crate::table::field::plain_number;
use crate::table::formula::{self, Ctx};
use crate::table::model::{Base, Record, Table, Value};

/// How thousands and the decimal point are written: what the preview reads and
/// what it writes are the same style, so a result can be typed over again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Numbers {
    /// `1234.5`: no thousands, `.` for the decimal point.
    Plain,
    /// `1,234.5`.
    #[default]
    English,
    /// `1.234,5`: the pair flips, else `1.000` could be either 1000 or 1.0.
    European,
}

impl Numbers {
    /// The preference's value: `"plain"`, `"european"`, anything else English.
    pub fn from_key(key: &str) -> Self {
        match key { "plain" => Numbers::Plain, "european" => Numbers::European, _ => Numbers::English }
    }

    fn thousands(self) -> Option<char> {
        match self { Numbers::Plain => None, Numbers::English => Some(','), Numbers::European => Some('.') }
    }

    fn decimal(self) -> char {
        match self { Numbers::European => ',', _ => '.' }
    }
}

/// What the settings allow. Passed in: this module reads no preference.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// `x`, `X`, `×` and `÷` count as operators (「允许 x、×、÷ 作乘除号」).
    pub lenient: bool,
    pub numbers: Numbers,
}

/// The equation's result: the characters to put in, and the equation it came
/// from (`start..at` of the text, `at` the caret).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preview {
    pub text: String,
    pub start: usize,
    pub at: usize,
}

/// The preview for `text` with the caret at `caret`, when `text[..caret]` ends
/// with `=` and the equation before it can be computed. `None` otherwise: no
/// equation, nothing computable, or a place a preview may not be shown (the
/// caret must end its line, so painted grey glyphs never cover text).
pub fn preview(text: &str, caret: usize, options: Options) -> Option<Preview> {
    if caret > text.len() || !text.is_char_boundary(caret) {
        return None;
    }
    // The equation's `=`: the character right before the caret, an ASCII one.
    let before = text[..caret].strip_suffix('=')?;
    // Nothing but blanks after the caret on its line (the ghost is painted, not
    // laid out: it must not sit over other text).
    if !text[caret..].split('\n').next().unwrap_or("").chars().all(|c| c == ' ' || c == '\t' || c == '\r') {
        return None;
    }
    let start = scan(before, options)?;
    let source = normalize(&before[start..], options)?;
    // A bare number (`123=`) is not an equation: one operator with things on
    // both sides is.
    if !has_binary_op(&source) {
        return None;
    }
    let n = eval(&source)?;
    Some(Preview { text: write(n, options.numbers)?, start, at: caret })
}

/// Where the equation before the `=` starts: back over the characters arithmetic
/// is written in, stopping at anything else. Leading blanks are not part of it.
fn scan(before: &str, options: Options) -> Option<usize> {
    let (thousands, decimal) = (options.numbers.thousands(), options.numbers.decimal());
    let mut start = before.len();
    for (i, c) in before.char_indices().rev() {
        let part = c.is_ascii_digit()
            || c == decimal
            || thousands == Some(c)
            || matches!(c, '+' | '-' | '*' | '/' | '^' | '(' | ')' | ' ' | '\t')
            || (options.lenient && matches!(c, 'x' | 'X' | '×' | '÷'));
        if !part {
            break;
        }
        start = i;
    }
    let gap = before[start..].len() - before[start..].trim_start_matches([' ', '\t']).len();
    start += gap;
    (start < before.len()).then_some(start)
}

/// The equation as the 公式 language reads it: `x`-style operators spelled out,
/// thousands dropped, the decimal point a `.`. `None` if a thousands symbol is
/// left where it cannot be one (the language will refuse it anyway, but a
/// separator that is not between digits is a typo, not a formula).
fn normalize(src: &str, options: Options) -> Option<String> {
    let c: Vec<char> = src.chars().collect();
    let (thousands, decimal) = (options.numbers.thousands(), options.numbers.decimal());
    let mut out = String::with_capacity(src.len());
    for (i, ch) in c.iter().enumerate() {
        let between_digits = i > 0 && i + 1 < c.len() && c[i - 1].is_ascii_digit() && c[i + 1].is_ascii_digit();
        if thousands == Some(*ch) && between_digits {
            continue;
        }
        match ch {
            ' ' | '\t' => {}
            'x' | 'X' | '×' if options.lenient => out.push('*'),
            '÷' if options.lenient => out.push('/'),
            c if *c == decimal && decimal != '.' => out.push('.'),
            // A thousands symbol away from digits, or `x` in strict mode: not arithmetic.
            c if thousands == Some(*c) || matches!(c, 'x' | 'X' | '×' | '÷') => return None,
            c => out.push(*c),
        }
    }
    Some(out)
}

/// An operator with an operand on each side (`123`, `(5)` and `-123` are not
/// equations; `2*-3` is).
fn has_binary_op(src: &str) -> bool {
    let c: Vec<char> = src.chars().collect();
    let mut operand = false;
    for (i, ch) in c.iter().enumerate() {
        match ch {
            ch if ch.is_ascii_digit() || *ch == '.' || *ch == ')' => operand = true,
            '(' => {}
            '+' | '-' | '*' | '/' | '^' => {
                if operand && starts_operand(&c[i + 1..]) {
                    return true;
                }
                operand = false;
            }
            _ => return false,
        }
    }
    false
}

/// Whether what follows an operator begins an operand (a number, a bracket, or
/// a signed one).
fn starts_operand(rest: &[char]) -> bool {
    let number = |c: &char| c.is_ascii_digit() || *c == '.' || *c == '(';
    match rest.first() {
        Some(c) if number(c) => true,
        Some(c) if *c == '-' || *c == '+' => rest.get(1).is_some_and(number),
        _ => false,
    }
}

/// The equation's value, computed by the data tables' 公式 language.
fn eval(src: &str) -> Option<f64> {
    let (table, base, record) = (Table::default(), Base::default(), Record::default());
    let expr = formula::compile(src, &table).ok()?;
    match formula::eval(&expr, &Ctx { base: &base, table: &table, record: &record, now: 0 }) {
        Value::Number(n) if n.is_finite() => Some(n),
        _ => None,
    }
}

/// A result as it is shown and written in: six places at most, trailing zeros
/// dropped, grouped per 数字写法. `None` for what is not a number (the caller
/// shows nothing: `∞`, `NaN` and error codes are not notes).
fn write(n: f64, numbers: Numbers) -> Option<String> {
    if !n.is_finite() {
        return None;
    }
    let mut s = format!("{n:.6}");
    if let Some(dot) = s.find('.') {
        while s.len() > dot + 1 && s.ends_with('0') {
            s.pop();
        }
        if s.len() == dot + 1 {
            s.pop();
        }
    }
    // Rounded to nothing is not zero: `0.0000001` must not read as `0`.
    if (s == "0" || s == "-0") && n != 0. {
        s = plain_number(n);
    }
    if s == "-0" {
        s = "0".into();
    }
    Some(group(&s, numbers))
}

/// Thousands into the integer part only, and the decimal point the style's.
fn group(s: &str, numbers: Numbers) -> String {
    let (sign, rest) = s.strip_prefix('-').map_or(("", s), |d| ("-", d));
    let (int, frac) = match rest.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (rest, None),
    };
    let mut out = String::from(sign);
    for (i, c) in int.chars().enumerate() {
        if let Some(t) = numbers.thousands()
            && i > 0
            && (int.chars().count() - i).is_multiple_of(3)
        {
            out.push(t);
        }
        out.push(c);
    }
    if let Some(f) = frac {
        out.push(numbers.decimal());
        out.push_str(f);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn english() -> Options { Options { lenient: false, numbers: Numbers::English } }
    fn plain() -> Options { Options { lenient: false, numbers: Numbers::Plain } }
    fn european() -> Options { Options { lenient: false, numbers: Numbers::European } }
    fn lenient() -> Options { Options { lenient: true, numbers: Numbers::English } }

    /// The preview of `text` with the caret at its end.
    fn at_end(text: &str, options: Options) -> Option<String> {
        preview(text, text.len(), options).map(|p| p.text)
    }

    fn shows(text: &str, options: Options) -> String {
        at_end(text, options).unwrap_or_else(|| panic!("{text:?} shows no preview"))
    }

    fn never(text: &str) {
        for options in [english(), plain(), european(), lenient()] {
            assert_eq!(at_end(text, options), None, "{text:?} shows a preview");
        }
    }

    #[test]
    fn arithmetic() {
        assert_eq!(shows("3.14*100=", english()), "314");
        assert_eq!(shows("3.14x100=", lenient()), "314");
        assert_eq!(shows("(144)^0.5=", english()), "12");
        assert_eq!(shows("2^10=", english()), "1,024");
        assert_eq!(shows("2^3^2=", english()), "512");
        assert_eq!(shows("-2+3=", english()), "1");
        assert_eq!(shows("2*-3=", english()), "-6");
        assert_eq!(shows("3 * 4 =", english()), "12");
    }

    #[test]
    fn prose_and_boundaries() {
        // The equation is whatever arithmetic is written right before the `=`.
        assert_eq!(shows("买3*4=", english()), "12");
        assert_eq!(shows("x3*4=", english()), "12");
        assert_eq!(at_end("(１+2)*3=", english()), None);
        assert_eq!(at_end("2(3)=", english()), None);
        assert_eq!(at_end("1e5=", english()), None);
        assert_eq!(at_end("50%*2=", english()), None);
        // A bare number, or an operator missing its right side.
        never("123=");
        never("3*=");
        never("(5)=");
        never("=");
        never("");
    }

    #[test]
    fn only_at_the_end_of_its_line() {
        let text = "3*4=";
        assert_eq!(preview(text, 4, english()).map(|p| p.text), Some("12".into()));
        assert_eq!(preview(text, 3, english()), None, "the caret is before the =");
        assert_eq!(preview("3*4= ", 5, english()), None, "a space, then the caret");
        assert_eq!(preview("3*4=元", 5, english()), None, "text after the caret");
        assert_eq!(preview("3*4=12", 4, english()), None, "text after the caret");
        assert_eq!(preview("3*4=12", 6, english()), None, "a result already written in is text");
        assert_eq!(preview("3*4=\n5*5=", 9, english()).map(|p| p.text), Some("25".into()));
        assert_eq!(preview("3*4=\n5*5=", 4, english()).map(|p| p.text), Some("12".into()));
    }

    #[test]
    fn which_operators() {
        assert_eq!(shows("2x3=", lenient()), "6");
        assert_eq!(shows("2X3=", lenient()), "6");
        assert_eq!(shows("2×3=", lenient()), "6");
        assert_eq!(shows("6÷2=", lenient()), "3");
        // Strict: only the standard symbols.
        assert_eq!(at_end("2x3=", english()), None);
        assert_eq!(at_end("2×3=", english()), None);
        assert_eq!(at_end("2÷3=", english()), None);
    }

    #[test]
    fn everything_uncomputable_shows_nothing() {
        never("3/0=");
        never("2^10000=");
        assert_eq!(at_end("((-3))^0.5=", english()), None);
        assert_eq!(at_end("((-3))^0,5=", european()), None);
    }

    #[test]
    fn thousands_and_the_decimal_point() {
        assert_eq!(shows("1,000+1=", english()), "1,001");
        assert_eq!(shows("3.14*1,000,00=", english()), "314,000");
        assert_eq!(shows("1.000+1=", european()), "1.001");
        assert_eq!(shows("3,14*100=", european()), "314");
        // No thousands: `,` ends the equation, so only `000+1` is arithmetic.
        assert_eq!(shows("1,000+1=", plain()), "1");
        // A thousands symbol away from digits is a typo, not an equation.
        assert_eq!(at_end("3,+4=", english()), None);
    }

    #[test]
    fn six_places_and_no_noise() {
        assert_eq!(shows("0.1*3=", english()), "0.3");
        assert_eq!(shows("1.1*1.1=", english()), "1.21");
        assert_eq!(shows("1/3=", english()), "0.333333");
        assert_eq!(shows("100/3=", english()), "33.333333");
        assert_eq!(shows("2^0.5=", english()), "1.414214");
        assert_eq!(shows("3.14*100=", english()), "314");
        // Rounded to nothing must not read as zero.
        assert_eq!(shows("0.0000001*1=", english()), "0.0000001");
        assert_eq!(shows("-0.0000001*1=", english()), "-0.0000001");
        assert_eq!(shows("2-2=", english()), "0");
    }

    #[test]
    fn grouped_by_number_style() {
        assert_eq!(shows("1000*1000=", english()), "1,000,000");
        assert_eq!(shows("1000*1000=", plain()), "1000000");
        assert_eq!(shows("1000*1000=", european()), "1.000.000");
        assert_eq!(shows("1/3=", european()), "0,333333");
        assert_eq!(shows("1234,5*1=", european()), "1.234,5");
    }

    #[test]
    fn the_equation_span_is_reported() {
        let text = "买3*4=";
        let p = preview(text, text.len(), english()).expect("a preview");
        assert_eq!(&text[p.start..p.at - 1], "3*4");
        assert_eq!(p.at, text.len());
    }
}
