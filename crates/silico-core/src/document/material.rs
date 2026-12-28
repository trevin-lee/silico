//! A document's materials (docs/design/quantities-and-materials.md, section 3; QM.1): a list
//! at the top of the document, after `parameters`, each an ID, a name, and the numbers it
//! has, copied whole into the document or typed into it, never an expression. The document's
//! `material` is the part's, by its ID; a `material` on the feature a body starts at is that
//! body's instead. Read exactly and written in canonical form here, sorted by ID; whether
//! each number is in its range, and each ID a material's, is the gate's (`material_gate`).
//! A material reaches no feature: no step's key and no fingerprint holds one (section 3.5).

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::fmt;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};

use super::json::Plain;
use super::model::{id_pattern, is_id};
use super::quantity::{
    Density, Expansion, MATERIAL_DECIMALS, PROPORTION_DECIMALS, Proportion, Stress, write_decimal,
};
use super::sketch::in_id_order;

/// The most materials a document may have (section 3.2).
pub const MAX_MATERIALS: usize = 1000;

/// The most bytes a material's name may be.
pub const MAX_MATERIAL_NAME_BYTES: usize = 64;

/// The most bytes a material's `source`, `library`, or `note` may be.
pub const MAX_MATERIAL_TEXT_BYTES: usize = 1000;

/// A material's ID: 8 characters, as a feature's, unlike every feature's and every other
/// material's in its document. A type of its own, so neither is taken for the other.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MaterialId(String);

impl MaterialId {
    /// The ID `text` writes, if it's one.
    pub fn new(text: &str) -> Option<Self> {
        is_id(text).then(|| MaterialId(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for MaterialId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl JsonSchema for MaterialId {
    fn schema_name() -> Cow<'static, str> {
        "MaterialId".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "A material's ID: 8 characters, as a feature's, which no feature and no other material has.",
            "type": "string",
            "pattern": id_pattern()
        })
    }
}

/// A material: what people call it, and what's known of it (section 3.2). Every number is a
/// plain number, in the one unit its key has.
#[derive(Debug, Clone, PartialEq, Eq, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(
    description = "A material: an ID, a name, and the numbers it has, each a plain number (no expression); each key but id and name is left out where it isn't known."
)]
pub struct Material {
    pub id: MaterialId,
    /// What people call it: 1 to 64 bytes. Two may share one.
    #[schemars(length(min = 1, max = 64))]
    pub name: String,
    /// Its density: above 0 and at most 100000 kg/m³.
    #[serde(default)]
    #[schemars(with = "Density")]
    pub density: Option<Density>,
    /// Its modulus of elasticity (Young's): above 0 and at most 10000000 MPa.
    #[serde(default)]
    #[schemars(with = "Stress")]
    pub elastic_modulus: Option<Stress>,
    /// Its Poisson's ratio: above -1 and below 0.5.
    #[serde(default)]
    #[schemars(with = "Proportion")]
    pub poisson_ratio: Option<Proportion>,
    /// Its linear thermal expansion: from -1000 to 1000 millionths per kelvin.
    #[serde(default)]
    #[schemars(with = "Expansion")]
    pub thermal_expansion: Option<Expansion>,
    /// Its yield strength: above 0 and at most 1000000 MPa.
    #[serde(default)]
    #[schemars(with = "Stress")]
    pub yield_strength: Option<Stress>,
    /// Its ultimate tensile strength: above 0 and at most 1000000 MPa.
    #[serde(default)]
    #[schemars(with = "Stress")]
    pub tensile_strength: Option<Stress>,
    /// Its ultimate shear strength: above 0 and at most 1000000 MPa.
    #[serde(default)]
    #[schemars(with = "Stress")]
    pub shear_strength: Option<Stress>,
    /// Where its numbers are from: 1 to 1000 bytes.
    #[schemars(extend("type" = "string"), length(min = 1, max = 1000))]
    pub source: Option<String>,
    /// The library's row it was copied from, by its name: 1 to 1000 bytes. Only a material
    /// copied from the library has one.
    #[schemars(extend("type" = "string"), length(min = 1, max = 1000))]
    pub library: Option<String>,
    /// A note about it: 1 to 1000 bytes.
    #[schemars(extend("type" = "string"), length(min = 1, max = 1000))]
    pub note: Option<String>,
}

/// What a material's number may be (section 3.2), and what its refusals say of it (section
/// 5): the gate's, and the reader's of one no quantity holds.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct NumberRule {
    pub(crate) key: &'static str,
    pub(crate) decimals: u32,
    /// The least and the greatest it may be, in units of 10^-`decimals`.
    pub(crate) least: i64,
    pub(crate) greatest: i64,
    /// Its range, after `must be`, and in its key's description in the schema.
    range: &'static str,
    /// What it is, after `is a string, not`.
    pub(crate) what: &'static str,
    /// One, as a document writes it.
    pub(crate) example: &'static str,
    /// What to write for one out of range.
    write: &'static str,
}

impl NumberRule {
    /// The refusal of `got`, a number out of this range, at `path`: its message, and its
    /// suggestion.
    pub(crate) fn out_of_range(&self, path: &str, got: &str) -> (String, &'static str) {
        (
            format!("{path} must be {}, got {got}", self.range),
            self.write,
        )
    }
}

/// What a material's text may be: 1 to `most` bytes.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct TextRule {
    pub(crate) key: &'static str,
    pub(crate) most: usize,
    /// What to do about an empty one.
    pub(crate) empty: &'static str,
}

const MILLION: i64 = 1_000_000;

pub(crate) static NAME: TextRule = TextRule {
    key: "name",
    most: MAX_MATERIAL_NAME_BYTES,
    empty: "give the material a name",
};

pub(crate) static DENSITY: NumberRule = NumberRule {
    key: "density",
    decimals: MATERIAL_DECIMALS,
    least: 1,
    greatest: 100_000 * MILLION,
    range: "above 0 and at most 100000 kg/m³",
    what: "a density in kilograms per cubic metre",
    example: "7850",
    write: "write it in kilograms per cubic metre, such as 7850",
};

pub(crate) static ELASTIC_MODULUS: NumberRule = NumberRule {
    key: "elastic_modulus",
    decimals: MATERIAL_DECIMALS,
    least: 1,
    greatest: 10_000_000 * MILLION,
    range: "above 0 and at most 10000000 MPa",
    what: "a stress in megapascals",
    example: "210000",
    write: "write it in megapascals, such as 210000 for 210 GPa",
};

pub(crate) static POISSON_RATIO: NumberRule = NumberRule {
    key: "poisson_ratio",
    decimals: PROPORTION_DECIMALS,
    // Above −1 and below 0.5, each end left out: a billionth inside it.
    least: -999_999_999,
    greatest: 499_999_999,
    range: "above -1 and below 0.5",
    what: "a ratio",
    example: "0.3",
    write: "write a ratio, such as 0.3",
};

pub(crate) static THERMAL_EXPANSION: NumberRule = NumberRule {
    key: "thermal_expansion",
    decimals: MATERIAL_DECIMALS,
    least: -1000 * MILLION,
    greatest: 1000 * MILLION,
    range: "from -1000 to 1000 millionths per kelvin",
    what: "a thermal expansion in millionths per kelvin",
    example: "12",
    write: "write it in millionths per kelvin, such as 12 for 0.000012 per kelvin",
};

pub(crate) static YIELD_STRENGTH: NumberRule = strength("yield_strength");
pub(crate) static TENSILE_STRENGTH: NumberRule = strength("tensile_strength");
pub(crate) static SHEAR_STRENGTH: NumberRule = strength("shear_strength");

/// A strength's rule, at `key`.
const fn strength(key: &'static str) -> NumberRule {
    NumberRule {
        key,
        decimals: MATERIAL_DECIMALS,
        least: 1,
        greatest: 1_000_000 * MILLION,
        range: "above 0 and at most 1000000 MPa",
        what: "a stress in megapascals",
        example: "355",
        write: "write it in megapascals, such as 355",
    }
}

pub(crate) static SOURCE: TextRule = TextRule {
    key: "source",
    most: MAX_MATERIAL_TEXT_BYTES,
    empty: "leave source out, or write where the numbers are from",
};

pub(crate) static LIBRARY: TextRule = TextRule {
    key: "library",
    most: MAX_MATERIAL_TEXT_BYTES,
    empty: "leave library out: only a material copied from the library has one",
};

pub(crate) static NOTE: TextRule = TextRule {
    key: "note",
    most: MAX_MATERIAL_TEXT_BYTES,
    empty: "leave note out, or write one",
};

/// Every key a material may have but its ID, in the order the document writes them.
pub(crate) const MATERIAL_KEYS: [&str; 11] = [
    "name",
    "density",
    "elastic_modulus",
    "poisson_ratio",
    "thermal_expansion",
    "yield_strength",
    "tensile_strength",
    "shear_strength",
    "source",
    "library",
    "note",
];

/// What a material holds at one of its keys, and the rule it keeps there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Held<'a> {
    /// A number, in units of 10^-`decimals` of its rule.
    Number(&'static NumberRule, i64),
    Text(&'static TextRule, &'a str),
}

impl Held<'_> {
    pub(crate) fn key(&self) -> &'static str {
        match self {
            Held::Number(rule, _) => rule.key,
            Held::Text(rule, _) => rule.key,
        }
    }

    /// As the document writes it.
    pub(crate) fn written(&self) -> Plain {
        match *self {
            Held::Number(rule, units) => {
                Plain::Number(write_decimal(i128::from(units), rule.decimals))
            }
            Held::Text(_, text) => Plain::String(text.to_owned()),
        }
    }
}

impl Material {
    /// It as a message names it: its ID, and its name beside it, `s355j216 "S355J2"`.
    pub(crate) fn named(&self) -> String {
        format!("{} {}", self.id, super::json::shown(&self.name))
    }

    /// What it holds at each key but its ID that it has, in the order the document writes
    /// them ([`MATERIAL_KEYS`]): what the writer, the gate, the outline, and the diff read a
    /// material by.
    pub(crate) fn held(&self) -> Vec<Held<'_>> {
        // Taken apart whole, so a key added to a material is a compile error here until it's
        // written, checked, shown, and compared.
        let Material {
            id: _,
            name,
            density,
            elastic_modulus,
            poisson_ratio,
            thermal_expansion,
            yield_strength,
            tensile_strength,
            shear_strength,
            source,
            library,
            note,
        } = self;
        let stress = |rule: &'static NumberRule, value: Option<Stress>| {
            value.map(|value| Held::Number(rule, value.millionths()))
        };
        [
            Some(Held::Text(&NAME, name)),
            density.map(|value| Held::Number(&DENSITY, value.millionths())),
            stress(&ELASTIC_MODULUS, *elastic_modulus),
            poisson_ratio.map(|value| Held::Number(&POISSON_RATIO, value.billionths())),
            thermal_expansion.map(|value| Held::Number(&THERMAL_EXPANSION, value.millionths())),
            stress(&YIELD_STRENGTH, *yield_strength),
            stress(&TENSILE_STRENGTH, *tensile_strength),
            stress(&SHEAR_STRENGTH, *shear_strength),
            source.as_deref().map(|text| Held::Text(&SOURCE, text)),
            library.as_deref().map(|text| Held::Text(&LIBRARY, text)),
            note.as_deref().map(|text| Held::Text(&NOTE, text)),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}

/// `materials` in ID order, as the document writes them: the order a file read holds them in
/// says nothing. Two with one ID, which the gate refuses, keep the order they're in.
pub(crate) fn in_material_order(materials: &[Material]) -> Vec<&Material> {
    in_id_order(materials, |material| &material.id)
}

/// Each material's key in its errors' paths (section 5): `materials.<key>.density`. Its ID,
/// where no material before it has it; its index otherwise, counting from 0, so no two share
/// a path.
#[derive(Debug, Default)]
pub(crate) struct MaterialKeys {
    held: BTreeSet<MaterialId>,
}

impl MaterialKeys {
    /// The key of the material at `index`, whose ID is `id`, after every one before it.
    pub(crate) fn key(&mut self, index: usize, id: &MaterialId) -> String {
        if self.held.insert(id.clone()) {
            id.to_string()
        } else {
            index.to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_schema_says_each_range_as_its_refusal_does() {
        let schema = SchemaGenerator::default().into_root_schema_for::<Material>();
        let schema = serde_json::to_value(schema).unwrap();
        for rule in [
            &DENSITY,
            &ELASTIC_MODULUS,
            &POISSON_RATIO,
            &THERMAL_EXPANSION,
            &YIELD_STRENGTH,
            &TENSILE_STRENGTH,
            &SHEAR_STRENGTH,
        ] {
            let said = schema
                .pointer(&format!("/properties/{}/description", rule.key))
                .and_then(serde_json::Value::as_str)
                .unwrap();
            assert!(said.ends_with(&format!(": {}.", rule.range)), "{said}");
        }
    }

    #[test]
    fn a_material_with_every_key_holds_them_in_the_order_the_document_writes() {
        let text = |t: &str| Some(t.to_owned());
        let all = Material {
            id: MaterialId::new("s355j216").unwrap(),
            name: "S355J2".to_owned(),
            density: Some(Density::from_millionths(7_850_000_000)),
            elastic_modulus: Some(Stress::from_millionths(210_000_000_000)),
            poisson_ratio: Some(Proportion::from_billionths(300_000_000)),
            thermal_expansion: Some(Expansion::from_millionths(12_000_000)),
            yield_strength: Some(Stress::from_millionths(355_000_000)),
            tensile_strength: Some(Stress::from_millionths(470_000_000)),
            shear_strength: Some(Stress::from_millionths(282_500_000)),
            source: text("EN 10025-2"),
            library: text("S355J2, plate"),
            note: text("N"),
        };
        // Section 3.2's table, in its order.
        let written: Vec<(&str, Plain)> =
            all.held().iter().map(|h| (h.key(), h.written())).collect();
        let number = |n: &str| Plain::Number(n.to_owned());
        let string = |s: &str| Plain::String(s.to_owned());
        assert_eq!(
            written,
            [
                ("name", string("S355J2")),
                ("density", number("7850")),
                ("elastic_modulus", number("210000")),
                ("poisson_ratio", number("0.3")),
                ("thermal_expansion", number("12")),
                ("yield_strength", number("355")),
                ("tensile_strength", number("470")),
                ("shear_strength", number("282.5")),
                ("source", string("EN 10025-2")),
                ("library", string("S355J2, plate")),
                ("note", string("N")),
            ]
        );
        let keys: Vec<&str> = written.iter().map(|(key, _)| *key).collect();
        assert_eq!(keys, MATERIAL_KEYS);
        // One with a name alone holds nothing else.
        let bare = Material {
            density: None,
            elastic_modulus: None,
            poisson_ratio: None,
            thermal_expansion: None,
            yield_strength: None,
            tensile_strength: None,
            shear_strength: None,
            source: None,
            library: None,
            note: None,
            ..all
        };
        assert_eq!(bare.held(), [Held::Text(&NAME, "S355J2")]);
    }

    #[test]
    fn a_material_is_keyed_by_its_id_and_a_second_with_it_by_its_index() {
        let id = |text: &str| MaterialId::new(text).unwrap();
        let mut keys = MaterialKeys::default();
        assert_eq!(keys.key(0, &id("s355j216")), "s355j216");
        assert_eq!(keys.key(1, &id("s355j216")), "1");
        assert_eq!(keys.key(2, &id("a6082t05")), "a6082t05");
        assert_eq!(keys.key(3, &id("s355j216")), "3");
    }

    #[test]
    fn an_id_is_eight_characters_of_the_ids_alphabet() {
        assert!(MaterialId::new("s355j216").is_some());
        // Seven, nine, upper case, a letter the alphabet leaves out, and eight characters
        // that are more bytes.
        for bad in [
            "s355j21",
            "s355j2160",
            "S355J216",
            "s355jl16",
            "",
            "é355j216",
        ] {
            assert_eq!(MaterialId::new(bad), None, "{bad}");
        }
    }
}
