//! Why an answer of `ccx`'s doesn't count, as an error (docs/design/simulation.md, section
//! 10.4).

use silico_protocol::{format_number, format_significant};

use super::balance::{MOST_MISS, MOST_ROUNDING};
use crate::{Error, ErrorCode};

/// What a client can do about a wrong answer: nothing in the study is at fault.
const REPORT: &str = "this is a fault in Silico or its solver, not in the study: report it with the deck, which export writes";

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
    /// Rounding may move too much of the answer for any solver's to count.
    Swallowed {
        /// How far it may move the work the loads do, and that work, as `Balance` has them.
        rounding: f64,
        work: f64,
        /// The greatest movement, in millimetres, and where that is.
        moved: f64,
        moved_at: [f64; 3],
        /// Where rounding is worth the most.
        roughest_at: [f64; 3],
    },
    /// The movements don't balance the loads, or aren't held where the deck holds them.
    Unbalanced {
        /// How many directions miss, whatever each is a miss of.
        misses: u64,
        /// What the worst is a miss of, and by how many times what's counted as rounding there.
        of: Missed,
        times: f64,
        /// Its node, counted from 0; its direction; and by how much it missed, and how much
        /// is counted as rounding, in newtons or millimetres as `of` has it.
        node: usize,
        along: [f64; 3],
        by: f64,
        worth: f64,
    },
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
    /// The error it is of `study` (`y0000001 "Bracket under load"`), whose ID is `feature`,
    /// on the body that starts at `body`.
    pub fn error(&self, feature: &str, study: &str, body: &str) -> Error {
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
            Fault::Swallowed {
                rounding,
                work,
                moved,
                moved_at,
                roughest_at,
            } => Error::new(
                ErrorCode::InvalidResult,
                format!(
                    "{study}: the arithmetic can't carry this solve: its rounding {} its answer, and a result may carry {}",
                    // Loads that do none, or a movement so large that its forces overflow.
                    match rounding / work.abs() {
                        part if part.is_finite() => {
                            format!("comes to {} of", past(part, MOST_ROUNDING))
                        }
                        _ => "outweighs".to_string(),
                    },
                    format_number(MOST_ROUNDING)
                ),
            )
            .with_cause(format!(
                "it moves by up to {} mm, at {}, and rounding is worth the most at {}",
                format_significant(*moved),
                place(moved_at),
                place(roughest_at)
            ))
            .with_suggestion(format!(
                "{body} is too thin for its length, or too loosely held, for a solid study in 16 digits: thicken it, shorten what overhangs, or hold it nearer the load"
            )),
            Fault::Unbalanced {
                misses,
                of,
                times,
                node,
                along,
                by,
                worth,
            } => {
                let count = match misses {
                    1 => "1 component misses".to_string(),
                    many => format!("{many} components miss"),
                };
                wrong(format!(
                    "{study}: the solver's answer doesn't balance the loads: {count} by more than Silico allows for rounding, the worst by {} times what's allowed",
                    past(times / MOST_MISS, 1.0)
                ))
                .with_cause({
                    let (node, along) = (node + 1, place(along));
                    let (by, worth) = (figure(*by), figure(*worth));
                    let (what, unit) = match of {
                        Missed::Load => (format!("node {node} misses its load by {by} N along {along}"), "N"),
                        Missed::Hold => (format!("node {node} is held along {along}, and moves by {by} mm"), "mm"),
                    };
                    // The two sizes are rounded, so they don't say by themselves that it's
                    // more than it may be.
                    format!(
                        "{what}: {} times the {worth} {unit} Silico counts as rounding there, and {} times is allowed",
                        past(*times, MOST_MISS),
                        format_number(MOST_MISS)
                    )
                })
            }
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
