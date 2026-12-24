//! Vectors, turns, and frames. Every function is plain arithmetic, `sqrt`, or `libm`'s.

pub type V = [f64; 3];
pub type M = [[f64; 3]; 3]; // rows

pub fn add(a: V, b: V) -> V { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }
pub fn sub(a: V, b: V) -> V { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
pub fn mul(s: f64, a: V) -> V { [s * a[0], s * a[1], s * a[2]] }
pub fn dot(a: V, b: V) -> f64 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
pub fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn norm(a: V) -> f64 { dot(a, a).sqrt() }

pub fn column(m: &M, c: usize) -> V { [m[0][c], m[1][c], m[2][c]] }
pub fn apply(m: &M, v: V) -> V { [dot(m[0], v), dot(m[1], v), dot(m[2], v)] }

/// A unit quaternion, x y z w.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Q(pub [f64; 4]);

impl Q {
    pub const ONE: Q = Q([0.0, 0.0, 0.0, 1.0]);
    pub fn times(self, o: Q) -> Q {
        let ([ax, ay, az, aw], [bx, by, bz, bw]) = (self.0, o.0);
        Q([
            aw * bx + ax * bw + ay * bz - az * by,
            aw * by - ax * bz + ay * bw + az * bx,
            aw * bz + ax * by - ay * bx + az * bw,
            aw * bw - ax * bx - ay * by - az * bz,
        ])
    }
    pub fn back(self) -> Q { let q = self.0; Q([-q[0], -q[1], -q[2], q[3]]) }
    pub fn unit(self) -> Q {
        let q = self.0;
        let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
        Q([q[0] / n, q[1] / n, q[2] / n, q[3] / n])
    }
    pub fn matrix(self) -> M {
        let [x, y, z, w] = self.0;
        [
            [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)],
            [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)],
            [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)],
        ]
    }
    pub fn from_matrix(m: &M) -> Q {
        let t = m[0][0] + m[1][1] + m[2][2];
        let q = if t > 0.0 {
            let s = (t + 1.0).sqrt() * 2.0;
            [(m[2][1] - m[1][2]) / s, (m[0][2] - m[2][0]) / s, (m[1][0] - m[0][1]) / s, s / 4.0]
        } else if m[0][0] >= m[1][1] && m[0][0] >= m[2][2] {
            let s = (1.0 + m[0][0] - m[1][1] - m[2][2]).sqrt() * 2.0;
            [s / 4.0, (m[0][1] + m[1][0]) / s, (m[0][2] + m[2][0]) / s, (m[2][1] - m[1][2]) / s]
        } else if m[1][1] >= m[2][2] {
            let s = (1.0 + m[1][1] - m[0][0] - m[2][2]).sqrt() * 2.0;
            [(m[0][1] + m[1][0]) / s, s / 4.0, (m[1][2] + m[2][1]) / s, (m[0][2] - m[2][0]) / s]
        } else {
            let s = (1.0 + m[2][2] - m[0][0] - m[1][1]).sqrt() * 2.0;
            [(m[0][2] + m[2][0]) / s, (m[1][2] + m[2][1]) / s, s / 4.0, (m[1][0] - m[0][1]) / s]
        };
        Q(q).unit()
    }
    /// The turn of `w`: its length in radians, about its direction.
    pub fn exp(w: V) -> Q {
        let a = norm(w);
        if a < 1e-10 {
            return Q([w[0] / 2.0, w[1] / 2.0, w[2] / 2.0, 1.0]).unit();
        }
        let s = libm::sin(a / 2.0) / a;
        Q([w[0] * s, w[1] * s, w[2] * s, libm::cos(a / 2.0)]).unit()
    }
    /// The one of the two quaternions of this turn whose last part is positive, or, at half a
    /// turn, whose first part that isn't zero is.
    pub fn canonical(self) -> Q {
        let q = self.0;
        let first = [q[3], q[0], q[1], q[2]].into_iter().find(|c| *c != 0.0).unwrap_or(1.0);
        if first < 0.0 { Q([-q[0], -q[1], -q[2], -q[3]]) } else { self }
    }
    /// The turn as a vector: `exp`'s inverse, at most half a turn.
    pub fn log(self) -> V {
        let [x, y, z, w] = self.canonical().0;
        let n = norm([x, y, z]);
        if n < 1e-10 {
            return mul(2.0 / w, [x, y, z]);
        }
        mul(2.0 * libm::atan2(n, w) / n, [x, y, z])
    }
}

/// A place: a position and a turn.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pose {
    pub p: V,
    pub q: Q,
}

impl Pose {
    pub const ZERO: Pose = Pose { p: [0.0; 3], q: Q::ONE };
    pub fn times(self, o: Pose) -> Pose {
        Pose { p: add(self.p, apply(&self.q.matrix(), o.p)), q: self.q.times(o.q).unit() }
    }
    pub fn back(self) -> Pose {
        let q = self.q.back();
        Pose { p: mul(-1.0, apply(&q.matrix(), self.p)), q }
    }
    pub fn at(p: V) -> Pose { Pose { p, q: Q::ONE } }
}

pub const DEG: f64 = core::f64::consts::PI / 180.0;
pub const TAU: f64 = 2.0 * core::f64::consts::PI;

pub fn about(axis: usize, degrees: f64) -> Q {
    let mut w = [0.0; 3];
    w[axis] = degrees * DEG;
    Q::exp(w)
}

/// `x` brought within half a turn of 0.
pub fn wrap(x: f64) -> f64 { x - TAU * (x / TAU + 0.5).floor() }
