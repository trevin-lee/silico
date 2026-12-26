//! The structured mesher: each case's body, whose shape is known here, cut into triangles in a
//! plane and drawn out through levels. It stands in for the mesh worker behind the same trait
//! ([`Mesher`]), so the road can be held to its answers before that worker is in.
// SEAM: the mesh worker's client takes its place in `cases.rs`'s `mesher`, for every case with a
// shape.

use std::collections::BTreeMap;
use std::f64::consts::FRAC_PI_2;

use silico_core::mesh_worker::{Mesher, Meshing, NoMesh, StopMesh};
use silico_core::simulation::{Facet, Meshed, Piece, Sizes};
use silico_protocol::vec3::{cross, dot, norm, sub};
use silico_protocol::{ShapeData, Surface};

use crate::body::Built;
use crate::file::{Pad, Shape, Step};

/// Meshes one case's body, whatever solid it's asked for.
pub struct Drawer<'a> {
    pub name: &'a str,
    pub shape: &'a Shape,
    pub built: &'a Built,
}

impl Mesher for Drawer<'_> {
    fn mesh(
        &self,
        _: &ShapeData,
        sizes: Sizes,
        _: Meshing<'_>,
        _: &dyn Fn(StopMesh),
    ) -> Result<Meshed, NoMesh> {
        let drawn = drawn(self.name, self.shape, sizes.size.mm());
        Ok(drawn.meshed(&self.built.face_edges, |side| self.face(side)))
    }
}

impl Drawer<'_> {
    /// The one face of the kernel's that all of a side's nodes are on.
    fn face(&self, side: &[[f64; 3]; 6]) -> u32 {
        let on = |surface: &Surface| {
            side.iter().all(|at| match surface {
                Surface::Plane { normal, location } => {
                    dot(sub(*at, *location), *normal).abs() < 1e-9
                }
                Surface::Cylinder { axis, radius } => {
                    let out = cross(sub(*at, axis.origin), axis.direction);
                    (norm(out) - radius).abs() < 1e-9
                }
                _ => false,
            })
        };
        let holds = |name: &String| {
            self.shape.faces[name].ends.is_none_or(|[near, far]| {
                let mut parts = side.iter().flat_map(|at| at.iter().zip(near).zip(far));
                parts.all(|((at, near), far)| (near - 1e-9..=far + 1e-9).contains(at))
            })
        };
        let faces = (1..).zip(self.built.faces.iter().zip(&self.built.names));
        let on: Vec<u32> = faces
            .filter(|(_, (face, name))| on(&face.surface) && holds(name))
            .map(|(number, _)| number)
            .collect();
        match on[..] {
            [one] => one,
            _ => panic!("{}: a side on faces {on:?}: {side:?}", self.name),
        }
    }
}

/// Triangles in a plane, drawn out through levels.
pub struct Drawn {
    points: Vec<[f64; 2]>,
    triangles: Vec<[usize; 3]>,
    levels: Vec<f64>,
    /// Whether the body has what a triangle draws between two levels, each by its middle.
    has: Box<dyn Fn([f64; 2], f64) -> bool>,
    /// Where in the body a place in the plane is, at a level.
    place: Box<dyn Fn([f64; 3]) -> [f64; 3]>,
}

/// One of the points, at one of the levels.
type Corner = (usize, usize);

impl Drawn {
    /// Its mesh, each side of its skin on the face that `face` puts its nodes on, and a piece
    /// wherever two faces meet, of the one edge that `face_edges` says they share.
    pub fn meshed(&self, face_edges: &[Vec<u32>], face: impl Fn(&[[f64; 3]; 6]) -> u32) -> Meshed {
        let mut nodes = Nodes {
            drawn: self,
            numbers: BTreeMap::new(),
            places: Vec::new(),
        };
        let mut elements = Vec::new();
        // How many elements have each side.
        let mut sides: BTreeMap<[Corner; 3], u32> = BTreeMap::new();
        for corners in self.corners() {
            let mut corners = corners;
            let [a, b, c, d] = corners.map(|corner| nodes.at(corner));
            if dot(cross(sub(b, a), sub(c, a)), sub(d, a)) < 0.0 {
                corners.swap(2, 3);
            }
            let [a, b, c, d] = corners;
            let ends = [(a, a), (b, b), (c, c), (d, d)];
            let middles = [(a, b), (b, c), (c, a), (a, d), (b, d), (c, d)];
            let mut has = ends
                .into_iter()
                .chain(middles)
                .map(|(a, b)| nodes.number(a, b));
            elements.push(std::array::from_fn(|_| has.next().unwrap()));
            for mut side in [[a, b, c], [a, b, d], [b, c, d], [a, c, d]] {
                side.sort_unstable();
                *sides.entry(side).or_default() += 1;
            }
        }
        let mut facets = Vec::new();
        // The faces on each side of each side of a facet, by its nodes.
        let mut meets: BTreeMap<[u32; 3], Vec<u32>> = BTreeMap::new();
        for ([a, b, c], _) in sides.into_iter().filter(|(_, elements)| *elements == 1) {
            let ends = [(a, a), (b, b), (c, c), (a, b), (b, c), (c, a)];
            let on = ends.map(|(a, b)| nodes.number(a, b));
            let face = face(&on.map(|node| nodes.places[node as usize]));
            facets.push((1, Facet { face, nodes: on }));
            let [a, b, c, ab, bc, ca] = on;
            for [a, b, middle] in [[a, b, ab], [b, c, bc], [c, a, ca]] {
                meets
                    .entry([a.min(b), a.max(b), middle])
                    .or_default()
                    .push(face);
            }
        }
        let edges = |face: u32| &face_edges[face as usize - 1];
        let pieces = meets.into_iter().filter(|(_, faces)| faces[0] != faces[1]);
        let pieces = pieces.map(|(nodes, faces)| {
            let mut shared = edges(faces[0])
                .iter()
                .filter(|edge| edges(faces[1]).contains(edge));
            let (edge, None) = (*shared.next().unwrap(), shared.next()) else {
                panic!("faces {faces:?} meet along two edges");
            };
            Piece { edge, nodes }
        });
        Meshed {
            pieces: pieces.collect(),
            nodes: nodes.places,
            elements,
            facets,
        }
    }

    /// Each element's corners: a triangle drawn between two levels makes three, cut so that
    /// two that share a side of it cut that alike, from the lower-numbered point's lower end.
    fn corners(&self) -> impl Iterator<Item = [Corner; 4]> {
        (0..self.levels.len() - 1).flat_map(move |low| {
            let between = f64::midpoint(self.levels[low], self.levels[low + 1]);
            self.triangles.iter().flat_map(move |triangle| {
                let middle = [0, 1].map(|k| {
                    let sum: f64 = triangle.iter().map(|point| self.points[*point][k]).sum();
                    sum / 3.0
                });
                let mut triangle = *triangle;
                triangle.sort_unstable();
                let [a, b, c] = triangle.map(|point| (point, low));
                let up = |(point, low): Corner| (point, low + 1);
                let three = [
                    [a, b, c, up(c)],
                    [a, b, up(b), up(c)],
                    [a, up(a), up(b), up(c)],
                ];
                three
                    .into_iter()
                    .filter(move |_| (self.has)(middle, between))
            })
        })
    }
}

/// The nodes numbered so far: each corner, as the middle between itself and itself, and the
/// middle of each edge, by its ends.
struct Nodes<'a> {
    drawn: &'a Drawn,
    numbers: BTreeMap<[Corner; 2], u32>,
    places: Vec<[f64; 3]>,
}

impl Drawn {
    fn at(&self, (point, level): Corner) -> [f64; 3] {
        let [x, y] = self.points[point];
        [x, y, self.levels[level]]
    }
}

impl Nodes<'_> {
    fn number(&mut self, one: Corner, other: Corner) -> u32 {
        let ends = [one.min(other), one.max(other)];
        *self.numbers.entry(ends).or_insert_with(|| {
            // In the plane and along the levels, so that a curve's middle is on the curve.
            let [one, other] = ends.map(|end| self.drawn.at(end));
            let middle = std::array::from_fn(|k| f64::midpoint(one[k], other[k]));
            self.places.push((self.drawn.place)(middle));
            self.places.len() as u32 - 1
        })
    }

    fn at(&mut self, corner: Corner) -> [f64; 3] {
        let number = self.number(corner, corner);
        self.places[number as usize]
    }
}

/// The elements of `shape` no longer than `size`, along the plane or the levels.
fn drawn(name: &str, shape: &Shape, size: f64) -> Drawn {
    let whole = |_: [f64; 2], _: f64| true;
    match (name, &shape.pads[..], &shape.pads[0].outline[..]) {
        // Its own section, and from 250 along the smaller one alone.
        ("bar_sleeved", ..) => {
            let across = cuts(&[0.0, 2.0, 18.0, 20.0], size);
            let (points, triangles) = grid(&across, &across);
            let inside = |at: f64| (2.0..18.0).contains(&at);
            Drawn {
                points,
                triangles,
                levels: cuts(&[0.0, 250.0, 300.0], size),
                has: Box::new(move |[y, z], x| x < 250.0 || inside(y) && inside(z)),
                place: Box::new(|[y, z, x]| [x, y, z]),
            }
        }
        // The block's section, cut where the strip leaves it, and past the block the strip's alone.
        ("strip_from_block", [block, strip], _) => {
            let far = |pad: &Pad| match pad.outline[2] {
                Step::To([x, y]) => [
                    pad.origin[0] + x,
                    pad.origin[1] + y,
                    pad.origin[2] + pad.vector[2],
                ],
                _ => panic!("a box's sides are straight"),
            };
            let [root, wide, high] = far(block);
            let ([_, y0, z0], [end, y1, z1]) = (strip.origin, far(strip));
            let (points, triangles) = grid(
                &cuts(&[0.0, y0, y1, wide], size),
                &cuts(&[0.0, z0, z1, high], size),
            );
            Drawn {
                points,
                triangles,
                levels: cuts(&[0.0, root, end], size),
                has: Box::new(move |[y, z], x| {
                    x < root || (y0..y1).contains(&y) && (z0..z1).contains(&z)
                }),
                place: Box::new(|[y, z, x]| [x, y, z]),
            }
        }
        // The upper outline within the lower, a triangle on each side of either between them.
        ("stepped_block", [lower, upper], _) => {
            let corners = lower.outline.iter().chain(&upper.outline);
            let corners = corners.map(|step| match step {
                Step::To(to) => *to,
                _ => panic!("the stepped block's sides are straight"),
            });
            let mut triangles = vec![[4, 5, 6], [4, 6, 7]];
            for (a, b) in [(0, 1), (1, 2), (2, 3), (3, 0)] {
                triangles.extend([[a, b, a + 4], [b, a + 4, b + 4]]);
            }
            let (points, triangles) = halved(corners.collect(), triangles, size);
            // Within the upper outline, whose slant is 0.6x + 0.8y = 37.2.
            let tall =
                |[x, y]: [f64; 2]| x > 22.0 && (6.0..24.0).contains(&y) && 0.6 * x + 0.8 * y < 37.2;
            Drawn {
                points,
                triangles,
                levels: cuts(&[0.0, 18.0, 33.0], size),
                has: Box::new(move |middle, z| z < 18.0 || tall(middle)),
                place: Box::new(|at| at),
            }
        }
        // Rings of a hexagon, each made round: a place is how far along two of its sides.
        (_, [pad], [Step::Circle { radius, .. }]) => {
            let radius = *radius;
            let rings = (radius / size).ceil() as i32;
            let (points, triangles) = hexagon(rings);
            Drawn {
                points,
                triangles,
                levels: cuts(&[0.0, pad.vector[2]], size),
                has: Box::new(whole),
                place: Box::new(move |[u, v, z]| {
                    let ring = u.abs().max(v.abs()).max((u + v).abs());
                    let (x, y) = (u + v / 2.0, v * 0.75_f64.sqrt());
                    let out = match ring {
                        0.0 => 0.0,
                        _ => radius * (ring / f64::from(rings)) / libm::hypot(x, y),
                    };
                    [x * out, y * out, z]
                }),
            }
        }
        // How far out, and how far round.
        ("pipe_quarter", [pad], _) => {
            let out = cuts(&[30.0, 50.0], size);
            let turn = cuts(&[0.0, FRAC_PI_2], size / 40.0);
            let (points, triangles) = grid(&out, &turn);
            Drawn {
                points,
                triangles,
                levels: cuts(&[0.0, pad.vector[2]], size),
                has: Box::new(whole),
                place: Box::new(|[out, turn, z]| round(out, out, turn, z)),
            }
        }
        // Four corners' own: how far along the first side and the last.
        (_, [pad], &[Step::To(a), Step::To(b), Step::To(c), Step::To(d)]) => {
            let side = |a: [f64; 2], b: [f64; 2]| libm::hypot(b[0] - a[0], b[1] - a[1]);
            let even = |long: f64| cuts(&[0.0, 1.0], size / long);
            let along = even(side(a, b).max(side(d, c)));
            let (points, triangles) = grid(&along, &even(side(b, c).max(side(a, d))));
            let (origin, x, y, z) = (pad.origin, pad.x, pad.y, pad.vector);
            Drawn {
                points,
                triangles,
                levels: even(norm(z)),
                has: Box::new(whole),
                place: Box::new(move |[s, t, w]| {
                    let [u, v] = [0, 1].map(|k| {
                        let (near, far) = (a[k] + s * (b[k] - a[k]), d[k] + s * (c[k] - d[k]));
                        near + t * (far - near)
                    });
                    std::array::from_fn(|k| origin[k] + u * x[k] + v * y[k] + w * z[k])
                }),
            }
        }
        // Rectangles side by side, drawn out alike, and cut right across wherever one of them ends.
        (_, [first, ..], _) => {
            let boxes: Vec<[[f64; 2]; 2]> = shape
                .pads
                .iter()
                .map(|pad| match pad.outline[..] {
                    [Step::To(near), Step::To(_), Step::To(far), Step::To(_)] => [near, far],
                    _ => panic!("no one has said how {name} is meshed"),
                })
                .collect();
            let across = |axis: usize| {
                let mut ends: Vec<f64> = boxes.iter().flatten().map(|end| end[axis]).collect();
                ends.sort_by(f64::total_cmp);
                ends.dedup();
                cuts(&ends, size)
            };
            let (points, triangles) = grid(&across(0), &across(1));
            Drawn {
                points,
                triangles,
                levels: cuts(&[0.0, first.vector[2]], size),
                has: Box::new(move |[x, y], _| {
                    let mut boxes = boxes.iter();
                    boxes.any(|[near, far]| {
                        (near[0]..far[0]).contains(&x) && (near[1]..far[1]).contains(&y)
                    })
                }),
                place: Box::new(|at| at),
            }
        }
        _ => panic!("no one has said how {name} is meshed"),
    }
}

/// NAFEMS LE10's quarter between two ellipses, `out` elements across it, twice as many round it,
/// half as many through its upper half, and a quarter through its lower. All but the last are
/// finer towards the point it's read at, (2000, 0, 300): the k-th cut of n is k² ÷ n² of the way
/// from there.
pub fn between_ellipses(out: usize) -> Drawn {
    let away = |to: f64, many: usize| -> Vec<f64> {
        let shares = (0..=many).map(|cut| cut as f64 / many as f64);
        shares.map(|share| to * share * share).collect()
    };
    let (points, triangles) = grid(&away(1.0, out), &away(FRAC_PI_2, 2 * out));
    let mut levels = cuts(&[-300.0, 0.0], 1200.0 / out as f64);
    let down = away(300.0, out / 2);
    levels.extend(down.iter().rev().skip(1).map(|down| 300.0 - down));
    Drawn {
        points,
        triangles,
        levels,
        has: Box::new(|_, _| true),
        place: Box::new(|[out, turn, z]| {
            round(2000.0 + 1250.0 * out, 1000.0 + 1750.0 * out, turn, z)
        }),
    }
}

/// A bar 40 × 40 mm and `long` along y; beside it, its middle `off` from the bar's end, a block
/// `side` each way; and between them, 40 mm across, a wire `thin` square, which goes in and out at
/// half the bar's height and to and fro between a tenth of it and nine in `legs` legs, an even
/// number. No element is longer than `size`, and `place` puts it where a test wants it.
pub fn hung_by_a_wire(
    [long, off, side]: [f64; 3],
    (thin, legs): (f64, usize),
    size: f64,
    place: impl Fn([f64; 3]) -> [f64; 3] + 'static,
) -> Drawn {
    let about = |at: f64, half: f64| [at - half, at + half];
    let mut boxes = vec![
        [[0.0, 40.0], [0.0, long], [0.0, 40.0]],
        [
            [80.0, 80.0 + side],
            about(off, side / 2.0),
            about(20.0, side / 2.0),
        ],
    ];
    let half = thin / 2.0;
    let apart = 40.0 / legs as f64;
    let ups: Vec<f64> = (0..=legs)
        .map(|turn| match turn {
            0 => 20.0,
            turn if turn == legs => 20.0,
            turn if turn % 2 == 1 => 36.0,
            _ => 4.0,
        })
        .collect();
    let legs: Vec<f64> = (0..legs)
        .map(|leg| 40.0 + apart * (leg as f64 + 0.5))
        .collect();
    for (leg, ups) in legs.iter().zip(ups.windows(2)) {
        let up = [ups[0].min(ups[1]) - half, ups[0].max(ups[1]) + half];
        boxes.push([about(*leg, half), about(off, half), up]);
    }
    let from = [40.0].into_iter().chain(legs.iter().map(|leg| leg - half));
    let to = legs.iter().map(|leg| leg + half).chain([80.0]);
    for ((from, to), up) in from.zip(to).zip(ups) {
        boxes.push([[from, to], about(off, half), about(up, half)]);
    }
    let [across, along, levels] = [0, 1, 2].map(|axis| {
        let mut ends: Vec<_> = boxes.iter().flat_map(|of| of[axis]).collect();
        ends.sort_by(f64::total_cmp);
        ends.dedup();
        cuts(&ends, size)
    });
    let (points, triangles) = grid(&across, &along);
    Drawn {
        points,
        triangles,
        levels,
        has: Box::new(move |[x, y], z| {
            let at = [x, y, z];
            let holds =
                |of: &[[f64; 2]; 3]| of.iter().zip(at).all(|(of, at)| of[0] < at && at < of[1]);
            boxes.iter().any(holds)
        }),
        place: Box::new(place),
    }
}

/// `x` and `y` along the axes, `turn` of the way round from the first to the second, and just on
/// each at its end.
fn round(x: f64, y: f64, turn: f64, z: f64) -> [f64; 3] {
    match turn {
        0.0 => [x, 0.0, z],
        FRAC_PI_2 => [0.0, y, z],
        _ => [x * libm::cos(turn), y * libm::sin(turn), z],
    }
}

/// Each stretch between two of `ends` cut evenly, into parts no longer than `size`.
fn cuts(ends: &[f64], size: f64) -> Vec<f64> {
    let mut cuts = vec![ends[0]];
    for ends in ends.windows(2) {
        let (from, long) = (ends[0], ends[1] - ends[0]);
        // A size that goes in a whole number of times does, whatever its last bit.
        let parts = (long / size - 1e-9).ceil().max(1.0);
        cuts.extend((1..parts as u32).map(|cut| from + long * f64::from(cut) / parts));
        cuts.push(ends[1]);
    }
    cuts
}

/// The rectangles between lines across and lines up, each in two by the corner nearest the
/// first lines and the one farthest.
fn grid(across: &[f64], up: &[f64]) -> (Vec<[f64; 2]>, Vec<[usize; 3]>) {
    let points = up.iter().flat_map(|y| across.iter().map(|x| [*x, *y]));
    let mut triangles = Vec::new();
    for row in 0..up.len() - 1 {
        for column in 0..across.len() - 1 {
            let near = row * across.len() + column;
            let far = near + across.len() + 1;
            triangles.extend([[near, near + 1, far], [near, far - 1, far]]);
        }
    }
    (points.collect(), triangles)
}

/// A hexagon of `rings` rings of triangles, each point by how many of their sides it is along
/// the first direction and along the one 60° on.
fn hexagon(rings: i32) -> (Vec<[f64; 2]>, Vec<[usize; 3]>) {
    let mut numbers = BTreeMap::new();
    let mut points = Vec::new();
    for v in -rings..=rings {
        for u in -rings..=rings {
            if (u + v).abs() <= rings {
                numbers.insert((u, v), points.len());
                points.push([f64::from(u), f64::from(v)]);
            }
        }
    }
    let mut triangles = Vec::new();
    for v in -rings..rings {
        for u in -rings..rings {
            let (right, up) = ((u + 1, v), (u, v + 1));
            for third in [(u, v), (u + 1, v + 1)] {
                let corners = [third, right, up].map(|corner| numbers.get(&corner));
                if let [Some(&a), Some(&b), Some(&c)] = corners {
                    triangles.push([a, b, c]);
                }
            }
        }
    }
    (points, triangles)
}

/// The triangles cut into four by their sides' middles until none has a side longer than `size`.
/// Each four take the place of their one, in turn.
fn halved(
    mut points: Vec<[f64; 2]>,
    mut triangles: Vec<[usize; 3]>,
    size: f64,
) -> (Vec<[f64; 2]>, Vec<[usize; 3]>) {
    let long = |points: &[[f64; 2]], [a, b, c]: [usize; 3]| {
        let side = |a: usize, b: usize| {
            libm::hypot(points[a][0] - points[b][0], points[a][1] - points[b][1])
        };
        side(a, b).max(side(b, c)).max(side(c, a))
    };
    while triangles.iter().any(|one| long(&points, *one) > size) {
        let mut middles = BTreeMap::new();
        let mut fours = Vec::new();
        for [a, b, c] in triangles {
            let [ab, bc, ca] = [(a, b), (b, c), (c, a)].map(|(a, b)| {
                *middles.entry((a.min(b), a.max(b))).or_insert_with(|| {
                    points.push([0, 1].map(|k| f64::midpoint(points[a][k], points[b][k])));
                    points.len() - 1
                })
            });
            fours.extend([[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]);
        }
        triangles = fours;
    }
    (points, triangles)
}
