//! Expression rows (M7.7; docs/design/m7.0-parameters.md, section 10; docs/ports/expressions.md,
//! section 8): expressions as typed, each evaluated by Silico (`silico_core::expr`, over a
//! document's parameters, through the gate) and by FreeCAD 1.1.3's expression engine
//! (`oracle.py`'s `expression_row`, over the same parameters in a VarSet), and each compared
//! with its answer by hand. The two agree, or M7.0 chose otherwise: then the row holds
//! FreeCAD's answer too, the design's section, and why, and a FreeCAD that answers anything
//! else is a difference. So nothing is excused: a disagreement the design doesn't list has no
//! section to name.
//!
//! Values are compared bit for bit, the sign of a zero aside, unless an operation no IEEE rule
//! rounds is in the expression ([`translate::series`]): then within [`SERIES_ULPS`], counted
//! as the doubles between the two (Fable, 2026-12-24). No row has a bound of its own.
//!
//! Where Silico gives a value, the row's text in FreeCAD's words ([`translate`]) is evaluated
//! too, and must agree: the words parametric cases ([`parametric`](crate::parametric)) drive
//! FreeCAD's features with are held to these rows.
//!
//! The rows are `expressions/cases.json` in an oracle directory, a JSON list of [`Row`]s.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value as Json, json};
use silico_core::document::{Checked, read};
use silico_core::expr::{Expression, Field, Quantity, Settled};

use crate::freecad;

pub mod translate;

use translate::{ANGLE, Dimension, LENGTH, NONE, translate};

/// The directory of expression rows in an oracle directory.
pub const DIR: &str = "expressions";
/// Its rows.
pub const CASES: &str = "cases.json";

/// How many doubles apart two answers may be where a function or `^` is in the expression:
/// libm's and each platform's are each within one or so of the true value, and the products by
/// 180/π and π/180 around them round once more a side.
pub const SERIES_ULPS: u64 = 4;

/// FreeCAD's base units, in the order its `Unit.Signature` gives their exponents.
const BASE_UNITS: [&str; 8] = ["mm", "kg", "s", "A", "K", "mol", "cd", "deg"];

/// A quantity: a double, and its base units' exponents, in [`BASE_UNITS`]' order. Written
/// `16 mm^2`, `2 mm^-1`, `0.5`, `inf mm`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Amount {
    pub value: f64,
    pub unit: [i32; 8],
}

impl Amount {
    fn parse(text: &str) -> Result<Amount, String> {
        let mut words = text.split(' ');
        let value: f64 = words
            .next()
            .unwrap_or("")
            .parse()
            .map_err(|_| format!("{text:?} doesn't start with a number"))?;
        let mut unit = [0; 8];
        for word in words {
            let (base, power) = word.split_once('^').unwrap_or((word, "1"));
            let power: i32 = power
                .parse()
                .map_err(|_| format!("{text:?}: {word} has no whole exponent"))?;
            let held = BASE_UNITS
                .iter()
                .zip(unit.iter_mut())
                .find(|(name, _)| **name == base);
            match held {
                Some((_, exponent)) if *exponent == 0 => *exponent = power,
                Some(_) => return Err(format!("{text:?} has {base} twice")),
                None => return Err(format!("{text:?}: {base} is no base unit")),
            }
        }
        let amount = Amount { value, unit };
        // One spelling of a unit: in order, an exponent of 1 left out, and none of 0.
        let spelt = amount.to_string();
        if spelt.split_once(' ').map(|(_, u)| u) != text.split_once(' ').map(|(_, u)| u) {
            return Err(format!("{text:?} is written {spelt:?}"));
        }
        Ok(amount)
    }

    /// Whether `self` and `other` are one quantity of one unit to `ulps` doubles, and how many
    /// are between them; a zero's sign aside, and a NaN as a NaN.
    fn apart(&self, other: &Amount, ulps: u64) -> Option<u64> {
        if self.unit != other.unit {
            return None;
        }
        if self.value.is_nan() || other.value.is_nan() {
            return (self.value.is_nan() && other.value.is_nan()).then_some(0);
        }
        // Doubles in order, as integers: -0 and 0 both 0.
        let place = |x: f64| {
            let magnitude = i128::from(x.to_bits() & (u64::MAX >> 1));
            if x.is_sign_negative() {
                -magnitude
            } else {
                magnitude
            }
        };
        let apart = u64::try_from((place(self.value) - place(other.value)).abs()).ok()?;
        (apart <= ulps).then_some(apart)
    }
}

impl std::fmt::Display for Amount {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.value)?;
        for (base, exponent) in BASE_UNITS.iter().zip(self.unit) {
            match exponent {
                0 => {}
                1 => write!(f, " {base}")?,
                n => write!(f, " {base}^{n}")?,
            }
        }
        Ok(())
    }
}

impl From<Quantity> for Amount {
    fn from(quantity: Quantity) -> Amount {
        let mut unit = [0; 8];
        unit[0] = quantity.unit.length;
        unit[7] = quantity.unit.angle;
        Amount {
            value: quantity.value,
            unit,
        }
    }
}

/// What an expression gives.
#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    Gives(Amount),
    /// A comparison's, FreeCAD's alone.
    Truth(bool),
    /// A Python object no property takes, by its type's name, FreeCAD's alone (`complex`).
    Object(String),
    /// Its refusal: Silico's whole message, or words FreeCAD's holds.
    Refuses(String),
}

impl std::fmt::Display for Answer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Answer::Gives(amount) => write!(f, "{amount}"),
            Answer::Truth(truth) => write!(f, "{truth}"),
            Answer::Object(kind) => write!(f, "a {kind}"),
            Answer::Refuses(message) => write!(f, "the refusal {message:?}"),
        }
    }
}

impl Answer {
    fn from_json(json: &Json) -> Result<Answer, String> {
        match json {
            Json::String(text) if text == "true" => Ok(Answer::Truth(true)),
            Json::String(text) if text == "false" => Ok(Answer::Truth(false)),
            Json::String(text) => Amount::parse(text).map(Answer::Gives),
            Json::Object(o) if o.len() == 1 => match (o.get("refuses"), o.get("gives_a")) {
                (Some(Json::String(message)), None) if !message.is_empty() => {
                    Ok(Answer::Refuses(message.clone()))
                }
                (None, Some(Json::String(kind))) => Ok(Answer::Object(kind.clone())),
                _ => Err(format!("{json} isn't an answer")),
            },
            _ => Err(format!("{json} isn't an answer")),
        }
    }

    /// How many doubles apart `self` and `other` are, if they're one answer to `ulps` of them.
    pub(crate) fn apart(&self, other: &Answer, ulps: u64) -> Option<u64> {
        match (self, other) {
            (Answer::Gives(a), Answer::Gives(b)) => a.apart(b, ulps),
            (Answer::Truth(a), Answer::Truth(b)) => (a == b).then_some(0),
            (Answer::Object(a), Answer::Object(b)) => (a == b).then_some(0),
            _ => None,
        }
    }
}

impl<'de> Deserialize<'de> for Answer {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Answer, D::Error> {
        Answer::from_json(&Json::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

/// FreeCAD's answer: one, or one a platform where it's the platform's (expressions.md N6),
/// each named as `platform` names it.
#[derive(Debug, Clone, PartialEq)]
pub enum Theirs {
    Everywhere(Answer),
    Each(BTreeMap<String, Answer>),
}

impl<'de> Deserialize<'de> for Theirs {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Theirs, D::Error> {
        let json = Json::deserialize(d)?;
        let read = match &json {
            Json::Object(o) if !o.contains_key("refuses") && !o.contains_key("gives_a") => o
                .iter()
                .map(|(platform, answer)| Ok((platform.clone(), Answer::from_json(answer)?)))
                .collect::<Result<_, String>>()
                .map(Theirs::Each),
            _ => Answer::from_json(&json).map(Theirs::Everywhere),
        };
        read.map_err(serde::de::Error::custom)
    }
}

/// This platform, as [`Theirs::Each`] names one: `linux-x86_64`, `macos-aarch64`.
pub fn platform() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

/// The field a row's expression goes into, whose rules its result meets: a field named
/// `value` of the kind, or for `Size` a box's `length`, whose own range it meets too.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    Length,
    Size,
    Angle,
    Number,
    Proportion,
    Count,
}

/// The texts FreeCAD's file and Silico's hold for a row's expression, and what FreeCAD's gives
/// when it's read back (expressions.md, section 1.11): `silico` is `null` where Silico refuses
/// the row.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Printed {
    #[serde(deserialize_with = "written")]
    pub silico: Option<String>,
    pub freecad: String,
    pub reads_back: Answer,
}

/// One row: an expression as typed, without its `=`, and both answers to it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    /// Where the row comes from: a row of expressions.md's section 2 (`P4`), a FreeCAD test
    /// (`TestSpreadsheet.test_cos B1`), or a section of the design (`m7.0 2.3`).
    pub from: Vec<String>,
    /// The parameters it reads, as a document's header holds them.
    #[serde(default)]
    pub parameters: Vec<Json>,
    pub text: String,
    /// The field it goes into; none for its value alone.
    #[serde(default)]
    pub into: Option<Target>,
    /// Silico's answer, by hand.
    pub silico: Answer,
    /// FreeCAD's, where it isn't Silico's.
    #[serde(default)]
    pub freecad: Option<Theirs>,
    /// The text that gives Silico's answer in FreeCAD, where the row's own doesn't; `null`
    /// where none does.
    #[serde(default, deserialize_with = "given")]
    pub spelled: Option<Option<String>>,
    /// Where the two answers differ, the design's section that chose Silico's, and why.
    #[serde(default)]
    pub section: Option<String>,
    #[serde(default)]
    pub why: Option<String>,
    #[serde(default)]
    pub printed: Option<Printed>,
}

/// A value that may be `null` but must be written.
fn written<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<T>, D::Error> {
    Option::deserialize(d)
}

/// A value that may be left out, and may be `null`, which isn't the same.
fn given<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

impl std::fmt::Display for Row {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.text)?;
        if let Some(into) = self.into {
            write!(f, " into a {}", format!("{into:?}").to_lowercase())?;
        }
        write!(f, " ({})", self.from.join(", "))
    }
}

impl Row {
    /// Whether the row says the two answer otherwise by the design's choice.
    pub fn differs(&self) -> bool {
        self.section.is_some()
    }

    /// Refuses a row that says more or less than one can.
    fn check(&self) -> Result<(), String> {
        let refuses = matches!(self.silico, Answer::Refuses(_));
        let all_refuse = match &self.freecad {
            None => false,
            Some(Theirs::Everywhere(answer)) => matches!(answer, Answer::Refuses(_)),
            Some(Theirs::Each(each)) => {
                !each.is_empty() && each.values().all(|a| matches!(a, Answer::Refuses(_)))
            }
        };
        let why = if self.from.is_empty() || self.from.iter().any(String::is_empty) {
            "comes from nowhere"
        } else if matches!(self.silico, Answer::Truth(_) | Answer::Object(_)) {
            "has Silico give what isn't a quantity, which no expression gives"
        } else if self.section.is_some() != self.why.is_some() {
            "gives a section without a reason, or a reason without a section"
        } else if refuses && self.freecad.is_none() {
            "is refused by Silico, and doesn't say what FreeCAD answers"
        } else if self.freecad.is_none() && self.differs() {
            "differs by a section of the design, and doesn't say what FreeCAD answers"
        } else if self.freecad.is_some() && !self.differs() && !(refuses && all_refuse) {
            "gives FreeCAD another answer, and no section of the design that chose Silico's"
        } else if self.differs() && refuses && all_refuse {
            "is refused by both, and so differs by no section"
        } else if refuses && self.spelled.is_some() {
            "is refused by Silico, and is spelled for FreeCAD"
        } else if !refuses && self.differs() != self.spelled.is_some() {
            "has to say how FreeCAD spells it, or null if it can't, if and only if they differ"
        } else {
            return Ok(());
        };
        Err(format!("the row {self} {why}"))
    }
}

/// The rows in `dir`'s [`DIR`]; none if it has none. Each reads its own text into its own
/// field over its own parameters.
pub fn load(dir: &Path) -> Result<Option<Vec<Row>>, String> {
    let path = dir.join(DIR).join(CASES);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("can't read {}: {e}", path.display())),
    };
    rows(&text)
        .map(Some)
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// The rows `text`, a JSON list, holds.
pub fn rows(text: &str) -> Result<Vec<Row>, String> {
    let rows: Vec<Row> = serde_json::from_str(text)
        .map_err(|e| format!("it isn't a list of expression rows: {e}"))?;
    if rows.is_empty() {
        return Err("it has no rows".to_owned());
    }
    let mut seen = BTreeSet::new();
    for row in &rows {
        row.check()?;
        let into = format!("{:?}", row.into);
        if !seen.insert((row.text.as_str(), into, json!(row.parameters).to_string())) {
            return Err(format!("two rows are {row}"));
        }
    }
    Ok(rows)
}

/// A document of `row`'s parameters, and a box whose length its expression is where it goes
/// into one.
fn document(row: &Row) -> Json {
    let features = if row.into == Some(Target::Size) {
        json!([{
            "id": "b0000001", "type": "box", "v": 1, "name": "Box", "position": [0, 0, 0],
            "length": format!("={}", row.text), "width": 1, "height": 1
        }])
    } else {
        json!([])
    };
    json!({
        "silico": 1,
        "units": {"length": "mm", "resolution": "1nm"},
        "naming": silico_core::naming::NAMING_SCHEME_NUMBER,
        "parameters": row.parameters,
        "features": features
    })
}

/// Silico's answer to `row`, and the canonical text its printer writes for it.
pub fn silico(row: &Row) -> (Answer, Option<String>) {
    match evaluated(row) {
        Ok((amount, canonical)) => (Answer::Gives(amount), Some(canonical)),
        Err(message) => (Answer::Refuses(message), None),
    }
}

fn evaluated(row: &Row) -> Result<(Amount, String), String> {
    let document =
        read(document(row).to_string().as_bytes()).map_err(|e| e.message().to_owned())?;
    let checked = Checked::new(document).map_err(|invalid| {
        let messages: Vec<&str> = invalid.errors().iter().map(|e| e.message()).collect();
        messages.join("; ")
    })?;
    let expression =
        Expression::parse(&format!("={}", row.text)).map_err(|e| e.message().to_owned())?;
    let scope = checked.parameters();
    let settled = |kind: Field| {
        expression
            .settle(scope, kind, "value")
            .map_err(|e| e.message().to_owned())
    };
    let quantity = match row.into {
        None => expression
            .evaluate(scope)
            .map_err(|e| e.message().to_owned())?,
        // The gate took the box, so its length is this.
        Some(Target::Length | Target::Size) => held(settled(Field::Length)?),
        Some(Target::Angle) => held(settled(Field::Angle)?),
        Some(Target::Number) => held(settled(Field::Number)?),
        Some(Target::Proportion) => held(settled(Field::Proportion)?),
        Some(Target::Count) => held(settled(Field::Count)?),
    };
    let canonical = expression.canonical().trim_start_matches('=').to_owned();
    Ok((quantity.into(), canonical))
}

/// What a field holds, as the nearest double of its decimal.
fn held(settled: Settled) -> Quantity {
    match settled {
        Settled::Length(length) => Quantity::length(length.mm()),
        Settled::Angle(angle) => Quantity::angle(angle.degrees()),
        Settled::Proportion(proportion) => Quantity::number(proportion.fraction()),
        // A row's count is small enough to be a double exactly.
        Settled::Count(count) => Quantity::number(count as f64),
        Settled::Number(number) => Quantity::number(number),
    }
}

/// A parameter for FreeCAD's VarSet: its name, its kind, and its value or its expression in
/// FreeCAD's words.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FreecadParameter {
    pub name: String,
    pub kind: String,
    pub value: Option<f64>,
    pub expression: Option<String>,
}

/// A row for `oracle.py`: its texts are the row's as typed, then in FreeCAD's words where
/// there are any.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FreecadRow {
    name: String,
    expression: Job,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct Job {
    parameters: Vec<FreecadParameter>,
    into: Option<Target>,
    texts: Vec<String>,
    printed: bool,
}

/// A parameter of a row, as its JSON has it: a row's parameters go to both sides as typed.
fn parameter(json: &Json) -> Result<(FreecadParameter, Dimension), String> {
    let text = |member: &str| {
        json.get(member)
            .and_then(Json::as_str)
            .map(str::to_owned)
            .ok_or_else(|| format!("the parameter {json} has no {member}"))
    };
    let kind = text("kind")?;
    let dimension = match kind.as_str() {
        "length" => LENGTH,
        "angle" => ANGLE,
        "number" => NONE,
        _ => return Err(format!("the parameter {json} is of no kind")),
    };
    let value = json.get("value").and_then(Json::as_f64);
    let expression = json
        .get("value")
        .and_then(Json::as_str)
        .and_then(|e| e.strip_prefix('='))
        .map(str::to_owned);
    if value.is_none() && expression.is_none() {
        return Err(format!("the parameter {json} has no value"));
    }
    let parameter = FreecadParameter {
        name: text("name")?,
        kind,
        value,
        expression,
    };
    Ok((parameter, dimension))
}

/// `row`'s text in FreeCAD's words, or why it has none.
fn spelled(row: &Row) -> Result<String, String> {
    let dimensions = row
        .parameters
        .iter()
        .map(|p| parameter(p).map(|(p, dimension)| (p.name, dimension)))
        .collect::<Result<_, _>>()?;
    translate(&row.text, &dimensions, &str::to_owned)
}

impl FreecadRow {
    fn new(row: &Row) -> Result<FreecadRow, String> {
        let mut texts = vec![row.text.clone()];
        if !matches!(row.silico, Answer::Refuses(_)) {
            texts.extend(spelled(row).ok());
        }
        Ok(FreecadRow {
            name: row.to_string(),
            expression: Job {
                parameters: row
                    .parameters
                    .iter()
                    .map(|p| parameter(p).map(|(p, _)| p))
                    .collect::<Result<_, _>>()?,
                into: row.into,
                texts,
                printed: row.printed.is_some(),
            },
        })
    }
}

/// What FreeCAD made of a row: an answer to each text, and what its file held.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Evaluated {
        answers: Vec<Given>,
        printed: Option<FreecadPrinted>,
    },
    /// `oracle.py` failed on it, so nothing was compared.
    Failed(String),
    /// FreeCAD crashed or hung on it.
    Lost(String),
}

/// FreeCAD's answer to one text, as `oracle.py` gives it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Given {
    /// A quantity: its double's bits, in hexadecimal, and its unit.
    Gives {
        bits: String,
        unit: [i32; 8],
    },
    Truth(bool),
    /// A Python object of another type, by its name.
    Other(String),
    Refused(String),
}

/// What FreeCAD's file held for a text, and what that gives.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct FreecadPrinted {
    pub text: String,
    pub reads_back: Given,
}

impl Given {
    /// The answer, its refusal FreeCAD's whole message.
    pub fn answer(&self) -> Result<Answer, String> {
        match self {
            Given::Gives { bits, unit } => Ok(Answer::Gives(Amount {
                value: u64::from_str_radix(bits, 16)
                    .map(f64::from_bits)
                    .map_err(|_| format!("FreeCAD's value {bits:?} isn't a double's bits"))?,
                unit: *unit,
            })),
            Given::Truth(truth) => Ok(Answer::Truth(*truth)),
            Given::Refused(message) => Ok(Answer::Refuses(message.clone())),
            Given::Other(kind) => Ok(Answer::Object(kind.clone())),
        }
    }
}

/// What FreeCAD answers to each of `rows`, in order.
pub fn freecad(rows: &[Row]) -> Result<Vec<Outcome>, String> {
    let jobs: Vec<FreecadRow> = rows.iter().map(FreecadRow::new).collect::<Result<_, _>>()?;
    let outcomes = freecad::run_as(&jobs, Outcome::Lost)?;
    if outcomes.len() != rows.len() {
        return Err(format!(
            "FreeCAD's side gave {} outcomes for {} rows",
            outcomes.len(),
            rows.len()
        ));
    }
    Ok(outcomes)
}

/// A row compared: how it isn't as it says, and how many doubles apart its answers were, for
/// each operation no IEEE rule rounds.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Compared {
    pub how: Vec<String>,
    /// Silico's answer from FreeCAD's, where both give the row's value.
    pub apart: Option<u64>,
    /// How far Silico's is from the answer by hand, and FreeCAD's from the answer it's to give.
    pub silico_apart: u64,
    pub freecad_apart: u64,
}

/// How `ours` (Silico's answer and its canonical text) and `theirs` (FreeCAD's), here on
/// `platform`, aren't what `row` says.
pub fn compare(
    row: &Row,
    (ours, canonical): &(Answer, Option<String>),
    theirs: &Outcome,
    platform: &str,
) -> Compared {
    let mut found = Compared::default();
    if let Err(how) = compared(
        row,
        ours,
        canonical.as_deref(),
        theirs,
        platform,
        &mut found,
    ) {
        found.how.push(how);
    }
    found
}

/// [`compare`]'s, the differences that leave the rest comparable in `found`, and one that
/// doesn't as an error.
fn compared(
    row: &Row,
    ours: &Answer,
    canonical: Option<&str>,
    theirs: &Outcome,
    platform: &str,
    found: &mut Compared,
) -> Result<(), String> {
    let texts = row
        .parameters
        .iter()
        .filter_map(|p| p.get("value")?.as_str())
        .chain([row.text.as_str()]);
    let ulps = if texts.into_iter().any(translate::is_series) {
        SERIES_ULPS
    } else {
        0
    };
    let by_hand = match (&row.silico, ours) {
        (Answer::Refuses(want), Answer::Refuses(got)) => (want == got).then_some(0),
        (want, got) => want.apart(got, ulps),
    };
    match by_hand {
        Some(apart) => found.silico_apart = apart,
        None => found.how.push(format!(
            "Silico gives {ours}, and by hand it's {}",
            row.silico
        )),
    }
    let (answers, printed) = match theirs {
        Outcome::Evaluated { answers, printed } => (answers, printed),
        Outcome::Failed(why) => return Err(format!("FreeCAD's side failed: {why}")),
        Outcome::Lost(why) => return Err(format!("FreeCAD {why}")),
    };
    let typed = answers.first().ok_or("FreeCAD gave no answer")?.answer()?;
    let want = match &row.freecad {
        None => &row.silico,
        Some(Theirs::Everywhere(answer)) => answer,
        Some(Theirs::Each(each)) => each
            .get(platform)
            .ok_or_else(|| format!("no answer of FreeCAD's is given for {platform}"))?,
    };
    let as_said = match (want, &typed) {
        (Answer::Refuses(phrase), Answer::Refuses(got)) => got.contains(phrase).then_some(0),
        (want, got) => want.apart(got, ulps),
    };
    match as_said {
        Some(apart) => found.freecad_apart = apart,
        None => found
            .how
            .push(format!("FreeCAD gives {typed}, and is said to give {want}")),
    }
    // Silico's from FreeCAD's themselves, not each from the hand's.
    let between = ours.apart(&typed, ulps);
    if !matches!(ours, Answer::Refuses(_)) {
        match (between, row.differs()) {
            (Some(apart), false) => found.apart = Some(apart),
            (None, false) => found
                .how
                .push(format!("Silico gives {ours}, and FreeCAD {typed}")),
            (Some(_), true) => found.how.push(format!(
                "Silico gives {ours}, and FreeCAD {typed}, which agree, though the row says they \
                 differ by section {}",
                row.section.as_deref().unwrap_or("")
            )),
            (None, true) => {}
        }
        translation(row, ours, answers.get(1), ulps, found)?;
    }
    match (&row.printed, printed) {
        (None, None) => Ok(()),
        (Some(want), Some(got)) => {
            if want.silico.as_deref() != canonical {
                found.how.push(format!(
                    "Silico writes {canonical:?}, and by hand it's {:?}",
                    want.silico
                ));
            }
            if want.freecad != got.text {
                found.how.push(format!(
                    "FreeCAD's file holds {:?}, and is said to hold {:?}",
                    got.text, want.freecad
                ));
            }
            let back = got.reads_back.answer()?;
            if want.reads_back.apart(&back, ulps).is_none() {
                found.how.push(format!(
                    "FreeCAD reads its own text back as {back}, and is said to read {}",
                    want.reads_back
                ));
            }
            Ok(())
        }
        _ => Err("FreeCAD gives a printed text if and only if the row has one".to_owned()),
    }
}

/// Checks the row's text in FreeCAD's words: FreeCAD's answer to it is Silico's, unless the row
/// says no words give it.
fn translation(
    row: &Row,
    ours: &Answer,
    given: Option<&Given>,
    ulps: u64,
    found: &mut Compared,
) -> Result<(), String> {
    let text = spelled(row);
    let answer = match (&text, given) {
        (Ok(_), Some(given)) => Some(given.answer()?),
        (Err(_), None) => None,
        _ => {
            return Err(
                "FreeCAD answers a spelling the row hasn't, or not the one it has".to_owned(),
            );
        }
    };
    let agrees = answer
        .as_ref()
        .and_then(|answer| ours.apart(answer, ulps))
        .is_some();
    let said = match (&row.spelled, &text) {
        // The row's own text agrees, so its words must; or it's spelled so.
        (None, Ok(_)) => agrees,
        (Some(Some(want)), Ok(got)) => {
            if want != got {
                found.how.push(format!(
                    "in FreeCAD's words it's {got:?}, and is said to be {want:?}"
                ));
            }
            agrees
        }
        (Some(None), _) => {
            if agrees {
                found.how.push(format!(
                    "FreeCAD's words {text:?} give Silico's answer, and the row says none do"
                ));
            }
            return Ok(());
        }
        (_, Err(why)) => {
            found
                .how
                .push(format!("it can't be put in FreeCAD's words: {why}"));
            return Ok(());
        }
    };
    if !said && let (Ok(text), Some(answer)) = (&text, &answer) {
        found.how.push(format!(
            "FreeCAD gives {answer} for it in its own words, {text:?}, and Silico {ours}"
        ));
    }
    Ok(())
}

/// Every row compared, and what they come to.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Report {
    /// Each row that isn't as it says, and how.
    pub differences: Vec<String>,
    /// Rows where the two give one value; where both refuse; and where they differ, by the
    /// design's section that chose so.
    pub agree: usize,
    pub both_refuse: usize,
    pub differ: BTreeMap<String, usize>,
    /// The most doubles between Silico's answer and FreeCAD's, Silico's and the hand's, and
    /// FreeCAD's and the hand's, for each operation no IEEE rule rounds, over the rows it's in.
    pub apart: BTreeMap<&'static str, [u64; 3]>,
}

impl Report {
    pub fn rows(&self) -> usize {
        self.agree + self.both_refuse + self.differ.values().sum::<usize>()
    }
}

impl std::fmt::Display for Report {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let chosen: usize = self.differ.values().sum();
        write!(
            f,
            "{} expression rows: {} agree, {} are refused by both, and {chosen} differ by \
             docs/design/m7.0-parameters.md",
            self.rows(),
            self.agree,
            self.both_refuse
        )?;
        for (i, (section, count)) in self.differ.iter().enumerate() {
            let lead = if i == 0 { ": " } else { ", " };
            write!(f, "{lead}{count} by section {section}")?;
        }
        write!(f, "\nthe most doubles between Silico and FreeCAD")?;
        for (i, (name, [apart, ..])) in self.apart.iter().enumerate() {
            let lead = if i == 0 { ": " } else { ", " };
            write!(f, "{lead}{name} {apart}")?;
        }
        Ok(())
    }
}

/// `rows` compared with each side's answers, here on `platform`.
pub fn report(
    rows: &[Row],
    ours: &[(Answer, Option<String>)],
    theirs: &[Outcome],
    platform: &str,
) -> Report {
    let mut report = Report::default();
    for ((row, ours), theirs) in rows.iter().zip(ours).zip(theirs) {
        let compared = compare(row, ours, theirs, platform);
        if !compared.how.is_empty() {
            report
                .differences
                .push(format!("the row {row}: {}", compared.how.join("; ")));
        }
        match (&row.section, &row.silico) {
            (Some(section), _) => *report.differ.entry(section.clone()).or_default() += 1,
            (None, Answer::Refuses(_)) => report.both_refuse += 1,
            (None, _) => report.agree += 1,
        }
        for name in translate::series(&row.text) {
            let worst = report.apart.entry(name).or_default();
            let found = [
                compared.apart.unwrap_or(0),
                compared.silico_apart,
                compared.freecad_apart,
            ];
            for (worst, found) in worst.iter_mut().zip(found) {
                *worst = (*worst).max(found);
            }
        }
    }
    report
}

/// Every row evaluated by both sides, and compared.
pub fn run(rows: &[Row]) -> Result<Report, String> {
    let ours: Vec<_> = rows.iter().map(silico).collect();
    let theirs = freecad(rows)?;
    Ok(report(rows, &ours, &theirs, &platform()))
}
