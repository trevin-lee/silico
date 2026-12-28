//! Temporary, copied into silico-kernel's tests in CI: pairs of solids whose faces are meant to
//! be flush and are a set distance apart, on both sides of the fuzzy value, each fused, cut,
//! and intersected by Silico's own kernel. After the line the pieces' check writes for each
//! boolean (`SILICO_CHECK_LOG`), one that says what it was and its volume by hand.

use std::io::Write as _;

use silico_kernel::{
    BooleanOp, Curve, FaceRegions, Region, Shape, SketchPlane, boolean, make_faces, prism,
    summarize,
};

const PI: f64 = std::f64::consts::PI;

struct Pair {
    base: Shape,
    tool: Shape,
    /// Their volumes, and what they share, by hand.
    volumes: [f64; 3],
    /// The area of the faces that meet.
    area: f64,
}

fn note(line: &str) {
    let path = std::env::var("SILICO_CHECK_LOG").unwrap();
    let mut log = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)
        .unwrap();
    log.write_all(format!("{line}\n").as_bytes()).unwrap();
}

/// What's inside `outer` and outside each of `holes`, from `low` to `high`.
fn slab(outer: Vec<Curve>, holes: Vec<Vec<Curve>>, low: f64, high: f64) -> Shape {
    let faces = make_faces(&FaceRegions {
        plane: SketchPlane::Xy,
        regions: vec![Region { outer, holes }],
    })
    .unwrap();
    prism(&faces.shape, [0.0, 0.0, low], [0.0, 0.0, high - low])
        .unwrap()
        .shape
}

fn outline(points: &[[f64; 2]]) -> Vec<Curve> {
    (0..points.len())
        .map(|n| Curve::Line {
            start: points[n],
            end: points[(n + 1) % points.len()],
        })
        .collect()
}

fn circle(center: [f64; 2], radius: f64) -> Vec<Curve> {
    vec![Curve::Circle { center, radius }]
}

fn rect(x: [f64; 2], y: [f64; 2]) -> [[f64; 2]; 4] {
    [[x[0], y[0]], [x[1], y[0]], [x[1], y[1]], [x[0], y[1]]]
}

/// The area of a circle of `radius` that's outside an equal one `apart` from it.
fn lune(radius: f64, apart: f64) -> f64 {
    let d = apart.abs();
    2.0 * radius * radius * (d / (2.0 * radius)).asin()
        + 0.5 * d * (4.0 * radius * radius - d * d).sqrt()
}

/// The pair of `family` at scale `s`, its faces `g` apart where they're meant to be flush: a gap
/// (or room round a pin) above 0, an overlap below it.
fn pair(family: &str, s: f64, g: f64) -> Pair {
    let over = (-g).max(0.0);
    let turn = |p: [f64; 2]| {
        let (sin, cos) = 37.0_f64.to_radians().sin_cos();
        [p[0] * cos - p[1] * sin, p[0] * sin + p[1] * cos]
    };
    let body = rect([0.0, s], [0.0, 0.8 * s]);
    let body_volume = 0.48 * s * s * s;
    match family {
        // End to end: one face inside the other, or the two alike, square to the axes or not.
        "butt" | "butt-turned" => {
            let next = rect([s + g, 1.7 * s], [0.1 * s, 0.5 * s]);
            let place = |points: [[f64; 2]; 4]| {
                outline(&if family == "butt" {
                    points
                } else {
                    points.map(turn)
                })
            };
            Pair {
                base: slab(place(body), Vec::new(), 0.0, 0.6 * s),
                tool: slab(place(next), Vec::new(), 0.1 * s, 0.4 * s),
                volumes: [
                    body_volume,
                    (0.7 * s - g) * 0.4 * s * 0.3 * s,
                    over * 0.4 * s * 0.3 * s,
                ],
                area: 0.12 * s * s,
            }
        }
        "butt-alike" => Pair {
            base: slab(outline(&body), Vec::new(), 0.0, 0.6 * s),
            tool: slab(
                outline(&rect([s + g, 1.7 * s], [0.0, 0.8 * s])),
                Vec::new(),
                0.0,
                0.6 * s,
            ),
            volumes: [
                body_volume,
                (0.7 * s - g) * 0.48 * s * s,
                over * 0.48 * s * s,
            ],
            area: 0.48 * s * s,
        },
        // End to end, the second's face turned by a hair: g into the first at one side of it
        // and g short of it at the other.
        "butt-askew" => Pair {
            base: slab(outline(&body), Vec::new(), 0.0, 0.6 * s),
            tool: slab(
                outline(&[
                    [s - g, 0.1 * s],
                    [1.7 * s, 0.1 * s],
                    [1.7 * s, 0.5 * s],
                    [s + g, 0.5 * s],
                ]),
                Vec::new(),
                0.1 * s,
                0.4 * s,
            ),
            volumes: [
                body_volume,
                0.7 * s * 0.4 * s * 0.3 * s,
                0.5 * 0.2 * s * g.abs() * 0.3 * s,
            ],
            area: 0.12 * s * s,
        },
        // Overlapping, their tops level; and a side level too.
        "level" | "level-corner" => {
            let side = if family == "level" {
                0.6 * s
            } else {
                0.8 * s + g
            };
            let inside = side.min(0.8 * s) - 0.2 * s;
            Pair {
                base: slab(outline(&body), Vec::new(), 0.0, 0.6 * s),
                tool: slab(
                    outline(&rect([0.5 * s, 1.5 * s], [0.2 * s, side])),
                    Vec::new(),
                    0.1 * s,
                    0.6 * s + g,
                ),
                volumes: [
                    body_volume,
                    s * (side - 0.2 * s) * (0.5 * s + g),
                    0.5 * s * inside * (0.5 * s - over),
                ],
                area: 0.8 * s * s,
            }
        }
        // A pin in a plate's hole of its own nominal size, `g` smaller; or its centre off.
        "pin" | "pin-off" => {
            let (bore, apart) = (0.2 * s, if family == "pin" { 0.0 } else { g });
            let radius = if family == "pin" { bore - g } else { bore };
            let at = [0.5 * s, 0.45 * s];
            let held = if family == "pin" {
                (PI * (radius - bore) * (radius + bore)).max(0.0)
            } else {
                lune(bore, apart)
            };
            Pair {
                base: slab(
                    outline(&rect([0.0, s], [0.0, s])),
                    vec![circle(at, bore)],
                    0.0,
                    0.3 * s,
                ),
                tool: slab(
                    circle([at[0] + apart, at[1]], radius),
                    Vec::new(),
                    -0.1 * s,
                    0.5 * s,
                ),
                volumes: [
                    (s * s - PI * bore * bore) * 0.3 * s,
                    PI * radius * radius * 0.6 * s,
                    held * 0.3 * s,
                ],
                area: 2.0 * PI * bore * 0.3 * s,
            }
        }
        // Two rods of one nominal radius on one axis: end to end, and sharing a length.
        "rods-stacked" | "rods-shared" => {
            let (first, second) = (0.3 * s, 0.3 * s - g);
            let from = if family == "rods-stacked" {
                0.6 * s
            } else {
                0.4 * s
            };
            let least = first.min(second);
            Pair {
                base: slab(circle([0.0, 0.0], first), Vec::new(), 0.0, 0.6 * s),
                tool: slab(circle([0.0, 0.0], second), Vec::new(), from, 1.1 * s),
                volumes: [
                    PI * first * first * 0.6 * s,
                    PI * second * second * (1.1 * s - from),
                    PI * least * least * (0.6 * s - from),
                ],
                area: 2.0 * PI * first * 0.5 * s,
            }
        }
        _ => unreachable!("{family}"),
    }
}

fn across(pair: &Pair) -> f64 {
    let [a, b] = [&pair.base, &pair.tool].map(|s| summarize(s).unwrap().bounds.unwrap());
    (0..3)
        .map(|k| (a[1][k].max(b[1][k]) - a[0][k].min(b[0][k])).powi(2))
        .sum::<f64>()
        .sqrt()
}

const FAMILIES: [&str; 10] = [
    "butt",
    "butt-turned",
    "butt-alike",
    "butt-askew",
    "level",
    "level-corner",
    "pin",
    "pin-off",
    "rods-stacked",
    "rods-shared",
];

/// Each family's fuse, cut, and common at scale `s`, its faces `g` apart, written down.
fn ask(family: &str, s: f64, g: f64, fuzzy: f64) {
    let made = pair(family, s, g);
    let [a, b, both] = made.volumes;
    for (op, want) in [
        (BooleanOp::Fuse, a + b - both),
        (BooleanOp::Cut, a - both),
        (BooleanOp::Common, both),
    ] {
        let said = match boolean(op, &made.base, &made.tool) {
            Ok(built) => {
                let s = summarize(&built.shape).unwrap();
                format!(
                    "\"volume\": {}, \"ok\": {}, \"solids\": {}",
                    s.volume, s.valid, built.history.result.solids
                )
            }
            Err(refused) => format!("\"refused\": \"{:?}\"", refused.kind()),
        };
        note(&format!(
            "{{\"part\": \"flush\", \"tool\": \"{family}\", \"does\": \"{op:?}\", \"scale\": {s}, \"gap\": {g:e}, \"want\": {want:e}, \"base\": {a:e}, \"tool_volume\": {b:e}, \"f\": {fuzzy:e}, \"area\": {:e}, {said}}}",
            made.area
        ));
    }
}

/// Gaps from a tenth of a nanometre to 200, each family at four scales up to a metre: where a
/// fuzzy value of 2, 5, 10, or 20 nanometres, or none, has its own edge.
#[test]
fn nearly_flush_by_the_nanometre() {
    let gaps = [
        0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.8, 1.0, 1.5, 2.0, 2.5, 3.0, 3.5, 4.0, 5.0, 6.0, 7.0, 8.0,
        9.0, 10.0, 12.0, 14.0, 16.0, 18.0, 20.0, 25.0, 30.0, 35.0, 40.0, 50.0, 75.0, 100.0, 150.0,
        200.0,
    ];
    for family in FAMILIES {
        for s in [1.0, 10.0, 100.0, 1000.0] {
            let fuzzy = 1e-6 * across(&pair(family, s, 0.0));
            ask(family, s, 0.0, fuzzy);
            for g in gaps {
                ask(family, s, g * 1e-6, fuzzy);
                ask(family, s, -g * 1e-6, fuzzy);
            }
        }
    }
}

#[test]
fn nearly_flush() {
    for family in FAMILIES {
        for s in [1.0, 10.0, 100.0] {
            let fuzzy = 1e-6 * across(&pair(family, s, 0.0));
            let mut gaps = vec![0.0];
            for sign in [1.0, -1.0] {
                gaps.extend([1e-9, 1e-7, 1e-6, 1e-5, 1e-4].map(|g| sign * g));
                gaps.extend([0.5, 0.9, 1.1, 1.25, 1.5, 2.0, 3.0].map(|k| sign * k * fuzzy));
                // Between the check's distance, the fuzzy value and 1e-7, and OCCT's own, the
                // fuzzy value and the two faces' 1e-7 each; and past both.
                gaps.extend([0.5e-7, 1.5e-7, 2.5e-7, 4e-7].map(|d| sign * (fuzzy + d)));
            }
            for g in gaps {
                ask(family, s, g, fuzzy);
            }
        }
    }
}
