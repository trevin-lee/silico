//! An answer that's known (docs/design/simulation.md, section 7.4). A piece that hangs from the
//! rest of its body by a hair is held harder by rounding than by the hair, so no correction moves
//! it to where it should be, and two solves agree on the wrong place. Asked to move the whole part
//! as one piece, the solver misses some of that, as rounding has it, and asked for exactly what it
//! missed, it misses it all again. A stout part's solver misses next to none of it again.

use silico_protocol::vec3::{cross, dot, norm, sub};

use super::balance::each_free;
use super::fault::Solve;
use super::pairs::Pair;
use super::{Deck, Fault, within};

/// The `long` past which it's asked. The least at which a wrong answer has been given without it
/// is 17,450, of a wire wound to and fro.
pub(super) const ASKED_PAST: f64 = 10_000.0;

/// The most of what it missed that the solver may miss again, as a share of it. That's what each
/// correction leaves of what's wrong, and more than this isn't settled in the two there are.
pub(super) const MOST_LEFT: f64 = 0.03;

/// How far a solver strayed from an answer that's known.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Strayed {
    /// The most it missed of any part of it, as a share of how far the farthest node moves.
    pub missed: f64,
    /// The most it missed again when it was asked for that, as a share of it.
    pub again: f64,
}

/// What a solver is asked for of an answer that's known: that, and then what it missed of it.
#[derive(Debug, Clone)]
pub(super) struct Known {
    pub movements: Vec<[f64; 3]>,
    /// The loads that would give them.
    pub loads: Vec<[Pair; 3]>,
    /// How far the study's first answer moves the farthest node, which the part is moved and
    /// turned by about.
    farthest: f64,
    /// What the solver missed of the known answer, as a share of that, once it's asked for it.
    missed: Option<f64>,
}

/// What asking comes to.
#[derive(Debug)]
pub(super) enum Told {
    /// What to ask next.
    Ask(Known),
    /// How far it strayed, which is near enough.
    Near(Strayed),
    /// How far, which is too far.
    Far(Strayed),
}

impl Known {
    /// Of `deck`, whose study's first answer moves the farthest node by `farthest`: every node
    /// moved by U (1, 1, 1) + U (1, 1, 1) × (x − c) ÷ h along what's free of it, U that, c the
    /// middle of the box about the mesh, and h half its diagonal.
    pub fn new(deck: &Deck, farthest: f64) -> Result<Self, Fault> {
        let (least, most) = deck.mesh.bounds();
        let middle = std::array::from_fn(|axis| (least[axis] + most[axis]) / 2.0);
        let reach = norm(sub(most, least)) / 2.0;
        let mut movements = vec![[0.0; 3]; deck.mesh.nodes().len()];
        each_free(deck, |node, along| {
            let turned = cross([1.0; 3], sub(deck.mesh.nodes[node], middle));
            let whole = turned.map(|by| farthest * (1.0 + by / reach));
            let part = dot(along, whole);
            for (moved, along) in movements[node].iter_mut().zip(along) {
                *moved += part * along;
            }
        });
        Ok(Self {
            loads: deck.loads_of(&movements)?,
            movements,
            farthest,
            missed: None,
        })
    }

    /// Which solve it is.
    pub fn solve(&self) -> Solve {
        match self.missed {
            None => Solve::Known,
            Some(_) => Solve::Missed,
        }
    }

    /// What the solver's answer to it, `movements`, comes to, on the study's `deck`. What it
    /// missed is asked for next, once, and it may miss no more than [`MOST_LEFT`] of that again.
    pub fn told(self, deck: &Deck, movements: &[[f64; 3]]) -> Result<Told, Fault> {
        let asked = self.movements.iter().zip(movements);
        let left: Vec<_> = asked.map(|(asked, by)| sub(*by, *asked)).collect();
        let (missed, again) = match self.missed {
            Some(missed) => (missed, share(greatest(&left), greatest(&self.movements))),
            None => {
                let missed = share(greatest(&left), self.farthest);
                // Nothing missed is nothing to ask for.
                if missed != 0.0 {
                    return Ok(Told::Ask(Self {
                        loads: deck.loads_of(&left)?,
                        movements: left,
                        missed: Some(missed),
                        ..self
                    }));
                }
                (0.0, 0.0)
            }
        };
        tracing::info!(
            missed,
            again,
            "a study's solver strayed from a known answer"
        );
        let strayed = Strayed { missed, again };
        Ok(match within(again, MOST_LEFT) {
            true => Told::Near(strayed),
            false => Told::Far(strayed),
        })
    }
}

/// The greatest size of any component.
pub(super) fn greatest(movements: &[[f64; 3]]) -> f64 {
    let sizes = movements.iter().flatten().map(|by| by.abs());
    sizes.fold(0.0, f64::max)
}

/// `part` as a share of `whole`. Nothing is none of anything.
pub(super) fn share(part: f64, whole: f64) -> f64 {
    if part == 0.0 { 0.0 } else { part / whole }
}
