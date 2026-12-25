//! TEMPORARY: how far off OCCT 7.9.3's least distance is, by kinds of element, at random.
use silico_kernel::LoftPart;
use silico_kernel::{
    Shape, describe_whole, distance, loft, make_faces, point_distance, revolution,
};
use silico_protocol::vec3::{cross, norm, normalize};
use silico_protocol::*;
use std::collections::BTreeMap;
use std::f64::consts::{PI, TAU};
use std::time::{Duration, Instant};

use super::bolted_parts::{Part, rod};

type P3 = [f64; 3];
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
    }
    fn within(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.next()
    }
    fn unit(&mut self) -> P3 {
        loop {
            let v = [
                self.within(-1.0, 1.0),
                self.within(-1.0, 1.0),
                self.within(-1.0, 1.0),
            ];
            if (0.1..1.0).contains(&norm(v)) {
                return normalize(v);
            }
        }
    }
}
fn on(at: P3, way: P3, by: f64) -> P3 {
    [0, 1, 2].map(|i| at[i] + way[i] * by)
}

/// A place: an origin and two axes, the third across them.
#[derive(Clone, Copy)]
struct Frame {
    o: P3,
    x: P3,
    y: P3,
}
impl Frame {
    fn at(rng: &mut Rng, o: P3) -> Frame {
        let x = rng.unit();
        loop {
            let c = cross(x, rng.unit());
            if norm(c) > 0.1 {
                return Frame {
                    o,
                    x,
                    y: normalize(c),
                };
            }
        }
    }
    fn point(&self, [a, b, c]: P3) -> P3 {
        let n = cross(self.x, self.y);
        on(on(on(self.o, self.x, a), self.y, b), n, c)
    }
    fn plane(&self) -> SketchPlane {
        SketchPlane::Face(FaceFrame {
            origin: self.o,
            x: self.x,
            y: self.y,
        })
    }
}

fn sheet(frame: &Frame, outer: Vec<Curve>) -> Shape {
    let regions = FaceRegions {
        plane: frame.plane(),
        regions: vec![Region {
            outer,
            holes: vec![],
        }],
    };
    make_faces(&regions).unwrap().shape
}

/// A face, and the places on it by two numbers from 0 to 1.
struct Face {
    shape: Shape,
    n: u32,
    at: Box<dyn Fn(f64, f64) -> P3>,
}
struct Edge {
    shape: Shape,
    n: u32,
    at: Box<dyn Fn(f64) -> P3>,
}

/// The number of the face nearest to `on_it`, a place inside it.
fn face_at(shape: &Shape, on_it: P3) -> u32 {
    let count = describe_whole(shape).unwrap().faces.len() as u32;
    let far = |n: &u32| {
        point_distance(shape, ElementRef::face(*n), on_it)
            .unwrap()
            .distance
    };
    (1..=count)
        .min_by(|a, b| far(a).total_cmp(&far(b)))
        .unwrap()
}
fn line(a: [f64; 2], b: [f64; 2]) -> Curve {
    Curve::Line { start: a, end: b }
}

fn face(rng: &mut Rng, kind: &str, o: P3) -> Face {
    let frame = Frame::at(rng, o);
    let r = rng.within(3.0, 15.0);
    let turned = |outer: Vec<Curve>, start: f64, along: Box<dyn Fn(f64) -> [f64; 2]>| {
        let axis = Axis {
            origin: frame.o,
            direction: frame.y,
        };
        let shape = revolution(&sheet(&frame, outer), &axis, start, TAU)
            .unwrap()
            .shape;
        let at = move |s: f64, t: f64| {
            let [out, up] = along(s);
            let (sin, cos) = (t * TAU).sin_cos();
            frame.point([out * cos, up, out * sin])
        };
        Face {
            n: face_at(&shape, at(0.37, 0.21)),
            shape,
            at: Box::new(at),
        }
    };
    let start = rng.within(0.0, TAU);
    match kind {
        "plane" => {
            let c = [[-r, -r], [r, -r], [r, r], [-r, r]];
            let shape = sheet(&frame, (0..4).map(|k| line(c[k], c[(k + 1) % 4])).collect());
            Face {
                shape,
                n: 1,
                at: Box::new(move |s, t| {
                    frame.point([r * (2.0 * s - 1.0), r * (2.0 * t - 1.0), 0.0])
                }),
            }
        }
        "cylinder" | "cone" => {
            let h = rng.within(3.0, 25.0);
            let q = if kind == "cylinder" {
                r
            } else if rng.next() < 0.5 {
                0.0
            } else {
                r * rng.within(0.1, 0.8)
            };
            let mut outer = vec![line([0.0, 0.0], [r, 0.0]), line([r, 0.0], [q, h])];
            if q > 0.0 {
                outer.push(line([q, h], [0.0, h]));
            }
            outer.push(line([0.0, h], [0.0, 0.0]));
            turned(outer, start, Box::new(move |s| [r + (q - r) * s, h * s]))
        }
        "sphere" => {
            let arc = Curve::Arc {
                center: [0.0; 2],
                start: [0.0, -r],
                end: [0.0, r],
                radius: r,
                start_angle: -PI / 2.0,
                end_angle: PI / 2.0,
            };
            turned(
                vec![arc, line([0.0, r], [0.0, -r])],
                start,
                Box::new(move |s| {
                    let a = PI * (s - 0.5);
                    [r * libm::cos(a), r * libm::sin(a)]
                }),
            )
        }
        "torus" => {
            let (far, q) = (r + 6.0, rng.within(1.0, 5.0));
            turned(
                vec![Curve::Circle {
                    center: [far, 0.0],
                    radius: q,
                }],
                start,
                Box::new(move |s| {
                    let a = s * TAU;
                    [far + q * libm::cos(a), q * libm::sin(a)]
                }),
            )
        }
        "revolution" => {
            // An arc whose circle reaches the axis: a barrel's side.
            let (c, a) = (r * rng.within(-0.5, 0.5), rng.within(0.3, 1.0));
            let radius = c.abs() + r;
            let end = move |a: f64| [c + radius * libm::cos(a), radius * libm::sin(a)];
            let (low, high) = (end(-a), end(a));
            let arc = Curve::Arc {
                center: [c, 0.0],
                start: low,
                end: high,
                radius,
                start_angle: -a,
                end_angle: a,
            };
            let outer = vec![
                line([0.0, low[1]], low),
                arc,
                line(high, [0.0, high[1]]),
                line([0.0, high[1]], [0.0, low[1]]),
            ];
            turned(outer, start, Box::new(move |s| end(a * (2.0 * s - 1.0))))
        }
        _ => {
            // A smoothed loft of three squares, turned; its places by those of its other faces.
            let n = cross(frame.x, frame.y);
            let level = |up: f64, half: f64, turn: f64| {
                let c: Vec<[f64; 2]> = (0..4)
                    .map(|k| {
                        let a = turn + (f64::from(k) + 0.5) * PI / 2.0;
                        [half * libm::cos(a), half * libm::sin(a)]
                    })
                    .collect();
                sheet(
                    &Frame {
                        o: on(frame.o, n, up),
                        ..frame
                    },
                    (0..4).map(|k| line(c[k], c[(k + 1) % 4])).collect(),
                )
            };
            let sections = [
                level(-r, r, 0.0),
                level(0.0, r * rng.within(0.6, 1.4), 0.3),
                level(r, r, 0.6),
            ];
            let parts: Vec<LoftPart> = sections.iter().map(LoftPart::Face).collect();
            let shape = loft(&parts, false, false).unwrap().shape;
            let about = describe_whole(&shape).unwrap();
            let bent = (1u32..)
                .zip(&about.faces)
                .find(|(_, f)| !matches!(f.surface, Surface::Plane { .. }))
                .unwrap()
                .0;
            // Not walked: only its edges and the pairs' other faces are.
            Face {
                shape,
                n: bent,
                at: Box::new(|_, _| [f64::NAN; 3]),
            }
        }
    }
}

fn edge(rng: &mut Rng, kind: &str, mid: P3) -> Edge {
    let frame = Frame::at(rng, mid);
    let numbered = |shape: &Shape, on_it: P3| {
        let count = describe_whole(shape).unwrap().edges.len() as u32;
        let far = |n: &u32| {
            point_distance(shape, ElementRef::edge(*n), on_it)
                .unwrap()
                .distance
        };
        (1..=count)
            .min_by(|a, b| far(a).total_cmp(&far(b)))
            .unwrap()
    };
    match kind {
        "line" => {
            let (a, b) = (rng.within(3.0, 40.0), rng.within(3.0, 40.0));
            let shape = sheet(
                &frame,
                vec![
                    line([-a, 0.0], [b, 0.0]),
                    line([b, 0.0], [0.0, 1.0]),
                    line([0.0, 1.0], [-a, 0.0]),
                ],
            );
            let at = move |s: f64| frame.point([-a + (a + b) * s, 0.0, 0.0]);
            Edge {
                n: numbered(&shape, at(0.77)),
                shape,
                at: Box::new(at),
            }
        }
        "circle" => {
            let r = rng.within(1.5, 12.0);
            let at =
                move |s: f64| frame.point([r * libm::cos(s * TAU), r * libm::sin(s * TAU), 0.0]);
            Edge {
                n: 1,
                shape: sheet(
                    &frame,
                    vec![Curve::Circle {
                        center: [0.0; 2],
                        radius: r,
                    }],
                ),
                at: Box::new(at),
            }
        }
        _ => {
            let (r, by) = (rng.within(3.0, 25.0), rng.within(0.6, 5.0));
            let end = |a: f64| [r * libm::cos(a), r * libm::sin(a)];
            let arc = Curve::Arc {
                center: [0.0; 2],
                start: end(0.0),
                end: end(by),
                radius: r,
                start_angle: 0.0,
                end_angle: by,
            };
            let shape = sheet(&frame, vec![arc, line(end(by), end(0.0))]);
            let at = move |s: f64| {
                let [a, b] = [r * libm::cos(s * by), r * libm::sin(s * by)];
                frame.point([a, b, 0.0])
            };
            Edge {
                n: numbered(&shape, at(0.43)),
                shape,
                at: Box::new(at),
            }
        }
    }
}

/// The least of `far` from 0 to 1: of a grid, each low place near the best followed to its foot.
fn least(n: usize, far: impl Fn(f64) -> f64) -> f64 {
    let step = 1.0 / n as f64;
    let all: Vec<f64> = (0..=n).map(|k| far(k as f64 * step)).collect();
    let first = all.iter().copied().fold(f64::INFINITY, f64::min);
    let mut best = first;
    for k in 0..=n {
        let (a, b) = (k.saturating_sub(1), (k + 1).min(n));
        if all[k] > all[a].min(all[b]) || all[k] > first + 0.5 {
            continue;
        }
        let (mut lo, mut hi) = (a as f64 * step, b as f64 * step);
        let g = (5f64.sqrt() - 1.0) / 2.0;
        for _ in 0..34 {
            let (x, y) = (hi - g * (hi - lo), lo + g * (hi - lo));
            if far(x) < far(y) { hi = y } else { lo = x }
        }
        best = best.min(far((lo + hi) / 2.0));
    }
    best
}

#[derive(Default)]
struct Tally {
    n: usize,
    long: usize,
    most: f64,
    short: usize,
    what: String,
    time: Duration,
}
impl Tally {
    fn add(&mut self, got: f64, want: f64, time: Duration, what: impl FnOnce() -> String) {
        self.n += 1;
        self.time += time;
        if got - want > 1e-5 {
            self.long += 1;
            if got - want > self.most {
                self.most = got - want;
                self.what = what();
            }
        }
        if want - got > 1e-5 {
            self.short += 1;
        }
    }
}
fn said(tallies: BTreeMap<String, Tally>) {
    for (kind, t) in tallies {
        println!(
            "P dist {kind}: {} pairs, {} too far, by up to {:.5}, {} short, {:.2} ms [{}]",
            t.n,
            t.long,
            t.most,
            t.short,
            1000.0 * t.time.as_secs_f64() / t.n as f64,
            t.what
        );
    }
}
fn limit() -> Duration {
    Duration::from_secs(
        std::env::var("ZZ_SECS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(600),
    )
}
fn timed(ask: impl FnOnce() -> f64) -> (f64, Duration) {
    let t = Instant::now();
    let got = ask();
    (got, t.elapsed())
}

#[test]
fn zz_distance_beside_a_drill_point() {
    let mut rng = Rng(11);
    let mut tallies: BTreeMap<String, Tally> = BTreeMap::new();
    let begun = Instant::now();
    while begun.elapsed() < limit() {
        let pick = |rng: &mut Rng, of: &[f64]| of[(rng.next() * of.len() as f64) as usize];
        let (r, q) = (
            pick(&mut rng, &[1.65, 2.5, 3.4, 5.0]),
            pick(&mut rng, &[1.65, 2.5, 3.4, 5.0, 10.0]),
        );
        let (x, y, deep) = (
            rng.within(20.0, 60.0),
            30.0 + rng.within(-15.0, 15.0),
            rng.within(15.0, 70.0),
        );
        let high = q / libm::tan(59f64.to_radians());
        let frame = Frame {
            o: [100.0 - deep - high, 30.0, 20.0],
            x: [0.0, 1.0, 0.0],
            y: [1.0, 0.0, 0.0],
        };
        let outer = vec![
            line([0.0, 0.0], [q, high]),
            line([q, high], [q, deep + high + 1.0]),
            line([q, deep + high + 1.0], [0.0, deep + high + 1.0]),
            line([0.0, deep + high + 1.0], [0.0, 0.0]),
        ];
        let start = rng.within(0.0, TAU);
        let drill = revolution(
            &sheet(&frame, outer),
            &Axis {
                origin: frame.o,
                direction: frame.y,
            },
            start,
            TAU,
        )
        .unwrap()
        .shape;
        let part = Part::block([0.0; 3], [100.0, 60.0, 40.0]).less(&drill);
        let cone = |part: &Part| -> Option<u32> {
            let mut its = (1u32..)
                .zip(&part.description.faces)
                .filter(|(_, f)| matches!(f.surface, Surface::Cone { .. }));
            let one = its.next()?.0;
            its.next().is_none().then_some(one)
        };
        let Some(n) = cone(&part) else { continue };
        let to = |at: P3| {
            point_distance(&part.shape, ElementRef::face(n), at)
                .unwrap()
                .distance
        };
        let want = least(200, |s| to([x, y, 40.0 * s]));
        if want < r + 0.5 {
            continue;
        }
        let what = || {
            format!(
                "r {r} q {q} x {x:.3} y {y:.3} deep {deep:.3} start {start:.3}, truly {want:.5}"
            )
        };
        let post = sheet(
            &Frame {
                o: [x, y, 0.0],
                x: [0.0, 0.0, 1.0],
                y: [0.0, 1.0, 0.0],
            },
            vec![
                line([0.0, 0.0], [40.0, 0.0]),
                line([40.0, 0.0], [20.0, 1.0]),
                line([20.0, 1.0], [0.0, 0.0]),
            ],
        );
        let about = describe_whole(&post).unwrap();
        let along = (1u32..)
            .zip(&about.edges)
            .find(|(_, e)| (e.start[1] - y).abs() < 1e-9 && (e.end[1] - y).abs() < 1e-9)
            .unwrap()
            .0;
        let (got, time) = timed(|| {
            distance(
                &post,
                ElementRef::edge(along),
                Some(&part.shape),
                ElementRef::face(n),
            )
            .unwrap()
            .distance
        });
        tallies
            .entry("a straight edge beside a drill point".into())
            .or_default()
            .add(got, want, time, what);
        let both = part.less(&rod([x, y, -1.0], [x, y, 41.0], r));
        let Some(n) = cone(&both) else { continue };
        let faces = &both.description.faces;
        let walls: Vec<u32> = (1u32..).zip(faces).filter(|(_, f)| matches!(&f.surface, Surface::Cylinder { axis, .. } if axis.direction[2].abs() > 0.99)).map(|(n, _)| n).collect();
        let [wall] = walls[..] else { continue };
        let (got, time) = timed(|| {
            distance(
                &both.shape,
                ElementRef::face(wall),
                None,
                ElementRef::face(n),
            )
            .unwrap()
            .distance
        });
        tallies
            .entry("a hole's wall and a drill point".into())
            .or_default()
            .add(got, want - r, time, what);
        let rims = (1u32..).zip(&both.description.edges).find(|(_, e)| {
            matches!(&e.curve, EdgeCurve::Circle { .. })
                && (e.start[2] - 40.0).abs() < 1e-9
                && (e.middle[2] - 40.0).abs() < 1e-9
        });
        let Some((rim, _)) = rims else { continue };
        let to = |at: P3| {
            point_distance(&both.shape, ElementRef::face(n), at)
                .unwrap()
                .distance
        };
        let want = least(144, |s| {
            to([x + r * libm::cos(s * TAU), y + r * libm::sin(s * TAU), 40.0])
        });
        let (got, time) = timed(|| {
            distance(
                &both.shape,
                ElementRef::edge(rim),
                None,
                ElementRef::face(n),
            )
            .unwrap()
            .distance
        });
        tallies
            .entry("a hole's rim beside a drill point".into())
            .or_default()
            .add(got, want, time, || {
                format!(
                    "r {r} q {q} x {x:.3} y {y:.3} deep {deep:.3} start {start:.3}, truly {want:.5}"
                )
            });
    }
    said(tallies);
}

#[test]
fn zz_distance_by_kinds_of_edge_and_face() {
    let mut rng = Rng(12);
    let mut tallies: BTreeMap<String, Tally> = BTreeMap::new();
    let begun = Instant::now();
    while begun.elapsed() < limit() {
        for s in [
            "plane",
            "cylinder",
            "sphere",
            "cone",
            "torus",
            "revolution",
            "spline",
        ] {
            for c in ["line", "circle", "arc"] {
                let f = face(&mut rng, s, [0.0; 3]);
                let far = rng.within(8.0, 45.0);
                let way = rng.unit();
                let e = edge(&mut rng, c, on([0.0; 3], way, far));
                let (got, time) = timed(|| {
                    distance(
                        &e.shape,
                        ElementRef::edge(e.n),
                        Some(&f.shape),
                        ElementRef::face(f.n),
                    )
                    .unwrap()
                    .distance
                });
                if got < 0.3 {
                    continue;
                }
                let want = least(60, |k| {
                    point_distance(&f.shape, ElementRef::face(f.n), (e.at)(k))
                        .unwrap()
                        .distance
                });
                tallies
                    .entry(format!("{c} beside {s}"))
                    .or_default()
                    .add(got, want, time, || format!("truly {want:.5}"));
            }
        }
    }
    said(tallies);
}

#[test]
fn zz_distance_by_kinds_of_two_faces() {
    let mut rng = Rng(13);
    let mut tallies: BTreeMap<String, Tally> = BTreeMap::new();
    let begun = Instant::now();
    let kinds = [
        "plane",
        "cylinder",
        "sphere",
        "cone",
        "torus",
        "revolution",
        "spline",
    ];
    while begun.elapsed() < limit() {
        for (k, s) in kinds.into_iter().enumerate() {
            for t in &kinds[k..] {
                if s == "spline" {
                    continue;
                }
                let a = face(&mut rng, s, [0.0; 3]);
                let far = rng.within(20.0, 60.0);
                let way = rng.unit();
                let b = face(&mut rng, t, on([0.0; 3], way, far));
                let (got, time) = timed(|| {
                    distance(
                        &a.shape,
                        ElementRef::face(a.n),
                        Some(&b.shape),
                        ElementRef::face(b.n),
                    )
                    .unwrap()
                    .distance
                });
                if got < 0.3 {
                    continue;
                }
                let to = |u: f64, v: f64| {
                    point_distance(
                        &b.shape,
                        ElementRef::face(b.n),
                        (a.at)(u.clamp(0.0, 1.0), v.clamp(0.0, 1.0)),
                    )
                    .unwrap()
                    .distance
                };
                // The nearest of a grid's two best places, walked to its foot: a real pair's.
                let mut grid: Vec<(f64, f64, f64)> = (0..=12)
                    .flat_map(|i| (0..=12).map(move |j| (f64::from(i) / 12.0, f64::from(j) / 12.0)))
                    .map(|(u, v)| (to(u, v), u, v))
                    .collect();
                grid.sort_by(|a, b| a.0.total_cmp(&b.0));
                let mut near = f64::INFINITY;
                for &(mut val, mut u, mut v) in &grid[..2] {
                    let mut h = 1.0 / 12.0;
                    while h > 1e-7 {
                        let mut moved = false;
                        for (p, q) in [
                            (-1.0, 0.0),
                            (1.0, 0.0),
                            (0.0, -1.0),
                            (0.0, 1.0),
                            (-1.0, -1.0),
                            (1.0, 1.0),
                            (-1.0, 1.0),
                            (1.0, -1.0),
                        ] {
                            let (x, y) = ((u + p * h).clamp(0.0, 1.0), (v + q * h).clamp(0.0, 1.0));
                            let d = to(x, y);
                            if d < val - 1e-12 {
                                (val, u, v, moved) = (d, x, y, true);
                                break;
                            }
                        }
                        if !moved {
                            h /= 2.0;
                        }
                    }
                    near = near.min(val);
                }
                // Only ever found too far: a real pair may be farther than the least.
                tallies
                    .entry(format!("faces {s} and {t}"))
                    .or_default()
                    .add(got, near.min(got), time, || format!("a pair at {near:.5}"));
            }
        }
    }
    said(tallies);
}
