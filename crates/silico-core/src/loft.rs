//! A loft's sections matched and cut (docs/ports/loft.md, decision 3(a)): which point of each
//! section joins which of the next, decided by geometry (and, between walks whose twists and
//! midsections are alike, by the IDs, which travel with the points), so the drawing's order
//! can't twist the solid, and every section sent to the kernel with the same number of
//! edges, each walk starting in the same column.
//!
//! Each loop's centre is OCCT's (`PlaneOfWire`): a lone circle's centre, or else its curves'
//! centroid weighted by their lengths, summed in the order of each curve's least end ID (then
//! its own), so the drawing can't move it by an ulp. A section's centre is its outer loop's,
//! a point's the point; the outer loops are matched among themselves and the holes among
//! themselves. From one loop section to the next, the earlier is carried onto the later's
//! plane: turned by the least rotation taking its normal to the later's (each taken along
//! the loft's direction, from the one section's centre to the next's; where they're opposite
//! to within 1e-9, as a sine, a loft turning back, the exact half turn about the axis it bends
//! about toward the section after, then the least rotation from the one's normal reversed to
//! the other's) and moved centre to centre. Every walk sent runs counter-clockwise about the
//! loft's direction, each section on a frame whose normal runs along it (its sketch's, or the
//! sketch's with its y reversed), its hole sent clockwise from the same start. Each arc keeps
//! the way it turns: a concave one (clockwise in a counter-clockwise loop) is sent and cut
//! clockwise.
//!
//! Where every loop has as many curves as the others and not every loop is a circle's or an
//! arc's alone, the first loop is walked from its least start ID, and each later loop from the
//! start whose points lie nearest the walk before, carried (the least sum of squared
//! distances). A tie, to 1e-9 of the sum's scale, goes to the greatest twist counter-clockwise
//! about the loft's direction and every walk whose start lies on its ray (to 1e-9 as a sine,
//! as a dart's tip and notch); of those, to the greatest midsection (the signed area of the
//! polygon through the midpoints of each carried point and the point it joins, to 1e-9 of the
//! scale), the same for ruled and smooth; and of those, to the least start ID. Otherwise the
//! loops are cut: each carried onto the first loop's plane, each is cut where the rays from its
//! centre through every loop's vertices meet it, two columns whose points lie within 1e-7 of
//! each other on any loop being one (keeping each loop's vertex there), and each walked from the
//! column of the first loop's least start ID. A line is cut from its end with the lesser ID. A
//! point section joins every column.
//!
//! Refused, naming the section: a section whose plane holds the loft's direction, one (a point
//! too) centred within 1e-7 of the one before it, a hole centred so on the hole before it, a
//! loop some column's ray meets other than once (one not star-shaped about its centre), and a
//! merge that puts two vertices of one loop in one column. Refused as a whole: a loft that
//! would send more than `MAX_LOFT_EDGES` edges in all, judged before the cut and as it runs.

use std::ops::ControlFlow;

use silico_protocol::vec3::{cross, dot, norm, sub};
use silico_protocol::{Curve, FaceFrame, FaceRegions, MAX_LOFT_EDGES, Region, SketchPlane};

use crate::document::ElementId;

/// Two columns whose points lie this close on any loop are one: OCCT's confusion
/// (`Precision::Confusion()`), never its 10%.
pub const MERGE_DISTANCE: f64 = 1e-7;

/// Two walks whose sums of squared distances differ by no more than this, of the sum's
/// scale, are tied.
pub const TIE: f64 = 1e-9;

/// A section whose normal's component along the loft's direction is no more than this is
/// taken to hold the direction.
const SQUARE: f64 = 1e-9;

/// Two frames' unit normals that point against each other (u · v < 0) and whose sine,
/// |u × v|, is no more than this are opposite: a loft turning back, carried by the half turn
/// about the axis it bends about. Inclusive, and of no scale (both are unit).
const OPPOSITE: f64 = 1e-9;

/// Two walks' starts whose directions from their loop's centre point the same way (a positive
/// cosine) and whose sine, |a × b| over |a| |b|, is no more than this lie on one ray: their
/// twists are alike, π and −π too. Inclusive, the turn-back band's form.
const ONE_RAY: f64 = 1e-9;

/// Two sections whose centres lie this close are centred alike: OCCT's confusion, as
/// FreeCAD's `makeElementLoft` refuses neighbours whose centres of gravity are within it
/// (TopoShapeExpansion.cpp 1.1.3:4376-4384).
const SAME_CENTRE: f64 = 1e-7;

/// Two hits of one ray closer than this are one (a ray through a vertex meets both its
/// curves); two this far apart are two.
const SAME_HIT: f64 = 1e-9;

/// A curve's ends may be this far outside it and still be hit: rounding at a vertex.
const ON_CURVE: f64 = 1e-12;

type Xy = [f64; 2];
type Xyz = [f64; 3];
type Rotation = [[f64; 3]; 3];

/// One curve of a section's loop, as the profile walks it.
#[derive(Debug, Clone, PartialEq)]
pub struct LoopCurve {
    /// The sketch's curve.
    pub id: ElementId,
    /// The points it runs from and to, as walked; none for a circle, whose one vertex, at
    /// angle 0, is the circle's own.
    pub ends: Option<[ElementId; 2]>,
    /// The curve as the faces request takes it, walked this way.
    pub sent: Curve,
}

impl LoopCurve {
    /// The ID of the vertex it starts from: a circle's is its own.
    fn start(&self) -> &ElementId {
        self.ends.as_ref().map_or(&self.id, |[start, _]| start)
    }

    /// The order its centroid is summed in: its least end ID, then its own.
    fn key(&self) -> (&ElementId, &ElementId) {
        let least = match &self.ends {
            Some([a, b]) => a.min(b),
            None => &self.id,
        };
        (least, &self.id)
    }
}

/// A loft's section, as the core reads it from its sketch.
#[derive(Debug, Clone, PartialEq)]
pub enum Section {
    /// A profile of one region on `plane` (resolved): its outer loop counter-clockwise about
    /// the plane's normal, and at most one hole, clockwise.
    Face {
        plane: SketchPlane,
        outer: Vec<LoopCurve>,
        hole: Option<Vec<LoopCurve>>,
    },
    /// A point, in model space.
    Point(Xyz),
}

/// A section matched: its faces' request, each loop walked from its first column, and each
/// sent curve's place in the loop it came from and where it starts; or a point.
#[derive(Debug, Clone, PartialEq)]
pub enum Matched {
    Face {
        regions: FaceRegions,
        /// For each curve of the outer loop sent, the index of the curve (in the section's
        /// `outer`) it is the whole or a piece of; and the same for the hole.
        outer_from: Vec<usize>,
        hole_from: Vec<usize>,
        /// For each curve of the outer loop sent, where it starts: its column, and the
        /// section's own vertex there, if it has one; and the same for the hole.
        outer_starts: Vec<Start>,
        hole_starts: Vec<Start>,
        /// Whether the section is sent on its sketch's frame with its y reversed (its
        /// sketch's normal runs against the loft): its sketch's counter-clockwise is then
        /// the loft's clockwise.
        flipped: bool,
    },
    Point(Xyz),
}

/// Where a sent curve starts: its column (the outer loops' columns and the holes' are each
/// numbered from 0, the first column every walk starts from), and the section's own vertex
/// there, or none where the matching cut its curve.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Start {
    pub column: usize,
    pub corner: Option<Corner>,
}

/// A vertex of a section's own: a sketch point, or a whole circle's one vertex, at angle 0,
/// which is the circle's own and no sketch point.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Corner {
    Point(ElementId),
    Circle(ElementId),
}

/// Why sections can't be matched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// The section at fault (from 0), and why.
    Section { section: usize, problem: Problem },
    /// Every section cut into as many edges as there are columns would make at least `edges`
    /// in all, more than [`MAX_LOFT_EDGES`]: the loft as a whole.
    TooManyEdges { edges: usize },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// Its plane holds the loft's direction (its normal square to it).
    PlaneHoldsDirection,
    /// Its centre (or its hole's, `hole`) is within 1e-7 mm of the section's before it: the
    /// loft has no direction there. FreeCAD refuses each wire's loft alike, holes included
    /// (TopoShapeExpansion.cpp 1.1.3:4376-4384, `FeatureLoft.cpp`'s loft of each wire).
    CentredOnNeighbour { hole: bool },
    /// A ray from the loop's centre meets it other than once (`hole`: the hole's).
    NotStarShaped { hole: bool },
    /// Two of the loop's vertices fall in one column.
    VerticesInOneColumn { hole: bool },
    /// An arc of the loop doesn't turn more than 0 and less than a turn between its angles
    /// (they're alike, a turn or more apart, or not numbers). No profile's arc does:
    /// `arc_from_points` makes none, and `FaceRegions::check` refuses one. The matching reads
    /// an arc's way from its angles' order, so it refuses one too, whoever calls it.
    ArcSweep { hole: bool },
}

impl Refused {
    /// In words, naming the section as the document's `sections` list numbers it, or the loft
    /// as a whole.
    pub fn message(&self) -> String {
        let loop_ = |hole: bool| if hole { "hole" } else { "outer loop" };
        let (k, problem) = match *self {
            Refused::Section { section, problem } => (section, problem),
            Refused::TooManyEdges { edges } => {
                return format!(
                    "the sections cut where each other's vertices fall would have at least {edges} edges in all; a loft takes at most {MAX_LOFT_EDGES}"
                );
            }
        };
        match problem {
            Problem::PlaneHoldsDirection => {
                format!("section {k}'s plane holds the loft's direction from the section beside it")
            }
            Problem::CentredOnNeighbour { hole: false } => {
                format!("section {k} is centred where the section before it is")
            }
            Problem::CentredOnNeighbour { hole: true } => {
                format!("section {k}'s hole is centred where the section before it's hole is")
            }
            Problem::NotStarShaped { hole } => format!(
                "section {k}'s {} isn't star-shaped about its centre: a ray from its centre meets it more than once, or not at all",
                loop_(hole)
            ),
            Problem::VerticesInOneColumn { hole } => format!(
                "section {k}'s {} has two vertices within 1e-7 mm of one column: they would join one point of each other section",
                loop_(hole)
            ),
            Problem::ArcSweep { hole } => format!(
                "section {k}'s {} has an arc whose angles don't turn more than 0 and less than a turn, as an arc's must",
                loop_(hole)
            ),
        }
    }
}

/// One curve of a loop on its sent frame, walked counter-clockwise about the loft.
#[derive(Debug, Clone)]
struct Seg {
    start: Xy,
    /// The cause of its start vertex: the point's ID, or a circle's own.
    start_id: ElementId,
    /// Its index in the section's loop as given.
    from: usize,
    /// Whether it is a whole circle, its loop's only curve: its start is the circle's own
    /// vertex, no sketch point.
    whole_circle: bool,
    shape: Shape,
}

#[derive(Debug, Clone, Copy)]
enum Shape {
    /// A line, its ends from the one with the lesser ID: where a cut along it is measured from.
    Line { from: Xy, to: Xy },
    /// An arc from `start_angle` turning `span`: counter-clockwise where it's above 0,
    /// clockwise where it's below, as the loop walks it (a whole circle a turn, counter-clockwise).
    Arc {
        center: Xy,
        radius: f64,
        start_angle: f64,
        span: f64,
    },
}

/// A section's frame as sent: its sketch's, with its y reversed where the sketch's normal
/// runs against the loft.
#[derive(Debug, Clone, Copy)]
struct Frame {
    origin: Xyz,
    x: Xyz,
    y: Xyz,
    /// Whether y is the sketch's reversed.
    flipped: bool,
}

impl Frame {
    /// Its unit normal, x × y divided by its length: the axes are unit only to the slack
    /// `FaceFrame::check` allows, so x × y may miss unit by a few ε.
    fn normal(&self) -> Xyz {
        let n = cross(self.x, self.y);
        let length = norm(n);
        n.map(|c| c / length)
    }

    fn place(&self, [u, v]: Xy) -> Xyz {
        std::array::from_fn(|k| self.origin[k] + u * self.x[k] + v * self.y[k] + 0.0)
    }

    /// A sketch point in this frame's coordinates.
    fn of_sketch(&self, [u, v]: Xy) -> Xy {
        if self.flipped { [u, 0.0 - v] } else { [u, v] }
    }

    /// A model-space direction in this frame's coordinates.
    fn direction(&self, d: Xyz) -> Xy {
        [dot(d, self.x), dot(d, self.y)]
    }
}

/// A section's loop as the matching sees it: its curves on the sent frame, walked
/// counter-clockwise, and its centre there.
#[derive(Debug, Clone)]
struct Loop {
    segs: Vec<Seg>,
    center: Xy,
}

/// A walk of a loop: its points from its first column, and for each the curve to the next
/// (the loop's `Seg` it runs along), and the `Seg` it starts, where the point is the loop's
/// own vertex.
#[derive(Debug, Clone)]
struct Walk {
    points: Vec<Xy>,
    along: Vec<usize>,
    vertex: Vec<Option<usize>>,
}

/// The sections matched and cut, or the first one that can't be.
pub fn match_sections(sections: &[Section]) -> Result<Vec<Matched>, Refused> {
    let n = sections.len();
    // Every arc turning more than 0 and less than a turn, as `FaceRegions::check` has it.
    for (section, s) in sections.iter().enumerate() {
        let Section::Face { outer, hole, .. } = s else {
            continue;
        };
        let loops = std::iter::once((outer, false)).chain(hole.iter().map(|h| (h, true)));
        for (curves, hole) in loops {
            let turns = |c: &LoopCurve| match c.sent {
                Curve::Arc {
                    start_angle,
                    end_angle,
                    ..
                } => {
                    let sweep = (end_angle - start_angle).abs();
                    sweep > 0.0 && sweep < std::f64::consts::TAU
                }
                Curve::Line { .. } | Curve::Circle { .. } => true,
            };
            if !curves.iter().all(turns) {
                return Err(Refused::Section {
                    section,
                    problem: Problem::ArcSweep { hole },
                });
            }
        }
    }
    // Each section's centre (its outer loop's, or its point), on its sketch.
    let centres: Vec<Xyz> = sections
        .iter()
        .map(|s| match s {
            Section::Face { plane, outer, .. } => plane.place(loop_centre(outer)),
            Section::Point(p) => *p,
        })
        .collect();
    // Each section against the one before it, points too: FreeCAD's rule (#5855).
    for k in 1..n {
        if norm(sub(centres[k], centres[k - 1])) <= SAME_CENTRE {
            return Err(Refused::Section {
                section: k,
                problem: Problem::CentredOnNeighbour { hole: false },
            });
        }
    }
    let faces: Vec<usize> = (0..n)
        .filter(|&k| matches!(sections[k], Section::Face { .. }))
        .collect();
    // The loft's direction at each face section: toward the next section, or for the last,
    // from the one before.
    let mut frames: Vec<Option<Frame>> = vec![None; n];
    for &k in &faces {
        let Section::Face { plane, .. } = &sections[k] else {
            continue;
        };
        let along = if k + 1 < n {
            sub(centres[k + 1], centres[k])
        } else if k > 0 {
            sub(centres[k], centres[k - 1])
        } else {
            // One section alone: no direction, and nothing to match.
            plane.normal()
        };
        let normal = plane.normal();
        let component = dot(normal, along) / norm(along);
        if component.abs() <= SQUARE {
            return Err(Refused::Section {
                section: k,
                problem: Problem::PlaneHoldsDirection,
            });
        }
        frames[k] = Some(Frame {
            origin: plane.origin(),
            x: plane.x_axis(),
            y: if component < 0.0 {
                plane.y_axis().map(|c| 0.0 - c)
            } else {
                plane.y_axis()
            },
            flipped: component < 0.0,
        });
    }
    let outer = chain(sections, &frames, &centres, false, 0)?;
    let every_hole = sections
        .iter()
        .all(|s| matches!(s, Section::Point(_) | Section::Face { hole: Some(_), .. }));
    let hole = if every_hole && !faces.is_empty() {
        let spent = outer.iter().flatten().map(|(_, w)| w.points.len()).sum();
        Some(chain(sections, &frames, &centres, true, spent)?)
    } else {
        None
    };
    let mut out = Vec::with_capacity(n);
    for k in 0..n {
        match (&sections[k], frames[k]) {
            (Section::Face { hole: given, .. }, Some(frame)) => {
                let (outer_curves, outer_from, outer_starts) = sent(outer[k].as_ref(), false);
                let (hole_curves, hole_from, hole_starts) = match (&hole, given) {
                    (Some(walks), _) => sent(walks[k].as_ref(), true),
                    // Holes not every section has: sent as drawn, for the kernel's rule to
                    // refuse.
                    (None, Some(curves)) => {
                        let looped = oriented(curves, frame, true);
                        sent(Some(&identity_walk(&looped)), true)
                    }
                    (None, None) => (Vec::new(), Vec::new(), Vec::new()),
                };
                out.push(Matched::Face {
                    regions: FaceRegions {
                        plane: SketchPlane::Face(FaceFrame {
                            origin: frame.origin,
                            x: frame.x,
                            y: frame.y,
                        }),
                        regions: vec![Region {
                            outer: outer_curves,
                            holes: if hole_curves.is_empty() {
                                Vec::new()
                            } else {
                                vec![hole_curves]
                            },
                        }],
                    },
                    outer_from,
                    hole_from,
                    outer_starts,
                    hole_starts,
                    flipped: frame.flipped,
                });
            }
            (Section::Point(p), _) => out.push(Matched::Point(*p)),
            (Section::Face { .. }, None) => {}
        }
    }
    Ok(out)
}

/// One chain's loops (the outer loops, or the holes) matched: for each face section, its
/// loop on its frame and its walk; a point section's none. `spent`: the edges the loft
/// already sends, which this chain's count with against [`MAX_LOFT_EDGES`].
fn chain(
    sections: &[Section],
    frames: &[Option<Frame>],
    centres: &[Xyz],
    hole: bool,
    spent: usize,
) -> Result<Vec<Option<(Loop, Walk)>>, Refused> {
    let n = sections.len();
    let mut loops: Vec<Option<Loop>> = vec![None; n];
    for k in 0..n {
        if let (Section::Face { outer, hole: h, .. }, Some(frame)) = (&sections[k], frames[k]) {
            let curves = if hole {
                match h {
                    Some(curves) => curves,
                    None => continue,
                }
            } else {
                outer
            };
            loops[k] = Some(oriented(curves, frame, hole));
        }
    }
    let looped: Vec<usize> = (0..n).filter(|&k| loops[k].is_some()).collect();
    let frame = |k: usize| {
        frames[k].unwrap_or(Frame {
            origin: [0.0; 3],
            x: [1.0, 0.0, 0.0],
            y: [0.0, 1.0, 0.0],
            flipped: false,
        })
    };
    let loop_of = |k: usize| loops[k].as_ref();
    // Each loop's centre in model space.
    let centre3 = |k: usize| loop_of(k).map_or(centres[k], |l| frame(k).place(l.center));
    // A hole centred on the hole before it, as a section on the section before it (the outer
    // loops' centres are the sections', judged already).
    if hole {
        for pair in looped.windows(2) {
            if norm(sub(centre3(pair[1]), centre3(pair[0]))) <= SAME_CENTRE {
                return Err(Refused::Section {
                    section: pair[1],
                    problem: Problem::CentredOnNeighbour { hole },
                });
            }
        }
    }
    // Every loop is cut at least at its own vertices, each in a column of its own, so into
    // at least as many edges as the most any loop has: the loft sends at least that many on
    // every loop (exactly that many where the loops are walked, not cut).
    let most = looped
        .iter()
        .filter_map(|&k| loop_of(k).map(|l| l.segs.len()))
        .max()
        .unwrap_or(0);
    let least = spent + most * looped.len();
    if least > MAX_LOFT_EDGES {
        return Err(Refused::TooManyEdges { edges: least });
    }
    // The carry from each loop section to the next, and from each back to the first.
    let mut to_first: Vec<Rotation> = Vec::with_capacity(looped.len());
    let mut steps: Vec<Rotation> = Vec::with_capacity(looped.len());
    for (i, &b) in looped.iter().enumerate() {
        if i == 0 {
            to_first.push(IDENTITY);
            steps.push(IDENTITY);
            continue;
        }
        let a = looped[i - 1];
        // Where the loft goes from b: what a half turn turns toward, if one is needed.
        let leaving = if b + 1 < n {
            sub(centres[b + 1], centres[b])
        } else {
            sub(centres[b], centres[a])
        };
        let step = least_rotation(frame(a).normal(), frame(b).normal(), leaving);
        to_first.push(compose(to_first[i - 1], transpose(step)));
        steps.push(step);
    }
    let mut walks: Vec<Option<Walk>> = vec![None; n];
    let Some(&first) = looped.first() else {
        return Ok(Vec::new());
    };
    let same_count = looped
        .iter()
        .all(|&k| loop_of(k).map(|l| l.segs.len()) == loop_of(first).map(|l| l.segs.len()));
    let all_smooth = looped.iter().all(|&k| {
        loop_of(k).is_some_and(|l| l.segs.iter().all(|s| matches!(s.shape, Shape::Arc { .. })))
    });
    if same_count && !all_smooth {
        let l0 = loop_of(first)
            .map(|l| l.segs.as_slice())
            .unwrap_or_default();
        let least = (0..l0.len())
            .min_by(|&i, &j| l0[i].start_id.cmp(&l0[j].start_id))
            .unwrap_or(0);
        walks[first] = Some(rotated(&identity_walk_of(l0), least));
        for i in 1..looped.len() {
            let (a, b) = (looped[i - 1], looped[i]);
            let (Some(prev), Some(lb)) = (walks[a].as_ref(), loop_of(b)) else {
                continue;
            };
            let (ca, cb) = (centre3(a), centre3(b));
            let carried: Vec<Xyz> = prev
                .points
                .iter()
                .map(|&p| add(cb, apply(steps[i], sub(frame(a).place(p), ca))))
                .collect();
            let base = identity_walk_of(&lb.segs);
            let mut sums: Vec<(f64, Walk)> = Vec::with_capacity(base.points.len());
            for j in 0..base.points.len() {
                let w = rotated(&base, j);
                let sum: f64 = carried
                    .iter()
                    .zip(&w.points)
                    .map(|(c, &p)| square(sub(*c, frame(b).place(p))))
                    .sum();
                sums.push((sum, w));
            }
            let best = sums.iter().map(|(s, _)| *s).fold(f64::INFINITY, f64::min);
            let scale: f64 = carried.iter().map(|c| square(sub(*c, cb))).sum();
            let along = normalized(sub(centres[b], centres[a]));
            let u = sub(carried[0], cb);
            let normal = frame(b).normal();
            let mut tied: Vec<Tied<'_>> = Vec::new();
            for (sum, w) in sums {
                if sum - best > TIE * scale {
                    continue;
                }
                let placed: Vec<Xyz> = w.points.iter().map(|&p| frame(b).place(p)).collect();
                let ray = sub(placed[0], cb);
                tied.push(Tied {
                    twist: libm::atan2(dot(cross(u, ray), along), dot(u, ray)),
                    ray,
                    midsection: midsection(&carried, &placed, cb, normal),
                    id: &lb.segs[w.along[0]].start_id,
                    walk: w,
                });
            }
            walks[b] = settle(tied, scale);
        }
    } else {
        let cut = cut(&looped, &loops, &frame, &to_first, &centre3, hole, spent)?;
        for (&k, walk) in looped.iter().zip(cut) {
            walks[k] = Some(walk);
        }
    }
    Ok((0..n)
        .map(|k| loops[k].take().zip(walks[k].take()))
        .collect())
}

/// A loop's vertex in the cut: its angle about the first loop's centre, the loop's place in the
/// chain, and the vertex's place in the loop.
#[derive(Debug, Clone, Copy)]
struct Vertex {
    angle: f64,
    loop_: usize,
    seg: usize,
}

/// A column of the cut: its ray's angle about the first loop's centre, and the vertices of
/// the loops that have one on it, by each loop's place in the chain, in its order.
#[derive(Debug, Clone)]
struct Column {
    angle: f64,
    vertices: Vec<(usize, usize)>,
}

impl Column {
    /// Loop `i`'s vertex on it, if it has one.
    fn vertex(&self, i: usize) -> Option<usize> {
        self.vertices
            .binary_search_by_key(&i, |&(loop_, _)| loop_)
            .ok()
            .map(|at| self.vertices[at].1)
    }
}

/// The cut (the loops' edge counts differ, or every loop is smooth): the walk of each loop of
/// `looped`, in its order.
fn cut(
    looped: &[usize],
    loops: &[Option<Loop>],
    frame: &dyn Fn(usize) -> Frame,
    to_first: &[Rotation],
    centre3: &dyn Fn(usize) -> Xyz,
    hole: bool,
    spent: usize,
) -> Result<Vec<Walk>, Refused> {
    let first = looped[0];
    let origin = centre3(first);
    let (big_x, big_y) = (frame(first).x, frame(first).y);
    let loop_at = |i: usize| loops[looped[i]].as_ref();
    let planar = |p: Xyz| {
        let v = sub(p, origin);
        [dot(v, big_x), dot(v, big_y)]
    };
    // Every vertex's angle about the common centre, each loop carried onto the first plane.
    let mut vertices: Vec<Vertex> = Vec::new();
    for (i, &k) in looped.iter().enumerate() {
        let Some(l) = loop_at(i) else { continue };
        for (s, seg) in l.segs.iter().enumerate() {
            let carried = add(
                origin,
                apply(to_first[i], sub(frame(k).place(seg.start), centre3(k))),
            );
            let [u, v] = planar(carried);
            let mut angle = libm::atan2(v, u);
            if angle < 0.0 {
                angle += std::f64::consts::TAU;
            }
            vertices.push(Vertex {
                angle,
                loop_: i,
                seg: s,
            });
        }
    }
    vertices.sort_by(|a, b| {
        a.angle
            .total_cmp(&b.angle)
            .then(a.loop_.cmp(&b.loop_))
            .then(a.seg.cmp(&b.seg))
    });
    // The first plane's x and y carried back onto each loop's frame: the ray at angle a there
    // runs along cos a times the one plus sin a times the other.
    let axes: Vec<[Xy; 2]> = looped
        .iter()
        .enumerate()
        .map(|(i, &k)| {
            let back = transpose(to_first[i]);
            [
                frame(k).direction(apply(back, big_x)),
                frame(k).direction(apply(back, big_y)),
            ]
        })
        .collect();
    let direction = |i: usize, angle: f64| -> Xy {
        let ([ux, uy], [vx, vy]) = (axes[i][0], axes[i][1]);
        let (c, s) = (libm::cos(angle), libm::sin(angle));
        let d = [c * ux + s * vx, c * uy + s * vy];
        let length = libm::hypot(d[0], d[1]);
        [d[0] / length, d[1] / length]
    };
    // A loop's hits on the ray at `angle`, in its own frame, and the first of them.
    let ray = |i: usize, angle: f64| -> Vec<(Xy, usize)> {
        loop_at(i).map_or_else(Vec::new, |l| hits(&l.segs, l.center, direction(i, angle)))
    };
    let first_on = |i: usize, angle: f64| -> Option<(Xy, usize)> {
        loop_at(i).and_then(|l| first_hit(&l.segs, l.center, direction(i, angle)))
    };
    // A vertex's point on loop `i`: the vertex, on its own loop, or where its ray meets the
    // loop first.
    let vertex_point_on = |vertex: &Vertex, i: usize| -> Option<Xy> {
        if i == vertex.loop_ {
            loop_at(i).map(|l| l.segs[vertex.seg].start)
        } else {
            first_on(i, vertex.angle).map(|h| h.0)
        }
    };
    // Each loop's least distance from its centre: two of its points on rays from it θ radians
    // apart the lesser way round (0 to π) lie at least this times sin(θ) apart for θ up to a
    // quarter turn, and at least this past it, so a loop that keeps them farther than twice
    // MERGE_DISTANCE needs no ray, nor does any loop farther out: the loops are asked nearest
    // first.
    let inner: Vec<f64> = (0..looped.len())
        .map(|i| loop_at(i).map_or(0.0, |l| least_reach(&l.segs, l.center)))
        .collect();
    let mut nearest: Vec<usize> = (0..looped.len()).collect();
    nearest.sort_by(|&a, &b| inner[a].total_cmp(&inner[b]).then(a.cmp(&b)));
    // Two neighbouring vertices' columns are joined where their points lie within
    // MERGE_DISTANCE on any loop.
    let near = |a: &Vertex, b: &Vertex| {
        // The rays' angle apart the lesser way round: past a half turn, what's left of the
        // turn (the last vertex and the first lie a little either side of angle 0).
        let gap = (b.angle - a.angle).abs();
        let gap = if gap > std::f64::consts::PI {
            std::f64::consts::TAU - gap
        } else {
            gap
        };
        let apart = libm::sin(gap.clamp(0.0, std::f64::consts::FRAC_PI_2));
        nearest
            .iter()
            .take_while(|&&i| {
                // A bound that isn't a number keeps no loop apart.
                let bound = inner[i] * apart;
                bound.is_nan() || bound <= 2.0 * MERGE_DISTANCE
            })
            .any(|&i| match (vertex_point_on(a, i), vertex_point_on(b, i)) {
                (Some(p), Some(q)) => libm::hypot(p[0] - q[0], p[1] - q[1]) <= MERGE_DISTANCE,
                _ => false,
            })
    };
    // The vertex `(i, s)` joined to `column`: a loop's two vertices in one column refused.
    let join = |column: &mut Column, (i, s): (usize, usize)| -> Result<(), Refused> {
        match column
            .vertices
            .binary_search_by_key(&i, |&(loop_, _)| loop_)
        {
            Ok(at) if column.vertices[at].1 != s => Err(Refused::Section {
                section: looped[i],
                problem: Problem::VerticesInOneColumn { hole },
            }),
            Ok(_) => Ok(()),
            Err(at) => {
                column.vertices.insert(at, (i, s));
                Ok(())
            }
        }
    };
    let too_many = |columns: usize| {
        let edges = spent + columns * looped.len();
        (edges > MAX_LOFT_EDGES).then_some(Refused::TooManyEdges { edges })
    };
    // The columns: each vertex's, joined to the one before it where they're near (so a chain
    // of vertices each near the one before it is one column, however far its ends lie apart),
    // in one sweep round (each column taking the angle of its first vertex), then the last to
    // the first where they're near. Every column but the first is apart from the one before it
    // for good, so the columns can only be more: past the cap, refused at once.
    let column = |vertex: &Vertex| Column {
        angle: vertex.angle,
        vertices: vec![(vertex.loop_, vertex.seg)],
    };
    let mut columns: Vec<Column> = vertices.first().map(column).into_iter().collect();
    for pair in vertices.windows(2) {
        let [before, vertex] = pair else { continue };
        match columns.last_mut() {
            Some(last) if near(before, vertex) => join(last, (vertex.loop_, vertex.seg))?,
            _ => {
                columns.push(column(vertex));
                // The columns so far, but the first, which the last may yet take in.
                if let Some(refused) = too_many(columns.len() - 1) {
                    return Err(refused);
                }
            }
        }
    }
    if let (Some(last), Some(first_vertex)) = (vertices.last(), vertices.first())
        && columns.len() > 1
        && near(last, first_vertex)
    {
        let taken = columns.remove(0);
        if let Some(last) = columns.last_mut() {
            for vertex in taken.vertices {
                join(last, vertex)?;
            }
        }
    }
    if let Some(refused) = too_many(columns.len()) {
        return Err(refused);
    }
    // Star-shaped: every column's ray meets every loop once.
    for column in &columns {
        for (i, &k) in looped.iter().enumerate() {
            if ray(i, column.angle).len() != 1 {
                return Err(Refused::Section {
                    section: k,
                    problem: Problem::NotStarShaped { hole },
                });
            }
        }
    }
    // A column's point on loop `i`: its vertex there, or where its ray meets it.
    let column_point_on = |column: &Column, i: usize| -> Option<Xy> {
        match column.vertex(i) {
            Some(s) => loop_at(i).map(|l| l.segs[s].start),
            None => first_on(i, column.angle).map(|h| h.0),
        }
    };
    // The start: the column of the first loop's least start ID.
    let l0 = loop_at(0).map(|l| l.segs.as_slice()).unwrap_or_default();
    let start = (0..columns.len())
        .filter_map(|c| columns[c].vertex(0).map(|s| (c, &l0[s].start_id)))
        .min_by(|a, b| a.1.cmp(b.1))
        .map_or(0, |(c, _)| c);
    let count = columns.len();
    let order: Vec<&Column> = (0..count).map(|c| &columns[(start + c) % count]).collect();
    let mut walks = Vec::with_capacity(looped.len());
    for i in 0..looped.len() {
        let mut points = Vec::with_capacity(count);
        let mut along = Vec::with_capacity(count);
        for (c, column) in order.iter().enumerate() {
            points.push(column_point_on(column, i).unwrap_or_default());
            // The curve from this column's point to the next: the one the ray halfway
            // between them meets.
            let middle = halfway(column.angle, order[(c + 1) % count].angle, count);
            along.push(first_on(i, middle).map_or(0, |h| h.1));
        }
        let vertex = order.iter().map(|column| column.vertex(i)).collect();
        walks.push(Walk {
            points,
            along,
            vertex,
        });
    }
    Ok(walks)
}

/// The angle halfway from a column at `a0` to the next at `a1`, counter-clockwise: past a
/// turn where the next lies at or before it (the last column to the first), and a whole turn
/// round where `count`, the columns, is one.
fn halfway(a0: f64, a1: f64, count: usize) -> f64 {
    let mut a1 = a1;
    if a1 <= a0 {
        a1 += std::f64::consts::TAU;
    }
    if count == 1 {
        a1 = a0 + std::f64::consts::TAU;
    }
    (a0 + a1) / 2.0
}

/// Where the ray from `o` along the unit `d` meets `segs`: each hit and its curve, a hit at a
/// vertex once.
fn hits(segs: &[Seg], o: Xy, d: Xy) -> Vec<(Xy, usize)> {
    let mut out: Vec<(Xy, usize)> = Vec::new();
    each_hit(segs, o, d, |p, s| {
        if !out
            .iter()
            .any(|(q, _)| libm::hypot(p[0] - q[0], p[1] - q[1]) < SAME_HIT)
        {
            out.push((p, s));
        }
        ControlFlow::Continue(())
    });
    out
}

/// [`hits`]'s first, found without the rest.
fn first_hit(segs: &[Seg], o: Xy, d: Xy) -> Option<(Xy, usize)> {
    let mut first = None;
    each_hit(segs, o, d, |p, s| {
        first = Some((p, s));
        ControlFlow::Break(())
    });
    first
}

/// Each place the ray from `o` along the unit `d` meets `segs`, in their order (an arc's
/// nearer first), told to `found` until it breaks.
fn each_hit(segs: &[Seg], o: Xy, d: Xy, mut found: impl FnMut(Xy, usize) -> ControlFlow<()>) {
    for (s, seg) in segs.iter().enumerate() {
        match seg.shape {
            Shape::Line { from, to } => {
                let e = [to[0] - from[0], to[1] - from[1]];
                let den = cross2(d, e);
                if den.abs() < 1e-300 {
                    continue;
                }
                let ao = [from[0] - o[0], from[1] - o[1]];
                let along = cross2(ao, d) / den;
                let t = cross2(ao, e) / den;
                if (-ON_CURVE..=1.0 + ON_CURVE).contains(&along)
                    && t > 0.0
                    && found([from[0] + e[0] * along, from[1] + e[1] * along], s).is_break()
                {
                    return;
                }
            }
            Shape::Arc {
                center,
                radius,
                start_angle,
                span,
            } => {
                let f = [o[0] - center[0], o[1] - center[1]];
                let b = f[0] * d[0] + f[1] * d[1];
                let c = f[0] * f[0] + f[1] * f[1] - radius * radius;
                let disc = b * b - c;
                if disc < 0.0 {
                    continue;
                }
                let root = disc.sqrt();
                for t in [-b - root, -b + root] {
                    if t <= 0.0 {
                        continue;
                    }
                    let p = [o[0] + d[0] * t, o[1] + d[1] * t];
                    // How far round from its start, the way it turns.
                    let mut a = libm::atan2(p[1] - center[1], p[0] - center[0]) - start_angle;
                    if span < 0.0 {
                        a = 0.0 - a;
                    }
                    while a < 0.0 {
                        a += std::f64::consts::TAU;
                    }
                    while a >= std::f64::consts::TAU {
                        a -= std::f64::consts::TAU;
                    }
                    let reach = span.abs();
                    if (a <= reach + ON_CURVE
                        || a >= std::f64::consts::TAU - ON_CURVE
                        || reach >= std::f64::consts::TAU)
                        && found(p, s).is_break()
                    {
                        return;
                    }
                }
            }
        }
    }
}

/// The least distance from `o` to `segs`, or less: a line's exactly, an arc's its circle's.
fn least_reach(segs: &[Seg], o: Xy) -> f64 {
    segs.iter()
        .map(|seg| match seg.shape {
            Shape::Line { from, to } => {
                let e = [to[0] - from[0], to[1] - from[1]];
                let w = [o[0] - from[0], o[1] - from[1]];
                let length = e[0] * e[0] + e[1] * e[1];
                let t = if length > 0.0 {
                    ((w[0] * e[0] + w[1] * e[1]) / length).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                libm::hypot(w[0] - e[0] * t, w[1] - e[1] * t)
            }
            Shape::Arc { center, radius, .. } => {
                (libm::hypot(o[0] - center[0], o[1] - center[1]) - radius).abs()
            }
        })
        .fold(f64::INFINITY, f64::min)
}

/// `curves` (a loop as the profile walks it) on `frame`, walked counter-clockwise about the
/// loft: an outer loop is counter-clockwise about its sketch's normal, a hole clockwise, and a
/// frame that reverses the sketch's y reverses both.
fn oriented(curves: &[LoopCurve], frame: Frame, hole: bool) -> Loop {
    let reverse = hole != frame.flipped;
    let mut segs: Vec<Seg> = curves
        .iter()
        .enumerate()
        .map(|(from, curve)| seg(curve, from, frame, reverse))
        .collect();
    if reverse {
        segs.reverse();
        // Each curve now starts where it ended: its start vertex is the next one's as given.
        let ids: Vec<ElementId> = curves.iter().map(|c| c.start().clone()).collect();
        let m = curves.len();
        for (j, s) in segs.iter_mut().enumerate() {
            // Reversed, curve j is given curve m − 1 − j, starting at the start of given
            // curve m − j (its end as given).
            s.start_id = ids[(2 * m - j) % m].clone();
        }
    }
    let center = frame.of_sketch(loop_centre(curves));
    Loop { segs, center }
}

/// One given curve on `frame`, walked as given or `reversed`.
fn seg(curve: &LoopCurve, from: usize, frame: Frame, reversed: bool) -> Seg {
    let p = |q: Xy| frame.of_sketch(q);
    let start_id = curve.start().clone();
    let whole_circle = curve.ends.is_none();
    match curve.sent {
        Curve::Line { start, end } => {
            let (a, b) = (p(start), p(end));
            let s = if reversed { b } else { a };
            // Measured from the end with the lesser ID.
            let lesser_first = match &curve.ends {
                Some([x, y]) => x <= y,
                None => true,
            };
            let (from_pt, to_pt) = if lesser_first { (a, b) } else { (b, a) };
            Seg {
                start: s,
                start_id,
                from,
                whole_circle,
                shape: Shape::Line {
                    from: from_pt,
                    to: to_pt,
                },
            }
        }
        Curve::Arc {
            center,
            start,
            end,
            radius,
            start_angle,
            end_angle,
        } => {
            let (c, a, b) = (p(center), p(start), p(end));
            let (s, e) = if reversed { (b, a) } else { (a, b) };
            // The way it turns as the loop walks it (its angles' order), mirrored by a frame
            // that reverses the sketch's y and by walking it backwards: a concave arc stays
            // concave.
            let counter_clockwise = ((end_angle > start_angle) != frame.flipped) != reversed;
            let a0 = libm::atan2(s[1] - c[1], s[0] - c[0]);
            let mut span = libm::atan2(e[1] - c[1], e[0] - c[0]) - a0;
            if counter_clockwise {
                while span <= 0.0 {
                    span += std::f64::consts::TAU;
                }
            } else {
                while span >= 0.0 {
                    span -= std::f64::consts::TAU;
                }
            }
            Seg {
                start: s,
                start_id,
                from,
                whole_circle,
                shape: Shape::Arc {
                    center: c,
                    radius,
                    start_angle: a0,
                    span,
                },
            }
        }
        Curve::Circle { center, radius } => {
            let c = p(center);
            let s = [c[0] + radius, c[1]];
            Seg {
                start: s,
                start_id,
                from,
                whole_circle,
                shape: Shape::Arc {
                    center: c,
                    radius,
                    start_angle: 0.0,
                    span: std::f64::consts::TAU,
                },
            }
        }
    }
}

/// A loop's centre on its sketch, as OCCT's `PlaneOfWire` finds it: a lone circle's centre,
/// or its curves' centroid weighted by their lengths, summed in [`LoopCurve::key`]'s order.
pub fn loop_centre(curves: &[LoopCurve]) -> Xy {
    if let [only] = curves
        && let Curve::Circle { center, .. } = only.sent
    {
        return center;
    }
    let mut order: Vec<&LoopCurve> = curves.iter().collect();
    order.sort_by(|a, b| a.key().cmp(&b.key()));
    let (mut sum, mut length) = ([0.0, 0.0], 0.0);
    for curve in order {
        let (centroid, l) = match curve.sent {
            Curve::Line { start, end } => (
                [(start[0] + end[0]) / 2.0, (start[1] + end[1]) / 2.0],
                libm::hypot(end[0] - start[0], end[1] - start[1]),
            ),
            Curve::Arc {
                center,
                radius,
                start_angle,
                end_angle,
                ..
            } => {
                let turn = (end_angle - start_angle).abs();
                let middle = (start_angle + end_angle) / 2.0;
                let reach = radius * libm::sin(turn / 2.0) / (turn / 2.0);
                (
                    [
                        center[0] + reach * libm::cos(middle),
                        center[1] + reach * libm::sin(middle),
                    ],
                    radius * turn,
                )
            }
            Curve::Circle { center, radius } => (center, std::f64::consts::TAU * radius),
        };
        sum = [sum[0] + centroid[0] * l, sum[1] + centroid[1] * l];
        length += l;
    }
    if length > 0.0 {
        [sum[0] / length, sum[1] / length]
    } else {
        [0.0, 0.0]
    }
}

/// The walk of `segs` as they come.
fn identity_walk_of(segs: &[Seg]) -> Walk {
    Walk {
        points: segs.iter().map(|s| s.start).collect(),
        along: (0..segs.len()).collect(),
        vertex: (0..segs.len()).map(Some).collect(),
    }
}

fn identity_walk(l: &Loop) -> (Loop, Walk) {
    (l.clone(), identity_walk_of(&l.segs))
}

/// `walk` started `j` points on.
fn rotated(walk: &Walk, j: usize) -> Walk {
    let m = walk.points.len();
    Walk {
        points: (0..m).map(|k| walk.points[(j + k) % m]).collect(),
        along: (0..m).map(|k| walk.along[(j + k) % m]).collect(),
        vertex: (0..m).map(|k| walk.vertex[(j + k) % m]).collect(),
    }
}

/// A loop's walk as the faces request takes it: each piece from a column's point to the
/// next's along its curve, the way the curve turns (the walk counter-clockwise on the frame; a
/// hole's reversed, clockwise, from the same first point), and the given curve each piece is
/// of.
fn sent(looped: Option<&(Loop, Walk)>, hole: bool) -> (Vec<Curve>, Vec<usize>, Vec<Start>) {
    let Some((l, walk)) = looped else {
        return (Vec::new(), Vec::new(), Vec::new());
    };
    let m = walk.points.len();
    let mut curves = Vec::with_capacity(m);
    let mut from = Vec::with_capacity(m);
    for c in 0..m {
        let (a, b) = (walk.points[c], walk.points[(c + 1) % m]);
        let Some(seg) = l.segs.get(walk.along[c]) else {
            continue;
        };
        from.push(seg.from);
        curves.push(match seg.shape {
            Shape::Line { .. } => Curve::Line { start: a, end: b },
            Shape::Arc { center, radius, .. } if m == 1 => Curve::Circle { center, radius },
            Shape::Arc {
                center,
                radius,
                span,
                ..
            } => {
                let a0 = libm::atan2(a[1] - center[1], a[0] - center[0]);
                let mut a1 = libm::atan2(b[1] - center[1], b[0] - center[0]);
                if span > 0.0 {
                    while a1 <= a0 {
                        a1 += std::f64::consts::TAU;
                    }
                } else {
                    while a1 >= a0 {
                        a1 -= std::f64::consts::TAU;
                    }
                }
                Curve::Arc {
                    center,
                    start: a,
                    end: b,
                    radius,
                    start_angle: a0,
                    end_angle: a1,
                }
            }
        });
    }
    // The vertex a walk's point is, as a corner: a whole circle's own, or a point's.
    let corner = |c: usize| -> Option<Corner> {
        let seg = l.segs.get(walk.vertex.get(c).copied().flatten()?)?;
        Some(match l.segs.as_slice() {
            [only] if only.whole_circle => Corner::Circle(seg.start_id.clone()),
            _ => Corner::Point(seg.start_id.clone()),
        })
    };
    let start = |c: usize| Start {
        column: c,
        corner: corner(c),
    };
    if hole && m > 1 {
        // Clockwise from the same first point: the pieces in reverse, each reversed, so piece
        // c starts where walk piece m − 1 − c ends, at column m − c (0 for the first).
        let reversed: Vec<Curve> = (0..m)
            .map(|c| reverse(curves[(2 * m - c - 1) % m]))
            .collect();
        let from_reversed: Vec<usize> = (0..m).map(|c| from[(2 * m - c - 1) % m]).collect();
        let starts = (0..m).map(|c| start((m - c) % m)).collect();
        return (reversed, from_reversed, starts);
    }
    let starts = (0..m).map(start).collect();
    (curves, from, starts)
}

fn reverse(curve: Curve) -> Curve {
    match curve {
        Curve::Line { start, end } => Curve::Line {
            start: end,
            end: start,
        },
        Curve::Arc {
            center,
            start,
            end,
            radius,
            start_angle,
            end_angle,
        } => Curve::Arc {
            center,
            start: end,
            end: start,
            radius,
            start_angle: end_angle,
            end_angle: start_angle,
        },
        circle @ Curve::Circle { .. } => circle,
    }
}

const IDENTITY: Rotation = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// A walk whose sum ties the least, with what settles the tie.
struct Tied<'a> {
    /// The turn from the carried first point to the walk's start, counter-clockwise about the
    /// loft's direction, in (−π, π].
    twist: f64,
    /// The walk's start from its loop's centre.
    ray: Xyz,
    /// Its midsection's signed area ([`midsection`]).
    midsection: f64,
    /// Its start's ID.
    id: &'a ElementId,
    walk: Walk,
}

/// The walk a tie goes to: of the greatest twist and every walk whose start lies on its ray
/// ([`ONE_RAY`]), those whose midsection is the greatest to within [`TIE`] of `scale`, and of
/// them the walk from the least start ID. The IDs travel with the points, so the drawing's
/// order never decides; the greatest twist is itself taken from the least ID among twists
/// exactly alike, so it doesn't either.
fn settle(tied: Vec<Tied<'_>>, scale: f64) -> Option<Walk> {
    let lead = (0..tied.len()).max_by(|&i, &j| {
        tied[i]
            .twist
            .total_cmp(&tied[j].twist)
            .then_with(|| tied[j].id.cmp(tied[i].id))
    })?;
    let ray = tied[lead].ray;
    let on_ray: Vec<usize> = (0..tied.len())
        .filter(|&i| i == lead || one_ray(ray, tied[i].ray))
        .collect();
    let most = on_ray
        .iter()
        .map(|&i| tied[i].midsection)
        .fold(f64::NEG_INFINITY, f64::max);
    let chosen = on_ray
        .into_iter()
        .filter(|&i| most - tied[i].midsection <= TIE * scale)
        .min_by(|&i, &j| tied[i].id.cmp(tied[j].id))
        .unwrap_or(lead);
    tied.into_iter().nth(chosen).map(|t| t.walk)
}

/// Whether `a` and `b` point along one ray: a positive cosine and a sine within [`ONE_RAY`].
fn one_ray(a: Xyz, b: Xyz) -> bool {
    dot(a, b) > 0.0 && norm(cross(a, b)) <= ONE_RAY * norm(a) * norm(b)
}

/// The signed area, about `normal`, of the polygon through the midpoints of each carried
/// point and the walk's point it joins, taken about `centre`: the midsection of a ruled loft
/// between them, which a smooth loft's matching reads alike.
fn midsection(carried: &[Xyz], placed: &[Xyz], centre: Xyz, normal: Xyz) -> f64 {
    let mids: Vec<Xyz> = carried
        .iter()
        .zip(placed)
        .map(|(&c, &p)| add(sub(c, centre), sub(p, centre)).map(|x| x * 0.5))
        .collect();
    let m = mids.len();
    let twice: f64 = (0..m)
        .map(|k| dot(cross(mids[k], mids[(k + 1) % m]), normal))
        .sum();
    twice * 0.5
}

/// The carry from the unit normal `u` to the unit normal `v`. Where they lie opposite to
/// within [`OPPOSITE`] (a loft turning back), every half turn about an axis square to `u` is
/// about as least: the carry is the exact half turn about the axis the loft bends about
/// ([`bend_axis`]), then the least rotation taking −`u` to `v` (none where they're exactly
/// opposite), so it still takes `u` onto `v` exactly and the bound only picks the twist.
/// Otherwise it's the least rotation, about `u` × `v`.
fn least_rotation(u: Xyz, v: Xyz, bend: Xyz) -> Rotation {
    if dot(u, v) < 0.0 && norm(cross(u, v)) <= OPPOSITE {
        let half = half_turn(bend_axis(u, bend));
        return compose(turn(u.map(|c| 0.0 - c), v), half);
    }
    turn(u, v)
}

/// The axis a loft turning back at the unit normal `u` bends about, toward `bend` (where it
/// goes on to): `u` × `bend` normalized, or, with `bend` along `u` (to 1e-9 as a sine), the
/// axis square to `u` and to the first model axis whose component of `u` lies within 1e-9 of
/// the least, so rounding can't choose between two axes `u` lies alike along.
fn bend_axis(u: Xyz, bend: Xyz) -> Xyz {
    let toward = cross(u, bend);
    if norm(toward) > SQUARE * norm(bend) {
        return normalized(toward);
    }
    let least = u.iter().map(|c| c.abs()).fold(f64::INFINITY, f64::min);
    let first = (0..3).find(|&i| u[i].abs() <= least + SQUARE).unwrap_or(0);
    let mut e = [0.0; 3];
    e[first] = 1.0;
    normalized(cross(u, e))
}

/// The half turn about the unit `k`: 2kkᵀ − I.
fn half_turn(k: Xyz) -> Rotation {
    std::array::from_fn(|i| {
        std::array::from_fn(|j| 2.0 * k[i] * k[j] - if i == j { 1.0 } else { 0.0 })
    })
}

/// The least rotation taking the unit `u` to the unit `v`, about `u` × `v` (Rodrigues'
/// formula); none where they're parallel.
fn turn(u: Xyz, v: Xyz) -> Rotation {
    let axis = cross(u, v);
    let sin = norm(axis);
    // Parallel (opposite never comes here), or not a number.
    if sin <= 0.0 || sin.is_nan() {
        return IDENTITY;
    }
    let cos = dot(u, v);
    let k = axis.map(|c| c / sin);
    let t = 1.0 - cos;
    [
        [
            cos + t * k[0] * k[0],
            t * k[0] * k[1] - sin * k[2],
            t * k[0] * k[2] + sin * k[1],
        ],
        [
            t * k[1] * k[0] + sin * k[2],
            cos + t * k[1] * k[1],
            t * k[1] * k[2] - sin * k[0],
        ],
        [
            t * k[2] * k[0] - sin * k[1],
            t * k[2] * k[1] + sin * k[0],
            cos + t * k[2] * k[2],
        ],
    ]
}

fn apply(r: Rotation, v: Xyz) -> Xyz {
    std::array::from_fn(|i| r[i][0] * v[0] + r[i][1] * v[1] + r[i][2] * v[2])
}

fn compose(a: Rotation, b: Rotation) -> Rotation {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum()))
}

fn transpose(r: Rotation) -> Rotation {
    std::array::from_fn(|i| std::array::from_fn(|j| r[j][i]))
}

fn add(a: Xyz, b: Xyz) -> Xyz {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn square(v: Xyz) -> f64 {
    dot(v, v)
}

fn normalized(v: Xyz) -> Xyz {
    let length = norm(v);
    if length == 0.0 {
        v
    } else {
        v.map(|c| c / length)
    }
}

fn cross2(a: Xy, b: Xy) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};

    fn id(prefix: char, n: usize) -> ElementId {
        ElementId::new(&format!("{prefix}{n:07}")).unwrap()
    }

    /// The loop of lines through `points`, each point `p` numbered from `first`, each line
    /// `n` numbered alike, walked as given.
    fn polygon(points: &[Xy], first: usize) -> Vec<LoopCurve> {
        let m = points.len();
        (0..m)
            .map(|i| LoopCurve {
                id: id('n', first + i),
                ends: Some([id('p', first + i), id('p', first + (i + 1) % m)]),
                sent: Curve::Line {
                    start: points[i],
                    end: points[(i + 1) % m],
                },
            })
            .collect()
    }

    fn circle(center: Xy, radius: f64, n: usize) -> Vec<LoopCurve> {
        vec![LoopCurve {
            id: id('c', n),
            ends: None,
            sent: Curve::Circle { center, radius },
        }]
    }

    /// The corners of the square of circumradius `r` turned `turn` radians (a corner at
    /// `turn` + 45°), counter-clockwise.
    fn square(r: f64, turn: f64) -> Vec<Xy> {
        (0..4)
            .map(|k| {
                let a = turn + FRAC_PI_4 + PI / 2.0 * f64::from(k);
                [r * libm::cos(a), r * libm::sin(a)]
            })
            .collect()
    }

    fn level(z: f64) -> SketchPlane {
        SketchPlane::Face(FaceFrame {
            origin: [0.0, 0.0, z],
            x: [1.0, 0.0, 0.0],
            y: [0.0, 1.0, 0.0],
        })
    }

    fn face(plane: SketchPlane, outer: Vec<LoopCurve>) -> Section {
        Section::Face {
            plane,
            outer,
            hole: None,
        }
    }

    /// The outer loop sent for each face section.
    fn outers(matched: &[Matched]) -> Vec<Vec<Curve>> {
        matched
            .iter()
            .filter_map(|m| match m {
                Matched::Face { regions, .. } => Some(regions.regions[0].outer.clone()),
                Matched::Point(_) => None,
            })
            .collect()
    }

    fn start(curve: &Curve) -> Xy {
        match *curve {
            Curve::Line { start, .. } | Curve::Arc { start, .. } => start,
            Curve::Circle { center, radius } => [center[0] + radius, center[1]],
        }
    }

    /// L6: the square 10 turned `turn` radians at 0, and the circle r 5 at 20 (or the circle
    /// first): how many columns.
    fn l6_columns(turn: f64, circle_first: bool) -> usize {
        let square_section = face(level(0.0), polygon(&square(5.0 * 2f64.sqrt(), turn), 1));
        let circle_section = face(level(20.0), circle([0.0; 2], 5.0, 9));
        let sections = if circle_first {
            let Section::Face { outer, .. } = circle_section else {
                unreachable!()
            };
            let Section::Face { outer: sq, .. } = square_section else {
                unreachable!()
            };
            vec![face(level(0.0), outer), face(level(20.0), sq)]
        } else {
            vec![square_section, circle_section]
        };
        let matched = match_sections(&sections).unwrap();
        let counts: Vec<usize> = outers(&matched).iter().map(Vec::len).collect();
        assert!(counts.iter().all(|&c| c == counts[0]), "{counts:?}");
        counts[0]
    }

    #[test]
    fn a_loop_of_one_curve_with_ends_starts_at_its_point_and_a_whole_circle_at_its_own() {
        // Circles r 5 about Z at z 0 and 10, matched as `match_sections` takes any section:
        // each loop one curve, so one column, its vertex at angle 0. Given with ends (the
        // curve starting at a sketch point, p0000001 and p0000002), each starts at that
        // point, a corner `Point`; given with none (a whole circle), each at the circle's own
        // vertex, a corner `Circle` of the circle's ID.
        let with_ends = |n: usize| {
            vec![LoopCurve {
                id: id('c', n),
                ends: Some([id('p', n), id('p', n)]),
                sent: Curve::Circle {
                    center: [0.0, 0.0],
                    radius: 5.0,
                },
            }]
        };
        for (ends, corner) in [
            (true, Corner::Point as fn(ElementId) -> Corner),
            (false, Corner::Circle as fn(ElementId) -> Corner),
        ] {
            let looped = |n: usize| {
                if ends {
                    (with_ends(n), id('p', n))
                } else {
                    (circle([0.0; 2], 5.0, n), id('c', n))
                }
            };
            let ((low, low_id), (high, high_id)) = (looped(1), looped(2));
            let sections = vec![face(level(0.0), low), face(level(10.0), high)];
            let matched = match_sections(&sections).unwrap();
            for (m, own) in matched.iter().zip([low_id, high_id]) {
                let Matched::Face { outer_starts, .. } = m else {
                    panic!("{m:?}")
                };
                assert_eq!(
                    outer_starts,
                    &vec![Start {
                        column: 0,
                        corner: Some(corner(own)),
                    }],
                    "ends {ends}"
                );
            }
        }
    }

    #[test]
    fn columns_within_1e_7_on_any_loop_are_one() {
        // L6 turned 45° − ε: the corner at −ε lies by the circle's vertex at 0. On the circle
        // the two columns' points are 5ε apart, on the square about 10ε: one column while 5ε
        // is within 1e-7 (ε up to 2e-8), two past it, whichever section comes first.
        for circle_first in [false, true] {
            for (epsilon, columns) in [
                (0.0, 4),
                (1e-9, 4),
                (1.5e-8, 4),
                (1.9e-8, 4),
                (2.1e-8, 5),
                (3e-8, 5),
                (1e-7, 5),
                (39f64.to_radians() - FRAC_PI_4 + FRAC_PI_4, 5),
            ] {
                assert_eq!(
                    l6_columns(FRAC_PI_4 - epsilon, circle_first),
                    columns,
                    "ε {epsilon}, circle first {circle_first}"
                );
            }
        }
    }

    #[test]
    fn a_tie_within_1e_9_of_the_scale_twists_counter_clockwise() {
        // L7: the square to the same square turned 45° + δ, 20 above. Its first corner, (5, 5),
        // is matched 45° − δ clockwise, to (5√2, 0) turned δ, or 45° + δ counter-clockwise; the
        // sums differ by 400 · 2 sin 45° sin δ against a scale of 200, 2.83δ of it. At δ = 0
        // and 1e-10 rad they tie and the loft twists counter-clockwise; at 1e-9 and 1e-6
        // the nearer, clockwise, walk is taken, and at −1e-6 the nearer counter-clockwise.
        let r = 5.0 * 2f64.sqrt();
        for (delta, counter_clockwise) in [
            (0.0, true),
            (1e-10, true),
            (1e-9, false),
            (1e-6, false),
            (-1e-9, true),
            (-1e-6, true),
        ] {
            let turn = FRAC_PI_4 + delta;
            let sections = [
                face(level(0.0), polygon(&square(r, 0.0), 1)),
                face(level(20.0), polygon(&square(r, turn), 5)),
            ];
            let matched = match_sections(&sections).unwrap();
            let loops = outers(&matched);
            let first = start(&loops[0][0]);
            assert!((first[0] - 5.0).abs() < 1e-12 && (first[1] - 5.0).abs() < 1e-12);
            let corner = if counter_clockwise { PI / 2.0 } else { 0.0 };
            let want = [r * libm::cos(corner + delta), r * libm::sin(corner + delta)];
            let got = start(&loops[1][0]);
            assert!(
                (got[0] - want[0]).abs() < 1e-9 && (got[1] - want[1]).abs() < 1e-9,
                "δ {delta}: {got:?}, want {want:?}"
            );
        }
    }

    #[test]
    fn the_matching_is_the_same_from_every_walk_start() {
        // The square at 39° and 10° to the circle, and squares to the square turned 45°, each
        // loop given from each of its starts: the same request each time, bit for bit.
        let r = 5.0 * 2f64.sqrt();
        for (turn, other) in [
            (39f64.to_radians(), circle([0.0; 2], 5.0, 9)),
            (10f64.to_radians(), circle([0.0; 2], 5.0, 9)),
            (0.0, polygon(&square(r, FRAC_PI_4), 5)),
        ] {
            let base = polygon(&square(r, turn), 1);
            let mut seen = None;
            for j in 0..4 {
                let mut walked = base.clone();
                walked.rotate_left(j);
                let mut matched =
                    match_sections(&[face(level(0.0), walked), face(level(20.0), other.clone())])
                        .unwrap();
                // Each sent curve's source, as numbered in the loop as first given.
                if let Matched::Face { outer_from, .. } = &mut matched[0] {
                    for from in outer_from.iter_mut() {
                        *from = (*from + j) % 4;
                    }
                }
                match &seen {
                    None => seen = Some(matched),
                    Some(first) => assert_eq!(&matched, first, "start {j}"),
                }
            }
        }
    }

    #[test]
    fn a_reversed_plane_is_sent_on_a_frame_along_the_loft() {
        // The square's second section on the plane z = 20 with its normal down (x reversed):
        // sent on a frame whose normal is up, its walk counter-clockwise there.
        let r = 5.0 * 2f64.sqrt();
        let down = SketchPlane::Face(FaceFrame {
            origin: [0.0, 0.0, 20.0],
            x: [-1.0, 0.0, 0.0],
            y: [0.0, 1.0, 0.0],
        });
        let matched = match_sections(&[
            face(level(0.0), polygon(&square(r, 0.0), 1)),
            face(down, polygon(&square(2.0 * r, 0.0), 5)),
        ])
        .unwrap();
        let Matched::Face { regions, .. } = &matched[1] else {
            panic!()
        };
        assert_eq!(regions.plane.normal(), [0.0, 0.0, 1.0]);
        let loop_ = &regions.regions[0].outer;
        assert!(silico_protocol::loop_area(loop_, true) > 0.0);
        // Corner to corner: (5, 5) to the 20 square's (10, 10), in model space.
        let corner = regions.plane.place(start(&loop_[0]));
        assert!(
            (0..3).all(|k| (corner[k] - [10.0, 10.0, 20.0][k]).abs() < 1e-12),
            "{corner:?}"
        );
    }

    #[test]
    fn what_cant_be_matched_is_refused_naming_the_section() {
        let r = 5.0 * 2f64.sqrt();
        let square_at = |plane| face(plane, polygon(&square(r, 0.0), 1));
        // A section whose plane holds the loft's direction: XZ, centred above the first.
        let upright = SketchPlane::Face(FaceFrame {
            origin: [0.0, 0.0, 10.0],
            x: [1.0, 0.0, 0.0],
            y: [0.0, 0.0, 1.0],
        });
        assert_eq!(
            match_sections(&[square_at(level(0.0)), square_at(upright)]),
            Err(Refused::Section {
                section: 1,
                problem: Problem::PlaneHoldsDirection
            })
        );
        // Two sections centred alike.
        assert_eq!(
            match_sections(&[
                square_at(level(0.0)),
                face(level(0.0), circle([0.0; 2], 2.0, 9))
            ]),
            Err(Refused::Section {
                section: 1,
                problem: Problem::CentredOnNeighbour { hole: false }
            })
        );
        // A U 10 wide and 10 high, its walls 2 thick and its base 6, to the circle r 10: its
        // centre lies inside it, but the ray toward (1, 10) meets it three times.
        let u = polygon(
            &[
                [0.0, 0.0],
                [10.0, 0.0],
                [10.0, 10.0],
                [8.0, 10.0],
                [8.0, 6.0],
                [2.0, 6.0],
                [2.0, 10.0],
                [0.0, 10.0],
            ],
            1,
        );
        let centre = loop_centre(&u);
        let refused = match_sections(&[
            face(level(0.0), u),
            face(level(20.0), circle(centre, 10.0, 9)),
        ]);
        assert_eq!(
            refused,
            Err(Refused::Section {
                section: 0,
                problem: Problem::NotStarShaped { hole: false }
            })
        );
        // A notch: (3, 0) between (5, ±5e-9), the loop symmetric about the x axis, so its
        // centre lies on it, (c, 0) with c below 3: seen from there the three vertices lie
        // about 1e-9 rad apart, their columns' cuts on the circle r 10 about 1e-8 apart, one
        // column, and the loop's vertices in it refused.
        let close = polygon(
            &[
                [3.0, 0.0],
                [5.0, 5e-9],
                [0.0, 5.0],
                [-5.0, 0.0],
                [0.0, -5.0],
                [5.0, -5e-9],
            ],
            1,
        );
        assert!(loop_centre(&close)[0] < 3.0);
        let centre = loop_centre(&close);
        let refused = match_sections(&[
            face(level(0.0), close),
            face(level(20.0), circle(centre, 10.0, 9)),
        ]);
        assert_eq!(
            refused,
            Err(Refused::Section {
                section: 0,
                problem: Problem::VerticesInOneColumn { hole: false }
            })
        );
    }

    #[test]
    fn opposite_normals_turn_a_half_turn_about_the_axis_the_loft_bends_about() {
        let close = |a: Xyz, b: Xyz| (0..3).all(|k| (a[k] - b[k]).abs() < 1e-15);
        // Up, then on toward +x and down: a half turn about y, x to −x, y kept.
        let r = least_rotation([0.0, 0.0, 1.0], [0.0, 0.0, -1.0], [30.0, 0.0, -10.0]);
        assert!(close(apply(r, [1.0, 0.0, 0.0]), [-1.0, 0.0, 0.0]), "{r:?}");
        assert!(close(apply(r, [0.0, 1.0, 0.0]), [0.0, 1.0, 0.0]), "{r:?}");
        assert!(close(apply(r, [0.0, 0.0, 1.0]), [0.0, 0.0, -1.0]), "{r:?}");
        // On toward −y: about x, y to −y, x kept.
        let r = least_rotation([0.0, 0.0, 1.0], [0.0, 0.0, -1.0], [0.0, -4.0, 0.0]);
        assert!(close(apply(r, [1.0, 0.0, 0.0]), [1.0, 0.0, 0.0]), "{r:?}");
        assert!(close(apply(r, [0.0, 1.0, 0.0]), [0.0, -1.0, 0.0]), "{r:?}");
        // The bend along the normal: about the axis square to x and to y, the first model
        // axis x lies least along, so z: y to −y, z kept.
        let r = least_rotation([1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [-2.0, 0.0, 0.0]);
        assert!(close(apply(r, [1.0, 0.0, 0.0]), [-1.0, 0.0, 0.0]), "{r:?}");
        assert!(close(apply(r, [0.0, 1.0, 0.0]), [0.0, -1.0, 0.0]), "{r:?}");
        assert!(close(apply(r, [0.0, 0.0, 1.0]), [0.0, 0.0, 1.0]), "{r:?}");
        // Alike: no turn, whatever the bend.
        assert_eq!(
            least_rotation([0.0, 0.0, 1.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
            IDENTITY
        );
    }

    fn close(a: Xyz, b: Xyz) -> bool {
        (0..3).all(|k| (a[k] - b[k]).abs() < 1e-15)
    }

    const X: Xyz = [1.0, 0.0, 0.0];
    const Y: Xyz = [0.0, 1.0, 0.0];
    const Z: Xyz = [0.0, 0.0, 1.0];

    #[test]
    fn normals_opposite_to_within_1e_9_take_the_bends_half_turn_then_the_least_rest() {
        // z to (5e-10, 0, −1), a sine of 5e-10, the loft bending on toward +y: the half turn
        // about x (z × (0, 20, −10) is along −x), x kept, y and z reversed, then the least
        // rotation from −z to v, 5e-10 rad about −y: x to (1, 0, 5e-10), y kept. So y goes to
        // −y, and z exactly onto v. (The least rotation alone, about y, would keep y.)
        let v = [5e-10, 0.0, -1.0];
        let r = least_rotation(Z, v, [0.0, 20.0, -10.0]);
        assert!(close(apply(r, Y), [0.0, -1.0, 0.0]), "{r:?}");
        assert!(close(apply(r, X), [1.0, 0.0, 5e-10]), "{r:?}");
        assert!(close(apply(r, Z), v), "{r:?}");
    }

    #[test]
    fn the_bound_of_opposite_is_a_sine_of_1e_9_inclusive() {
        // The sine of z against (s, 0, −1) is s, 1e-9 exactly in f64 at the bound: up to it,
        // the bend's half turn about x (y to −y); past it, by 1e-6 or by the next double, the
        // least rotation about y (y kept).
        let above = f64::from_bits(1e-9_f64.to_bits() + 1);
        assert_eq!(norm(cross(Z, [1e-9, 0.0, -1.0])), 1e-9);
        assert!(norm(cross(Z, [above, 0.0, -1.0])) > 1e-9);
        for (s, y) in [
            (1e-10, [0.0, -1.0, 0.0]),
            (1e-9, [0.0, -1.0, 0.0]),
            (above, Y),
            (1e-6, Y),
        ] {
            let r = least_rotation(Z, [s, 0.0, -1.0], [0.0, 20.0, -10.0]);
            assert!(close(apply(r, Y), y), "sine {s}: {r:?}");
        }
    }

    #[test]
    fn a_frames_normal_is_unit_though_its_axes_miss_unit_by_the_checks_slack() {
        // x = (1 + 4ε, 0, 0) and y = (0, 1 + 4ε, 0), each 4ε (2⁻⁵⁰) long past 1, the most
        // `FaceFrame::check` allows. x × y = (0, 0, (1 + 4ε)²) = (0, 0, 1 + 8ε + 16ε²), 1 + 8ε as
        // rounded: 8ε off unit, and its square 16ε off. Its length divided out, 1 exactly.
        let long = 1.0 + 4.0 * f64::EPSILON;
        let (x, y) = ([long, 0.0, 0.0], [0.0, long, 0.0]);
        FaceFrame {
            origin: [0.0; 3],
            x,
            y,
        }
        .check()
        .unwrap();
        assert_eq!(cross(x, y), [0.0, 0.0, 1.0 + 8.0 * f64::EPSILON]);
        let n = Frame {
            origin: [0.0; 3],
            x,
            y,
            flipped: false,
        }
        .normal();
        assert!((norm(n) - 1.0).abs() <= 2.0 * f64::EPSILON, "{n:?}");
        assert_eq!(n, Z);
    }

    #[test]
    fn normals_alike_to_within_1e_9_take_the_least_rotation() {
        // z to (1e-10, 0, 1): alike, not opposite, so 1e-10 rad about y, y kept, whatever the
        // bend.
        let v = [1e-10, 0.0, 1.0];
        let r = least_rotation(Z, v, [0.0, 20.0, -10.0]);
        assert!(close(apply(r, Y), Y), "{r:?}");
        assert!(close(apply(r, X), [1.0, 0.0, -1e-10]), "{r:?}");
        assert!(close(apply(r, Z), v), "{r:?}");
    }

    #[test]
    fn a_bend_along_the_normal_turns_about_the_first_model_axis_it_lies_least_along_to_1e_9() {
        // u = (1e-17, 0, 1) lies along x and y alike to within 1e-9 (1e-17 against 0): the
        // first, x, so the axis is u × x, y: x to −x, y kept, as for u = z.
        let u = [1e-17, 0.0, 1.0];
        let r = least_rotation(u, u.map(|c| 0.0 - c), u.map(|c| -2.0 * c));
        assert!(close(apply(r, X), [-1.0, 0.0, 0.0]), "{r:?}");
        assert!(close(apply(r, Y), Y), "{r:?}");
        // At the bound: (1e-9, 0, 1) lies within 1e-9 of 0 along x, inclusive, so the same.
        let u = [1e-9, 0.0, 1.0];
        let r = least_rotation(u, u.map(|c| 0.0 - c), u.map(|c| -2.0 * c));
        assert!(close(apply(r, X), [-1.0, 0.0, 0.0]), "{r:?}");
        assert!(close(apply(r, Y), Y), "{r:?}");
    }

    #[test]
    fn a_bends_sine_is_against_its_own_length() {
        // z × (0, 3e-9, −5) is (−3e-9, 0, 0): a sine of 6e-10 against the bend's length 5,
        // within 1e-9, so along z, the fallback's axis y (x to −x, y kept).
        let r = least_rotation(Z, [0.0, 0.0, -1.0], [0.0, 3e-9, -5.0]);
        assert!(close(apply(r, X), [-1.0, 0.0, 0.0]), "{r:?}");
        assert!(close(apply(r, Y), Y), "{r:?}");
        // z × (0, 3e-10, −0.1) is (−3e-10, 0, 0): a sine of 3e-9 against 0.1, past 1e-9, so
        // toward it, about −x (x kept, y to −y).
        let r = least_rotation(Z, [0.0, 0.0, -1.0], [0.0, 3e-10, -0.1]);
        assert!(close(apply(r, X), X), "{r:?}");
        assert!(close(apply(r, Y), [0.0, -1.0, 0.0]), "{r:?}");
        // z × (0, 1e-8, −5) is (−1e-8, 0, 0): a sine of 2e-9 against 5 (the bound 5e-9 as a
        // length, not 2.5e-8 as its square), past 1e-9, so toward it, about −x.
        let r = least_rotation(Z, [0.0, 0.0, -1.0], [0.0, 1e-8, -5.0]);
        assert!(close(apply(r, X), X), "{r:?}");
        assert!(close(apply(r, Y), [0.0, -1.0, 0.0]), "{r:?}");
    }

    #[test]
    fn a_bend_whose_sine_against_the_normal_is_1e_9_counts_as_along_it() {
        // z × (0, 1e-9, −1) is (−1e-9, 0, 0), exactly 1e-9 times the bend's length (1 as
        // rounded): along z, not toward it, so the fallback's axis, z × x = y (x to −x, y
        // kept), not the half turn about −x the bend would give (y to −y).
        let bend = [0.0, 1e-9, -1.0];
        assert_eq!(norm(cross(Z, bend)), SQUARE * norm(bend));
        let r = least_rotation(Z, [0.0, 0.0, -1.0], bend);
        assert!(close(apply(r, X), [-1.0, 0.0, 0.0]), "{r:?}");
        assert!(close(apply(r, Y), Y), "{r:?}");
    }

    #[test]
    fn a_section_whose_plane_holds_the_way_to_the_next_is_refused() {
        let r = 5.0 * 2f64.sqrt();
        // The plane x = `x`, its normal +x, its sketch's y the model's z.
        let side = |x: f64, z: f64| {
            SketchPlane::Face(FaceFrame {
                origin: [x, 0.0, z],
                x: [0.0, 1.0, 0.0],
                y: [0.0, 0.0, 1.0],
            })
        };
        // The square on z = 0, then the square on x = 20 centred at (20, 0, 0): from the first
        // toward the second the loft runs along +x, which the first's plane holds, though the
        // second's normal runs along it. The first is refused.
        assert_eq!(
            match_sections(&[
                face(level(0.0), polygon(&square(r, 0.0), 1)),
                face(side(20.0, 0.0), polygon(&square(r, 0.0), 5)),
            ]),
            Err(Refused::Section {
                section: 0,
                problem: Problem::PlaneHoldsDirection
            })
        );
        // Up 10 from the first to the second, then on along +x to the third, on x = 20 at
        // z = 10: the middle section's plane holds the way on from it, though not the way to it.
        assert_eq!(
            match_sections(&[
                face(level(0.0), polygon(&square(r, 0.0), 1)),
                face(level(10.0), polygon(&square(r, 0.0), 5)),
                face(side(20.0, 10.0), polygon(&square(r, 0.0), 9)),
            ]),
            Err(Refused::Section {
                section: 1,
                problem: Problem::PlaneHoldsDirection
            })
        );
    }

    #[test]
    fn a_loft_turning_back_carries_the_loop_by_the_half_turn_toward_the_section_after() {
        // The 4 by 2 rectangle on z = 0, the same on z = 10, then a point at (0, 20, 0): up,
        // then back down toward +y. The second section's frame is reversed (its normal −z),
        // so the normals are opposite and the carry is the half turn about the axis the loft
        // bends about, x (z × (0, 20, −10) is along −x): (x, y, z) to (x, −y, −z). The first
        // walk, from its least start ID's corner (2, 1), is carried to (2, −1), which the
        // second loop has: its walk starts there, every corner carried onto one of its own.
        // (A half turn about y, as for a bend along x, would start it at (−2, 1).)
        let corners = [[2.0, 1.0], [-2.0, 1.0], [-2.0, -1.0], [2.0, -1.0]];
        let matched = match_sections(&[
            face(level(0.0), polygon(&corners, 1)),
            face(level(10.0), polygon(&corners, 5)),
            Section::Point([0.0, 20.0, 0.0]),
        ])
        .unwrap();
        let Matched::Face { regions, .. } = &matched[0] else {
            panic!("{matched:?}")
        };
        assert_eq!(
            regions.plane.place(start(&regions.regions[0].outer[0])),
            [2.0, 1.0, 0.0]
        );
        let Matched::Face { regions, .. } = &matched[1] else {
            panic!("{matched:?}")
        };
        assert_eq!(regions.plane.normal(), [0.0, 0.0, -1.0]);
        let walk: Vec<Xyz> = regions.regions[0]
            .outer
            .iter()
            .map(|c| regions.plane.place(start(c)))
            .collect();
        assert_eq!(
            walk,
            [
                [2.0, -1.0, 10.0],
                [-2.0, -1.0, 10.0],
                [-2.0, 1.0, 10.0],
                [2.0, 1.0, 10.0]
            ]
        );
        assert_eq!(matched[2], Matched::Point([0.0, 20.0, 0.0]));
    }

    #[test]
    fn a_walk_exactly_1e_9_of_the_scale_from_the_nearest_ties_with_it() {
        // Every value here is exact in binary, so the sums are too. The first loop is the
        // rectangle of half-sides a = 32 · 1199 and b = 32 · 718, from (a, b): 1199² + 718² =
        // 5⁹, so its scale, Σ |corner|², is 4 · 1024 · 5⁹ = 8e9, and 1e-9 of it 8. The second is
        // the parallelogram e, f, −e, −f, e = (615, 1027) / 32, f = (615, 1925) / 32, 100 above
        // it. With c = (a, b) and d = (−a, b), the walk from e sums Σ|c|² + Σ|w|² − 4(c·e + d·f)
        // and the walk from f the same − 4(c·f − d·e): the walk from f exceeds the walk from e
        // by 8(b e₁ − a f₀) = 8(718 · 1027 − 1199 · 615) = 8 · 1 = 8, exactly 1e-9 of the
        // scale; the walks from −e and −f are far off. So the two tie, and the tie goes to the
        // walk whose first point lies farther counter-clockwise about the loft from (a, b): f
        // (at 0.72 rad from it; e at 0.49).
        let (a, b) = (32.0 * 1199.0, 32.0 * 718.0);
        let first = polygon(&[[a, b], [-a, b], [-a, -b], [a, -b]], 1);
        let e = [615.0 / 32.0, 1027.0 / 32.0];
        let f = [615.0 / 32.0, 1925.0 / 32.0];
        let second = polygon(&[e, f, [-e[0], -e[1]], [-f[0], -f[1]]], 5);
        // Each loop centred on the origin exactly: its opposite sides' terms cancel exactly
        // (the parallelogram's sides 898 / 32 and 3,198 / 32 long, 1,230² + 2,952² = 3,198²).
        assert_eq!(loop_centre(&first), [0.0, 0.0]);
        assert_eq!(loop_centre(&second), [0.0, 0.0]);
        let matched =
            match_sections(&[face(level(0.0), first), face(level(100.0), second)]).unwrap();
        let loops = outers(&matched);
        assert_eq!(start(&loops[0][0]), [a, b]);
        assert_eq!(start(&loops[1][0]), f);
    }

    /// The loop of lines through `points`, point k numbered `ids[k]` and the line from it
    /// numbered alike, drawn from point `from` on: each ID travels with its point.
    fn drawn(points: &[Xy], ids: &[usize], from: usize) -> Vec<LoopCurve> {
        let m = points.len();
        let mut curves: Vec<LoopCurve> = (0..m)
            .map(|k| LoopCurve {
                id: id('n', ids[k]),
                ends: Some([id('p', ids[k]), id('p', ids[(k + 1) % m])]),
                sent: Curve::Line {
                    start: points[k],
                    end: points[(k + 1) % m],
                },
            })
            .collect();
        curves.rotate_left(from);
        curves
    }

    #[test]
    fn twists_alike_go_to_the_greater_midsection_however_the_loop_is_drawn() {
        // The first loop, (0, 0), (−12, 5), (4, −7), (4, 3) (its sides 13, 20, 10, and 5 long),
        // is centred at (−9/4, 0), on the line y = 0 through its first point. The second, a
        // dart pointing along +x, T (10, 0), W1 (−6, 6), N (4, 0), W3 (−6, −6), is centred on
        // y = 0 left of N (its sides mirror each other). With a the first loop's points about
        // their centre, the walk from T exceeds the walk from N by −2(a0 − a2)·(T − N) − 2(a1 −
        // a3)·(W1 − W3) = −2(−4, 7)·(6, 0) − 2(−16, 2)·(0, 12) = 48 − 48 = 0: they tie (the walks
        // from W1 and W3 are 132 and 492 farther). The carried first point, T, and N all lie
        // along +x from the centre, so the two starts lie on one ray. The midsections: from T,
        // (5, 0), (−9, 5.5), (4, −3.5), (−1, −1.5), of area 17.5; from N, (2, 0), (−9, −0.5),
        // (7, −3.5), (−1, 4.5), of area 26.5. The walk goes to N's, the greater, though T's
        // start ID is the least, whichever corner the dart is drawn from, and so does every
        // curve sent.
        let first = drawn(
            &[[0.0, 0.0], [-12.0, 5.0], [4.0, -7.0], [4.0, 3.0]],
            &[1, 2, 3, 4],
            0,
        );
        assert_eq!(loop_centre(&first), [-2.25, 0.0]);
        let dart = [[10.0, 0.0], [-6.0, 6.0], [4.0, 0.0], [-6.0, -6.0]];
        let mut seen: Option<FaceRegions> = None;
        for from in 0..4 {
            let second = drawn(&dart, &[5, 6, 7, 8], from);
            assert_eq!(loop_centre(&second)[1], 0.0);
            let matched =
                match_sections(&[face(level(0.0), first.clone()), face(level(10.0), second)])
                    .unwrap();
            let Matched::Face { regions, .. } = &matched[1] else {
                panic!("{matched:?}")
            };
            assert_eq!(
                start(&regions.regions[0].outer[0]),
                [4.0, 0.0],
                "from {from}"
            );
            match &seen {
                None => seen = Some(regions.clone()),
                Some(seen) => assert_eq!(regions, seen, "from {from}"),
            }
        }
    }

    #[test]
    fn twists_alike_follow_the_midsection_under_either_deal_of_ids() {
        // The tie above with the dart's IDs dealt otherwise, its notch N's the least: the walk
        // still starts at N, (4, 0), from every corner, its midsection the greater.
        let first = drawn(
            &[[0.0, 0.0], [-12.0, 5.0], [4.0, -7.0], [4.0, 3.0]],
            &[1, 2, 3, 4],
            0,
        );
        let dart = [[10.0, 0.0], [-6.0, 6.0], [4.0, 0.0], [-6.0, -6.0]];
        for from in 0..4 {
            let second = drawn(&dart, &[7, 6, 5, 8], from);
            assert_eq!(loop_centre(&second)[1], 0.0);
            let matched =
                match_sections(&[face(level(0.0), first.clone()), face(level(10.0), second)])
                    .unwrap();
            let Matched::Face { regions, .. } = &matched[1] else {
                panic!("{matched:?}")
            };
            assert_eq!(
                start(&regions.regions[0].outer[0]),
                [4.0, 0.0],
                "from {from}"
            );
        }
    }

    #[test]
    fn twists_alike_on_a_reversed_frame_follow_the_midsection() {
        // The dart on a frame whose y runs down, so its loop is reversed to run counter-clockwise
        // about the loft's direction and each curve's start ID is the end it had as drawn: the
        // tie still goes to N's walk, the greater midsection, under either deal of the IDs, from
        // every corner.
        let first = drawn(
            &[[0.0, 0.0], [-12.0, 5.0], [4.0, -7.0], [4.0, 3.0]],
            &[1, 2, 3, 4],
            0,
        );
        let down = SketchPlane::Face(FaceFrame {
            origin: [0.0, 0.0, 10.0],
            x: [1.0, 0.0, 0.0],
            y: [0.0, -1.0, 0.0],
        });
        let dart = [[10.0, 0.0], [-6.0, 6.0], [4.0, 0.0], [-6.0, -6.0]];
        for (ids, want) in [([5, 6, 7, 8], [4.0, 0.0]), ([7, 6, 5, 8], [4.0, 0.0])] {
            for from in 0..4 {
                let second = drawn(&dart, &ids, from);
                let matched =
                    match_sections(&[face(level(0.0), first.clone()), face(down, second)]).unwrap();
                let Matched::Face { regions, .. } = &matched[1] else {
                    panic!("{matched:?}")
                };
                assert_eq!(
                    start(&regions.regions[0].outer[0]),
                    want,
                    "{ids:?} from {from}"
                );
            }
        }
    }

    /// The first loop of the dart's ties, numbered 1 to 4 from its first point.
    const KITE: [Xy; 4] = [[0.0, 0.0], [-12.0, 5.0], [4.0, -7.0], [4.0, 3.0]];
    /// The dart: T, W1, N, W3.
    const DART: [Xy; 4] = [[10.0, 0.0], [-6.0, 6.0], [4.0, 0.0], [-6.0, -6.0]];

    /// The start of the walk sent for the second of two face sections, `first` at z 0 and
    /// `second` at z 10.
    fn second_start(first: Vec<LoopCurve>, second: Vec<LoopCurve>) -> Xy {
        start_between(level(0.0), first, level(10.0), second)
    }

    /// The start of the walk sent for the second of two face sections, on the planes given.
    fn start_between(
        a: SketchPlane,
        first: Vec<LoopCurve>,
        b: SketchPlane,
        second: Vec<LoopCurve>,
    ) -> Xy {
        let matched = match_sections(&[face(a, first), face(b, second)]).unwrap();
        let Matched::Face { regions, .. } = &matched[1] else {
            panic!("{matched:?}")
        };
        start(&regions.regions[0].outer[0])
    }

    #[test]
    fn twists_alike_turned_off_the_axes_still_follow_the_midsection() {
        // The dart's loft turned about z and moved off the origin: as rounded, T's twist and
        // N's then differ, one way or the other as the turn falls (where they differed, the
        // greater twist took the walk, T's at some of these turns), but both starts lie on
        // one ray to within a rounding, so the midsection still decides: N's walk, at every
        // turn, under either deal of the IDs, from every corner.
        for turn in [0.3, 0.7, 1.1, 1.9, 2.6, 3.4, 4.2, 5.0, 5.8] {
            let (c, s) = (libm::cos(turn), libm::sin(turn));
            let place = |[x, y]: Xy| [c * x - s * y + 3.75, s * x + c * y - 1.5];
            let first = KITE.map(place);
            let dart = DART.map(place);
            for ids in [[5, 6, 7, 8], [7, 6, 5, 8]] {
                for from in 0..4 {
                    assert_eq!(
                        second_start(drawn(&first, &[1, 2, 3, 4], 0), drawn(&dart, &ids, from)),
                        dart[2],
                        "turn {turn}, {ids:?} from {from}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_start_off_the_ray_by_a_sine_within_1e_9_is_alike_and_past_it_isnt() {
        // N moved below the ray from the dart's centre through T, by a sine of about 1e-10 and
        // then 1e-8, and back along it so the two walks' sums stay tied (to within a quarter
        // of 1e-9 of the scale, 261.25: checked here). T's twist is then the greater. Within
        // 1e-9 the starts are alike and the midsection decides, N's, though T's twist is the
        // greater and T's ID the least; past it the twist decides, T's, though N's midsection
        // is the greater and N's ID the least.
        let first = drawn(&KITE, &[1, 2, 3, 4], 0);
        let cp = loop_centre(&first);
        let about = |p: Xy, c: Xy| [p[0] - c[0], p[1] - c[1], 0.0];
        let scale: f64 = KITE.iter().map(|&p| super::square(about(p, cp))).sum();
        assert_eq!(scale, 261.25);
        for (n, ids, sine, want) in [
            ([4.0 - 6.3e-10, -3.6e-10], [5, 6, 7, 8], 1e-10, 2),
            ([4.0 - 6.3e-8, -3.6e-8], [7, 6, 5, 8], 1e-8, 0),
        ] {
            let dart = [DART[0], DART[1], n, DART[3]];
            let cq = loop_centre(&drawn(&dart, &ids, 0));
            let (t, m) = (about(dart[0], cq), about(n, cq));
            let off = -cross(t, m)[2] / (norm(t) * norm(m));
            assert!(off > 0.9 * sine && off < 1.1 * sine, "{off}");
            let sum = |from: usize| -> f64 {
                (0..4)
                    .map(|k| {
                        super::square(sub(about(KITE[k], cp), about(dart[(k + from) % 4], cq)))
                    })
                    .sum()
            };
            assert!(
                (sum(0) - sum(2)).abs() <= 0.25 * TIE * scale,
                "{} {}",
                sum(0),
                sum(2)
            );
            for from in 0..4 {
                assert_eq!(
                    second_start(first.clone(), drawn(&dart, &ids, from)),
                    dart[want],
                    "{ids:?} from {from}"
                );
            }
        }
    }

    #[test]
    fn twists_and_midsections_alike_go_to_the_least_start_id() {
        // (0, −4), (2, 0), (0, 2), (−8, 0) to the dart: from T and from N the sums tie (the walks
        // from W1 and W3 are 288 and 24 farther), the starts lie on one ray, and the midsections
        // tie too, (5, −2), (−2, 3), (2, 1), (−7, −3) from T and (2, −2), (−2, −3), (5, 1),
        // (−7, 3) from N, both of area 16.5. So the least start ID decides, T's or N's as dealt,
        // from every corner.
        let first = drawn(
            &[[0.0, -4.0], [2.0, 0.0], [0.0, 2.0], [-8.0, 0.0]],
            &[1, 2, 3, 4],
            0,
        );
        for (ids, want) in [([5, 6, 7, 8], DART[0]), ([7, 6, 5, 8], DART[2])] {
            for from in 0..4 {
                assert_eq!(
                    second_start(first.clone(), drawn(&DART, &ids, from)),
                    want,
                    "{ids:?} from {from}"
                );
            }
        }
    }

    #[test]
    fn midsections_within_1e_9_of_the_scale_tie_and_past_it_dont() {
        // Two walks whose starts lie on one ray, the one from the greater ID with the greater
        // midsection, at the sum's scale 8e9, 1e-9 of which is 8 as rounded. Midsections 8
        // apart tie, so the least ID's walk; the next value past 8 apart doesn't, so the
        // greater midsection's.
        assert_eq!(TIE * 8e9, 8.0);
        let (one, two) = (id('p', 1), id('p', 2));
        let settled = |lesser: f64, greater: f64| {
            let walk = |x: f64| Walk {
                points: vec![[x, 0.0]],
                along: vec![0],
                vertex: vec![Some(0)],
            };
            settle(
                vec![
                    Tied {
                        twist: 0.0,
                        ray: X,
                        midsection: lesser,
                        id: &one,
                        walk: walk(1.0),
                    },
                    Tied {
                        twist: 0.0,
                        ray: [2.0, 0.0, 0.0],
                        midsection: greater,
                        id: &two,
                        walk: walk(2.0),
                    },
                ],
                8e9,
            )
            .map(|w| w.points[0])
        };
        assert_eq!(settled(100.0, 108.0), Some([1.0, 0.0]));
        assert_eq!(settled(100.0, 108.0_f64.next_up()), Some([2.0, 0.0]));
    }

    #[test]
    fn a_ray_is_one_with_a_sine_of_1e_9_and_a_positive_cosine() {
        // (1, 1e-9, 0) is 1 long as rounded, so its sine against x is 1e-9 exactly: one ray,
        // inclusive; the next value past it isn't, nor x's opposite, nor the centre itself.
        assert!(one_ray(X, [1.0, 1e-9, 0.0]));
        assert!(!one_ray(X, [1.0, 1e-9_f64.next_up(), 0.0]));
        assert!(!one_ray(X, [-1.0, 0.0, 0.0]));
        assert!(!one_ray(X, [0.0, 0.0, 0.0]));
    }

    #[test]
    fn midsections_within_the_band_tie_end_to_end() {
        // The tie of (0, −4), (2, 0), (0, 2), (−8, 0) to the dart, its first point moved by
        // (2t, 0) and its second by (0, −t). The walks from T and N differ in their sums by
        // −2[(p0 − p2)·(T − N) + (p1 − p3)·(W1 − W3)] = −2[(2t, −6)·(6, 0) + (10, −t)·(0, 12)]
        // = −2(12t − 12t) = 0, so they stay tied, and in their midsections by
        // ¼[(p0 − p2) × (W1 − W3) − (p1 − p3) × (T − N)] = ¼[24t − 6t] = 4.5t (at t = 1, 18.5
        // from T against 14 from N). With t half the band's width over 4.5, the midsections
        // tie and the least start ID decides; with twice it, the greater midsection, T's for
        // t > 0 and N's for t < 0, against the IDs. The band's scale is the moved loop's, as
        // the matching takes it, which t moves by less than a millionth. The same with the
        // dart moved 99 sideways, so the loft runs between centres (102.3, 0.64, 10) apart, its
        // cosine with the planes' normal about 0.1: the midsection is taken about the normal,
        // so nothing changes (taken about the loft's direction, it would shrink by that cosine,
        // twice the band's width to about a fifth of it, and the IDs would decide). And the
        // same with the dart on a plane tilted about x, its y (0, 0.1, √0.99): the carry from z
        // to its normal is the least turn about x, which takes Y onto its y, so the case is the
        // level one turned, and the midsection is taken about the later section's normal
        // (taken about the earlier's, it would shrink by the planes' cosine, about 0.1).
        let base: [Xy; 4] = [[0.0, -4.0], [2.0, 0.0], [0.0, 2.0], [-8.0, 0.0]];
        let scale_of = |points: &[Xy; 4]| -> f64 {
            let c = loop_centre(&drawn(points, &[1, 2, 3, 4], 0));
            points
                .iter()
                .map(|&p| super::square([p[0] - c[0], p[1] - c[1], 0.0]))
                .sum()
        };
        let scale = scale_of(&base);
        let sideways = SketchPlane::Face(FaceFrame {
            origin: [99.0, 0.0, 10.0],
            x: X,
            y: Y,
        });
        let tilted = SketchPlane::Face(FaceFrame {
            origin: [0.0, 0.0, 10.0],
            x: X,
            y: [0.0, 0.1, libm::sqrt(0.99)],
        });
        for second in [level(10.0), sideways, tilted] {
            for (factor, ids, want) in [
                (0.5, [7, 6, 5, 8], DART[2]),
                (0.5, [5, 6, 7, 8], DART[0]),
                (2.0, [7, 6, 5, 8], DART[0]),
                (-2.0, [5, 6, 7, 8], DART[2]),
            ] {
                let t = factor * TIE * scale / 4.5;
                let q: [Xy; 4] = [[2.0 * t, -4.0], [2.0, -t], [0.0, 2.0], [-8.0, 0.0]];
                assert!((scale_of(&q) - scale).abs() <= 1e-6 * scale);
                let first = drawn(&q, &[1, 2, 3, 4], 0);
                for from in 0..4 {
                    assert_eq!(
                        start_between(level(0.0), first.clone(), second, drawn(&DART, &ids, from)),
                        want,
                        "{second:?} {factor} {ids:?} from {from}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_tie_whose_greater_midsection_is_the_lesser_in_size() {
        // Two hexagons, the first (15, 12), (−9, −7), (−5, −7), (3, 0), (7, −5), (5, 4) (area
        // 45), the second T (13, 0), (0, 2), (−5, 4), N (4, 0), (−5, −4), (0, −2) (area 20).
        // The walks from T and N differ in their sums by −2 Σ p_k · (h_k − h_(k+3)), with
        // h_k − h_(k+3) = (9, 0), (5, 6), (−5, 6), (−9, 0), (−5, −6), (5, −6):
        // −2(135 − 87 − 17 − 27 − 5 + 1) = 0, so they tie (641.965399 each; the next walk,
        // from (−5, 4), is 156 farther). T and N lie on the x axis, the second's centre on it
        // (its loop is symmetric about it), so on one ray. Their midsections, through the
        // midpoints of p_k and the walk's k-th point: from T (14, 6), (−4.5, −2.5), (−5, −1.5),
        // (3.5, 0), (1, −4.5), (2.5, 1), of area −5.5; from N (9.5, 6), (−7, −5.5),
        // (−2.5, −4.5), (8, 0), (3.5, −1.5), (0, 4), of area 3.75. So N's, the greater, though
        // −5.5 is the larger in size and T's ID is the least under the first deal. (Between
        // quadrilaterals the sign never decides: the tied walks start two apart, so their
        // midsections sum to half the two loops' areas, and the greater is the larger.)
        let first = drawn(
            &[
                [15.0, 12.0],
                [-9.0, -7.0],
                [-5.0, -7.0],
                [3.0, 0.0],
                [7.0, -5.0],
                [5.0, 4.0],
            ],
            &[1, 2, 3, 4, 5, 6],
            0,
        );
        let hex: [Xy; 6] = [
            [13.0, 0.0],
            [0.0, 2.0],
            [-5.0, 4.0],
            [4.0, 0.0],
            [-5.0, -4.0],
            [0.0, -2.0],
        ];
        for ids in [[7, 8, 9, 10, 11, 12], [10, 8, 9, 7, 11, 12]] {
            for from in 0..6 {
                assert_eq!(
                    second_start(first.clone(), drawn(&hex, &ids, from)),
                    hex[3],
                    "{ids:?} from {from}"
                );
            }
        }
    }

    #[test]
    fn a_dart_lofted_down_takes_the_greater_midsection_about_its_own_normal() {
        // The dart's tie lofted along −z: each frame's y is reversed so its normal runs along
        // the loft, and the loft is the mirror in z = 0 of the one lofted up, so it matches
        // the mirror's way: N's walk, its midsection 26.5 about the frame's normal against
        // T's 17.5 (taken about +z, they'd be −26.5 and −17.5, and T's would win).
        let first = drawn(&KITE, &[1, 2, 3, 4], 0);
        for ids in [[5, 6, 7, 8], [7, 6, 5, 8]] {
            for from in 0..4 {
                assert_eq!(
                    start_between(
                        level(0.0),
                        first.clone(),
                        level(-10.0),
                        drawn(&DART, &ids, from)
                    ),
                    DART[2],
                    "{ids:?} from {from}"
                );
            }
        }
    }

    #[test]
    fn a_dart_lofted_along_y_from_xz_takes_the_greater_midsection() {
        // The dart's tie on the XZ plane (x along x, y along z, so its normal x × z is −y),
        // lofted 10 along +y: each frame's y is reversed so its normal runs along +y. A sketch
        // point (u, v) at level h lofted up sits at (u, v, h); here at (u, h, v): the swap of
        // y and z, a mirror, so it matches the mirror's way, N's walk, its midsection 26.5
        // about y against T's 17.5 (about z, both 0, and the least ID would decide).
        let on_xz = |y: f64| {
            SketchPlane::Face(FaceFrame {
                origin: [0.0, y, 0.0],
                x: [1.0, 0.0, 0.0],
                y: [0.0, 0.0, 1.0],
            })
        };
        let first = drawn(&KITE, &[1, 2, 3, 4], 0);
        for ids in [[5, 6, 7, 8], [7, 6, 5, 8]] {
            for from in 0..4 {
                assert_eq!(
                    start_between(
                        on_xz(0.0),
                        first.clone(),
                        on_xz(10.0),
                        drawn(&DART, &ids, from)
                    ),
                    DART[2],
                    "{ids:?} from {from}"
                );
            }
        }
    }

    /// Two tied walks for `settle`, from the walk with ID 1 and the walk with ID 2, each
    /// (twist, ray, midsection), at the scale 8e9: which one's start, 1 or 2.
    fn settled_of(one: (f64, Xyz, f64), two: (f64, Xyz, f64)) -> Option<f64> {
        let (a, b) = (id('p', 1), id('p', 2));
        settle(
            vec![
                Tied {
                    twist: one.0,
                    ray: one.1,
                    midsection: one.2,
                    id: &a,
                    walk: Walk {
                        points: vec![[1.0, 0.0]],
                        along: vec![0],
                        vertex: vec![Some(0)],
                    },
                },
                Tied {
                    twist: two.0,
                    ray: two.1,
                    midsection: two.2,
                    id: &b,
                    walk: Walk {
                        points: vec![[2.0, 0.0]],
                        along: vec![0],
                        vertex: vec![Some(0)],
                    },
                },
            ],
            8e9,
        )
        .map(|w| w.points[0][0])
    }

    #[test]
    fn twists_of_pi_and_minus_pi_lie_on_one_ray() {
        // Starts along −x from the centre twist π and −π (atan2's two signs of zero): on one
        // ray, so the greater midsection decides, the walk from ID 2, though π is the greater
        // twist.
        assert_eq!(
            settled_of((PI, [-1.0, 0.0, 0.0], 10.0), (-PI, [-2.0, 0.0, 0.0], 20.0)),
            Some(2.0)
        );
    }

    #[test]
    fn the_greater_midsection_is_the_greater_signed() {
        // Midsections −10 and 5 on one ray: 5 is the greater, though −10 is the larger.
        assert_eq!(settled_of((0.0, X, -10.0), (0.0, X, 5.0)), Some(2.0));
        // A loop walked clockwise about the normal has a negative midsection: the square
        // (1, 0), (0, −1), (−1, 0), (0, 1), of area 2, joined to itself, about z is −2, and
        // about −z 2.
        let square: Vec<Xyz> = vec![X, [0.0, -1.0, 0.0], [-1.0, 0.0, 0.0], Y];
        assert_eq!(midsection(&square, &square, [0.0; 3], Z), -2.0);
        assert_eq!(
            midsection(&square, &square, [0.0; 3], [0.0, 0.0, -1.0]),
            2.0
        );
    }

    #[test]
    fn a_loft_turning_back_between_frames_turned_in_their_plane_takes_the_bend_half_turn() {
        // The turn back above on an oblique plane: x (8/17, 15/17, 0) and y (−(15/17)(12/13),
        // (8/17)(12/13), 5/13), its normal n = x × y; the rectangle there, the same rectangle 10
        // along n on a frame turned in the plane by the angle whose cosine is 8/17 and sine
        // 15/17, and a point 20 along y. As rounded, the two frames' unit normals (the second's
        // reversed along the loft) miss opposite by a sine of about 6e-17, within 1e-9, so the
        // carry is the half turn about the axis the loft bends about toward the point, x: (p, q)
        // in the first frame to (p, −q). (The least rotation about their cross product, which
        // rounding points along y, would take (p, q) to (−p, q).) So the second walk starts at
        // the first's (2, 1) carried, 2x − y from its centre, and runs on round the corners
        // likewise.
        let (ca, sa) = (8.0 / 17.0, 15.0 / 17.0);
        let (cb, sb) = (12.0 / 13.0, 5.0 / 13.0);
        let (ct, st) = (8.0 / 17.0, 15.0 / 17.0);
        let x = [ca, sa, 0.0];
        let y = [0.0 - sa * cb, ca * cb, sb];
        let n = cross(x, y);
        let first = SketchPlane::Face(FaceFrame {
            origin: [0.0; 3],
            x,
            y,
        });
        let origin = n.map(|k| 10.0 * k);
        let turned = SketchPlane::Face(FaceFrame {
            origin,
            x: std::array::from_fn(|k| ct * x[k] + st * y[k]),
            y: std::array::from_fn(|k| (0.0 - st) * x[k] + ct * y[k]),
        });
        // The normals as the matching takes them: not exactly opposite.
        let normal = |plane: SketchPlane, flipped: bool| {
            Frame {
                origin: plane.origin(),
                x: plane.x_axis(),
                y: if flipped {
                    plane.y_axis().map(|c| 0.0 - c)
                } else {
                    plane.y_axis()
                },
                flipped,
            }
            .normal()
        };
        let sine = norm(cross(normal(first, false), normal(turned, true)));
        assert!(sine > 0.0 && sine <= OPPOSITE, "{sine}");
        // The corners (p, q) of the first frame, in the turned one.
        let corners = [[2.0, 1.0], [-2.0, 1.0], [-2.0, -1.0], [2.0, -1.0]];
        let turned_corners: Vec<Xy> = corners
            .iter()
            .map(|&[p, q]| [p * ct + q * st, q * ct - p * st])
            .collect();
        let matched = match_sections(&[
            face(first, polygon(&corners, 1)),
            face(turned, polygon(&turned_corners, 5)),
            Section::Point(y.map(|k| 20.0 * k)),
        ])
        .unwrap();
        let Matched::Face { regions, .. } = &matched[1] else {
            panic!("{matched:?}")
        };
        let walk: Vec<Xyz> = regions.regions[0]
            .outer
            .iter()
            .map(|curve| regions.plane.place(start(curve)))
            .collect();
        for (got, [p, q]) in walk
            .iter()
            .zip([[2.0, -1.0], [-2.0, -1.0], [-2.0, 1.0], [2.0, 1.0]])
        {
            let want: Xyz = std::array::from_fn(|k| origin[k] + p * x[k] + q * y[k]);
            assert!(
                (0..3).all(|k| (got[k] - want[k]).abs() < 1e-12),
                "{walk:?}, want {want:?} first"
            );
        }
    }

    #[test]
    fn a_vertex_at_angle_0_cuts_the_other_loops_on_the_ray_along_x_exactly() {
        // The diamond with a corner at (10, 0), then the triangle (5, −5), (5, 5), (−10, 0) 20
        // above it, centred on the x axis (its sides from (−10, 0) mirror each other): the
        // loops are cut, and the ray from the triangle's centre through the diamond's corner,
        // along +x exactly, meets the triangle's side x = 5 at (5, 0).
        let diamond = polygon(&[[10.0, 0.0], [0.0, 10.0], [-10.0, 0.0], [0.0, -10.0]], 1);
        let triangle = polygon(&[[5.0, -5.0], [5.0, 5.0], [-10.0, 0.0]], 5);
        assert_eq!(loop_centre(&triangle)[1], 0.0);
        let matched =
            match_sections(&[face(level(0.0), diamond), face(level(20.0), triangle)]).unwrap();
        let loops = outers(&matched);
        assert_eq!(loops[0].len(), 6);
        // Each walked from the column of the diamond's least start ID, its corner (10, 0).
        assert_eq!(start(&loops[0][0]), [10.0, 0.0]);
        assert_eq!(start(&loops[1][0]), [5.0, 0.0]);
    }

    #[test]
    fn holes_and_points_centred_on_their_neighbours_are_refused() {
        // FreeCAD refuses each wire's loft whose neighbouring centres lie within 1e-7, holes
        // too: squares centred (0, −3, 0) on XY and (0, 0, 3) on XZ, each with a hole r 1 at
        // the origin.
        let upright = SketchPlane::Face(FaceFrame {
            origin: [0.0; 3],
            x: [1.0, 0.0, 0.0],
            y: [0.0, 0.0, 1.0],
        });
        let holed = |plane, outer: &[Xy], first| Section::Face {
            plane,
            outer: polygon(outer, first),
            hole: Some(circle([0.0, 0.0], 1.0, first + 8)),
        };
        let a = holed(
            level(0.0),
            &[[-5.0, -8.0], [5.0, -8.0], [5.0, 2.0], [-5.0, 2.0]],
            1,
        );
        let b = holed(
            upright,
            &[[-5.0, -2.0], [5.0, -2.0], [5.0, 8.0], [-5.0, 8.0]],
            11,
        );
        let refused = match_sections(&[a.clone(), b]).unwrap_err();
        assert_eq!(
            refused,
            Refused::Section {
                section: 1,
                problem: Problem::CentredOnNeighbour { hole: true }
            }
        );
        assert_eq!(
            refused.message(),
            "section 1's hole is centred where the section before it's hole is"
        );
        // The same hole 1e-7 off in y on XZ is z 1e-7 off: still refused; 2e-7, taken.
        for (off, taken) in [(1e-7, false), (2e-7, true)] {
            let b = Section::Face {
                plane: upright,
                outer: polygon(&[[-5.0, -2.0], [5.0, -2.0], [5.0, 8.0], [-5.0, 8.0]], 11),
                hole: Some(circle([0.0, off], 1.0, 19)),
            };
            assert_eq!(match_sections(&[a.clone(), b]).is_ok(), taken, "{off}");
        }
        // A point first, centred on the face after it, of three: refused as of two.
        let square = |z: f64, first| {
            face(
                level(z),
                polygon(&[[-5.0, -5.0], [5.0, -5.0], [5.0, 5.0], [-5.0, 5.0]], first),
            )
        };
        assert_eq!(
            match_sections(&[
                Section::Point([0.0, 0.0, 10.0]),
                square(10.0, 1),
                square(20.0, 11)
            ]),
            Err(Refused::Section {
                section: 1,
                problem: Problem::CentredOnNeighbour { hole: false }
            })
        );
        // And a point last centred on the face before it, of three.
        assert_eq!(
            match_sections(&[
                square(0.0, 1),
                square(10.0, 11),
                Section::Point([0.0, 0.0, 10.0])
            ]),
            Err(Refused::Section {
                section: 2,
                problem: Problem::CentredOnNeighbour { hole: false }
            })
        );
    }

    /// `p` in `plane`'s sketch coordinates, from the model.
    fn in_sketch(plane: &SketchPlane, p: Xyz) -> Xy {
        let v = sub(p, plane.origin());
        [dot(v, plane.x_axis()), dot(v, plane.y_axis())]
    }

    /// Whether `p` lies on `curve`, to 1e-9.
    fn on_curve(p: Xy, curve: &Curve) -> bool {
        match *curve {
            Curve::Line { start, end } => {
                let e = [end[0] - start[0], end[1] - start[1]];
                let w = [p[0] - start[0], p[1] - start[1]];
                let t = (w[0] * e[0] + w[1] * e[1]) / (e[0] * e[0] + e[1] * e[1]);
                let off = libm::hypot(w[0] - e[0] * t, w[1] - e[1] * t);
                off < 1e-9 && (-1e-9..=1.0 + 1e-9).contains(&t)
            }
            Curve::Circle { center, radius } => {
                (libm::hypot(p[0] - center[0], p[1] - center[1]) - radius).abs() < 1e-9
            }
            Curve::Arc {
                center,
                radius,
                start_angle,
                end_angle,
                ..
            } => {
                let at = libm::atan2(p[1] - center[1], p[0] - center[0]);
                let (low, high) = if start_angle < end_angle {
                    (start_angle, end_angle)
                } else {
                    (end_angle, start_angle)
                };
                let within = (-2..=2).any(|k| {
                    let a = at + std::f64::consts::TAU * f64::from(k);
                    a >= low - 1e-9 && a <= high + 1e-9
                });
                (libm::hypot(p[0] - center[0], p[1] - center[1]) - radius).abs() < 1e-9 && within
            }
        }
    }

    /// Each piece sent of `matched`'s face sections lies, both ends and its middle, on the
    /// drawn curve its `outer_from` or `hole_from` names.
    fn each_piece_on_its_curve(what: &str, sections: &[Section], matched: &[Matched]) {
        for (k, (section, m)) in sections.iter().zip(matched).enumerate() {
            let (
                Section::Face { plane, outer, hole },
                Matched::Face {
                    regions,
                    outer_from,
                    hole_from,
                    ..
                },
            ) = (section, m)
            else {
                continue;
            };
            let region = &regions.regions[0];
            let mut pairs = vec![(&region.outer, outer_from, outer)];
            if let (Some(sent), Some(drawn)) = (region.holes.first(), hole) {
                pairs.push((sent, hole_from, drawn));
            }
            for (sent, from, drawn) in pairs {
                assert_eq!(sent.len(), from.len(), "{what}: section {k}");
                for (i, piece) in sent.iter().enumerate() {
                    let curve = &drawn[from[i]].sent;
                    let points: Vec<Xy> = match *piece {
                        Curve::Line { start, end } => vec![
                            start,
                            end,
                            [(start[0] + end[0]) / 2.0, (start[1] + end[1]) / 2.0],
                        ],
                        Curve::Arc {
                            center,
                            start,
                            end,
                            radius,
                            start_angle,
                            end_angle,
                        } => {
                            let middle = (start_angle + end_angle) / 2.0;
                            vec![
                                start,
                                end,
                                [
                                    center[0] + radius * libm::cos(middle),
                                    center[1] + radius * libm::sin(middle),
                                ],
                            ]
                        }
                        Curve::Circle { center, radius } => {
                            vec![[center[0] + radius, center[1]]]
                        }
                    };
                    for p in points {
                        let at = in_sketch(plane, regions.plane.place(p));
                        assert!(
                            on_curve(at, curve),
                            "{what}: section {k} piece {i} {piece:?} named as from {curve:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn each_piece_sent_lies_on_the_drawn_curve_it_names() {
        let r = 5.0 * 2f64.sqrt();
        let hexagon: Vec<Xy> = (0..6)
            .map(|k| {
                let a = PI / 3.0 * f64::from(k);
                [6.0 * libm::cos(a), 6.0 * libm::sin(a)]
            })
            .collect();
        let down = SketchPlane::Face(FaceFrame {
            origin: [0.0, 0.0, 20.0],
            x: [-1.0, 0.0, 0.0],
            y: [0.0, 1.0, 0.0],
        });
        // A clockwise hole: a square of side 4 about the origin.
        let hole = |first| polygon(&[[2.0, 2.0], [2.0, -2.0], [-2.0, -2.0], [-2.0, 2.0]], first);
        let cases: Vec<(&str, Vec<Section>)> = vec![
            (
                "a triangle to a hexagon",
                vec![
                    face(
                        level(0.0),
                        polygon(&[[-5.0, -4.0], [5.0, -4.0], [0.0, 6.0]], 1),
                    ),
                    face(level(20.0), polygon(&hexagon, 11)),
                ],
            ),
            (
                "squares walked",
                vec![
                    face(level(0.0), polygon(&square(r, 0.0), 1)),
                    face(level(20.0), polygon(&square(r, 0.4), 5)),
                ],
            ),
            (
                "a square to a circle on a reversed plane",
                vec![
                    face(level(0.0), polygon(&square(r, 10f64.to_radians()), 1)),
                    face(down, circle([0.0; 2], 5.0, 9)),
                ],
            ),
            (
                "holes, square to circle",
                vec![
                    Section::Face {
                        plane: level(0.0),
                        outer: polygon(&square(2.0 * r, 0.0), 1),
                        hole: Some(hole(5)),
                    },
                    Section::Face {
                        plane: down,
                        outer: polygon(&square(2.0 * r, 0.0), 11),
                        hole: Some(circle([0.0; 2], 2.0, 19)),
                    },
                ],
            ),
        ];
        for (what, sections) in cases {
            let matched = match_sections(&sections).unwrap();
            each_piece_on_its_curve(what, &sections, &matched);
        }
    }

    #[test]
    fn holes_drawn_from_another_corner_are_sent_from_the_same_corner() {
        // A square 20 with a square hole of side 4, to the same 20 above, the second's hole
        // (and then its outer loop) drawn from each corner: every walk sent starts at the same
        // corner as the first section's, in model space, but 20 above.
        let outer = [[-10.0, -10.0], [10.0, -10.0], [10.0, 10.0], [-10.0, 10.0]];
        let hole = [[2.0, 2.0], [2.0, -2.0], [-2.0, -2.0], [-2.0, 2.0]];
        let from = |points: &[Xy], first: usize, start: usize| {
            let mut curves = polygon(points, first);
            curves.rotate_left(start);
            curves
        };
        let first_point = |m: &Matched, hole: bool| -> Xyz {
            let Matched::Face { regions, .. } = m else {
                panic!("a point")
            };
            let region = &regions.regions[0];
            let curves = if hole {
                &region.holes[0]
            } else {
                &region.outer
            };
            regions.plane.place(start(&curves[0]))
        };
        for j in 0..4 {
            for (outer_start, hole_start) in [(0, j), (j, 0)] {
                let sections = [
                    Section::Face {
                        plane: level(0.0),
                        outer: from(&outer, 1, 0),
                        hole: Some(from(&hole, 11, 0)),
                    },
                    Section::Face {
                        plane: level(20.0),
                        outer: from(&outer, 21, outer_start),
                        hole: Some(from(&hole, 31, hole_start)),
                    },
                ];
                let matched = match_sections(&sections).unwrap();
                for hole in [false, true] {
                    let (a, b) = (
                        first_point(&matched[0], hole),
                        first_point(&matched[1], hole),
                    );
                    assert_eq!(
                        [b[0], b[1], b[2] - 20.0],
                        a,
                        "outer from {outer_start}, hole from {hole_start}, hole {hole}"
                    );
                }
                each_piece_on_its_curve("holes", &sections, &matched);
            }
        }
    }

    /// The regular polygon of `m` corners on the circle `r` about the origin, the first at
    /// `turn`, counter-clockwise.
    fn regular(m: usize, r: f64, turn: f64) -> Vec<Xy> {
        (0..m)
            .map(|j| {
                let a = turn + std::f64::consts::TAU * j as f64 / m as f64;
                [r * libm::cos(a), r * libm::sin(a)]
            })
            .collect()
    }

    #[test]
    fn a_loops_two_vertices_in_one_column_are_refused_across_the_wrap_and_in_the_sweep() {
        // A notch whose two vertices (5, ±5e-9) lie about 1e-9 rad either side of angle 0,
        // to a diamond with a corner at 0: the vertex at −1e-9 rad sorts last, the one at
        // +1e-9 rad just after the diamond's corner, so the column the sweep ends on takes in
        // the first column, and the notch's two vertices meet in it.
        let diamond = polygon(&[[10.0, 0.0], [0.0, 10.0], [-10.0, 0.0], [0.0, -10.0]], 1);
        let notch = polygon(
            &[
                [5.0, 5e-9],
                [0.0, 5.0],
                [-5.0, 0.0],
                [0.0, -5.0],
                [5.0, -5e-9],
            ],
            11,
        );
        let refused = Err(Refused::Section {
            section: 1,
            problem: Problem::VerticesInOneColumn { hole: false },
        });
        assert_eq!(
            match_sections(&[face(level(0.0), diamond.clone()), face(level(20.0), notch)]),
            refused
        );
        // The same notch turned a quarter turn, its vertices either side of 90°, and the
        // diamond's corner there: the three in one column in the sweep, the notch's second
        // joined to a column the diamond's corner began.
        let turned = polygon(
            &[
                [-5e-9, 5.0],
                [-5.0, 0.0],
                [0.0, -5.0],
                [5.0, 0.0],
                [5e-9, 5.0],
            ],
            11,
        );
        assert_eq!(
            match_sections(&[face(level(0.0), diamond), face(level(20.0), turned)]),
            refused
        );
    }

    #[test]
    fn the_outer_loops_edges_count_against_the_holes_cut() {
        // Polygons of 4,000 sides r 10, walked: 8,000 edges. Their holes a 1,000-gon turned
        // 0.1 rad and a 999-gon turned 0.7 rad, r 2, clockwise, cut: at least 1,000 edges on
        // each before the cut, 10,000 in all, taken there; their 1,999 corners at least
        // 5.9e-6 mm apart, so each its own column, and the sweep refuses as soon as its
        // columns but the first pass 1,000: at least 8,000 + 1,001 · 2 = 10,002.
        let hole = |m: usize, turn: f64, first: usize| {
            let mut points = regular(m, 2.0, turn);
            points.reverse();
            polygon(&points, first)
        };
        let sections = [
            Section::Face {
                plane: level(0.0),
                outer: polygon(&regular(4000, 10.0, 0.0), 1),
                hole: Some(hole(1000, 0.1, 10_001)),
            },
            Section::Face {
                plane: level(20.0),
                outer: polygon(&regular(4000, 10.0, 0.0), 20_001),
                hole: Some(hole(999, 0.7, 30_001)),
            },
        ];
        assert_eq!(
            match_sections(&sections),
            Err(Refused::TooManyEdges { edges: 10_002 })
        );
    }

    #[test]
    fn a_cut_of_ten_thousand_edges_is_taken_and_one_of_more_refused() {
        // Two polygons r 10, one with a corner at 0 and one turned 0.3 rad, their corners at
        // least 1.1e-6 mm apart: each corner a column, two loops. 2,500 and 2,499 sides,
        // 4,999 columns, 9,998 edges, taken; 2,501 and 2,499, 10,000, the cap, taken; 2,501
        // and 2,500, 10,002, refused once the sweep is done.
        for (m, n, edges, taken) in [
            (2500, 2499, 9998, true),
            (2501, 2499, 10_000, true),
            (2501, 2500, 10_002, false),
        ] {
            let sections = [
                face(level(0.0), polygon(&regular(m, 10.0, 0.0), 1)),
                face(level(20.0), polygon(&regular(n, 10.0, 0.3), 10_001)),
            ];
            let matched = match_sections(&sections);
            if taken {
                let sent: usize = outers(&matched.unwrap()).iter().map(Vec::len).sum();
                assert_eq!(sent, edges, "{m}, {n}");
            } else {
                assert_eq!(matched, Err(Refused::TooManyEdges { edges }), "{m}, {n}");
            }
        }
    }

    #[test]
    fn a_cut_at_the_cap_once_the_wrap_joins_its_ends_is_taken() {
        // A 2,501-gon with a corner at 0 and a 2,500-gon with one at -1e-9 rad (1e-8 mm away
        // on a circle of r 10): 5,001 vertices' columns, 10,002 edges, until the wrap joins
        // the last to the first, 5,000 columns and 10,000 edges, the cap, taken.
        let sections = [
            face(level(0.0), polygon(&regular(2501, 10.0, 0.0), 1)),
            face(level(20.0), polygon(&regular(2500, 10.0, -1e-9), 10_001)),
        ];
        let sent: Vec<usize> = outers(&match_sections(&sections).unwrap())
            .iter()
            .map(Vec::len)
            .collect();
        assert_eq!(sent, vec![5000, 5000]);
    }

    #[test]
    fn the_cap_before_the_cut_counts_the_most_vertices_times_the_loops() {
        // A 6,000-gon and a triangle: the cut has a column at least for each of the
        // 6,000-gon's vertices, so 6,000 × 2 = 12,000 edges, refused before the cut (the sum
        // of the loops' vertices, 6,003, would let it through to the sweep's 10,002).
        let sections = [
            face(level(0.0), polygon(&regular(6000, 10.0, 0.0), 1)),
            face(level(20.0), polygon(&regular(3, 10.0, 0.3), 10_001)),
        ];
        assert_eq!(
            match_sections(&sections),
            Err(Refused::TooManyEdges { edges: 12_000 })
        );
    }

    #[test]
    fn three_vertices_each_near_the_one_before_are_one_column() {
        // Corners at 0, 6e-9 and 1.2e-8 rad on a square, a pentagon and a hexagon of r 10:
        // each pair of neighbours at most 10 · 6e-9 / sin 45° = 8.5e-8 mm apart (the
        // square's; the pentagon's 7.4e-8, the hexagon's 6.9e-8), within 1e-7, so one
        // column, though the first and third lie at least 1.2e-7 apart (the pentagon's). The hexagon's corner at 180° + 1.2e-8 joins the square's at 180°
        // too (on the pentagon, whose edge there is square to the rays, 8.09 · 1.2e-8 =
        // 9.7e-8): 4 + 5 + 6 - 2 - 1 = 12 columns.
        let sections = [
            face(level(0.0), polygon(&regular(4, 10.0, 0.0), 1)),
            face(level(20.0), polygon(&regular(5, 10.0, 6e-9), 101)),
            face(level(40.0), polygon(&regular(6, 10.0, 1.2e-8), 201)),
        ];
        let sent: Vec<usize> = outers(&match_sections(&sections).unwrap())
            .iter()
            .map(Vec::len)
            .collect();
        assert_eq!(sent, vec![12, 12, 12]);
    }

    #[test]
    fn a_loop_whose_first_curve_is_an_arc_a_ray_meets_before_others_isnt_star_shaped() {
        // A 20 × 20 square bitten at its right side by a circle of r 8 about (10, 0), drawn
        // from the bite's arc, the circle's left half: a ray from the loop's centre that cuts
        // that circle twice left of x = 10 meets the arc twice and then the square's side,
        // three times, so it isn't star-shaped, the arc's hits found first.
        let arc = LoopCurve {
            id: id('a', 1),
            ends: Some([id('p', 1), id('p', 2)]),
            sent: Curve::Arc {
                center: [10.0, 0.0],
                start: [10.0, -8.0],
                end: [10.0, 8.0],
                radius: 8.0,
                start_angle: -PI / 2.0,
                end_angle: -3.0 * PI / 2.0,
            },
        };
        let p = [
            [10.0, 8.0],
            [10.0, 10.0],
            [-10.0, 10.0],
            [-10.0, -10.0],
            [10.0, -10.0],
            [10.0, -8.0],
        ];
        let mut bitten = vec![arc];
        for i in 0..5 {
            bitten.push(LoopCurve {
                id: id('n', 2 + i),
                ends: Some([id('p', 2 + i), id('p', if i == 4 { 1 } else { 3 + i })]),
                sent: Curve::Line {
                    start: p[i],
                    end: p[i + 1],
                },
            });
        }
        let centre = loop_centre(&bitten);
        assert_eq!(
            match_sections(&[
                face(level(0.0), bitten),
                face(level(20.0), circle(centre, 10.0, 9)),
            ]),
            Err(Refused::Section {
                section: 0,
                problem: Problem::NotStarShaped { hole: false },
            })
        );
    }

    #[test]
    fn a_loops_centre_is_its_curves_centroid_by_length() {
        // A square's is its middle; a lone circle's its centre; a half disc of r 2 on the x
        // axis, its arc's centroid 2r/π out and its diameter's at the centre, weighted by
        // their lengths πr and 2r: (0, (2r/π · πr) / (πr + 2r)) = (0, 2r / (π + 2)).
        let r = 5.0 * 2f64.sqrt();
        let c = loop_centre(&polygon(&square(r, 0.3), 1));
        assert!(c[0].abs() < 1e-12 && c[1].abs() < 1e-12, "{c:?}");
        assert_eq!(loop_centre(&circle([3.0, -4.0], 2.0, 1)), [3.0, -4.0]);
        let half = vec![
            LoopCurve {
                id: id('n', 1),
                ends: Some([id('p', 1), id('p', 2)]),
                sent: Curve::Line {
                    start: [-2.0, 0.0],
                    end: [2.0, 0.0],
                },
            },
            LoopCurve {
                id: id('a', 2),
                ends: Some([id('p', 2), id('p', 1)]),
                sent: Curve::Arc {
                    center: [0.0, 0.0],
                    start: [2.0, 0.0],
                    end: [-2.0, 0.0],
                    radius: 2.0,
                    start_angle: 0.0,
                    end_angle: PI,
                },
            },
        ];
        let c = loop_centre(&half);
        assert!(c[0].abs() < 1e-12, "{c:?}");
        assert!((c[1] - 4.0 / (PI + 2.0)).abs() < 1e-12, "{c:?}");
    }

    /// Every place `each_hit` tells of, the ray from `o` along `d` against `shape` alone.
    fn met(shape: Shape, o: Xy, d: Xy) -> Vec<Xy> {
        let seg = Seg {
            start: [0.0, 0.0],
            start_id: id('p', 1),
            from: 0,
            whole_circle: false,
            shape,
        };
        let mut out = Vec::new();
        each_hit(&[seg], o, d, |p, _| {
            out.push(p);
            ControlFlow::Continue(())
        });
        out
    }

    #[test]
    fn a_line_all_but_along_the_ray_is_met_where_it_crosses_and_one_closer_to_it_is_passed() {
        // The ray from (−1, 0) along x, and a line from the origin to (1, k): the ray meets it
        // at the origin, at its start (along 0, t 1, both by hand), however small k is, until
        // the cross product of the ray's direction and the line, k itself, is below 1e-300,
        // where the line is taken as parallel and passed. At k = 1e-200, t's numerator and
        // denominator are both 1e-200: their quotient is 1, their product 0.
        for k in [1e-200, 1e-300] {
            let line = Shape::Line {
                from: [0.0, 0.0],
                to: [1.0, k],
            };
            assert_eq!(met(line, [-1.0, 0.0], [1.0, 0.0]), vec![[0.0, 0.0]], "{k}");
        }
        let line = Shape::Line {
            from: [0.0, 0.0],
            to: [1.0, 1e-301],
        };
        assert!(met(line, [-1.0, 0.0], [1.0, 0.0]).is_empty());
    }

    #[test]
    fn a_curve_through_the_rays_own_start_is_not_met_there() {
        // The ray from the origin along x, and the line from (0, −1) to (0, 1) through the
        // origin: t is 0 there (by hand: (0, −1) × (0, 2) over 2), not ahead of the ray.
        let line = Shape::Line {
            from: [0.0, -1.0],
            to: [0.0, 1.0],
        };
        assert!(met(line, [0.0, 0.0], [1.0, 0.0]).is_empty());
    }

    #[test]
    fn an_arc_the_ray_touches_is_met_at_the_touch_and_a_circle_it_misses_never() {
        // The circle r 1 about (0, 1) and the ray from (−1, 0) along x: b = −1, c = 1, so the
        // discriminant is exactly 0 and the ray touches it at the origin, a quarter turn from
        // its angle 0, once for each root.
        let circle = |center: Xy| Shape::Arc {
            center,
            radius: 1.0,
            start_angle: 0.0,
            span: std::f64::consts::TAU,
        };
        assert_eq!(
            met(circle([0.0, 1.0]), [-1.0, 0.0], [1.0, 0.0]),
            vec![[0.0, 0.0], [0.0, 0.0]]
        );
        // A circle the ray passes 9 from: no hit, not one where the root isn't a number.
        assert!(met(circle([10.0, 10.0]), [0.0, 0.0], [1.0, 0.0]).is_empty());
    }

    /// The ray from the origin at `angle`, as a unit direction.
    fn heading(angle: f64) -> Xy {
        [libm::cos(angle), libm::sin(angle)]
    }

    #[test]
    fn an_arc_is_met_within_its_span_and_1e_12_past_its_ends_either_way_it_turns() {
        // Rays from the centre of the circle r 1 about the origin meet it once, at their own
        // unit direction (t = 1: b = 0, c = −1, so the root is 1 exactly). The arc from 1 rad
        // turning 0.5 counter-clockwise, and the arc from 1.5 turning 0.5 clockwise, both
        // span 1 to 1.5 rad: each is met inside it, and within 1e-12 past either end, but not
        // 1e-11 past.
        let arcs = [
            Shape::Arc {
                center: [0.0, 0.0],
                radius: 1.0,
                start_angle: 1.0,
                span: 0.5,
            },
            Shape::Arc {
                center: [0.0, 0.0],
                radius: 1.0,
                start_angle: 1.5,
                span: -0.5,
            },
        ];
        for arc in arcs {
            for angle in [1.25, 1.0 - 5e-13, 1.5 + 5e-13] {
                let d = heading(angle);
                assert_eq!(met(arc, [0.0, 0.0], d), vec![d], "{arc:?} at {angle}");
            }
            for angle in [1.0 - 1e-11, 1.5 + 1e-11, 0.5, 2.0] {
                assert!(
                    met(arc, [0.0, 0.0], heading(angle)).is_empty(),
                    "{arc:?} at {angle}"
                );
            }
        }
    }

    #[test]
    fn an_arc_met_an_ulp_short_of_its_start_is_met_at_its_start() {
        // A ray whose angle, as atan2 gives it back, is below the arc's start 1 rad by less
        // than half an ulp of a turn (checked here): the angle round from the start, that
        // shortfall plus a turn, rounds to a turn exactly, which is the start, so the arc
        // from 1 rad turning 0.5 is met there.
        let d = heading(1.0_f64.next_down());
        let short = libm::atan2(d[1], d[0]) - 1.0;
        assert!(short < 0.0 && short + std::f64::consts::TAU == std::f64::consts::TAU);
        let arc = Shape::Arc {
            center: [0.0, 0.0],
            radius: 1.0,
            start_angle: 1.0,
            span: 0.5,
        };
        assert_eq!(met(arc, [0.0, 0.0], d), vec![d]);
    }

    /// The least distance from `o` to the segments of `shapes`.
    fn reach(shapes: &[Shape], o: Xy) -> f64 {
        let segs: Vec<Seg> = shapes
            .iter()
            .map(|&shape| Seg {
                start: [0.0, 0.0],
                start_id: id('p', 1),
                from: 0,
                whole_circle: false,
                shape,
            })
            .collect();
        least_reach(&segs, o)
    }

    #[test]
    fn a_loops_least_reach_is_its_nearest_curves_distance() {
        let line = Shape::Line {
            from: [1.0, 1.0],
            to: [5.0, 4.0],
        };
        let close = |a: f64, b: f64| (a - b).abs() <= 1e-12;
        // From (4, 0), the line (1, 1) to (5, 4) (direction (4, 3), length 5) is nearest at
        // 9/25 of the way, (2.44, 2.08): (1.56, −2.08) away, 2.6.
        assert!(close(reach(&[line], [4.0, 0.0]), 2.6));
        // Before its start, (−2, −3) is (−3, −4) from it, 5; past its end, (9, 7) is (4, 3)
        // past (5, 4), 5.
        assert!(close(reach(&[line], [-2.0, -3.0]), 5.0));
        assert!(close(reach(&[line], [9.0, 7.0]), 5.0));
        // A line of no length is its point: (4, 5) is (3, 4) from (1, 1).
        let point = Shape::Line {
            from: [1.0, 1.0],
            to: [1.0, 1.0],
        };
        assert!(close(reach(&[point], [4.0, 5.0]), 5.0));
        // An arc reaches as its circle: r 3 about (1, 2), from (4, 6) (5 from its centre) 2
        // outside, and from (1, 3) (1 from it) 2 inside.
        let arc = |center: Xy| Shape::Arc {
            center,
            radius: 3.0,
            start_angle: 0.0,
            span: 0.5,
        };
        assert!(close(reach(&[arc([1.0, 2.0])], [4.0, 6.0]), 2.0));
        assert!(close(reach(&[arc([1.0, 2.0])], [1.0, 3.0]), 2.0));
        // Of several, the least, whichever comes first: from (4, 0), the line 2.6 and the
        // circle r 3 about (4, 4) 1, or about (4, 10) 7.
        assert!(close(reach(&[line, arc([4.0, 4.0])], [4.0, 0.0]), 1.0));
        assert!(close(reach(&[arc([4.0, 4.0]), line], [4.0, 0.0]), 1.0));
        assert!(close(reach(&[arc([4.0, 10.0]), line], [4.0, 0.0]), 2.6));
    }

    #[test]
    fn a_reversed_loop_keeps_each_vertex_its_id() {
        // A square lofted down: its frame's y reversed, its loop walked the other way, each
        // curve starting where it ended as drawn. With its corners' IDs 3, 1, 4, 2 from
        // (0, 0), the first loop's walk starts from its least start ID, 1's corner, (10, 0),
        // from whichever corner it's drawn.
        let corners = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        for from in 0..4 {
            let first = drawn(&corners, &[3, 1, 4, 2], from);
            let second = drawn(&corners, &[5, 6, 7, 8], 0);
            let matched =
                match_sections(&[face(level(0.0), first), face(level(-10.0), second)]).unwrap();
            let Matched::Face { regions, .. } = &matched[0] else {
                panic!("{matched:?}")
            };
            assert_eq!(
                start(&regions.regions[0].outer[0]),
                [10.0, 0.0],
                "from {from}"
            );
        }
    }

    #[test]
    fn a_circles_vertex_is_at_angle_0() {
        // The circle r 5 about (1, 2), its ID the least, lofted to the square of side 10
        // about (1, 2): cut. The circle's one vertex is at angle 0, (6, 2); the ray from the
        // centre through it meets the square's side x = 6 at (6, 2). Both walks start in that
        // column, the circle's (the least start ID).
        let square = polygon(&[[-4.0, -3.0], [6.0, -3.0], [6.0, 7.0], [-4.0, 7.0]], 1);
        let matched = match_sections(&[
            face(level(0.0), circle([1.0, 2.0], 5.0, 1)),
            face(level(10.0), square),
        ])
        .unwrap();
        for loop_ in outers(&matched) {
            assert_eq!(start(&loop_[0]), [6.0, 2.0], "{loop_:?}");
        }
    }

    #[test]
    fn a_line_is_cut_from_its_lesser_ids_end_however_it_is_drawn() {
        // The line y = 1 between (1, 1), ID 1, and (−3, 1), ID 2, met by the ray from the
        // origin along (0.6, 0.8) at about (3/4, 1). Measured from (1, 1), along it
        // (1 · 0.8 − 1 · 0.6) / 3.2 and back 4 times that, the cut is (0.75, 1) as rounded;
        // measured from (−3, 1), the same arithmetic gives 0.7500000000000004 (worked in
        // Python's f64, which rounds as Rust's). Drawn either way, the line is cut from (1, 1).
        let frame = Frame {
            origin: [0.0; 3],
            x: X,
            y: Y,
            flipped: false,
        };
        let (lesser, greater) = ([1.0, 1.0], [-3.0, 1.0]);
        let d = [0.6, 0.8];
        for (a, b, ends) in [
            (lesser, greater, [id('p', 1), id('p', 2)]),
            (greater, lesser, [id('p', 2), id('p', 1)]),
        ] {
            let curve = LoopCurve {
                id: id('n', 1),
                ends: Some(ends),
                sent: Curve::Line { start: a, end: b },
            };
            let mut hits = Vec::new();
            each_hit(&[seg(&curve, 0, frame, false)], [0.0, 0.0], d, |p, _| {
                hits.push(p);
                ControlFlow::Continue(())
            });
            assert_eq!(hits, vec![[0.75, 1.0]], "drawn from {a:?}");
        }
        assert_eq!(
            met(
                Shape::Line {
                    from: greater,
                    to: lesser
                },
                [0.0, 0.0],
                d
            ),
            vec![[0.7500000000000004, 1.0]]
        );
    }

    #[test]
    fn a_loops_centre_weights_each_arc_at_its_own_centroid() {
        // The quarter disc of radius 2: (0, 0) to (2, 0), the arc about the origin from 0 to
        // π/2, and (0, 2) back to (0, 0). The lines' centroids are their midpoints, (1, 0)
        // and (0, 1), each 2 long; the arc's lies 2 sin(π/4)/(π/4) = 4√2/π from its centre,
        // at π/4, so at (4/π, 4/π), and it's π long. The centre is
        // (2 · 1 + π · 4/π) / (4 + π) = 6/(4 + π) in x, and alike in y.
        let quarter = vec![
            LoopCurve {
                id: id('n', 1),
                ends: Some([id('p', 1), id('p', 2)]),
                sent: Curve::Line {
                    start: [0.0, 0.0],
                    end: [2.0, 0.0],
                },
            },
            LoopCurve {
                id: id('n', 2),
                ends: Some([id('p', 2), id('p', 3)]),
                sent: Curve::Arc {
                    center: [0.0, 0.0],
                    start: [2.0, 0.0],
                    end: [0.0, 2.0],
                    radius: 2.0,
                    start_angle: 0.0,
                    end_angle: FRAC_PI_2,
                },
            },
            LoopCurve {
                id: id('n', 3),
                ends: Some([id('p', 3), id('p', 1)]),
                sent: Curve::Line {
                    start: [0.0, 2.0],
                    end: [0.0, 0.0],
                },
            },
        ];
        let want = 6.0 / (4.0 + PI);
        let c = loop_centre(&quarter);
        assert!(
            (c[0] - want).abs() <= 1e-12 && (c[1] - want).abs() <= 1e-12,
            "{c:?}"
        );
    }

    #[test]
    fn a_loops_centre_weights_each_circle_by_its_length() {
        // Circles r 1 about the origin and r 3 about (4, 0), as one loop's curves (no
        // profile's, but the centre's rule is for any): lengths 2π and 6π, so the centre is
        // (6π · 4)/(8π) = 3 along x. And no curves at all have no length: the origin.
        let two = [circle([0.0, 0.0], 1.0, 1), circle([4.0, 0.0], 3.0, 2)].concat();
        let c = loop_centre(&two);
        assert!((c[0] - 3.0).abs() <= 1e-12 && c[1] == 0.0, "{c:?}");
        assert_eq!(loop_centre(&[]), [0.0, 0.0]);
    }

    #[test]
    fn an_arc_turning_no_angle_or_a_turn_is_refused_naming_its_section_and_loop() {
        // `FaceRegions::check` refuses such an arc of every profile; the matching, which reads an
        // arc's way from its angles' order, refuses it too, whoever calls it. A unit square's
        // right side as an arc of radius 1 about (0, 0.5) whose angles are the given ones (its
        // ends aren't checked here, so only the angles decide).
        let with_arc = |start_angle: f64, end_angle: f64, first: usize| {
            let mut curves = polygon(&[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], first);
            curves[1].sent = Curve::Arc {
                center: [0.0, 0.5],
                start: [1.0, 0.0],
                end: [1.0, 1.0],
                radius: 1.0,
                start_angle,
                end_angle,
            };
            curves
        };
        let face = |z: f64, outer: Vec<LoopCurve>, hole: Option<Vec<LoopCurve>>| Section::Face {
            plane: level(z),
            outer,
            hole,
        };
        let square =
            |first: usize| polygon(&[[-5.0, -5.0], [5.0, -5.0], [5.0, 5.0], [-5.0, 5.0]], first);
        let tau = std::f64::consts::TAU;
        for (start, end) in [(0.5, 0.5), (0.0, tau), (0.0, -tau), (1.0, 1.0 - tau - 0.5)] {
            // In the second section's outer loop.
            let refused = match_sections(&[
                face(0.0, square(1), None),
                face(10.0, with_arc(start, end, 11), None),
            ]);
            assert_eq!(
                refused.unwrap_err(),
                Refused::Section {
                    section: 1,
                    problem: Problem::ArcSweep { hole: false }
                },
                "{start} {end}"
            );
            // In the first section's hole.
            let refused = match_sections(&[
                face(0.0, square(1), Some(with_arc(start, end, 21))),
                face(
                    10.0,
                    square(11),
                    Some(polygon(
                        &[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                        31,
                    )),
                ),
            ]);
            assert_eq!(
                refused.unwrap_err(),
                Refused::Section {
                    section: 0,
                    problem: Problem::ArcSweep { hole: true }
                },
                "{start} {end}"
            );
        }
        assert_eq!(
            Refused::Section {
                section: 1,
                problem: Problem::ArcSweep { hole: true }
            }
            .message(),
            "section 1's hole has an arc whose angles don't turn more than 0 and less than a turn, as an arc's must"
        );
    }

    #[test]
    fn a_frame_places_a_zero_of_either_sign_as_plus_zero() {
        // The origin's −0s and the point's: (−0) + (−0)(1) + (−0)(0) is −0 by IEEE 754's sums
        // of zeros, and + 0 makes it +0, as `SketchPlane::place` gives a zero of either sign
        // (silico_protocol's faces.rs), so a point's bits never hang on its zeros' signs.
        let frame = Frame {
            origin: [-0.0; 3],
            x: [1.0, 0.0, 0.0],
            y: [0.0, 1.0, 0.0],
            flipped: false,
        };
        assert_eq!(
            frame.place([-0.0, -0.0]).map(f64::to_bits),
            [0.0f64; 3].map(f64::to_bits)
        );
    }

    #[test]
    fn two_hits_of_a_ray_same_hit_apart_are_two() {
        // Lines x = 0 and x = 1e-9 from y −1 to 1, crossed by the ray from (−1, 0) along +x: at
        // (0, 0) and (1e-9, 0), 1e-9 apart, no closer than SAME_HIT, so two hits, each its line's.
        let line = |x: f64, n: usize| Seg {
            start: [x, -1.0],
            start_id: id('p', n),
            from: n,
            whole_circle: false,
            shape: Shape::Line {
                from: [x, -1.0],
                to: [x, 1.0],
            },
        };
        let segs = [line(0.0, 0), line(1e-9, 1)];
        assert_eq!(
            hits(&segs, [-1.0, 0.0], [1.0, 0.0]),
            vec![([0.0, 0.0], 0), ([1e-9, 0.0], 1)]
        );
        // Closer than SAME_HIT, one: the first.
        let segs = [line(0.0, 0), line(0.9e-9, 1)];
        assert_eq!(hits(&segs, [-1.0, 0.0], [1.0, 0.0]), vec![([0.0, 0.0], 0)]);
    }

    #[test]
    fn two_circles_of_the_least_radius_are_one_column_too() {
        // Circles r 1.5e-7 (above the 1e-7 a radius must pass) about Z at z 0 and 10: each loop
        // one curve, so one column at angle 0, as the circles r 5 of the test above. Their least
        // reach, 1.5e-7, times sin(π/2) (the gap round the turn, clamped), is a bound no more
        // than twice MERGE_DISTANCE, so the loop is asked and the last vertex found near the
        // first round the turn too; the one column is still one, never joined to itself.
        let sections = vec![
            face(level(0.0), circle([0.0; 2], 1.5e-7, 1)),
            face(level(10.0), circle([0.0; 2], 1.5e-7, 2)),
        ];
        let matched = match_sections(&sections).unwrap();
        assert_eq!(
            outers(&matched),
            vec![
                vec![Curve::Circle {
                    center: [0.0; 2],
                    radius: 1.5e-7
                }];
                2
            ]
        );
        for (m, own) in matched.iter().zip([id('c', 1), id('c', 2)]) {
            let Matched::Face { outer_starts, .. } = m else {
                panic!("{m:?}")
            };
            assert_eq!(
                outer_starts,
                &vec![Start {
                    column: 0,
                    corner: Some(Corner::Circle(own)),
                }]
            );
        }
    }

    #[test]
    fn a_ray_cuts_a_circle_on_it_though_the_first_frames_x_misses_unit() {
        // The diamond (5, 0), (0, 5), (−5, 0), (0, −5) at z 0 on a frame whose x is (1 + 4ε, 0,
        // 0), the most past unit `FaceFrame::check` allows; then circles r 5 about Z at z 10 and
        // 20, on frames turned a quarter and a half turn (x (0, 1, 0) and (−1, 0, 0)), so their
        // vertices fall in the diamond's columns at 90° and 180°. The column at 0° cuts each
        // circle where the first frame's x, carried onto its frame, meets it: (0, −5) on the
        // first circle's sketch and (−5, 0) on the second's, exactly, the ray's direction
        // (0, −(1 + 4ε)) or (−(1 + 4ε), 0) divided by its length.
        let long = 1.0 + 4.0 * f64::EPSILON;
        let frame = |z: f64, x: Xyz, y: Xyz| {
            SketchPlane::Face(FaceFrame {
                origin: [0.0, 0.0, z],
                x,
                y,
            })
        };
        let first = frame(0.0, [long, 0.0, 0.0], [0.0, 1.0, 0.0]);
        if let SketchPlane::Face(f) = first {
            f.check().unwrap();
        }
        let diamond = [[5.0, 0.0], [0.0, 5.0], [-5.0, 0.0], [0.0, -5.0]];
        let sections = vec![
            face(first, polygon(&diamond, 1)),
            face(
                frame(10.0, [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]),
                circle([0.0; 2], 5.0, 11),
            ),
            face(
                frame(20.0, [-1.0, 0.0, 0.0], [0.0, -1.0, 0.0]),
                circle([0.0; 2], 5.0, 21),
            ),
        ];
        let matched = match_sections(&sections).unwrap();
        let starts: Vec<Vec<Xy>> = outers(&matched)
            .iter()
            .map(|curves| curves.iter().map(start).collect())
            .collect();
        assert_eq!(starts[0].len(), 4, "{starts:?}");
        assert!(starts[1].contains(&[0.0, -5.0]), "{starts:?}");
        assert!(starts[2].contains(&[-5.0, 0.0]), "{starts:?}");
    }

    #[test]
    fn the_ray_between_two_columns_runs_halfway_round_from_the_first_to_the_next() {
        // By hand: from 1 rad to 3 rad, halfway is 2; from 3 rad round to 1 rad (the last
        // column to the first), the next lies a turn on, at 1 + 2π, so halfway is 2 + π; from
        // 1 rad to itself (one column) a whole turn round, 1 + π. Each to rounding (a few ε of
        // the angle), the mutants a turn or more away.
        let near = |got: f64, want: f64| (got - want).abs() <= 8.0 * f64::EPSILON * want.abs();
        assert_eq!(halfway(1.0, 3.0, 2), 2.0);
        assert!(
            near(halfway(3.0, 1.0, 2), 2.0 + PI),
            "{}",
            halfway(3.0, 1.0, 2)
        );
        assert!(
            near(halfway(1.0, 1.0, 1), 1.0 + PI),
            "{}",
            halfway(1.0, 1.0, 1)
        );
    }

    #[test]
    fn a_loop_is_asked_when_two_rays_lie_close_the_short_way_round_past_a_half_turn() {
        // A seeded search's case: a circle, here r 1e-6, and two D shapes (a chord closed by an
        // arc of about 355°, radius about 1.26e4 and 1e4) at z 10 and 20, on frames turned by
        // 1e-10 to 5e-4 rad: every vertex lies within 0.04 rad of angle 0. By hand, in the first plane, about each
        // loop's centre: the second D's ends at about 0.0230 (its line's end) and 2π − 0.0393,
        // the first D's at 0.0395 and 2π − 0.0369 (each turned 4.9e-4 by its frame), and the
        // circle's own vertex at 2π − 1.3e-10. In order: 0.0230 (section 2), 0.0395 (1),
        // 2π − 0.0393 (2), 2π − 0.0369 (1), 2π − 1.3e-10 (0).
        //
        // The design's rule: neighbouring vertices' columns are joined where their points lie
        // within MERGE_DISTANCE on any loop. On the circle, two rays θ apart meet it
        // 1e-6 · 2 sin(θ / 2) apart. 0.0230 and 0.0395 are 0.0165 apart, 1.65e-8 on the
        // circle: one column. 0.0395 and 2π − 0.0393 are 0.0788 apart the short way round,
        // 7.9e-8 on the circle, within 1e-7: joined too. But section 2's 2π − 0.0393 then
        // joins the column holding its 0.0230, so section 2 is refused, its two vertices in
        // one column. (Asking only the loops whose least reach times sin(min(the gap, a
        // quarter turn)) keeps two points within twice 1e-7, the gap taken the long way round,
        // 6.2 rad, asks none, the circle's 1e-6 past 2e-7, and section 1 was refused instead,
        // at the turn's end.)
        let circle_section = face(
            SketchPlane::Face(FaceFrame {
                origin: [0.0, 0.0, 0.0],
                x: [1.0, -1.3296107979775987e-10, 0.0],
                y: [1.3296107979775987e-10, 1.0, 0.0],
            }),
            circle([0.0; 2], 1e-6, 1),
        );
        let d =
            |z: f64, turn: [f64; 2], (a, b): (Xy, Xy), r: f64, (a0, a1): (f64, f64), n: usize| {
                face(
                    SketchPlane::Face(FaceFrame {
                        origin: [0.0, 0.0, z],
                        x: [turn[0], turn[1], 0.0],
                        y: [0.0 - turn[1], turn[0], 0.0],
                    }),
                    vec![
                        LoopCurve {
                            id: id('n', n),
                            ends: Some([id('p', n), id('p', n + 1)]),
                            sent: Curve::Line { start: a, end: b },
                        },
                        LoopCurve {
                            id: id('n', n + 2),
                            ends: Some([id('p', n + 1), id('p', n)]),
                            sent: Curve::Arc {
                                center: [0.0, 0.0],
                                start: b,
                                end: a,
                                radius: r,
                                start_angle: a0,
                                end_angle: a1,
                            },
                        },
                    ],
                )
            };
        let sections = vec![
            circle_section,
            d(
                10.0,
                [0.9999998779274272, 0.000494110443893602],
                (
                    [12565.51524484447, -470.16002210410113],
                    [12564.749619706961, 490.1946642686687],
                ),
                12574.308084932694,
                (0.03899370901826146, 6.2457860610950044),
                101,
            ),
            d(
                20.0,
                [1.0, 2.214785179654143e-9],
                (
                    [9964.179553208935, -391.35311629906465],
                    [9969.216919373523, 229.6637644485252],
                ),
                9971.861984114299,
                (0.023033218198500967, 6.243929484264822),
                201,
            ),
        ];
        for section in &sections {
            let Section::Face { plane, outer, .. } = section else {
                unreachable!()
            };
            FaceRegions {
                plane: *plane,
                regions: vec![Region {
                    outer: outer.iter().map(|c| c.sent).collect(),
                    holes: vec![],
                }],
            }
            .check()
            .unwrap();
        }
        assert_eq!(
            match_sections(&sections).unwrap_err(),
            Refused::Section {
                section: 2,
                problem: Problem::VerticesInOneColumn { hole: false }
            }
        );
    }

    #[test]
    fn two_vertices_close_on_a_small_circle_are_one_column_half_a_radian_round() {
        // Circles r 1e-6 about Z at z 0, 10, and 20, the first on the model's frame and the
        // others on frames turned 0.5 and 0.55 rad: their own vertices (each along its frame's
        // x) at 0, 0.5, and 0.55 about the common centre, angles measured from the first
        // frame's x. 0.5 and 0.55: on any of the circles the two rays meet it
        // 2 · 1e-6 · sin(0.025) = 5.0e-8 apart, within MERGE_DISTANCE, so one column. 0 and
        // 0.5, and 0.55 and 0 round the turn: 2 · 1e-6 · sin(0.25) = 4.9e-7 and more apart,
        // two columns. Each circle is cut at both, into two arcs. The loops' least reach,
        // 1e-6, times sin(0.05), 5.0e-8, is within twice 1e-7, so they're asked for 0.5 and
        // 0.55; the angles' sum or ratio (1.05, 1.1 rad) would put it past and part them.
        let turned = |z: f64, phi: f64| {
            let (c, s) = (libm::cos(phi), libm::sin(phi));
            SketchPlane::Face(FaceFrame {
                origin: [0.0, 0.0, z],
                x: [c, s, 0.0],
                y: [0.0 - s, c, 0.0],
            })
        };
        let sections = vec![
            face(level(0.0), circle([0.0; 2], 1e-6, 1)),
            face(turned(10.0, 0.5), circle([0.0; 2], 1e-6, 2)),
            face(turned(20.0, 0.55), circle([0.0; 2], 1e-6, 3)),
        ];
        let matched = match_sections(&sections).unwrap();
        let counts: Vec<usize> = outers(&matched).iter().map(Vec::len).collect();
        assert_eq!(counts, vec![2, 2, 2]);
    }
}
