//! A sweep's case that still differs after its reruns ([`super::rerun`]), against more of
//! FreeCAD's answers to it (#540). A sketch its constraints leave free has many answers, and
//! where a drag passes through a line of no length, or stops short of its target, which of them
//! a solver gives turns on its unknowns' order, which FreeCAD 1.1.3 takes from their memory
//! addresses (docs/ports/sketcher.md, "Determinism"), and on its arithmetic's last bits. The two
//! sides differ in both by no fault of either: a different compiler's build of PlaneGCS, and a
//! merged end that is one point in Silico's equations and two held together in FreeCAD's. Runs
//! alone in a FreeCAD of their own mostly repeat one heap, so they show little of it. So FreeCAD
//! is asked the case [`NUDGES`] times more, each time with its heap shuffled and each number it's
//! drawn from moved by a unit in its last place or left (`oracle.py`, `nudged`). A difference is
//! a harness limit, left uncompared, only where FreeCAD's own answers say it is ([`settled`]):
//!
//! - some run that did what Silico did, made the edit or refused it, gives Silico's answer
//!   whole, compared in full (1 run in [`FEWEST`], where what it shows is only that a drag
//!   failed); or,
//! - for a line's extend, whose drag stops where its steps grow small, anywhere along what the
//!   constraints leave free, Silico's places are no farther from the nearest run's than 1 in
//!   [`REACH`] of the other runs' are, nor off one every run gives alike, FreeCAD takes
//!   Silico's answer as a solution, drawn there and solved ([`super::answer_taken`]), and
//!   everything but the places agrees with that run, compared in full, 1 run in [`FEWEST`] at
//!   least solving; or,
//! - the same, but for the scatter, for a line's extend named in [`STOPS_SHORT`].
//!
//! And nothing says so of an extend Silico makes whose end half the runs or more hold where it
//! is ([`super::held_but_made`]): constraints that hold an end hold it in every heap.
//!
//! A case FreeCAD answers alike however it's nudged is compared as it was. The note has what
//! the sweeps' cases gave, and which of them the heap settled alone
//! (docs/ports/sketch-edit.md#se-an-answer-freecads-runs-give).

use std::collections::BTreeMap;

use silico_core::document::ElementId;
use silico_core::sketch::Measured;

use super::rerun::did_as_silico;
use super::{
    DRAG_SHORT, FcGeometry, FreecadEdit, FreecadEdited, FreecadGeometry, NOTE, Pinned, Plan,
    Prepared, Sent, Shape, SilicoEdited, SilicoSide, Theirs, answer_taken, element_id, freecad,
    geometry_where, held_but_made, rule, sketch, verdict, written_end,
};

/// How many nudged answers FreeCAD gives a case. An answer it gives 1 run in 20 is missed by
/// all of them 1 time in 21 (0.95^60).
pub const NUDGES: u32 = 60;

/// Silico's places are among FreeCAD's where they're no farther from the nearest run's than 1
/// in this many of the other runs' are. Of the extend sweeps' 47 cases (seeds 1 to 340) no
/// nudged run gave Silico's answer whole, 46 were within 0.76 of that, and one, whose drag
/// FreeCAD stops short every run, 58 times past it.
pub const REACH: usize = 4;

/// One run in this many, at least, must solve for their scatter to be FreeCAD's answers, and
/// must fail its drag as Silico's does for that to be FreeCAD's refusal, which is one bit, where
/// an edit made is every place (Fable, 2026-12-24). FreeCAD's drag raises "Not able to extend
/// geometry" in up to 43 of 60 runs of a case it solves in the rest (`extend_402_384`). Never
/// raised to fit a case: one with fewer is reported.
const FEWEST: usize = 5;

/// How many times the median run's own such distance the nearest run's may be and still be
/// taken: a run that strays, alone among the rest, is far from all of them, and is no measure
/// where Silico's answer strays beside it. A guard, not a measure: over seeds 1 to 340 Silico's
/// places were at most 2.35 times the median from the nearest run's, and a stray's own distance
/// is some 1e7 times it. A case past it is looked at and excused by name, never by raising this.
const STRAYS: f64 = 4.0;

/// A place FreeCAD's runs put within this of each other, in mm, is one they all give, which
/// Silico's must be within this of too, whatever the others scatter by; and the least distance
/// [`STRAYS`] holds the nearest run's to.
const ONE_PLACE: f64 = 1e-6;

/// How many times the gap Silico's write leaves in an arc ([`split_arcs`]) its solve's places
/// may be from a run's: the two solves start that far apart, and one that ends farther took
/// another branch, as FreeCAD's does in about 1 run in 20 of `extend_388_140` whatever its drag
/// did. A guard as [`STRAYS`] is, the most seen 1.07.
const GAPS: f64 = 2.0;

/// Extends whose line FreeCAD's drag stops short of its target in every nudged run, where
/// Silico's reaches it (decision (3)'s own target): `extend_9_170`'s 0.133 mm short in all 60, so
/// FreeCAD's solve starts from another drag's frame, and what the constraints leave free ends
/// 5.7 mm away. Only a case by name: a drag that stops short of what the constraints allow is a
/// fault to look into wherever else it shows, Silico's most of all.
const STOPS_SHORT: &[&str] = &["extend_9_170"];

/// FreeCAD's [`NUDGES`] nudged answers to `p`, in one FreeCAD, an extend's each with its solve of
/// Silico's answer besides; none for a case whose plan refuses.
pub fn freecad_nudged(p: &Prepared) -> Result<Vec<Theirs>, String> {
    let Plan::Run { job, .. } = &p.plan else {
        return Ok(Vec::new());
    };
    let mut job = job.clone();
    if let FreecadEdit::Extend { answer, .. } = &mut job.edit {
        *answer = extended_answer(p);
    }
    let jobs: Vec<Sent> = (0..NUDGES)
        .map(|n| Sent {
            sketch_edit: &job,
            nudge: Some(n),
        })
        .collect();
    freecad::run_as(&jobs, Theirs::Lost)
}

/// An extend's FreeCAD geometry where Silico's solve left it; none where Silico's didn't solve,
/// or FreeCAD can't draw it.
fn extended_answer(p: &Prepared) -> Option<Vec<FreecadGeometry>> {
    let SilicoSide::Edited(s) = &p.silico else {
        return None;
    };
    let solution = s.ours.outcome.as_ref().ok()?;
    geometry_where(
        &p.model,
        &Shape::of(&p.sketch),
        |id| solution.point(&element_id(id).ok()?),
        |id| solution.radius(&element_id(id).ok()?),
    )
}

/// Why `p`'s differences from FreeCAD are a harness limit by FreeCAD's nudged `runs` of it, as
/// the module's documentation has it; none where they aren't.
pub fn settled(p: &Prepared, runs: &[Theirs]) -> Option<String> {
    let held = runs
        .iter()
        .filter(|t| match (&p.silico, t) {
            (SilicoSide::Edited(s), Theirs::Edited(fc)) => held_but_made(p, s, fc).is_some(),
            _ => false,
        })
        .count();
    if 2 * held >= runs.len() {
        return None;
    }
    let whole = runs
        .iter()
        .filter(|t| did_as_silico(p, t) && verdict(p, Some(t)).how.is_empty())
        .count();
    let failed_drags = rule(p).and_then(|r| r.pinned()) == Some(Pinned::EditsOrDragFails);
    if whole > 0 && (!failed_drags || FEWEST * whole >= runs.len()) {
        return Some(format!(
            "harness limit: FreeCAD 1.1.3's answer here turns on its heap and on its arithmetic's last bits ({NOTE}#se-an-answer-freecads-runs-give): {whole} of its {} nudged runs give Silico's answer, compared in full",
            runs.len()
        ));
    }
    let SilicoSide::Edited(s) = &p.silico else {
        return None;
    };
    // A line's extend alone: an arc's is a write, not a drag.
    let (end, target) = written_end(&p.edit, &Shape::of(&p.sketch))?;
    let answer = extended_answer(p)?;
    // FreeCAD's solve takes Silico's answer, and everything but its places is `run`'s.
    let all_but_places = |run: &FreecadEdited| {
        answer_taken(s, run, &answer)
            && placed_as_silicos(s, run).is_some_and(|placed| {
                let placed = Theirs::Edited(Box::new(placed));
                verdict(p, Some(&placed)).how.is_empty()
            })
    };
    let solved: Vec<&FreecadEdited> = runs
        .iter()
        .filter_map(|t| match t {
            Theirs::Edited(fc) if fc.after.code == 0 => Some(&**fc),
            _ => None,
        })
        .collect();
    let short = |fc: &&FreecadEdited| {
        fc.dragged_end
            .is_some_and(|[x, y]| libm::hypot(x - target[0], y - target[1]) > DRAG_SHORT)
    };
    if STOPS_SHORT.contains(&p.name.as_str())
        && solved.len() == runs.len()
        && solved.iter().all(short)
        && let Ok(solution) = &s.ours.outcome
        && let Some(at) = solution.point(&element_id(&end).ok()?)
        && near(at, target)
        && solved.iter().all(|run| all_but_places(run))
    {
        return Some(format!(
            "harness limit: FreeCAD 1.1.3's drag stops short of the extend's target in each of its {} nudged runs, where Silico's reaches it ({NOTE}#se-an-answer-freecads-runs-give), so their solves start apart; FreeCAD takes Silico's answer as a solution, and all but its places are compared in full with every run",
            runs.len()
        ));
    }
    // Where FreeCAD fails most runs, each that solves must take Silico's answer.
    if FEWEST * solved.len() < runs.len()
        || (2 * solved.len() < runs.len()
            && !solved.iter().all(|run| answer_taken(s, run, &answer)))
    {
        return None;
    }
    let spread = Spread::of(s, &end, &solved)?;
    let Taken {
        run,
        off,
        reach,
        median,
        on_branch,
        nearer,
    } = spread.taken()?;
    if !all_but_places(solved.get(run)?) {
        return None;
    }
    let start = if spread.split.is_empty() {
        String::new()
    } else {
        format!(
            " (after the solve, only the points no solve moved are compared: Silico's solve starts from {}, whose two ends are at two distances from its centre, one written at the target, which FreeCAD's arc, of one radius, can't be; the rest are within {GAPS} times the {:e} mm between those distances, as {on_branch} of the runs' are, {nearer} whose drags ended nearer passed over for solves that end farther)",
            spread.split.join(", "),
            spread.gap
        )
    };
    Some(format!(
        "harness limit: FreeCAD 1.1.3's places here turn on its heap and on its arithmetic's last bits ({NOTE}#se-an-answer-freecads-runs-give): Silico's are within {off:e} mm of one of the {} of its {} nudged runs that solve, as near as the nearest 1 in {REACH} of the others' are ({reach:e} mm, and {median:e} mm for the median run){start}; FreeCAD takes Silico's answer as a solution, and all but its places are compared in full with that run",
        solved.len(),
        runs.len()
    ))
}

/// Where Silico and each of FreeCAD's runs put an extended sketch: every coordinate, circle's
/// radius, and reference's value the comparison takes by place, before the solve and after it.
struct Spread {
    /// Those held to the runs' scatter.
    compared: Places,
    /// Where an arc is split, every one after the solve, held to [`GAPS`] times `gap`; none
    /// otherwise.
    moved: Places,
    /// The arcs ending at the written point whose two ends Silico's write leaves at two
    /// distances from their centres ([`split_arcs`]), so that FreeCAD's solve can't start where
    /// Silico's does, and what either moves isn't held to the scatter.
    split: Vec<String>,
    /// The most those arcs' two distances are apart.
    gap: f64,
}

/// The run Silico's answer is taken as near ([`Spread::taken`]).
#[derive(Debug, PartialEq)]
struct Taken {
    run: usize,
    /// How far Silico's drag is from its.
    off: f64,
    /// How far it is from its own quarter's farthest, and the median run from its.
    reach: f64,
    median: f64,
    /// How many runs ended on Silico's branch, this one among them, and how many that didn't
    /// have a drag nearer Silico's.
    on_branch: usize,
    nearer: usize,
}

/// Silico's numbers and each run's, in one order.
struct Places {
    ours: Vec<f64>,
    runs: Vec<Vec<f64>>,
}

impl Spread {
    /// The extend's, whose line's end `end` was written; none where a side lacks a place the
    /// other has.
    fn of(s: &SilicoEdited, end: &str, runs: &[&FreecadEdited]) -> Option<Spread> {
        let solution = s.ours.outcome.as_ref().ok()?;
        let before = Shape::of(&s.edited.sketch);
        let split = split_arcs(&before, end);
        let mut compared = Places::of(runs.len());
        let mut moved = Places::of(runs.len());
        // Such an arc's radius as the drag left it, before the write: Silico's at its other
        // end, FreeCAD's at the end it was about to write.
        for (arc, [radius, _]) in &split {
            let g = i32::try_from(s.model.elements.iter().position(|e| e == arc)?).ok()?;
            let theirs: Vec<f64> = runs
                .iter()
                .map(|fc| Some(distance(fc.dragged_end?, place(&fc.edited, g, 3)?)))
                .collect::<Option<_>>()?;
            compared.push([*radius], theirs.into_iter().map(|r| [r]));
        }
        for (id, places) in &s.model.places {
            let was = *before.points.get(id)?;
            let at = solution.points.get(&ElementId::new(id)?)?;
            let at = [at[0].mm(), at[1].mm()];
            for &(g, pos) in places {
                let theirs: Vec<([f64; 2], [f64; 2])> = runs
                    .iter()
                    .map(|fc| Some((place(&fc.edited, g, pos)?, place(&fc.geometry, g, pos)?)))
                    .collect::<Option<_>>()?;
                // An arc's end as FreeCAD's arc has it: at the radius of its start.
                let element = s.model.elements.get(usize::try_from(g).ok()?)?;
                let ended = if split.contains_key(element) && pos == 2 {
                    Some(on_radius(&before, element)?)
                } else {
                    None
                };
                compared.push(
                    ended.unwrap_or(was),
                    theirs.iter().map(|(edited, _)| *edited),
                );
                let solved = theirs.iter().map(|(_, solved)| *solved);
                let still =
                    ended.is_none() && near(was, at) && theirs.iter().all(|(a, b)| near(*a, *b));
                if still || split.is_empty() {
                    compared.push(at, solved.clone());
                }
                if !split.is_empty() {
                    moved.push(at, solved);
                }
            }
        }
        for circle in s.model.circles.keys() {
            let g = s.model.elements.iter().position(|e| e == circle)?;
            let was = *before.radii.get(circle)?;
            let edited: Vec<f64> = runs
                .iter()
                .map(|fc| fc.edited.get(g).and_then(|g| g.radius))
                .collect::<Option<_>>()?;
            compared.push([was], edited.into_iter().map(|r| [r]));
        }
        // After the solve, a radius or a reference's value is a place either may move.
        let after = if split.is_empty() {
            &mut compared
        } else {
            &mut moved
        };
        // A reference both sides have; one only a side has, `verdict` says.
        for (id, measured) in &solution.references {
            let name = format!("s_{}", id.as_str());
            let theirs: Option<Vec<f64>> = runs
                .iter()
                .map(|fc| Some(fc.constraints.iter().find(|c| c.name == name)?.value))
                .collect();
            if let Some(theirs) = theirs {
                after.push([value(*measured)], theirs.into_iter().map(|v| [v]));
            }
        }
        for circle in s.model.circles.keys() {
            let g = s.model.elements.iter().position(|e| e == circle)?;
            let at = solution.radii.get(&ElementId::new(circle)?)?;
            let solved: Vec<f64> = runs
                .iter()
                .map(|fc| fc.geometry.get(g).and_then(|g| g.radius))
                .collect::<Option<_>>()?;
            after.push([at.mm()], solved.into_iter().map(|r| [r]));
        }
        Some(Spread {
            compared,
            moved,
            gap: split
                .values()
                .map(|[a, b]| (a - b).abs())
                .fold(0.0, f64::max),
            split: split.into_keys().collect(),
        })
    }

    /// The run whose drag is nearest Silico's, of those whose solve ended on its branch: every
    /// place it moved within [`GAPS`] times the gap of Silico's (every run's, where no arc is
    /// split). None where that drag is farther from Silico's than the runs' own scatter, or
    /// Silico's isn't at a place every run gives, both asked of all the runs.
    fn taken(&self) -> Option<Taken> {
        let every = 0..self.compared.runs.len();
        let drags: Vec<f64> = every
            .clone()
            .map(|run| self.compared.off(run))
            .collect::<Option<_>>()?;
        let (on, strayed): (Vec<usize>, Vec<usize>) = every.partition(|&run| {
            let off = self.moved.off(run);
            off.is_some_and(|off| off <= GAPS * self.gap)
        });
        let run = on
            .iter()
            .copied()
            .min_by(|&a, &b| drags[a].total_cmp(&drags[b]))?;
        let off = drags[run];
        let reaches = self.compared.reaches()?;
        let reach = *reaches.get(run)?;
        let median = median(reaches)?;
        let near = off <= reach.min((STRAYS * median).max(ONE_PLACE));
        (near && self.compared.gives_what_every_run_does()).then(|| Taken {
            run,
            off,
            reach,
            median,
            on_branch: on.len(),
            nearer: strayed.iter().filter(|&&run| drags[run] < off).count(),
        })
    }
}

impl Places {
    fn of(runs: usize) -> Places {
        Places {
            ours: Vec::new(),
            runs: vec![Vec::new(); runs],
        }
    }

    fn push<const N: usize>(&mut self, ours: [f64; N], theirs: impl Iterator<Item = [f64; N]>) {
        self.ours.extend(ours);
        for (run, theirs) in self.runs.iter_mut().zip(theirs) {
            run.extend(theirs);
        }
    }

    /// How far Silico's places are from run `run`'s, the farthest of them.
    fn off(&self, run: usize) -> Option<f64> {
        Some(apart(&self.ours, self.runs.get(run)?))
    }

    /// How far each run's places are from the farthest of the 1 in [`REACH`] runs nearest it;
    /// none for fewer runs than that.
    fn reaches(&self) -> Option<Vec<f64>> {
        let quarter = (self.runs.len() / REACH).checked_sub(1)?;
        self.runs
            .iter()
            .enumerate()
            .map(|(i, run)| {
                let mut others: Vec<f64> = self
                    .runs
                    .iter()
                    .enumerate()
                    .filter(|(j, _)| *j != i)
                    .map(|(_, other)| apart(run, other))
                    .collect();
                others.sort_by(f64::total_cmp);
                others.get(quarter).copied()
            })
            .collect()
    }

    /// Whether each number every run gives alike, to [`ONE_PLACE`], is Silico's too: one
    /// FreeCAD never moves is no part of what its answers scatter over.
    fn gives_what_every_run_does(&self) -> bool {
        self.ours.iter().enumerate().all(|(i, ours)| {
            let theirs = || self.runs.iter().filter_map(|run| run.get(i));
            let (least, most) = theirs().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, m), v| {
                (l.min(*v), m.max(*v))
            });
            most - least > ONE_PLACE || theirs().all(|v| (v - ours).abs() <= ONE_PLACE)
        })
    }
}

/// The middle of `values`, the greater of the two middle ones where they're even.
fn median(mut values: Vec<f64>) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    values.get(values.len() / 2).copied()
}

/// The most two sides' numbers differ by.
fn apart(a: &[f64], b: &[f64]) -> f64 {
    a.iter()
        .zip(b)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f64::max)
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    apart(&a, &b) <= sketch::TOLERANCE
}

fn place(geometry: &[FcGeometry], g: i32, pos: i32) -> Option<[f64; 2]> {
    geometry
        .get(usize::try_from(g).ok()?)?
        .points
        .get(&pos.to_string())
        .copied()
}

fn distance(a: [f64; 2], b: [f64; 2]) -> f64 {
    libm::hypot(a[0] - b[0], a[1] - b[1])
}

/// A reference's value as FreeCAD gives it: an angle in radians.
fn value(measured: Measured) -> f64 {
    match measured {
        Measured::Length(v) => v,
        Measured::FromLine { distance, .. } => distance,
        Measured::Angle(degrees) => degrees.to_radians(),
    }
}

/// The arcs of `sketch`'s that end at point `end` and have their two ends at distances from
/// their centres more than [`DRAG_SHORT`] apart, each with its other end's and `end`'s.
pub(super) fn split_arcs(sketch: &Shape, end: &str) -> BTreeMap<String, [f64; 2]> {
    let mut split = BTreeMap::new();
    for (id, m) in &sketch.members {
        let radius = |pos: i32| {
            let at = |pos: i32| m.at.get(&pos).and_then(|p| sketch.points.get(p)).copied();
            Some(distance(at(pos)?, at(3)?))
        };
        let is_end = |pos: i32| m.at.get(&pos).is_some_and(|p| p == end);
        let other = match (m.kind, is_end(1), is_end(2)) {
            ("arc", true, false) => 2,
            ("arc", false, true) => 1,
            _ => continue,
        };
        if let (Some(a), Some(b)) = (radius(other), radius(3 - other))
            && (a - b).abs() > DRAG_SHORT
        {
            split.insert(id.clone(), [a, b]);
        }
    }
    split
}

/// Where FreeCAD's arc has its end for `sketch`'s points of `arc`: from its centre toward that
/// point, at its start's distance.
fn on_radius(sketch: &Shape, arc: &str) -> Option<[f64; 2]> {
    let member = sketch.members.get(arc)?;
    let at = |pos: i32| sketch.points.get(member.at.get(&pos)?).copied();
    let (start, end, centre) = (at(1)?, at(2)?, at(3)?);
    let share = distance(start, centre) / distance(end, centre);
    Some([
        centre[0] + (end[0] - centre[0]) * share,
        centre[1] + (end[1] - centre[1]) * share,
    ])
}

/// FreeCAD's `run` with each place, radius, and reference's value Silico's: what's left to
/// differ is everything else.
fn placed_as_silicos(s: &SilicoEdited, run: &FreecadEdited) -> Option<FreecadEdited> {
    let solution = s.ours.outcome.as_ref().ok()?;
    let before = Shape::of(&s.edited.sketch);
    let mut out = run.clone();
    for (id, places) in &s.model.places {
        let was = *before.points.get(id)?;
        let at = solution.points.get(&ElementId::new(id)?)?;
        for &(g, pos) in places {
            let g = usize::try_from(g).ok()?;
            let pos = pos.to_string();
            *out.edited.get_mut(g)?.points.get_mut(&pos)? = was;
            *out.geometry.get_mut(g)?.points.get_mut(&pos)? = [at[0].mm(), at[1].mm()];
        }
    }
    for (g, element) in s.model.elements.iter().enumerate() {
        if let Some(r) = before.radii.get(element) {
            out.edited.get_mut(g)?.radius = Some(*r);
        }
        if let Some(r) = solution.radii.get(&ElementId::new(element)?) {
            out.geometry.get_mut(g)?.radius = Some(r.mm());
        }
    }
    for c in &mut out.constraints {
        let id = c.name.strip_prefix("s_").and_then(ElementId::new);
        if let Some(measured) = id.and_then(|id| solution.references.get(&id)) {
            c.value = value(*measured);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::super::tests::{freecad_drawn, sketch_of, solved_by_hand};
    use super::{Places, Spread, Taken};

    /// Eight runs, each with its drag `drags` mm from Silico's at one place and `corner` at
    /// another, and its solve `solves` mm off; an arc split by 1 mm, or none.
    fn spread(drags: [f64; 8], corner: [f64; 8], solves: Option<[f64; 8]>) -> Spread {
        let ours = |numbers: usize| vec![0.0; numbers];
        let compared = drags.iter().zip(corner).map(|(drag, at)| vec![*drag, at]);
        let compared = Places {
            ours: ours(2),
            runs: compared.collect(),
        };
        let (moved, gap) = match solves {
            Some(solves) => (solves.map(|by| vec![by]).to_vec(), 1.0),
            None => (vec![Vec::new(); 8], 0.0),
        };
        Spread {
            compared,
            moved: Places {
                ours: ours(usize::from(solves.is_some())),
                runs: moved,
            },
            split: Vec::new(),
            gap,
        }
    }

    const ALIKE: [f64; 8] = [0.0; 8];
    const DRAGS: [f64; 8] = [1.0, 2.0, 5.0, 60.0, 61.0, 62.0, 63.0, 64.0];

    /// Which run is taken, its distance, its reach, how many ended on Silico's branch, and how
    /// many nearer ones didn't.
    fn taken(spread: &Spread) -> Option<(usize, f64, f64, usize, usize)> {
        let t: Taken = spread.taken()?;
        assert_eq!(t.median, 2.0);
        Some((t.run, t.off, t.reach, t.on_branch, t.nearer))
    }

    #[test]
    fn the_run_taken_is_the_nearest_by_its_drag_whose_solve_ended_on_silicos_branch() {
        // Each run's reach, to the second nearest of the others: 4, 3, 4, 2, 1, 1, 1 and 2.
        let solves = |first: f64| {
            let mut solves = [2.0; 8];
            solves[0] = first;
            spread(DRAGS, ALIKE, Some(solves))
        };
        assert_eq!(taken(&solves(2.0)), Some((0, 1.0, 4.0, 8, 0)));
        // Past twice the gap, it took another branch: the next is taken, held to its own reach.
        assert_eq!(taken(&solves(2.001)), Some((1, 2.0, 3.0, 7, 1)));
        // No run on it, nothing's taken; and one alone will do.
        assert_eq!(taken(&spread(DRAGS, ALIKE, Some([2.001; 8]))), None);
        let mut one = [1000.0; 8];
        one[1] = 2.0;
        assert_eq!(
            taken(&spread(DRAGS, ALIKE, Some(one))),
            Some((1, 2.0, 3.0, 1, 1))
        );
        // No arc split: the nearest, whatever its solve.
        assert_eq!(
            taken(&spread(DRAGS, ALIKE, None)),
            Some((0, 1.0, 4.0, 8, 0))
        );
    }

    #[test]
    fn the_run_taken_is_no_farther_than_the_runs_scatter_and_every_runs_place_is_silicos() {
        let strayed = [1000.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0];
        // The first strayed, the second 2.5 mm off, its reach the 1.5 mm back to the first.
        let mut drags = DRAGS;
        (drags[1], drags[2]) = (2.5, 3.0);
        assert!(spread(drags, ALIKE, None).taken().is_some());
        assert_eq!(spread(drags, ALIKE, Some(strayed)).taken(), None);
        // Within its reach, 45 mm, but past four times the median's, 2 mm.
        let drags = [1.0, 10.0, 55.0, 60.0, 61.0, 62.0, 63.0, 64.0];
        assert_eq!(spread(drags, ALIKE, Some(strayed)).taken(), None);
        // A corner 0.5 mm off in every run is one place, not Silico's; in all but the first,
        // which strayed, it's part of the scatter.
        let mut corner = [0.5; 8];
        assert_eq!(spread(DRAGS, corner, Some(strayed)).taken(), None);
        corner[0] = 0.0;
        assert_eq!(
            taken(&spread(DRAGS, corner, Some(strayed))),
            Some((1, 2.0, 3.0, 7, 1))
        );
    }

    #[test]
    fn a_strayed_run_as_near_as_the_one_taken_isnt_nearer() {
        // The second and third are 2 mm either side of Silico's. The second is taken; the first
        // and third strayed, and only the first is nearer. The reaches: 3, 4, 4, 2, 1, 1, 1 and 2.
        let drags = [1.0, 2.0, -2.0, 60.0, 61.0, 62.0, 63.0, 64.0];
        let solves = [3.0, 2.0, 3.0, 2.0, 2.0, 2.0, 2.0, 2.0];
        assert_eq!(
            taken(&spread(drags, ALIKE, Some(solves))),
            Some((1, 2.0, 4.0, 6, 1))
        );
    }

    #[test]
    fn runs_a_places_width_apart_give_one_place() {
        // From 0, so that the runs are 1e-6 mm apart exactly.
        let gives = |ours: f64, other: f64| {
            let places = Places {
                ours: vec![ours],
                runs: vec![vec![0.0], vec![other]],
            };
            places.gives_what_every_run_does()
        };
        assert!(gives(0.0, 1e-6));
        assert!(!gives(5.0, 1e-6));
        // Farther apart, they're no one place that Silico's must be at.
        assert!(gives(5.0, 1.1e-6));
    }

    #[test]
    fn beside_a_split_arc_only_the_places_no_solve_moves_are_held_to_the_scatter_after_it() {
        // The arc a0000004 about p0000003 (0, 0) from p0000001 (3, 0), its end p0000002 written
        // at (0, 4), 1 mm off its radius, where FreeCAD's arc ends at (0, 3). Silico's solve
        // alone moves p0000005, to (7.5, 0), FreeCAD's alone p0000006, and neither p0000007.
        let s = solved_by_hand(
            sketch_of(
                &[
                    ("p0000001", 3.0, 0.0),
                    ("p0000002", 0.0, 4.0),
                    ("p0000003", 0.0, 0.0),
                    ("p0000005", 7.0, 0.0),
                    ("p0000006", 8.0, 0.0),
                    ("p0000007", 9.0, 0.0),
                ],
                &[],
                &[],
                &[("a0000004", "p0000003", "p0000001", "p0000002")],
                &[],
            ),
            &[("p0000005", [7.5, 0.0])],
        );
        let mut run = freecad_drawn(&s.model);
        run.dragged_end = Some([0.0, 3.0]);
        let moved = usize::try_from(s.model.points["p0000006"].0).unwrap();
        run.geometry[moved]
            .points
            .insert("1".to_owned(), [8.5, 0.0]);
        let spread = Spread::of(&s, "p0000002", &[&run]).unwrap();
        // The radius the drag left the arc, then each point in order: where the edit put it (the
        // arc's end where FreeCAD's arc has it), and again after the solve where it's still.
        assert_eq!(
            spread.compared.ours,
            [
                3.0, // the arc's radius
                3.0, 0.0, 3.0, 0.0, // p0000001, still
                0.0, 3.0, // p0000002, the arc's end
                0.0, 0.0, 0.0, 0.0, // p0000003, still
                7.0, 0.0, // p0000005, which Silico's solve moves
                8.0, 0.0, // p0000006, which FreeCAD's moves
                9.0, 0.0, 9.0, 0.0, // p0000007, still
            ]
        );
        assert_eq!(
            spread.moved.ours,
            [3.0, 0.0, 0.0, 4.0, 0.0, 0.0, 7.5, 0.0, 8.0, 0.0, 9.0, 0.0]
        );
        assert_eq!(spread.gap, 1.0);
    }
}
