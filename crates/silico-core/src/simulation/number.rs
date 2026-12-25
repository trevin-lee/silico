//! A deck's numbers (docs/design/simulation.md, section 6). `ccx` reads the first 20
//! characters of one, and of a load's or a material's it drops the rest without a word:
//! `1.234567890123456e-05` is read as 1.23 (measured). So none is ever longer, and a double
//! that has to lose digits to fit is afterwards, for the core too, the double its text reads
//! as.

use crate::Error;

/// The most characters `ccx` reads of a number.
const MOST: usize = 20;

/// `value` as a deck has it, and the double that text reads as: the shortest decimal that
/// reads back as `value`, or, where that's over 20 characters, `value` rounded to the most
/// digits that fit. Either zero is `0`. Nothing is written of a value that isn't finite.
pub(super) fn written(value: f64) -> Option<(String, f64)> {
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

/// `value` as `ccx` reads it in a deck. One that isn't finite, which no deck has, is itself.
pub(super) fn read(value: f64) -> f64 {
    written(value).map_or(value, |(_, read)| read)
}

/// A number whose `text` is the document's own, digit for digit, and the double it reads as.
/// Refused where it's longer than `ccx` reads.
pub(super) fn exact(text: String) -> Result<(String, f64), Error> {
    match text.parse() {
        Ok(read) if text.len() <= MOST => Ok((text, read)),
        _ => Err(Error::bug(format!("{text} doesn't fit a study's deck"))),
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
