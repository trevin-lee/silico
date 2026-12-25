//! What a run of a case found, read where the file says to.

use std::collections::{BTreeMap, BTreeSet};

use silico_core::simulation::{Facet, Greatest, Place, Solved, Sound, Tensor, Within, von_mises};
use silico_core::static_study::Outcome;
use silico_protocol::vec3::{cross, dot, norm, normalize, sub};

use crate::body::Built;
use crate::file::{Case, Expected, What, Where};

/// A case run on one mesh.
pub struct Found<'a> {
    pub case: &'a Case,
    pub built: &'a Built,
    /// What each face takes of its one force, by its name.
    pub shares: BTreeMap<String, [f64; 3]>,
    pub mesh: Sound,
    pub outcome: Outcome,
}

/// A value found, and where.
pub type Read = (String, Vec<f64>);

impl Found<'_> {
    /// Each value that `row` is held to.
    pub fn read(&self, row: &Expected) -> Vec<Read> {
        let solved = &self.outcome.solved;
        match (row.what, &row.at) {
            (What::HighestStress, at) => vec![self.greatest(&self.outcome.highest_stress, at)],
            (What::GreatestMovement, at) => {
                vec![self.greatest(&self.outcome.greatest_movement, at)]
            }
            (What::Force | What::Moment, at) => vec![self.pushed(row.what, at)],
            (What::Share, Where::Face(name)) => {
                vec![(name.clone(), self.shares[name].to_vec())]
            }
            (_, Where::EveryNode) => (0..solved.movements.len())
                .map(|node| self.at_node(row, node as u32))
                .collect(),
            (_, Where::On(lists)) => {
                let nodes = lists.iter().flat_map(|faces| self.on(faces));
                nodes.map(|node| self.at_node(row, node)).collect()
            }
            (_, Where::At(point)) => vec![at_point(&self.mesh, solved, row, *point)],
            (what, at) => panic!("{}: {what:?} is never at {at:?}", self.case.name),
        }
    }

    fn at_node(&self, row: &Expected, node: u32) -> Read {
        let point = self.mesh.mesh().nodes()[node as usize];
        let stress = &self.outcome.solved.stress[node as usize].mean;
        let moved = self.outcome.solved.movements[node as usize];
        (format!("{point:?}"), part(row, point, stress, moved))
    }

    /// The nodes on all of `faces`.
    fn on(&self, faces: &[String]) -> BTreeSet<u32> {
        let each = faces.iter().map(|name| {
            let number = self.built.number(name);
            let on = self
                .mesh
                .facets()
                .iter()
                .filter(move |on| on.face == number);
            on.flat_map(|on| on.nodes).collect::<BTreeSet<u32>>()
        });
        let nodes = each.reduce(|a, b| a.intersection(&b).copied().collect());
        let nodes = nodes.unwrap_or_default();
        assert!(
            !nodes.is_empty(),
            "{}: no node is on {faces:?}",
            self.case.name
        );
        nodes
    }

    /// `greatest`, which has to be where the file says.
    fn greatest(&self, greatest: &Greatest, at: &Where) -> Read {
        let Place { point, within, .. } = &greatest.place;
        let there = match (at, within) {
            (Where::At(by_hand), _) => norm(sub(*point, *by_hand)) < 1e-9,
            (Where::On(lists), Within::Skin { faces, .. }) => lists.iter().any(|list| {
                let mut list = list.iter().map(|name| self.built.number(name));
                list.all(|face| faces.contains(&face))
            }),
            _ => false,
        };
        assert!(
            there,
            "{}: the greatest, {}, is at {point:?}, {within:?}, not at {at:?}",
            self.case.name, greatest.value
        );
        (format!("{point:?}"), vec![greatest.value])
    }

    fn pushed(&self, what: What, at: &Where) -> Read {
        let fixtures = self.case.fixtures.iter().flatten();
        let (mut force, mut moment) = ([0.0; 3], [0.0; 3]);
        for (fixture, pushes) in fixtures.zip(&self.outcome.reactions.fixtures) {
            if let Where::Fixture(face) = at
                && !fixture.faces().contains(face)
            {
                continue;
            }
            for (axis, turns) in pushes.moment([0.0; 3]).into_iter().enumerate() {
                force[axis] += pushes.force[axis];
                // The file's are in N m.
                moment[axis] += turns / 1000.0;
            }
        }
        let came_to = if what == What::Force { force } else { moment };
        (format!("{at:?}"), came_to.to_vec())
    }
}

/// `row`'s part of the stress or the movement at `point`.
fn part(row: &Expected, point: [f64; 3], stress: &Tensor, moved: [f64; 3]) -> Vec<f64> {
    let along = || row.along.expect("a part along a direction has one");
    let out = || normalize([point[0], point[1], 0.0]);
    let round = || cross([0.0, 0.0, 1.0], out());
    match row.what {
        What::VonMises => vec![von_mises(stress)],
        What::Stress => stress.to_vec(),
        What::StressAlong => vec![pull(stress, along())],
        What::HoopStress => vec![pull(stress, round())],
        What::RadialStress => vec![pull(stress, out())],
        What::Movement => moved.to_vec(),
        What::MovementAlong => vec![dot(moved, along())],
        What::MovementOutward => vec![dot(moved, out())],
        what => panic!("{what:?} isn't a node's"),
    }
}

/// The stress square to a cut that faces along `n`, a unit.
fn pull([xx, yy, zz, xy, yz, zx]: &Tensor, n: [f64; 3]) -> f64 {
    let [x, y, z] = n;
    xx * x * x + yy * y * y + zz * z * z + 2.0 * (xy * x * y + yz * y * z + zx * z * x)
}

/// `row`'s part at a point of the skin where it's flat, by the shape functions of the facet it's
/// in: the averaged stress there, and the movement.
pub fn at_point(mesh: &Sound, solved: &Solved, row: &Expected, point: [f64; 3]) -> Read {
    let places = mesh.mesh().nodes();
    let shares = |facet: &Facet| {
        let [a, b, c] = [0, 1, 2].map(|k| places[facet.nodes[k] as usize]);
        let normal = cross(sub(b, a), sub(c, a));
        let whole = dot(normal, normal);
        if dot(sub(point, a), normal).abs() > 1e-9 * whole.sqrt() {
            return None;
        }
        // Each corner's share of the point: what the triangle opposite is of the whole one.
        let of = |b, c| dot(cross(sub(b, point), sub(c, point)), normal) / whole;
        let shares = [of(b, c), of(c, a), of(a, b)];
        shares.iter().all(|share| *share > -1e-9).then_some(shares)
    };
    let found = mesh.facets().iter().find_map(|on| Some((on, shares(on)?)));
    let (facet, [a, b, c]) = found.unwrap_or_else(|| panic!("no facet has {point:?}"));
    let shapes = [
        a * (2.0 * a - 1.0),
        b * (2.0 * b - 1.0),
        c * (2.0 * c - 1.0),
        4.0 * a * b,
        4.0 * b * c,
        4.0 * c * a,
    ];
    let (mut stress, mut moved) = ([0.0; 6], [0.0; 3]);
    for (node, shape) in facet
        .nodes
        .map(|node| node as usize)
        .into_iter()
        .zip(shapes)
    {
        for (sum, one) in stress.iter_mut().zip(solved.stress[node].mean) {
            *sum += shape * one;
        }
        for (sum, one) in moved.iter_mut().zip(solved.movements[node]) {
            *sum += shape * one;
        }
    }
    (format!("{point:?}"), part(row, point, &stress, moved))
}
