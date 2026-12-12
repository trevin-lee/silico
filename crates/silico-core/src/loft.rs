//! A loft's sections matched and cut (docs/ports/loft.md, decision 3(a)): which point of each
//! section joins which of the next, decided by geometry alone, so neither the drawing's order
//! nor its IDs' chance can twist the solid, and every section sent to the kernel with the
//! same number of edges, each walk starting in the same column.
//!
//! Each loop's centre is OCCT's (`PlaneOfWire`): a lone circle's centre, or else its curves'
//! centroid weighted by their lengths, summed in the order of each curve's least end ID (then
//! its own), so the drawing can't move it by an ulp. A section's centre is its outer loop's,
//! a point's the point; the outer loops are matched among themselves and the holes among
//! themselves. From one loop section to the next, the earlier is carried onto the later's
//! plane: turned by the least rotation taking its normal to the later's (each taken along
//! the loft's direction, from the one section's centre to the next's; where they're exactly
//! opposite, a loft turning back, the half turn about the axis it bends about toward the
//! section after) and moved centre to centre. Every walk sent runs counter-clockwise about the loft's direction, each section on
//! a frame whose normal runs along it (its sketch's, or the sketch's with its y reversed), its
//! hole sent clockwise from the same start. Each arc keeps the way it turns: a concave one
//! (clockwise in a counter-clockwise loop) is sent and cut clockwise.
//!
//! Where every loop has as many curves as the others and not every loop is a circle's or an
//! arc's alone, the first loop is walked from its least start ID, and each later loop from the
//! start whose points lie nearest the walk before, carried (the least sum of squared
//! distances); a tie, to 1e-9 of the sum's scale, goes to the twist counter-clockwise about
//! the loft's direction. Otherwise the loops are cut: each carried onto the first loop's
//! plane, each is cut where the rays from its centre through every loop's vertices meet it, two
//! columns whose points lie within 1e-7 of each other on any loop being one (keeping each
//! loop's vertex there), and each walked from the column of the first loop's least start ID. A
//! line is cut from its end with the lesser ID. A point section joins every column.
//!
//! Refused, naming the section: a section whose plane holds the loft's direction, one centred
//! on its neighbour, a loop some column's ray meets other than once (one not star-shaped about
//! its centre), and a merge that puts two vertices of one loop in one column.

use silico_protocol::vec3::{cross, dot, norm, sub};
use silico_protocol::{Curve, FaceFrame, FaceRegions, Region, SketchPlane};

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

/// Two sections whose centres lie this close are centred alike: OCCT's confusion, as
/// FreeCAD's `makeElementLoft` refuses neighbours whose centres of gravity are within it
/// (TopoShapeExpansion.cpp 1.1.3:4376-4384).
const SAME_CENTRE: f64 = 1e-7;

/// Two hits of one ray this close are one (a ray through a vertex meets both its curves).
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
/// sent curve's place in the loop it came from; or a point.
#[derive(Debug, Clone, PartialEq)]
pub enum Matched {
    Face {
        regions: FaceRegions,
        /// For each curve of the outer loop sent, the index of the curve (in the section's
        /// `outer`) it is the whole or a piece of; and the same for the hole.
        outer_from: Vec<usize>,
        hole_from: Vec<usize>,
    },
    Point(Xyz),
}

/// Why sections can't be matched, naming the section at fault (from 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refused {
    pub section: usize,
    pub problem: Problem,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// Its plane holds the loft's direction (its normal square to it).
    PlaneHoldsDirection,
    /// Its centre is within 1e-7 mm of its neighbour's: the loft has no direction there.
    CentredOnNeighbour,
    /// A ray from the loop's centre meets it other than once (`hole`: the hole's).
    NotStarShaped { hole: bool },
    /// Two of the loop's vertices fall in one column.
    VerticesInOneColumn { hole: bool },
}

impl Refused {
    /// In words, naming the section as the document's `sections` list numbers it.
    pub fn message(&self) -> String {
        let loop_ = |hole: bool| if hole { "hole" } else { "outer loop" };
        let k = self.section;
        match self.problem {
            Problem::PlaneHoldsDirection => {
                format!("section {k}'s plane holds the loft's direction from the section beside it")
            }
            Problem::CentredOnNeighbour => {
                format!("section {k} is centred where the section before it is")
            }
            Problem::NotStarShaped { hole } => format!(
                "section {k}'s {} isn't star-shaped about its centre: a ray from its centre meets it more than once, or not at all",
                loop_(hole)
            ),
            Problem::VerticesInOneColumn { hole } => format!(
                "section {k}'s {} has two vertices within 1e-7 mm of one column: they would join one point of each other section",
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
/// (the loop's `Seg` it runs along).
#[derive(Debug, Clone)]
struct Walk {
    points: Vec<Xy>,
    along: Vec<usize>,
}

/// The sections matched and cut, or the first one that can't be.
pub fn match_sections(sections: &[Section]) -> Result<Vec<Matched>, Refused> {
    let n = sections.len();
    // Each section's centre (its outer loop's, or its point), on its sketch.
    let centres: Vec<Xyz> = sections
        .iter()
        .map(|s| match s {
            Section::Face { plane, outer, .. } => plane.place(loop_centre(outer)),
            Section::Point(p) => *p,
        })
        .collect();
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
        let length = norm(along);
        if length <= SAME_CENTRE {
            return Err(Refused {
                section: if k + 1 < n { k + 1 } else { k },
                problem: Problem::CentredOnNeighbour,
            });
        }
        let normal = plane.normal();
        let component = dot(normal, along) / length;
        if component.abs() <= SQUARE {
            return Err(Refused {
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
    let outer = chain(sections, &frames, &centres, false)?;
    let every_hole = sections
        .iter()
        .all(|s| matches!(s, Section::Point(_) | Section::Face { hole: Some(_), .. }));
    let hole = if every_hole && !faces.is_empty() {
        Some(chain(sections, &frames, &centres, true)?)
    } else {
        None
    };
    let mut out = Vec::with_capacity(n);
    for k in 0..n {
        match (&sections[k], frames[k]) {
            (Section::Face { hole: given, .. }, Some(frame)) => {
                let (outer_curves, outer_from) = sent(&outer[k], false);
                let (hole_curves, hole_from) = match (&hole, given) {
                    (Some(walks), _) => sent(&walks[k], true),
                    // Holes not every section has: sent as drawn, for the kernel's rule to
                    // refuse.
                    (None, Some(curves)) => {
                        let looped = oriented(curves, frame, true);
                        sent(&identity_walk(&looped), true)
                    }
                    (None, None) => (Vec::new(), Vec::new()),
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
                });
            }
            (Section::Point(p), _) => out.push(Matched::Point(*p)),
            (Section::Face { .. }, None) => {}
        }
    }
    Ok(out)
}

/// One chain's loops (the outer loops, or the holes) matched: for each face section, its
/// loop on its frame and its walk; a point section's entry empty.
fn chain(
    sections: &[Section],
    frames: &[Option<Frame>],
    centres: &[Xyz],
    hole: bool,
) -> Result<Vec<(Loop, Walk)>, Refused> {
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
            let mut pick: Option<(f64, Walk)> = None;
            for (sum, w) in sums {
                if sum - best > TIE * scale {
                    continue;
                }
                let u = sub(carried[0], cb);
                let v = sub(frame(b).place(w.points[0]), cb);
                let twist = libm::atan2(dot(cross(u, v), along), dot(u, v));
                if pick.as_ref().is_none_or(|(t, _)| twist > *t) {
                    pick = Some((twist, w));
                }
            }
            walks[b] = pick.map(|(_, w)| w);
        }
    } else {
        cut(
            &looped, &loops, &frame, &to_first, &centre3, hole, &mut walks,
        )?;
    }
    Ok((0..n)
        .map(|k| match (loops[k].take(), walks[k].take()) {
            (Some(l), Some(w)) => (l, w),
            _ => (
                Loop {
                    segs: Vec::new(),
                    center: [0.0; 2],
                },
                Walk {
                    points: Vec::new(),
                    along: Vec::new(),
                },
            ),
        })
        .collect())
}

/// A column of the cut: its ray's angle about the first loop's centre, and each loop's vertex
/// on it, if it has one there.
#[derive(Debug, Clone)]
struct Column {
    angle: f64,
    vertex: Vec<Option<usize>>,
    /// The least and greatest angles of the columns merged into it: every point it has on a
    /// loop lies on a ray between them.
    reach: [f64; 2],
}

/// The cut (the loops' edge counts differ, or every loop is smooth): `walks` for every loop.
fn cut(
    looped: &[usize],
    loops: &[Option<Loop>],
    frame: &dyn Fn(usize) -> Frame,
    to_first: &[Rotation],
    centre3: &dyn Fn(usize) -> Xyz,
    hole: bool,
    walks: &mut [Option<Walk>],
) -> Result<(), Refused> {
    let first = looped[0];
    let origin = centre3(first);
    let (big_x, big_y) = (frame(first).x, frame(first).y);
    let loop_at = |i: usize| loops[looped[i]].as_ref();
    let planar = |p: Xyz| {
        let v = sub(p, origin);
        [dot(v, big_x), dot(v, big_y)]
    };
    // Every vertex's angle about the common centre, each loop carried onto the first plane.
    let mut vertices: Vec<(f64, usize, usize)> = Vec::new();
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
            vertices.push((angle, i, s));
        }
    }
    vertices.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    // A loop's hits on the ray at `angle`, in its own frame.
    let ray = |i: usize, angle: f64| -> Vec<(Xy, usize)> {
        let k = looped[i];
        let Some(l) = loop_at(i) else {
            return Vec::new();
        };
        let direction3 =
            std::array::from_fn(|c| big_x[c] * libm::cos(angle) + big_y[c] * libm::sin(angle));
        let back = apply(transpose(to_first[i]), direction3);
        let d = frame(k).direction(back);
        let length = libm::hypot(d[0], d[1]);
        hits(&l.segs, l.center, [d[0] / length, d[1] / length])
    };
    let columns: Vec<Column> = vertices
        .iter()
        .map(|&(angle, i, s)| {
            let mut vertex = vec![None; looped.len()];
            vertex[i] = Some(s);
            Column {
                angle,
                vertex,
                reach: [angle, angle],
            }
        })
        .collect();
    let point_on = |column: &Column, i: usize| -> Option<Xy> {
        match column.vertex[i] {
            Some(s) => loop_at(i).map(|l| l.segs[s].start),
            None => ray(i, column.angle).first().map(|h| h.0),
        }
    };
    // Merge neighbouring columns whose points lie within MERGE_DISTANCE on any loop, in one
    // sweep round: each column joins the one before it while they're near (the one before
    // keeping its angle, and taking the vertices it lacks), and then the last the first.
    // Each loop's least distance from its centre: two of its points on rays `gap` radians
    // apart lie at least this times sin(gap) apart (for a gap below a quarter turn), so a loop
    // that keeps them farther than twice MERGE_DISTANCE needs no ray.
    let inner: Vec<f64> = (0..looped.len())
        .map(|i| loop_at(i).map_or(0.0, |l| least_reach(&l.segs, l.center)))
        .collect();
    // `b` after `a`, `turn` (0 or a turn) added to `b`'s angles.
    let near = |a: &Column, b: &Column, turn: f64| {
        let gap = (b.reach[0] + turn - a.reach[1]).clamp(0.0, std::f64::consts::FRAC_PI_2);
        let apart = libm::sin(gap);
        (0..looped.len()).any(|i| {
            if inner[i] * apart > 2.0 * MERGE_DISTANCE {
                return false;
            }
            match (point_on(a, i), point_on(b, i)) {
                (Some(p), Some(q)) => libm::hypot(p[0] - q[0], p[1] - q[1]) <= MERGE_DISTANCE,
                _ => false,
            }
        })
    };
    let join = |keep: &mut Column, gone: Column, turn: f64| -> Result<(), Refused> {
        keep.reach = [
            keep.reach[0].min(gone.reach[0] + turn),
            keep.reach[1].max(gone.reach[1] + turn),
        ];
        for (i, &k) in looped.iter().enumerate() {
            match (keep.vertex[i], gone.vertex[i]) {
                (Some(s), Some(t)) if s != t => {
                    return Err(Refused {
                        section: k,
                        problem: Problem::VerticesInOneColumn { hole },
                    });
                }
                (None, Some(t)) => keep.vertex[i] = Some(t),
                _ => {}
            }
        }
        Ok(())
    };
    // The last two joined while they're near.
    let settle = |merged: &mut Vec<Column>| -> Result<(), Refused> {
        while let [.., before, last] = merged.as_slice()
            && near(before, last, 0.0)
        {
            let Some(gone) = merged.pop() else {
                break;
            };
            if let Some(before) = merged.last_mut() {
                join(before, gone, 0.0)?;
            }
        }
        Ok(())
    };
    let mut merged: Vec<Column> = Vec::with_capacity(columns.len());
    for column in columns {
        merged.push(column);
        settle(&mut merged)?;
    }
    let turn = std::f64::consts::TAU;
    while merged.len() >= 2 && near(&merged[merged.len() - 1], &merged[0], turn) {
        let gone = merged.remove(0);
        if let Some(last) = merged.last_mut() {
            join(last, gone, turn)?;
        }
        settle(&mut merged)?;
    }
    let columns = merged;
    // Star-shaped: every column's ray meets every loop once.
    for column in &columns {
        for (i, &k) in looped.iter().enumerate() {
            if ray(i, column.angle).len() != 1 {
                return Err(Refused {
                    section: k,
                    problem: Problem::NotStarShaped { hole },
                });
            }
        }
    }
    // The start: the column of the first loop's least start ID.
    let l0 = loop_at(0).map(|l| l.segs.as_slice()).unwrap_or_default();
    let start = (0..columns.len())
        .filter_map(|c| columns[c].vertex[0].map(|s| (c, &l0[s].start_id)))
        .min_by(|a, b| a.1.cmp(b.1))
        .map_or(0, |(c, _)| c);
    let count = columns.len();
    let order: Vec<&Column> = (0..count).map(|c| &columns[(start + c) % count]).collect();
    for (i, &k) in looped.iter().enumerate() {
        let mut points = Vec::with_capacity(count);
        let mut along = Vec::with_capacity(count);
        for (c, column) in order.iter().enumerate() {
            let point = match column.vertex[i] {
                Some(s) => loop_at(i).map(|l| l.segs[s].start),
                None => ray(i, column.angle).first().map(|h| h.0),
            };
            points.push(point.unwrap_or_default());
            // The curve from this column's point to the next: the one the ray halfway
            // between them meets.
            let a0 = column.angle;
            let mut a1 = order[(c + 1) % count].angle;
            if a1 <= a0 {
                a1 += std::f64::consts::TAU;
            }
            if count == 1 {
                a1 = a0 + std::f64::consts::TAU;
            }
            along.push(ray(i, (a0 + a1) / 2.0).first().map_or(0, |h| h.1));
        }
        walks[k] = Some(Walk { points, along });
    }
    Ok(())
}

/// Where the ray from `o` along the unit `d` meets `segs`: each hit and its curve, a hit at a
/// vertex once.
fn hits(segs: &[Seg], o: Xy, d: Xy) -> Vec<(Xy, usize)> {
    let mut out: Vec<(Xy, usize)> = Vec::new();
    let mut push = |p: Xy, s: usize| {
        if !out
            .iter()
            .any(|(q, _)| libm::hypot(p[0] - q[0], p[1] - q[1]) < SAME_HIT)
        {
            out.push((p, s));
        }
    };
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
                if (-ON_CURVE..=1.0 + ON_CURVE).contains(&along) && t > 0.0 {
                    push([from[0] + e[0] * along, from[1] + e[1] * along], s);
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
                    if a <= reach + ON_CURVE
                        || a >= std::f64::consts::TAU - ON_CURVE
                        || reach >= std::f64::consts::TAU
                    {
                        push(p, s);
                    }
                }
            }
        }
    }
    out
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
    }
}

/// A loop's walk as the faces request takes it: each piece from a column's point to the
/// next's along its curve, the way the curve turns (the walk counter-clockwise on the frame; a
/// hole's reversed, clockwise, from the same first point), and the given curve each piece is
/// of.
fn sent((l, walk): &(Loop, Walk), hole: bool) -> (Vec<Curve>, Vec<usize>) {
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
    if hole && m > 1 {
        // Clockwise from the same first point: the pieces in reverse, each reversed.
        let reversed: Vec<Curve> = (0..m)
            .map(|c| reverse(curves[(2 * m - c - 1) % m]))
            .collect();
        let from_reversed: Vec<usize> = (0..m).map(|c| from[(2 * m - c - 1) % m]).collect();
        return (reversed, from_reversed);
    }
    (curves, from)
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

/// The least rotation taking the unit `u` to the unit `v`. Where they are exactly opposite,
/// every half turn about an axis square to `u` is least: the one turning `u` toward `bend`
/// (where the loft goes on to: a loft that turns back bends about that axis), or, with `bend`
/// along `u`, about the axis square to `u` and to the model axis `u` lies least along.
fn least_rotation(u: Xyz, v: Xyz, bend: Xyz) -> Rotation {
    let axis = cross(u, v);
    let sin = norm(axis);
    let cos = dot(u, v);
    let k = if sin > 0.0 {
        axis.map(|c| c / sin)
    } else if cos > 0.0 {
        return IDENTITY;
    } else {
        let toward = cross(u, bend);
        if norm(toward) > SQUARE * norm(bend) {
            normalized(toward)
        } else {
            let least = (0..3)
                .min_by(|&i, &j| u[i].abs().total_cmp(&u[j].abs()))
                .unwrap_or(0);
            let mut e = [0.0; 3];
            e[least] = 1.0;
            normalized(cross(u, e))
        }
    };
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
    use std::f64::consts::{FRAC_PI_4, PI};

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
            Err(Refused {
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
            Err(Refused {
                section: 1,
                problem: Problem::CentredOnNeighbour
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
            Err(Refused {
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
            Err(Refused {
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
}
