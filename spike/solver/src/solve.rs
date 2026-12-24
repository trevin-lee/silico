//! The prototype of docs/roadmap/m8-assembly.md's decision 7(c): damped least squares on every
//! joint's error at once. Poses and joints in, poses out; nothing dropped, nothing random, every
//! loop bounded.
//!
//! Unknowns: for each free body, how far its centre (the mean of its joints' places) moves, over
//! the assembly's size, and how it turns about that centre, in radians. Errors: lengths over
//! the assembly's size, and angles in radians. So the answer doesn't depend on the unit or the
//! size, and a step is one block of 6 a body: normal equations, factored by a sparse block
//! Cholesky whose order is worked out once.

use crate::math::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Fixed,
    Revolute,
    Cylindrical,
    Slider,
    Ball,
    Parallel,
    Perpendicular,
    Angle,
    Planar,
    /// Two points `d` apart. Not one of the plan's nine: for the spike's own cases.
    Distance,
}

/// What a joint's coordinate may do.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Coordinate {
    pub held: Option<f64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct Joint {
    pub name: String,
    pub kind: Kind,
    pub a: usize,
    pub b: usize,
    pub ma: Pose,
    pub mb: Pose,
    /// Planar's offset along a's z, `Distance`'s length, or `Angle`'s angle in radians.
    pub d: f64,
    /// In mm: b's origin along a's z.
    pub travel: Coordinate,
    /// In radians, over (−π, π]: b's x from a's, about a's z.
    pub angle: Coordinate,
}

#[derive(Clone, Debug, Default)]
pub struct System {
    pub bodies: Vec<(String, bool)>, // name, fixed
    pub joints: Vec<Joint>,
}

/// One equation: its error, and its derivative by each side's move and turn.
#[derive(Clone, Copy)]
pub struct Row {
    pub r: f64,
    pub a: usize,
    pub b: usize,
    pub ja: [f64; 6],
    pub jb: [f64; 6],
}

pub const MOST_STEPS: usize = 200;
pub const MOST_NUDGES: usize = 4;

/// A pull on a body's point toward a place.
#[derive(Clone, Copy, Debug)]
pub struct Pull {
    pub body: usize,
    pub at: V,
    pub to: V,
}
const PULL: f64 = 1e-3;
pub const MOST_PULLS: usize = 40;

/// What the run asks to be tried, by its environment; without it the solver is as it was.
fn knob(name: &str, unasked: f64) -> f64 {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(unasked)
}

struct Frame {
    centre: Vec<V>, // each body's, in its own coordinates
    size: f64,
    stay: [f64; 2], // what staying put weighs, for a move of the size and for a radian
}

impl System {
    fn frame(&self) -> Frame {
        let n = self.bodies.len();
        let (mut sum, mut count) = (vec![[0.0; 3]; n], vec![0.0; n]);
        for j in &self.joints {
            for (b, m) in [(j.a, j.ma), (j.b, j.mb)] {
                sum[b] = add(sum[b], m.p);
                count[b] += 1.0;
            }
        }
        // SPIKE_ORIGIN: a part moves and turns about its own origin, as OndselSolver has it, not
        // about its joints' middle.
        let about_joints = knob("SPIKE_ORIGIN", 0.0) == 0.0;
        let centre: Vec<V> = (0..n)
            .map(|b| if about_joints && count[b] > 0.0 { mul(1.0 / count[b], sum[b]) } else { [0.0; 3] })
            .collect();
        let mut size = 0.0f64;
        for j in &self.joints {
            size = size.max(norm(sub(j.ma.p, centre[j.a]))).max(norm(sub(j.mb.p, centre[j.b])));
            if j.kind != Kind::Angle {
                size = size.max(j.d.abs());
            }
        }
        // No joint is off its body's centre: a hinge alone. What the parts must cross stands in.
        if size == 0.0 {
            size = 1.0;
        }
        // SPIKE_TURN: how many radians weigh what a millimetre does; the size does, unasked.
        let turn = knob("SPIKE_TURN", 0.0);
        let stay = if turn == 0.0 { [1.0; 2] } else { [turn * size, 1.0 / (turn * size)] };
        Frame { centre, size, stay }
    }
}

/// How far the swing from z to `u` (a unit vector in a's frame) is, and its derivative by the
/// turn ρ of b against a, in a's frame: θ, dθ/dρ, sin θ. Where z and u are in line, the turn
/// taken is about a's x.
fn swing(u: V) -> (f64, V, f64) {
    let s = (u[0] * u[0] + u[1] * u[1]).sqrt();
    let theta = libm::atan2(s, u[2]);
    if s < 1e-9 {
        return (theta, if u[2] > 0.0 { [1.0, 0.0, 0.0] } else { [-1.0, 0.0, 0.0] }, s);
    }
    (theta, [-u[1] / s, u[0] / s, 0.0], s)
}

struct Sides {
    a: usize,
    b: usize,
    ra: M,
    arm_a: V,
    arm_b: V,
    size: f64,
}

impl Sides {
    /// An error whose derivative by b's place less a's is `u` (over the size), by a's turn `ka`,
    /// by b's `kb`, the turns in the world.
    fn row(&self, r: f64, u: V, ka: V, kb: V) -> Row {
        let (ta, tb) = (sub(ka, cross(self.arm_a, u)), add(kb, cross(self.arm_b, u)));
        let s = self.size;
        Row {
            r,
            a: self.a,
            b: self.b,
            ja: [-u[0] * s, -u[1] * s, -u[2] * s, ta[0], ta[1], ta[2]],
            jb: [u[0] * s, u[1] * s, u[2] * s, tb[0], tb[1], tb[2]],
        }
    }
    /// An error of the turn of b against a alone, `k` its derivative in a's frame.
    fn turn(&self, r: f64, k: V) -> Row {
        let w = apply(&self.ra, k);
        self.row(r, [0.0; 3], mul(-1.0, w), w)
    }
}

/// How far past its limits a value is, `held` as a limit from both sides.
fn past(c: &Coordinate, x: f64) -> Option<f64> {
    if let Some(h) = c.held {
        return Some(x - h);
    }
    match (c.min, c.max) {
        (Some(m), _) if x < m => Some(x - m),
        (_, Some(m)) if x > m => Some(x - m),
        _ => None,
    }
}
fn past_angle(c: &Coordinate, x: f64) -> Option<f64> {
    if let Some(h) = c.held {
        return Some(wrap(x - h));
    }
    let (lo, hi) = match (c.min, c.max) {
        (None, None) => return None,
        (a, b) => (a.unwrap_or(-TAU / 2.0), b.unwrap_or(TAU / 2.0)),
    };
    let (mid, half) = ((lo + hi) / 2.0, (hi - lo) / 2.0);
    let m = wrap(x - mid);
    if m > half {
        Some(m - half)
    } else if m < -half {
        Some(m + half)
    } else {
        None
    }
}

/// A joint's coordinates at these poses: b's origin along a's z, in mm, and b's x from a's.
pub fn coordinates(j: &Joint, poses: &[Pose]) -> (f64, f64) {
    let (fa, fb) = (poses[j.a].times(j.ma), poses[j.b].times(j.mb));
    let q = fa.q.back().times(fb.q).0;
    (dot(sub(fb.p, fa.p), column(&fa.q.matrix(), 2)), wrap(2.0 * libm::atan2(q[2], q[3])))
}

fn joint_rows(j: &Joint, poses: &[Pose], f: &Frame, out: &mut Vec<Row>) {
    let (pa, pb) = (poses[j.a], poses[j.b]);
    let (fa, fb) = (pa.times(j.ma), pb.times(j.mb));
    let (ra, rb) = (fa.q.matrix(), fb.q.matrix());
    let l = f.size;
    let s = Sides {
        a: j.a,
        b: j.b,
        ra,
        arm_a: sub(fa.p, add(pa.p, apply(&pa.q.matrix(), f.centre[j.a]))),
        arm_b: sub(fb.p, add(pb.p, apply(&pb.q.matrix(), f.centre[j.b]))),
        size: l,
    };
    let off = sub(fb.p, fa.p);
    let axis = |c| column(&ra, c);
    // b's place along one of a's axes.
    let along = |c: usize, d: f64| {
        let x = axis(c);
        let k = mul(1.0 / l, cross(x, off));
        s.row((dot(off, x) - d) / l, mul(1.0 / l, x), k, [0.0; 3])
    };
    use Kind::*;
    if matches!(j.kind, Fixed | Revolute | Ball) {
        for c in 0..3 {
            let mut u = [0.0; 3];
            u[c] = 1.0 / l;
            out.push(s.row(off[c] / l, u, [0.0; 3], [0.0; 3]));
        }
    }
    if matches!(j.kind, Cylindrical | Slider) {
        out.push(along(0, 0.0));
        out.push(along(1, 0.0));
    }
    if j.kind == Planar {
        out.push(along(2, j.d));
    }
    if j.kind == Distance {
        let n = norm(off);
        let u = if n > 1e-12 * l { mul(1.0 / n, off) } else { axis(0) };
        out.push(s.row((n - j.d) / l, mul(1.0 / l, u), [0.0; 3], [0.0; 3]));
    }
    let q = fa.q.back().times(fb.q);
    if matches!(j.kind, Fixed | Slider) {
        // The whole turn of b against a, as a vector, and its exact derivative.
        let p = q.log();
        let t = norm(p);
        let c = if t < 1e-4 {
            1.0 / 12.0
        } else {
            1.0 / (t * t) - (1.0 + libm::cos(t)) / (2.0 * t * libm::sin(t).max(1e-300))
        };
        // At half a turn sin is 0 and so is 1 + cos: their ratio is 0.
        let c = if t > 3.14159 { 1.0 / (t * t) } else { c };
        for i in 0..3 {
            let mut e = [0.0; 3];
            e[i] = 1.0;
            // The i-th row of I − [p]/2 + c [p][p].
            let half = cross(e, p); // the row of [p], since eᵀ[p] = (e × p)ᵀ
            let square = sub(mul(p[i], p), mul(t * t, e));
            let k = add(sub(e, mul(0.5, half)), mul(c, square));
            out.push(s.turn(p[i], k));
        }
    }
    let zb = column(&rb, 2);
    let u = [dot(axis(0), zb), dot(axis(1), zb), dot(axis(2), zb)];
    if matches!(j.kind, Revolute | Cylindrical | Parallel | Planar) {
        let (theta, dt, sin) = swing(u);
        if sin < 1e-9 {
            if u[2] > 0.0 {
                out.push(s.turn(-u[1], [1.0, 0.0, 0.0]));
                out.push(s.turn(u[0], [0.0, 1.0, 0.0]));
            } else {
                // Turned right over: back about a's x.
                out.push(s.turn(theta, [1.0, 0.0, 0.0]));
                out.push(s.turn(0.0, [0.0, 1.0, 0.0]));
            }
        } else {
            let g = theta / sin;
            let dg = (sin - theta * u[2]) / (sin * sin);
            let (dx, dy) = ([0.0, u[2], -u[1]], [-u[2], 0.0, u[0]]);
            out.push(s.turn(-g * u[1], add(mul(-g, dy), mul(-dg * u[1], dt))));
            out.push(s.turn(g * u[0], add(mul(g, dx), mul(dg * u[0], dt))));
        }
    }
    if matches!(j.kind, Perpendicular | Angle) {
        let target = if j.kind == Angle { j.d } else { TAU / 4.0 };
        let (theta, dt, _) = swing(u);
        out.push(s.turn(theta - target, dt));
    }
    let [x, y, z, w] = q.0;
    if matches!(j.kind, Cylindrical | Slider) && j.travel != Coordinate::default() {
        if let Some(e) = past(&j.travel, dot(off, axis(2))) {
            let mut r = along(2, 0.0);
            r.r = e / l;
            out.push(r);
        }
    }
    if matches!(j.kind, Cylindrical | Revolute) && j.angle != Coordinate::default() {
        if let Some(e) = past_angle(&j.angle, 2.0 * libm::atan2(z, w)) {
            let n = z * z + w * w;
            let k = if n > 1e-12 { [(w * y + z * x) / n, (z * y - w * x) / n, 1.0] } else { [0.0, 0.0, 1.0] };
            out.push(s.turn(e, k));
        }
    }
}

fn rows(sys: &System, poses: &[Pose], f: &Frame, pull: Option<Pull>) -> Vec<Row> {
    let mut out = Vec::new();
    for j in &sys.joints {
        joint_rows(j, poses, f, &mut out);
    }
    if let Some(p) = pull {
        let pose = poses[p.body];
        let at = add(pose.p, apply(&pose.q.matrix(), p.at));
        let arm = sub(at, add(pose.p, apply(&pose.q.matrix(), f.centre[p.body])));
        for c in 0..3 {
            let mut u = [0.0; 3];
            u[c] = PULL / f.size;
            let t = cross(arm, u);
            let jb = [u[0] * f.size, u[1] * f.size, u[2] * f.size, t[0], t[1], t[2]];
            out.push(Row { r: (at[c] - p.to[c]) * PULL / f.size, a: p.body, b: p.body, ja: [0.0; 6], jb });
        }
    }
    out
}

/// Every joint's worst length (mm) and angle (radians) out, by its own errors.
pub fn errors(sys: &System, poses: &[Pose]) -> Vec<(f64, f64)> {
    let f = sys.frame();
    sys.joints
        .iter()
        .map(|j| {
            let mut out = Vec::new();
            joint_rows(j, poses, &f, &mut out);
            let (mut l, mut a) = (0.0f64, 0.0f64);
            for r in out {
                if r.jb[..3].iter().any(|x| *x != 0.0) { l = l.max(r.r.abs() * f.size) } else { a = a.max(r.r.abs()) }
            }
            (l, a)
        })
        .collect()
}

type Block = [[f64; 6]; 6];
const NONE: Block = [[0.0; 6]; 6];

/// The normal equations' shape: which blocks there are, once filled in, in elimination order.
struct Shape {
    place: Vec<Option<usize>>, // a body's place in the order, none for a fixed one
    below: Vec<Vec<(usize, usize)>>, // for each column, (row, block) below its diagonal
    updates: Vec<Vec<(usize, usize, usize)>>, // for each column, (block i, block j, target i j)
    diagonal: Vec<usize>,
    find: std::collections::BTreeMap<(usize, usize), usize>,
    blocks: usize,
}

impl Shape {
    fn of(sys: &System) -> Shape {
        use std::collections::{BTreeMap, BTreeSet};
        let n = sys.bodies.len();
        let mut near: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); n];
        for j in &sys.joints {
            if j.a != j.b && !sys.bodies[j.a].1 && !sys.bodies[j.b].1 {
                near[j.a].insert(j.b);
                near[j.b].insert(j.a);
            }
        }
        // The body with the fewest neighbours first, the least number among equals.
        let mut left: BTreeSet<usize> = (0..n).filter(|b| !sys.bodies[*b].1).collect();
        let (mut place, mut columns) = (vec![None; n], Vec::new());
        while let Some(b) = left.iter().copied().min_by_key(|b| (near[*b].len(), *b)) {
            left.remove(&b);
            place[b] = Some(columns.len());
            let around = std::mem::take(&mut near[b]);
            for &x in &around {
                near[x].remove(&b);
                for &y in &around {
                    if x != y {
                        near[x].insert(y);
                    }
                }
            }
            columns.push(around);
        }
        let mut find = BTreeMap::new();
        let mut diagonal = Vec::new();
        for (c, around) in columns.iter().enumerate() {
            let next = find.len();
            find.insert((c, c), next);
            diagonal.push(next);
            let mut under: Vec<usize> = around.iter().filter_map(|b| place[*b]).collect();
            under.sort_unstable();
            for r in under {
                let next = find.len();
                find.insert((r, c), next);
            }
        }
        let mut below = vec![Vec::new(); columns.len()];
        for (&(r, c), &k) in &find {
            if r != c {
                below[c].push((r, k));
            }
        }
        let updates = below
            .iter()
            .map(|under| {
                let mut u = Vec::new();
                for (y, &(cj, kj)) in under.iter().enumerate() {
                    for &(ri, ki) in &under[y..] {
                        u.push((ki, kj, find[&(ri, cj)]));
                    }
                }
                u
            })
            .collect();
        let blocks = find.len();
        Shape { place, below, updates, diagonal, find, blocks }
    }
}

/// L with L Lᵀ = b, or none where it isn't positive.
fn cholesky(b: &Block) -> Option<Block> {
    let mut l = NONE;
    for i in 0..6 {
        for j in 0..=i {
            let mut s = b[i][j];
            for k in 0..j {
                s -= l[i][k] * l[j][k];
            }
            if i == j {
                if !(s > 0.0) {
                    return None;
                }
                l[i][i] = s.sqrt();
            } else {
                l[i][j] = s / l[j][j];
            }
        }
    }
    Some(l)
}

struct Normal {
    h: Vec<Block>,
    g: Vec<[f64; 6]>,
}

fn normal(shape: &Shape, rows: &[Row]) -> Normal {
    let mut h = vec![NONE; shape.blocks];
    let mut g = vec![[0.0; 6]; shape.diagonal.len()];
    for r in rows {
        let sides = [(shape.place[r.a], &r.ja), (shape.place[r.b], &r.jb)];
        for (p, j) in sides {
            let Some(p) = p else { continue };
            for i in 0..6 {
                g[p][i] += j[i] * r.r;
                for k in 0..=i {
                    h[shape.diagonal[p]][i][k] += j[i] * j[k];
                }
            }
        }
        if let (Some(a), Some(b)) = (sides[0].0, sides[1].0)
            && a != b
        {
            let (hi, lo) = if a > b { ((a, &r.ja), (b, &r.jb)) } else { ((b, &r.jb), (a, &r.ja)) };
            let block = &mut h[shape.find[&(hi.0, lo.0)]];
            for i in 0..6 {
                for k in 0..6 {
                    block[i][k] += hi.1[i] * lo.1[k];
                }
            }
        }
    }
    Normal { h, g }
}

/// d with (H + damping) d = −g.
fn step(shape: &Shape, f: &Frame, n: &Normal, damping: f64) -> Option<Vec<[f64; 6]>> {
    let columns = shape.diagonal.len();
    let mut h = n.h.clone();
    for k in &shape.diagonal {
        for i in 0..6 {
            h[*k][i][i] += damping * f.stay[i / 3];
        }
    }
    let mut x: Vec<[f64; 6]> = n.g.iter().map(|g| g.map(|v| -v)).collect();
    for c in 0..columns {
        let l = cholesky(&h[shape.diagonal[c]])?;
        h[shape.diagonal[c]] = l;
        for &(_, k) in &shape.below[c] {
            for row in &mut h[k] {
                for j in 0..6 {
                    let mut s = row[j];
                    for m in 0..j {
                        s -= row[m] * l[j][m];
                    }
                    row[j] = s / l[j][j];
                }
            }
        }
        for &(i, j, t) in &shape.updates[c] {
            let (bi, bj) = (h[i], h[j]);
            let block = &mut h[t];
            for r in 0..6 {
                for s in 0..6 {
                    let mut v = 0.0;
                    for m in 0..6 {
                        v += bi[r][m] * bj[s][m];
                    }
                    block[r][s] -= v;
                }
            }
        }
        for i in 0..6 {
            let mut s = x[c][i];
            for m in 0..i {
                s -= l[i][m] * x[c][m];
            }
            x[c][i] = s / l[i][i];
        }
        for &(r, k) in &shape.below[c] {
            for i in 0..6 {
                let mut s = 0.0;
                for m in 0..6 {
                    s += h[k][i][m] * x[c][m];
                }
                x[r][i] -= s;
            }
        }
    }
    for c in (0..columns).rev() {
        for &(r, k) in &shape.below[c] {
            for m in 0..6 {
                let mut s = 0.0;
                for i in 0..6 {
                    s += h[k][i][m] * x[r][i];
                }
                x[c][m] -= s;
            }
        }
        let l = &h[shape.diagonal[c]];
        for i in (0..6).rev() {
            let mut s = x[c][i];
            for m in i + 1..6 {
                s -= l[m][i] * x[c][m];
            }
            x[c][i] = s / l[i][i];
        }
    }
    x.iter().flatten().all(|v| v.is_finite()).then_some(x)
}

fn moved(shape: &Shape, f: &Frame, poses: &[Pose], d: &[[f64; 6]]) -> Vec<Pose> {
    poses
        .iter()
        .enumerate()
        .map(|(b, p)| {
            let Some(c) = shape.place[b] else { return *p };
            let d = d[c];
            let centre = add(p.p, apply(&p.q.matrix(), f.centre[b]));
            let q = Q::exp([d[3], d[4], d[5]]).times(p.q).unit();
            let to = add(centre, mul(f.size, [d[0], d[1], d[2]]));
            Pose { p: sub(to, apply(&q.matrix(), f.centre[b])), q }
        })
        .collect()
}

fn cost(rows: &[Row]) -> f64 { rows.iter().map(|r| r.r * r.r).sum() }
fn worst(rows: &[Row]) -> f64 { rows.iter().map(|r| r.r.abs()).fold(0.0, f64::max) }

#[derive(Clone, Debug)]
pub struct Answer {
    pub poses: Vec<Pose>,
    pub holds: bool,
    pub steps: usize,
    pub nudges: usize,
}

/// An error this small, over the size or in radians, holds.
pub const HOLDS: f64 = 1e-11;

/// Least squares from `poses`, to rounding, or to where it stops getting better.
fn descend(sys: &System, f: &Frame, shape: &Shape, poses: &mut Vec<Pose>, pull: Option<Pull>, most: usize) -> usize {
    let mut now = rows(sys, poses, f, pull);
    let mut damping: f64 = 1e-6;
    let (mut steps, mut fine, mut last, mut slow) = (0, 0, f64::INFINITY, 0);
    while steps < most {
        if worst(&now) == 0.0 {
            break;
        }
        steps += 1;
        let n = normal(shape, &now);
        let Some(mut d) = step(shape, f, &n, damping) else {
            damping = damping.max(1e-12) * 100.0;
            if damping > 1e6 { break } else { continue }
        };
        // No body turns more than 0.8 radians in a step, nor moves further than the size.
        let long = d.iter().map(|d| norm([d[3], d[4], d[5]]) / 0.8).fold(0.0, f64::max);
        let long = d.iter().map(|d| norm([d[0], d[1], d[2]]) / 4.0).fold(long, f64::max);
        if long > 1.0 {
            d.iter_mut().flatten().for_each(|v| *v /= long);
        }
        let size = d.iter().flatten().map(|v| v.abs()).fold(0.0, f64::max);
        let next = moved(shape, f, poses, &d);
        let then = rows(sys, &next, f, pull);
        let (was, is) = (cost(&now), cost(&then));
        if size < 1e-6 && is <= was * (1.0 + 1e-6) + 1e-28 {
            // Close: Newton's own steps, until they stop shrinking.
            if size >= last * 0.5 || fine >= 12 {
                if is < was {
                    *poses = next;
                }
                break;
            }
            (*poses, now) = (next, then);
            (last, fine) = (size, fine + 1);
            damping = (damping / 10.0).max(1e-13);
            continue;
        }
        if is < was {
            // An error that's left and hardly gets less: it isn't going to hold.
            slow = if was - is < 1e-9 * was { slow + 1 } else { 0 };
            (*poses, now) = (next, then);
            damping = (damping / 10.0).max(1e-13);
            if slow >= 4 {
                break;
            }
        } else {
            damping = damping.max(1e-12) * 10.0;
            if damping > 1e6 {
                break;
            }
        }
    }
    steps
}

/// The assembly solved from `start`: where every joint holds, or, if none was found, `start`.
pub fn solve(sys: &System, start: &[Pose]) -> Answer {
    solve_near(sys, start).0
}

/// And the least error's poses, for saying which joints contradict.
pub fn solve_near(sys: &System, start: &[Pose]) -> (Answer, Vec<Pose>) {
    let f = sys.frame();
    let shape = Shape::of(sys);
    let mut best: Option<(f64, Vec<Pose>)> = None;
    let mut total = 0;
    if start.iter().any(|p| p.p.iter().chain(&p.q.0).any(|v| !v.is_finite())) {
        return (Answer { poses: start.to_vec(), holds: false, steps: 0, nudges: 0 }, start.to_vec());
    }
    for nudge in 0..=MOST_NUDGES {
        let mut poses = start.to_vec();
        if nudge > 0 {
            // Off a start that leads nowhere, further each time, each body its own way by its
            // place in the list alone.
            if nudge <= 2 {
                poses = best.as_ref().map_or(poses, |b| b.1.clone());
            }
            let by = [0.02, 0.2, 0.6, 1.5][nudge - 1];
            let d: Vec<[f64; 6]> = (0..shape.diagonal.len())
                .map(|c| {
                    let k = (c * 6 + nudge * 7919) as f64;
                    std::array::from_fn(|i| {
                        // Weyl's sequence: spread evenly, the same everywhere.
                        let x = (k + i as f64 + 1.0) * 0.618_033_988_749_894_9;
                        by * 2.0 * (x - x.floor() - 0.5)
                    })
                })
                .collect();
            poses = moved(&shape, &f, &poses, &d);
        }
        total += descend(sys, &f, &shape, &mut poses, None, MOST_STEPS);
        let left = worst(&rows(sys, &poses, &f, None));
        if left <= HOLDS {
            return (Answer { poses: poses.clone(), holds: true, steps: total, nudges: nudge }, poses);
        }
        if best.as_ref().is_none_or(|b| left < b.0) {
            best = Some((left, poses));
        }
    }
    let near = best.map_or_else(|| start.to_vec(), |b| b.1);
    (Answer { poses: start.to_vec(), holds: false, steps: total, nudges: MOST_NUDGES }, near)
}

/// One step of a drag, from the last good poses: a step toward the cursor along what the joints
/// leave free, the joints then made to hold again, and that kept if the point is nearer; until
/// it gets no nearer. So a joint is never traded against the cursor, and every pose kept holds.
pub fn drag(sys: &System, start: &[Pose], pull: Pull) -> Answer {
    let f = sys.frame();
    let shape = Shape::of(sys);
    let far = |poses: &[Pose]| {
        let p = poses[pull.body];
        norm(sub(add(p.p, apply(&p.q.matrix(), pull.at)), pull.to)) / f.size
    };
    let mut poses = start.to_vec();
    let mut steps = descend(sys, &f, &shape, &mut poses, None, 60);
    if worst(&rows(sys, &poses, &f, None)) > HOLDS {
        return Answer { poses: start.to_vec(), holds: false, steps, nudges: 0 };
    }
    let mut now = far(&poses);
    'steps: for _ in 0..MOST_PULLS {
        if now < 1e-12 {
            break;
        }
        // The joints' rows weigh a thousand times the cursor's, and staying put next to nothing.
        let n = normal(&shape, &rows(sys, &poses, &f, Some(pull)));
        steps += 1;
        let Some(d) = step(&shape, &f, &n, PULL * PULL * knob("SPIKE_STAY", 1e-4)) else { break };
        let long = d.iter().map(|d| norm([d[3], d[4], d[5]]) / 1.2).fold(0.0, f64::max);
        // How far a body moves isn't bounded: a long chain's parts go many times their own size.
        let mut by = if long > 1.0 { 1.0 / long } else { 1.0 };
        for _ in 0..6 {
            let part: Vec<[f64; 6]> = d.iter().map(|d| d.map(|v| v * by)).collect();
            let mut next = moved(&shape, &f, &poses, &part);
            steps += descend(sys, &f, &shape, &mut next, None, 30);
            let then = far(&next);
            if worst(&rows(sys, &next, &f, None)) <= HOLDS && then < now {
                let done = now - then < 1e-9 * now;
                (poses, now) = (next, then);
                if done {
                    break 'steps;
                }
                continue 'steps;
            }
            by /= 2.0;
        }
        break;
    }
    Answer { poses, holds: true, steps, nudges: 0 }
}

/// A held coordinate walked to its value in steps of at most 5 degrees, or a twentieth of the
/// size, so a mechanism keeps its branch.
pub fn walk(sys: &System, start: &[Pose], joint: usize, to: f64, angle: bool) -> Answer {
    let f = sys.frame();
    let mut sys = sys.clone();
    let (t, a) = coordinates(&sys.joints[joint], start);
    let (from, most) = if angle { (a, 5.0 * DEG) } else { (t, f.size / 20.0) };
    let far = if angle && (to - from).abs() > TAU / 2.0 { wrap(to - from) } else { to - from };
    let n = ((far.abs() / most).ceil() as usize).clamp(1, 1000);
    let mut out = Answer { poses: start.to_vec(), holds: true, steps: 0, nudges: 0 };
    for i in 1..=n {
        let at = if i == n { to } else { from + far * i as f64 / n as f64 };
        let j = &mut sys.joints[joint];
        if angle { j.angle.held = Some(at) } else { j.travel.held = Some(at) }
        let one = solve(&sys, &out.poses);
        out.steps += one.steps;
        if !one.holds {
            return Answer { poses: start.to_vec(), holds: false, ..out };
        }
        out.poses = one.poses;
    }
    out
}

/// The freedoms left at these poses: 6 a free body, less the rank of the joints' gradients, by
/// Householder's reflections with columns taken largest first; and how many equations repeat.
pub fn freedoms(sys: &System, poses: &[Pose]) -> (usize, usize) {
    let f = sys.frame();
    let shape = Shape::of(sys);
    let n = 6 * shape.diagonal.len();
    let all = rows(sys, poses, &f, None);
    // One row an equation, held as columns of the transpose, so pivots pick equations.
    let mut a: Vec<Vec<f64>> = all
        .iter()
        .map(|r| {
            let mut v = vec![0.0; n];
            for (b, j) in [(r.a, &r.ja), (r.b, &r.jb)] {
                if let Some(c) = shape.place[b] {
                    for i in 0..6 {
                        v[6 * c + i] += j[i];
                    }
                }
            }
            v
        })
        .collect();
    let mut rank = 0;
    while rank < a.len().min(n) {
        let size = |v: &Vec<f64>| v[rank..].iter().map(|x| x * x).sum::<f64>();
        let mut at = (rank, size(&a[rank]));
        for (i, v) in a.iter().enumerate().skip(rank + 1) {
            let s = size(v);
            if s > at.1 {
                at = (i, s);
            }
        }
        if at.1.sqrt() < 1e-7 {
            break;
        }
        a.swap(rank, at.0);
        let mut v = a[rank][rank..].to_vec();
        let len = at.1.sqrt();
        v[0] += if v[0] < 0.0 { -len } else { len };
        let vv: f64 = v.iter().map(|x| x * x).sum();
        for w in &mut a[rank + 1..] {
            let d: f64 = 2.0 * v.iter().zip(&w[rank..]).map(|(x, y)| x * y).sum::<f64>() / vv;
            for (x, y) in v.iter().zip(&mut w[rank..]) {
                *y -= d * x;
            }
        }
        rank += 1;
    }
    (n - rank, all.len() - rank)
}
