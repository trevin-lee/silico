//! Parametric cases (M7.7; docs/design/m7.0-parameters.md, section 10; docs/ports/expressions.md,
//! section 8): documents whose parameters, feature fields, and sketch dimensions are
//! expressions ([`MODELS`]), each a document of sketch-feature cases ([`features`]). Silico
//! rebuilds one as any document, its expressions worked out by the gate. FreeCAD 1.1.3 is
//! given its parameters as a VarSet and its features' expressions in FreeCAD's words
//! ([`translate`]), each bound to the property that holds its field, so FreeCAD's own engine
//! drives FreeCAD's build; each bound property holds another number first, so a build that
//! took no expression is another solid.
//!
//! Compared, for each case: every parameter's value and every bound property's, as an
//! expression row's are ([`expressions`]: bit for bit, or within [`SERIES_ULPS`] where an
//! operation no IEEE rule rounds is in it or in a parameter it reads); the two solids, as a
//! sketch-feature case's; and Silico's with the values worked by hand in the case's note.
//!
//! A sketch with a driven dimension is given to FreeCAD with its constraints
//! ([`sketch::freecad_sketch`]), solved there, and has to be fully defined. A sketch with
//! none is at the coordinates the document stores, as every sketch-feature case's is.
//!
//! The parametric bracket's four variants (M7.0, section 10: M7.6's document) join
//! [`MODELS`] once M7.6 has recorded it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};
use silico_core::document::{Document, Feature, Operation, ParameterKind, ParameterValue};
use silico_core::expr::{Expression, Field, Quantity};
use silico_core::sketch::Translation;

use crate::Difference;
use crate::compare::{Measured, Outcome as Solid};
use crate::expressions::translate::{ANGLE, Dimension, LENGTH, NONE, is_series, translate};
use crate::expressions::{Amount, Answer, FreecadParameter, Given, SERIES_ULPS};
use crate::features::{self, Cases, FeatureCase, PartDesignFeature};
use crate::freecad;
use crate::sketch;

/// The documents of parametric cases in an oracle directory.
pub const MODELS: [&str; 3] = [
    "expressions.silico",
    "expressions-tapered.silico",
    "expressions-turned.silico",
];

/// One document of parametric cases.
#[derive(Debug, Clone)]
pub struct Model {
    pub file: &'static str,
    pub cases: Cases,
    /// Its parameters for FreeCAD's VarSet, in the document's order.
    parameters: Vec<FreecadParameter>,
    /// Those whose value has an operation no IEEE rule rounds in it, or in a parameter it
    /// reads.
    approximate: BTreeSet<String>,
    dimensions: BTreeMap<String, Dimension>,
}

/// The [`MODELS`] in `dir`, in that order; those it hasn't, left out.
pub fn load(dir: &Path) -> Result<Vec<Model>, String> {
    let mut found = Vec::new();
    for file in MODELS {
        if let Some(cases) = features::load_file(dir, file)? {
            found.push(Model::new(file, cases).map_err(|e| format!("{file}: {e}"))?);
        }
    }
    Ok(found)
}

/// What FreeCAD calls the parameter `name`: with a prefix, so none is a name FreeCAD has for
/// something else (a VarSet's `Label`).
fn freecad_name(name: &str) -> String {
    format!("p_{name}")
}

/// A field's kind's unit.
fn dimension(kind: Field) -> Dimension {
    match kind {
        Field::Length => LENGTH,
        Field::Angle => ANGLE,
        Field::Proportion | Field::Count | Field::Number => NONE,
    }
}

/// The parameter `name`'s value, in its unit, as the gate has it.
fn held(cases: &Cases, name: &str) -> Option<f64> {
    let mut parameters = cases.document.parameters().iter();
    parameters.find(|(n, _)| n == name).map(|(_, q)| q.value)
}

/// `text`, an expression as the document writes it, with its `=`.
fn parsed(text: &str) -> Result<Expression, String> {
    Expression::parse(text).map_err(|e| e.message().to_owned())
}

impl Model {
    fn new(file: &'static str, cases: Cases) -> Result<Model, String> {
        let document = cases.document.document();
        let mut dimensions = BTreeMap::new();
        for p in &document.parameters {
            let unit = match p.kind {
                ParameterKind::Length => LENGTH,
                ParameterKind::Angle => ANGLE,
                ParameterKind::Number => NONE,
            };
            dimensions.insert(p.name.clone(), unit);
        }
        let mut parameters = Vec::new();
        for p in &document.parameters {
            let (value, expression) = match &p.value {
                ParameterValue::Expression(text) => {
                    let text = text.strip_prefix('=').unwrap_or(text);
                    let text = translate(text, &dimensions, &freecad_name)
                        .map_err(|e| format!("{}: {e}", p.name))?;
                    (None, Some(text))
                }
                _ => (held(&cases, &p.name), None),
            };
            parameters.push(FreecadParameter {
                name: freecad_name(&p.name),
                kind: p.kind.as_str().to_owned(),
                value,
                expression,
            });
        }
        let approximate = approximate(document)?;
        Ok(Model {
            file,
            cases,
            parameters,
            approximate,
            dimensions,
        })
    }

    /// `text`, a feature's expression, in FreeCAD's words from outside the VarSet.
    fn words(&self, text: &str) -> Result<String, String> {
        let name = |name: &str| format!("Parameters.{}", freecad_name(name));
        translate(
            text.strip_prefix('=').unwrap_or(text),
            &self.dimensions,
            &name,
        )
    }

    /// `case`, its references described ([`features::describe`]), for `oracle.py`'s
    /// `parametric`: its features, each with its expressions, and each sketch that has any
    /// with its constraints.
    fn job(&self, case: &FeatureCase) -> Result<Job, String> {
        let mut driven = Vec::new();
        for model in &case.model {
            let feature = self.feature(model.id())?;
            let mut one = Driven {
                feature: model.clone(),
                expressions: Vec::new(),
                constraints: Vec::new(),
            };
            if let Operation::Sketch(_) = &feature.operation {
                if !feature.expressions.is_empty() {
                    one.constraints = self
                        .constraints(feature, model)
                        .map_err(|e| format!("{}: {e}", feature.id))?;
                }
            } else {
                for (path, text) in &feature.expressions {
                    one.expressions.push(Bound {
                        path: path.clone(),
                        property: property(model, path).ok_or_else(|| {
                            format!(
                                "{}'s {path} is an expression, which the harness can't give FreeCAD's feature",
                                feature.id
                            )
                        })?,
                        text: self
                            .words(text)
                            .map_err(|e| format!("{} {path}: {e}", feature.id))?,
                    });
                }
            }
            driven.push(one);
        }
        Ok(Job {
            name: case.name.clone(),
            parametric: Parametric {
                parameters: self.parameters.clone(),
                features: driven,
            },
        })
    }

    fn feature(&self, id: &str) -> Result<&Feature, String> {
        self.cases
            .document
            .document()
            .features
            .iter()
            .find(|f| f.id.as_str() == id)
            .ok_or_else(|| format!("{id} isn't a feature"))
    }

    /// The constraints of the sketch `feature`, whose curves FreeCAD draws as `model` has
    /// them, in FreeCAD's terms, each dimension an expression drives bound to it.
    fn constraints(
        &self,
        feature: &Feature,
        model: &PartDesignFeature,
    ) -> Result<Vec<Constraint>, String> {
        let Operation::Sketch(drawn) = &feature.operation else {
            return Err("it isn't a sketch".to_owned());
        };
        let translation = Translation::new(drawn).map_err(|e| e.to_string())?;
        let translated = sketch::freecad_sketch(drawn, &translation)?;
        // The constraints name curves by their places, so both lists are in one order.
        let geometry = match model {
            PartDesignFeature::Sketch { geometry, .. }
            | PartDesignFeature::SketchOnDatum { geometry, .. } => geometry,
            _ => return Err("FreeCAD isn't given it as a sketch".to_owned()),
        };
        if !geometry
            .iter()
            .map(features::SketchGeometry::id)
            .eq(translated.elements.iter().map(String::as_str))
        {
            return Err("its curves aren't in the order of their IDs".to_owned());
        }
        let mut unbound: BTreeMap<&str, &str> = feature
            .expressions
            .iter()
            .map(|(path, text)| (path.as_str(), text.as_str()))
            .collect();
        let mut constraints = Vec::new();
        for c in translated.constraints {
            if c.locked.is_some() {
                return Err(
                    "it has a tangency at an end, whose direction FreeCAD would take from where \
                     the harness moves the sketch to"
                        .to_owned(),
                );
            }
            let path = c.id.as_ref().map(|id| format!("constraints.{id}.value"));
            let text = path.as_deref().and_then(|path| unbound.remove(path));
            let bound = text.map(|text| self.words(text)).transpose()?;
            constraints.push(Constraint {
                kind: c.kind,
                ints: c.ints,
                value: c.value,
                driving: c.driving,
                name: bound.is_some().then_some(c.id).flatten(),
                path: bound.is_some().then_some(path).flatten(),
                expression: bound,
            });
        }
        match unbound.keys().next() {
            None => Ok(constraints),
            Some(path) => Err(format!(
                "{path} is an expression, and no constraint's value"
            )),
        }
    }

    /// How what FreeCAD's parameters and driven properties hold for `case` isn't what Silico
    /// works the same expressions out to: each parameter's, and each expression's of a feature
    /// the case is built from, none left out.
    fn values(
        &self,
        case: &FeatureCase,
        parameters: &[Given],
        fields: &[Held],
    ) -> Result<Vec<String>, String> {
        let mut found = Vec::new();
        let ours = self.cases.document.parameters();
        if ours.len() != parameters.len() {
            return Err(format!(
                "FreeCAD gave {} parameters for {}",
                parameters.len(),
                ours.len()
            ));
        }
        for ((name, ours), theirs) in ours.iter().zip(parameters) {
            let exact = !self.approximate.contains(name);
            found.extend(unlike(
                &format!("the parameter {name}"),
                *ours,
                theirs,
                exact,
            )?);
        }
        let mut written = BTreeSet::new();
        for model in &case.model {
            let feature = self.feature(model.id())?;
            let paths = feature.expressions.keys();
            written.extend(paths.map(|path| (feature.id.as_str(), path.as_str())));
        }
        let held: BTreeMap<(&str, &str), &Given> = fields
            .iter()
            .map(|h| ((h.feature.as_str(), h.path.as_str()), &h.holds))
            .collect();
        if held.len() != fields.len() || !held.keys().eq(written.iter()) {
            return Err(format!(
                "{}: FreeCAD drove {:?}, and the document's expressions are at {written:?}",
                case.name,
                held.keys().collect::<Vec<_>>()
            ));
        }
        for ((id, path), theirs) in held {
            let feature = self.feature(id)?;
            let text = feature
                .expressions
                .get(path)
                .ok_or_else(|| format!("{id} {path} has no expression"))?;
            let expression = parsed(text)?;
            let ours = expression
                .evaluate(self.cases.document.parameters())
                .map_err(|e| e.to_string())?;
            // A sketch's angle FreeCAD holds in radians, and gives back in degrees.
            let turned = matches!(feature.operation, Operation::Sketch(_))
                && Amount::from(ours).unit == Amount::from(Quantity::angle(0.0)).unit;
            let exact = !turned
                && !is_series(text)
                && !expression
                    .names()
                    .iter()
                    .any(|n| self.approximate.contains(*n));
            found.extend(unlike(&format!("{id} {path}"), ours, theirs, exact)?);
        }
        Ok(found)
    }
}

/// How `what`, which Silico works out to `ours`, isn't what FreeCAD's holds.
fn unlike(
    what: &str,
    ours: Quantity,
    theirs: &Given,
    exact: bool,
) -> Result<Option<String>, String> {
    let (ours, theirs) = (Answer::Gives(ours.into()), theirs.answer()?);
    let ulps = if exact { 0 } else { SERIES_ULPS };
    Ok(ours
        .apart(&theirs, ulps)
        .is_none()
        .then(|| format!("{what} is {ours} in Silico, and FreeCAD's holds {theirs}")))
}

/// The parameters of `document` whose value has an operation no IEEE rule rounds in it, or
/// reads one that has.
fn approximate(document: &Document) -> Result<BTreeSet<String>, String> {
    let mut found = BTreeSet::new();
    loop {
        let before = found.len();
        for p in &document.parameters {
            if let ParameterValue::Expression(text) = &p.value
                && (is_series(text) || parsed(text)?.names().iter().any(|n| found.contains(*n)))
            {
                found.insert(p.name.clone());
            }
        }
        if found.len() == before {
            return Ok(found);
        }
    }
}

/// The property of FreeCAD's feature for `feature` that holds the field at `path`; none for a
/// field the harness gives FreeCAD another way (a construction plane's distance and angle,
/// its case's hand-written attachment).
fn property(feature: &PartDesignFeature, path: &str) -> Option<String> {
    use PartDesignFeature as F;
    let named = match (feature, path) {
        (F::Pad(_) | F::Pocket(_), "extent.length") => "Length",
        (F::Pad(_) | F::Pocket(_), "extent.length2") => "Length2",
        (F::Revolution(_) | F::Groove(_), "extent.angle") => "Angle",
        (F::PolarPattern(_), "count") => "Occurrences",
        (F::PolarPattern(p), "distribution.angle") if p.mode == "Extent" => "Angle",
        (F::PolarPattern(_), "distribution.angle") => "Offset",
        (F::LinearPattern(p), _) => {
            let (place, rest) = path.strip_prefix("directions.")?.split_once('.')?;
            let place: usize = place.parse().ok()?;
            let named = match (rest, p.directions.get(place)?.mode) {
                ("count", _) => "Occurrences",
                ("distribution.length", "Extent") => "Length",
                ("distribution.length", _) => "Offset",
                _ => return None,
            };
            return Some(format!("{named}{}", if place == 0 { "" } else { "2" }));
        }
        (F::Thickness(_), "thickness") => "Value",
        (F::Draft(_), "angle") => "Angle",
        (F::Fillet(_), "radius") => "Radius",
        (F::Hole(_), "diameter") => "Diameter",
        (F::Hole(_), "head.diameter") => "HoleCutDiameter",
        (F::Hole(_), "head.depth") => "HoleCutDepth",
        (F::Hole(_), "head.angle") => "HoleCutCountersinkAngle",
        (F::Hole(_), "extent.depth") => "Depth",
        (F::Hole(_), "extent.drill_point.angle") => "DrillPointAngle",
        (F::AdditiveHelix(_) | F::SubtractiveHelix(_), "extent.pitch") => "Pitch",
        (F::AdditiveHelix(_) | F::SubtractiveHelix(_), "extent.height") => "Height",
        (F::AdditiveHelix(_) | F::SubtractiveHelix(_), "extent.turns") => "Turns",
        (F::Datum(_), "method.at") => "MapPathParameter",
        _ => return None,
    };
    Some(named.to_owned())
}

/// A case as `oracle.py` takes it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Job {
    name: String,
    pub parametric: Parametric,
}

impl Job {
    /// Its case's name.
    pub fn name(&self) -> &str {
        &self.name
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Parametric {
    pub parameters: Vec<FreecadParameter>,
    pub features: Vec<Driven>,
}

/// A feature of a case, and what drives it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Driven {
    #[serde(flatten)]
    pub feature: PartDesignFeature,
    pub expressions: Vec<Bound>,
    /// A sketch's, where an expression drives any of its dimensions.
    pub constraints: Vec<Constraint>,
}

/// An expression bound to a property of FreeCAD's feature.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Bound {
    /// The field's path in the document.
    pub path: String,
    pub property: String,
    pub text: String,
}

/// A sketch's constraint in FreeCAD's terms ([`sketch::FreecadConstraint`]); one an
/// expression drives with its name (its ID), its field's path, and the expression.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Constraint {
    pub kind: &'static str,
    pub ints: Vec<i32>,
    pub value: Option<f64>,
    pub driving: bool,
    pub name: Option<String>,
    pub path: Option<String>,
    pub expression: Option<String>,
}

/// What FreeCAD made of a case.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Parametric {
        measured: Measured,
        parameters: Vec<Given>,
        fields: Vec<Held>,
    },
    Failed(String),
    Lost(String),
}

/// What the property FreeCAD drives for a field holds.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Held {
    pub feature: String,
    pub path: String,
    pub holds: Given,
}

/// What FreeCAD builds for each of `jobs`, in order.
pub fn freecad(jobs: &[Job]) -> Result<Vec<Outcome>, String> {
    freecad::run_as(jobs, Outcome::Lost)
}

/// `model`'s cases as FreeCAD is sent them, each described by `rebuilt`, Silico's rebuild;
/// one it can't be described by, why.
pub fn jobs(
    model: &Model,
    rebuilt: &silico_core::recompute::Model,
) -> Result<Vec<Result<Job, String>>, String> {
    features::describe(&model.cases.cases, rebuilt)
        .into_iter()
        .map(|described| match described {
            Ok(case) => model.job(&case).map(Ok),
            Err(why) => Ok(Err(why)),
        })
        .collect()
}

/// How `case` of `model`, which Silico built as `ours`, differs from what FreeCAD made of it,
/// and from its values by hand.
pub fn compare(
    model: &Model,
    case: &FeatureCase,
    ours: &Solid,
    theirs: &Outcome,
) -> Result<Option<Difference>, String> {
    let (solid, mut how) = match theirs {
        Outcome::Parametric {
            measured,
            parameters,
            fields,
        } => (
            Solid::Built(measured.clone()),
            model.values(case, parameters, fields)?,
        ),
        Outcome::Failed(why) => (Solid::Failed(why.clone()), Vec::new()),
        Outcome::Lost(why) => (Solid::Lost(why.clone()), Vec::new()),
    };
    how.extend(features::compare(case, ours, &solid));
    let by_hand = features::against_expected(case, ours);
    how.extend(by_hand.into_iter().map(|h| format!("Silico's {h}")));
    Ok((!how.is_empty()).then(|| Difference {
        case: case.name.clone(),
        ours: ours.clone(),
        theirs: solid,
        how,
    }))
}

/// Every case of `model` that differs: Silico's rebuild of its document compared with
/// FreeCAD's build of each case, driven by FreeCAD's own expressions, and with the case's
/// values by hand.
pub fn run(model: &Model) -> Result<Vec<Difference>, String> {
    let rebuilt = features::rebuilt(&model.cases)?;
    let ours = features::silico(&model.cases, &rebuilt)?;
    let jobs = jobs(model, &rebuilt)?;
    let asked: Vec<Job> = jobs.iter().filter_map(|j| j.clone().ok()).collect();
    let answered = freecad(&asked)?;
    let theirs = features::placed(jobs, ours.len(), answered, Outcome::Lost)?;
    let mut found = Vec::new();
    for ((case, ours), theirs) in model.cases.cases.iter().zip(&ours).zip(&theirs) {
        found.extend(compare(model, case, &ours.outcome(), theirs)?);
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::{LinearPattern, Originals, PatternDirection, PolarPattern, Reference};

    #[test]
    fn a_patterns_fields_are_its_directions_modes_properties() {
        // FeatureLinearPattern.cpp's and FeaturePolarPattern.cpp's: Length and Angle in Extent
        // mode, Offset in Spacing mode, and a second direction's with a 2.
        let along = |mode| PatternDirection {
            reference: Reference::Origin { role: "X_Axis" },
            reversed: false,
            mode,
            length: 1.0,
            occurrences: 2,
        };
        let linear = |modes: &[&'static str]| {
            PartDesignFeature::LinearPattern(LinearPattern {
                id: "t0000001".to_owned(),
                originals: Originals::WholeShape,
                directions: modes.iter().map(|m| along(m)).collect(),
            })
        };
        let polar = |mode| {
            PartDesignFeature::PolarPattern(PolarPattern {
                id: "t0000001".to_owned(),
                originals: Originals::WholeShape,
                axis: Reference::Origin { role: "Z_Axis" },
                reversed: false,
                mode,
                angle: 1.0,
                occurrences: 2,
            })
        };
        let of = |feature: &PartDesignFeature, path: &str| property(feature, path);
        for (modes, first, second) in [
            (["Extent", "Spacing"], "Length", "Offset2"),
            (["Spacing", "Extent"], "Offset", "Length2"),
        ] {
            let pattern = linear(&modes);
            for (path, want) in [
                ("directions.0.distribution.length", Some(first)),
                ("directions.1.distribution.length", Some(second)),
                ("directions.0.count", Some("Occurrences")),
                ("directions.1.count", Some("Occurrences2")),
                ("directions.2.count", None),
                ("directions.0.along", None),
                ("directions.count", None),
                ("count", None),
            ] {
                assert_eq!(of(&pattern, path).as_deref(), want, "{modes:?} {path}");
            }
        }
        for (mode, want) in [("Extent", "Angle"), ("Spacing", "Offset")] {
            let angle = of(&polar(mode), "distribution.angle");
            assert_eq!(angle.as_deref(), Some(want));
            assert_eq!(of(&polar(mode), "count").as_deref(), Some("Occurrences"));
            assert_eq!(of(&polar(mode), "distribution.length"), None);
        }
    }

    #[test]
    fn a_parameter_is_as_exact_as_what_it_reads() {
        let document = |parameters: &str| {
            let text = format!(
                "{{\"silico\": 1, \"units\": {{\"length\": \"mm\", \"resolution\": \"1nm\"}}, \
                 \"naming\": 11, \"parameters\": [{parameters}], \"features\": []}}"
            );
            silico_core::document::read(text.as_bytes()).unwrap()
        };
        let number = |name: &str, value: &str| {
            format!("{{\"name\": \"{name}\", \"kind\": \"number\", \"value\": {value}}}")
        };
        // c reads b, listed after it, which reads a's sine; d and f read none.
        let all = [
            number("c", "\"=b + 1\""),
            number("b", "\"=a * 2\""),
            number("a", "\"=sin(30 deg)\""),
            number("d", "\"=sqrt(4) + f\""),
            number("f", "2"),
        ];
        let found = approximate(&document(&all.join(", "))).unwrap();
        assert_eq!(found.into_iter().collect::<Vec<_>>(), ["a", "b", "c"]);
    }
}
