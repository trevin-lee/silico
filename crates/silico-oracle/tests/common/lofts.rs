//! For the loft oracle's tests (M6.L4, docs/ports/loft.md): a case's loft as the harness
//! translated it.
#![allow(dead_code)]

use silico_oracle::features::{FeatureCase, Loft, PartDesignFeature};

/// The loft in `case`'s model: the last feature FreeCAD builds.
pub fn loft_of(case: &mut FeatureCase) -> &mut Loft {
    match case.model.last_mut() {
        Some(PartDesignFeature::Loft(loft)) => loft,
        other => panic!("{}'s model ends with {other:?}", case.name),
    }
}
