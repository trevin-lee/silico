//! Why an answer of `ccx`'s doesn't count, as an error (docs/design/simulation.md, section
//! 10.4).

use silico_protocol::{format_number, format_significant};

use super::balance::{MOST_MISS, MOST_ROUNDING};
use super::solves::MOST_CHANGE;
use super::within;
use crate::{Error, ErrorCode};

/// What a client can do about a wrong answer: nothing in the study is at fault.
pub(super) const REPORT: &str = "this is a fault in Silico or its solver, not in the study: report it with the deck, which export writes";

/// And about one that correcting it doesn't settle. Nothing seen of it says which it is.
pub(super) const MEND: &str = "most often this comes of a part that's thin for its length, or held loosely: thicken it, shorten what overhangs, or hold it nearer the load. If no part of it is either, or that doesn't help, it may be a fault in Silico: report it with the deck, which export writes";

/// And about a solve that misses its load by what rounding has been seen to leave, on a part that a
/// thin joint holds. Nothing seen of it says whether that's what did it.
pub(super) const THIN: &str = "rounding can leave this on a part with something very thin in it: thicken that, or take it away. If nothing in it is thin, it may be a fault in Silico: report it with the deck, which export writes";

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
        /// Which of the study's solves, from 1.
        solve: u32,
        /// How many directions miss, whatever each is a miss of.
        misses: u64,
        /// What the worst is a miss of, and how many times what a direct solve can leave there: 1
        /// is a reading of 16, the most that passes. No solve of the study has read more.
        of: Missed,
        times: f64,
        /// Its node, counted from 0; its direction; and by how much it missed, and what
        /// rounding can leave, in newtons or millimetres as `of` has it.
        node: usize,
        along: [f64; 3],
        by: f64,
        may: f64,
    },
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
    /// The error it is of `study` (`y0000001 "Bracket under load"`), whose ID is `feature`.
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
                let solve = match solve {
                    1 => "first",
                    2 => "second",
                    _ => "third",
                };
                let count = match misses {
                    1 => "1 component misses".to_string(),
                    many => format!("{many} components miss"),
                };
                // Rounding has left up to a limit of its own, and past that it's a fault.
                let (limit, leaves, suggestion) = if within(MOST_MISS * times, MOST_ROUNDING) {
                    ("Silico allows for rounding", "Silico allows", THIN)
                } else {
                    let leaves = "a direct solve's rounding can leave";
                    (leaves, leaves, REPORT)
                };
                let (node, along) = (node + 1, place(along));
                let (by, may) = (figure(*by), figure(*may));
                Error::new(
                    ErrorCode::InvalidResult,
                    format!(
                        "{study}: the solver's answer to the {solve} solve doesn't balance what it was given: {count} by more than {limit}, the worst by {} times that",
                        past(*times, 1.0)
                    ),
                )
                .with_cause(match of {
                    Missed::Load => format!("node {node} misses the load it was given by {by} N along {along}, and {leaves} {may} N there"),
                    Missed::Hold => format!("node {node} is held along {along}, and moves by {by} mm, and {leaves} {may} mm there"),
                })
                .with_suggestion(suggestion)
            }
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

fn wrong(message: String) -> Error {
    Error::new(ErrorCode::InvalidResult, message).with_suggestion(REPORT)
}

/// A figure that says how large something is, to two digits.
fn figure(value: f64) -> String {
    format_number(format!("{value:.1e}").parse().unwrap_or(value))
}

/// `value`, which is past `limit`, as [`figure`] has it, or to as many more digits as show
/// that it is.
fn past(value: f64, limit: f64) -> String {
    let to = |digits: usize| format!("{value:.digits$e}").parse().unwrap_or(value);
    let shown = (1..17).map(to).find(|shown| *shown > limit);
    format_number(shown.unwrap_or(value))
}

fn place(at: &[f64; 3]) -> String {
    format!("({})", at.map(|c| format_significant(c + 0.0)).join(", "))
}
