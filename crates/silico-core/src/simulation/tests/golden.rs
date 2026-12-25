//! The golden decks (`tests/golden/simulation/`): what this code writes for each case, byte
//! for byte, as `job.inp` in the case's own directory. Beside it is what `ccx` answered
//! (`tests/recorded.rs`).

use std::path::PathBuf;

use super::super::*;
use super::block::{Case, block};
use super::judged::{pulled, turned};

/// A tetrahedron 10 mm along each axis, fixed below, and 100, 200, and −400 N along x, y, and
/// z on each midnode of its slanted face.
fn one_element() -> Case {
    let mut case = Case::new(super::decks::one_element());
    case.fix([0.0, 0.0, 1.0], 0.0);
    let slanted = [1, 2, 3, 5, 8, 9];
    for mid in &slanted[3..] {
        case.forces[*mid] = [100.0, 200.0, -400.0];
    }
    let slanted = slanted.map(|node| node as u32);
    case.loads.push(ShownLoad::Force(slanted.into()));
    case
}

/// A cantilever 100 long, `width` and `depth` across, of Poisson's ratio 0, pushed down at
/// its end by `force`.
fn cantilever(cells: [usize; 3], [width, depth]: [f64; 2], force: f64) -> Case {
    let mesh = block(cells, |[u, v, w]| [100.0 * u, width * v, depth * w]);
    let mut case = Case::new(mesh);
    case.material.poisson = Proportion::from_billionths(0);
    case.fix([1.0, 0.0, 0.0], 0.0);
    case.load([1.0, 0.0, 0.0], 100.0, [0.0, 0.0, -force / (width * depth)]);
    case
}

/// A cube nothing holds, one of its faces pulled at 1 MPa and the one across from it pulled
/// back by `back`.
fn loose(back: f64) -> Case {
    let mut case = Case::new(block([1, 1, 1], |at| at.map(|c| 10.0 * c)));
    case.load([1.0, 0.0, 0.0], 0.0, [-back, 0.0, 0.0]);
    case.load([1.0, 0.0, 0.0], 10.0, [1.0, 0.0, 0.0]);
    case
}

pub(super) fn cases() -> Vec<(&'static str, Case)> {
    vec![
        ("one-element", one_element()),
        ("bar", pulled(|at| at).0),
        ("bar-turned", pulled(turned).0),
        ("cantilever", cantilever([10, 2, 2], [10.0, 10.0], 1000.0)),
        ("strip", cantilever([20, 2, 1], [6.0, 0.2], 0.01)),
        ("loose", loose(1.0)),
        ("adrift", loose(0.5)),
    ]
}

pub(super) fn directory(case: &str) -> PathBuf {
    PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/golden/simulation"
    ))
    .join(case)
}

/// What's in a case's directory, or in the one they're all in, but for what git ignores there
/// (Finder's `.DS_Store`).
fn listed(case: &str) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(directory(case))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| !name.starts_with('.'))
        .collect();
    names.sort();
    names
}

#[test]
fn each_case_writes_its_golden_deck() {
    let mut names: Vec<_> = cases().iter().map(|(name, _)| *name).collect();
    names.sort_unstable();
    assert_eq!(listed("."), names);
    for (name, case) in cases() {
        assert_eq!(
            listed(name),
            ["ended.txt", "job.frd", "job.inp", "said.txt"]
        );
        let path = directory(name).join("job.inp");
        let golden = std::fs::read_to_string(&path);
        let golden = golden.unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let deck = case.deck().text;
        if deck != golden {
            // Not over the golden one, which takes an approval.
            let now = std::env::temp_dir().join(format!("silico-deck-{name}.inp"));
            std::fs::write(&now, &deck).unwrap();
            let same = golden.lines().zip(deck.lines()).take_while(|(a, b)| a == b);
            panic!(
                "{name}'s deck isn't its golden one from line {} on: it's now {}",
                same.count() + 1,
                now.display()
            );
        }
    }
}
