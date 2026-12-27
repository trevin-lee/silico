//! Blocks of tetrahedra for the tests, how each is held and loaded, and an answer of `ccx`'s
//! made by hand.

use std::collections::{BTreeMap, BTreeSet};

use silico_protocol::vec3::{cross, dot, norm, sub};

use super::super::*;

/// What a study's deck is written from, owned.
#[derive(Debug, Clone)]
pub(super) struct Case {
    pub mesh: Mesh,
    sound: Sound,
    pub material: Elastic,
    pub fixtures: Vec<ShownFixture>,
    pub loads: Vec<ShownLoad>,
    pub held: BTreeMap<u32, Held>,
    pub forces: Vec<[f64; 3]>,
}

impl Case {
    /// `mesh`, of 210,000 MPa and 0.3, with nothing holding or loading it.
    pub fn new(mesh: Mesh) -> Self {
        Self {
            forces: vec![[0.0; 3]; mesh.nodes().len()],
            sound: Sound::unchecked(&mesh, &[]),
            mesh,
            material: Elastic {
                pascals: 210_000_000_000,
                poisson: Proportion::from_billionths(300_000_000),
            },
            fixtures: Vec::new(),
            loads: Vec::new(),
            held: BTreeMap::new(),
        }
    }

    pub fn deck(&self) -> Deck {
        self.write().unwrap().unwrap()
    }

    pub fn write(&self) -> Result<Option<Deck>, Error> {
        self.write_under(&pairs(&self.forces))
    }

    /// The same under `forces`, which have more digits than its own.
    pub fn write_under(&self, forces: &[[Pair; 3]]) -> Result<Option<Deck>, Error> {
        Deck::write(&Static {
            mesh: &self.sound,
            material: self.material,
            fixtures: &self.fixtures,
            loads: &self.loads,
            held: &self.held,
            forces,
        })
    }

    /// Puts a roller on the flat face where `at` · `normal` is `reach`, as section 2.3's rule
    /// holds a node: `normal` is square to every other roller's here.
    pub fn roll(&mut self, normal: [f64; 3], reach: f64) {
        let nodes = self.on(normal, reach);
        for &node in &nodes {
            self.held
                .entry(node)
                .and_modify(|held| {
                    *held = match *held {
                        Held::One(other) => Held::Two([other, normal]),
                        _ => Held::All,
                    }
                })
                .or_insert(Held::One(normal));
        }
        self.fixtures.push(ShownFixture {
            kind: FixtureKind::Roller,
            nodes,
        });
    }

    /// Fixes that face.
    pub fn fix(&mut self, normal: [f64; 3], reach: f64) {
        let nodes = self.on(normal, reach);
        self.held
            .extend(nodes.iter().map(|&node| (node, Held::All)));
        self.fixtures.push(ShownFixture {
            kind: FixtureKind::Fixed,
            nodes,
        });
    }

    /// Loads that face with `traction`, in megapascals: a third of each flat facet's share at
    /// each of its midnodes, and nothing at its corners (docs/ports/fem.md, 3.4).
    pub fn load(&mut self, normal: [f64; 3], reach: f64, traction: [f64; 3]) {
        let nodes = self.on(normal, reach);
        for has in self.mesh.elements() {
            for (corners, mids) in [
                ([0, 1, 2], [4, 5, 6]),
                ([0, 1, 3], [4, 8, 7]),
                ([1, 2, 3], [5, 9, 8]),
                ([0, 2, 3], [6, 9, 7]),
            ] {
                if !corners.iter().all(|&corner| nodes.contains(&has[corner])) {
                    continue;
                }
                let [a, b, c] = corners.map(|corner| self.mesh.nodes()[has[corner] as usize]);
                let area = norm(cross(sub(b, a), sub(c, a))) / 2.0;
                for mid in mids {
                    for axis in 0..3 {
                        self.forces[has[mid] as usize][axis] += area / 3.0 * traction[axis];
                    }
                }
            }
        }
        self.loads.push(ShownLoad::Force(nodes));
    }

    fn on(&self, normal: [f64; 3], reach: f64) -> BTreeSet<u32> {
        let nodes: BTreeSet<u32> = (0..)
            .zip(self.mesh.nodes())
            .filter(|(_, at)| (dot(**at, normal) - reach).abs() < 1e-9)
            .map(|(node, _)| node)
            .collect();
        assert!(!nodes.is_empty(), "no node is {reach} along {normal:?}");
        nodes
    }
}

/// These as pairs of doubles.
pub(super) fn pairs(of: &[[f64; 3]]) -> Vec<[Pair; 3]> {
    of.iter().map(|part| part.map(Pair::from)).collect()
}

/// The doubles nearest these.
pub(super) fn nearest(of: &[[Pair; 3]]) -> Vec<[f64; 3]> {
    of.iter().map(|part| part.map(Pair::nearest)).collect()
}

/// A block of `cells` along x, y, and z, each cut into the six tetrahedra whose edges run
/// from its least corner to its greatest one axis at a time. A point of the block is put
/// where `place` says, given how far along each side it is, from 0 to 1.
pub(super) fn block(cells: [usize; 3], place: impl Fn([f64; 3]) -> [f64; 3]) -> Mesh {
    block_of(cells, |_| true, place)
}

/// What's left of that block of the cells `keep` keeps, each counted from 0 along x, y, and z.
pub(super) fn block_of(
    cells: [usize; 3],
    keep: impl Fn([usize; 3]) -> bool,
    place: impl Fn([f64; 3]) -> [f64; 3],
) -> Mesh {
    let mut elements = Vec::new();
    let mut used = BTreeSet::new();
    for x in 0..cells[0] {
        for y in 0..cells[1] {
            for z in (0..cells[2]).filter(|&z| keep([x, y, z])) {
                for axes in [
                    [0, 1, 2],
                    [1, 2, 0],
                    [2, 0, 1],
                    [0, 2, 1],
                    [2, 1, 0],
                    [1, 0, 2],
                ] {
                    // On a grid of half cells, so a midnode has a place there too.
                    let mut corner = [2 * x, 2 * y, 2 * z];
                    let mut corners = vec![corner];
                    for axis in axes {
                        corner[axis] += 2;
                        corners.push(corner);
                    }
                    // The last three orders are the first three's mirror images.
                    if (axes[0] + 1) % 3 != axes[1] {
                        corners.swap(1, 2);
                    }
                    let between = |[a, b]: [usize; 2]| {
                        let (a, b) = (corners[a], corners[b]);
                        [0, 1, 2].map(|axis| (a[axis] + b[axis]) / 2)
                    };
                    let mids = [[0, 1], [1, 2], [2, 0], [0, 3], [1, 3], [2, 3]].map(between);
                    let has: Vec<_> = corners.iter().copied().chain(mids).collect();
                    used.extend(has.iter().copied());
                    elements.push(has);
                }
            }
        }
    }
    let numbers: BTreeMap<_, u32> = used.iter().copied().zip(0..).collect();
    let nodes = used
        .iter()
        .map(|at| place([0, 1, 2].map(|axis| at[axis] as f64 / (2 * cells[axis]) as f64)));
    let elements = elements
        .iter()
        .map(|has| std::array::from_fn(|k| numbers[&has[k]]));
    Mesh::new(nodes.collect(), elements.collect()).unwrap()
}

/// The words `ccx` 2.24 ends a solve that worked with.
pub(super) const SAID: &str = "\n Job finished\n\n";

/// The results file `ccx` 2.24 writes for `deck` with these movements, by the layout of a
/// real one (a cantilever's, run on Linux on 2026-12-24) and of `frd.c`.
pub(super) fn recorded(deck: &Deck, movements: &[[f64; 3]]) -> Vec<u8> {
    recorded_of(&deck.mesh, movements)
}

/// The same for a deck of `mesh`.
pub(super) fn recorded_of(mesh: &Mesh, movements: &[[f64; 3]]) -> Vec<u8> {
    let (nodes, elements) = (mesh.nodes(), mesh.elements());
    let mut file = Vec::new();
    let text = |file: &mut Vec<u8>, line: String| {
        file.extend(line.as_bytes());
        file.push(b'\n');
    };
    let records = |file: &mut Vec<u8>, of: &[[f64; 3]]| {
        for (number, values) in (1_i32..).zip(of) {
            file.extend(number.to_le_bytes());
            file.extend(values.iter().flat_map(|value| value.to_le_bytes()));
        }
    };
    text(&mut file, "    1C".into());
    text(&mut file, format!("    1U{:<66}", "USER"));
    text(
        &mut file,
        format!("    1U{:<66}", "DATE              24.december.2026"),
    );
    text(&mut file, format!("    1U{:<66}", "MAT    1M1"));
    text(
        &mut file,
        format!("    2C{:18}{:12}{:38}", "", nodes.len(), 3),
    );
    records(&mut file, nodes);
    text(
        &mut file,
        format!("    3C{:18}{:12}{:38}", "", elements.len(), 2),
    );
    for (number, has) in (1_u32..).zip(elements) {
        for part in [number, 6, 0, 1]
            .into_iter()
            .chain(has.map(|node| node + 1))
        {
            file.extend(part.to_le_bytes());
        }
    }
    text(
        &mut file,
        format!("    1PSTEP{:25}1{:11}1{:11}1{:10}", "", "", "", ""),
    );
    text(
        &mut file,
        format!(
            "  100CL  101 1.000000000{:12}{:21}0{:>5}{:12}",
            nodes.len(),
            "",
            1,
            3
        ),
    );
    for line in [
        " -4  DISP        4    1",
        " -5  D1          1    2    1    0",
        " -5  D2          1    2    2    0",
        " -5  D3          1    2    3    0",
        " -5  ALL         1    2    0    0    1ALL",
    ] {
        text(&mut file, line.into());
    }
    records(&mut file, movements);
    text(&mut file, " 9999".into());
    file
}
