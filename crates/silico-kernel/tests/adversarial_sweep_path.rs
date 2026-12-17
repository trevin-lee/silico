//! Break-it for M6.S3's path on the kernel: what the kernel does with a path the core
//! placed where its heading lies in the profile's plane (a closed stadium a hair under the
//! plane, its placement snapped to the line–arc joint, as OCCT snaps it).

use silico_core::document::OriginPlane;
use silico_core::path::place;
use silico_protocol::{SketchPlane, SweepOrientation};

use super::draw::{Draw, messages, sweeping};
use super::kernel::kernel;

/// The stadium on XZ, its lower side the line z = `z` from (−10, z) to (10, z), its ends
/// half circles r 5 up to the line z = 10 + z.
fn stadium(z: f64) -> Draw {
    let mut d = Draw::new();
    d.sketch.plane = OriginPlane::Xz.into();
    let (a, b, c, e) = (
        d.point(-10.0, z),
        d.point(10.0, z),
        d.point(10.0, 10.0 + z),
        d.point(-10.0, 10.0 + z),
    );
    let (right, left) = (d.point(10.0, 5.0 + z), d.point(-10.0, 5.0 + z));
    d.line(&a, &b);
    d.arc(&right, &b, &c);
    d.line(&c, &e);
    d.arc(&left, &e, &a);
    d
}

#[test]
fn a_closed_path_placed_edge_on_at_a_snapped_joint_is_refused_by_the_kernel_at_least() {
    // h under the plane: the right half circle crosses z = 0 at d = √(10h − h²) from the
    // joint (10, −h); a sliver triangle about that crossing whose area centre is nearer the
    // joint. The core places the path at the joint, where it heads along +x, in the
    // profile's plane (adversarial_path.rs in silico-core, failing): the profile is swept
    // edge on from there. Whatever the core says, the kernel must not build it.
    for h in [1e-7, 5e-6] {
        let d = libm::sqrt(10.0 * h - h * h);
        let mut t = Draw::new();
        t.polygon(&[
            (10.0 + 0.1 * d, -0.3 * d),
            (10.0 + 1.2 * d, 0.0),
            (10.0 + 0.1 * d, 0.3 * d),
        ]);
        let path = stadium(-h);
        let chain = path
            .chain()
            .unwrap_or_else(|r| panic!("the path refused: {:#?}", messages(&r)));
        let made = t.made();
        let Ok(placed) = place(
            sweeping(),
            &chain,
            SketchPlane::Xz,
            SketchPlane::Xy,
            &made.regions[0],
            SweepOrientation::Follow,
        ) else {
            continue;
        };
        let mut k = kernel();
        let faces = k.make_faces(&made.faces(SketchPlane::Xy)).unwrap();
        if let Ok(built) = k.sweep_along(
            &faces.shape,
            &placed.path,
            SweepOrientation::Follow,
            placed.placement,
        ) {
            // Broke (high), fixed in the core, which now refuses the placement: at h 5e-6 the
            // kernel built it, valid, of volume 3.42e-7 where the triangle swept square to
            // the path holds 1.18e-3, 3,400 times less: a sliver swept edge on, returned as
            // the sweep. (At h 1e-7 OCCT's result was invalid and refused, "the sweep's
            // result isn't a valid solid".)
            let m = k.measure_as_freecad(&built.shape).unwrap();
            // The triangle's area times the path's length, 40 + 10π, by Pappus were it
            // swept square to the path.
            let area = 0.5 * (1.1 * d) * (0.6 * d);
            let length = 40.0 + 10.0 * std::f64::consts::PI;
            panic!(
                "h {h}: built, volume {} (square to the path, {}), centre {:?}",
                m.volume,
                area * length,
                m.center
            );
        }
    }
}
