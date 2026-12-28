//! A sketch whose constraints repeat each other, as PlaneGCS answers one, for the tests of what
//! an edit's judgment counts (docs/ports/sketch-edit.md, decision 10).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use silico_core::fake::FakeSketches;
use silico_protocol::{SketchSystem, Solved, Tag};

/// The first `n` constraints sent, by tag.
pub fn first_tags(system: &SketchSystem, n: usize) -> Vec<Tag> {
    system
        .constraints
        .iter()
        .filter_map(|c| c.tag())
        .take(n)
        .collect()
}

/// `system` solved as sent, `repeats` of its constraints' equations following from the others:
/// its degrees of freedom are its unknowns less its equations but those, as PlaneGCS counts
/// them. A sketch's geometry sent alone, as an edit's judgment asks for it, has no constraint to
/// repeat.
pub fn repeating(system: &SketchSystem, repeats: usize) -> Solved {
    let mut solved = FakeSketches::as_sent(system);
    let stated = first_tags(system, 1).len();
    let equations: usize = system.constraints.iter().map(|c| c.rows()).sum();
    let fixed = equations - repeats * stated;
    solved.dofs = i32::try_from(system.unknowns.len()).unwrap() - i32::try_from(fixed).unwrap();
    solved
}
