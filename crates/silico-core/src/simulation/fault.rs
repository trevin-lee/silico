//! Why an answer of `ccx`'s doesn't count, as an error (docs/design/simulation.md, section
//! 10.4).

use silico_protocol::{format_number, format_significant};

use super::balance::{MOST_MISS, MOST_ROUNDING};
use super::known::{MOST_LEFT, Strayed};
use super::solves::MOST_CHANGE;
use super::{Thinnest, within};
use crate::{Error, ErrorCode, grouped};

/// What a client can do about a wrong answer: nothing in the study is at fault.
pub(super) const REPORT: &str = "this is a fault in Silico or its solver, not in the study: report it with the deck, which export writes";

/// And about one that correcting it doesn't settle. Nothing seen of it says which it is.
pub(super) const MEND: &str = "most often this comes of a part that's thin for its length, or held loosely: thicken it, shorten what overhangs, or hold it nearer the load. If no part of it is either, or that doesn't help, it may be a fault in Silico: report it with the deck, which export writes";

/// Which of a study's solves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Solve {
    /// The study's own, or a correction of its answer: which one, from 1.
    Study(u32),
    /// The one that asks for an answer that's known.
    Known,
    /// The one that asks for what that missed of it.
    Missed,
}

impl std::fmt::Display for Solve {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Solve::Study(1) => "the first solve",
            Solve::Study(2) => "the second solve",
            Solve::Study(_) => "the third solve",
            Solve::Known => "the known movement",
            Solve::Missed => "what it missed of the known movement",
        })
    }
}

/// Why a solve doesn't count.
#[derive(Debug, Clone, PartialEq)]
pub enum Fault {
    /// `ccx` complained of a deck Silico wrote: the first time it did.
    Refused { complaint: String },
    /// It ended without an answer, as it does where the matrix is singular.
    Unsolved { exit: i32, finished: bool },
    /// Its results file isn't one whole answer to the deck.
    Unread { cause: String },
    /// An element of the deck's mesh is folded, counted from 0. A mesh is checked for that
    /// before it's solved.
    Folded { element: usize },
    /// The movements don't balance the load the solve was given, to what a direct solve can
    /// leave of it, or aren't held where the deck holds them.
    Unbalanced {
        solve: Solve,
        /// How many directions miss, whatever each is a miss of.
        misses: u64,
        /// What the worst is a miss of, and how many times what rounding can leave there.
        of: Missed,
        times: f64,
        /// Its node, counted from 0; its direction; and by how much it missed, and what
        /// rounding can leave, in newtons or millimetres as `of` has it.
        node: usize,
        along: [f64; 3],
        by: f64,
        may: f64,
    },
    /// Asked to move the whole part as one piece, the solver missed some of that, and asked for
    /// what it missed, it missed too much of it again. `reads` is the most that any of its solves
    /// missed its own load by, as a multiple of what rounding is worth there: past 16, it may be
    /// a fault that was in every deck.
    // SEAM: SIM.9's result carries all three numbers of a study that's refused too.
    Strayed { strayed: Strayed, reads: f64 },
    /// The last correction a study takes changed its answer by `change`, a share of it, and
    /// that's too much.
    Unsettled { change: f64 },
    /// It changed the answer by next to nothing, and in this many directions that still
    /// misses the study's loads by more than an answer may.
    Uncorrected { misses: u64 },
}

/// What a miss is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missed {
    /// A force that the load doesn't meet, in newtons.
    Load,
    /// A node that moved along a direction it's held in, in millimetres.
    Hold,
}

impl Fault {
    /// Whether a solve missed its load by more than any rounding has it.
    pub(super) fn past_rounding(&self) -> bool {
        match self {
            Fault::Unbalanced { times, .. } => !within(MOST_MISS * times, MOST_ROUNDING),
            _ => false,
        }
    }

    /// The error it is of `study` (`y0000001 "Bracket under load"`), whose ID is `feature`. What
    /// to do about one that [`Strayed`](Self::Strayed) is the mesh's to say
    /// ([`Thinnest::advice`]).
    pub fn error(&self, feature: &str, study: &str) -> Error {
        let error = match self {
            Fault::Refused { complaint } => {
                Error::bug(format!("{study}: the solver refused the deck Silico wrote"))
                    .with_cause(complaint)
            }
            Fault::Folded { element } => Error::bug(format!(
                "{study}: element {} of the mesh is folded, and it was solved all the same",
                element + 1
            )),
            Fault::Unsolved { exit, finished } => {
                let finished = if *finished { "" } else { " never" };
                wrong(format!("{study}: the solver found no answer")).with_cause(format!(
                    "ccx exited with {exit}, and{finished} said it finished"
                ))
            }
            Fault::Unread { cause } => {
                wrong(format!("{study}: the solver's answer isn't whole")).with_cause(cause)
            }
            Fault::Unbalanced {
                solve,
                misses,
                of,
                times,
                node,
                along,
                by,
                may,
            } => {
                let count = match misses {
                    1 => "1 component misses".to_string(),
                    many => format!("{many} components miss"),
                };
                wrong(format!(
                    "{study}: the solver's answer to {solve} doesn't balance what it was given: {count} by more than a direct solve's rounding can leave, the worst by {} times that",
                    past(*times, 1.0)
                ))
                .with_cause({
                    let (node, along) = (node + 1, place(along));
                    let (by, may) = (figure(*by), figure(*may));
                    match of {
                        Missed::Load => format!("node {node} misses the load it was given by {by} N along {along}, and a direct solve's rounding can leave {may} N there"),
                        Missed::Hold => format!("node {node} is held along {along}, and moves by {by} mm, and a direct solve's rounding can leave {may} mm there"),
                    }
                })
            }
            Fault::Strayed { strayed: Strayed { again, .. }, .. } => Error::new(
                ErrorCode::InvalidResult,
                format!(
                    "{study}: the arithmetic can't carry this solve: asked to move the part as one piece, the solver missed some of the movement, and asked for exactly what it missed, it missed {}% of that again. Each correction leaves that share of what's wrong, and an answer is given only where it's {}% or less",
                    percent(*again, MOST_LEFT),
                    format_number(MOST_LEFT * 100.0)
                ),
            ),
            Fault::Unsettled { change } => Error::new(
                ErrorCode::InvalidResult,
                format!(
                    "{study}: the arithmetic can't carry this solve: after two corrections its answer is still changing by {}%, and Silico answers to {}%",
                    past(change * 100.0, MOST_CHANGE * 100.0),
                    format_number(MOST_CHANGE * 100.0)
                ),
            )
            .with_suggestion(MEND),
            Fault::Uncorrected { misses } => Error::new(
                ErrorCode::InvalidResult,
                format!(
                    "{study}: the arithmetic can't carry this solve: corrected twice, {} by more than Silico allows for rounding",
                    match misses {
                        1 => "1 component still misses".to_string(),
                        many => format!("{many} components still miss"),
                    }
                ),
            )
            .with_suggestion(MEND),
        };
        error.with_feature(feature)
    }
}

impl Thinnest {
    /// What a client can do about an answer that [`Strayed`](Fault::Strayed) on this mesh. The
    /// place is a fact of the mesh: nothing says that the joint at fault is there.
    pub fn advice(&self) -> String {
        // Never an exponent: it's a size the client drew.
        let thick = to_digits(self.thick, 2);
        let near = place(&self.middle);
        let here = match self.wall {
            Some(_) => format!(
                "The thinnest wall here is {thick} mm thick, near {near}: thicken it, or take it away"
            ),
            None => format!("The thinnest element here is {thick} mm high, near {near}"),
        };
        format!(
            "most often this comes of two pieces of the body joined by a wall or a neck far thinner than either. {here}. If the body has no such joint, it may be a fault in Silico: report it with the deck, which export writes"
        )
    }
}

fn wrong(message: String) -> Error {
    Error::new(ErrorCode::InvalidResult, message).with_suggestion(REPORT)
}

/// A figure that says how large something is, to two digits.
fn figure(value: f64) -> String {
    format_number(to_digits(value, 2))
}

/// `value` rounded to so many digits.
fn to_digits(value: f64, digits: usize) -> f64 {
    format!("{value:.*e}", digits - 1).parse().unwrap_or(value)
}

/// `value`, which is past `limit`, as [`figure`] has it, or to as many more digits as show
/// that it is.
fn past(value: f64, limit: f64) -> String {
    format_number(shown_past(value, limit, 2))
}

/// `share`, which is past `limit`, in percent, to three digits or as many more: `1,450`.
fn percent(share: f64, limit: f64) -> String {
    let shown = shown_past(share * 100.0, limit * 100.0, 3);
    // Past 1,000 it's whole at three digits.
    match (1e3..1e15).contains(&shown) {
        true => grouped(shown as u64),
        false => format_number(shown),
    }
}

/// `value`, which is past `limit`, to `digits`, or to as many more as show that it is.
fn shown_past(value: f64, limit: f64, digits: usize) -> f64 {
    let mut shown = (digits..18).map(|digits| to_digits(value, digits));
    shown.find(|shown| *shown > limit).unwrap_or(value)
}

fn place(at: &[f64; 3]) -> String {
    format!("({})", at.map(|c| format_significant(c + 0.0)).join(", "))
}
