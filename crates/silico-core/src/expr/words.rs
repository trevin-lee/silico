//! The language's words (docs/design/m7.0-parameters.md, sections 2.2 to 2.5): its seven
//! units, its nineteen functions, its one constant, and the words it reserves. Each is
//! matched exactly, in lower case, where the grammar takes it; a reserved word is matched
//! ignoring ASCII case, so `PI`, `Sin`, and `M` are reserved too.

use std::fmt;

/// A quantity's unit: its exponents of length (millimetres) and of angle (degrees), the
/// document's units. Lengths and angles are held in them, so a unit word is a factor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Unit {
    pub length: i32,
    pub angle: i32,
}

impl Unit {
    /// No unit: a number.
    pub const NONE: Unit = Unit {
        length: 0,
        angle: 0,
    };
    /// A length, in millimetres.
    pub const LENGTH: Unit = Unit {
        length: 1,
        angle: 0,
    };
    /// An angle, in degrees.
    pub const ANGLE: Unit = Unit {
        length: 0,
        angle: 1,
    };

    /// Whether a bare literal takes this unit beside it: a plain length or a plain angle
    /// (section 2.3).
    pub fn lends_to_literals(self) -> bool {
        self == Unit::LENGTH || self == Unit::ANGLE
    }

    /// The unit as its exponents write it: `mm`, `deg`, `mm^2`, `mm^-1 deg`; empty for none.
    pub fn symbol(self) -> String {
        let part = |word: &str, power: i32| match power {
            0 => None,
            1 => Some(word.to_owned()),
            _ => Some(format!("{word}^{power}")),
        };
        [part("mm", self.length), part("deg", self.angle)]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The unit in words, as the refusals name it (section 4's `{unit}`): `a length`, `an
    /// angle`, `a number with no unit`, or `a quantity in mm^2`, `a quantity in mm^-1 deg`;
    /// never an area or a volume.
    pub fn phrase(self) -> String {
        match (self.length, self.angle) {
            (0, 0) => "a number with no unit".to_owned(),
            (1, 0) => "a length".to_owned(),
            (0, 1) => "an angle".to_owned(),
            _ => format!("a quantity in {}", self.symbol()),
        }
    }
}

/// A unit word (section 2.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum UnitWord {
    Mm,
    Cm,
    M,
    In,
    Ft,
    Deg,
    Rad,
}

impl UnitWord {
    pub const ALL: [UnitWord; 7] = [
        UnitWord::Mm,
        UnitWord::Cm,
        UnitWord::M,
        UnitWord::In,
        UnitWord::Ft,
        UnitWord::Deg,
        UnitWord::Rad,
    ];

    pub fn word(self) -> &'static str {
        match self {
            UnitWord::Mm => "mm",
            UnitWord::Cm => "cm",
            UnitWord::M => "m",
            UnitWord::In => "in",
            UnitWord::Ft => "ft",
            UnitWord::Deg => "deg",
            UnitWord::Rad => "rad",
        }
    }

    /// The unit word `word` writes exactly, in lower case.
    pub fn from_word(word: &str) -> Option<UnitWord> {
        UnitWord::ALL.into_iter().find(|u| u.word() == word)
    }

    /// What the word is a unit of.
    pub fn unit(self) -> Unit {
        match self {
            UnitWord::Deg | UnitWord::Rad => Unit::ANGLE,
            _ => Unit::LENGTH,
        }
    }

    /// The factor to the held unit, millimetres or degrees; a radian's
    /// [`DEGREES_PER_RADIAN`].
    pub fn factor(self) -> f64 {
        match self {
            UnitWord::Mm | UnitWord::Deg => 1.0,
            UnitWord::Cm => 10.0,
            UnitWord::M => 1000.0,
            UnitWord::In => 25.4,
            UnitWord::Ft => 304.8,
            UnitWord::Rad => DEGREES_PER_RADIAN,
        }
    }
}

/// Degrees in a radian, computed once as `180.0 / PI` (section 2.3): a radian's factor and
/// what an inverse function's result is multiplied by.
pub(crate) const DEGREES_PER_RADIAN: f64 = 180.0 / std::f64::consts::PI;

/// How many arguments a function takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arity {
    Exactly(usize),
    TwoOrMore,
}

impl Arity {
    pub fn takes(self, count: usize) -> bool {
        match self {
            Arity::Exactly(n) => count == n,
            Arity::TwoOrMore => count >= 2,
        }
    }
}

impl fmt::Display for Arity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Arity::Exactly(1) => f.write_str("1 argument"),
            Arity::Exactly(n) => write!(f, "{n} arguments"),
            Arity::TwoOrMore => f.write_str("2 or more arguments"),
        }
    }
}

/// A function (section 2.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Function {
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Atan2,
    Sqrt,
    Abs,
    Min,
    Max,
    Floor,
    Ceil,
    Round,
    Exp,
    Ln,
    Log10,
    Pow,
    Hypot,
}

impl Function {
    pub const ALL: [Function; 19] = [
        Function::Sin,
        Function::Cos,
        Function::Tan,
        Function::Asin,
        Function::Acos,
        Function::Atan,
        Function::Atan2,
        Function::Sqrt,
        Function::Abs,
        Function::Min,
        Function::Max,
        Function::Floor,
        Function::Ceil,
        Function::Round,
        Function::Exp,
        Function::Ln,
        Function::Log10,
        Function::Pow,
        Function::Hypot,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Function::Sin => "sin",
            Function::Cos => "cos",
            Function::Tan => "tan",
            Function::Asin => "asin",
            Function::Acos => "acos",
            Function::Atan => "atan",
            Function::Atan2 => "atan2",
            Function::Sqrt => "sqrt",
            Function::Abs => "abs",
            Function::Min => "min",
            Function::Max => "max",
            Function::Floor => "floor",
            Function::Ceil => "ceil",
            Function::Round => "round",
            Function::Exp => "exp",
            Function::Ln => "ln",
            Function::Log10 => "log10",
            Function::Pow => "pow",
            Function::Hypot => "hypot",
        }
    }

    /// The function `name` writes exactly, in lower case.
    pub fn from_name(name: &str) -> Option<Function> {
        Function::ALL.into_iter().find(|f| f.name() == name)
    }

    pub fn arity(self) -> Arity {
        match self {
            Function::Atan2 | Function::Pow | Function::Hypot => Arity::Exactly(2),
            Function::Min | Function::Max => Arity::TwoOrMore,
            _ => Arity::Exactly(1),
        }
    }
}

/// The words reserved for nothing yet (section 2.5), each with what it is and what to write
/// instead, if anything (section 4.1).
const KEPT: [Kept; 10] = [
    ("e", "not a constant", Some("write exp(1)")),
    (
        "log",
        "not a function",
        Some("write ln for the natural log, or log10 for base 10"),
    ),
    ("tau", "not a constant", Some("write 2 * pi")),
    ("true", "kept for later", None),
    ("false", "kept for later", None),
    ("if", "kept for later", None),
    ("and", "kept for later", None),
    ("or", "kept for later", None),
    ("not", "kept for later", None),
    ("mod", "kept for later", None),
];

/// A word kept for nothing yet: the word in lower case, what it is, and what to write
/// instead.
type Kept = (&'static str, &'static str, Option<&'static str>);

/// A reserved word, as `word` writes it in any case.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reserved {
    Unit(UnitWord),
    Function(Function),
    Pi,
    /// One of the words kept for nothing yet: in lower case, what it is, and what to write
    /// instead.
    Kept(&'static str, &'static str, Option<&'static str>),
}

impl Reserved {
    /// The reserved word `word` writes, ignoring ASCII case; none if it isn't one.
    pub fn of(word: &str) -> Option<Reserved> {
        let lower = word.to_ascii_lowercase();
        if let Some(unit) = UnitWord::from_word(&lower) {
            return Some(Reserved::Unit(unit));
        }
        if let Some(function) = Function::from_name(&lower) {
            return Some(Reserved::Function(function));
        }
        if lower == "pi" {
            return Some(Reserved::Pi);
        }
        KEPT.into_iter()
            .find(|(kept, ..)| *kept == lower)
            .map(|(kept, what, instead)| Reserved::Kept(kept, what, instead))
    }

    /// The word as the grammar writes it, in lower case.
    pub fn word(self) -> &'static str {
        match self {
            Reserved::Unit(unit) => unit.word(),
            Reserved::Function(function) => function.name(),
            Reserved::Pi => "pi",
            Reserved::Kept(word, ..) => word,
        }
    }

    /// What it is (section 4's `{what it is}`): `a unit`, `a function`, `the constant pi`,
    /// `not a constant` (`e`, `tau`), `not a function` (`log`), or `kept for later`.
    pub fn what(self) -> &'static str {
        match self {
            Reserved::Unit(_) => "a unit",
            Reserved::Function(_) => "a function",
            Reserved::Pi => "the constant pi",
            Reserved::Kept(_, what, _) => what,
        }
    }

    /// What to write instead of the word as `written` (section 4.1): a kept word's own, in
    /// any case (`write exp(1)` for `e`); `write {its lower case}` for a word the grammar
    /// takes, written in another case, but for `M`, FreeCAD 1.1.3's arc minute, which may be
    /// either (Fable, 2026-12-19); and none otherwise.
    pub fn suggestion(self, written: &str) -> Option<String> {
        match self {
            Reserved::Kept(.., instead) => instead.map(str::to_owned),
            Reserved::Unit(UnitWord::M) if written == ARC_MINUTE => {
                Some("write m for metres, or (… / 60) deg for arc minutes".to_owned())
            }
            _ if written != self.word() => Some(format!("write {}", self.word())),
            _ => None,
        }
    }
}

/// A grammar word in another case that FreeCAD 1.1.3's lexer reads as a unit of its own:
/// `M`, an arc minute (`src/App/Expression.l`, line 327), the one such spelling among
/// Silico's reserved words (Fable, 2026-12-19).
const ARC_MINUTE: &str = "M";

/// Whether `word` is reserved in any case, so no parameter may be named it (section 2.5).
pub fn is_reserved(word: &str) -> bool {
    Reserved::of(word).is_some()
}
