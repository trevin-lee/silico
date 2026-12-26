//! How large a mesh's elements may be beside small ones (docs/design/simulation.md, 5.1): for
//! each mm away from one, `growth` mm larger. Gmsh keeps an edge to such a slope, and nothing
//! else, so the mesh worker answers for the size at each point Gmsh asks about, from what's
//! meshed before it: the edges' pieces for the faces, and the skin's triangles for the volume.
//!
//! The size at a point is a least over all of those, and is that to the bit, whatever order
//! they came in and however they're looked through: nothing here but sums, products, and roots.

use silico_protocol::vec3::{cross, dot, norm, sub};

pub type Point = [f64; 3];

/// An element the ones beside it grow from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Small {
    /// A triangle's three; a piece's two ends, the second given twice.
    corners: [Point; 3],
    size: f64,
    /// The edge a piece is of.
    edge: Option<u32>,
}

impl Small {
    /// A piece of this edge, as large as it's long. None counts for less than `least`: an edge
    /// can be shorter than the least size, and the elements beside it are to be no smaller than
    /// that.
    pub fn piece(edge: u32, [from, to]: [Point; 2], least: f64) -> Self {
        Self {
            corners: [from, to, to],
            size: norm(sub(to, from)).max(least),
            edge: Some(edge),
        }
    }

    /// A triangle of the skin, as large as the mean of its sides, or as `least`.
    pub fn triangle(corners: [Point; 3], least: f64) -> Self {
        let [a, b, c] = corners;
        let sides = norm(sub(b, a)) + norm(sub(c, b)) + norm(sub(a, c));
        Self {
            corners,
            size: (sides / 3.0).max(least),
            edge: None,
        }
    }

    /// The size an element at `p` may have beside this one. Never less than what the box round
    /// this one allows, which rounding alone could make it.
    fn allows(&self, p: Point, growth: f64) -> f64 {
        (self.size + growth * self.off(p)).max(Bounds::of(self).allows(p, growth))
    }

    /// How far `p` is from it: from its plane, where it's over it, or from its nearest side.
    fn off(&self, p: Point) -> f64 {
        let [a, b, c] = self.corners;
        let normal = cross(sub(b, a), sub(c, a));
        let sides = [(a, b), (b, c), (c, a)];
        let nearest = sides.iter().fold(f64::INFINITY, |nearest, &(from, to)| {
            nearest.min(off_side(p, from, to))
        });
        let length = norm(normal);
        let over = |&(from, to)| dot(cross(sub(to, from), sub(p, from)), normal) >= 0.0;
        if length > 0.0 && sides.iter().all(over) {
            nearest.min((dot(sub(p, a), normal) / length).abs())
        } else {
            nearest
        }
    }
}

/// How far `p` is from the line from `from` to `to`.
fn off_side(p: Point, from: Point, to: Point) -> f64 {
    let along = sub(to, from);
    let away = sub(p, from);
    let squares = dot(along, along);
    let part = if squares > 0.0 {
        (dot(away, along) / squares).clamp(0.0, 1.0)
    } else {
        0.0
    };
    norm(sub(away, along.map(|x| part * x)))
}

/// The box some of the small elements are all in, the least size among them, and the edge
/// they're all pieces of, if it's one.
#[derive(Debug, Clone, Copy)]
struct Bounds {
    low: Point,
    high: Point,
    least: f64,
    edge: Option<u32>,
}

impl Bounds {
    fn of(small: &Small) -> Self {
        let [a, b, c] = small.corners;
        let each = |pick: fn(f64, f64) -> f64| [0, 1, 2].map(|k| pick(pick(a[k], b[k]), c[k]));
        Self {
            low: each(f64::min),
            high: each(f64::max),
            least: small.size,
            edge: small.edge,
        }
    }

    fn and(self, other: Self) -> Self {
        Self {
            low: [0, 1, 2].map(|k| self.low[k].min(other.low[k])),
            high: [0, 1, 2].map(|k| self.high[k].max(other.high[k])),
            least: self.least.min(other.least),
            edge: self.edge.filter(|_| self.edge == other.edge),
        }
    }

    /// No element in it allows `p` less than this. That's so to the bit, and not to a rounding:
    /// a wider box is no farther along any axis, and none of the rounded steps after that puts
    /// two numbers the other way round.
    fn allows(&self, p: Point, growth: f64) -> f64 {
        let out = [0, 1, 2].map(|k| (self.low[k] - p[k]).max(p[k] - self.high[k]).max(0.0));
        self.least + growth * norm(out)
    }

    /// The axis it's longest along.
    fn longest(&self) -> usize {
        let [x, y, z] = sub(self.high, self.low);
        if x >= y && x >= z {
            0
        } else if y >= z {
            1
        } else {
            2
        }
    }
}

/// Some of the small elements, one after another in the list.
#[derive(Debug)]
struct Part {
    bounds: Bounds,
    first: usize,
    count: usize,
    /// Where the second of its halves is among the parts, if it's halved; the first is next
    /// after it.
    second: Option<usize>,
}

/// As many elements as aren't worth halving.
const FEW: usize = 4;

/// The sizes a mesh's elements may have beside the small ones it has. They're kept as a tree:
/// all of them, in a box, halved along its longest side, and each half so again, down to a few.
/// To find the least at a point, a box that can't allow less than what's been found is passed
/// over whole. So a point costs a few looks at each halving, of which there are some twenty at
/// the most nodes a mesh may have, and what's farther from it than the greatest size divided by
/// the growth costs it nothing.
#[derive(Debug, Default)]
pub struct Growth {
    small: Vec<Small>,
    parts: Vec<Part>,
    growth: f64,
}

impl Growth {
    /// Of the elements under `size`, the greatest any may be.
    pub fn new(elements: impl Iterator<Item = Small>, size: f64, growth: f64) -> Self {
        let mut small: Vec<Small> = elements.filter(|element| element.size < size).collect();
        let mut parts = Vec::new();
        halve(&mut small, 0, &mut parts);
        Self {
            small,
            parts,
            growth,
        }
    }

    /// The size an element at `p` may have: the least, over every small one, of its size and
    /// `growth` for each mm to it; or `most`, if that's less.
    pub fn at(&self, p: Point, most: f64) -> f64 {
        self.found(p, most, None).least
    }

    /// The same for a piece of `edge` being made again, which its own pieces from before don't
    /// hold back: Gmsh keeps an edge to the growth along itself, and each piece is a little less
    /// than what was asked for there, being a whole one of so many, and straight.
    pub fn along(&self, edge: u32, p: Point, most: f64) -> f64 {
        self.found(p, most, Some(edge)).least
    }

    fn found(&self, p: Point, most: f64, but: Option<u32>) -> Found {
        let mut found = Found {
            least: most,
            looked_at: 0,
            but,
        };
        if !self.parts.is_empty() {
            self.look(0, p, &mut found);
        }
        found
    }

    /// Looks for less at `p` in the part numbered `at`.
    fn look(&self, at: usize, p: Point, found: &mut Found) {
        let part = &self.parts[at];
        if found.passes_over(part.bounds.edge) {
            return;
        }
        let Some(second) = part.second else {
            for small in &self.small[part.first..][..part.count] {
                found.looked_at += 1;
                if !found.passes_over(small.edge) {
                    found.least = found.least.min(small.allows(p, self.growth));
                }
            }
            return;
        };
        let mut halves = [at + 1, second].map(|half| {
            let allows = self.parts[half].bounds.allows(p, self.growth);
            (allows, half)
        });
        // The one that may allow less first, so that more of the other is passed over.
        if halves[1].0 < halves[0].0 {
            halves.reverse();
        }
        for (allows, half) in halves {
            if allows < found.least {
                self.look(half, p, found);
            }
        }
    }
}

/// What looking through the small elements has come to.
struct Found {
    least: f64,
    /// How many of them it came to, which is what a look costs.
    looked_at: usize,
    /// The edge whose pieces don't count, if one's don't.
    but: Option<u32>,
}

impl Found {
    fn passes_over(&self, edge: Option<u32>) -> bool {
        self.but.is_some() && self.but == edge
    }
}

/// Puts `small`, which is in the list from `first` on, in halves, and each of those, and adds
/// them to `parts`.
fn halve(small: &mut [Small], first: usize, parts: &mut Vec<Part>) {
    let Some(bounds) = small.iter().map(Bounds::of).reduce(Bounds::and) else {
        return;
    };
    let at = parts.len();
    parts.push(Part {
        bounds,
        first,
        count: small.len(),
        second: None,
    });
    if small.len() <= FEW {
        return;
    }
    let axis = bounds.longest();
    let middle = |small: &Small| small.corners.iter().map(|corner| corner[axis]).sum::<f64>();
    let half = small.len() / 2;
    small.select_nth_unstable_by(half, |a, b| middle(a).total_cmp(&middle(b)));
    let (one, other) = small.split_at_mut(half);
    halve(one, first, parts);
    parts[at].second = Some(parts.len());
    halve(other, first + half, parts);
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    /// A piece along the X axis from the origin, `length` long.
    fn along_x(length: f64, least: f64) -> Small {
        Small::piece(1, [[0.0; 3], [length, 0.0, 0.0]], least)
    }

    #[test]
    fn an_element_may_be_a_growth_larger_for_each_mm_from_a_small_one() {
        // By hand. A piece from the origin to (3, 4, 0), 5 long, and a growth of 0.5: 5 on it;
        // 2 off its side, 6; 12 over its far end, 11; 5 before its near end, 7.5.
        let beside = Growth::new(
            [Small::piece(1, [[0.0; 3], [3.0, 4.0, 0.0]], 1.0)].into_iter(),
            20.0,
            0.5,
        );
        for (p, size) in [
            ([0.0, 0.0, 0.0], 5.0),
            ([1.5, 2.0, 2.0], 6.0),
            ([3.0, 4.0, 12.0], 11.0),
            ([-3.0, -4.0, 0.0], 7.5),
        ] {
            assert!((beside.at(p, 20.0) - size).abs() < 1e-14, "{p:?}");
        }
        // The triangle with sides 3, 4, and 5 on XY, 4 in the mean, and a growth of 0.25: on it,
        // 4; 8 over it, 6, and under it alike; 2 outside its side of 3, 4.5; 5 from its right
        // angle, 5.25; and 12 over a point 5 past the far corner of its side of 4, 13 away, 7.25.
        let triangle = [[0.0; 3], [3.0, 0.0, 0.0], [0.0, 4.0, 0.0]];
        for turn in 0..3 {
            let mut corners = triangle;
            corners.rotate_left(turn);
            let beside = Growth::new([Small::triangle(corners, 1.0)].into_iter(), 20.0, 0.25);
            for (p, size) in [
                ([1.0, 1.0, 0.0], 4.0),
                ([1.0, 1.0, 8.0], 6.0),
                ([1.0, 1.0, -8.0], 6.0),
                ([1.0, -2.0, 0.0], 4.5),
                ([-3.0, -4.0, 0.0], 5.25),
                ([0.0, 9.0, 12.0], 7.25),
            ] {
                assert!((beside.at(p, 20.0) - size).abs() < 1e-14, "{p:?}");
                assert_eq!(beside.at(p, 3.0), 3.0, "never more than was asked");
            }
        }
    }

    #[test]
    fn what_is_shorter_than_the_least_counts_for_the_least_and_what_is_whole_for_nothing() {
        let at_it = |small: Small| Growth::new([small].into_iter(), 5.0, 0.3).at([0.0; 3], 9.0);
        assert_eq!(at_it(along_x(0.01, 1.0)), 1.0);
        assert_eq!(at_it(along_x(4.0, 1.0)), 4.0);
        // Under 1 mm across, a triangle counts for the least as well.
        let speck = [[0.0; 3], [0.1, 0.0, 0.0], [0.0, 0.1, 0.0]];
        assert_eq!(at_it(Small::triangle(speck, 1.0)), 1.0);
        // As large as any may be: nothing is held to it.
        assert_eq!(at_it(along_x(5.0, 1.0)), 9.0);
        assert_eq!(Growth::default().at([0.0; 3], 9.0), 9.0);
        // Of no length at all, a piece is still where it is: (3, 4, 0) is 5 from it, so the
        // least, 1, and 0.5 × 5.
        let point = Growth::new([along_x(0.0, 1.0)].into_iter(), 5.0, 0.5);
        assert_eq!(point.at([3.0, 4.0, 0.0], 9.0), 3.5);
    }

    #[test]
    fn a_half_that_cant_allow_less_than_whats_found_isnt_looked_in() {
        // Eight pieces 1 mm long, halved along X into two fours, too few to halve again. The
        // first four go from the origin to (4, 0, 0), and one ends there, so 1 is allowed
        // there. The rest are past it, 2 mm to either side: their box holds the point, so it
        // could allow 1 too, and no less. Of two that may allow the same, the first is looked
        // in first, so its four are looked at, and none of the rest.
        let piece = |[x, y]: [f64; 2]| Small::piece(1, [[x, y, 0.0], [x + 1.0, y, 0.0]], 0.5);
        let first = [[0.0, 0.0], [1.0, 0.0], [2.0, 0.0], [3.0, 0.0]];
        let rest = [[4.0, 2.0], [4.0, -2.0], [5.0, 2.0], [5.0, -2.0]];
        let beside = Growth::new(first.into_iter().chain(rest).map(piece), 8.0, 0.5);
        let found = beside.found([4.0, 0.0, 0.0], 8.0, None);
        assert_eq!((found.least, found.looked_at), (1.0, 4));
    }

    #[test]
    fn a_box_is_halved_along_its_longest_side_the_first_of_those_as_long() {
        // From a corner off the origin, so where the box is can't pass for how long it is.
        let low = [-9.0, -1.0, 5.0];
        for (long, axis) in [
            ([3.0, 2.0, 1.0], 0),
            ([3.0, 1.0, 2.0], 0),
            ([2.0, 3.0, 1.0], 1),
            ([1.0, 3.0, 2.0], 1),
            ([2.0, 1.0, 3.0], 2),
            ([1.0, 2.0, 3.0], 2),
            ([2.0, 2.0, 1.0], 0),
            ([2.0, 1.0, 2.0], 0),
            ([1.0, 2.0, 2.0], 1),
        ] {
            let high = [0, 1, 2].map(|k| low[k] + long[k]);
            let whole = Bounds::of(&Small::piece(1, [low, high], 1.0));
            assert_eq!(whole.longest(), axis, "{long:?}");
        }
    }

    #[test]
    fn an_edges_own_pieces_dont_hold_it_back_and_anothers_do() {
        // Edge 1 along X in 100 pieces of 1 mm, and one piece of edge 2, 4 mm long, across it 10
        // mm past its end. 2 mm up from edge 1's middle, by hand: beside its own pieces 1 + 0.5
        // × 2; along it, only the other's, 60 mm off, 4 + 0.5 × √(60² + 2²).
        let own = |i: u32| {
            let [from, to] = [i, i + 1].map(|x| [f64::from(x), 0.0, 0.0]);
            Small::piece(1, [from, to], 0.5)
        };
        let other = Small::piece(2, [[110.0, -2.0, 0.0], [110.0, 2.0, 0.0]], 0.5);
        let beside = Growth::new((0..100).map(own).chain([other]), 1e3, 0.5);
        let up = [50.0, 0.0, 2.0];
        assert!((beside.at(up, 1e3) - 2.0).abs() < 1e-14);
        assert!((beside.along(2, up, 1e3) - 2.0).abs() < 1e-14);
        let far = 4.0 + 0.5 * libm::hypot(60.0, 2.0);
        assert!((beside.along(1, up, 1e3) - far).abs() < 1e-12);
        assert_eq!(beside.along(1, up, 9.0), 9.0, "never more than was asked");
        // Its own are passed over many at a time: only the few kept with the other's are come to.
        assert!(beside.found(up, 1e3, Some(1)).looked_at <= FEW);
        // A skin's triangles are of no edge, and hold back any.
        let flat = Small::triangle([[0.0; 3], [3.0, 0.0, 0.0], [0.0, 4.0, 0.0]], 1.0);
        let beside = Growth::new([flat].into_iter(), 20.0, 0.25);
        assert_eq!(beside.along(1, [0.0; 3], 20.0), 4.0);
    }

    /// A number that's sometimes one of a few, so that places, boxes, and distances tie.
    fn coordinate() -> impl Strategy<Value = f64> {
        prop_oneof![
            2 => (-3i32..=3).prop_map(f64::from),
            3 => -30.0..30.0,
            1 => (-30.0..30.0).prop_map(|x| x * 1e-7),
        ]
    }

    fn point() -> impl Strategy<Value = Point> {
        [coordinate(), coordinate(), coordinate()]
    }

    /// A piece, a triangle, or a triangle as good as flat.
    fn small() -> impl Strategy<Value = Small> {
        let least = prop_oneof![Just(1.0), Just(0.001)];
        let parts = (0..4, 0..3u32, [point(), point(), point()], least);
        parts.prop_map(|(kind, edge, [a, b, c], least)| match kind {
            0 | 1 => Small::piece(edge, [a, b], least),
            2 => Small::triangle([a, b, c], least),
            _ => {
                let near = [0, 1, 2].map(|k| (a[k] + b[k]) / 2.0 + c[k] * 1e-9);
                Small::triangle([a, b, near], least)
            }
        })
    }

    proptest! {
        #[test]
        fn the_size_is_the_least_of_all_to_the_bit_whatever_order_they_came_in(
            (given, shuffled) in prop::collection::vec(small(), 0..200)
                .prop_flat_map(|all| (Just(all.clone()), Just(all).prop_shuffle())),
            points in prop::collection::vec(point(), 1..20),
            growth in prop_oneof![Just(0.3), 1e-3..10.0],
            most in prop_oneof![Just(1e9), 0.5..50.0],
        ) {
            const SIZE: f64 = 1e6;
            let one = Growth::new(given.iter().copied(), SIZE, growth);
            let other = Growth::new(shuffled.into_iter(), SIZE, growth);
            for p in points {
                // Every one looked at, with no tree.
                let least = |but: Option<u32>| {
                    given
                        .iter()
                        .filter(|small| but.is_none() || small.edge != but)
                        .map(|small| small.allows(p, growth))
                        .fold(most, f64::min)
                        .to_bits()
                };
                prop_assert_eq!(one.at(p, most).to_bits(), least(None));
                prop_assert_eq!(other.at(p, most).to_bits(), least(None));
                for edge in 0..3 {
                    prop_assert_eq!(one.along(edge, p, most).to_bits(), least(Some(edge)));
                    prop_assert_eq!(other.along(edge, p, most).to_bits(), least(Some(edge)));
                }
            }
        }

        #[test]
        fn a_size_grows_no_faster_than_it_may(
            all in prop::collection::vec(small(), 1..50),
            [p, q] in [point(), point()],
        ) {
            // Whatever is near: from any point to any other, by the growth for each mm at most.
            let beside = Growth::new(all.into_iter(), 1e6, 0.3);
            let [at_p, at_q] = [p, q].map(|p| beside.at(p, 1e9));
            prop_assert!((at_p - at_q).abs() <= 0.3 * norm(sub(p, q)) + 1e-6);
        }
    }

    /// A flat skin of `across` × `across` squares 1 mm wide, each in two triangles.
    fn skin(across: u32) -> impl Iterator<Item = Small> {
        (0..across).flat_map(move |i| {
            (0..across).flat_map(move |j| {
                let at = |i: u32, j: u32| [f64::from(i), f64::from(j), 0.0];
                let [a, b, c, d] = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
                [[a, b, c], [a, c, d]].map(|corners| Small::triangle(corners, 0.5))
            })
        })
    }

    #[test]
    fn a_point_costs_no_more_among_half_a_million_elements_than_among_two_thousand() {
        // A closed skin has two nodes to a triangle, its middles counted, so one of 524,288 has
        // more than a mesh may. Points on it, over it, and past its edge, as far as any small
        // element can matter: (8 − 1.14) ÷ 0.3 = 22.9 mm.
        let dearest = |across: u32| {
            let beside = Growth::new(skin(across), 8.0, 0.3);
            assert_eq!(beside.small.len(), 2 * (across * across) as usize);
            let middle = f64::from(across / 2);
            let points = [0.0, 0.5, 3.0, 22.0, 30.0].into_iter().flat_map(|up| {
                [0.0, 0.25, 0.5].into_iter().flat_map(move |off| {
                    let there = [middle + off, middle + off * off, up];
                    [there, [there[0], -up, up], [-up, -up, 0.0]]
                })
            });
            points
                .map(|p| beside.found(p, 8.0, None).looked_at)
                .max()
                .unwrap()
        };
        let [few, most] = [32, 512].map(dearest);
        assert!(few <= 64 && most <= 64, "{few}, then {most}");
    }
}
