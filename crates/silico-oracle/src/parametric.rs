//! Parametric cases (M7.7; docs/design/m7.0-parameters.md, section 10; docs/ports/expressions.md,
//! section 8): documents whose parameters, feature fields, and sketch dimensions are
//! expressions ([`MODELS`]), each a document of sketch-feature cases ([`features`]). Silico
//! rebuilds one as any document, its expressions worked out by the gate. FreeCAD 1.1.3 is
//! given its parameters as a VarSet and its features' expressions in FreeCAD's words
//! ([`translate`]), each bound to the property that holds its field, so FreeCAD's own engine
//! drives FreeCAD's build; each bound property holds another number first, and is refused if
//! FreeCAD has no expression on it at the end, so a build that took none is never compared.
//!
//! Compared, for each case: every parameter's value and every bound property's, by the rule
//! an expression row's are (M7.0, section 10); the two solids, as a sketch-feature case's;
//! and Silico's with the values worked by hand in the case's note.
//!
//! A sketch with a driven dimension is given to FreeCAD with its constraints
//! ([`sketch::freecad_sketch`]), solved there, and has to be fully defined. A sketch with
//! none is at the coordinates the document stores, as every sketch-feature case's is.
//!
//! The parametric bracket's four variants (M7.0, section 10), whose document M7.6 has
//! recorded, are still to join [`MODELS`].

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};
use silico_core::document::{Feature, Operation, ParameterValue};
use silico_core::expr::{Expression, Quantity, Unit};
use silico_core::sketch::Translation;

use crate::Difference;
use crate::compare::{Measured, Outcome as Solid};
use crate::expressions::translate::translate;
use crate::expressions::{Answer, FreecadParameter, Given, SERIES_ULPS, ulps, unit_of};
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
    /// The expression of each parameter whose value is one.
    expressions: BTreeMap<String, String>,
    /// Each parameter's unit.
    units: BTreeMap<String, Unit>,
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

/// The parameter `name`'s value, in its unit, as the gate has it.
fn parameter_value(cases: &Cases, name: &str) -> Option<f64> {
    let mut parameters = cases.document.parameters().iter();
    parameters.find(|(n, _)| n == name).map(|(_, q)| q.value)
}

impl Model {
    fn new(file: &'static str, cases: Cases) -> Result<Model, String> {
        let document = cases.document.document();
        let mut units = BTreeMap::new();
        for p in &document.parameters {
            units.insert(p.name.clone(), unit_of(p.kind));
        }
        let mut parameters = Vec::new();
        let mut expressions = BTreeMap::new();
        for p in &document.parameters {
            let (value, expression) = match &p.value {
                ParameterValue::Expression(text) => {
                    expressions.insert(p.name.clone(), text.clone());
                    let text = text.strip_prefix('=').unwrap_or(text);
                    let text = translate(text, &units, &freecad_name)
                        .map_err(|e| format!("{}: {e}", p.name))?;
                    (None, Some(text))
                }
                _ => (parameter_value(&cases, &p.name), None),
            };
            parameters.push(FreecadParameter {
                name: freecad_name(&p.name),
                kind: p.kind.as_str().to_owned(),
                value,
                expression,
            });
        }
        Ok(Model {
            file,
            cases,
            parameters,
            expressions,
            units,
        })
    }

    /// `text`, a feature's expression, in FreeCAD's words from outside the VarSet.
    fn words(&self, text: &str) -> Result<String, String> {
        let name = |name: &str| format!("Parameters.{}", freecad_name(name));
        translate(text.strip_prefix('=').unwrap_or(text), &self.units, &name)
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
            // With a letter before the ID, which may start with a digit: FreeCAD reads the
            // path to `Constraints.7k000001` as a name, a number, and a name.
            let name = c.id.as_ref().map(|id| format!("c_{id}"));
            let path = c.id.as_ref().map(|id| format!("constraints.{id}.value"));
            let bound = match (&name, path) {
                (Some(name), Some(path)) => match unbound.remove(path.as_str()) {
                    Some(text) => Some(Bound {
                        property: format!("Constraints.{name}"),
                        text: self.words(text).map_err(|e| format!("{path}: {e}"))?,
                        path,
                    }),
                    None => None,
                },
                _ => None,
            };
            constraints.push(Constraint {
                kind: c.kind,
                ints: c.ints,
                value: c.value,
                driving: c.driving,
                name,
                bound,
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
            let what = format!("the parameter {name}");
            let ulps = ulps(name, &self.expressions);
            found.extend(unlike(&what, *ours, theirs, ulps)?);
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
            let ours = Expression::parse(text)
                .and_then(|e| e.evaluate(self.cases.document.parameters()))
                .map_err(|e| e.message().to_owned())?;
            // A sketch's angle FreeCAD holds in radians, and gives back in degrees.
            let in_sketch = matches!(feature.operation, Operation::Sketch(_));
            let ulps = if in_sketch && ours.unit == Unit::ANGLE {
                SERIES_ULPS
            } else {
                ulps(text, &self.expressions)
            };
            found.extend(unlike(&format!("{id} {path}"), ours, theirs, ulps)?);
        }
        Ok(found)
    }
}

/// How `what`, which Silico works out to `ours`, isn't what FreeCAD's holds.
fn unlike(what: &str, ours: Quantity, theirs: &Given, ulps: u64) -> Result<Option<String>, String> {
    let (ours, theirs) = (Answer::Gives(ours.into()), theirs.answer()?);
    Ok((!ours.is_within(&theirs, ulps))
        .then(|| format!("{what} is {ours} in Silico, and FreeCAD's holds {theirs}")))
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

/// An expression bound to a property of FreeCAD's feature, or to a named constraint of its
/// sketch.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Bound {
    /// The field's path in the document.
    pub path: String,
    pub property: String,
    pub text: String,
}

/// A sketch's constraint in FreeCAD's terms ([`sketch::FreecadConstraint`]), and the
/// expression that drives it, if one does.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Constraint {
    pub kind: &'static str,
    pub ints: Vec<i32>,
    pub value: Option<f64>,
    pub driving: bool,
    pub name: Option<String>,
    pub bound: Option<Bound>,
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
    use crate::expressions::Amount;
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
    fn a_documents_values_are_held_to_the_rows_one_rule() {
        // M7.0, section 10: bit for bit; or within 4 doubles, where `^` or a function no IEEE
        // rule rounds is in the expression or in a parameter it reads, or it's a sketch's
        // angle, which FreeCAD holds in radians. FreeCAD's values are Silico's own here, one
        // of them some doubles on.
        let load = |file: &'static str, from: &str, to: &str| {
            let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/oracle");
            let text = std::fs::read_to_string(dir.join(file)).unwrap();
            assert!(text.contains(from), "{file}: {from}");
            let temp = tempfile::tempdir().unwrap();
            std::fs::write(temp.path().join(file), text.replacen(from, to, 1)).unwrap();
            super::load(temp.path()).unwrap().remove(0)
        };
        let plate = load("expressions.silico", "", "");
        let spring = load("expressions-turned.silico", "", "");
        let leaning = load(
            "expressions-tapered.silico",
            "\"=lean\"",
            "\"=36.869897646 deg\"",
        );
        for (model, what, most) in [
            (&plate, "the parameter margin", 0),
            (&plate, "p0000001 extent.length", 0),
            (&plate, "s0000001 constraints.k0000007.value", 0),
            (&spring, "the parameter wire", 4),
            (&spring, "s0000005 constraints.k0000007.value", 4),
            (&leaning, "s0000004 constraints.k0000006.value", 4),
        ] {
            let mut read = 0;
            for case in &model.cases.cases {
                for by in [0, most, most + 1] {
                    let (parameters, fields) = theirs(model, case, what, by);
                    let found = model.values(case, &parameters, &fields).unwrap();
                    let held = what.starts_with("the parameter ")
                        || fields
                            .iter()
                            .any(|h| format!("{} {}", h.feature, h.path) == what);
                    read += u32::from(held);
                    let want = usize::from(held && by > most);
                    assert_eq!(found.len(), want, "{what}, {by} on: {found:?}");
                    assert!(found.iter().all(|f| f.starts_with(&format!("{what} is "))));
                }
            }
            assert!(read > 0, "no case has {what}");
        }
    }

    /// `model`'s parameters and `case`'s driven fields as FreeCAD's side gives them, each
    /// Silico's own value, but `what`'s `by` doubles on.
    fn theirs(model: &Model, case: &FeatureCase, what: &str, by: u64) -> (Vec<Given>, Vec<Held>) {
        let ours = model.cases.document.parameters();
        let given = |value: Quantity, name: &str| {
            let amount = Amount::from(value);
            let on = if name == what { by } else { 0 };
            Given::Gives {
                bits: format!("{:016x}", amount.value.to_bits() + on),
                unit: amount.unit,
            }
        };
        let parameters = ours
            .iter()
            .map(|(name, value)| given(*value, &format!("the parameter {name}")))
            .collect();
        let mut fields = Vec::new();
        for built in &case.model {
            let id = built.id();
            for (path, text) in &model.feature(id).unwrap().expressions {
                let value = Expression::parse(text).unwrap().evaluate(ours).unwrap();
                fields.push(Held {
                    feature: id.to_owned(),
                    path: path.clone(),
                    holds: given(value, &format!("{id} {path}")),
                });
            }
        }
        (parameters, fields)
    }
}
