//! What an answer misses its loads by, to more digits than it was solved in: the load a
//! solve would need to put right what rounding left out of it.

use super::element::{self, CORNERS, EDGES};
use super::pairs::Pair;
use super::{Deck, Fault, Lame};

/// (5 + 3√5) ÷ 20 and (5 − √5) ÷ 20, to a pair's digits.
pub(super) const NEAR: Pair = Pair {
    high: element::NEAR,
    low: 5.031_703_586_646_187_5e-17,
};
pub(super) const FAR: Pair = Pair {
    high: element::FAR,
    low: 1.098_323_032_680_828_9e-17,
};

type Square = [[Pair; 3]; 3];

impl Deck {
    /// What `movements`, one for each node, miss the loads by: at each node the load there
    /// less the force the stress puts there, in newtons, along what the deck leaves free of
    /// it. It's worked in pairs of doubles, and only what comes of it is rounded.
    ///
    /// Those two forces all but cancel, and on a thin part each is itself a small difference
    /// of large numbers. In doubles, what's left would be mostly the rounding of the working.
    pub(super) fn missed(&self, movements: &[[f64; 3]]) -> Result<Vec<[f64; 3]>, Fault> {
        let (nodes, elements) = (movements.len(), self.mesh.elements.len());
        let _span = tracing::debug_span!("work_missed", nodes, elements).entered();
        let mut left: Vec<_> = (self.forces.iter())
            .map(|force| force.map(Pair::from))
            .collect();
        let points: [_; 4] = std::array::from_fn(slopes);
        for (element, has) in self.mesh.elements.iter().enumerate() {
            let has = has.map(|node| node as usize);
            let places = has.map(|node| self.mesh.nodes[node]);
            let moved = has.map(|node| movements[node]);
            for slopes in &points {
                let forces = internal(self.material, &places, &moved, slopes)
                    .ok_or(Fault::Folded { element })?;
                for (node, force) in has.into_iter().zip(forces) {
                    left[node] = each(|axis| left[node][axis] - force[axis]);
                }
            }
        }
        let mut rows = self.rows.iter().peekable();
        let missed = left.into_iter().enumerate().map(|(node, left)| {
            let mut held = Vec::new();
            while let Some(row) = rows.next_if(|row| row.node as usize == node) {
                held.push(row.along.map(Pair::from));
            }
            along_free(left, &held).map(|part| part.high)
        });
        Ok(missed.collect())
    }
}

/// `force` without its part along what's `held`.
fn along_free(force: [Pair; 3], held: &[[Pair; 3]]) -> [Pair; 3] {
    match held {
        [] => force,
        [one] => {
            let part = dot(*one, force) / dot(*one, *one);
            each(|axis| force[axis] - one[axis] * part)
        }
        [one, other] => {
            let free = each(|axis| {
                let [next, last] = others(axis);
                one[next] * other[last] - one[last] * other[next]
            });
            let part = dot(free, force) / dot(free, free);
            free.map(|along| along * part)
        }
        _ => [Pair::default(); 3],
    }
}

/// The force the stress at one of an element's four points puts on each of its ten nodes, by
/// `element`'s formulas. None where the element turns inside out there, or has no volume.
fn internal(
    material: Lame,
    places: &[[f64; 3]; 10],
    moved: &[[f64; 3]; 10],
    slopes: &[[Pair; 3]; 10],
) -> Option<[[Pair; 3]; 10]> {
    let j = outer(places, slopes);
    let cofactors: Square = square(|row, column| {
        let ([a, b], [c, d]) = (others(row), others(column));
        j[a][c] * j[b][d] - j[a][d] * j[b][c]
    });
    let determinant = dot(j[0], cofactors[0]);
    if !(determinant.high.is_finite() && determinant.high > 0.0) {
        return None;
    }
    // Each gradient, and so the stress, is worked as many times too large as the determinant
    // is. The volume there is a 24th of it, so one quotient puts all three right.
    let gradients = slopes.map(|slope| each(|axis| dot(slope, cofactors[axis])));
    let right = Pair::from(1.0) / (determinant * 24.0);
    let by_axis = outer(moved, &gradients);
    let all = (by_axis[0][0] + by_axis[1][1] + by_axis[2][2]) * material.lambda;
    let stress = square(|row, column| {
        let shear = (by_axis[row][column] + by_axis[column][row]) * material.mu;
        let stress = if row == column { shear + all } else { shear };
        stress * right
    });
    Some(gradients.map(|gradient| each(|axis| dot(stress[axis], gradient))))
}

/// How each of the ten shape functions changes along the element's axes, at the point nearest
/// corner `near`.
pub(super) fn slopes(near: usize) -> [[Pair; 3]; 10] {
    let at = |corner| if corner == near { NEAR } else { FAR };
    std::array::from_fn(|node| {
        each(|axis| match node.checked_sub(4) {
            None => (at(node) * 4.0 - Pair::from(1.0)) * CORNERS[node][axis],
            Some(edge) => {
                let [a, b] = EDGES[edge];
                (at(a) * CORNERS[b][axis] + at(b) * CORNERS[a][axis]) * 4.0
            }
        })
    })
}

/// Σ a ⊗ b over ten nodes.
fn outer(a: &[[f64; 3]; 10], b: &[[Pair; 3]; 10]) -> Square {
    let mut sum = Square::default();
    for (a, b) in a.iter().zip(b) {
        sum = square(|row, column| sum[row][column] + b[column] * a[row]);
    }
    sum
}

fn dot(a: [Pair; 3], b: [Pair; 3]) -> Pair {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The two of the three axes that come after `axis`, in turn.
fn others(axis: usize) -> [usize; 2] {
    [(axis + 1) % 3, (axis + 2) % 3]
}

fn each(of: impl FnMut(usize) -> Pair) -> [Pair; 3] {
    std::array::from_fn(of)
}

fn square(of: impl Fn(usize, usize) -> Pair) -> Square {
    std::array::from_fn(|row| std::array::from_fn(|column| of(row, column)))
}
