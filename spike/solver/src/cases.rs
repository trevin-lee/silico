//! The cases both solvers get, each with what's right worked by hand, and the judge, which
//! reads poses alone and shares nothing with the solver but vectors.

use crate::math::*;
use crate::solve::{Coordinate, Joint, Kind, Pull, System};

/// How far an answer is from the one worked by hand, in mm (or, for a direction, its miss).
pub type Check = Box<dyn Fn(&[Pose]) -> f64>;

pub enum Want {
    /// Every joint holds, and this check is within 1e-6.
    Holds(Check),
    /// No poses can hold it: an answer that says it holds is wrong.
    Refused,
}

pub struct Case {
    pub name: String,
    pub what: String,
    pub sys: System,
    pub start: Vec<Pose>,
    pub right: Want,
    /// A pull, step by step, and what's right after each.
    pub drag: Vec<(Pull, Check)>,
}

pub struct Build {
    pub sys: System,
    pub start: Vec<Pose>,
}

impl Build {
    pub fn new() -> Build { Build { sys: System::default(), start: Vec::new() } }
    pub fn ground(&mut self, name: &str) -> usize { self.body(name, Pose::ZERO, true) }
    pub fn part(&mut self, name: &str, at: Pose) -> usize { self.body(name, at, false) }
    pub fn body(&mut self, name: &str, at: Pose, fixed: bool) -> usize {
        self.sys.bodies.push((name.to_string(), fixed));
        self.start.push(at);
        self.start.len() - 1
    }
    pub fn joint(&mut self, name: &str, kind: Kind, a: usize, ma: Pose, b: usize, mb: Pose, d: f64) -> usize {
        self.sys.joints.push(Joint {
            name: name.to_string(),
            kind,
            a,
            b,
            ma,
            mb,
            d,
            travel: Coordinate::default(),
            angle: Coordinate::default(),
        });
        self.sys.joints.len() - 1
    }
    fn case(self, name: &str, what: &str, right: Want) -> Case {
        Case { name: name.into(), what: what.into(), sys: self.sys, start: self.start, right, drag: Vec::new() }
    }
}

fn at(x: f64, y: f64, z: f64) -> Pose { Pose::at([x, y, z]) }
fn turned(x: f64, y: f64, z: f64, q: Q) -> Pose { Pose { p: [x, y, z], q } }
/// z along the world's x, x along its y.
pub fn rail() -> Q { Q::from_matrix(&[[0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]) }

fn place(b: usize, p: V) -> Check { Box::new(move |x| norm(sub(x[b].p, p))) }
/// A body at `p` and turned as `q`.
fn whole(b: usize, p: V, q: Q) -> Check {
    Box::new(move |x| {
        let (m, w) = (x[b].q.matrix(), q.matrix());
        (0..3).map(|c| norm(sub(column(&m, c), column(&w, c)))).fold(norm(sub(x[b].p, p)), f64::max)
    })
}
fn any() -> Check { Box::new(|_| 0.0) }

/// Where the circle about `b` of radius `rb` meets the one about (d, 0) of radius `rc`, above.
fn meet(b: [f64; 2], rb: f64, d: f64, rc: f64) -> [f64; 2] {
    let (ex, ey) = (d - b[0], -b[1]);
    let l = (ex * ex + ey * ey).sqrt();
    let x = (l * l + rb * rb - rc * rc) / (2.0 * l);
    let h = (rb * rb - x * x).sqrt();
    [b[0] + (x * ex - h * ey) / l, b[1] + (x * ey + h * ex) / l]
}
fn bearing(from: [f64; 2], to: [f64; 2]) -> Q { Q::exp([0.0, 0.0, libm::atan2(to[1] - from[1], to[0] - from[0])]) }

/// Cranks of 40 and 80 and a coupler of 100 on pivots 100 apart, `s` times over, the crank at
/// 60 degrees, each part then out of place by `out` mm times s, and 3 and 2 degrees.
fn fourbar(s: f64, out: f64) -> Build {
    use Kind::Revolute;
    let b = [40.0 * s * libm::cos(60.0 * DEG), 40.0 * s * libm::sin(60.0 * DEG)];
    let c = meet(b, 100.0 * s, 100.0 * s, 80.0 * s);
    let off = |q: Q, k: f64| if out == 0.0 { q } else { q.times(about(0, 3.0 * k)).times(about(2, 2.0 * k)) };
    let o = out * s;
    let mut m = Build::new();
    let g = m.ground("ground");
    let crank = m.part("crank", turned(o, -o, o / 2.0, off(about(2, 60.0), 1.0)));
    let coupler = m.part("coupler", turned(b[0] - o, b[1], o, off(bearing(b, c), -1.0)));
    let rocker = m.part("rocker", turned(100.0 * s + o, o, -o, off(bearing([100.0 * s, 0.0], c), 1.0)));
    m.joint("A", Revolute, g, Pose::ZERO, crank, Pose::ZERO, 0.0);
    m.joint("B", Revolute, crank, at(40.0 * s, 0.0, 0.0), coupler, Pose::ZERO, 0.0);
    m.joint("C", Revolute, coupler, at(100.0 * s, 0.0, 0.0), rocker, at(80.0 * s, 0.0, 0.0), 0.0);
    m.joint("D", Revolute, rocker, Pose::ZERO, g, at(100.0 * s, 0.0, 0.0), 0.0);
    m
}

/// The linkage closed as it was drawn: C above the line of the pivots, wherever the crank is.
fn closed(s: f64) -> Check {
    Box::new(move |x| {
        let b = apply(&x[1].q.matrix(), [40.0 * s, 0.0, 0.0]);
        let c = meet([b[0], b[1]], 100.0 * s, 100.0 * s, 80.0 * s);
        let is = add(x[3].p, apply(&x[3].q.matrix(), [80.0 * s, 0.0, 0.0]));
        norm(sub(is, [c[0], c[1], 0.0])) / s
    })
}

/// A door on two hinges 100 mm apart, the upper one's place on the door `second`.
fn door(second: V) -> Build {
    let mut m = Build::new();
    let f = m.ground("frame");
    let d = m.part("door", turned(2.0, 1.0, -3.0, about(2, 25.0).times(about(1, 4.0))));
    m.joint("lower", Kind::Revolute, f, Pose::ZERO, d, Pose::ZERO, 0.0);
    m.joint("upper", Kind::Revolute, f, at(0.0, 0.0, 100.0), d, Pose::at(second), 0.0);
    m
}

/// Links of `p` and `q` between pins 100 apart, the first starting `up` mm high at its middle.
fn links(p: f64, q: f64, up: f64) -> Build {
    use Kind::Revolute;
    let a = libm::atan2(up, 50.0);
    let mut m = Build::new();
    let g = m.ground("ground");
    let one = m.part("first", turned(0.0, 0.0, 0.0, Q::exp([0.0, 0.0, a])));
    let two = m.part("second", turned(50.0, up, 0.0, Q::exp([0.0, 0.0, -a])));
    m.joint("A", Revolute, g, Pose::ZERO, one, Pose::ZERO, 0.0);
    m.joint("B", Revolute, one, at(p, 0.0, 0.0), two, Pose::ZERO, 0.0);
    m.joint("C", Revolute, two, at(q, 0.0, 0.0), g, at(100.0, 0.0, 0.0), 0.0);
    m
}

/// A slider-crank: a 40 mm crank, a 100 mm rod, a slider along x, the crank at `degrees`.
pub fn slider_crank(degrees: f64) -> Build {
    use Kind::{Revolute, Slider};
    let (s, c) = (libm::sin(degrees * DEG), libm::cos(degrees * DEG));
    let b = [40.0 * c, 40.0 * s];
    let x = pin(degrees);
    let mut m = Build::new();
    let g = m.ground("frame");
    let crank = m.part("crank", turned(0.0, 0.0, 0.0, about(2, degrees)));
    let rod = m.part("rod", turned(b[0], b[1], 0.0, bearing(b, [x, 0.0])));
    let slide = m.part("slider", at(x, 0.0, 0.0));
    m.joint("A", Revolute, g, Pose::ZERO, crank, Pose::ZERO, 0.0);
    m.joint("B", Revolute, crank, at(40.0, 0.0, 0.0), rod, Pose::ZERO, 0.0);
    m.joint("C", Revolute, rod, at(100.0, 0.0, 0.0), slide, Pose::ZERO, 0.0);
    m.joint("way", Slider, g, Pose { p: [0.0; 3], q: rail() }, slide, Pose { p: [0.0; 3], q: rail() }, 0.0);
    m
}
/// Where its slider's pin stands: r cos θ + √(l² − r² sin² θ).
pub fn pin(degrees: f64) -> f64 {
    let (s, c) = (libm::sin(degrees * DEG), libm::cos(degrees * DEG));
    40.0 * c + (100.0 * 100.0 - 1600.0 * s * s).sqrt()
}

/// A scissor lift: `stages` crossed pairs of 100 mm bars on a slide, at `degrees` from flat.
/// Two bars a stage and the slide: 6 (2n + 1) unknowns, one freedom.
pub fn scissor(stages: usize, degrees: f64) -> Build {
    use Kind::{Revolute, Slider};
    let (w, h) = (100.0 * libm::cos(degrees * DEG), 100.0 * libm::sin(degrees * DEG));
    let mut m = Build::new();
    let g = m.ground("base");
    let slide = m.part("slide", at(w, 0.0, 0.0));
    m.joint("way", Slider, g, Pose { p: [0.0; 3], q: rail() }, slide, Pose { p: [0.0; 3], q: rail() }, 0.0);
    // Each bar's origin its middle, its x along it.
    let mid = Pose::ZERO;
    let (foot, head) = (at(-50.0, 0.0, 0.0), at(50.0, 0.0, 0.0));
    let mut below = None;
    for i in 0..stages {
        let y = (i as f64 + 0.5) * h;
        let a = m.part(&format!("a{i:03}"), turned(w / 2.0, y, 0.0, about(2, degrees)));
        let b = m.part(&format!("b{i:03}"), turned(w / 2.0, y, 0.0, about(2, 180.0 - degrees)));
        m.joint(&format!("mid{i:03}"), Revolute, a, mid, b, mid, 0.0);
        match below {
            None => {
                m.joint("foot", Revolute, g, Pose::ZERO, a, foot, 0.0);
                m.joint("ride", Revolute, slide, Pose::ZERO, b, foot, 0.0);
            }
            Some((pa, pb)) => {
                m.joint(&format!("left{i:03}"), Revolute, pb, head, a, foot, 0.0);
                m.joint(&format!("right{i:03}"), Revolute, pa, head, b, foot, 0.0);
            }
        }
        below = Some((a, b));
    }
    m
}
/// Every bar's middle where `degrees` puts it.
fn scissor_at(stages: usize, degrees: f64) -> Check {
    let (w, h) = (100.0 * libm::cos(degrees * DEG), 100.0 * libm::sin(degrees * DEG));
    Box::new(move |x| {
        let mut worst = norm(sub(x[1].p, [w, 0.0, 0.0]));
        for i in 0..stages {
            for k in 0..2 {
                worst = worst.max(norm(sub(x[2 + 2 * i + k].p, [w / 2.0, (i as f64 + 0.5) * h, 0.0])));
            }
        }
        worst
    })
}

/// Links of 10 mm end to end on hinges, the first on the ground, in a zigzag of 20 degrees.
pub fn chain(n: usize) -> Build {
    let mut m = Build::new();
    let mut last = (m.ground("ground"), Pose::ZERO);
    let mut p = [0.0; 3];
    for i in 0..n {
        let q = about(2, if i % 2 == 0 { 20.0 } else { -20.0 });
        let b = m.part(&format!("link{i:03}"), Pose { p, q });
        m.joint(&format!("pin{i:03}"), Kind::Revolute, last.0, last.1, b, Pose::ZERO, 0.0);
        p = add(p, apply(&q.matrix(), [10.0, 0.0, 0.0]));
        last = (b, at(10.0, 0.0, 0.0));
    }
    m
}

/// `m` with every free part out of place by up to `mm` along each axis and about `degrees`.
pub fn jolted(mut m: Build, mm: f64, degrees: f64, seed: u64) -> Build {
    let mut g = Rng(seed);
    for (b, p) in m.start.iter_mut().enumerate() {
        if !m.sys.bodies[b].1 {
            *p = Pose { p: add(p.p, g.v(mm)), q: p.q.times(Q::exp(g.v(degrees * DEG))) };
        }
    }
    m
}

pub fn by_hand() -> Vec<Case> {
    use Kind::*;
    use Want::*;
    let mut out = Vec::new();
    let one = |kind, start: Pose, d: f64| {
        let mut m = Build::new();
        let g = m.ground("ground");
        let b = m.part("block", start);
        m.joint("joint", kind, g, Pose::ZERO, b, Pose::ZERO, d);
        m
    };
    let upright = |b: usize| -> Check {
        Box::new(move |x| norm(x[b].p).max(norm(sub(column(&x[b].q.matrix(), 2), [0.0, 0.0, 1.0]))))
    };

    out.push(one(Revolute, turned(3.0, -2.0, 5.0, about(2, 30.0).times(about(0, 10.0))), 0.0)
        .case("hinge", "a hinge, 6 mm and 10 degrees out: at the pin, upright", Holds(upright(1))));

    let slider = |x: f64| {
        let mut m = Build::new();
        let g = m.ground("rail");
        let b = m.part("block", turned(x, 4.0, 3.0, about(2, 20.0)));
        let r = Pose { p: [0.0; 3], q: rail() };
        m.joint("slide", Slider, g, r, b, r, 0.0);
        m
    };
    out.push(slider(10.0).case("slider", "a slider, 5 mm off its rail: (10, 0, 0)", Holds(whole(1, [10.0, 0.0, 0.0], Q::ONE))));
    let mut m = slider(10.0);
    m.sys.joints[0].travel.max = Some(5.0);
    out.push(m.case("slider-limit", "the same with a limit of 5 mm: (5, 0, 0)", Holds(whole(1, [5.0, 0.0, 0.0], Q::ONE))));

    out.push(fourbar(1.0, 1.0).case("fourbar", "a four-bar linkage: closes", Holds(closed(1.0))));
    out.push(door([0.0, 0.0, 100.0]).case("door", "A DOOR ON TWO MATCHING HINGES: upright on its frame", Holds(upright(1))));
    out.push(links(70.0, 70.0, 20.0).case("elbow-up", "two 70 mm links over 100, bent up: (50, 48.989795)", Holds(place(2, [50.0, 2400f64.sqrt(), 0.0]))));
    out.push(links(70.0, 70.0, -20.0).case("elbow-down", "the same bent down: (50, -48.989795)", Holds(place(2, [50.0, -(2400f64.sqrt()), 0.0]))));
    out.push(links(70.0, 70.0, 0.0).case("elbow-flat", "the same lying straight: either elbow",
        Holds(Box::new(|x| (x[2].p[0] - 50.0).abs().max(((x[2].p[1] * x[2].p[1] + x[2].p[2] * x[2].p[2]).sqrt() - 2400f64.sqrt()).abs())))));
    // Two circles that only touch: an error e in length leaves √e of play, so to 1e-3.
    out.push(links(60.0, 40.0, 20.0).case("just-reach", "links of 60 and 40 over 100: straight, just",
        Holds(Box::new(|x| 1e-3 * norm(sub(x[2].p, [60.0, 0.0, 0.0]))))));
    let mut m = Build::new();
    let g = m.ground("ground");
    let (a, b, c) = (m.part("crank", Pose::ZERO), m.part("coupler", at(40.0, 0.0, 0.0)), m.part("rocker", at(100.0, 0.0, 0.0)));
    m.joint("A", Revolute, g, Pose::ZERO, a, Pose::ZERO, 0.0);
    m.joint("B", Revolute, a, at(40.0, 0.0, 0.0), b, Pose::ZERO, 0.0);
    m.joint("C", Revolute, b, at(100.0, 0.0, 0.0), c, at(40.0, 0.0, 0.0), 0.0);
    m.joint("D", Revolute, c, Pose::ZERO, g, at(100.0, 0.0, 0.0), 0.0);
    out.push(m.case("parallelogram", "a parallelogram folded flat: holds as it is", Holds(place(3, [100.0, 0.0, 0.0]))));
    for d in [60.0, 100.0, 170.0, 180.0] {
        out.push(one(Fixed, turned(1.0, 2.0, 3.0, about(2, d)), 0.0)
            .case(&format!("fixed-{d}"), &format!("fixed, its part {d} degrees round: turned back"), Holds(whole(1, [0.0; 3], Q::ONE))));
    }
    let lean = |to: f64| -> Check { Box::new(move |x| (x[1].q.matrix()[2][2] - libm::cos(to * DEG)).abs()) };
    out.push(one(Perpendicular, at(5.0, 0.0, 0.0), 0.0).case("square", "perpendicular, from parallel: square", Holds(lean(90.0))));
    out.push(one(Angle, at(5.0, 0.0, 0.0), 30.0 * DEG).case("lean", "30 degrees, from parallel: 30", Holds(lean(30.0))));
    let apart = |d: f64| -> Check { Box::new(move |x| (norm(x[1].p) - d).abs()) };
    out.push(one(Distance, Pose::ZERO, 10.0).case("apart", "TWO POINTS AT ONE PLACE, asked to be 10 mm apart: 10", Holds(apart(10.0))));
    out.push(one(Distance, at(7.0, -4.0, 11.0), 5.0).case("nearer", "two points 13.6 mm apart, asked to be 5: 5", Holds(apart(5.0))));
    for s in [1e-3, 1e3, 1e4] {
        out.push(fourbar(s, 1.0).case(&format!("fourbar-{s}"), &format!("the four-bar {s} times the size"), Holds(closed(s))));
    }
    for d in [0.0, 60.0, 90.0, 180.0] {
        let mut m = jolted(slider_crank(d), 1.0, 2.0, 7);
        m.sys.joints[0].angle.held = Some(d * DEG);
        out.push(m.case(&format!("slider-crank-{d}"), &format!("a slider-crank held at {d}: the pin at {:.6}", pin(d)), Holds(place(3, [pin(d), 0.0, 0.0]))));
    }
    out.push(jolted(scissor(50, 40.0), 1.0, 1.0, 11).case("scissor-101", "a scissor lift of 101 parts, each out of place", Holds(any())));

    out.push(door([0.5, 0.0, 100.0]).case("door-half", "the door's upper hinge 0.5 mm out: refused", Refused));
    out.push(door([10.0, 0.0, 100.0]).case("door-ten", "the door's upper hinge 10 mm out: refused", Refused));
    out.push(door([0.0, 0.0, 90.0]).case("door-short", "the door's hinges 90 mm apart, not 100: refused", Refused));
    let twice = |kind| {
        let mut m = Build::new();
        let g = m.ground("ground");
        let b = m.part("block", at(4.0, 1.0, 0.0));
        m.joint("at0", Fixed, g, Pose::ZERO, b, Pose::ZERO, 0.0);
        m.joint("at10", kind, g, at(10.0, 0.0, 0.0), b, Pose::ZERO, 0.0);
        m
    };
    out.push(twice(Fixed).case("fixed-twice", "ONE PART FIXED AT TWO PLACES 10 mm apart: refused", Refused));
    out.push(twice(Revolute).case("fixed-hinged", "one part fixed, and hinged 10 mm away: refused", Refused));
    out.push(links(30.0, 40.0, 20.0).case("too-short", "links of 30 and 40 over 100: refused", Refused));
    out.push(links(30.0, 40.0, 0.0).case("too-short-flat", "the same lying straight: refused", Refused));

    // Drags.
    let mut m = slider(0.0);
    m.sys.joints[0].travel = Coordinate { held: None, min: Some(-5.0), max: Some(5.0) };
    let mut c = m.case("drag-slider", "a slider limited to 5 mm either way, pulled to 20, then -20: 5, -5", Holds(any()));
    for x in [20.0f64, -20.0] {
        c.drag.push((Pull { body: 1, at: [0.0; 3], to: [x, 0.0, 0.0] }, place(1, [x.clamp(-5.0, 5.0), 0.0, 0.0])));
    }
    out.push(c);
    let arm = |max: Option<f64>| {
        let mut m = Build::new();
        let g = m.ground("ground");
        let b = m.part("arm", at(50.0, 0.0, 0.0));
        let j = m.joint("pin", Revolute, g, Pose::ZERO, b, at(-50.0, 0.0, 0.0), 0.0);
        m.sys.joints[j].angle.max = max;
        m
    };
    let mut c = arm(Some(45.0 * DEG)).case("drag-hinge-limit", "a hinge limited to 45 degrees, dragged to 90: at 45", Holds(any()));
    for i in 1..=18 {
        let a = 5.0 * f64::from(i);
        let on = |a: f64| [50.0 * libm::cos(a * DEG), 50.0 * libm::sin(a * DEG), 0.0];
        c.drag.push((Pull { body: 1, at: [0.0; 3], to: on(a) }, place(1, on(a.min(45.0)))));
    }
    out.push(c);
    let mut c = arm(None).case("drag-hinge-far", "a hinge pulled by a cursor 30 mm outside its reach: at its bearing", Holds(any()));
    for i in 1..=36 {
        let a = 10.0 * f64::from(i) * DEG;
        let on = |r: f64| [r * libm::cos(a), r * libm::sin(a), 0.0];
        c.drag.push((Pull { body: 1, at: [0.0; 3], to: on(80.0) }, place(1, on(50.0))));
    }
    out.push(c);
    let mut c = fourbar(1.0, 0.0).case("drag-crank", "A FOUR-BAR'S CRANK dragged a whole turn in 72 steps, back to its start", Holds(any()));
    for i in 1..=72 {
        let a = (60.0 + 5.0 * f64::from(i)) * DEG;
        let b = [40.0 * libm::cos(a), 40.0 * libm::sin(a), 0.0];
        let shut = closed(1.0);
        c.drag.push((
            Pull { body: 1, at: [40.0, 0.0, 0.0], to: b },
            Box::new(move |x| shut(x).max(norm(sub(apply(&x[1].q.matrix(), [40.0, 0.0, 0.0]), b)))),
        ));
    }
    out.push(c);
    // Two 70 mm links, the second's end on a slide: pulled out to 130, in to 40, and back.
    let mut m = Build::new();
    let g = m.ground("ground");
    let a = libm::atan2(2400f64.sqrt(), 50.0);
    let one_ = m.part("first", turned(0.0, 0.0, 0.0, Q::exp([0.0, 0.0, a])));
    let two = m.part("second", turned(50.0, 2400f64.sqrt(), 0.0, Q::exp([0.0, 0.0, -a])));
    let slide = m.part("slide", at(100.0, 0.0, 0.0));
    let r = Pose { p: [0.0; 3], q: rail() };
    m.joint("A", Revolute, g, Pose::ZERO, one_, Pose::ZERO, 0.0);
    m.joint("B", Revolute, one_, at(70.0, 0.0, 0.0), two, Pose::ZERO, 0.0);
    m.joint("C", Revolute, two, at(70.0, 0.0, 0.0), slide, Pose::ZERO, 0.0);
    m.joint("way", Slider, g, r, slide, r, 0.0);
    let mut c = m.case("drag-elbow", "two links, their end slid out to 130, in to 40, and back: the elbow stays up", Holds(any()));
    let path: Vec<f64> = (1..=10).map(|i| 100.0 + 3.0 * f64::from(i)).chain((1..=30).map(|i| 130.0 - 3.0 * f64::from(i))).chain((1..=20).map(|i| 40.0 + 3.0 * f64::from(i))).collect();
    for x in path {
        c.drag.push((Pull { body: 3, at: [0.0; 3], to: [x, 0.0, 0.0] }, place(2, [x / 2.0, (4900.0 - x * x / 4.0).sqrt(), 0.0])));
    }
    out.push(c);
    let mut c = scissor(50, 30.0).case("drag-scissor", "THE 101-PART LIFT raised from 30 to 60 degrees by its top, a degree a step", Holds(any()));
    for i in 1..=30 {
        let d = 30.0 + f64::from(i);
        let top = [100.0 * libm::cos(d * DEG), 5000.0 * libm::sin(d * DEG), 0.0];
        c.drag.push((Pull { body: 100, at: [50.0, 0.0, 0.0], to: top }, scissor_at(50, d)));
    }
    out.push(c);
    for n in [20usize, 50, 100] {
        let reach = 10.0 * n as f64 * libm::cos(20.0 * DEG);
        let mut c = chain(n).case(&format!("drag-chain-{n}"), &format!("a chain of {n} links, its end drawn in and round: its end at the cursor"), Holds(any()));
        for i in 1..=30 {
            let t = f64::from(i) / 30.0;
            let (r, a) = (reach * (1.0 - 0.4 * t), 60.0 * t * DEG);
            let to = [r * libm::cos(a), r * libm::sin(a), 0.0];
            c.drag.push((Pull { body: n, at: [10.0, 0.0, 0.0], to }, Box::new(move |x| norm(sub(add(x[n].p, apply(&x[n].q.matrix(), [10.0, 0.0, 0.0])), to)))));
        }
        out.push(c);
    }
    out
}

/// The spike's own numbers at random (SplitMix64).
pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    pub fn within(&mut self, a: f64, b: f64) -> f64 { a + (b - a) * ((self.next() >> 11) as f64 * f64::powi(2.0, -53)) }
    pub fn below(&mut self, n: usize) -> usize { (self.next() % n as u64) as usize }
    pub fn v(&mut self, r: f64) -> V { [self.within(-r, r), self.within(-r, r), self.within(-r, r)] }
    /// A turn: any, or within `spread` of none.
    pub fn q(&mut self, spread: Option<f64>) -> Q {
        let (w, r) = match spread {
            None => (self.within(-1.0, 1.0), 1.0),
            Some(s) => (1.0, s),
        };
        let v = self.v(r);
        if (w * w + dot(v, v)).sqrt() < 1e-3 { Q::ONE } else { Q([v[0], v[1], v[2], w]).unit() }
    }
}

/// The spike's random assembly `seed`: even, one with a solution, its parts then moved, a
/// little (0 of 4) or a lot (2 of 4); odd, joints anywhere. `nine`: made of the plan's nine
/// joints, its planes offset, in place of the spike's eight.
pub fn random(seed: u64, nine: bool) -> Case {
    use Kind::*;
    let mut g = Rng(seed.wrapping_mul(7919).wrapping_add(if nine { 1_000_003 } else { 1 }));
    let solvable = seed % 2 == 0;
    let (n, extra) = (1 + g.below(5), g.below(4));
    let (off, turn) = if seed % 4 < 2 { (5.0, 0.05) } else { (40.0, 0.6) };
    let mut m = Build::new();
    m.ground("p0");
    let mut truth = vec![Pose::ZERO];
    for i in 1..=n {
        let p = g.v(100.0);
        let t = Pose { p, q: g.q(None) };
        truth.push(t);
        let by = g.v(off);
        m.part(&format!("p{i}"), Pose { p: add(t.p, by), q: t.q.times(g.q(Some(turn))) });
    }
    let eight = [Fixed, Revolute, Cylindrical, Slider, Ball, Parallel, Planar, Distance];
    let all = [Fixed, Revolute, Cylindrical, Slider, Ball, Parallel, Planar, Perpendicular, Angle];
    for j in 0..n + extra {
        let b = if j < n { j + 1 } else { 1 + g.below(n) };
        let mut a = if j < n { g.below(j + 1) } else { g.below(n + 1) };
        if a == b {
            a = 0;
        }
        let kind = if nine { all[g.below(9)] } else { eight[g.below(8)] };
        let d = match kind {
            Distance => g.within(5.0, 50.0),
            Angle => g.within(10.0, 170.0) * DEG,
            Planar if nine => g.within(-20.0, 20.0),
            _ => 0.0,
        };
        let p = g.v(100.0);
        let w = Pose { p, q: g.q(None) };
        // b's side, from a's, as the joint holds it.
        let by = match kind {
            Distance => at(d, 0.0, 0.0),
            Planar => at(0.0, 0.0, d),
            Perpendicular => turned(0.0, 0.0, 0.0, about(0, 90.0)),
            Angle => turned(0.0, 0.0, 0.0, about(0, d / DEG)),
            _ => Pose::ZERO,
        };
        let (mut ma, mut mb) = (truth[a].back().times(w), truth[b].back().times(w.times(by)));
        if !solvable {
            let p = g.v(30.0);
            ma = Pose { p, q: g.q(None) };
            let p = g.v(30.0);
            mb = Pose { p, q: g.q(None) };
        }
        m.joint(&format!("j{j}"), kind, a, ma, b, mb, d);
    }
    let family = match (solvable, seed % 4 < 2, extra > 0) {
        (true, true, false) => "solvable, near, no loop",
        (true, true, true) => "solvable, near, with loops",
        (true, false, false) => "solvable, far, no loop",
        (true, false, true) => "solvable, far, with loops",
        (false, _, false) => "joints anywhere, no loop",
        (false, _, true) => "joints anywhere, with loops",
    };
    m.case(&format!("{}-{seed}", if nine { "nine" } else { "random" }), family, Want::Holds(any()))
}

/// How far each joint is from holding, from the poses alone: mm, and the size of a difference
/// between directions. `strict` asks every joint to face the way it's drawn; otherwise only
/// those whose x is held too, as OndselSolver's joints can't tell the other two ways apart.
pub fn miss(sys: &System, poses: &[Pose], strict: bool) -> (f64, f64) {
    let (mut length, mut angle) = (0.0f64, 0.0f64);
    let bad = |x: f64| if x.is_finite() { x } else { f64::INFINITY };
    for j in &sys.joints {
        let (fa, fb) = (poses[j.a].times(j.ma), poses[j.b].times(j.mb));
        let (ra, rb) = (fa.q.matrix(), fb.q.matrix());
        let (za, zb) = (column(&ra, 2), column(&rb, 2));
        let off = sub(fb.p, fa.p);
        let across = norm(sub(off, mul(dot(off, za), za)));
        let axes = if strict { norm(sub(za, zb)) } else { norm(cross(za, zb)) };
        let whole = (0..3).map(|c| norm(sub(column(&ra, c), column(&rb, c)))).fold(0.0, f64::max);
        let (l, a) = match j.kind {
            Kind::Fixed => (norm(off), whole),
            Kind::Revolute => (norm(off), axes),
            Kind::Cylindrical => (across, axes),
            Kind::Slider => (across, whole),
            Kind::Ball => (norm(off), 0.0),
            Kind::Parallel => (0.0, axes),
            Kind::Perpendicular => (0.0, dot(za, zb).abs()),
            Kind::Angle => (0.0, (dot(za, zb) - libm::cos(j.d)).abs()),
            Kind::Planar => ((dot(off, za) - j.d).abs(), axes),
            Kind::Distance => ((norm(off) - j.d).abs(), 0.0),
        };
        let travel = dot(off, za);
        let past = |c: &Coordinate, x: f64| {
            let h = c.held.map_or(0.0, |h| (x - h).abs());
            h.max(c.min.map_or(0.0, |m| m - x)).max(c.max.map_or(0.0, |m| x - m)).max(0.0)
        };
        let xb = column(&rb, 0);
        let round = libm::atan2(dot(xb, column(&ra, 1)), dot(xb, column(&ra, 0)));
        let round_past = {
            let c = &j.angle;
            let h = c.held.map_or(0.0, |h| wrap(round - h).abs());
            h.max(c.min.map_or(0.0, |m| m - round)).max(c.max.map_or(0.0, |m| round - m)).max(0.0)
        };
        length = length.max(bad(l)).max(past(&j.travel, travel));
        angle = angle.max(bad(a)).max(round_past);
    }
    (length, angle)
}

/// Drags written on 2026-12-24 after both solvers were finished, and changed for neither.
pub fn fresh_drags() -> Vec<Case> {
    use Kind::*;
    use Want::Holds;
    let mut out = Vec::new();
    let mut drawn = |m: Build, name: &str, what: &str, body: usize, end: V, path: Vec<(V, Check)>| {
        let mut c = m.case(name, what, Holds(any()));
        for (to, right) in path {
            let on = move |x: &[Pose]| norm(sub(add(x[body].p, apply(&x[body].q.matrix(), end)), to));
            c.drag.push((Pull { body, at: end, to }, Box::new(move |x| right(x).max(on(x)))));
        }
        out.push(c);
    };
    let count = |n: usize| (1..=n).map(move |i| f64::from(i as u32) / n as f64);

    drawn(fourbar(1.0, 0.0), "fresh-crank", "the four-bar's crank round in 12 steps of 30 degrees", 1, [40.0, 0.0, 0.0],
        count(12).map(|t| (t * 360.0 + 60.0) * DEG).map(|a| ([40.0 * libm::cos(a), 40.0 * libm::sin(a), 0.0], closed(1.0))).collect());

    // Its slider drawn out to 139, in to 61, and back to 114: the crank keeps to its upper side.
    let slid: Vec<f64> = count(10).map(|t| 114.0 + 25.0 * t).chain(count(39).map(|t| 139.0 - 78.0 * t)).chain(count(25).map(|t| 61.0 + 53.0 * t)).collect();
    drawn(slider_crank(60.0), "fresh-slide", "a slider-crank drawn by its slider, near both its ends", 3, [0.0; 3],
        slid.iter().map(|&x| {
            let a = libm::acos((x * x + 1600.0 - 10000.0) / (80.0 * x));
            let head = [40.0 * libm::cos(a), 40.0 * libm::sin(a), 0.0];
            ([x, 0.0, 0.0], place(2, head))
        }).collect());

    drawn(scissor(20, 60.0), "fresh-lift", "a lift of 41 parts lowered from 60 to 20 degrees, 2 a step", 40, [50.0, 0.0, 0.0],
        (1..=20).map(|i| 60.0 - 2.0 * f64::from(i)).map(|d| ([100.0 * libm::cos(d * DEG), 2000.0 * libm::sin(d * DEG), 0.0], scissor_at(20, d))).collect());

    let mut m = Build::new();
    let g = m.ground("ground");
    let leaf = m.part("door", at(0.0, 0.0, 0.0));
    m.joint("lower", Revolute, g, Pose::ZERO, leaf, Pose::ZERO, 0.0);
    m.joint("upper", Revolute, g, at(0.0, 0.0, 100.0), leaf, at(0.0, 0.0, 100.0), 0.0);
    drawn(m, "fresh-door", "a door on two hinges drawn open by its edge, 0 to 90 degrees in 9", 1, [80.0, 0.0, 50.0],
        count(9).map(|t| t * 90.0 * DEG).map(|a| ([80.0 * libm::cos(a), 80.0 * libm::sin(a), 50.0], any())).collect());

    let reach = 350.0 * libm::cos(20.0 * DEG);
    drawn(chain(35), "fresh-chain-35", "a chain of 35 links, its end pushed straight in to three tenths, then out and up", 35, [10.0, 0.0, 0.0],
        count(25).map(|t| [reach * (1.0 - 0.7 * t), 0.0, 0.0])
            .chain(count(25).map(|t| {
                let (r, a) = (reach * (0.3 + 0.6 * t), 40.0 * t * DEG);
                [r * libm::cos(a), r * libm::sin(a), 0.0]
            }))
            .map(|to| (to, any())).collect());

    let x = 380.0 * libm::cos(20.0 * DEG);
    drawn(chain(75), "fresh-chain-75", "a chain of 75 links drawn aside by its middle", 38, [10.0, 0.0, 0.0],
        count(40).map(|t| ([x + (250.0 - x) * t, 200.0 * t, 0.0], any())).collect());

    let mut m = chain(40);
    let span = 400.0 * libm::cos(20.0 * DEG);
    m.joint("far", Revolute, 0, at(span, 0.0, 0.0), 40, at(10.0, 0.0, 0.0), 0.0);
    drawn(m, "fresh-loop", "a chain of 40 links pinned at both ends, its middle drawn down 60 mm", 20, [10.0, 0.0, 0.0],
        count(20).map(|t| ([span / 2.0, -60.0 * t, 0.0], any())).collect());

    // Eight links of 50 mm on balls: space, not a plane.
    let mut m = Build::new();
    let mut last = (m.ground("ground"), Pose::ZERO);
    let mut p = [0.0; 3];
    for i in 0..8 {
        let q = about(2, if i % 2 == 0 { 20.0 } else { -20.0 });
        let b = m.part(&format!("link{i}"), Pose { p, q });
        m.joint(&format!("ball{i}"), Ball, last.0, last.1, b, Pose::ZERO, 0.0);
        p = add(p, apply(&q.matrix(), [50.0, 0.0, 0.0]));
        last = (b, at(50.0, 0.0, 0.0));
    }
    let from = p[0];
    drawn(m, "fresh-balls", "eight links on balls, their end drawn along a helix", 8, [50.0, 0.0, 0.0],
        count(36).map(|t| {
            let (r, a) = (from + (250.0 - from) * t, 180.0 * t * DEG);
            ([r * libm::cos(a), r * libm::sin(a), 120.0 * t], any())
        }).collect());
    out
}

/// Limits and held values inside loops, worked by hand; and what holds, or can't, at a hundred
/// parts. Written on 2026-12-24 after both solvers, and changed for neither.
pub fn limited_by_hand() -> Vec<Case> {
    use Kind::*;
    use Want::*;
    let mut out = Vec::new();
    let range = |min: Option<f64>, max: Option<f64>| Coordinate { held: None, min, max };
    let held = |x: f64| Coordinate { held: Some(x), min: None, max: None };
    // Each joint's own error, its limits' among them, is the judge's; these add where parts end.
    let mut m = fourbar(1.0, 0.0);
    m.sys.joints[0].angle = range(Some(70.0 * DEG), Some(120.0 * DEG));
    out.push(m.case("limit-crank", "a four-bar's crank at 60 degrees, kept from 70 to 120", Holds(closed(1.0))));
    let mut m = slider_crank(60.0);
    m.sys.joints[3].travel = range(None, Some(100.0));
    out.push(m.case("limit-slide", "a slider-crank's slider at 113.8, kept under 100", Holds(any())));
    let quarter = pin(90.0);
    for (name, what, max, right) in [
        ("held-in-range", "the crank held at 90, the slider kept from 91 to 92: 91.651514", 92.0, true),
        ("held-at-edge", "the crank held at 90, the slider kept under where that puts it", quarter, true),
        ("held-past", "the crank held at 90, the slider kept under 91.6: refused", 91.6, false),
    ] {
        let mut m = jolted(slider_crank(60.0), 1.0, 2.0, 7);
        m.sys.joints[0].angle = held(90.0 * DEG);
        m.sys.joints[3].travel = range(Some(91.0), Some(max));
        out.push(m.case(name, what, if right { Holds(place(3, [quarter, 0.0, 0.0])) } else { Refused }));
    }
    // At 30 degrees the pin is at 132.6, and nearer 140 the less the crank turns.
    let mut m = slider_crank(60.0);
    m.sys.joints[0].angle = range(Some(0.0), Some(30.0 * DEG));
    m.sys.joints[3].travel = range(None, Some(120.0));
    out.push(m.case("limits-apart", "the crank kept from 0 to 30, the slider under 120: refused", Refused));

    // Drags into a limit elsewhere in the loop.
    let end = |a: f64| [40.0 * libm::cos(a), 40.0 * libm::sin(a), 0.0];
    let head = |b: V| -> Check { Box::new(move |x| norm(sub(apply(&x[1].q.matrix(), [40.0, 0.0, 0.0]), b))) };
    let mut m = fourbar(1.0, 0.0);
    m.sys.joints[0].angle = range(None, Some(120.0 * DEG));
    let mut c = m.case("drag-limit-crank", "the four-bar's crank kept under 120, dragged from 60 to 180: at 120", Holds(any()));
    for i in 1..=24 {
        let a = 60.0 + 5.0 * f64::from(i);
        c.drag.push((Pull { body: 1, at: [40.0, 0.0, 0.0], to: end(a * DEG) }, head(end(a.min(120.0) * DEG))));
    }
    out.push(c);
    let mut m = slider_crank(60.0);
    m.sys.joints[0].angle = range(None, Some(90.0 * DEG));
    let mut c = m.case("drag-limit-slide", "a slider drawn from 113 to 61, the crank kept under 90: at 91.65", Holds(any()));
    for i in 0..=26 {
        let x = 113.0 - 2.0 * f64::from(i);
        c.drag.push((Pull { body: 3, at: [0.0; 3], to: [x, 0.0, 0.0] }, place(3, [x.max(quarter), 0.0, 0.0])));
    }
    out.push(c);
    // The slider reaches 130 where cos = (130² + 40² − 100²) / (2 · 40 · 130).
    let stop = libm::acos(8500.0 / 10400.0);
    let mut m = slider_crank(60.0);
    m.sys.joints[3].travel = range(None, Some(130.0));
    let mut c = m.case("drag-limit-turn", "a crank dragged from 60 to 0, its slider kept under 130: at 35.18", Holds(any()));
    for i in 1..=30 {
        let a = (60.0 - 2.0 * f64::from(i)) * DEG;
        c.drag.push((Pull { body: 1, at: [40.0, 0.0, 0.0], to: end(a) }, head(end(a.max(stop)))));
    }
    out.push(c);
    // The lift raised from 30 to 60 degrees, its slide kept from passing 50.
    let mut m = scissor(50, 30.0);
    m.sys.joints[0].travel = range(Some(100.0 * libm::cos(50.0 * DEG)), None);
    let mut c = m.case("drag-limit-lift", "the 101-part lift raised from 30 to 60, its slide stopped at 50", Holds(any()));
    for i in 1..=30 {
        let d = 30.0 + f64::from(i);
        let top = [100.0 * libm::cos(d * DEG), 5000.0 * libm::sin(d * DEG), 0.0];
        c.drag.push((Pull { body: 100, at: [50.0, 0.0, 0.0], to: top }, scissor_at(50, d.min(50.0))));
    }
    out.push(c);

    // At size: what holds, and what can't.
    let mut m = jolted(scissor(50, 40.0), 1.0, 1.0, 11);
    m.sys.joints[0].travel = range(None, Some(100.0 * libm::cos(45.0 * DEG)));
    out.push(m.case("size-limit-lift", "the lift at 40 degrees, out of place, its slide kept to 45 and up", Holds(any())));
    let mut m = scissor(50, 40.0);
    m.joint("too-high", Ball, 0, at(0.0, 6000.0, 0.0), 100, at(50.0, 0.0, 0.0), 0.0);
    out.push(m.case("size-lift-short", "THE LIFT 1 m SHORT of where its top is pinned: refused", Refused));
    let mut m = scissor(50, 40.0);
    let sixty = [50.0, 5000.0 * libm::sin(60.0 * DEG), 0.0];
    m.joint("pinned", Ball, 0, Pose::at(sixty), 100, at(50.0, 0.0, 0.0), 0.0);
    out.push(m.case("size-lift-pinned", "the lift, its top pinned where 60 degrees puts it", Holds(scissor_at(50, 60.0))));
    let mut m = scissor(50, 40.0);
    m.joint("pinned", Ball, 0, Pose::at(sixty), 100, at(50.0, 0.0, 0.0), 0.0);
    m.sys.joints[0].travel = range(Some(60.0), None);
    out.push(m.case("size-lift-limited", "the same, its slide kept from passing 60 mm: refused", Refused));
    let mut m = chain(100);
    m.joint("too-far", Revolute, 0, at(1100.0, 0.0, 0.0), 100, at(10.0, 0.0, 0.0), 0.0);
    out.push(m.case("size-chain-short", "A CHAIN OF 100 LINKS 100 mm SHORT, pinned at both ends: refused", Refused));
    let mut m = chain(100);
    m.joint("shut", Revolute, 0, at(600.0, 0.0, 0.0), 100, at(10.0, 0.0, 0.0), 0.0);
    out.push(m.case("size-chain-slack", "the same with 400 mm to spare", Holds(any())));
    out
}

/// The lift and the chain at four sizes, put so they can hold and so they can't: how long each
/// takes to say so. The largest are `limited_by_hand`'s own.
pub fn sizes() -> Vec<Case> {
    use Kind::{Ball, Revolute};
    use Want::{Holds, Refused};
    let mut out = Vec::new();
    for parts in [10, 20, 50, 100] {
        let stages = parts / 2;
        let reach = 100.0 * stages as f64;
        let what = |s: &str| format!("{s}, {parts} parts");
        let m = jolted(scissor(stages, 40.0), 1.0, 1.0, 11);
        out.push(m.case(&format!("lift-{parts}"), &what("the lift, each part 1 mm and 1 degree out"), Holds(any())));
        let mut m = scissor(stages, 40.0);
        m.joint("too-high", Ball, 0, at(0.0, 1.2 * reach, 0.0), 2 * stages, at(50.0, 0.0, 0.0), 0.0);
        out.push(m.case(&format!("lift-{parts}-short"), &what("the lift pinned a fifth above its reach"), Refused));
        let sixty = [50.0, reach * libm::sin(60.0 * DEG), 0.0];
        let mut m = scissor(stages, 40.0);
        m.joint("pinned", Ball, 0, Pose::at(sixty), 2 * stages, at(50.0, 0.0, 0.0), 0.0);
        m.sys.joints[0].travel = Coordinate { held: None, min: Some(60.0), max: None };
        out.push(m.case(&format!("lift-{parts}-limited"), &what("pinned where its slide's limit won't let it be"), Refused));
        for (name, far, right) in [("short", 1.1, Refused), ("slack", 0.6, Holds(any()))] {
            let mut m = chain(parts);
            m.joint("shut", Revolute, 0, at(10.0 * far * parts as f64, 0.0, 0.0), parts, at(10.0, 0.0, 0.0), 0.0);
            out.push(m.case(&format!("chain-{parts}-{name}"), &what("a chain pinned at both ends"), right));
        }
    }
    out
}

/// `c` started halfway to `there`: each part halfway along its line, and halfway round.
pub fn halfway(mut c: Case, there: &[Pose]) -> Case {
    for (i, p) in c.start.iter_mut().enumerate() {
        if !c.sys.bodies[i].1 {
            let turn = p.q.back().times(there[i].q).log();
            *p = Pose { p: mul(0.5, add(p.p, there[i].p)), q: p.q.times(Q::exp(mul(0.5, turn))).unit() };
        }
    }
    c
}

/// A random assembly with a limit or a held value in a loop. Two of three have a solution, its
/// parts then moved, a little (0 of 3) or a lot (1 of 3); in the third, each limit and held
/// value is 5 to 30 (mm, or degrees) away from it, so another may or may not be found.
pub fn limited(seed: u64) -> Case {
    use Kind::*;
    let mut g = Rng(seed.wrapping_mul(7919).wrapping_add(5_000_011));
    let (n, extra) = (2 + g.below(4), 1 + g.below(3));
    let (off, turn) = if seed % 3 == 0 { (5.0, 0.05) } else { (40.0, 0.6) };
    let apart = seed % 3 == 2;
    let mut m = Build::new();
    m.ground("p0");
    let mut truth = vec![Pose::ZERO];
    for i in 1..=n {
        let t = Pose { p: g.v(100.0), q: g.q(None) };
        truth.push(t);
        let by = g.v(off);
        m.part(&format!("p{i}"), Pose { p: add(t.p, by), q: t.q.times(g.q(Some(turn))) });
    }
    let moving = [Revolute, Slider, Cylindrical];
    let all = [Revolute, Revolute, Slider, Cylindrical, Ball, Planar, Fixed, Parallel, Perpendicular, Angle];
    for j in 0..n + extra {
        let b = if j < n { j + 1 } else { 1 + g.below(n) };
        let mut a = if j < n { g.below(j + 1) } else { g.below(n + 1) };
        if a == b {
            a = 0;
        }
        // The first joint that closes a loop always has a rule.
        let must = j == n;
        let kind = if must { moving[g.below(3)] } else { all[g.below(10)] };
        let d = match kind {
            Angle => g.within(10.0, 170.0) * DEG,
            Planar => g.within(-20.0, 20.0),
            _ => 0.0,
        };
        let turns = matches!(kind, Revolute | Cylindrical);
        let slides = matches!(kind, Slider | Cylindrical);
        let round = if turns { g.within(-100.0, 100.0) * DEG } else { 0.0 };
        let along = if slides { g.within(-40.0, 40.0) } else { 0.0 };
        let w = Pose { p: g.v(100.0), q: g.q(None) };
        let by = match kind {
            Planar => at(0.0, 0.0, d),
            Perpendicular => turned(0.0, 0.0, 0.0, about(0, 90.0)),
            Angle => turned(0.0, 0.0, 0.0, about(0, d / DEG)),
            _ => turned(0.0, 0.0, along, about(2, round / DEG)),
        };
        let (ma, mb) = (truth[a].back().times(w), truth[b].back().times(w.times(by)));
        let k = m.joint(&format!("j{j}"), kind, a, ma, b, mb, d);
        // `unit`, a millimetre or a degree; `x`, where the solution has it.
        let mut rule = |x: f64, unit: f64, must: bool| {
            let what = if must { 2 + g.below(4) } else { g.below(6) };
            let x = if apart { x + unit * g.within(5.0, 30.0) * if g.below(2) == 0 { 1.0 } else { -1.0 } } else { x };
            let (low, high) = (x - unit * g.within(2.0, 30.0), x + unit * g.within(2.0, 30.0));
            let up = g.below(2) == 0;
            match what {
                0 | 1 => Coordinate::default(),
                2 => Coordinate { held: Some(x), min: None, max: None },
                // The solution inside; or at one end, the other side open or not.
                3 if apart => Coordinate { held: None, min: Some(x - unit), max: Some(x + unit) },
                3 => Coordinate { held: None, min: Some(low), max: Some(high) },
                4 => Coordinate { held: None, min: Some(if up { low } else { x }), max: Some(if up { x } else { high }) },
                _ => Coordinate { held: None, min: (!up).then_some(x), max: up.then_some(x) },
            }
        };
        if turns {
            m.sys.joints[k].angle = rule(round, DEG, must);
        }
        if slides {
            m.sys.joints[k].travel = rule(along, 1.0, must && !turns);
        }
    }
    let family = ["solvable, near, limited", "solvable, far, limited", "limits put elsewhere"][(seed % 3) as usize];
    m.case(&format!("lim-{seed}"), family, Want::Holds(any()))
}
