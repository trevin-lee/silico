//! The five proofs asked of a solver of the core's own, and the same cases put to OndselSolver
//! (docs/roadmap/m8-assembly.md, decision 7). A spike: never merged.
//!
//!   solver-spike write CASES            every case, for spike/ondsel/cases.cpp to read
//!   solver-spike own ANSWERS            every case solved here, its answers in the same form
//!   solver-spike judge NAME=ANSWERS...  every file of answers judged alike, side by side
//!   solver-spike proofs                 freedoms, walks, and what's only this solver's
//!
//! Every number in a file is a double's bits, so nothing is lost in writing it.

mod cases;
mod math;
mod solve;

use cases::*;
use math::*;
use solve::{Kind, System};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::time::Instant;

/// The cases worked by hand; or, with SPIKE_FRESH, the drags made after both solvers were done.
fn hand() -> Vec<Case> {
    if sized() {
        sizes()
    } else if fresh() {
        fresh_drags()
    } else if limits() {
        limited_by_hand()
    } else {
        by_hand()
    }
}
/// With SPIKE_SIZES, the lift and the chain at four sizes.
fn sized() -> bool { std::env::var_os("SPIKE_SIZES").is_some() }
/// With SPIKE_LIMITS, the cases with limits and held values in their loops, and those at size.
fn limits() -> bool { std::env::var_os("SPIKE_LIMITS").is_some() }
fn fresh() -> bool { std::env::var_os("SPIKE_FRESH").is_some() }

/// With SPIKE_HALF, every case of its set that this solver holds, started halfway to where it
/// held it: what a person told to bring the parts nearer would have.
fn all() -> Vec<Case> {
    if std::env::var_os("SPIKE_HALF").is_none() {
        return whole_set();
    }
    let held = |c: Case| {
        let a = solve::solve(&c.sys, &c.start);
        (a.holds && c.drag.is_empty()).then(|| halfway(c, &a.poses))
    };
    whole_set().into_iter().filter_map(held).collect()
}

fn whole_set() -> Vec<Case> {
    let mut out = hand();
    if fresh() || sized() {
        return out;
    }
    if limits() {
        out.extend((0..1500).map(limited));
        return out;
    }
    out.extend((0..1000).map(|s| random(s, false)));
    out.extend((0..1000).map(|s| random(s, true)));
    out
}

fn bits(out: &mut String, xs: &[f64]) {
    for x in xs {
        let _ = write!(out, " {:016x}", x.to_bits());
    }
}
fn place(out: &mut String, p: &Pose) {
    bits(out, &p.p);
    for row in p.q.matrix() {
        bits(out, &row);
    }
}

fn write(path: &str) {
    let mut out = String::new();
    for c in all() {
        let _ = writeln!(out, "case {} {} {} {}", c.name, c.start.len(), c.sys.joints.len(), c.drag.len());
        for ((_, fixed), p) in c.sys.bodies.iter().zip(&c.start) {
            let _ = write!(out, "{}", u8::from(*fixed));
            place(&mut out, p);
            out.push('\n');
        }
        for j in &c.sys.joints {
            // As spike.cpp numbers them.
            let kind = match j.kind {
                Kind::Fixed => 0,
                Kind::Revolute => 1,
                Kind::Cylindrical => 2,
                Kind::Slider => 3,
                Kind::Ball => 4,
                Kind::Parallel => 5,
                Kind::Perpendicular => 6,
                Kind::Angle => 7,
                Kind::Planar => 8,
                Kind::Distance => 11,
            };
            let _ = write!(out, "{kind} {} {}", j.a, j.b);
            place(&mut out, &j.ma);
            place(&mut out, &j.mb);
            bits(&mut out, &[j.d]);
            for x in [j.travel.held, j.travel.min, j.travel.max, j.angle.held, j.angle.min, j.angle.max] {
                match x {
                    Some(x) => bits(&mut out, &[x]),
                    None => out.push_str(" -"),
                }
            }
            out.push('\n');
        }
        for (p, _) in &c.drag {
            let _ = write!(out, "{}", p.body);
            bits(&mut out, &p.at);
            bits(&mut out, &p.to);
            out.push('\n');
        }
    }
    std::fs::write(path, out).unwrap();
}

/// What a solver said, and its poses where it said they hold.
struct Said {
    how: String,
    ms: f64,
    poses: Option<Vec<Pose>>,
}
struct Answered {
    first: Said,
    steps: Vec<Said>,
    /// This solver's own count of steps.
    count: usize,
    nudges: usize,
}

fn own_answers(cases: &[Case]) -> Vec<Answered> {
    cases
        .iter()
        .map(|c| {
            let t = Instant::now();
            let a = solve::solve(&c.sys, &c.start);
            let ms = t.elapsed().as_secs_f64() * 1e3;
            let mut now = a.poses.clone();
            let first =
                Said { how: if a.holds { "ok" } else { "refused" }.into(), ms, poses: a.holds.then(|| a.poses.clone()) };
            let mut steps = Vec::new();
            let (mut count, mut most) = (a.steps, 0);
            for (pull, _) in &c.drag {
                let t = Instant::now();
                let a = solve::drag(&c.sys, &now, *pull);
                let ms = t.elapsed().as_secs_f64() * 1e3;
                now.clone_from(&a.poses);
                most = most.max(a.steps);
                steps.push(Said { how: if a.holds { "ok" } else { "refused" }.into(), ms, poses: a.holds.then_some(a.poses) });
            }
            if !steps.is_empty() {
                count = most;
            }
            Answered { first, steps, count, nudges: a.nudges }
        })
        .collect()
}

/// Without times, so two runs can be compared byte for byte; the times go beside it.
fn own(path: &str) {
    let mut cases = all();
    if let Ok(only) = std::env::var("SPIKE_ONLY") {
        cases.retain(|c| c.name == only);
    }
    let answers = own_answers(&cases);
    let (mut out, mut times) = (String::new(), String::new());
    for (c, a) in cases.iter().zip(&answers) {
        let _ = writeln!(out, "case {} {} {} {}", c.name, a.steps.len(), a.count, a.nudges);
        let _ = write!(times, "{}", c.name);
        for s in std::iter::once(&a.first).chain(&a.steps) {
            let _ = writeln!(out, "{}", s.how);
            let _ = write!(times, " {}", s.ms);
            for p in s.poses.iter().flatten() {
                out.push('p');
                place(&mut out, p);
                out.push('\n');
            }
        }
        times.push('\n');
    }
    std::fs::write(path, out).unwrap();
    std::fs::write(format!("{path}.times"), times).unwrap();
}

fn read(path: &str, cases: &[Case]) -> Vec<Answered> {
    let text = std::fs::read_to_string(path).unwrap();
    let times = std::fs::read_to_string(format!("{path}.times")).unwrap();
    let mut ms: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
    for l in times.lines() {
        let mut w = l.split_whitespace();
        if let Some(name) = w.next() {
            ms.insert(name, w.filter_map(|x| x.parse().ok()).collect());
        }
    }
    let mut found: BTreeMap<String, Answered> = BTreeMap::new();
    let mut name = String::new();
    let mut said: Vec<Said> = Vec::new();
    let (mut count, mut nudges) = (0, 0);
    let mut close = |name: &str, said: Vec<Said>, count, nudges| {
        let mut said = said.into_iter();
        if let Some(first) = said.next() {
            found.insert(name.to_string(), Answered { first, steps: said.collect(), count, nudges });
        }
    };
    for l in text.lines() {
        let w: Vec<&str> = l.split_whitespace().collect();
        match w.first() {
            Some(&"case") => {
                close(&name, std::mem::take(&mut said), count, nudges);
                name = w[1].to_string();
                count = w.get(3).map_or(0, |x| x.parse().unwrap());
                nudges = w.get(4).map_or(0, |x| x.parse().unwrap());
            }
            Some(&"p") => {
                let x: Vec<f64> = w[1..].iter().map(|h| f64::from_bits(u64::from_str_radix(h, 16).unwrap())).collect();
                let m = [[x[3], x[4], x[5]], [x[6], x[7], x[8]], [x[9], x[10], x[11]]];
                let mut square = 0.0f64;
                for i in 0..3 {
                    for j in 0..3 {
                        square = square.max((dot(m[i], m[j]) - f64::from(u8::from(i == j))).abs());
                    }
                }
                // Not a turn at all: no place.
                let p = if square < 1e-9 && x.iter().all(|x| x.is_finite()) {
                    Pose { p: [x[0], x[1], x[2]], q: Q::from_matrix(&m) }
                } else {
                    Pose { p: [f64::NAN; 3], q: Q::ONE }
                };
                said.last_mut().unwrap().poses.get_or_insert_default().push(p);
            }
            Some(how) => {
                let t = ms.get(name.as_str()).and_then(|m| m.get(said.len())).copied().unwrap_or(0.0);
                said.push(Said { how: (*how).to_string(), ms: t, poses: None });
            }
            None => {}
        }
    }
    close(&name, said, count, nudges);
    cases
        .iter()
        .map(|c| {
            found.remove(&c.name).unwrap_or(Answered {
                first: Said { how: "missing".into(), ms: 0.0, poses: None },
                steps: Vec::new(),
                count: 0,
                nudges: 0,
            })
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Verdict {
    Right,
    /// Every joint holds but one facing the other way along its axis.
    Faced,
    /// Every joint holds, on a grounded part that moved.
    Moved,
    /// In a drag, every joint holds, and the point is over 0.1 mm from where it should be.
    Lags,
    /// Said to hold, and doesn't, or holds somewhere other than it should.
    Wrong,
    Refused,
    Hung,
    Crashed,
}
use Verdict::*;
impl Verdict {
    fn word(self) -> &'static str {
        match self {
            Right => "right",
            Faced => "faces back",
            Moved => "ground moved",
            Lags => "lags",
            Wrong => "WRONG",
            Refused => "refused",
            Hung => "HUNG",
            Crashed => "CRASHED",
        }
    }
}

fn scale(c: &Case) -> f64 {
    let far = |p: &Pose| p.p.iter().fold(0.0f64, |m, x| m.max(x.abs()));
    let ends = c.sys.joints.iter().flat_map(|j| [far(&j.ma), far(&j.mb), if j.kind == Kind::Angle { 0.0 } else { j.d.abs() }]);
    c.start.iter().map(far).chain(ends).fold(0.0, f64::max)
}

/// A joint holds to 1e-6 mm, or a billionth of the assembly, and to 1e-6 of a sine.
fn holds(c: &Case, sys: &System, poses: &[Pose]) -> Verdict {
    let tol = (1e-9 * scale(c)).max(1e-6);
    let ok = |(l, a): (f64, f64)| l <= tol && a <= 1e-6;
    if poses.len() != c.start.len() || !ok(miss(sys, poses, false)) {
        return Wrong;
    }
    for (b, (_, fixed)) in sys.bodies.iter().enumerate() {
        let (p, q) = (&poses[b], &c.start[b]);
        let (m, n) = (p.q.matrix(), q.q.matrix());
        let turned = (0..3).map(|i| norm(sub(m[i], n[i]))).fold(0.0, f64::max);
        if *fixed && !(norm(sub(p.p, q.p)) <= tol && turned <= 1e-6) {
            return Moved;
        }
    }
    if ok(miss(sys, poses, true)) { Right } else { Faced }
}

fn judge_said(c: &Case, s: &Said, check: Option<&Check>, near: f64, refuse: bool) -> (Verdict, f64) {
    match (s.how.as_str(), &s.poses) {
        ("ok", Some(p)) => {
            if refuse {
                return (Wrong, f64::NAN);
            }
            let v = holds(c, &c.sys, p);
            let off = check.map_or(0.0, |k| if p.len() == c.start.len() { k(p) } else { f64::INFINITY });
            (if v != Wrong && !(off <= near) { Wrong } else { v }, off)
        }
        ("hang", _) => (Hung, f64::NAN),
        ("crash" | "missing", _) => (Crashed, f64::NAN),
        _ => (if refuse { Right } else { Refused }, f64::NAN),
    }
}

fn judge_case(c: &Case, a: &Answered) -> (Verdict, f64, usize) {
    let near = (1e-9 * scale(c)).max(1e-6);
    let (first, off) = match &c.right {
        Want::Holds(k) => judge_said(c, &a.first, Some(k), near, false),
        Want::Refused => judge_said(c, &a.first, None, near, true),
    };
    if c.drag.is_empty() || first != Right {
        return (first, off, 0);
    }
    // Under a drag every joint holds as ever, and the point is within 0.1 mm of where it
    // should be: OndselSolver weighs the cursor against every part's staying put.
    let (mut worst, mut far, mut bad) = (Right, 0.0f64, 0);
    for (s, (_, k)) in a.steps.iter().zip(&c.drag) {
        let (v, off) = judge_said(c, s, Some(k), f64::INFINITY, false);
        let v = if v == Right && !(off <= 0.1) { Lags } else { v };
        worst = worst.max(v);
        far = far.max(if off.is_nan() { f64::INFINITY } else { off });
        bad += usize::from(v != Right);
    }
    if a.steps.len() < c.drag.len() {
        bad += c.drag.len() - a.steps.len();
        worst = worst.max(Crashed);
    }
    (worst, far, bad)
}

/// How far one place is turned from another, in degrees.
fn turn(p: &Pose, q: &Pose) -> f64 {
    let (m, n) = (p.q.matrix(), q.q.matrix());
    // The two matrices' difference is √8 times the sine of half the turn.
    let far = (0..3).map(|i| dot(sub(m[i], n[i]), sub(m[i], n[i]))).sum::<f64>().sqrt();
    2.0 * (far / 8f64.sqrt()).min(1.0).asin().to_degrees()
}

fn median(mut x: Vec<f64>) -> (f64, f64) {
    x.sort_by(f64::total_cmp);
    if x.is_empty() { (0.0, 0.0) } else { (x[x.len() / 2], x[x.len() - 1]) }
}

fn judge(files: &[String]) {
    let cases = all();
    let hand = hand().len();
    let read: Vec<(String, Vec<Answered>)> = files
        .iter()
        .map(|f| {
            let (name, path) = f.split_once('=').unwrap();
            (name.to_string(), read(path, &cases))
        })
        .collect();
    let verdicts: Vec<Vec<(Verdict, f64, usize)>> =
        read.iter().map(|(_, a)| cases.iter().zip(a).map(|(c, a)| judge_case(c, a)).collect()).collect();
    println!("BY HAND");
    for i in 0..hand {
        println!("{}: {}", cases[i].name, cases[i].what);
        for (k, (name, a)) in read.iter().enumerate() {
            let (v, off, bad) = verdicts[k][i];
            let mut line = format!("    {name:<10} {}", v.word());
            if !cases[i].drag.is_empty() {
                let (m, most) = median(a[i].steps.iter().map(|s| s.ms).collect());
                let _ = write!(line, ", {bad} of {} steps not right, farthest {off:.3e} mm, a step {m:.3} ms, worst {most:.3}", cases[i].drag.len());
                let mut last = a[i].first.poses.as_ref();
                let (mut turned, mut over) = (0.0f64, [0; 3]);
                for s in &a[i].steps {
                    if let (Some(p), Some(q)) = (last, &s.poses) {
                        let most = p.iter().zip(q).map(|(p, q)| turn(p, q)).fold(0.0, f64::max);
                        turned = turned.max(most);
                        for (n, limit) in over.iter_mut().zip([10.0, 20.0, 45.0]) {
                            *n += usize::from(most > limit);
                        }
                    }
                    last = s.poses.as_ref().or(last);
                }
                let _ = write!(line, ", a part turned {turned:.1} deg at most in one, over 10, 20, and 45 in {over:?}");
            } else if off.is_finite() {
                let _ = write!(line, ", off by {off:.3e}");
            }
            if let (Wrong, Some(p)) = (v, &a[i].first.poses) {
                let (l, t) = miss(&cases[i].sys, p, false);
                let _ = write!(line, ", its worst joint {l:.3e} mm and {t:.3e} of a sine out");
            }
            let _ = write!(line, ", solve {:.3} ms", a[i].first.ms);
            if a[i].count > 0 {
                let _ = write!(line, ", {} steps, {} nudges", a[i].count, a[i].nudges);
            }
            println!("{line}");
        }
    }
    println!("\nAT RANDOM");
    let mut families: BTreeMap<(bool, String), Vec<usize>> = BTreeMap::new();
    for (i, c) in cases.iter().enumerate().skip(hand) {
        families.entry((c.name.starts_with("nine"), c.what.clone())).or_default().push(i);
        // The spike's thousand, those made of the plan's nine joints alone.
        if c.name.starts_with("random") && c.sys.joints.iter().all(|j| j.kind != Kind::Distance) {
            families.entry((false, format!("{}, nine only", c.what))).or_default().push(i);
        }
    }
    for ((nine, family), at) in &families {
        println!("{} {family}: {}", if *nine { "fresh thousand," } else { "spike's thousand," }, at.len());
        for (k, (name, a)) in read.iter().enumerate() {
            let mut count: BTreeMap<Verdict, usize> = BTreeMap::new();
            for i in at {
                *count.entry(verdicts[k][*i].0).or_default() += 1;
            }
            let (m, most) = median(at.iter().map(|i| a[*i].first.ms).collect());
            let words: Vec<String> = count.iter().map(|(v, n)| format!("{n} {}", v.word())).collect();
            println!("    {name:<10} {}; median {m:.3} ms, worst {most:.3}", words.join(", "));
        }
    }
    // What the first file (this solver's) refused that another held, every joint, on a ground
    // that stayed.
    for k in 1..read.len() {
        let held = |v: Verdict| matches!(v, Right | Faced);
        let missed: Vec<&str> = (hand..cases.len()).filter(|i| held(verdicts[k][*i].0) && !held(verdicts[0][*i].0)).map(|i| cases[i].name.as_str()).collect();
        let more = (hand..cases.len()).filter(|i| held(verdicts[0][*i].0) && !held(verdicts[k][*i].0)).count();
        let faced = missed.iter().filter(|n| cases.iter().zip(&verdicts[k]).any(|(c, v)| c.name == **n && v.0 == Faced)).count();
        println!("{} held {} that {} didn't ({faced} of them facing back), and missed {more} it held: {}", read[k].0, missed.len(), read[0].0, missed.iter().take(12).copied().collect::<Vec<_>>().join(" "));
    }
    // How far each moves what it was given: the joints' places, root mean square, where both hold.
    let moved = |i: usize, x: &[Pose]| {
        let c = &cases[i];
        let (mut sum, mut n) = (0.0, 0.0);
        for j in &c.sys.joints {
            for (b, m) in [(j.a, j.ma), (j.b, j.mb)] {
                if !c.sys.bodies[b].1 {
                    let d = norm(sub(x[b].times(m).p, c.start[b].times(m).p));
                    sum += d * d;
                    n += 1.0;
                }
            }
        }
        (sum / f64::max(n, 1.0)).sqrt()
    };
    // And its free parts' origins, and how far they turned.
    let gone = |i: usize, x: &[Pose]| {
        let c = &cases[i];
        let free: Vec<usize> = (0..x.len()).filter(|b| !c.sys.bodies[*b].1).collect();
        let mean = |v: Vec<f64>| (v.iter().map(|v| v * v).sum::<f64>() / f64::max(v.len() as f64, 1.0)).sqrt();
        (
            mean(free.iter().map(|b| norm(sub(x[*b].p, c.start[*b].p))).collect()),
            mean(free.iter().map(|b| turn(&x[*b], &c.start[*b])).collect()),
        )
    };
    for k in 1..read.len() {
        let (mut origins, mut turns) = ([0; 3], [0; 3]);
        for i in hand..cases.len() {
            if !cases[i].what.starts_with("solvable") || ![0, k].iter().all(|k| matches!(verdicts[*k][i].0, Right | Faced)) {
                continue;
            }
            let at = |k: usize| read[k].1[i].first.poses.as_ref().map_or((0.0, 0.0), |p| gone(i, p));
            let (ours, theirs) = (at(0), at(k));
            for (n, a, b) in [(&mut origins, ours.0, theirs.0), (&mut turns, ours.1, theirs.1)] {
                n[if a < b * 0.99 { 0 } else if a > b * 1.01 { 1 } else { 2 }] += 1;
            }
        }
        println!("where both hold: {} moves the parts' origins less than {} in {}, more in {}, alike in {}; turns them less in {}, more in {}, alike in {}", read[0].0, read[k].0, origins[0], origins[1], origins[2], turns[0], turns[1], turns[2]);
    }
    for k in 1..read.len() {
        for far in [false, true] {
            let word = if far { "far" } else { "near" };
            let (mut less, mut more, mut alike, mut most) = (0, 0, 0, (0.0f64, ""));
            for i in hand..cases.len() {
                let both = [0, k].iter().all(|k| matches!(verdicts[*k][i].0, Right | Faced));
                if !both || !cases[i].what.starts_with("solvable") || !cases[i].what.contains(word) {
                    continue;
                }
                let at = |k: usize| read[k].1[i].first.poses.as_ref().map_or(0.0, |p| moved(i, p));
                let (ours, theirs) = (at(0), at(k));
                if ours < theirs * 0.99 { less += 1 } else if ours > theirs * 1.01 { more += 1 } else { alike += 1 }
                if ours - theirs > most.0 {
                    most = (ours - theirs, cases[i].name.as_str());
                }
            }
            println!("{word}, where both hold: {} moves the joints' places less than {} in {less}, more in {more}, alike in {alike}; at worst {:.3} mm more ({})", read[0].0, read[k].0, most.0, most.1);
        }
    }
    for (k, (name, _)) in read.iter().enumerate() {
        let list = |v: Verdict| (hand..cases.len()).filter(|i| verdicts[k][*i].0 == v).map(|i| cases[i].name.as_str()).take(14).collect::<Vec<_>>().join(" ");
        println!("{name}: wrong {}; hung {}; crashed {}", list(Wrong), list(Hung), list(Crashed));
    }
    // How far off the wrong answers are, so none is called wrong for being just past the line.
    for (k, (name, a)) in read.iter().enumerate() {
        let mut out: Vec<f64> = (hand..cases.len())
            .filter(|i| verdicts[k][*i].0 == Wrong)
            .filter_map(|i| a[i].first.poses.as_ref().map(|p| miss(&cases[i].sys, p, false)))
            .map(|(l, t)| l.max(t))
            .collect();
        out.sort_by(f64::total_cmp);
        if let (Some(least), Some(tenth), Some(half)) = (out.first(), out.get(out.len() / 10), out.get(out.len() / 2)) {
            println!("{name}: {} wrong, their worst joints out by {least:.3e} mm or of a sine at least, a tenth under {tenth:.3e}, half under {half:.3e}", out.len());
        }
    }
    let most = read[0].1.iter().map(|a| a.count).max().unwrap_or(0);
    println!("{}: the most steps any case took, {most} (bound {})", read[0].0, solve::MOST_STEPS * (1 + solve::MOST_NUDGES));
}

/// What only this solver has: its count of freedoms, its walk to a held value, what a second
/// solve moves, and which joints it names.
fn proofs() {
    println!("FREEDOMS (worked by hand: free, repeated)");
    let cases = by_hand();
    let want: BTreeMap<&str, (usize, usize)> = [
        // 6 a part, less 5 a hinge or slider, 6 a fixed joint.
        ("hinge", (1, 0)),
        ("slider", (1, 0)),
        ("fourbar", (1, 3)), // 18 − 20 = −2, and one turns
        ("door", (1, 5)),
        ("elbow-up", (0, 3)),
        ("parallelogram", (2, 4)), // folded flat, an instant of two
        ("fixed-60", (0, 0)),
        ("square", (5, 0)),
        ("lean", (5, 0)),
        ("scissor-101", (1, 0)), // its repeats worked below
    ]
    .into();
    for c in &cases {
        let Some(w) = want.get(c.name.as_str()) else { continue };
        let a = solve::solve(&c.sys, &c.start);
        let t = Instant::now();
        let got = solve::freedoms(&c.sys, &a.poses);
        let ms = t.elapsed().as_secs_f64() * 1e3;
        // The lift: 101 free parts, 5 equations a joint, 200 joints (50 middles, 2 feet, 98
        // between, and the way, which is 151): 606 unknowns, so 755 − 605 repeat.
        let w = if c.name == "scissor-101" { (1, 5 * c.sys.joints.len() - (6 * 101 - 1)) } else { *w };
        println!("    {} {got:?}, by hand {w:?}{} in {ms:.2} ms", c.name, if got == w { "" } else { "  <-- DIFFERS" });
    }
    println!("WALKS of a held crank, five degrees at a time");
    let start = slider_crank(60.0);
    let mut poses = start.start.clone();
    for (to, name) in [(90.0, "on"), (180.0, "to its far end"), (0.0, "back to its near end"), (-90.0, "under"), (60.0, "home")] {
        let t = Instant::now();
        let a = solve::walk(&start.sys, &poses, 0, to * DEG, true);
        let ms = t.elapsed().as_secs_f64() * 1e3;
        println!("    {name}, {to}: {} the pin at {:.9}, by hand {:.9}, {} steps, {ms:.2} ms", a.holds, a.poses[3].p[0], pin(to), a.steps);
        poses = a.poses;
    }
    println!("AGAIN from the answer, and from it rounded to 1e-6 mm");
    let (mut again, mut rounded, mut n) = (0.0f64, 0.0f64, 0);
    for c in all() {
        let a = solve::solve(&c.sys, &c.start);
        if !a.holds {
            continue;
        }
        n += 1;
        let far = |x: &[Pose]| x.iter().zip(&a.poses).map(|(p, q)| norm(sub(p.p, q.p))).fold(0.0, f64::max);
        let b = solve::solve(&c.sys, &a.poses);
        again = again.max(if b.holds { far(&b.poses) } else { f64::INFINITY });
        let r: Vec<Pose> = a.poses.iter().enumerate().map(|(i, p)| if c.sys.bodies[i].1 { *p } else {
            let to = |x: f64, g: f64| (x / g).round() * g;
            Pose { p: p.p.map(|x| to(x, 1e-6)), q: Q(p.q.0.map(|x| to(x, 1e-9))).unit() }
        }).collect();
        let b = solve::solve(&c.sys, &r);
        rounded = rounded.max(if b.holds { far(&b.poses) } else { f64::INFINITY });
    }
    println!("    {n} answers: again moves {again:.3e} mm at most; rounded, {rounded:.3e}");
    println!("AT SIZE, what can't hold: how long it takes to say so");
    let mut lift = scissor(50, 40.0);
    lift.joint("too-high", Kind::Ball, 0, Pose::at([0.0, 6000.0, 0.0]), 100, Pose::at([50.0, 0.0, 0.0]), 0.0);
    let mut reach = chain(100);
    reach.joint("too-far", Kind::Revolute, 0, Pose::at([1100.0, 0.0, 0.0]), 100, Pose::at([10.0, 0.0, 0.0]), 0.0);
    // And what can: the chain's end pinned 600 mm out, its 101 pins one loop.
    let mut loop_ = chain(100);
    loop_.joint("shut", Kind::Revolute, 0, Pose::at([600.0, 0.0, 0.0]), 100, Pose::at([10.0, 0.0, 0.0]), 0.0);
    for (what, m) in [("a lift 1 m short", lift), ("a chain 100 mm short", reach), ("a chain with slack", loop_)] {
        let t = Instant::now();
        let a = solve::solve(&m.sys, &m.start);
        let ms = t.elapsed().as_secs_f64() * 1e3;
        println!("    {what}: {} after {} steps, {} nudges, {ms:.1} ms", if a.holds { "holds" } else { "refused" }, a.steps, a.nudges);
    }
    println!("WHICH JOINTS, at the least error found");
    for c in &cases {
        if !matches!(c.right, Want::Refused) {
            continue;
        }
        let (a, near) = solve::solve_near(&c.sys, &c.start);
        let e: Vec<String> = c.sys.joints.iter().zip(solve::errors(&c.sys, &near)).filter(|(_, (l, a))| *l > 1e-6 || *a > 1e-9).map(|(j, (l, a))| format!("{} {l:.3} mm {:.3} deg", j.name, a / DEG)).collect();
        println!("    {} {}: {}", c.name, if a.holds { "HOLDS" } else { "refused" }, e.join(", "));
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("write") => write(&args[1]),
        Some("own") => own(&args[1]),
        Some("judge") => judge(&args[1..]),
        Some("proofs") => proofs(),
        _ => eprintln!("write, own, judge, or proofs"),
    }
}
