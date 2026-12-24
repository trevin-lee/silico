//! A sweep's case that still differs after its reruns ([`super::rerun`]), against more of
//! FreeCAD's answers to it (#540). FreeCAD 1.1.3 solves a sketch's unknowns in the order of
//! their memory addresses, and takes a case drawn a unit in its last place off Silico's, as its
//! geometry's angles and lengths come back rounded (docs/ports/sketcher.md, "Determinism"). A
//! sketch its constraints leave free has many answers, and where a drag passes through a line
//! of no length, or stops short of its target, which of them a solver gives turns on both. Runs
//! alone in a FreeCAD of their own mostly repeat one heap, so they show little of it. So FreeCAD
//! is asked the case [`NUDGES`] times more, each time nudged by neither more nor less than what
//! the two sides differ by anyway: its heap shuffled, and each number it's drawn from moved by a
//! unit in its last place or left (`oracle.py`, `nudged`). A difference is a harness limit, left
//! uncompared, only where FreeCAD's own answers say it is ([`settled`]):
//!
//! - some run gives Silico's answer whole, compared in full; or,
//! - for a line's extend, whose drag stops where its steps grow small, anywhere along what the
//!   constraints leave free, Silico's places are no farther from the nearest run's than 1 in
//!   [`REACH`] of the other runs' are, and everything but its places agrees with that run,
//!   compared in full.
//!
//! A case FreeCAD answers alike however it's nudged is compared as it was.

use silico_core::document::ElementId;
use silico_core::sketch::Measured;

use super::{
    FcGeometry, FreecadEdited, NOTE, Plan, Prepared, Sent, Shape, SilicoEdited, SilicoSide, Theirs,
    freecad, sketch, verdict, written_end,
};

/// How many nudged answers FreeCAD gives a case. An answer it gives 1 run in 20 is missed by
/// all of them 1 time in 21 (0.95^60).
pub const NUDGES: u32 = 60;

/// Silico's places are among FreeCAD's where they're no farther from the nearest run's than 1
/// in this many of the other runs' are: so a run that strays alone gives no measure of its
/// own. Of the extend sweeps' 34 cases (seeds 1 to 340) no nudged run gave Silico's answer
/// whole, 33 were within 0.61 of that, and one, whose drag FreeCAD stops short every run, 58
/// times past it.
pub const REACH: usize = 4;

/// FreeCAD's [`NUDGES`] nudged answers to `p`, in one FreeCAD; none for a case whose plan
/// refuses.
pub fn freecad_nudged(p: &Prepared) -> Result<Vec<Theirs>, String> {
    let Plan::Run { job, .. } = &p.plan else {
        return Ok(Vec::new());
    };
    let jobs: Vec<Sent> = (0..NUDGES)
        .map(|n| Sent {
            sketch_edit: job,
            nudge: Some(n),
        })
        .collect();
    freecad::run_as(&jobs, Theirs::Lost)
}

/// Why `p`'s differences from FreeCAD are a harness limit by FreeCAD's nudged `runs` of it, as
/// the module's documentation has it; none where they aren't.
pub fn settled(p: &Prepared, runs: &[Theirs]) -> Option<String> {
    let whole = runs
        .iter()
        .filter(|t| verdict(p, Some(t)).how.is_empty())
        .count();
    if whole > 0 {
        return Some(format!(
            "harness limit: FreeCAD 1.1.3's answer here turns on its heap and on the last place of the numbers it's drawn from ({NOTE}#se-an-answer-freecads-runs-give): {whole} of its {} nudged runs give Silico's answer, compared in full",
            runs.len()
        ));
    }
    let SilicoSide::Edited(s) = &p.silico else {
        return None;
    };
    // A line's extend alone: an arc's is a write, not a drag.
    written_end(&p.edit, &Shape::of(&p.sketch))?;
    let solved: Vec<&FreecadEdited> = runs
        .iter()
        .filter_map(|t| match t {
            Theirs::Edited(fc) if fc.after.code == 0 => Some(&**fc),
            _ => None,
        })
        .collect();
    let spread = Spread::of(s, &solved)?;
    let (nearest, off) = spread.nearest()?;
    let reach = spread.reach(nearest)?;
    if off > reach {
        return None;
    }
    // Everything but its places, against the nearest run.
    let placed = Theirs::Edited(Box::new(placed_as_silicos(s, solved.get(nearest)?)?));
    if !verdict(p, Some(&placed)).how.is_empty() {
        return None;
    }
    let start = if spread.arc_off {
        " (after the solve, only the points no solve moved are compared: Silico's solve starts from an arc whose two ends are at two distances from its centre, its end written at the target, which FreeCAD's arc, of one radius, can't be)"
    } else {
        ""
    };
    Some(format!(
        "harness limit: FreeCAD 1.1.3's places here turn on its heap and on the last place of the numbers it's drawn from ({NOTE}#se-an-answer-freecads-runs-give): Silico's are within {off:e} mm of one of its {} nudged runs', as near as the nearest 1 in {REACH} of the others' are ({reach:e} mm){start}; all but its places are compared in full with that run",
        solved.len()
    ))
}

/// Where Silico and each of FreeCAD's runs put an extended sketch: every coordinate, circle's
/// radius, and reference's value the comparison takes by place, before the solve and after it,
/// in one order.
struct Spread {
    ours: Vec<f64>,
    runs: Vec<Vec<f64>>,
    /// Silico's written end leaves an arc's two ends at two distances from its centre, so
    /// FreeCAD's solve can't start where Silico's does, and what either moves isn't compared.
    arc_off: bool,
}

impl Spread {
    /// None where a side lacks a place the other has, or fewer than two of FreeCAD's runs
    /// solved, which leaves nothing to measure Silico's distance by.
    fn of(s: &SilicoEdited, runs: &[&FreecadEdited]) -> Option<Spread> {
        if runs.len() < 2 {
            return None;
        }
        let solution = s.ours.outcome.as_ref().ok()?;
        let before = Shape::of(&s.edited.sketch);
        let mut spread = Spread {
            ours: Vec::new(),
            runs: vec![Vec::new(); runs.len()],
            arc_off: arcs_off(&before),
        };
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
                let ended = on_radius(s, &before, g, pos);
                spread.push(
                    ended.unwrap_or(was),
                    theirs.iter().map(|(edited, _)| *edited),
                );
                let still =
                    ended.is_none() && near(was, at) && theirs.iter().all(|(a, b)| near(*a, *b));
                if still || !spread.arc_off {
                    spread.push(at, theirs.iter().map(|(_, solved)| *solved));
                }
            }
        }
        for circle in s.model.circles.keys() {
            let g = s.model.elements.iter().position(|e| e == circle)?;
            let was = *before.radii.get(circle)?;
            let at = solution.radii.get(&ElementId::new(circle)?)?;
            let radius = |geometry: &[FcGeometry]| geometry.get(g).and_then(|g| g.radius);
            let edited: Vec<f64> = runs
                .iter()
                .map(|fc| radius(&fc.edited))
                .collect::<Option<_>>()?;
            spread.push([was], edited.into_iter().map(|r| [r]));
            if !spread.arc_off {
                let solved: Vec<f64> = runs
                    .iter()
                    .map(|fc| radius(&fc.geometry))
                    .collect::<Option<_>>()?;
                spread.push([at.mm()], solved.into_iter().map(|r| [r]));
            }
        }
        Some(spread)
    }

    fn push<const N: usize>(&mut self, ours: [f64; N], theirs: impl Iterator<Item = [f64; N]>) {
        self.ours.extend(ours);
        for (run, theirs) in self.runs.iter_mut().zip(theirs) {
            run.extend(theirs);
        }
    }

    /// The run whose places are nearest Silico's, and how far they are, the farthest of them.
    fn nearest(&self) -> Option<(usize, f64)> {
        self.runs
            .iter()
            .map(|run| apart(&self.ours, run))
            .enumerate()
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// How far run `from`'s places are from the farthest of the 1 in [`REACH`] runs nearest it.
    fn reach(&self, from: usize) -> Option<f64> {
        let run = self.runs.get(from)?;
        let mut others: Vec<f64> = self
            .runs
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != from)
            .map(|(_, other)| apart(run, other))
            .collect();
        others.sort_by(f64::total_cmp);
        others
            .get((self.runs.len() / REACH).checked_sub(1)?)
            .copied()
    }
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

/// Whether some arc of `sketch`'s has its two ends at two distances from its centre.
fn arcs_off(sketch: &Shape) -> bool {
    sketch.members.values().any(|m| {
        let at = |pos: i32| m.at.get(&pos).and_then(|p| sketch.points.get(p)).copied();
        match (m.kind, at(1), at(2), at(3)) {
            ("arc", Some(a), Some(b), Some(c)) => {
                let radius = |p: [f64; 2]| libm::hypot(p[0] - c[0], p[1] - c[1]);
                (radius(a) - radius(b)).abs() > sketch::TOLERANCE
            }
            _ => false,
        }
    })
}

/// Where FreeCAD's arc, geometry `g`, has its end (position 2) for `sketch`'s points: from its
/// centre toward that point, at its start's distance. None for any other place.
fn on_radius(s: &SilicoEdited, sketch: &Shape, g: i32, pos: i32) -> Option<[f64; 2]> {
    let element = s.model.elements.get(usize::try_from(g).ok()?)?;
    let member = sketch.members.get(element)?;
    if member.kind != "arc" || pos != 2 {
        return None;
    }
    let at = |pos: i32| sketch.points.get(member.at.get(&pos)?).copied();
    let (start, end, centre) = (at(1)?, at(2)?, at(3)?);
    let radius = libm::hypot(start[0] - centre[0], start[1] - centre[1]);
    let toward = [end[0] - centre[0], end[1] - centre[1]];
    let far = libm::hypot(toward[0], toward[1]);
    Some([
        centre[0] + toward[0] * radius / far,
        centre[1] + toward[1] * radius / far,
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
            c.value = match *measured {
                Measured::Length(v) => v,
                Measured::FromLine { distance, .. } => distance,
                Measured::Angle(degrees) => degrees.to_radians(),
            };
        }
    }
    Some(out)
}
