//! Silico's expressions in FreeCAD's words (docs/ports/expressions.md, section 8), so that
//! FreeCAD 1.1.3's own engine evaluates what Silico's does. FreeCAD reads much of Silico's
//! language as Silico does, and where it doesn't, it has another text that means the same
//! (docs/design/m7.0-parameters.md, sections 2.2 to 2.5):
//!
//! - a bare literal beside a length or an angle is given its unit (decision 1): FreeCAD adds
//!   no plain number to a length;
//! - `^` under a minus, and `^`'s right side where it's another `^`, are parenthesised:
//!   FreeCAD's minus binds above `^`, and its `^` groups left to right;
//! - `ln` is FreeCAD's `log`;
//! - a unit after a parenthesis or a call multiplies by one of it: `(…) mm` is
//!   `((…) * 1 mm)`;
//! - a foot is `304.8 mm`, multiplied: FreeCAD's is a last bit less;
//! - arguments are separated by `; `: FreeCAD reads `1,2` as 1.2;
//! - a number that ends in its point, or of 40 characters or more, which FreeCAD refuses or
//!   reads as 0, is written shortest.
//!
//! Two texts it has no words for, each an error, never left as it is: a whole number written
//! out of 2³¹ to 2⁶³, a unit after it or not, which FreeCAD casts to a 32-bit integer
//! (expressions.md N6); and a quantity with a unit raised to anything but a whole number
//! written out, since the reader knows no parameter's value.
//!
//! The reader here is the harness's own, of the design's grammar (section 2.2), and shares no
//! code with the core's, so a text the core reads otherwise than the design says shows as a
//! difference from FreeCAD. It takes texts the core has read; one it can't read is an error.
//! A text whose words FreeCAD works out otherwise than Silico does (a whole number past 2⁶³,
//! a negative zero) is translated all the same: the row or the case then differs.

use std::collections::{BTreeMap, BTreeSet};

use silico_core::expr::Unit;

/// The deepest a text may nest here, past the core's own bound, which a text meets first.
const DEPTH: usize = 100;

/// `text`, an expression's without its `=`, in FreeCAD's words: `units` gives each
/// parameter's unit, and `name` what FreeCAD calls it.
pub fn translate(
    text: &str,
    units: &BTreeMap<String, Unit>,
    name: &dyn Fn(&str) -> String,
) -> Result<String, String> {
    let mut reader = Reader {
        tokens: tokens(text)?,
        next: 0,
        depth: 0,
    };
    let tree = reader.sum()?;
    if let Some(token) = reader.peek() {
        return Err(format!("{text}: {token:?} after its end"));
    }
    let writer = Writer { units, name };
    Ok(writer.write(&tree)?.text)
}

/// Whether an operation no IEEE rule rounds ([`series`]) is a token of `text`, or of the
/// expression of a parameter it reads, itself or through others (M7.0, section 10):
/// `expressions` holds each parameter's whose value is one.
pub fn is_approximate(text: &str, expressions: &BTreeMap<String, String>) -> bool {
    let mut read = BTreeSet::new();
    let mut texts = vec![text];
    while let Some(text) = texts.pop() {
        if !series(text).is_empty() {
            return true;
        }
        for word in text.split(|c| !is_word(c)) {
            if let Some((name, expression)) = expressions.get_key_value(word)
                && read.insert(name)
            {
                texts.push(expression);
            }
        }
    }
    false
}

/// Each operation of [`SERIES`] in `text`, whoever's words it's in, and `^`, once, in order.
pub fn series(text: &str) -> Vec<&'static str> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let word: String = rest.chars().take_while(|c| is_word(*c)).collect();
        if word.is_empty() {
            if first == '^' && !found.contains(&"^") {
                found.push("^");
            }
            rest = rest.get(first.len_utf8()..).unwrap_or("");
            continue;
        }
        rest = rest.get(word.len()..).unwrap_or("");
        if rest.trim_start_matches(' ').starts_with('(')
            && let Some(name) = SERIES.iter().find(|name| **name == word)
            && !found.contains(name)
        {
            found.push(name);
        }
    }
    found
}

/// The functions no IEEE rule rounds: Silico's twelve, then FreeCAD's own seven, whose answers
/// the rows Silico refuses pin (`stddev`'s root is a power of 0.5).
const SERIES: [&str; 19] = [
    "sin", "cos", "tan", "asin", "acos", "atan", "atan2", "exp", "ln", "log10", "pow", "hypot",
    "log", "sinh", "cosh", "tanh", "cbrt", "cath", "stddev",
];

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(String),
    Word(String),
    Sign(char),
}

fn tokens(text: &str) -> Result<Vec<Token>, String> {
    let characters: Vec<char> = text.chars().collect();
    let mut found = Vec::new();
    let mut at = 0;
    let while_ = |from: usize, keep: &dyn Fn(char) -> bool| {
        characters
            .iter()
            .skip(from)
            .take_while(|c| keep(**c))
            .count()
    };
    while let Some(&c) = characters.get(at) {
        let from = at;
        if c == ' ' {
            at += 1;
            continue;
        }
        if c.is_ascii_digit() || c == '.' {
            let digit = |c: char| c.is_ascii_digit();
            at += while_(at, &digit);
            if characters.get(at) == Some(&'.') {
                at += 1;
                at += while_(at, &digit);
            }
            if matches!(characters.get(at), Some('e' | 'E')) {
                let sign = usize::from(matches!(characters.get(at + 1), Some('+' | '-')));
                let digits = while_(at + 1 + sign, &digit);
                if digits > 0 {
                    at += 1 + sign + digits;
                }
            }
            found.push(Token::Number(
                characters.iter().skip(from).take(at - from).collect(),
            ));
        } else if is_word(c) {
            at += while_(at, &is_word);
            found.push(Token::Word(
                characters.iter().skip(from).take(at - from).collect(),
            ));
        } else if "+-*/^(),".contains(c) {
            at += 1;
            found.push(Token::Sign(c));
        } else {
            return Err(format!("{text}: {c} isn't in the language"));
        }
    }
    Ok(found)
}

/// The unit a unit's word is of.
fn unit(word: &str) -> Option<Unit> {
    match word {
        "mm" | "cm" | "m" | "in" | "ft" => Some(Unit::LENGTH),
        "deg" | "rad" => Some(Unit::ANGLE),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Tree {
    Number {
        text: String,
        unit: Option<String>,
    },
    Pi,
    Name(String),
    Negate(Box<Tree>),
    /// A parenthesis, and the unit after it.
    Group(Box<Tree>, Option<String>),
    Call {
        function: String,
        arguments: Vec<Tree>,
        unit: Option<String>,
    },
    Binary(char, Box<Tree>, Box<Tree>),
}

impl Tree {
    /// Section 2.3's bare literal: a number with no unit, or a minus on one.
    fn is_bare(&self) -> bool {
        match self {
            Tree::Number { unit, .. } => unit.is_none(),
            Tree::Negate(inner) => inner.is_bare(),
            _ => false,
        }
    }
}

struct Reader {
    tokens: Vec<Token>,
    next: usize,
    depth: usize,
}

impl Reader {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.next)
    }

    fn take(&mut self) -> Option<Token> {
        let token = self.peek().cloned();
        self.next += 1;
        token
    }

    fn takes(&mut self, sign: char) -> bool {
        let found = self.peek() == Some(&Token::Sign(sign));
        self.next += usize::from(found);
        found
    }

    fn deeper(&mut self) -> Result<(), String> {
        self.depth += 1;
        if self.depth > DEPTH {
            return Err("nests too deep".to_owned());
        }
        Ok(())
    }

    fn sum(&mut self) -> Result<Tree, String> {
        self.left_to_right("+-", Self::product)
    }

    fn product(&mut self) -> Result<Tree, String> {
        self.left_to_right("*/", Self::unary)
    }

    fn left_to_right(
        &mut self,
        signs: &str,
        part: fn(&mut Self) -> Result<Tree, String>,
    ) -> Result<Tree, String> {
        let mut left = part(self)?;
        while let Some(Token::Sign(sign)) = self.peek()
            && signs.contains(*sign)
        {
            let sign = *sign;
            self.next += 1;
            left = Tree::Binary(sign, Box::new(left), Box::new(part(self)?));
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<Tree, String> {
        self.deeper()?;
        let tree = if self.takes('-') {
            Tree::Negate(Box::new(self.unary()?))
        } else {
            let base = self.atom()?;
            if self.takes('^') {
                Tree::Binary('^', Box::new(base), Box::new(self.unary()?))
            } else {
                base
            }
        };
        self.depth -= 1;
        Ok(tree)
    }

    fn atom(&mut self) -> Result<Tree, String> {
        match self.take() {
            Some(Token::Number(text)) => Ok(Tree::Number {
                text,
                unit: self.suffix(),
            }),
            Some(Token::Sign('(')) => {
                let inner = self.sum()?;
                self.close()?;
                Ok(Tree::Group(Box::new(inner), self.suffix()))
            }
            Some(Token::Word(word)) if self.takes('(') => {
                let mut arguments = vec![self.sum()?];
                while self.takes(',') {
                    arguments.push(self.sum()?);
                }
                self.close()?;
                Ok(Tree::Call {
                    function: word,
                    arguments,
                    unit: self.suffix(),
                })
            }
            Some(Token::Word(word)) if word == "pi" => Ok(Tree::Pi),
            Some(Token::Word(word)) if unit(&word).is_none() => Ok(Tree::Name(word)),
            other => Err(format!("{other:?} where a value should be")),
        }
    }

    fn close(&mut self) -> Result<(), String> {
        if self.takes(')') {
            Ok(())
        } else {
            Err(format!("{:?} where a ) should be", self.peek()))
        }
    }

    fn suffix(&mut self) -> Option<String> {
        let Some(Token::Word(word)) = self.peek() else {
            return None;
        };
        let word = word.clone();
        unit(&word)?;
        self.next += 1;
        Some(word)
    }
}

/// A part in FreeCAD's words, and its unit.
struct Written {
    text: String,
    unit: Unit,
}

struct Writer<'a> {
    units: &'a BTreeMap<String, Unit>,
    name: &'a dyn Fn(&str) -> String,
}

impl Writer<'_> {
    fn write(&self, tree: &Tree) -> Result<Written, String> {
        self.write_beside(tree, Unit::NONE)
    }

    /// `tree`, a bare literal given the unit `lent`.
    fn write_beside(&self, tree: &Tree, lent: Unit) -> Result<Written, String> {
        Ok(match tree {
            Tree::Number { text, unit: own } => {
                let lent = match lent {
                    Unit::LENGTH => Some("mm"),
                    Unit::ANGLE => Some("deg"),
                    _ => None,
                };
                let word = own.as_deref().or(lent);
                let number = number(text)?;
                Written {
                    text: match word {
                        Some("ft") => format!("({number} * {FOOT})"),
                        Some(word) => format!("{number} {word}"),
                        None => number,
                    },
                    unit: word.and_then(unit).unwrap_or(Unit::NONE),
                }
            }
            Tree::Pi => Written {
                text: "pi".to_owned(),
                unit: Unit::NONE,
            },
            Tree::Name(name) => Written {
                text: (self.name)(name),
                unit: *self
                    .units
                    .get(name)
                    .ok_or_else(|| format!("no parameter is named {name}"))?,
            },
            Tree::Negate(inner) => {
                let written = self.write_beside(inner, lent)?;
                // FreeCAD's minus binds above ^.
                let text = if matches!(**inner, Tree::Binary('^', ..)) {
                    format!("-({})", written.text)
                } else {
                    format!("-{}", written.text)
                };
                Written { text, ..written }
            }
            Tree::Group(inner, suffix) => {
                let written = self.write(inner)?;
                let text = format!("({})", written.text);
                times(Written { text, ..written }, suffix.as_deref())?
            }
            Tree::Call {
                function,
                arguments,
                unit,
            } => times(self.call(function, arguments)?, unit.as_deref())?,
            Tree::Binary('^', base, exponent) => {
                let raised = self.write(base)?;
                let by = self.write(exponent)?;
                // FreeCAD's ^ groups left to right.
                let by = if matches!(**exponent, Tree::Binary('^', ..)) {
                    format!("({})", by.text)
                } else {
                    by.text
                };
                Written {
                    text: format!("{} ^ {by}", raised.text),
                    unit: raise(raised.unit, exponent)?,
                }
            }
            Tree::Binary(sign @ ('+' | '-'), left, right) => {
                let parts = self.alike(&[left, right])?;
                let texts: Vec<&str> = parts.iter().map(|p| p.text.as_str()).collect();
                Written {
                    text: texts.join(&format!(" {sign} ")),
                    unit: shared(&parts),
                }
            }
            Tree::Binary(sign, left, right) => {
                let (left, right) = (self.write(left)?, self.write(right)?);
                let sense = if *sign == '*' { 1 } else { -1 };
                Written {
                    text: format!("{} {sign} {}", left.text, right.text),
                    unit: combine(left.unit, right.unit, sense)?,
                }
            }
        })
    }

    /// Operands that must have one unit, each bare literal given the others' where it's a
    /// plain length or a plain angle (section 2.3).
    fn alike(&self, parts: &[&Tree]) -> Result<Vec<Written>, String> {
        let written: Vec<Option<Written>> = parts
            .iter()
            .map(|part| (!part.is_bare()).then(|| self.write(part)).transpose())
            .collect::<Result<_, _>>()?;
        let lent = written
            .iter()
            .flatten()
            .next()
            .map_or(Unit::NONE, |p| p.unit);
        parts
            .iter()
            .zip(written)
            .map(|(part, written)| written.map_or_else(|| self.write_beside(part, lent), Ok))
            .collect()
    }

    fn call(&self, function: &str, arguments: &[Tree]) -> Result<Written, String> {
        let trees: Vec<&Tree> = arguments.iter().collect();
        let parts = match function {
            "min" | "max" | "hypot" | "atan2" => self.alike(&trees)?,
            _ => trees
                .iter()
                .map(|t| self.write(t))
                .collect::<Result<_, _>>()?,
        };
        let first = shared(&parts);
        let unit = match function {
            "abs" | "floor" | "ceil" | "round" | "min" | "max" | "hypot" => first,
            "asin" | "acos" | "atan" | "atan2" => Unit::ANGLE,
            "sin" | "cos" | "tan" | "exp" | "ln" | "log10" => Unit::NONE,
            "sqrt" => Unit {
                length: first.length / 2,
                angle: first.angle / 2,
            },
            "pow" => raise(
                first,
                arguments.get(1).ok_or("pow takes 2 arguments, and has 1")?,
            )?,
            _ => return Err(format!("no function is named {function}")),
        };
        let name = if function == "ln" { "log" } else { function };
        let texts: Vec<&str> = parts.iter().map(|p| p.text.as_str()).collect();
        Ok(Written {
            text: format!("{name}({})", texts.join("; ")),
            unit,
        })
    }
}

/// The unit of the first of `parts`.
fn shared(parts: &[Written]) -> Unit {
    parts.first().map_or(Unit::NONE, |p| p.unit)
}

/// `value`, in parentheses or a call, times one of the unit written after it.
fn times(value: Written, suffix: Option<&str>) -> Result<Written, String> {
    let Some((word, by)) = suffix.and_then(|word| Some((word, unit(word)?))) else {
        return Ok(value);
    };
    let one = match word {
        "ft" => FOOT.to_owned(),
        _ => format!("1 {word}"),
    };
    Ok(Written {
        text: format!("({} * {one})", value.text),
        unit: combine(value.unit, by, 1)?,
    })
}

/// `left` and `by` times `right`, each exponent its own.
fn combine(left: Unit, right: Unit, by: i32) -> Result<Unit, String> {
    let exponent = |left: i32, right: i32| left.checked_add(right.checked_mul(by)?);
    match (
        exponent(left.length, right.length),
        exponent(left.angle, right.angle),
    ) {
        (Some(length), Some(angle)) => Ok(Unit { length, angle }),
        _ => Err("a unit's exponent past 32 bits".to_owned()),
    }
}

/// A unit raised to `exponent`, which has to be a whole number written out where the unit is
/// one: the reader knows no parameter's value.
fn raise(unit: Unit, exponent: &Tree) -> Result<Unit, String> {
    if unit == Unit::NONE {
        return Ok(Unit::NONE);
    }
    let by = whole(exponent).ok_or("a unit raised to something other than a whole number")?;
    combine(Unit::NONE, unit, by)
}

fn whole(tree: &Tree) -> Option<i32> {
    match tree {
        Tree::Number { text, unit: None } => {
            let value: f64 = text.parse().ok()?;
            let is_whole = value.fract() == 0.0 && value <= f64::from(i32::MAX);
            is_whole.then_some(value as i32)
        }
        Tree::Negate(inner) => whole(inner)?.checked_neg(),
        Tree::Group(inner, None) => whole(inner),
        _ => None,
    }
}

/// A foot, which the design has as 304.8 mm (section 2.3); FreeCAD's `ft` is 12 × 25.4 worked
/// out in doubles.
const FOOT: &str = "304.8 mm";

/// 2³¹ and 2⁶³, one past the largest 32-bit and 64-bit integers.
const INT: f64 = 2_147_483_648.0;
const LONG: f64 = 9_223_372_036_854_775_808.0;

/// A number as FreeCAD reads it to the same double.
fn number(text: &str) -> Result<String, String> {
    let value: f64 = text.parse().map_err(|_| format!("{text} isn't a number"))?;
    if value.fract() == 0.0 && (INT..=LONG).contains(&value) {
        return Err(format!(
            "FreeCAD casts {text}, a whole number of 2^31 to 2^63, to a 32-bit integer"
        ));
    }
    // FreeCAD's number has a digit after its point; 40 characters or more it reads as 0; and
    // it reads one of digits alone as a 64-bit integer.
    let digits_alone = text.bytes().all(|b| b.is_ascii_digit());
    let point_last = text
        .split(['e', 'E'])
        .next()
        .is_some_and(|mantissa| mantissa.ends_with('.'));
    if point_last && text.ends_with('.') {
        return number(text.trim_end_matches('.'));
    }
    if point_last || text.len() >= 40 || (digits_alone && value >= LONG) {
        return Ok(format!("{value:e}"));
    }
    Ok(text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to_freecad(text: &str) -> Result<String, String> {
        let units = BTreeMap::from([
            ("w".to_owned(), Unit::LENGTH),
            ("t".to_owned(), Unit::ANGLE),
            ("n".to_owned(), Unit::NONE),
        ]);
        translate(text, &units, &|name| format!("P.{name}"))
    }

    #[track_caller]
    fn gives(text: &str, want: &str) {
        assert_eq!(to_freecad(text).as_deref(), Ok(want), "{text}");
    }

    #[test]
    fn what_freecad_reads_alike_keeps_its_words() {
        gives("1+2*3", "1 + 2 * 3");
        gives("( w - 8mm )/2", "(P.w - 8 mm) / 2");
        gives("4/2mm", "4 / 2 mm");
        gives("n - -n", "P.n - -P.n");
        gives("sqrt(w * w)", "sqrt(P.w * P.w)");
        gives(".5e-2 + 1E2", ".5e-2 + 1E2");
        gives("pi * 1 rad", "pi * 1 rad");
        gives("(5 mm) ^ 2", "(5 mm) ^ 2");
        gives("w ^ 2e0 / w - 1", "P.w ^ 2e0 / P.w - 1 mm");
    }

    #[test]
    fn a_bare_literal_takes_the_unit_beside_it_and_nothing_else_does() {
        gives("w - 8", "P.w - 8 mm");
        gives("-8 + w", "-8 mm + P.w");
        gives("t + 5", "P.t + 5 deg");
        gives("w + 8 - 2", "P.w + 8 mm - 2 mm");
        gives("w / 2 - 8", "P.w / 2 - 8 mm");
        gives("max(1, w, --2)", "max(1 mm; P.w; --2 mm)");
        gives("hypot(3, w)", "hypot(3 mm; P.w)");
        gives("atan2(w, 4)", "atan2(P.w; 4 mm)");
        gives("sqrt((3 * w) ^ 2) + 1", "sqrt((3 * P.w) ^ 2) + 1 mm");
        gives("sqrt(t * t) + 1", "sqrt(P.t * P.t) + 1 deg");
        gives("abs(w) - 1", "abs(P.w) - 1 mm");
        gives("w * w / w - 1", "P.w * P.w / P.w - 1 mm");
        gives("asin(0.5) + 1", "asin(0.5) + 1 deg");
        gives("(n * w) - 1", "(P.n * P.w) - 1 mm");
        // Beside a number, an area, or a literal alone, it stays a number.
        gives("n + 5", "P.n + 5");
        gives("w * w + 5", "P.w * P.w + 5");
        gives("8 - 2 + w", "8 - 2 + P.w");
        gives("w - 2 * 4", "P.w - 2 * 4");
        gives("w - (8)", "P.w - (8)");
        gives("sin(t) + 1", "sin(P.t) + 1");
    }

    #[test]
    fn powers_and_minus_are_parenthesised_as_silico_groups_them() {
        gives("-2^2", "-(2 ^ 2)");
        gives("2^3^2", "2 ^ (3 ^ 2)");
        gives("2^-1", "2 ^ -1");
        gives("2^-3^2", "2 ^ -(3 ^ 2)");
        gives("(2^3)^2", "(2 ^ 3) ^ 2");
        gives("--2^2", "--(2 ^ 2)");
        gives("n - 2^2", "P.n - 2 ^ 2");
        gives("-n * 2", "-P.n * 2");
        // An exponent in parentheses, or under a minus, is written out too.
        gives("w ^ (2) / w - 1", "P.w ^ (2) / P.w - 1 mm");
        gives("w ^ -(-2) / w - 1", "P.w ^ -(-2) / P.w - 1 mm");
    }

    #[test]
    fn units_after_parentheses_and_calls_multiply() {
        gives("(n / 2) mm", "((P.n / 2) * 1 mm)");
        gives("round(n / 2) mm - 1", "(round(P.n / 2) * 1 mm) - 1 mm");
        gives("360 / (n) deg", "360 / ((P.n) * 1 deg)");
        gives("ln(n)", "log(P.n)");
        gives("log10(n)", "log10(P.n)");
    }

    #[test]
    fn numbers_freecad_misreads_are_written_shortest_or_refused() {
        gives("5. mm", "5 mm");
        gives("5.e3", "5e3");
        gives(&format!("1.{}", "0".repeat(38)), "1e0");
        gives(
            &format!("1.{}", "0".repeat(37)),
            &format!("1.{}", "0".repeat(37)),
        );
        gives("2147483647", "2147483647");
        gives("9223372036854780000 mm", "9.22337203685478e18 mm");
        gives("3000000000.5", "3000000000.5");
        gives("1e20", "1e20");
        for text in [
            "2147483648",
            "3e9",
            "9223372036854775808",
            "3000000000 mm",
            "w - 3000000000",
        ] {
            let refused = to_freecad(text).unwrap_err();
            assert!(refused.contains("32-bit integer"), "{text}: {refused}");
        }
    }

    #[test]
    fn a_foot_is_written_in_millimetres() {
        gives("1 ft", "(1 * 304.8 mm)");
        gives("w / 1.5 ft - 2", "P.w / (1.5 * 304.8 mm) - 2");
        gives("(n) ft + 1", "((P.n) * 304.8 mm) + 1 mm");
        gives("-2 ft", "-(2 * 304.8 mm)");
    }

    #[test]
    fn what_isnt_the_language_is_an_error() {
        for text in [
            "",
            "1 +",
            "w mm",
            "(1",
            "1 2",
            "sin",
            "x",
            "foo(1)",
            "1 % 2",
            "max(1; 2)",
            "mm",
            "w ^ n",
            "w ^ 2.5",
            "w ^ 3000000000",
            "1)",
        ] {
            assert!(to_freecad(text).is_err(), "{text}");
        }
        // An e with no digits after it is a word, and a unit alone no name.
        for (text, want) in [
            ("1e", "1e: Word(\"e\") after its end"),
            ("mm", "Some(Word(\"mm\")) where a value should be"),
        ] {
            assert_eq!(to_freecad(text), Err(want.to_owned()));
        }
        let nested = |deep: usize| format!("{}1{}", "(".repeat(deep), ")".repeat(deep));
        gives(&nested(DEPTH - 1), &nested(DEPTH - 1));
        assert_eq!(to_freecad(&nested(DEPTH)), Err("nests too deep".to_owned()));
        // How deep, not how many.
        let many = vec!["1"; 2 * DEPTH];
        gives(
            &format!("max({})", many.join(",")),
            &format!("max({})", many.join("; ")),
        );
        assert!(to_freecad("((w ^ 2000000000) ^ 2) ^ 2").is_err());
        // Each part is written once, however deep it is.
        let nested = format!("{}w{}", "(".repeat(60), " + 1)".repeat(60));
        assert!(to_freecad(&nested).unwrap().ends_with(" + 1 mm)"));
    }

    #[test]
    fn a_series_is_seen_wherever_it_is_and_only_there() {
        for (text, want) in [
            ("1 + 2", &[][..]),
            ("sqrt(4) + abs(-1) + min(1, 2)", &[]),
            ("2^3 + sin(1 deg) ^ 2", &["^", "sin"]),
            ("sin (30 deg)", &["sin"]),
            ("atan2(1, 2) + asin(1)", &["atan2", "asin"]),
            ("sinus + sin2", &[]),
            ("log(3)", &["log"]),
            ("cbrt(8) + cath(5, 3)", &["cbrt", "cath"]),
            ("stddev(1, 2) + average(1, 2)", &["stddev"]),
        ] {
            assert_eq!(series(text), want, "{text}");
            assert_eq!(is_approximate(text, &BTreeMap::new()), !want.is_empty());
        }
    }

    #[test]
    fn a_text_is_as_exact_as_the_parameters_it_reads_and_no_less() {
        // c reads b, which reads a's sine; d reads f alone; g and h read each other.
        let expressions: BTreeMap<String, String> = [
            ("a", "=sin(30 deg)"),
            ("b", "=a * 2"),
            ("c", "=b + 1"),
            ("d", "=sqrt(4) + f"),
            ("g", "=h + 1"),
            ("h", "=g / 2"),
        ]
        .map(|(name, text)| (name.to_owned(), text.to_owned()))
        .into();
        for (text, want) in [
            ("a", true),
            ("1 mm*b", true),
            ("2 * (c - 1)", true),
            ("d + f", false),
            ("g * h", false),
            // Not a word of its own: another name, and a unit's.
            ("aa + a_ + a1", false),
            ("f", false),
        ] {
            assert_eq!(is_approximate(text, &expressions), want, "{text}");
        }
    }
}
