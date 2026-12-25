//! A deck's numbers (docs/design/simulation.md, section 6). `ccx` reads the first 20
//! characters of one and drops the rest without a word: `1.234567890123456e-05` is read as
//! 1.23 (measured). So none is ever longer, and a double that has to lose digits to fit is
//! afterwards, for the core too, the double its text reads as.

/// The most characters `ccx` reads of a number.
const MOST: usize = 20;

/// `value` as a deck has it, and the double that text reads as: the shortest decimal that
/// reads back as `value`, or, where that's over 20 characters, `value` rounded to the most
/// digits that fit. Either zero is `0`. Nothing is written of a value that isn't finite.
pub(crate) fn written(value: f64) -> Option<(String, f64)> {
    if value == 0.0 {
        return Some(("0".to_string(), 0.0));
    }
    if !value.is_finite() {
        return None;
    }
    let shortest = format!("{value:e}");
    let count = shortest
        .split('e')
        .next()?
        .bytes()
        .filter(u8::is_ascii_digit)
        .count();
    (1..=count).rev().find_map(|digits| {
        let text = if digits == count {
            shortest.clone()
        } else {
            format!("{value:.*e}", digits - 1)
        };
        let (head, exponent) = text.split_once('e')?;
        let digits: String = head.chars().filter(char::is_ascii_digit).collect();
        let text = laid_out(value < 0.0, &digits, exponent.parse().ok()?)?;
        // The greatest doubles round up to one past them all.
        let read: f64 = text.parse().ok()?;
        read.is_finite().then_some((text, read))
    })
}

/// A number the document holds, by its own digits: `units` × 10^−`places`, as 0.33 is 33 and
/// 2. It reaches the deck without passing through a double.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decimal {
    pub units: i64,
    pub places: u8,
}

impl Decimal {
    /// Its text in a deck, and the double that reads as. None where its digits don't fit,
    /// which takes 19 of them.
    pub(crate) fn written(self) -> Option<(String, f64)> {
        if self.units == 0 {
            return Some(("0".to_string(), 0.0));
        }
        let digits = self.units.unsigned_abs().to_string();
        let exponent = i32::try_from(digits.len()).ok()? - 1 - i32::from(self.places);
        let text = laid_out(self.units < 0, &digits, exponent)?;
        let read = text.parse().ok()?;
        Some((text, read))
    }
}

/// The number whose `digits` have their point after the first, times 10^`exponent`: plain
/// from 0.0001 up, or else with an exponent, whichever fits first. None where neither does.
fn laid_out(negative: bool, digits: &str, exponent: i32) -> Option<String> {
    let digits = match digits.trim_end_matches('0') {
        "" => return None,
        kept => kept,
    };
    let sign = if negative { "-" } else { "" };
    let room = MOST - sign.len();
    let plain = match usize::try_from(exponent) {
        // Zeros up to the point, or the point among the digits.
        Ok(whole) if whole < MOST => match digits.split_at_checked(whole + 1) {
            None | Some((_, "")) => {
                let width = whole + 1;
                Some(format!("{digits:0<width$}"))
            }
            Some((above, below)) => Some(format!("{above}.{below}")),
        },
        Err(_) if exponent >= -4 => {
            let zeros = usize::try_from(-1 - exponent).ok()?;
            Some(format!("0.{:0<zeros$}{digits}", ""))
        }
        _ => None,
    };
    let powered = || {
        let (first, rest) = digits.split_at(1);
        let point = if rest.is_empty() { "" } else { "." };
        format!("{first}{point}{rest}e{exponent}")
    };
    plain
        .filter(|text| text.len() <= room)
        .or_else(|| Some(powered()).filter(|text| text.len() <= room))
        .map(|text| format!("{sign}{text}"))
}
