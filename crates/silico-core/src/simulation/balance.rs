//! What a solve's forces miss its loads by, and how much of that they may
//! (docs/design/simulation.md, section 7.4). At every direction a node can move in, the force
//! the stress puts there must equal the load, to what rounding is worth, which is worked out
//! and not chosen: a thin part's forces are small differences of large numbers, and a stout
//! one's aren't.
//!
//! There are two measures of it. [`allowed`] is what an answer that's given may miss by, and
//! [`left`] is held to what a direct solve can leave of the load it was given. In a part that
//! rounds by much that's more, and past it something besides rounding is at fault.

use silico_protocol::vec3::{dot, norm};

use super::element::{Worked, pushed, stiffness};
use super::{Deck, Fault, Missed, free, within};

/// How much a rounding is of the number it rounds, at the most: one part in 2⁵².
const ROUNDING: f64 = f64::EPSILON;

/// How many times what rounding is worth a force may miss by.
pub(super) const MOST_MISS: f64 = 16.0;

/// And the most that rounding can have a solve miss its load by, however little of it a part's
/// joint leaves the solver. 43.6 is the most it has, of a wire wound in 64 legs, and a load that's
/// wrong by just enough for the balance to see has 23,687.
pub(super) const MOST_ROUNDING: f64 = 1000.0;

/// The share of the whole load that any force may miss by, however little rounding is worth
/// where it is.
const LEAST_MISS: f64 = 1e-12;

/// What a study's answer came to.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Balance {
    /// The load on what's free to move, in newtons: the sum of each node's.
    pub loaded: f64,
    /// The force that misses its load by the most in the first answer, as a multiple of what
    /// rounding is worth there. A thin part's can be far past 16. A stout part's isn't, or its
    /// first deck was at fault, which only the tests are told: a correction puts that right.
    pub first: f64,
    /// And in the answer that's given: at most 16.
    pub missed: f64,
    /// And the same of how far a held node moves along what holds it, the most in any of the
    /// solves.
    pub slipped: f64,
}

/// Which of section 7.4's three says how much a force may miss by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Part {
    /// What its own sums round by.
    #[default]
    Own,
    /// What's usual about it.
    Usual,
    /// A little of the whole load.
    Loads,
}

/// What the force along one free direction may miss its load by.
#[derive(Debug, Clone)]
pub(super) struct Allowed {
    node: usize,
    along: [f64; 3],
    /// A sixteenth of it, in newtons.
    worth: f64,
    part: Part,
}

/// What each force may miss its load by in any answer to `deck` that's given, and the load on
/// what's free, in newtons. `worked` is of the first answer, whatever's added to it later:
/// that's the size the solves had.
pub(super) fn allowed(deck: &Deck, worked: &Worked) -> (Vec<Allowed>, f64) {
    let mut sums = Vec::with_capacity(deck.forces.len() * 3);
    let mut loads = vec![0.0; deck.forces.len()];
    each_free(deck, |node, along| {
        let load = dot(along, deck.forces[node]);
        loads[node] += load * load;
        sums.push((node, along, own(deck, worked, node, along)));
    });
    let loaded = loads.into_iter().map(f64::sqrt).sum();
    let usual = usual(deck, &sums);
    // A solver carries the loads through every node it works out, so a force has some of their
    // rounding even where nothing near it moves.
    let least = LEAST_MISS * loaded / MOST_MISS;
    let allowed = sums.into_iter().map(|(node, along, own)| {
        let mut allowed = Allowed {
            node,
            along,
            worth: ROUNDING * own,
            part: Part::Own,
        };
        for (worth, part) in [(ROUNDING * usual[node], Part::Usual), (least, Part::Loads)] {
            if worth > allowed.worth {
                (allowed.worth, allowed.part) = (worth, part);
            }
        }
        allowed
    });
    (allowed.collect(), loaded)
}

/// What the forces `internal`, of an answer to `deck`, miss their loads by, against what's
/// `allowed`; and what says how much the worst of them may.
pub(super) fn judged(deck: &Deck, allowed: &[Allowed], internal: &[[f64; 3]]) -> (Misses, Part) {
    let (mut misses, mut part) = (Misses::default(), Part::default());
    for of in allowed {
        let by = missed(deck, internal, of.node, of.along);
        if misses.judge(of.node, of.along, by, MOST_MISS * of.worth, 1.0) {
            part = of.part;
        }
    }
    (misses, part)
}

/// How far `movements` take held nodes along the rows that hold them, against what rounding is
/// worth in a row. A solver settles a node by its row, so nothing else that rounds reaches it.
pub(super) fn slips(deck: &Deck, movements: &[[f64; 3]]) -> Misses {
    let mut slips = Misses::default();
    for row in &deck.rows {
        let node = row.node as usize;
        let parts: [f64; 3] = std::array::from_fn(|axis| row.along[axis] * movements[node][axis]);
        let size = parts[0].abs() + parts[1].abs() + parts[2].abs();
        slips.judge(
            node,
            row.along,
            parts[0] + parts[1] + parts[2],
            MOST_MISS * ROUNDING * size,
            norm(row.along),
        );
    }
    slips
}

/// What `movements`, `ccx`'s answer to `deck`, miss its load by, against what a direct solve
/// in doubles can leave of it. That's 16 times what a force's own sums round by, or, where
/// it's more,
///
/// > 2⁻⁵² √kᵢᵢ √(Σⱼ kⱼⱼ uⱼ²)
///
/// with k the stiffness's diagonal and u the movements, over every free direction j. It tells
/// a fault from rounding, and never what may be given: it sums over the whole body, so a limp
/// strip lets a good deal of a small load go missing from the block it's cut from.
///
/// It's a model and no bound. What's proved of such a solve is that the entry between i and j
/// is wrong by at most some multiple of √(kᵢᵢ kⱼⱼ), one that grows with the matrix. This takes
/// the multiple as 1, and the errors as adding up as if they had nothing to do with each
/// other. It's for `ccx`'s `SPOOLES`, which factors in doubles, and for no solver besides.
// SEAM: parts tied together need the diagonal of the system that's solved, with the ties folded
// into it, and not the elements' own.
pub(super) fn left(deck: &Deck, movements: &[[f64; 3]], worked: &Worked) -> Result<Misses, Fault> {
    let blocks = stiffness(&deck.mesh, deck.material)?;
    let mut free = Vec::with_capacity(movements.len() * 3);
    let mut squares = 0.0;
    each_free(deck, |node, along| {
        let stiff = dot(along, pushed(&blocks[node], along));
        let moved = dot(along, movements[node]);
        squares += stiff * moved * moved;
        free.push((node, along, stiff.sqrt()));
    });
    let whole = f64::sqrt(squares);
    // A held node's movement isn't in the sum, and is in its neighbours' forces.
    if !whole.is_finite() || !movements.iter().all(|by| norm(*by).is_finite()) {
        return Err(Fault::Unread {
            cause: "it moves nodes farther than a double's square can hold".into(),
        });
    }
    let mut left = Misses::default();
    for (node, along, root) in free {
        let own = MOST_MISS * own(deck, worked, node, along);
        let may = ROUNDING * own.max(root * whole);
        let by = missed(deck, &worked.internal, node, along);
        left.judge(node, along, by, may, 1.0);
    }
    Ok(left)
}

/// The fault that a study's `solve`, counted from 1, has, where it `left` more of its load than
/// a direct solve can, or `slips`.
pub(super) fn unbalanced(solve: u32, left: &Misses, slips: &Misses) -> Result<(), Fault> {
    let misses = left.over + slips.over;
    if misses == 0 {
        return Ok(());
    }
    let (of, worst) = if worse(slips.worst.times, left.worst.times) {
        (Missed::Hold, &slips.worst)
    } else {
        (Missed::Load, &left.worst)
    };
    Err(Fault::Unbalanced {
        solve,
        misses,
        of,
        times: worst.times,
        node: worst.node,
        along: worst.along,
        by: worst.by,
        may: worst.may,
    })
}

/// Calls `with` for each direction `deck` leaves each node free in.
pub(super) fn each_free(deck: &Deck, mut with: impl FnMut(usize, [f64; 3])) {
    let mut rows = deck.rows.iter().peekable();
    let mut held = Vec::new();
    for node in 0..deck.forces.len() {
        held.clear();
        while let Some(row) = rows.next_if(|row| row.node as usize == node) {
            held.push(row.along);
        }
        for along in free(&held) {
            with(node, along);
        }
    }
}

/// `along`'s sizes, which a sum of sizes is taken along.
fn sizes(along: [f64; 3]) -> [f64; 3] {
    along.map(f64::abs)
}

/// The size of what `node`'s force along `along` is a difference of, its load with it.
fn own(deck: &Deck, worked: &Worked, node: usize, along: [f64; 3]) -> f64 {
    let size = std::array::from_fn(|axis| {
        worked.moving[node][axis] + worked.shaping[node][axis] + deck.forces[node][axis].abs()
    });
    dot(sizes(along), size)
}

/// What the force at `node` along `along` misses its load by.
fn missed(deck: &Deck, internal: &[[f64; 3]], node: usize, along: [f64; 3]) -> f64 {
    let missed = std::array::from_fn(|axis| internal[node][axis] - deck.forces[node][axis]);
    dot(along, missed)
}

/// The size that's usual about each node: the mean over an element's free directions, of the
/// element there that has the most. A solver works each force from those about it, so where a
/// node hardly moves, and its own force has next to no rounding, it still has some of theirs.
fn usual(deck: &Deck, sums: &[(usize, [f64; 3], f64)]) -> Vec<f64> {
    let mut at = vec![(0.0, 0.0); deck.forces.len()];
    for &(node, _, size) in sums {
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
#[derive(Debug, Default)]
pub(super) struct Misses {
    pub over: u64,
    pub worst: Miss,
}

#[derive(Debug, Default)]
pub(super) struct Miss {
    pub node: usize,
    pub along: [f64; 3],
    pub by: f64,
    /// How much it may.
    pub may: f64,
    /// How many times that it does.
    pub times: f64,
}

impl Misses {
    /// Takes `node`'s miss `by` along `along`, where `may` is the most it can be, and says
    /// whether it's the worst so far. Both are along a line `long` times a unit, and are told
    /// along a unit.
    fn judge(&mut self, node: usize, along: [f64; 3], by: f64, may: f64, long: f64) -> bool {
        let by = by.abs();
        if !within(by, may) {
            self.over += 1;
        }
        let times = if by == 0.0 { 0.0 } else { by / may };
        let worst = worse(times, self.worst.times);
        if worst {
            self.worst = Miss {
                node,
                along,
                by: by / long,
                may: may / long,
                times,
            };
        }
        worst
    }

    /// The worst, as a multiple of a sixteenth of what it may be: 16 is the most that passes.
    pub fn reads(&self) -> f64 {
        MOST_MISS * self.worst.times
    }
}

/// Whether a miss of `times` is worse than one of `than`. One that isn't a number is worse
/// than any that is.
fn worse(times: f64, than: f64) -> bool {
    !within(times, than) && !than.is_nan()
}
