//! For the helix oracle's tests (Helix 4, docs/ports/helix.md, section 7.8): a case's helix
//! as the harness translated it.
#![allow(dead_code)]

use silico_oracle::features::{Helix, PartDesignFeature};

/// The helix `f` is, an AdditiveHelix or a SubtractiveHelix, to read or to spoil.
pub fn helix_of(f: &mut PartDesignFeature) -> &mut Helix {
    match f {
        PartDesignFeature::AdditiveHelix(h) | PartDesignFeature::SubtractiveHelix(h) => h,
        other => panic!("{other:?}"),
    }
}
