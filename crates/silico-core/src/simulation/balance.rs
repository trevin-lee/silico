//! Whether a solve holds its loads (docs/design/simulation.md, section 7.4). At every
//! direction a node can move in, the force the stress puts there must equal the load, to
//! what rounding is worth, which is worked out for each and not chosen: a thin part's forces
//! are small differences of large numbers, and a stout one's aren't.

use silico_protocol::vec3::dot;

use super::element::Worked;
use super::{Deck, Fault, free, within};

/// How much a rounding is of the number it rounds, at the most: one part in 2⁵².
const ROUNDING: f64 = f64::EPSILON;

/// The most of the load that rounding may be worth in a solve that counts. At it a strip's
/// movement is good to about three digits.
pub(super) const MOST_ROUNDING: f64 = 1e-3;

/// How many times what rounding is worth a force may miss by.
pub(super) const MOST_MISS: f64 = 16.0;

/// What a solve that counts came to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Balance {
    /// What rounding is worth over the whole part, in newtons.
    pub rounding: f64,
    /// The load on what's free to move, in newtons: the sum of each node's.
    pub loaded: f64,
    /// The worst miss, as a multiple of what rounding is worth where it is.
    pub worst: f64,
}

/// Judges `movements`, from which `worked` comes, as the answer to `deck`: that doubles can
/// carry the solve at all, that each free direction balances, and that each held row is
/// kept, in that order.
pub(super) fn balance(
    deck: &Deck,
    movements: &[[f64; 3]],
    worked: &Worked,
) -> Result<Balance, Fault> {
    let _span = tracing::debug_span!("balance", nodes = movements.len()).entered();
    let mut rows = deck.rows.iter().peekable();
    let (mut squares, mut loaded) = (0.0, 0.0);
    let mut roughest = (0, 0.0);
    let mut misses = Misses::default();
    for (node, moved) in movements.iter().enumerate() {
        let mut held = Vec::new();
        while let Some(row) = rows.next_if(|row| row.node as usize == node) {
            held.push(row.along);
        }
        let force = deck.forces[node];
        let mut pushed = 0.0;
        for along in free(&held) {
            let sizes = along.map(f64::abs);
            let rough = dot(sizes, worked.moving[node]);
            squares += rough * rough;
            if rough > roughest.1 {
                roughest = (node, rough);
            }
            let load = dot(along, force);
            pushed += load * load;
            let missed = std::array::from_fn(|axis| worked.internal[node][axis] - force[axis]);
            let worth: [f64; 3] = std::array::from_fn(|axis| {
                worked.moving[node][axis] + worked.shaping[node][axis] + force[axis].abs()
            });
            misses.judge(node, along, dot(along, missed), dot(sizes, worth));
        }
        loaded += f64::sqrt(pushed);
        for along in held {
            let parts: [f64; 3] = std::array::from_fn(|axis| along[axis] * moved[axis]);
            let size = parts[0].abs() + parts[1].abs() + parts[2].abs();
            misses.judge(node, along, parts[0] + parts[1] + parts[2], size);
        }
    }
    let rounding = ROUNDING * f64::sqrt(squares);
    if !within(rounding, MOST_ROUNDING * loaded) {
        return Err(swallowed(deck, movements, rounding, loaded, roughest.0));
    }
    match misses.worst {
        Some(worst) if misses.over > 0 => Err(Fault::Unbalanced {
            misses: misses.over,
            times: worst.times,
            node: worst.node,
            along: worst.along,
            missed: worst.missed,
            worth: worst.worth,
        }),
        worst => Ok(Balance {
            rounding,
            loaded,
            worst: worst.map_or(0.0, |worst| worst.times),
        }),
    }
}

/// What missed, and the worst of it.
#[derive(Default)]
struct Misses {
    over: u64,
    worst: Option<Miss>,
}

struct Miss {
    node: usize,
    along: [f64; 3],
    missed: f64,
    worth: f64,
    times: f64,
}

impl Misses {
    /// Takes `node`'s miss along `along`, where the numbers it's a difference of come to
    /// `size`.
    fn judge(&mut self, node: usize, along: [f64; 3], missed: f64, size: f64) {
        let missed = missed.abs();
        let worth = ROUNDING * size;
        if !within(missed, MOST_MISS * worth) {
            self.over += 1;
        }
        let times = if missed == 0.0 { 0.0 } else { missed / worth };
        // One that isn't a number is worse than any that is.
        let beaten = |worst: &Miss| within(times, worst.times) || worst.times.is_nan();
        if !self.worst.as_ref().is_some_and(beaten) {
            self.worst = Some(Miss {
                node,
                along,
                missed,
                worth,
                times,
            });
        }
    }
}

fn swallowed(
    deck: &Deck,
    movements: &[[f64; 3]],
    rounding: f64,
    loaded: f64,
    node: usize,
) -> Fault {
    let size = |moved: &[f64; 3]| dot(*moved, *moved).sqrt();
    let mut greatest = (0, 0.0);
    for (node, moved) in movements.iter().enumerate() {
        if size(moved) > greatest.1 {
            greatest = (node, size(moved));
        }
    }
    let nodes = deck.mesh.nodes();
    Fault::Swallowed {
        rounding,
        loaded,
        moved: greatest.1,
        moved_at: nodes[greatest.0],
        roughest_at: nodes[node],
    }
}
