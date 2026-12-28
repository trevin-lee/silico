//! Whether an edit that writes geometry leaves its sketch's solve worse than the solve
//! before it, and so is refused (SD7, refined: a conflict the sketch had already isn't the
//! edit's; sketch-edit decision 10), by one rule for split, trim, unjoin, merge, extend, and join:
//! worse in kind, as FreeCAD main's Coincident command ranks a solve
//! (`shouldRejectCoincidentSolve`, `cb2780e2fa`), or with more of its constraints' equations
//! repeating the others. FreeCAD compares the constraints its solver flags, its pick among those
//! that repeat, by the order they're in; the count follows no pick (#843; its limit, at the
//! solver's threshold for a rank: docs/ports/sketch-edit.md, decision 10). The sketch-edit commands
//! judge their edits by it
//! (`command::session::sketch_edits`), and so does the sketch-edit oracle, which compares
//! the edits with FreeCAD's.

use std::collections::BTreeSet;

use crate::document::ElementId;
use crate::sketch::{Answer, Diagnosis, SketchSolution, SketchSolver, Translation};
use crate::{Error, ErrorCode};

/// An edit that writes geometry, as its judgment says it: its name, as a refusal names it
/// ("after the split, ..."), and what to suggest where its solve fails, or none for the
/// solve's own advice.
#[derive(Clone, Copy)]
pub struct WritingEdit {
    name: &'static str,
    lever: Option<&'static str>,
}

pub const SPLIT: WritingEdit = WritingEdit {
    name: "split",
    lever: None,
};
pub const TRIM: WritingEdit = WritingEdit {
    name: "trim",
    lever: None,
};
pub const UNJOIN: WritingEdit = WritingEdit {
    name: "unjoin",
    lever: None,
};
pub const EXTEND: WritingEdit = WritingEdit {
    name: "extend",
    lever: None,
};
pub const JOIN: WritingEdit = WritingEdit {
    name: "join",
    lever: None,
};
/// A drag's end writes the sketch as its whole solve from the cursor left it
/// (docs/design/m5.0-app.md, `drag_end`): judged as every edit that writes geometry is, so a
/// release into a configuration the solve finds worse (a redundancy the sketch hadn't) is
/// refused, the document as it was. A solve that fails there already kept the begin state,
/// with no edit, so there's no lever to suggest.
pub const DRAG: WritingEdit = WritingEdit {
    name: "drag",
    lever: None,
};
/// A merge's solve starts from the kept point's place, by the request's order (Fable,
/// 2026-10-29): the lever is the request's.
pub const MERGE: WritingEdit = WritingEdit {
    name: "merge",
    lever: Some(
        "name first the point the constraints hold, or move the points together, then merge",
    ),
};

/// A sketch's solve, as an edit's judgment reads it: its outcome, the solution or the solve's
/// refusal of the sketch, and what the diagnosis PlaneGCS gave with it says, which every answer
/// the worker gave has, refused or not.
pub struct Judged {
    pub outcome: Result<SketchSolution, Error>,
    /// None for a sketch that couldn't be sent, or an answer the core couldn't read.
    pub diagnosis: Option<Diagnosis>,
    /// How many of its constraints' equations repeat what the others fix, by that diagnosis
    /// ([`Translation::repeats`]): none without one.
    pub repeats: Option<i64>,
    /// The sketch's constraints: those a refusal of an edit to it may name.
    constraints: BTreeSet<ElementId>,
}

impl Judged {
    /// `translation`'s `answer`, which `solver` gave, as the judgment reads it. Where its
    /// diagnosis flags a constraint, `solver` is asked for the geometry's alone too, to count
    /// by; what stops it is the error.
    pub fn read(
        translation: &Translation,
        answer: &Answer,
        solver: &mut dyn SketchSolver,
    ) -> Result<Judged, Error> {
        let diagnosis = answer.diagnosed().ok().map(|d| d.diagnosis().clone());
        let repeats = match &diagnosis {
            Some(diagnosis) => Some(translation.repeats(diagnosis, solver)?),
            None => None,
        };
        Ok(Judged {
            outcome: answer.outcome().cloned().map_err(Error::clone),
            diagnosis,
            repeats,
            constraints: translation.constraint_ids(),
        })
    }

    /// A sketch that couldn't be sent, as `why` says.
    pub(crate) fn unsent(why: Error) -> Judged {
        Judged {
            outcome: Err(why),
            diagnosis: None,
            repeats: None,
            constraints: BTreeSet::new(),
        }
    }

    /// The constraints its diagnosis flags redundant, wholly or in part: PlaneGCS's pick of
    /// those that repeat others.
    fn flagged(&self) -> BTreeSet<&ElementId> {
        let diagnosis = self.diagnosis.iter();
        diagnosis
            .flat_map(|d| d.redundant.iter().chain(&d.partially_redundant))
            .collect()
    }
}

/// How bad a solve is in kind, as FreeCAD main's coincident rollback ranks it
/// (`getCoincidentSolveStatusSeverity`, `CommandConstraints.cpp`, with
/// `getCoincidentSolveStatus`, which reads a negative DoF count first): solved, 0, whether or
/// not constraints repeat others, which are counted (FreeCAD ranks redundant ones 1);
/// constraints in conflict, 2, or over-constrained, 3, where the diagnosis leaves fewer than no
/// degrees of freedom; no solution, 4; anything else (a result the file can't hold, a sketch
/// that can't be sent), [`UNBUILDABLE`].
pub fn severity(judged: &Judged) -> u8 {
    match &judged.outcome {
        Ok(_) => 0,
        Err(error) => match error.code() {
            ErrorCode::OverConstrained if judged.diagnosis.as_ref().is_some_and(|d| d.dofs < 0) => {
                3
            }
            ErrorCode::OverConstrained => 2,
            ErrorCode::SolveFailed => 4,
            _ => UNBUILDABLE,
        },
    }
}

/// The rank of a solve whose result the file can't hold, or of a sketch that can't be sent
/// (FreeCAD's `InvalidGeometry`): an edit that leaves one is always refused.
pub const UNBUILDABLE: u8 = 5;

/// Why `edit`'s solve, `after`, is worse than the solve of the sketch before it, `before`, if
/// it is (none, unasked, where `after` ranks [`UNBUILDABLE`], which is always worse): it ranks
/// worse ([`severity`]), or more of its constraints' equations repeat the others
/// ([`Judged::repeats`]; a solve with no diagnosis has no count, so its kind alone decides). One
/// rule for every edit that writes geometry: a conflict or a repeat the sketch had already isn't
/// the edit's. None if the edit stands.
pub fn judge(before: Option<&Judged>, after: &Judged, edit: WritingEdit) -> Option<Error> {
    let rank = severity(after);
    let more = match (before.and_then(|b| b.repeats), after.repeats) {
        (Some(was), Some(now)) if now > was => Some((was, now)),
        _ => None,
    };
    if rank != UNBUILDABLE && rank <= before.map_or(0, severity) && more.is_none() {
        return None;
    }
    let name = edit.name;
    Some(match (&after.outcome, more) {
        (Ok(_), more) => {
            let (was, now) = more?;
            let repeat = if now == 1 { "repeats" } else { "repeat" };
            // Where nothing repeats yet, there's nothing for `check` to list.
            let (did, remove) = if was == 0 {
                (
                    "none".to_owned(),
                    format!(
                        "remove a constraint the {name} would make repeat another (those named, where any are)"
                    ),
                )
            } else {
                (
                    was.to_string(),
                    "remove a constraint that repeats another (those named, where any are; `check` lists the sketch's)".to_owned(),
                )
            };
            Error::new(
                ErrorCode::OverConstrained,
                format!(
                    "after the {name}, {now} of the constraints' equations {repeat} what the others fix, where {did} did before it"
                ),
            )
            .with_elements(named(before, after))
            .with_cause(REPEATS)
            .with_suggestion(format!("{remove}, then make the {name} again"))
        }
        (Err(error), _) if error.code() == ErrorCode::OverConstrained => {
            let message = format!("after the {name}, {}", error.message());
            error.clone().with_message(message).with_cause(WORSE)
        }
        (Err(error), _) => {
            let message = format!("after the {name}, {}", error.message());
            let error = error.clone().with_message(message);
            match edit.lever {
                Some(lever) if error.code() == ErrorCode::SolveFailed => {
                    error.with_suggestion(lever)
                }
                _ => error,
            }
        }
    })
}

/// The constraints a refusal for what repeats names: those `after` flags that `before` didn't,
/// or, where it flags none newly, all it flags; of them, those the sketch held before the edit,
/// which its sender can find.
fn named(before: Option<&Judged>, after: &Judged) -> Vec<String> {
    let flagged = after.flagged();
    let was = before.map(Judged::flagged).unwrap_or_default();
    let newly: BTreeSet<&ElementId> = flagged.difference(&was).copied().collect();
    let chosen = if newly.is_empty() { flagged } else { newly };
    let held = |id: &&ElementId| before.is_some_and(|b| b.constraints.contains(*id));
    chosen
        .into_iter()
        .filter(held)
        .map(ToString::to_string)
        .collect()
}

/// Why an edit that leaves more of the constraints' equations repeating is refused.
const REPEATS: &str = "an edit that writes geometry is refused where it leaves more of the constraints' equations repeating the others than before it, or its solve worse in kind (a conflict the sketch had already isn't the edit's); a point two tangencies or midpoints hold on one curve is counted once";

/// Why an edit whose solve is worse is refused.
const WORSE: &str = "an edit that writes geometry is refused where the sketch's solve after it is worse than before it (a conflict the sketch had already isn't the edit's), as FreeCAD's Coincident command rolls one back";
