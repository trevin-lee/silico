//! A construction plane placed (docs/ports/construction-planes.md, sections 7.3 and 7.4): its
//! unit normal n and its offset d, every point x with n·x = d, worked out in the core from its
//! method's references as `describe` already gives them (a planar face's normal and location,
//! an edge's ends and curve, a vertex's point), so no worker runs for a plane. Every number is
//! f64 arithmetic in a fixed order, angles through `libm`, so a plane is the same on every
//! platform. Nothing of how it was made (FreeCAD's centroid, its point on the edge) is kept: a
//! sketch on a plane takes its frame from n and d alone, as a sketch on a face does (F1, F2).

use silico_protocol::{
    EdgeCurve, EdgeDescription, FaceFrame, FaceFrameError, LENGTH_TOLERANCE, SketchPlane,
    past_frame_reach, vec3,
};

use crate::document::{
    AxisReference, AxisToken, ElementName, FeatureId, NameField, OriginOrName, PlaneMethod,
    PlaneReference,
};
use crate::face_plane::Placed;
use crate::references::cut_short;
use crate::{Error, ErrorCode};

/// The most a hinge may cross the plane it's measured from, as the sine of the angle between
/// them, |h · n|: 1e-7, the model's length tolerance over a unit length (section 7.3).
pub(crate) const HINGE_CROSSING: f64 = 1e-7;

/// A plane placed: its unit normal and its offset along it from the model's origin, every
/// point x with normal · x = offset. A plane's `reversed` is in it: its normal is the one a
/// sketch on it and a plane built on it take. The normal is an origin plane's, exactly, or
/// one `vec3::normalize` from exact (each method's arithmetic ends in one, and an offset
/// takes its plane's), so a unit to a few ulps, within the 4ε a mirror and a draft take,
/// however many planes it's built on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlaneAt {
    pub normal: [f64; 3],
    pub offset: f64,
}

impl PlaneAt {
    /// An origin plane: its normal D6's (+Z, −Y, +X), through the origin.
    pub(crate) fn of_origin(plane: crate::document::OriginPlane) -> PlaneAt {
        PlaneAt {
            normal: SketchPlane::from(plane).normal(),
            offset: 0.0,
        }
    }

    /// The point of it nearest the model's origin, n · d: the origin of a sketch on it (F2).
    pub fn origin(&self) -> [f64; 3] {
        self.normal.map(|c| c * self.offset + 0.0)
    }

    /// The x a sketch on it takes when none is given: F1's token for its normal
    /// ([`AxisToken::default_x`]), as a face's.
    pub fn default_x(&self) -> AxisToken {
        AxisToken::default_x(self.normal)
    }

    /// The frame of a sketch on it, its x following `x`, flipped if `reversed` (F1, F2, as
    /// [`face_plane::frame`](crate::face_plane::frame) makes a face's): a `reversed` sketch's
    /// is the frame of −n, −d, and −a, its origin and y the same and its x negated.
    pub(crate) fn frame(&self, x: AxisToken, reversed: bool) -> Result<FaceFrame, FaceFrameError> {
        let sign = if reversed { -1.0 } else { 1.0 };
        FaceFrame::on_plane(
            self.normal.map(|c| c * sign),
            self.offset * sign,
            x.axis().map(|c| c * sign),
        )
    }

    /// Flipped: its normal and offset negated, the same points.
    fn flipped(self) -> PlaneAt {
        PlaneAt {
            normal: self.normal.map(|c| -c),
            offset: -self.offset,
        }
    }

    /// Every zero +0, as a frame's are, so no −0 reaches a key or a read.
    fn plus_zero(self) -> PlaneAt {
        PlaneAt {
            normal: self.normal.map(|c| c + 0.0),
            offset: self.offset + 0.0,
        }
    }
}

/// Why a plane isn't placed yet, or can't be.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Stop {
    /// A reference may be in a solid not built yet: the feature named.
    Waits(FeatureId),
    /// A reference is broken, or its solid failed or was blocked, or it can't make a plane:
    /// as the rounds keep it (never [`Placed::Frame`] or [`Placed::Plane`]).
    Not(Placed),
}

/// A plane's references as the rebuild finds them, each named by the field that holds it.
pub(crate) trait References {
    /// The plane feature `plane`, placed.
    fn plane(&mut self, plane: &FeatureId) -> Result<PlaneAt, Stop>;
    /// The planar face `name`: its unit normal, made a unit as a face sketch's is
    /// ([`FaceFrame::unit_normal`]), and a point on it, its plane's own location.
    fn face(&mut self, name: &ElementName, field: NameField) -> Result<([f64; 3], [f64; 3]), Stop>;
    /// The edge `name`, as `describe` gives it.
    fn edge(&mut self, name: &ElementName, field: NameField) -> Result<EdgeDescription, Stop>;
    /// The vertex `name`'s point.
    fn vertex(&mut self, name: &ElementName, field: NameField) -> Result<[f64; 3], Stop>;
}

/// Whether `method` names an element of the model: a face, an edge, or a vertex, so it's
/// placed only once the solids those can be in are built, in the rebuild's rounds. One that
/// names only origin planes, origin axes, and planes is placed as it's planned.
pub(crate) fn names_elements(method: &PlaneMethod) -> bool {
    match method {
        PlaneMethod::Offset { from, .. } => from.name().is_some(),
        PlaneMethod::Angle { from, hinge, .. } => from.name().is_some() || hinge.name().is_some(),
        PlaneMethod::ThreePoints { .. } | PlaneMethod::NormalToEdge { .. } => true,
    }
}

/// The plane `id`, made by `method` and flipped if `reversed`, its references found by
/// `found` in the order its fields are written (section 7.3): `from`, then the hinge; the
/// points in order; the edge. The first that waits or can't be used stops it; then the
/// method's arithmetic, and its refusals (section 7.5's rebuild table), each `invalid_input`
/// naming the plane and the field.
pub(crate) fn place(
    id: &FeatureId,
    method: &PlaneMethod,
    reversed: bool,
    found: &mut dyn References,
) -> Result<PlaneAt, Stop> {
    let placed = match method {
        PlaneMethod::Offset { from, distance } => {
            let from = plane_of(from, found)?;
            PlaneAt {
                normal: from.normal,
                offset: from.offset + distance.mm(),
            }
        }
        PlaneMethod::Angle { from, hinge, angle } => {
            let from = plane_of(from, found)?;
            let (h, q) = hinge_of(id, hinge, found)?;
            angled(id, hinge, from, h, q, angle.degrees())?
        }
        PlaneMethod::ThreePoints { points } => {
            let mut at = Vec::with_capacity(points.len());
            for (i, point) in points.iter().enumerate() {
                at.push(found.vertex(point, NameField::Point(i))?);
            }
            through(id, points, &at)?
        }
        PlaneMethod::NormalToEdge { edge, at } => {
            let described = found.edge(edge, NameField::SquareTo)?;
            square_to(id, edge, &described, at.fraction())?
        }
    };
    let placed = if reversed { placed.flipped() } else { placed }.plus_zero();
    within_reach(id, placed)
}

/// The plane a `from` names: an origin plane's, a plane feature's, or a planar face's, its
/// normal the face's made a unit and its offset n · p.
fn plane_of(from: &PlaneReference, found: &mut dyn References) -> Result<PlaneAt, Stop> {
    match from {
        PlaneReference::Origin(plane) => Ok(PlaneAt::of_origin(*plane)),
        PlaneReference::Feature(plane) => found.plane(plane),
        PlaneReference::Face(name) => {
            let (normal, location) = found.face(name, NameField::From)?;
            Ok(PlaneAt {
                normal,
                offset: vec3::dot(normal, location),
            })
        }
    }
}

/// A hinge's unit direction h and a point q on its line: an origin axis's +X, +Y, or +Z
/// through the origin; a straight edge's from its start to its end, through its start.
fn hinge_of(
    id: &FeatureId,
    hinge: &AxisReference,
    found: &mut dyn References,
) -> Result<([f64; 3], [f64; 3]), Stop> {
    match hinge {
        OriginOrName::Origin(axis) => Ok((crate::pattern::unit(*axis), [0.0; 3])),
        OriginOrName::Name(name) => {
            let edge = found.edge(name, NameField::Hinge)?;
            match edge.curve {
                EdgeCurve::Line => {
                    Ok((vec3::normalize(vec3::sub(edge.end, edge.start)), edge.start))
                }
                _ => Err(refused(crate::pattern::wrong(
                    id,
                    &NameField::Hinge.to_string(),
                    name,
                    &format!(
                        "is {}: a hinge is a straight edge",
                        crate::pattern::what(&crate::pattern::Geometry::Edge(edge))
                    ),
                    "name a straight edge, or give x, y, or z",
                ))),
            }
        }
    }
}

/// The plane through the hinge's line (direction `h`, through `q`) at `degrees` to `from`:
/// h made square to `from`'s normal once it's found to lie in `from` or run parallel to it,
/// and `from`'s normal turned right-handed about h by the angle (Rodrigues' formula, h · n
/// being 0): n = cos A · n_from + sin A · (h × n_from), made a unit again, d = n · q. The
/// turn is a unit only to its rounding, and a plane at an angle to one at an angle drifts
/// further, an ulp or so a plane (eleven 40° apart end 4.5 ulps short, past the 4ε a mirror's
/// and a draft's normal are held to): made a unit, as the other methods' normals are, so
/// every plane's normal is one `vec3::normalize` from exact, however long its chain, as
/// FreeCAD's `gp_Dir` makes a datum's (R8-H).
fn angled(
    id: &FeatureId,
    hinge: &AxisReference,
    from: PlaneAt,
    h: [f64; 3],
    q: [f64; 3],
    degrees: f64,
) -> Result<PlaneAt, Stop> {
    let n_from = from.normal;
    let across = vec3::dot(h, n_from);
    if across.abs() > HINGE_CROSSING {
        let crossing = libm::asin(across.abs().min(1.0)).to_degrees();
        let mut error = Error::new(
            ErrorCode::InvalidInput,
            format!(
                "plane {id}'s hinge crosses its plane at {}°: a hinge must lie in the plane it's measured from or run parallel to it",
                about(crossing)
            ),
        )
        .with_feature(id.as_str())
        .with_parameter(NameField::Hinge.to_string())
        .with_cause(format!(
            "the sine of the angle between them is {}, past the {} a hinge may cross by",
            silico_protocol::format_number(across.abs()),
            silico_protocol::format_number(HINGE_CROSSING)
        ))
        .with_suggestion(
            "name an edge of the face, or one parallel to it; for a plane square to the edge, use normal_to_edge",
        );
        if let Some(name) = hinge.name() {
            error = error.with_element(cut_short(name.as_str()));
        }
        return Err(refused(error));
    }
    let h = vec3::normalize([0, 1, 2].map(|k| h[k] - n_from[k] * across));
    let a = silico_protocol::radians(degrees);
    let (cos, sin) = (libm::cos(a), libm::sin(a));
    let turned = vec3::cross(h, n_from);
    let normal = vec3::normalize([0, 1, 2].map(|k| cos * n_from[k] + sin * turned[k]));
    Ok(PlaneAt {
        normal,
        offset: vec3::dot(normal, q),
    })
}

/// The plane through three points, its normal by the right-hand rule on their order:
/// n = (p₁ − p₀) × (p₂ − p₀), made a unit, d = n · p₀. Refused if two are within the
/// model's length tolerance of each other, or if all three lie on one line: the triangle's
/// least height (twice its area over its longest side) at most that tolerance (decision 9).
fn through(id: &FeatureId, names: &[ElementName], points: &[[f64; 3]]) -> Result<PlaneAt, Stop> {
    let [p0, p1, p2] = match points {
        [p0, p1, p2] => [*p0, *p1, *p2],
        _ => {
            return Err(refused(silico_bug(
                "a three-points plane didn't have three points, though the gate checked it",
                id,
            )));
        }
    };
    let pairs = [(0, 1, p0, p1), (0, 2, p0, p2), (1, 2, p1, p2)];
    let sides = pairs.map(|(_, _, a, b)| vec3::norm(vec3::sub(b, a)));
    for ((i, j, _, _), side) in pairs.into_iter().zip(sides) {
        if side <= LENGTH_TOLERANCE {
            return Err(refused(
                Error::new(
                    ErrorCode::InvalidInput,
                    format!(
                        "plane {id}'s points method.points.{i} and method.points.{j} are {} mm apart, within {} mm: three points make one plane only where no two are at one place",
                        silico_protocol::format_number(side),
                        silico_protocol::format_number(LENGTH_TOLERANCE)
                    ),
                )
                .with_feature(id.as_str())
                .with_parameter("method.points")
                .with_elements(
                    [i, j]
                        .into_iter()
                        .filter_map(|k| names.get(k))
                        .map(|name| cut_short(name.as_str())),
                )
                .with_suggestion("name three vertices apart from each other"),
            ));
        }
    }
    let normal = vec3::cross(vec3::sub(p1, p0), vec3::sub(p2, p0));
    let longest = sides.into_iter().fold(0.0_f64, f64::max);
    let height = vec3::norm(normal) / longest;
    if height.is_nan() || height <= LENGTH_TOLERANCE {
        return Err(refused(
            Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "plane {id}'s three points lie on one line: the triangle they make is {} mm high at most, within {} mm, so no one plane passes through them",
                    silico_protocol::format_number(height),
                    silico_protocol::format_number(LENGTH_TOLERANCE)
                ),
            )
            .with_feature(id.as_str())
            .with_parameter("method.points")
            .with_elements(names.iter().map(|name| cut_short(name.as_str())))
            .with_suggestion("name a point off the line through the other two"),
        ));
    }
    let normal = vec3::normalize(normal);
    Ok(PlaneAt {
        normal,
        offset: vec3::dot(normal, p0),
    })
}

/// The plane square to `edge` at `t` of its length from its start, its normal the edge's
/// unit tangent there, toward its end (decision 5): a line's p = s + t(e − s), τ its
/// direction; a circle's or an arc's p its start turned about its axis by t of its sweep
/// (its length over its radius, a whole turn for a whole circle, whose start is its end),
/// τ = a × (p − c) made a unit. Any other curve is refused.
fn square_to(
    id: &FeatureId,
    name: &ElementName,
    edge: &EdgeDescription,
    t: f64,
) -> Result<PlaneAt, Stop> {
    let (s, e) = (edge.start, edge.end);
    let (point, tangent) = match &edge.curve {
        EdgeCurve::Line => {
            let along = vec3::sub(e, s);
            (
                [0, 1, 2].map(|k| s[k] + t * along[k]),
                vec3::normalize(along),
            )
        }
        EdgeCurve::Circle { axis, radius } => {
            let c = axis.origin;
            let a = vec3::normalize(axis.direction);
            // Ends that meet, within the tolerance, are a whole turn's, or a sliver's of an
            // arc shorter than the tolerance: its length says which, more than half a turn
            // or less.
            let whole = vec3::norm(vec3::sub(e, s)) <= LENGTH_TOLERANCE
                && edge.length > std::f64::consts::PI * radius;
            let sweep = if whole {
                std::f64::consts::TAU
            } else {
                edge.length / radius
            };
            let turn = t * sweep;
            let (cos, sin) = (libm::cos(turn), libm::sin(turn));
            // The start turned about a: v cos + (a × v) sin, without Rodrigues' term along a,
            // (a · v)(1 − cos) a. The plane can't see a part of the point along a (its
            // normal is a × (point − c), and a × a is 0; its offset is the normal, square
            // to a, dotted with the point), and v, from the centre to a point on the
            // circle, has none but the description's rounding.
            let v = vec3::sub(s, c);
            let av = vec3::cross(a, v);
            let point = [0, 1, 2].map(|k| c[k] + (v[k] * cos + av[k] * sin));
            (point, vec3::normalize(vec3::cross(a, vec3::sub(point, c))))
        }
        _ => {
            return Err(refused(crate::pattern::wrong(
                id,
                &NameField::SquareTo.to_string(),
                name,
                &format!(
                    "is {}: a plane is made square only to a straight or circular edge",
                    crate::pattern::what(&crate::pattern::Geometry::Edge(edge.clone()))
                ),
                "name a straight or circular edge",
            )));
        }
    };
    Ok(PlaneAt {
        normal: tangent,
        offset: vec3::dot(tangent, point),
    })
}

/// `placed`, if it's a plane a sketch can be placed on: finite, and its origin n·d within
/// √3 · 1e6 mm of the model's origin (a face sketch's reach, `MAX_FRAME_ORIGIN`), measured
/// as a frame on it measures its origin ([`past_frame_reach`]: the length of n·d, which a
/// unit n only to rounding makes an ulp longer or shorter than |d|), so a plane placed is
/// one a frame can be made on; else refused, naming the plane and its `method`.
fn within_reach(id: &FeatureId, placed: PlaneAt) -> Result<PlaneAt, Stop> {
    let finite = placed.offset.is_finite() && placed.normal.iter().all(|c| c.is_finite());
    if !finite {
        return Err(refused(silico_bug(
            &format!("plane {id}'s normal or offset came out not finite: {placed:?}"),
            id,
        )));
    }
    if let Some(reach) = past_frame_reach(placed.origin()) {
        return Err(refused(
            Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "plane {id} is {} mm from the model's origin: past √3 · 1e6 mm (a kilometre on each axis), as far as a sketch's plane may be",
                    silico_protocol::format_number(reach)
                ),
            )
            .with_feature(id.as_str())
            .with_parameter("method")
            .with_suggestion("build the plane nearer the model's origin"),
        ));
    }
    Ok(placed)
}

/// `error`, as the plane's failure.
fn refused(error: Error) -> Stop {
    Stop::Not(Placed::Failed(error))
}

/// A bug's error, naming the plane.
fn silico_bug(message: &str, id: &FeatureId) -> Error {
    Error::bug(message).with_feature(id.as_str())
}

/// `degrees`, to a millionth of a degree, as a message says an angle.
fn about(degrees: f64) -> String {
    silico_protocol::format_number(libm::round(degrees * 1e6) / 1e6)
}

#[cfg(test)]
mod tests {
    //! Each row of docs/ports/construction-planes.md, section 7.3's table, and section 7.8's
    //! planes on planes and refusals, worked by hand there from closed forms (√2, √3, √5, √6,
    //! √30, and sin and cos of 22.5°), written here as literals, never through the code's
    //! own trigonometry. A unit vector's components are held within 4ε of their values; an
    //! offset and an origin's components within 4ε times the sum of the absolute terms the
    //! offset d = n · q is computed from (section 7.8), given with each row.

    use std::collections::BTreeMap;

    use silico_protocol::{Axis, EdgeCurve, EdgeDescription};

    use super::*;
    use crate::document::OriginAxis;
    use crate::document::{Angle, Length, OriginPlane, Proportion};

    const EPS4: f64 = 4.0 * f64::EPSILON;
    /// √3 / 2, and 5√3.
    const HALF_ROOT3: f64 = 0.866_025_403_784_438_6;
    const FIVE_ROOT3: f64 = 8.660_254_037_844_386;
    /// sin and cos of 22.5°.
    const SIN: f64 = 0.382_683_432_365_089_8;
    const COS: f64 = 0.923_879_532_511_286_7;

    /// The top of a 20 × 20 × 10 block, its front top edge from (0, 0, 10) to (20, 0, 10),
    /// its back top edge from (0, 20, 10) to (20, 20, 10), and the rest of the cases' edges
    /// and points, as `describe` would give them.
    #[derive(Default)]
    struct Found {
        planes: BTreeMap<String, PlaneAt>,
        faces: BTreeMap<String, ([f64; 3], [f64; 3])>,
        edges: BTreeMap<String, EdgeDescription>,
        vertices: BTreeMap<String, [f64; 3]>,
    }

    fn missing(name: &str) -> Stop {
        Stop::Not(Placed::Failed(Error::new(
            ErrorCode::ReferenceBroken,
            format!("{name} isn't in the test's model"),
        )))
    }

    impl References for Found {
        fn plane(&mut self, plane: &FeatureId) -> Result<PlaneAt, Stop> {
            self.planes
                .get(plane.as_str())
                .copied()
                .ok_or_else(|| Stop::Waits(plane.clone()))
        }
        fn face(&mut self, name: &ElementName, _: NameField) -> Result<([f64; 3], [f64; 3]), Stop> {
            self.faces
                .get(name.as_str())
                .copied()
                .ok_or_else(|| missing(name.as_str()))
        }
        fn edge(&mut self, name: &ElementName, _: NameField) -> Result<EdgeDescription, Stop> {
            self.edges
                .get(name.as_str())
                .cloned()
                .ok_or_else(|| missing(name.as_str()))
        }
        fn vertex(&mut self, name: &ElementName, _: NameField) -> Result<[f64; 3], Stop> {
            self.vertices
                .get(name.as_str())
                .copied()
                .ok_or_else(|| missing(name.as_str()))
        }
    }

    fn line(start: [f64; 3], end: [f64; 3]) -> EdgeDescription {
        EdgeDescription {
            curve: EdgeCurve::Line,
            length: vec3::norm(vec3::sub(end, start)),
            start,
            end,
            middle: [0, 1, 2].map(|k| (start[k] + end[k]) / 2.0),
        }
    }

    fn block() -> Found {
        let mut found = Found::default();
        found
            .faces
            .insert("top".into(), ([0.0, 0.0, 1.0], [0.0, 0.0, 10.0]));
        found
            .edges
            .insert("front".into(), line([0.0, 0.0, 10.0], [20.0, 0.0, 10.0]));
        found.edges.insert(
            "front back".into(),
            line([20.0, 0.0, 10.0], [0.0, 0.0, 10.0]),
        );
        found
            .edges
            .insert("back".into(), line([0.0, 20.0, 10.0], [20.0, 20.0, 10.0]));
        found
            .edges
            .insert("rise".into(), line([0.0, 0.0, 0.0], [0.0, 0.0, 10.0]));
        found.edges.insert(
            "pad front".into(),
            line([10.0, 0.0, 10.0], [30.0, 0.0, 10.0]),
        );
        found.edges.insert(
            "quarter".into(),
            EdgeDescription {
                curve: EdgeCurve::Circle {
                    axis: Axis {
                        origin: [30.0, 0.0, 0.0],
                        direction: [0.0, 0.0, 1.0],
                    },
                    radius: 10.0,
                },
                // A quarter of a circle of radius 10: 5π.
                length: 15.707_963_267_948_966,
                start: [40.0, 0.0, 0.0],
                end: [30.0, 10.0, 0.0],
                middle: [37.071_067_811_865_476, 7.071_067_811_865_476, 0.0],
            },
        );
        found.edges.insert(
            "rim".into(),
            EdgeDescription {
                curve: EdgeCurve::Circle {
                    axis: Axis {
                        origin: [0.0, 0.0, 0.0],
                        direction: [0.0, 0.0, 1.0],
                    },
                    radius: 10.0,
                },
                length: 62.831_853_071_795_86,
                start: [10.0, 0.0, 0.0],
                end: [10.0, 0.0, 0.0],
                middle: [-10.0, 0.0, 0.0],
            },
        );
        for (name, point) in [
            ("o", [0.0, 0.0, 0.0]),
            ("a", [20.0, 0.0, 10.0]),
            ("b", [0.0, 20.0, 10.0]),
            ("o10", [0.0, 0.0, 10.0]),
            ("a10", [20.0, 0.0, 10.0]),
            ("b10", [0.0, 20.0, 10.0]),
            ("x10", [10.0, 0.0, 0.0]),
            ("near", [20.0, 5e-8, 0.0]),
            ("off", [20.0, 3e-7, 0.0]),
            ("o'", [0.0, 0.0, 5e-8]),
        ] {
            found.vertices.insert(name.into(), point);
        }
        found
    }

    fn id(text: &str) -> FeatureId {
        FeatureId::new(text).unwrap()
    }

    fn name(text: &str) -> ElementName {
        ElementName::new(text).unwrap()
    }

    fn mm(value: f64) -> Length {
        Length::rounded(value).unwrap()
    }

    fn from_face(face: &str) -> PlaneReference {
        PlaneReference::Face(name(face))
    }

    fn offset(from: PlaneReference, distance: f64) -> PlaneMethod {
        PlaneMethod::Offset {
            from,
            distance: mm(distance),
        }
    }

    fn angle(from: PlaneReference, hinge: AxisReference, degrees: i64) -> PlaneMethod {
        PlaneMethod::Angle {
            from,
            hinge,
            angle: Angle::from_ndeg(degrees * 1_000_000_000),
        }
    }

    fn points(names: [&str; 3]) -> PlaneMethod {
        PlaneMethod::ThreePoints {
            points: names.map(name).to_vec(),
        }
    }

    fn square_to(edge: &str, billionths: i64) -> PlaneMethod {
        PlaneMethod::NormalToEdge {
            edge: name(edge),
            at: Proportion::from_billionths(billionths),
        }
    }

    fn placed(method: &PlaneMethod, reversed: bool) -> PlaneAt {
        place(&id("w0000001"), method, reversed, &mut block()).unwrap()
    }

    fn refusal(method: &PlaneMethod, found: &mut Found) -> Error {
        match place(&id("w0000002"), method, false, found) {
            Err(Stop::Not(Placed::Failed(error))) => error,
            other => panic!("{other:?}"),
        }
    }

    /// `got`'s components within 4ε · `scale` of `want`'s.
    fn near(got: [f64; 3], want: [f64; 3], scale: f64, what: &str) {
        for k in 0..3 {
            assert!(
                (got[k] - want[k]).abs() <= EPS4 * scale,
                "{what}: {got:?} isn't {want:?} to 4ε · {scale}"
            );
        }
    }

    /// The plane's n and d, and the frame of a sketch on it with its default x, against the
    /// row's values: unit vectors to 4ε, d and the origin to 4ε · `scale`.
    fn row(
        at: PlaneAt,
        normal: [f64; 3],
        offset: f64,
        frame: ([f64; 3], [f64; 3], [f64; 3]),
        scale: f64,
    ) {
        near(at.normal, normal, 1.0, "n");
        assert!(
            (at.offset - offset).abs() <= EPS4 * scale,
            "d: {} isn't {offset}",
            at.offset
        );
        let made = at.frame(at.default_x(), false).unwrap();
        near(made.origin, frame.0, scale, "origin");
        near(made.x, frame.1, 1.0, "x");
        near(made.y, frame.2, 1.0, "y");
    }

    const X: [f64; 3] = [1.0, 0.0, 0.0];
    const Y: [f64; 3] = [0.0, 1.0, 0.0];
    const Z: [f64; 3] = [0.0, 0.0, 1.0];

    fn minus(v: [f64; 3]) -> [f64; 3] {
        v.map(|c| -c)
    }

    #[test]
    fn offset_planes_of_faces_and_origin_planes_are_the_tables_exactly() {
        // P1: 5 from the top (z = 10): z = 15, its frame (0, 0, 15), +X, +Y.
        let p1 = placed(&offset(from_face("top"), 5.0), false);
        assert_eq!(
            p1,
            PlaneAt {
                normal: Z,
                offset: 15.0
            }
        );
        let frame = p1.frame(p1.default_x(), false).unwrap();
        assert_eq!((frame.origin, frame.x, frame.y), ([0.0, 0.0, 15.0], X, Y));
        // P1r: the same flipped, n −Z and d −15, the same plane; the frame keeps x, y is −Y.
        let p1r = placed(&offset(from_face("top"), 5.0), true);
        assert_eq!(
            p1r,
            PlaneAt {
                normal: minus(Z),
                offset: -15.0
            }
        );
        let frame = p1r.frame(p1r.default_x(), false).unwrap();
        assert_eq!(
            (frame.origin, frame.x, frame.y),
            ([0.0, 0.0, 15.0], X, minus(Y))
        );
        // P1n: −5 from the top: z = 5.
        assert_eq!(
            placed(&offset(from_face("top"), -5.0), false),
            PlaneAt {
                normal: Z,
                offset: 5.0
            }
        );
        // P10: 20 from yz: x = 20, its frame (20, 0, 0), +Y, +Z.
        let yz = PlaneReference::Origin(OriginPlane::Yz);
        let p10 = placed(&offset(yz.clone(), 20.0), false);
        assert_eq!(
            p10,
            PlaneAt {
                normal: X,
                offset: 20.0
            }
        );
        let frame = p10.frame(p10.default_x(), false).unwrap();
        assert_eq!((frame.origin, frame.x, frame.y), ([20.0, 0.0, 0.0], Y, Z));
        // P10r: the table read for the plane's own n, −X: the token -y, so x −Y and y +Z.
        let p10r = placed(&offset(yz, 20.0), true);
        assert_eq!(
            p10r,
            PlaneAt {
                normal: minus(X),
                offset: -20.0
            }
        );
        assert_eq!(p10r.default_x(), AxisToken::MinusY);
        let frame = p10r.frame(p10r.default_x(), false).unwrap();
        assert_eq!(
            (frame.origin, frame.x, frame.y),
            ([20.0, 0.0, 0.0], minus(Y), Z)
        );
        // testXYDatumPlane: 0 from xy is +Z through the origin.
        assert_eq!(
            placed(&offset(PlaneReference::Origin(OriginPlane::Xy), 0.0), false),
            PlaneAt {
                normal: Z,
                offset: 0.0
            }
        );
        // xz's normal is −Y (D6): 3 from it is y = −3.
        assert_eq!(
            placed(&offset(PlaneReference::Origin(OriginPlane::Xz), 3.0), false),
            PlaneAt {
                normal: minus(Y),
                offset: 3.0
            }
        );
    }

    #[test]
    fn an_angled_plane_turns_from_about_its_hinge_by_the_right_hand_and_holds_the_hinges_line() {
        let front = OriginOrName::Name(name("front"));
        // P13: 30° from the top about its front edge, +X: n (0, −1/2, √3/2), d 5√3, its
        // frame (0, −4.330127, 7.5), +X, (0, √3/2, 1/2). d = n · (0, 0, 10): 10 · √3/2.
        let p13 = placed(&angle(from_face("top"), front.clone(), 30), false);
        row(
            p13,
            [0.0, -0.5, HALF_ROOT3],
            FIVE_ROOT3,
            (
                [0.0, -4.330_127_018_922_193, 7.5],
                X,
                [0.0, HALF_ROOT3, 0.5],
            ),
            FIVE_ROOT3,
        );
        // Flipped: n and d negated, the same origin, y (0, −√3/2, −1/2).
        let flipped = placed(&angle(from_face("top"), front.clone(), 30), true);
        row(
            flipped,
            [0.0, 0.5, -HALF_ROOT3],
            -FIVE_ROOT3,
            (
                [0.0, -4.330_127_018_922_193, 7.5],
                X,
                [0.0, -HALF_ROOT3, -0.5],
            ),
            FIVE_ROOT3,
        );
        // A sketch's own flip on the flipped plane flips n and x back: n (0, −1/2, √3/2), x
        // −X, y (0, −√3/2, −1/2) (section 7.8).
        let back = flipped.frame(AxisToken::PlusX, true).unwrap();
        near(back.x, minus(X), 1.0, "x");
        near(back.y, [0.0, -HALF_ROOT3, -0.5], 1.0, "y");
        near(
            SketchPlane::Face(back).normal(),
            [0.0, -0.5, HALF_ROOT3],
            1.0,
            "n",
        );
        // The back edge, 20 further along −n's y: d = −10 + 5√3 = −1.339746, from terms
        // 10 and 5√3; its origin (0, 0.669873, −1.160254).
        row(
            placed(
                &angle(from_face("top"), OriginOrName::Name(name("back")), 30),
                false,
            ),
            [0.0, -0.5, HALF_ROOT3],
            -1.339_745_962_155_614,
            (
                [0.0, 0.669_872_981_077_807, -1.160_254_037_844_386_4],
                X,
                [0.0, HALF_ROOT3, 0.5],
            ),
            10.0 + FIVE_ROOT3,
        );
        // The front edge run the other way, h = −X, turns it the other way: n (0, 1/2,
        // √3/2), d 5√3, from (20, 0, 10): terms 0 and 5√3.
        row(
            placed(
                &angle(from_face("top"), OriginOrName::Name(name("front back")), 30),
                false,
            ),
            [0.0, 0.5, HALF_ROOT3],
            FIVE_ROOT3,
            (
                [0.0, 4.330_127_018_922_193, 7.5],
                X,
                [0.0, HALF_ROOT3, -0.5],
            ),
            FIVE_ROOT3,
        );
        // About the origin axis x, parallel to the top 10 below: the plane holds the x axis.
        row(
            placed(
                &angle(from_face("top"), OriginOrName::Origin(OriginAxis::X), 30),
                false,
            ),
            [0.0, -0.5, HALF_ROOT3],
            0.0,
            ([0.0, 0.0, 0.0], X, [0.0, HALF_ROOT3, 0.5]),
            1.0,
        );
        // 0° gives the plane parallel to `from` through the hinge: the top itself.
        assert_eq!(
            placed(&angle(from_face("top"), front, 0), false),
            PlaneAt {
                normal: Z,
                offset: 10.0
            }
        );
    }

    #[test]
    fn three_points_make_their_right_handed_plane_and_its_frame_is_f1s() {
        // P3: (0, 0, 0), (20, 0, 10), (0, 20, 10): n (−1, −1, 2)/√6, d 0; x (5, −1, 2)/√30,
        // y (0, 2, 1)/√5.
        let r6 = 6.0_f64.sqrt();
        let r30 = 30.0_f64.sqrt();
        let r5 = 5.0_f64.sqrt();
        row(
            placed(&points(["o", "a", "b"]), false),
            [-1.0 / r6, -1.0 / r6, 2.0 / r6],
            0.0,
            (
                [0.0; 3],
                [5.0 / r30, -1.0 / r30, 2.0 / r30],
                [0.0, 2.0 / r5, 1.0 / r5],
            ),
            1.0,
        );
        // P3o: the first two swapped, the normal the other way, y too.
        row(
            placed(&points(["a", "o", "b"]), false),
            [1.0 / r6, 1.0 / r6, -2.0 / r6],
            0.0,
            (
                [0.0; 3],
                [5.0 / r30, -1.0 / r30, 2.0 / r30],
                [0.0, -2.0 / r5, -1.0 / r5],
            ),
            // d = n · (20, 0, 10): 20/√6 − 20/√6.
            40.0 / r6,
        );
        // P3z: the top's corners, exactly +Z through z = 10.
        let p3z = placed(&points(["o10", "a10", "b10"]), false);
        assert_eq!(
            p3z,
            PlaneAt {
                normal: Z,
                offset: 10.0
            }
        );
        let frame = p3z.frame(p3z.default_x(), false).unwrap();
        assert_eq!((frame.origin, frame.x, frame.y), ([0.0, 0.0, 10.0], X, Y));
    }

    #[test]
    fn a_plane_square_to_an_edge_is_at_its_proportion_of_the_length_along_the_edge() {
        // P5: the top's front edge at 0.25: (5, 0, 10), n +X, d 5; frame (5, 0, 0), +Y, +Z.
        let p5 = placed(&square_to("front", 250_000_000), false);
        assert_eq!(
            p5,
            PlaneAt {
                normal: X,
                offset: 5.0
            }
        );
        let frame = p5.frame(p5.default_x(), false).unwrap();
        assert_eq!((frame.origin, frame.x, frame.y), ([5.0, 0.0, 0.0], Y, Z));
        // A line that doesn't start at the origin's plane: its start counts, d 15.
        assert_eq!(
            placed(&square_to("pad front", 250_000_000), false),
            PlaneAt {
                normal: X,
                offset: 15.0
            }
        );
        // A quarter arc centred (30, 0, 0) about +Z from (40, 0, 0): at 0.25 it's turned
        // 22.5°, p (30 + 10 cos, 10 sin, 0); n (−sin, cos, 0); d −30 sin 22.5° from terms
        // (30 + 10 cos) sin and 10 sin cos; the origin (30 sin², −30 sin cos, 0), x −X
        // projected, (−cos, −sin, 0), and y +Z.
        let arc = placed(&square_to("quarter", 250_000_000), false);
        row(
            arc,
            [-SIN, COS, 0.0],
            -30.0 * SIN,
            (
                [4.393_398_282_201_788, -10.606_601_717_798_213, 0.0],
                [-COS, -SIN, 0.0],
                Z,
            ),
            (30.0 + 10.0 * COS) * SIN + 10.0 * SIN * COS,
        );
        assert_eq!(arc.default_x(), AxisToken::MinusX);
        // A whole circle of radius 10 about +Z from (10, 0, 0), at 0.25: a quarter turn, the
        // plane through (0, 10, 0) with n (−1, 0, 0).
        let rim = placed(&square_to("rim", 250_000_000), false);
        near(rim.normal, minus(X), 1.0, "n");
        assert!(rim.offset.abs() <= EPS4 * 10.0, "{}", rim.offset);
        // Its start and its end: the line's ends.
        assert_eq!(
            placed(&square_to("front", 0), false),
            PlaneAt {
                normal: X,
                offset: 0.0
            }
        );
        assert_eq!(
            placed(&square_to("front", 1_000_000_000), false),
            PlaneAt {
                normal: X,
                offset: 20.0
            }
        );
    }

    #[test]
    fn a_plane_on_a_plane_follows_its_normal_as_flipped_and_flipping_it_moves_nothing_of_its_own() {
        let mut found = block();
        let xy = PlaneReference::Origin(OriginPlane::Xy);
        let first = place(
            &id("w0000001"),
            &offset(xy.clone(), 20.0),
            false,
            &mut found,
        )
        .unwrap();
        found.planes.insert("w0000001".into(), first);
        let on = offset(PlaneReference::Feature(id("w0000001")), 10.0);
        assert_eq!(
            place(&id("w0000002"), &on, false, &mut found).unwrap(),
            PlaneAt {
                normal: Z,
                offset: 30.0
            }
        );
        // The first flipped stays at z = 20; the second, 10 along it as flipped, is z = 10.
        let flipped = place(&id("w0000001"), &offset(xy, 20.0), true, &mut found).unwrap();
        assert_eq!(
            flipped,
            PlaneAt {
                normal: minus(Z),
                offset: -20.0
            }
        );
        found.planes.insert("w0000001".into(), flipped);
        assert_eq!(
            place(&id("w0000002"), &on, false, &mut found).unwrap(),
            PlaneAt {
                normal: minus(Z),
                offset: -10.0
            }
        );
        // One not placed yet: it waits on it.
        let later = offset(PlaneReference::Feature(id("w0000009")), 1.0);
        assert_eq!(
            place(&id("w0000002"), &later, false, &mut found),
            Err(Stop::Waits(id("w0000009")))
        );
    }

    #[test]
    fn each_rebuild_refusal_names_the_plane_and_its_field_in_the_notes_words() {
        let mut found = block();
        // A hinge that crosses its plane: the top's vertical edge, at 90°.
        let error = refusal(
            &angle(from_face("top"), OriginOrName::Name(name("rise")), 30),
            &mut found,
        );
        assert_eq!(error.code(), ErrorCode::InvalidInput);
        assert_eq!(error.feature(), Some("w0000002"));
        assert_eq!(error.parameter(), Some("method.hinge"));
        assert_eq!(error.elements(), ["rise"]);
        assert_eq!(
            error.message(),
            "plane w0000002's hinge crosses its plane at 90°: a hinge must lie in the plane it's measured from or run parallel to it"
        );
        assert_eq!(
            error.suggestion(),
            Some(
                "name an edge of the face, or one parallel to it; for a plane square to the edge, use normal_to_edge"
            )
        );
        // An origin axis crossing a face: z from the top.
        let error = refusal(
            &angle(from_face("top"), OriginOrName::Origin(OriginAxis::Z), 30),
            &mut found,
        );
        assert_eq!(error.parameter(), Some("method.hinge"));
        assert!(error.elements().is_empty());
        // A hinge that isn't straight; an edge that's neither straight nor circular.
        let error = refusal(
            &angle(from_face("top"), OriginOrName::Name(name("quarter")), 30),
            &mut found,
        );
        assert_eq!(error.parameter(), Some("method.hinge"));
        assert_eq!(
            error.message(),
            "method.hinge, \"quarter\", is a circle: a hinge is a straight edge"
        );
        assert_eq!(
            error.suggestion(),
            Some("name a straight edge, or give x, y, or z")
        );
        assert_eq!(error.elements(), ["quarter"]);
        found.edges.insert(
            "spline".into(),
            EdgeDescription {
                curve: EdgeCurve::Bspline {
                    degree: 3,
                    poles: 4,
                },
                ..line([0.0; 3], [1.0, 0.0, 0.0])
            },
        );
        let error = refusal(&square_to("spline", 500_000_000), &mut found);
        assert_eq!(error.parameter(), Some("method.edge"));
        assert_eq!(
            error.message(),
            "method.edge, \"spline\", is a bspline: a plane is made square only to a straight or circular edge"
        );
        assert_eq!(error.suggestion(), Some("name a straight or circular edge"));
        // Two points within 1e-7 mm.
        let error = refusal(&points(["o", "o'", "a"]), &mut found);
        assert_eq!(error.parameter(), Some("method.points"));
        assert_eq!(error.elements(), ["o", "o'"]);
        assert_eq!(
            error.message(),
            "plane w0000002's points method.points.0 and method.points.1 are 5e-8 mm apart, within 1e-7 mm: three points make one plane only where no two are at one place"
        );
        // Three on one line, by distance: (0, 0, 0), (10, 0, 0), (20, 5e-8, 0) is 2.5e-8
        // high at most (twice its area, 10 · 5e-8, over its longest side, 20).
        let error = refusal(&points(["o", "x10", "near"]), &mut found);
        assert_eq!(error.parameter(), Some("method.points"));
        assert_eq!(error.elements(), ["o", "x10", "near"]);
        assert!(
            error.message().starts_with(
                "plane w0000002's three points lie on one line: the triangle they make is 2.5"
            ) && error.message().ends_with(
                "e-8 mm high at most, within 1e-7 mm, so no one plane passes through them"
            ),
            "{}",
            error.message()
        );
        assert_eq!(
            error.suggestion(),
            Some("name a point off the line through the other two")
        );
        // (20, 3e-7, 0) is 1.5e-7 high: taken, its normal +Z.
        let taken = place(
            &id("w0000002"),
            &points(["o", "x10", "off"]),
            false,
            &mut found,
        )
        .unwrap();
        near(taken.normal, Z, 1.0, "n");
        // A plane past √3 · 1e6 mm: 1e6 from a plane 1e6 out.
        found.planes.insert(
            "w0000001".into(),
            PlaneAt {
                normal: Z,
                offset: 1e6,
            },
        );
        let error = refusal(
            &offset(PlaneReference::Feature(id("w0000001")), 1e6),
            &mut found,
        );
        assert_eq!(error.parameter(), Some("method"));
        assert_eq!(
            error.message(),
            "plane w0000002 is 2000000 mm from the model's origin: past √3 · 1e6 mm (a kilometre on each axis), as far as a sketch's plane may be"
        );
        // 1.7e6 is within.
        assert!(
            place(
                &id("w0000002"),
                &offset(PlaneReference::Feature(id("w0000001")), 7e5),
                false,
                &mut found
            )
            .is_ok()
        );
    }

    #[test]
    fn a_reference_that_cant_be_found_stops_the_plane_as_the_lookup_says() {
        let mut found = block();
        assert!(matches!(
            place(
                &id("w0000002"),
                &offset(from_face("gone"), 1.0),
                false,
                &mut found
            ),
            Err(Stop::Not(Placed::Failed(_)))
        ));
        // The first that stops it decides, in the fields' order: `from` before the hinge.
        assert_eq!(
            place(
                &id("w0000002"),
                &angle(
                    PlaneReference::Feature(id("w0000007")),
                    OriginOrName::Name(name("gone")),
                    10
                ),
                false,
                &mut found
            ),
            Err(Stop::Waits(id("w0000007")))
        );
    }

    #[test]
    fn a_hinge_crossing_by_exactly_the_sine_allowed_turns() {
        // A hinge from (0, 2, 0) to (8, 2, 8.000000000000039e-7) made a unit is
        // (1 − 5e-15, 0, 1e-7) to the bit (its length's square rounds to 64 + 6.4e-13, its
        // root to 8 + 4e-14, and the rise over it to 1e-7 exactly, worked in f64 outside
        // the code): it crosses xy by exactly the sine a hinge may, which is in. Squared to
        // xy it's +X, so the plane is xy turned 30° about +X, n = cos 30° Z + sin 30°
        // (X × Z) = (0, −1/2, √3/2), d = n · (0, 2, 0) = −1.
        let rise = 8.000_000_000_000_039e-7;
        let mut found = block();
        found
            .edges
            .insert("tilt".into(), line([0.0, 2.0, 0.0], [8.0, 2.0, rise]));
        assert_eq!(
            vec3::normalize([8.0, 0.0, rise])[2],
            HINGE_CROSSING,
            "the test's premise"
        );
        let at = place(
            &id("w0000002"),
            &angle(
                PlaneReference::Origin(OriginPlane::Xy),
                OriginOrName::Name(name("tilt")),
                30,
            ),
            false,
            &mut found,
        )
        .unwrap();
        near(at.normal, [0.0, -0.5, HALF_ROOT3], 1.0, "n");
        assert!((at.offset + 1.0).abs() <= EPS4 * 2.0, "{at:?}");
    }

    /// The plane square to the circle of radius `r` about +Z through the origin, from
    /// (r, 0, 0) to `end`, `length` long, half way along it.
    fn half_way(r: f64, end: [f64; 3], length: f64) -> PlaneAt {
        let mut found = block();
        found.edges.insert(
            "arc".into(),
            EdgeDescription {
                curve: EdgeCurve::Circle {
                    axis: Axis {
                        origin: [0.0; 3],
                        direction: [0.0, 0.0, 1.0],
                    },
                    radius: r,
                },
                length,
                start: [r, 0.0, 0.0],
                end,
                middle: [r, 0.0, 0.0],
            },
        );
        place(
            &id("w0000002"),
            &square_to("arc", 500_000_000),
            false,
            &mut found,
        )
        .unwrap()
    }

    #[test]
    fn an_arc_is_a_whole_turn_only_if_its_ends_meet_and_it_runs_more_than_half_a_turn() {
        use std::f64::consts::PI;
        // Half way along an arc of radius r about +Z from (r, 0, 0), turned θ, the point is
        // r (cos θ, sin θ, 0), its tangent (−sin θ, cos θ, 0) the plane's normal, d 0.
        //
        // Three quarters of a turn of radius 10, 15π long, to (0, −10, 0): its ends 10√2
        // apart, so not whole; half way, θ = 3π/4, n = (−√2/2, −√2/2, 0). (Taken as whole,
        // θ = π and n = −Y.)
        let quarter_root2 = std::f64::consts::FRAC_1_SQRT_2;
        let at = half_way(10.0, [0.0, -10.0, 0.0], 15.0 * PI);
        near(
            at.normal,
            [-quarter_root2, -quarter_root2, 0.0],
            1.0,
            "¾ turn",
        );
        // Half a turn of radius 2^-27 (7.45e-9), π · r long, to (−r, 0, 0): its ends 2r,
        // 1.49e-8, apart, within the tolerance, but it runs no more than half a turn, so not
        // whole; half way, θ = π/2, n = −X. (Taken as whole, θ = π and n = −Y.)
        let r = 1.0 / f64::from(1u32 << 27);
        let at = half_way(r, [-r, 0.0, 0.0], PI * r);
        near(at.normal, [-1.0, 0.0, 0.0], 1.0, "½ turn of a speck");
        // Three quarters of a turn of radius 1e-8, 1.5π · 1e-8 long, to (0, −1e-8, 0): its
        // ends 1.41e-8 apart, within the tolerance, and it runs more than half a turn (but
        // less than π + r), so whole; half way, θ = π, n = −Y. (Taken as 1.5π, n is
        // (−√2/2, −√2/2, 0).)
        let at = half_way(1e-8, [0.0, -1e-8, 0.0], 1.5 * PI * 1e-8);
        near(at.normal, [0.0, -1.0, 0.0], 1.0, "¾ turn of a speck");
        // A sliver 1e-8 long of a circle of radius 1e9, to (1e9, 1e-8, 0): its ends within
        // the tolerance, but it runs a turn of 1e-17 (more than π / r, less than π · r), so
        // not whole; half way, θ = 5e-18, n = +Y to the bit. (Taken as whole, n = −Y.)
        let at = half_way(1e9, [1e9, 1e-8, 0.0], 1e-8);
        near(at.normal, [0.0, 1.0, 0.0], 1.0, "a sliver of a wide circle");
    }

    #[test]
    fn a_plane_square_to_a_circle_on_an_oblique_axis_is_through_its_start_turned() {
        // A whole circle of radius 5 centred (1, 2, 3) about a = (0, 3/5, 4/5), from
        // (6, 2, 3) back to it: v = (5, 0, 0). A quarter along, turned π/2, the point is
        // c + a × v = (1, 2, 3) + (0, 4, −3) = (1, 6, 0); its tangent a × (0, 4, −3) =
        // (−5, 0, 0) made a unit, −X; d = n · (1, 6, 0) = −1.
        let mut found = block();
        found.edges.insert(
            "ring".into(),
            EdgeDescription {
                curve: EdgeCurve::Circle {
                    axis: Axis {
                        origin: [1.0, 2.0, 3.0],
                        direction: [0.0, 0.6, 0.8],
                    },
                    radius: 5.0,
                },
                length: 10.0 * std::f64::consts::PI,
                start: [6.0, 2.0, 3.0],
                end: [6.0, 2.0, 3.0],
                middle: [-4.0, 2.0, 3.0],
            },
        );
        let at = place(
            &id("w0000002"),
            &square_to("ring", 250_000_000),
            false,
            &mut found,
        )
        .unwrap();
        for k in 0..3 {
            assert!(
                (at.normal[k] - [-1.0, 0.0, 0.0][k]).abs() <= 1e-12,
                "{at:?}"
            );
        }
        assert!((at.offset + 1.0).abs() <= 1e-12, "{at:?}");
    }

    #[test]
    fn a_plane_square_to_a_circle_an_eighth_along_is_turned_by_its_sine_not_divided_by_it() {
        // A whole circle of radius 3 centred c = (1, 2, 3) about a = (1, 2, 2)/3, from
        // c + v, v = (2, 1, −2) (a · v = 0). An eighth along, turned π/4, where the sine is
        // √2/2, not 1, so a product with it isn't a division by it (which the quarter turn
        // above can't tell apart): a × v = (−2, 2, −1), the tangent
        // (√2/2)(a × v − v) = (√2/2)(−4, 1, 1), so n = (−4, 1, 1)/(3√2); the point
        // c + (√2/2)(v + a × v) = (1, 2 + 3√2/2, 3 − 3√2/2), so d = n · p = 1/(3√2) = √2/6.
        let mut found = block();
        found.edges.insert(
            "ring".into(),
            EdgeDescription {
                curve: EdgeCurve::Circle {
                    axis: Axis {
                        origin: [1.0, 2.0, 3.0],
                        direction: [1.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0],
                    },
                    radius: 3.0,
                },
                length: 6.0 * std::f64::consts::PI,
                start: [3.0, 3.0, 1.0],
                end: [3.0, 3.0, 1.0],
                middle: [-1.0, 1.0, 5.0],
            },
        );
        let at = place(
            &id("w0000002"),
            &square_to("ring", 125_000_000),
            false,
            &mut found,
        )
        .unwrap();
        let root18 = 18f64.sqrt();
        let normal = [-4.0 / root18, 1.0 / root18, 1.0 / root18];
        for (got, want) in at.normal.iter().zip(normal) {
            assert!((got - want).abs() <= 1e-12, "{at:?}");
        }
        assert!((at.offset - 2f64.sqrt() / 6.0).abs() <= 1e-12, "{at:?}");
    }

    #[test]
    fn a_plane_not_finite_in_its_offset_or_its_normal_alone_is_a_bug() {
        // Either alone not finite is Silico's fault, never a plane too far to sketch on (an
        // infinite offset) nor one placed (a NaN normal).
        for at in [
            PlaneAt {
                normal: [0.0, 0.0, 1.0],
                offset: f64::INFINITY,
            },
            PlaneAt {
                normal: [f64::NAN, 0.0, 1.0],
                offset: 1.0,
            },
        ] {
            match within_reach(&id("w0000002"), at) {
                Err(Stop::Not(Placed::Failed(error))) => {
                    assert_eq!(error.code(), ErrorCode::Internal, "{at:?}");
                }
                other => panic!("{at:?}: {other:?}"),
            }
        }
    }

    #[test]
    fn a_plane_exactly_at_the_reach_is_within_it_and_framed() {
        // The reach is a bound a plane may be at, as a face sketch's frame takes it.
        let at = PlaneAt {
            normal: [0.0, 0.0, 1.0],
            offset: silico_protocol::MAX_FRAME_ORIGIN,
        };
        assert_eq!(within_reach(&id("w0000002"), at), Ok(at));
        let frame = at.frame(AxisToken::PlusX, false).unwrap();
        assert_eq!(frame.origin, [0.0, 0.0, silico_protocol::MAX_FRAME_ORIGIN]);
    }

    #[test]
    fn no_zero_of_a_placed_plane_or_its_origin_is_minus_0() {
        // `yz` offset 0, reversed: −X, every other zero +0, and its offset +0, not −0.
        let at = placed(&offset(PlaneReference::Origin(OriginPlane::Yz), 0.0), true);
        assert_eq!(
            at.normal.map(f64::to_bits),
            [-1.0, 0.0, 0.0].map(f64::to_bits)
        );
        assert_eq!(at.offset.to_bits(), 0.0_f64.to_bits());
        // −Z at −5: its origin n · d is (0, 0, 5), its zeros +0 (0 · −5 is −0).
        let at = PlaneAt {
            normal: [0.0, 0.0, -1.0],
            offset: -5.0,
        };
        assert_eq!(
            at.origin().map(f64::to_bits),
            [0.0, 0.0, 5.0].map(f64::to_bits)
        );
    }
}
