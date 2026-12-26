//! A study's solves, and when what they come to is given (docs/design/simulation.md, section
//! 7.4). Most take one. Where there's a [`Doubt`] of the first answer, what it misses its loads
//! by is solved for and added to it, at most twice, till that changes it by next to nothing.

use super::balance::{self, Allowed, Balance, left, slips, unbalanced};
use super::doubt::{Doubt, far, long};
use super::element::{self, Worked};
use super::{Deck, Fault, Solved, within};

/// The most solves a study takes.
const MOST_SOLVES: u32 = 3;

/// The most the last correction of an answer that's given may come to, as a share of it.
pub(super) const MOST_CHANGE: f64 = 1e-3;

/// What a study's solves have come to so far.
#[derive(Debug)]
pub enum Judged {
    /// An answer to give.
    Given(Solved),
    /// One in doubt, to be solved again.
    Doubted(Doubted),
}

/// An answer in doubt.
#[derive(Debug, Clone)]
pub struct Doubted {
    deck: Deck,
    doubt: Doubt,
    allowed: Vec<Allowed>,
    balance: Balance,
    movements: Vec<[f64; 3]>,
    solves: u32,
    corrected: f64,
    missed: Vec<[f64; 3]>,
}

/// How large a correction is beside the answer it makes, each as a share of the greatest
/// component there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Change {
    pub movement: f64,
    pub stress: f64,
}

impl Change {
    fn most(self) -> f64 {
        self.movement.max(self.stress)
    }

    /// Whether the answer has settled: neither share is more than the last correction may be.
    pub fn settled(self) -> bool {
        within(self.most(), MOST_CHANGE)
    }
}

impl Judged {
    /// Judges `movements`, `ccx`'s answer to a study's `deck`. Refused where they don't answer
    /// it at all, or don't hold what the deck holds.
    pub fn first(deck: Deck, movements: Vec<[f64; 3]>) -> Result<Self, Fault> {
        let _span = tracing::debug_span!("judge", nodes = movements.len()).entered();
        let worked = element::work(&deck.mesh, deck.material, &movements)?;
        let (allowed, loaded) = balance::allowed(&deck, &worked);
        let (misses, part) = balance::judged(&deck, &allowed, &worked.internal);
        let (left, slips) = (left(&deck, &movements, &worked)?, slips(&deck, &movements));
        let balance = Balance {
            far: far(&deck, &movements, &worked),
            long: long(&deck.mesh),
            loaded,
            missed: misses.reads(),
            slipped: slips.reads(),
        };
        let doubt = Doubt::new(balance.far, balance.long, misses.over > 0);
        tracing::info!(
            solve = 1,
            reads = balance.missed,
            allowed_by = ?part,
            left = left.reads(),
            far = balance.far,
            long = balance.long,
            "a study was solved"
        );
        if doubt.is_raised() || slips.over > 0 {
            unbalanced(1, &left, &slips)?;
        }
        let missed = if doubt.is_raised() {
            deck.missed(&movements)?
        } else {
            Vec::new()
        };
        // Nothing missed is nothing to correct.
        if missed.iter().all(|missed| *missed == [0.0; 3]) {
            return Ok(Self::Given(given(
                movements, worked, balance, doubt, 1, 0.0,
            )));
        }
        if doubt.is_the_balances_alone() {
            tracing::warn!(
                reads = balance.missed,
                "a study's first solve doesn't balance, though nothing about its part accounts for it"
            );
        }
        Ok(Self::Doubted(Doubted {
            deck,
            doubt,
            allowed,
            balance,
            movements,
            solves: 1,
            corrected: 0.0,
            missed,
        }))
    }
}

impl Doubted {
    /// The load on each node that the answer so far misses: the next solve's.
    pub fn missed(&self) -> &[[f64; 3]] {
        &self.missed
    }

    /// Adds `movements` to the answer so far, `ccx`'s answer to `correction`, the study's deck
    /// with what's [`missed`](Self::missed) for its loads, and judges what that makes. Refused
    /// where they don't answer it, and once there have been as many solves as a study takes.
    pub fn corrected(mut self, correction: &Deck, movements: &[[f64; 3]]) -> Result<Judged, Fault> {
        let _span = tracing::debug_span!("correct", nodes = movements.len()).entered();
        self.solves += 1;
        let solve = self.solves;
        let by = element::work(&correction.mesh, correction.material, movements)?;
        let left = left(correction, movements, &by)?;
        let slips = slips(correction, movements);
        tracing::info!(
            solve,
            left = left.reads(),
            "a study's answer was solved for again"
        );
        unbalanced(solve, &left, &slips)?;
        self.balance.slipped = self.balance.slipped.max(slips.reads());
        for (sum, by) in self.movements.iter_mut().zip(movements) {
            for (sum, by) in sum.iter_mut().zip(by) {
                *sum += by;
            }
        }
        let worked = element::work(&self.deck.mesh, self.deck.material, &self.movements)?;
        let (misses, part) = balance::judged(&self.deck, &self.allowed, &worked.internal);
        self.balance.missed = misses.reads();
        let change = Change {
            movement: share(greatest(movements), greatest(&self.movements)),
            stress: share(by.sharpest, worked.sharpest),
        };
        tracing::info!(
            solve,
            movement = change.movement,
            stress = change.stress,
            reads = self.balance.missed,
            allowed_by = ?part,
            "a study's answer was corrected"
        );
        self.corrected = self.corrected.max(change.most());
        if change.settled() && misses.over == 0 {
            return Ok(Judged::Given(given(
                self.movements,
                worked,
                self.balance,
                self.doubt,
                solve,
                self.corrected,
            )));
        }
        if solve < MOST_SOLVES {
            self.missed = self.deck.missed(&self.movements)?;
            return Ok(Judged::Doubted(self));
        }
        Err(if change.settled() {
            Fault::Uncorrected {
                misses: misses.over,
            }
        } else {
            Fault::Unsettled {
                change: change.most(),
            }
        })
    }
}

/// The answer that's given, once `solves` have been.
fn given(
    movements: Vec<[f64; 3]>,
    worked: Worked,
    balance: Balance,
    doubt: Doubt,
    solves: u32,
    corrected: f64,
) -> Solved {
    Solved {
        movements,
        internal: worked.internal,
        stress: worked.stress,
        balance,
        doubt,
        solves,
        corrected,
    }
}

/// The greatest size of any component.
fn greatest(movements: &[[f64; 3]]) -> f64 {
    let sizes = movements.iter().flatten().map(|by| by.abs());
    sizes.fold(0.0, f64::max)
}

/// `part` as a share of `whole`. Nothing is none of anything.
fn share(part: f64, whole: f64) -> f64 {
    if part == 0.0 { 0.0 } else { part / whole }
}
