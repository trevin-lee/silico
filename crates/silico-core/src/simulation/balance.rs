//! Whether a solve holds its loads (docs/design/simulation.md, section 7.4). At every
//! direction a node can move in, the force the stress puts there must equal the load, to
//! what rounding is worth, which is worked out and not chosen: a thin part's forces are small
//! differences of large numbers, and a stout one's aren't.

use silico_protocol::vec3::{dot, norm};

use super::element::Worked;
use super::{Deck, Fault, Missed, free, within};

/// How much a rounding is of the number it rounds, at the most: one part in 2⁵².
const ROUNDING: f64 = f64::EPSILON;

/// The most of its loads' work that rounding may move in a solve that counts. At it the movement
/// of a strip pushed at its end is good to about three digits.
pub(super) const MOST_ROUNDING: f64 = 1e-3;

/// How far a node moves, as a share of the farthest movement, for its work to count in full.
const FULL_REACH: f64 = 0.01;

/// How many times what rounding is worth a force may miss by.
pub(super) const MOST_MISS: f64 = 16.0;

/// The share of the whole load that any force may miss by, however little rounding is worth
/// where it is.
const LEAST_MISS: f64 = 1e-12;

/// What a solve that counts came to.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Balance {
    /// How far rounding may move `work`.
    pub rounding: f64,
    /// The work the loads do, in newton millimetres, but for that of what hardly moves: each load
    /// times how far what it's on moves along it, and less than that where a node moves less than
    /// a hundredth as far as the farthest does.
    pub work: f64,
    /// The load on what's free to move, in newtons: the sum of each node's.
    pub loaded: f64,
    /// The force that misses its load by the most, as a multiple of what rounding is worth
    /// there.
    pub missed: f64,
    /// And the same of how far a held node moves along what holds it. The worst miss of all
    /// is the greater of the two.
    pub slipped: f64,
}

/// Judges `movements`, from which `worked` comes, as the answer to `deck`. First that doubles
/// can carry the solve at all; then that each free direction balances and each held row is
/// kept, counted together.
pub(super) fn balance(
    deck: &Deck,
    movements: &[[f64; 3]],
    worked: &Worked,
) -> Result<Balance, Fault> {
    let _span = tracing::debug_span!("balance", nodes = movements.len()).entered();
    let farthest = farthest(movements);
    let mut rows = deck.rows.iter().peekable();
    let (mut squares, mut work, mut loaded) = (0.0, 0.0, 0.0);
    let mut roughest = (0, 0.0);
    let mut sums = Vec::with_capacity(movements.len() * 3);
    let mut holds = Misses::default();
    for (node, moved) in movements.iter().enumerate() {
        let mut held = Vec::new();
        while let Some(row) = rows.next_if(|row| row.node as usize == node) {
            held.push(row.along);
        }
        let force = deck.forces[node];
        // A force that's off moves the farthest node by that much times how far a newton on that
        // node would move this one. All along a limb that goes as this one's own movement does; in
        // a stout part beside it, it's next to nothing, whatever that part's own loads do there.
        let reach = (norm(*moved) / (FULL_REACH * farthest.1)).min(1.0);
        let counts = reach * reach;
        let mut load_squared = 0.0;
        for along in free(&held) {
            let sizes = along.map(f64::abs);
            let far = dot(along, *moved) * counts;
            let rough = dot(sizes, worked.moving[node]) * far.abs();
            squares += rough * rough;
            if rough > roughest.1 {
                roughest = (node, rough);
            }
            let load = dot(along, force);
            work += load * far;
            load_squared += load * load;
            let missed = std::array::from_fn(|axis| worked.internal[node][axis] - force[axis]);
            let size: [f64; 3] = std::array::from_fn(|axis| {
                worked.moving[node][axis] + worked.shaping[node][axis] + force[axis].abs()
            });
            sums.push((node, along, dot(along, missed), dot(sizes, size)));
        }
        loaded += f64::sqrt(load_squared);
        for along in held {
            let parts: [f64; 3] = std::array::from_fn(|axis| along[axis] * moved[axis]);
            let size = parts[0].abs() + parts[1].abs() + parts[2].abs();
            holds.judge(
                node,
                along,
                parts[0] + parts[1] + parts[2],
                ROUNDING * size,
                norm(along),
            );
        }
    }
    let rounding = ROUNDING * f64::sqrt(squares);
    // Work under 0 is all but always a movement the other way, which the balance finds. Rounding
    // past what a double holds isn't within work that is too.
    if !rounding.is_finite() || !within(rounding, MOST_ROUNDING * f64::abs(work)) {
        return Err(swallowed(deck, farthest, rounding, work, roughest.0));
    }
    let usual = usual(deck, &sums);
    // A solver carries the loads through every node it works out, so a force has some of their
    // rounding even where nothing near it moves.
    let least = LEAST_MISS * loaded / MOST_MISS;
    let mut loads = Misses::default();
    for (node, along, missed, size) in sums {
        let worth = ROUNDING * size.max(usual[node]);
        loads.judge(node, along, missed, worth.max(least), 1.0);
    }
    let misses = loads.over + holds.over;
    if misses > 0 {
        let (of, worst) = match worse(holds.worst.times, loads.worst.times) {
            true => (Missed::Hold, holds.worst),
            false => (Missed::Load, loads.worst),
        };
        return Err(Fault::Unbalanced {
            misses,
            of,
            times: worst.times,
            node: worst.node,
            along: worst.along,
            by: worst.by,
            worth: worst.worth,
        });
    }
    Ok(Balance {
        rounding,
        work,
        loaded,
        missed: loads.worst.times,
        slipped: holds.worst.times,
    })
}

/// The size that's usual about each node: the mean over an element's free directions, of the
/// element there that has the most. A solver works each force from those about it, so where a
/// node hardly moves, and its own force has next to no rounding, it still has some of theirs.
fn usual(deck: &Deck, sums: &[(usize, [f64; 3], f64, f64)]) -> Vec<f64> {
    let mut at = vec![(0.0, 0.0); deck.forces.len()];
    for &(node, .., size) in sums {
        at[node].0 += size;
        at[node].1 += 1.0;
    }
    let mut most = vec![0.0_f64; at.len()];
    for element in deck.mesh.elements() {
        let of = element.map(|node| at[node as usize]);
        let free: f64 = of.iter().map(|(_, free)| free).sum();
        let sizes: f64 = of.iter().map(|(sizes, _)| sizes).sum();
        for node in element.map(|node| node as usize) {
            // One held at every node has no mean, and `max` passes over it.
            most[node] = most[node].max(sizes / free);
        }
    }
    most
}

/// How many directions missed by more than they may, and the worst of all that were judged.
#[derive(Default)]
struct Misses {
    over: u64,
    worst: Miss,
}

#[derive(Default)]
struct Miss {
    node: usize,
    along: [f64; 3],
    by: f64,
    worth: f64,
    times: f64,
}

impl Misses {
    /// Takes `node`'s miss `by` along `along`, where rounding is `worth` that much. Both are
    /// along a line `long` times a unit, and are told along a unit.
    fn judge(&mut self, node: usize, along: [f64; 3], by: f64, worth: f64, long: f64) {
        let by = by.abs();
        if !within(by, MOST_MISS * worth) {
            self.over += 1;
        }
        let times = if by == 0.0 { 0.0 } else { by / worth };
        if worse(times, self.worst.times) {
            self.worst = Miss {
                node,
                along,
                by: by / long,
                worth: worth / long,
                times,
            };
        }
    }
}

/// Whether a miss of `times` is worse than one of `than`. One that isn't a number is worse
/// than any that is.
fn worse(times: f64, than: f64) -> bool {
    !within(times, than) && !than.is_nan()
}

/// The node that moves farthest, the first of those alike, and how far.
fn farthest(movements: &[[f64; 3]]) -> (usize, f64) {
    let mut farthest = (0, 0.0);
    for (node, moved) in movements.iter().enumerate() {
        let size = norm(*moved);
        if size > farthest.1 {
            farthest = (node, size);
        }
    }
    farthest
}

fn swallowed(
    deck: &Deck,
    farthest: (usize, f64),
    rounding: f64,
    work: f64,
    roughest: usize,
) -> Fault {
    let nodes = deck.mesh.nodes();
    Fault::Swallowed {
        rounding,
        work,
        moved: farthest.1,
        moved_at: nodes[farthest.0],
        roughest_at: nodes[roughest],
    }
}
