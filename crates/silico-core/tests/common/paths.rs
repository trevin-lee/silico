//! For the sweep path's tests (docs/ports/sweep.md, M6.S3), on the core and the real kernel:
//! profiles drawn on a plane, their one region, and a path's chain.
#![allow(dead_code)]

use silico_core::document::OriginPlane;
use silico_core::profile::{Chain, Region};

use super::draw::{Draw, messages};

pub fn on_xz(mut d: Draw) -> Draw {
    d.sketch.plane = OriginPlane::Xz.into();
    d
}

/// The profile's one region.
pub fn region(d: &Draw) -> Region {
    let p = d.made();
    assert_eq!(p.regions.len(), 1);
    p.regions[0].clone()
}

/// A circle of radius `r` about (x, y) on XY.
pub fn disc(x: f64, y: f64, r: f64) -> Region {
    let mut d = Draw::new();
    d.circle(x, y, r);
    region(&d)
}

/// A square from (x0, y0) to (x1, y1) on XY.
pub fn square(x0: f64, y0: f64, x1: f64, y1: f64) -> Region {
    let mut d = Draw::new();
    d.rectangle(x0, y0, x1, y1);
    region(&d)
}

pub fn chain(d: &Draw) -> Chain {
    d.chain()
        .unwrap_or_else(|r| panic!("refused: {:#?}", messages(&r)))
}
