//! An expression's value (sections 2.3 and 2.4): an f64 and a unit, each function's
//! operation sequence frozen on the `libm` crate, every result that isn't finite refused
//! at the operation that makes it.

use std::f64::consts::PI;
use std::fmt;

use crate::document::{Angle, Length};

use super::parse::{Form, Node, Op, Suffix};
use super::print::print;
use super::words::{DEGREES_PER_RADIAN, Function, Unit};

/// A value and its unit: millimetres and degrees, never rounded.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quantity {
    pub value: f64,
    pub unit: Unit,
}

impl Quantity {
    pub fn new(value: f64, unit: Unit) -> Self {
        Quantity { value, unit }
    }

    /// A length of `mm` millimetres.
    pub fn length(mm: f64) -> Self {
        Quantity::new(mm, Unit::LENGTH)
    }

    /// An angle of `degrees`.
    pub fn angle(degrees: f64) -> Self {
        Quantity::new(degrees, Unit::ANGLE)
    }

    /// A number with no unit.
    pub fn number(value: f64) -> Self {
        Quantity::new(value, Unit::NONE)
    }

    /// Its value as [`Display`](fmt::Display) writes it, without its unit: a length as the
    /// document writes a length (rounded to whole nanometres, `12`), an angle likewise (to
    /// whole nanodegrees), and anything else, or a length or angle past what the document
    /// holds, as its shortest round trip (`0.49999999999999994`, `1e31`). What `outline`
    /// writes after an expression (docs/design/m7.0-parameters.md, section 6.4).
    pub fn plain(&self) -> String {
        match self.unit {
            Unit::LENGTH => Length::rounded(self.value)
                .map_or_else(|| number(self.value), |length| length.to_string()),
            Unit::ANGLE => Angle::rounded(self.value)
                .map_or_else(|| number(self.value), |angle| angle.to_string()),
            _ => number(self.value),
        }
    }
}

/// As the refusals write it (section 4's `{value}`): a length as the document writes a
/// length, then ` mm` (`40 mm`); an angle likewise, then `°` (`30°`); a number with no
/// unit as its shortest round trip (`0.49999999999999994`); anything else as its shortest
/// round trip, then its unit (`1600 mm^2`). A length or an angle past what the document
/// holds is its shortest round trip, then ` mm` or `°` (`1e31 mm`).
impl fmt::Display for Quantity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.unit {
            Unit::LENGTH => write!(f, "{} mm", self.plain()),
            Unit::ANGLE => write!(f, "{}°", self.plain()),
            Unit::NONE => f.write_str(&self.plain()),
            unit => write!(f, "{} {}", self.plain(), unit.symbol()),
        }
    }
}

/// `value` as the refusals write it: its shortest decimal that reads back as it, plain
/// between 1e-7 and 1e16, with an exponent outside.
pub(crate) fn number(value: f64) -> String {
    let magnitude = value.abs();
    if magnitude == 0.0 || (1e-7..1e16).contains(&magnitude) {
        format!("{value}")
    } else {
        format!("{value:e}")
    }
}

/// Where the operands of `+`, `-`, `min`, `max`, `hypot`, and `atan2` are put together, for
/// the words of a refusal when their units don't agree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Verb {
    Add,
    Subtract,
    Compare,
    Hypot,
    Atan2,
}

/// Why an expression has no value (section 4.3).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Failure {
    /// Operands whose units don't agree: the first's and the first that differs from it.
    Mismatch {
        verb: Verb,
        first: Unit,
        other: Unit,
        column: usize,
    },
    /// Trigonometry of an argument with no unit, printed.
    Unitless {
        function: Function,
        argument: String,
    },
    /// A function of a unit it can't take.
    Takes { function: Function, unit: Unit },
    /// An exponent with a unit.
    Exponent { unit: Unit, column: usize },
    /// A square root of a unit with an odd exponent.
    Root { unit: Unit },
    /// A unit raised to an exponent that isn't whole.
    NotWhole { unit: Unit, exponent: f64 },
    /// A function's argument outside its domain, as the refusal writes it.
    Domain {
        function: Function,
        argument: String,
    },
    /// A negative base to an exponent that isn't whole, or zero to a negative one.
    PowerDomain {
        base: Quantity,
        exponent: f64,
        column: usize,
    },
    /// A division by zero.
    Zero { column: usize },
    /// A result that isn't finite, or a unit's exponent past an `i32`.
    Overflow { column: usize },
    /// A name no parameter has.
    Unknown(String),
}

/// What the evaluator reads a name's value from: a parameter's value by its name.
pub(crate) type Lookup<'s> = dyn Fn(&str) -> Option<Quantity> + 's;

/// `node`'s value, every name in it found by `lookup`.
pub(crate) fn evaluate(node: &Node, lookup: &Lookup<'_>) -> Result<Quantity, Failure> {
    let column = node.column;
    match &node.kind {
        Form::Number { value, unit, .. } => suffixed(Quantity::number(*value), *unit),
        Form::Pi => Ok(Quantity::number(PI)),
        Form::Name(name) => lookup(name).ok_or_else(|| Failure::Unknown(name.clone())),
        Form::Group { inner, unit } => suffixed(evaluate(inner, lookup)?, *unit),
        Form::Call {
            function,
            arguments,
            unit,
        } => {
            let values = arguments
                .iter()
                .map(|argument| evaluate(argument, lookup))
                .collect::<Result<Vec<_>, _>>()?;
            let value = call(*function, arguments, &values, column)?;
            suffixed(value, *unit)
        }
        Form::Negate(inner) => {
            let value = evaluate(inner, lookup)?;
            Ok(Quantity::new(-value.value, value.unit))
        }
        Form::Binary { op, left, right } => {
            let a = evaluate(left, lookup)?;
            let b = evaluate(right, lookup)?;
            match op {
                Op::Add | Op::Subtract => {
                    let verb = if *op == Op::Add {
                        Verb::Add
                    } else {
                        Verb::Subtract
                    };
                    let unit = agree(verb, &[(left, a), (right, b)], column)?;
                    let value = if *op == Op::Add {
                        a.value + b.value
                    } else {
                        a.value - b.value
                    };
                    finite(Quantity::new(value, unit), column)
                }
                Op::Multiply => {
                    let unit = combine(a.unit, b.unit, 1, column)?;
                    finite(Quantity::new(a.value * b.value, unit), column)
                }
                Op::Divide => {
                    if b.value == 0.0 {
                        return Err(Failure::Zero { column });
                    }
                    let unit = combine(a.unit, b.unit, -1, column)?;
                    finite(Quantity::new(a.value / b.value, unit), column)
                }
                Op::Power => power(a, b, column),
            }
        }
    }
}

/// `value` times its unit word's factor, one multiplication, and its unit times the word's.
fn suffixed(value: Quantity, unit: Option<Suffix>) -> Result<Quantity, Failure> {
    let Some(suffix) = unit else {
        return Ok(value);
    };
    let column = suffix.column;
    let unit = combine(value.unit, suffix.word.unit(), 1, column)?;
    finite(
        Quantity::new(value.value * suffix.word.factor(), unit),
        column,
    )
}

/// `a`'s exponents plus (`sign` 1) or minus (`sign` -1) `b`'s.
fn combine(a: Unit, b: Unit, sign: i32, column: usize) -> Result<Unit, Failure> {
    let add = |x: i32, y: i32| {
        y.checked_mul(sign)
            .and_then(|y| x.checked_add(y))
            .ok_or(Failure::Overflow { column })
    };
    Ok(Unit {
        length: add(a.length, b.length)?,
        angle: add(a.angle, b.angle)?,
    })
}

fn finite(value: Quantity, column: usize) -> Result<Quantity, Failure> {
    if value.value.is_finite() {
        Ok(value)
    } else {
        Err(Failure::Overflow { column })
    }
}

/// The unit operands put together by `verb` share (section 2.3): the first's that isn't a
/// bare literal, which each bare literal takes when it's a plain length or angle, a bare
/// literal otherwise having none; each operand's must then be the first's.
fn agree(verb: Verb, operands: &[(&Node, Quantity)], column: usize) -> Result<Unit, Failure> {
    let lent = operands
        .iter()
        .find(|(node, _)| !node.is_bare())
        .map(|(_, value)| value.unit)
        .filter(|unit| unit.lends_to_literals());
    let effective = |(node, value): &(&Node, Quantity)| {
        if node.is_bare() {
            lent.unwrap_or(Unit::NONE)
        } else {
            value.unit
        }
    };
    let mut units = operands.iter().map(effective);
    let first = units.next().unwrap_or(Unit::NONE);
    match units.find(|unit| *unit != first) {
        Some(other) => Err(Failure::Mismatch {
            verb,
            first,
            other,
            column,
        }),
        None => Ok(first),
    }
}

/// Whether `x` is a whole number.
fn whole(x: f64) -> bool {
    x.is_finite() && x.fract() == 0.0
}

/// `a ^ b`, and `pow(a, b)`: `libm::pow`, the exponent with no unit, a base with one only
/// to a whole exponent, which multiplies its exponents.
fn power(a: Quantity, b: Quantity, column: usize) -> Result<Quantity, Failure> {
    if b.unit != Unit::NONE {
        return Err(Failure::Exponent {
            unit: b.unit,
            column,
        });
    }
    let unit = if a.unit == Unit::NONE {
        Unit::NONE
    } else {
        if !whole(b.value) {
            return Err(Failure::NotWhole {
                unit: a.unit,
                exponent: b.value,
            });
        }
        // Whole, and inside an i32, or the exponents it multiplies overflow.
        let times = if b.value.abs() <= f64::from(i32::MAX) {
            b.value as i32
        } else {
            return Err(Failure::Overflow { column });
        };
        let scale = |x: i32| x.checked_mul(times).ok_or(Failure::Overflow { column });
        Unit {
            length: scale(a.unit.length)?,
            angle: scale(a.unit.angle)?,
        }
    };
    if a.value < 0.0 && !whole(b.value) {
        return Err(Failure::PowerDomain {
            base: a,
            exponent: b.value,
            column,
        });
    }
    // Zero to a negative power has no value: refused as `^`'s, never as a division,
    // which the column doesn't hold (Fable, 2026-12-17).
    if a.value == 0.0 && b.value < 0.0 {
        return Err(Failure::PowerDomain {
            base: a,
            exponent: b.value,
            column,
        });
    }
    finite(Quantity::new(libm::pow(a.value, b.value), unit), column)
}

/// A function's value (section 2.4's sequences).
fn call(
    function: Function,
    arguments: &[Node],
    values: &[Quantity],
    column: usize,
) -> Result<Quantity, Failure> {
    let first = values.first().copied().unwrap_or(Quantity::number(0.0));
    let second = values.get(1).copied().unwrap_or(Quantity::number(0.0));
    let x = first.value;
    let domain = |argument: String| Failure::Domain { function, argument };
    let unitless = |q: Quantity| {
        if q.unit == Unit::NONE {
            Ok(q.value)
        } else {
            Err(Failure::Takes {
                function,
                unit: q.unit,
            })
        }
    };
    let degrees = |radians: f64| radians * DEGREES_PER_RADIAN;
    let paired: Vec<(&Node, Quantity)> = arguments.iter().zip(values.iter().copied()).collect();
    let value = match function {
        Function::Sin | Function::Cos | Function::Tan => {
            if first.unit == Unit::NONE {
                let argument = arguments.first().map(print).unwrap_or_default();
                return Err(Failure::Unitless { function, argument });
            }
            if first.unit != Unit::ANGLE {
                return Err(Failure::Takes {
                    function,
                    unit: first.unit,
                });
            }
            let radians = silico_protocol::radians(x);
            let value = match function {
                Function::Sin => libm::sin(radians),
                Function::Cos => libm::cos(radians),
                _ => libm::tan(radians),
            };
            Quantity::number(value)
        }
        Function::Asin | Function::Acos => {
            let x = unitless(first)?;
            if !(-1.0..=1.0).contains(&x) {
                return Err(domain(number(x)));
            }
            let radians = if function == Function::Asin {
                libm::asin(x)
            } else {
                libm::acos(x)
            };
            Quantity::angle(degrees(radians))
        }
        Function::Atan => Quantity::angle(degrees(libm::atan(unitless(first)?))),
        Function::Atan2 => {
            let unit = agree(Verb::Atan2, &paired, column)?;
            let (y, x) = (first.value, second.value);
            if y == 0.0 && x == 0.0 {
                return Err(domain(format!(
                    "{} and {}",
                    Quantity::new(y, unit),
                    Quantity::new(x, unit)
                )));
            }
            Quantity::angle(degrees(libm::atan2(y, x)))
        }
        Function::Sqrt => {
            if first.unit.length % 2 != 0 || first.unit.angle % 2 != 0 {
                return Err(Failure::Root { unit: first.unit });
            }
            if x < 0.0 {
                return Err(domain(first.to_string()));
            }
            let unit = Unit {
                length: first.unit.length / 2,
                angle: first.unit.angle / 2,
            };
            Quantity::new(x.sqrt(), unit)
        }
        Function::Abs => Quantity::new(x.abs(), first.unit),
        Function::Min | Function::Max => {
            let unit = agree(Verb::Compare, &paired, column)?;
            let mut chosen = x;
            for value in values.iter().skip(1) {
                let better = if function == Function::Min {
                    value.value < chosen
                } else {
                    value.value > chosen
                };
                if better {
                    chosen = value.value;
                }
            }
            Quantity::new(chosen, unit)
        }
        Function::Floor => Quantity::new(libm::floor(x), first.unit),
        Function::Ceil => Quantity::new(libm::ceil(x), first.unit),
        Function::Round => Quantity::new(libm::round(x), first.unit),
        Function::Exp => Quantity::number(libm::exp(unitless(first)?)),
        Function::Ln | Function::Log10 => {
            let x = unitless(first)?;
            if x <= 0.0 {
                return Err(domain(number(x)));
            }
            Quantity::number(if function == Function::Ln {
                libm::log(x)
            } else {
                libm::log10(x)
            })
        }
        Function::Pow => return power(first, second, column),
        Function::Hypot => {
            let unit = agree(Verb::Hypot, &paired, column)?;
            Quantity::new(libm::hypot(first.value, second.value), unit)
        }
    };
    finite(value, column)
}
