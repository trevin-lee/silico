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
    /// `ccx` complained of a deck Silico wrote: the first line that did.
    Refused { line: String },
    /// It ended without an answer, as it does where the matrix is singular.
    Unsolved { exit: i32, finished: bool },
    /// Its results file isn't one whole answer to the deck.
    Unread { cause: String },
    /// An element of the deck's mesh is folded, counted from 0. A mesh is checked for that
    /// before it's solved.
    Folded { element: usize },
    /// Rounding is worth too much of the load for any solver's answer to count.
    Swallowed {
        /// What it's worth, and the load on what's free to move, in newtons.
        rounding: f64,
        loaded: f64,
        /// The greatest movement, in millimetres, and where that is.
        moved: f64,
        moved_at: [f64; 3],
        /// Where rounding is worth the most.
        roughest_at: [f64; 3],
    },
    /// The movements don't balance the loads, or aren't held where the deck holds them.
    Unbalanced {
        misses: u64,
        /// The worst miss, as a multiple of what rounding is worth there.
        times: f64,
        /// Its node, counted from 0, its direction, and both sizes, in newtons, or in
        /// millimetres where the direction is held.
        node: usize,
        along: [f64; 3],
        missed: f64,
        worth: f64,
    },
}

impl Fault {
    /// The error it is of `study` (`y0000001 "Bracket under load"`), whose ID is `feature`,
    /// on the body that starts at `body`.
    pub fn error(&self, feature: &str, study: &str, body: &str) -> Error {
        let error = match self {
            Fault::Refused { line } => {
                Error::bug(format!("{study}: the solver refused the deck Silico wrote"))
                    .with_cause(line)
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
                loaded,
                moved,
                moved_at,
                roughest_at,
            } => Error::new(
                ErrorCode::InvalidResult,
                format!(
                    "{study}: the arithmetic can't carry this solve: its rounding {} the {} N loaded, and a result may carry {}",
                    // Nothing loaded, or a movement so large that its forces overflow.
                    match rounding / loaded {
                        part if part.is_finite() => format!("comes to {} of", figure(part)),
                        _ => "outweighs".to_string(),
                    },
                    format_significant(*loaded),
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
                times,
                node,
                along,
                missed,
                worth,
            } => {
                let count = match misses {
                    1 => "1 component misses".to_string(),
                    many => format!("{many} components miss"),
                };
                wrong(format!(
                    "{study}: the solver's answer doesn't balance the loads: {count} by more than rounding, the worst by {} times it",
                    figure(*times)
                ))
                .with_cause(format!(
                    "node {} misses by {} along {}, where rounding is worth {}, and {} times that is allowed",
                    node + 1,
                    figure(*missed),
                    place(along),
                    figure(*worth),
                    format_number(MOST_MISS)
                ))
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

fn place(at: &[f64; 3]) -> String {
    format!("({})", at.map(|c| format_significant(c + 0.0)).join(", "))
}
