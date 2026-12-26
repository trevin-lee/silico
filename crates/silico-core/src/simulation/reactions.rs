//! What each fixture of a solved study pushes with (docs/design/simulation.md, section 7.5).

use std::collections::BTreeSet;

use silico_protocol::vec3::{cross, dot, norm, sub};

use super::holds::{HOLDING, On, adds};
use super::{Holds, Loaded, Mesh, Pair, Wrench};
use crate::Error;

/// What balances a study's loads.
#[derive(Debug, Clone, PartialEq)]
pub struct Reactions {
    /// What each fixture pushes the body with, in the study's order.
    pub fixtures: Vec<Wrench>,
    /// What the loads and the fixtures leave together, as it's computed: what rounding did,
    /// and not 0.
    pub unbalanced: Wrench,
}

impl Reactions {
    /// What `holds` push `mesh` with under what's `loaded` on it, where its stress puts the
    /// force `internal` on each node. No deck is asked for: a body held every way at every
    /// node has none, and its reactions are its loads' opposites.
    pub fn new(
        mesh: &Mesh,
        holds: &Holds,
        loaded: &Loaded,
        internal: &[[f64; 3]],
    ) -> Result<Self, Error> {
        let _span = tracing::debug_span!("work_reactions", held = holds.group.len()).entered();
        let nodes = mesh.nodes().len();
        let holds_past = holds.group.last_key_value().map(|(&node, _)| node as usize);
        if internal.len() != nodes || loaded.forces.len() != nodes || holds_past >= Some(nodes) {
            return Err(Error::bug(format!(
                "a study's holds, its loads, or its answer isn't of its mesh of {nodes} nodes"
            )));
        }
        let mut fixtures = vec![Wrench::default(); holds.shown.len()];
        for (&node, &group) in &holds.group {
            let node = node as usize;
            let force = sub(internal[node], loaded.forces[node].map(Pair::nearest));
            for (force, sharing) in shared(&holds.groups[group], force) {
                let part = force.map(|part| part / sharing.len() as f64);
                for fixture in sharing {
                    fixtures[fixture].add(mesh.nodes()[node], part);
                }
            }
        }
        let mut unbalanced = Wrench::default();
        for row in loaded.loads.iter().chain(&fixtures) {
            unbalanced.join(row);
        }
        Ok(Self {
            fixtures,
            unbalanced,
        })
    }
}

/// Which fixtures a node that's `on` them all has `force` from: the parts of it, each with the
/// fixtures that share it equally. Fixed ones take it all. Where there are only rollers it's
/// written along their normals, the smallest way there is, and what's along none of them
/// isn't the fixtures'.
pub(super) fn shared(on: &[On], force: [f64; 3]) -> Vec<([f64; 3], BTreeSet<usize>)> {
    let fixed = on.iter().filter(|on| on.along.is_none());
    let fixed: BTreeSet<usize> = fixed.map(|on| on.fixture).collect();
    if !fixed.is_empty() {
        return vec![(force, fixed)];
    }
    let mut held: Vec<[f64; 3]> = Vec::new();
    let mut normals: Vec<([f64; 3], BTreeSet<usize>)> = Vec::new();
    for on in on {
        let Some(normal) = on.along else { continue };
        let added = adds(&held, normal);
        // Two this close are one, the first, whichever way round. One that holds a direction
        // the others don't is never taken for another.
        let same = normals
            .iter_mut()
            .find(|(other, _)| added.is_none() && norm(cross(*other, normal)) <= HOLDING);
        match same {
            Some((_, rollers)) => {
                rollers.insert(on.fixture);
            }
            None => normals.push((normal, [on.fixture].into())),
        }
        held.extend(added);
    }
    // In the directions held, h, the force is b and normal i is the column aᵢ. Of all the c
    // with Σ cᵢ aᵢ = b, the smallest is a sum of A's rows. So it's found along those rows made
    // square to each other and units, q, one row at a time.
    let mut rows: Vec<(Vec<f64>, f64)> = Vec::new();
    for along in &held {
        let mut row: Vec<f64> = normals.iter().map(|(n, _)| dot(*along, *n)).collect();
        let mut sum = dot(*along, force);
        // Twice, as `adds` does. What a short row has left of the others after once is small
        // beside what it was, and not beside what it is.
        for _ in 0..2 {
            for (q, y) in &rows {
                let by = product(&row, q);
                for (part, q) in row.iter_mut().zip(q) {
                    *part -= by * q;
                }
                sum -= by * y;
            }
        }
        let size = product(&row, &row).sqrt();
        rows.push((row.iter().map(|part| part / size).collect(), sum / size));
    }
    let mut parts = Vec::with_capacity(normals.len());
    for (at, (normal, rollers)) in normals.into_iter().enumerate() {
        let mut size = 0.0;
        for (q, y) in &rows {
            size += q[at] * y;
        }
        // Its part along what's held, which is all of it but for a rounding, so that the
        // parts add up to what's held of the force.
        let mut part = [0.0; 3];
        for along in &held {
            let by = size * dot(*along, normal);
            for (sum, c) in part.iter_mut().zip(along) {
                *sum += by * c;
            }
        }
        parts.push((part, rollers));
    }
    parts
}

fn product(a: &[f64], b: &[f64]) -> f64 {
    let mut sum = 0.0;
    for (a, b) in a.iter().zip(b) {
        sum += a * b;
    }
    sum
}
