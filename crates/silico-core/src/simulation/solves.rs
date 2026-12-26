//! A study's solves, and when what they come to is given (docs/design/simulation.md, section
//! 7.4). Nothing about a part says how far rounding has moved its answer, so every one is solved
//! again for what it misses its loads by, which is added to it, once or twice, till that changes
//! it by next to nothing. A part with a hair in it is first asked for an answer that's [`Known`].

use super::balance::{self, Allowed, Balance, left, slips, unbalanced};
use super::element::{self, Worked};
use super::known::{ASKED_PAST, Known};
use super::pairs::Pair;
use super::{Deck, Fault, Solve, Solved, within};

/// The most times a study is solved, the known answer apart.
const MOST_SOLVES: u32 = 3;

/// The most the last correction of an answer that's given may come to, as a share of it.
pub(super) const MOST_CHANGE: f64 = 1e-3;

/// What a study's solves have come to so far.
#[derive(Debug)]
pub enum Judged {
    /// An answer to give.
    Given(Solved),
    /// One that takes another solve.
    Again(Box<SoFar>),
}

/// An answer that takes another solve.
#[derive(Debug, Clone)]
pub struct SoFar {
    deck: Deck,
    allowed: Vec<Allowed>,
    balance: Balance,
    movements: Vec<[f64; 3]>,
    solves: u32,
    /// What it misses the study's loads by.
    missed: Vec<[Pair; 3]>,
    /// What the next solve is asked for before that, if anything.
    known: Option<Known>,
    /// How far off the solver was from it, once it's been asked.
    off: Option<f64>,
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
    /// it.
    pub fn first(deck: Deck, movements: Vec<[f64; 3]>) -> Result<Self, Fault> {
        let _span = tracing::debug_span!("judge", nodes = movements.len()).entered();
        let worked = element::work(&deck.mesh, deck.material, &movements)?;
        let (allowed, loaded) = balance::allowed(&deck, &worked);
        let (misses, part) = balance::judged(&deck, &allowed, &worked.internal);
        let (left, slips) = (left(&deck, &movements, &worked)?, slips(&deck, &movements));
        let long = deck.mesh.long();
        let balance = Balance {
            loaded,
            first: misses.reads(),
            missed: misses.reads(),
            slipped: slips.reads(),
        };
        tracing::info!(
            solve = 1,
            reads = balance.first,
            allowed_by = ?part,
            left = left.reads(),
            long,
            "a study was solved"
        );
        unbalanced(Solve::Study(1), &left, &slips)?;
        let missed = deck.missed(&movements)?;
        // Nothing missed is nothing to correct.
        if missed.iter().all(|missed| *missed == [Pair::default(); 3]) {
            return Ok(Self::Given(Solved {
                movements,
                internal: worked.internal,
                stress: worked.stress,
                balance,
                solves: 1,
                last_correction: 0.0,
                off: None,
            }));
        }
        let known = match within(long, ASKED_PAST) {
            true => None,
            false => Some(Known::new(&deck, &movements)?),
        };
        Ok(Self::Again(Box::new(SoFar {
            deck,
            allowed,
            balance,
            movements,
            solves: 1,
            missed,
            known,
            off: None,
        })))
    }
}

impl SoFar {
    /// The load on each node that the next solve is asked for.
    pub fn loads(&self) -> &[[Pair; 3]] {
        match &self.known {
            Some(known) => &known.loads,
            None => &self.missed,
        }
    }

    /// Judges `movements`, `ccx`'s answer to `deck`, the study's with these
    /// [`loads`](Self::loads): how far off the known answer it is, or what the sum comes to once
    /// it's added. Refused where they don't answer it, where they're too far off, and once the
    /// study has been solved as many times as it may be.
    pub fn and(mut self, deck: &Deck, movements: &[[f64; 3]]) -> Result<Judged, Fault> {
        let _span = tracing::debug_span!("judge_again", nodes = movements.len()).entered();
        let by = element::work(&deck.mesh, deck.material, movements)?;
        let (left, slips) = (left(deck, movements, &by)?, slips(deck, movements));
        self.balance.slipped = self.balance.slipped.max(slips.reads());
        let Some(known) = self.known.take() else {
            self.solves += 1;
            let solve = self.solves;
            tracing::info!(solve, left = left.reads(), "a study was solved again");
            unbalanced(Solve::Study(solve), &left, &slips)?;
            return self.corrected(movements, &by);
        };
        let left_by = left.reads();
        tracing::info!(
            left = left_by,
            "a study's solver was asked for a known answer"
        );
        unbalanced(Solve::Known, &left, &slips)?;
        let off = known.off(movements)?;
        tracing::info!(off, "a study's solver knew it well enough");
        self.off = Some(off);
        Ok(Judged::Again(Box::new(self)))
    }

    /// Adds the correction `movements`, whose stress is worked in `by`, and judges the sum.
    fn corrected(mut self, movements: &[[f64; 3]], by: &Worked) -> Result<Judged, Fault> {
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
            solve = self.solves,
            movement = change.movement,
            stress = change.stress,
            reads = self.balance.missed,
            allowed_by = ?part,
            "a study's answer was corrected"
        );
        if change.settled() && misses.over == 0 {
            return Ok(Judged::Given(Solved {
                movements: self.movements,
                internal: worked.internal,
                stress: worked.stress,
                balance: self.balance,
                solves: self.solves,
                last_correction: change.most(),
                off: self.off,
            }));
        }
        if self.solves < MOST_SOLVES {
            self.missed = self.deck.missed(&self.movements)?;
            return Ok(Judged::Again(Box::new(self)));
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

/// The greatest size of any component.
fn greatest(movements: &[[f64; 3]]) -> f64 {
    let sizes = movements.iter().flatten().map(|by| by.abs());
    sizes.fold(0.0, f64::max)
}

/// `part` as a share of `whole`. Nothing is none of anything.
fn share(part: f64, whole: f64) -> f64 {
    if part == 0.0 { 0.0 } else { part / whole }
}
