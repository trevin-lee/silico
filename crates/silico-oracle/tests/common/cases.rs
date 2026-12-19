//! What the feature oracle's test files share: a case found by its name, the last feature of
//! a case's model spoiled, the differences the oracle finds, and a failure's list of them.
#![allow(dead_code)]

use silico_oracle::features::{self, Cases, FeatureCase, PartDesignFeature};

/// The case named `name`.
pub fn case(cases: &[FeatureCase], name: &str) -> FeatureCase {
    cases
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no case {name}"))
        .clone()
}

/// `found`, counted, one to a line: a failure's message.
pub fn report(found: &[String]) -> String {
    format!("{} cases:\n{}", found.len(), found.join("\n"))
}

/// Every difference the oracle finds in `cases`: Silico's rebuild against FreeCAD's and
/// against the expected values, as text.
pub fn differences(cases: &Cases) -> Vec<String> {
    features::run(cases)
        .unwrap()
        .iter()
        .map(ToString::to_string)
        .collect()
}

/// The last feature of `case`'s model, changed by `spoil`.
pub fn spoiled(mut case: FeatureCase, spoil: impl FnOnce(&mut PartDesignFeature)) -> FeatureCase {
    spoil(case.model.last_mut().unwrap());
    case
}
