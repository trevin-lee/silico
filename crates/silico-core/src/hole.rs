//! The hole feature (M6.12, docs/ports/hole.md, section 7): which of its sketch's points it
//! drills, the half-section the core draws from the document's numbers (7.3), as FreeCAD
//! draws it (`FeatureHole.cpp`:1797–1953), and every refusal of its values, in the
//! design's words (7.5). The gate draws a blind hole's section and refuses what the kernel
//! would, so every refusal of its values is the gate's; a through-all hole's length is the
//! rebuild's, which draws it once its base is measured. All of it is the document's
//! integers and `libm`'s `tan`, so it's the same on every platform.

use silico_protocol::{Curve, FaceRegions, LENGTH_TOLERANCE, MAX_LENGTH, Region, SketchPlane};

use crate::document::{
    Angle, DepthTo, DrillPoint, ElementId, FeatureId, HoleExtent, HoleHead, Length, Sketch,
};
use crate::naming::Role;
use crate::sketch_feature::{Slender, slender_line};
use crate::{Error, ErrorCode};

/// The most holes a hole feature cuts: the kernel's cap on a copies request, the tool and
/// its copies (`silico_protocol::MAX_INSTANCES`), and a pattern's (section 7.2).
pub const MOST_HOLES: usize = silico_protocol::MAX_INSTANCES;

/// A length's most nanometres: a kilometre, the most a hole's values may be.
const MOST_NM: i64 = 1_000_000_000_000;

/// Half a turn, in nanodegrees: an angle of a cone is below it.
const HALF_TURN_NDEG: i64 = 180 * 1_000_000_000;

/// The points of `sketch` a hole drills (decision 2, SolidWorks' rule): each point whose own
/// `construction` is false, and nothing else read, in ID order (M3.2's D5), so nothing
/// depends on the order they were drawn.
pub fn hole_points(sketch: &Sketch) -> Vec<&ElementId> {
    let mut points: Vec<&ElementId> = sketch
        .points
        .iter()
        .filter(|p| !p.construction)
        .map(|p| &p.id)
        .collect();
    points.sort_unstable();
    points.dedup();
    points
}

/// A refusal of a hole's values: the parameter at fault, what's wrong, why where it isn't
/// plain, and what to do. Made an `invalid_input` error naming its feature by [`into_error`](Self::into_error).
#[derive(Debug, Clone, PartialEq)]
pub struct Refusal {
    pub parameter: &'static str,
    pub message: String,
    pub cause: Option<String>,
    pub suggestion: String,
}

impl Refusal {
    fn new(parameter: &'static str, message: String, suggestion: &str) -> Self {
        Refusal {
            parameter,
            message,
            cause: None,
            suggestion: suggestion.to_owned(),
        }
    }

    /// The `invalid_input` error naming `feature` (its ID, or its place where the gate
    /// can't name it by ID).
    pub fn into_error(self, feature: &str) -> Error {
        let error = Error::new(ErrorCode::InvalidInput, self.message)
            .with_feature(feature)
            .with_parameter(self.parameter)
            .with_suggestion(self.suggestion);
        match self.cause {
            Some(cause) => error.with_cause(cause),
            None => error,
        }
    }
}

/// `value` in millimetres to the nanometre, as a message says a length worked out.
fn mm(value: f64) -> String {
    silico_protocol::format_number(libm::round(value * 1e6) / 1e6 + 0.0)
}

/// Each refusal of a hole's values alone, in its fields' order (section 7.5, the gate's
/// table): its diameter above 0 and at most a kilometre; its head's diameter above the
/// hole's and at most a kilometre, a counterbore's depth above 0 and at most a kilometre, a
/// countersink's angle above 0° and below 180°; a blind depth above 0 and at most a
/// kilometre, and a drill point's angle above 0° and below 180°. Exactly, in the file's
/// integers.
pub fn values_refused(
    id: &str,
    diameter: Length,
    head: HoleHead,
    extent: HoleExtent,
) -> Vec<Refusal> {
    values_refused_where(id, diameter, true, head, extent)
}

/// [`values_refused`], but a head's width held to the hole's `diameter` only where
/// `diameter_has_value`: a document's diameter whose expression gave no value holds a 0
/// that is no value at all (docs/design/m7.0-parameters.md, section 5.1). Every value's own
/// check runs, the head's kilometre among them.
pub(crate) fn values_refused_where(
    id: &str,
    diameter: Length,
    diameter_has_value: bool,
    head: HoleHead,
    extent: HoleExtent,
) -> Vec<Refusal> {
    let known = diameter_has_value.then_some(diameter);
    let mut refused = Vec::new();
    let length = |parameter: &'static str, value: Length, what: &str| {
        (!(1..=MOST_NM).contains(&value.nm())).then(|| {
            Refusal::new(
                parameter,
                format!(
                    "hole {parameter} must be a length above 0 mm and at most {} mm (a kilometre), got {value}",
                    silico_protocol::format_number(MAX_LENGTH)
                ),
                &format!("give the hole a valid {parameter}: {what}"),
            )
        })
    };
    let cone = |parameter: &'static str, value: Angle, what: &str| {
        (!(1..HALF_TURN_NDEG).contains(&value.ndeg())).then(|| {
            Refusal::new(
                parameter,
                format!("hole {parameter} must be an angle above 0° and below 180°, got {value}°"),
                &format!("give the {what} an angle between 0° and 180°"),
            )
        })
    };
    refused.extend(length("diameter", diameter, "its diameter across"));
    match head {
        HoleHead::None => {}
        HoleHead::Counterbore {
            diameter: across,
            depth,
        } => {
            refused.extend(wider(id, "counterbore", across, known));
            refused.extend(length(
                "head.depth",
                depth,
                "the counterbore's depth, above 0",
            ));
        }
        HoleHead::Countersink {
            diameter: across,
            angle,
        } => {
            refused.extend(wider(id, "countersink", across, known));
            refused.extend(cone(
                "head.angle",
                angle,
                "countersink, its included angle (90° for ISO 10642's screws),",
            ));
        }
    }
    if let HoleExtent::Blind {
        depth, drill_point, ..
    } = extent
    {
        refused.extend(length(
            "extent.depth",
            depth,
            "its depth from the sketch's plane",
        ));
        if let DrillPoint::Angle { angle, .. } = drill_point {
            refused.extend(cone(
                "extent.drill_point.angle",
                angle,
                "drill point, its included angle (118° for a twist drill),",
            ));
        }
    }
    refused
}

/// A head's `across` refused unless it's above the hole's `diameter` and at most a
/// kilometre: one equal draws a curve of no length, which OCCT refuses (FreeCAD's "Hole cut
/// diameter too small", FH:1830, for one below). Held to the kilometre alone where the
/// diameter has no value (`None`).
fn wider(id: &str, what: &str, across: Length, diameter: Option<Length>) -> Option<Refusal> {
    if across.nm() > MOST_NM {
        return Some(Refusal::new(
            "head.diameter",
            format!(
                "hole head.diameter must be at most {} mm (a kilometre), got {across}",
                silico_protocol::format_number(MAX_LENGTH)
            ),
            &format!("give the {what} a smaller diameter"),
        ));
    }
    let diameter = diameter?;
    (across.nm() <= diameter.nm()).then(|| {
        Refusal::new(
            "head.diameter",
            format!(
                "hole {id}'s {what} is {across} mm across, {} the hole's {diameter} mm: a {what} is wider than its hole",
                if across == diameter {
                    "as wide as"
                } else {
                    "narrower than"
                }
            ),
            &format!("give the {what} a diameter above the hole's, or the hole a smaller one"),
        )
    })
}

/// How deep a hole's section goes: a blind depth, to its shoulder or tip, or its floor;
/// or, through all, the length the rebuild worked out from its base.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum End {
    Blind {
        depth: Length,
        drill_point: DrillPoint,
    },
    Through {
        length: f64,
    },
}

/// A hole's half-section (section 7.3), in (r, s): r out from the axis, s along the hole's
/// direction from the sketch's plane. Its points in order round the profile, each with its
/// role, curve `i` running from point `i` to point `i + 1` (the last back to the first),
/// each with its: the order the faces request sends them, so its history's edges and
/// vertices are these, in order.
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub points: Vec<(Role, [f64; 2])>,
    pub curves: Vec<Role>,
}

impl Section {
    /// The section's one region, its curves as lines in its order: counter-clockwise about
    /// a frame whose x is r and whose y is s, as the faces request takes an outer loop.
    pub fn region(&self) -> Region {
        let n = self.points.len();
        let outer = (0..n)
            .filter_map(|i| {
                let (_, start) = self.points.get(i)?;
                let (_, end) = self.points.get((i + 1) % n)?;
                Some(Curve::Line {
                    start: *start,
                    end: *end,
                })
            })
            .collect();
        Region {
            outer,
            holes: Vec::new(),
        }
    }

    /// The section on `plane`, as the faces request sends it.
    pub fn faces(&self, plane: SketchPlane) -> FaceRegions {
        FaceRegions {
            plane,
            regions: vec![self.region()],
        }
    }

    /// The roles of its points, in order: what each vertex the faces make is.
    pub fn point_roles(&self) -> Vec<Role> {
        self.points.iter().map(|(role, _)| *role).collect()
    }
}

/// A drill point's height, h = R/tan(A/2) (FH:1946's R·tan((180° − A)/2)): how far its
/// apex is past its shoulder, for a hole of radius `radius`.
fn drill_height(radius: f64, angle: Angle) -> f64 {
    radius / libm::tan(silico_protocol::radians(angle.degrees()) / 2.0)
}

/// How deep a countersink's cone meets the wall: (Dc/2 − R)/tan(A/2) (FH:1861–1868).
fn sink_depth(across: Length, radius: f64, angle: Angle) -> f64 {
    (across.mm() / 2.0 - radius) / libm::tan(silico_protocol::radians(angle.degrees()) / 2.0)
}

/// How deep the head cut goes: a counterbore's depth, a countersink's cone's, none's 0.
fn head_bottom(head: HoleHead, radius: f64) -> f64 {
    match head {
        HoleHead::None => 0.0,
        HoleHead::Counterbore { depth, .. } => depth.mm(),
        HoleHead::Countersink {
            diameter, angle, ..
        } => sink_depth(diameter, radius, angle),
    }
}

/// The roles of the curves and the points of a hole's section with `head` and `extent`, in
/// the order its faces request sends them: what names its elements (section 7.6). They
/// depend on the head's and the end's forms alone, not on any length, so a through-all
/// hole's are known before its base is measured.
pub fn roles(head: HoleHead, extent: HoleExtent) -> (Vec<Role>, Vec<Role>) {
    let end = match extent {
        HoleExtent::Blind {
            depth, drill_point, ..
        } => End::Blind { depth, drill_point },
        HoleExtent::ThroughAll { .. } => End::Through { length: 1.0 },
    };
    let drawn = section(Length::from_nm(2), head, end);
    let points = drawn.point_roles();
    (drawn.curves, points)
}

/// The section of a hole `diameter` across, with `head`, to `end`, as section 7.3's tables
/// draw it; whether it can be built is [`blind_refused`]'s and [`through_refused`]'s.
pub fn section(diameter: Length, head: HoleHead, end: End) -> Section {
    let r = diameter.mm() / 2.0;
    let mut points = vec![(Role::Center, [0.0, 0.0])];
    let mut curves = vec![Role::Top];
    match head {
        HoleHead::None => points.push((Role::Rim, [r, 0.0])),
        HoleHead::Counterbore {
            diameter: across,
            depth,
        } => {
            let rc = across.mm() / 2.0;
            points.extend([
                (Role::BoreRim, [rc, 0.0]),
                (Role::BoreCorner, [rc, depth.mm()]),
                (Role::BoreStep, [r, depth.mm()]),
            ]);
            curves.extend([Role::BoreWall, Role::BoreFloor]);
        }
        HoleHead::Countersink {
            diameter: across,
            angle,
        } => {
            points.extend([
                (Role::SinkRim, [across.mm() / 2.0, 0.0]),
                (Role::SinkStep, [r, sink_depth(across, r, angle)]),
            ]);
            curves.push(Role::Sink);
        }
    }
    curves.push(Role::Wall);
    let tip = match end {
        End::Blind {
            depth,
            drill_point: DrillPoint::Angle { angle, depth_to },
        } => {
            let h = drill_height(r, angle);
            // To the shoulder, the apex hangs h below the depth; to the tip, the apex is at
            // the depth and the shoulder h above it (`depth_to` renames nothing).
            Some(match depth_to {
                DepthTo::Shoulder => (depth.mm(), depth.mm() + h),
                DepthTo::Tip => (depth.mm() - h, depth.mm()),
            })
        }
        End::Blind {
            drill_point: DrillPoint::Flat,
            ..
        }
        | End::Through { .. } => None,
    };
    match (tip, end) {
        (Some((shoulder, apex)), _) => {
            points.extend([
                (Role::TipShoulder, [r, shoulder]),
                (Role::Apex, [0.0, apex]),
            ]);
            curves.push(Role::Tip);
        }
        (None, End::Blind { depth, .. }) => {
            points.extend([
                (Role::Shoulder, [r, depth.mm()]),
                (Role::Bottom, [0.0, depth.mm()]),
            ]);
            curves.push(Role::Floor);
        }
        (None, End::Through { length }) => {
            points.extend([(Role::Shoulder, [r, length]), (Role::Bottom, [0.0, length])]);
            curves.push(Role::Floor);
        }
    }
    curves.push(Role::Axis);
    Section { points, curves }
}

/// How `depth` stands against `limit` by more than OCCT's tolerance: the words a message
/// compares them by.
fn against(depth: f64, limit: f64) -> &'static str {
    if depth == limit {
        "as deep as"
    } else if depth > limit {
        "deeper than"
    } else {
        "within 1e-7 mm of"
    }
}

/// Where a shoulder `s` down is, in words.
fn down(s: f64) -> String {
    if s > 0.0 {
        format!("{} mm down", mm(s))
    } else if s < 0.0 {
        format!("{} mm above the sketch's plane", mm(-s))
    } else {
        "at the sketch's plane".to_owned()
    }
}

/// The refusal of a head cut that reaches `limit` mm down, the hole's depth (`what` says
/// it, as the message gives it), or comes within OCCT's tolerance of it, if it does: a
/// counterbore's depth (FH:1837), a countersink's cone (FH:1872, "Invalid countersink").
fn head_reaches(
    id: &str,
    diameter: Length,
    head: HoleHead,
    limit: f64,
    what: &str,
) -> Option<Refusal> {
    let r = diameter.mm() / 2.0;
    let bottom = head_bottom(head, r);
    if limit - bottom > LENGTH_TOLERANCE {
        return None;
    }
    match head {
        HoleHead::None => None,
        HoleHead::Counterbore { depth, .. } => Some(Refusal::new(
            "head.depth",
            format!(
                "hole {id}'s counterbore is {depth} mm deep, {} {what}: the counterbore must end above the hole's shoulder",
                against(bottom, limit)
            ),
            "make the counterbore shallower than the hole, or the hole deeper",
        )),
        HoleHead::Countersink {
            diameter: across,
            angle,
        } => {
            let place = if bottom > limit {
                "below"
            } else if bottom == limit {
                "at"
            } else {
                "within 1e-7 mm of"
            };
            Some(Refusal {
                parameter: "head.diameter",
                message: format!(
                    "hole {id}'s countersink, {across} mm across at {angle}°, meets the hole's wall {} mm down, {place} {what}",
                    mm(bottom)
                ),
                cause: Some(format!(
                    "a countersink's cone runs from its diameter down to the hole's at its angle, so its depth is ({across} − {diameter}) / 2 / tan {}° = {} mm",
                    Angle::from_ndeg(angle.ndeg() / 2),
                    mm(bottom)
                )),
                suggestion:
                    "give the countersink a smaller diameter or a wider angle, or deepen the hole"
                        .to_owned(),
            })
        }
    }
}

/// The refusal of a blind hole's values as they draw together (section 7.5, the gate's last
/// rows), if any: a head that reaches the hole's depth, or comes within OCCT's tolerance of
/// it (FH:1837, 1872, stricter by the tolerance); a drill point to the tip whose cone is so
/// tall that its shoulder is within the tolerance of the head's bottom, or of the sketch's
/// plane with no head, or above it (FH:1922, "Invalid drill point"); a drill point whose
/// tip lies past a kilometre, which the faces request can't take; and, last, anything else
/// about the section the faces request would refuse. Its values alone have passed
/// [`values_refused`].
pub fn blind_refused(
    id: &str,
    diameter: Length,
    head: HoleHead,
    depth: Length,
    drill_point: DrillPoint,
) -> Option<Refusal> {
    let r = diameter.mm() / 2.0;
    let written = depth.mm();
    let depth_words = format!("the hole's {depth} mm depth");
    if let Some(refusal) = head_reaches(
        id,
        diameter,
        head,
        written,
        &match head {
            HoleHead::Countersink { .. } => depth_words.clone(),
            _ => format!("the hole's {depth} mm"),
        },
    ) {
        return Some(refusal);
    }
    if let DrillPoint::Angle { angle, depth_to } = drill_point {
        let h = drill_height(r, angle);
        let bottom = head_bottom(head, r);
        match depth_to {
            DepthTo::Tip if written - h - bottom <= LENGTH_TOLERANCE => {
                let below = match head {
                    HoleHead::None => "the sketch's plane".to_owned(),
                    HoleHead::Counterbore { depth, .. } => {
                        format!("the counterbore's floor, {depth} mm down")
                    }
                    HoleHead::Countersink { .. } => {
                        format!("the countersink, {} mm down", mm(bottom))
                    }
                };
                return Some(Refusal {
                    parameter: "extent.depth",
                    message: format!(
                        "hole {id}'s drill point is {} mm tall ({angle}° on a {diameter} mm hole), so with its tip {depth} mm down its shoulder is {}: it must be below {below}, by more than 1e-7 mm",
                        mm(h),
                        down(written - h)
                    ),
                    cause: Some(format!(
                        "a drill point's height is the hole's radius over tan of half its angle: {} / tan {}° = {} mm",
                        mm(r),
                        Angle::from_ndeg(angle.ndeg() / 2),
                        mm(h)
                    )),
                    suggestion: "deepen the hole, give the drill point a wider angle, or measure the depth to the shoulder".to_owned(),
                });
            }
            DepthTo::Shoulder if written + h > MAX_LENGTH => {
                return Some(Refusal::new(
                    "extent.drill_point.angle",
                    format!(
                        "hole {id}'s drill point is {} mm tall ({angle}° on a {diameter} mm hole), so its tip is {} mm down, past the {} mm (a kilometre) a hole may reach",
                        mm(h),
                        mm(written + h),
                        silico_protocol::format_number(MAX_LENGTH)
                    ),
                    "give the drill point a wider angle, or make the hole shallower",
                ));
            }
            DepthTo::Tip | DepthTo::Shoulder => {}
        }
    }
    let drawn = section(diameter, head, End::Blind { depth, drill_point });
    let angle = match drill_point {
        DrillPoint::Angle { angle, .. } => Some(angle),
        DrillPoint::Flat => None,
    };
    drawn_refused(id, diameter, head, angle, &drawn)
}

/// The refusal of a drawn `section` the kernel would build wrong or refuse, if it would: a
/// cone so slender that OCCT would turn its line into a cylinder ([`slender`]), then
/// anything else the faces request refuses ([`unbuildable`]). `angle` is the drill point's,
/// if it has one.
fn drawn_refused(
    id: &str,
    diameter: Length,
    head: HoleHead,
    angle: Option<Angle>,
    section: &Section,
) -> Option<Refusal> {
    slender(id, diameter, head, angle, section).or_else(|| unbuildable(section))
}

/// The refusal of a cone of `section` (a countersink's or a drill point's) whose line is so
/// near the axis's direction that OCCT turns it into a cylinder, not a cone: its length
/// within OCCT's 1e-7 of its length along the axis (`GeomAdaptor_SurfaceOfRevolution`,
/// which a revolution's face takes its surface from), a needle whose wall the kernel builds
/// as a cylinder of its base's radius, a valid solid of the wrong volume (break-it's, a
/// ⌀0.002 hole at 0.01°), as FreeCAD 1.1.3's PartDesign Revolution of the section builds
/// it too (only a bare `Part` revolve of its face throws). The rule exactly, on the
/// section's numbers: the revolve's and groove's ([`slender_line`]), whose message is
/// theirs.
fn slender(
    id: &str,
    diameter: Length,
    head: HoleHead,
    angle: Option<Angle>,
    section: &Section,
) -> Option<Refusal> {
    let n = section.points.len();
    for (i, role) in section.curves.iter().enumerate() {
        if !matches!(role, Role::Tip | Role::Sink) {
            continue;
        }
        let (Some((_, from)), Some((_, to))) =
            (section.points.get(i), section.points.get((i + 1) % n))
        else {
            continue;
        };
        // The section's axis is its s axis, at r = 0. Every cone's side lies more than 1e-7
        // across it (a drill point's from the hole's radius, at least 5e-7, to its apex; a
        // countersink's from its rim to the hole's, at least a nanometre wider across), so
        // the rule is its length's alone.
        let Some(Slender { length, along, .. }) = slender_line(*from, *to, [0.0, 1.0]) else {
            continue;
        };
        let cause = Some(format!(
            "OCCT takes a line turned about an axis for a cylinder when its length is within 1e-7 mm of its length along the axis: this cone's side is {} mm, and {} mm along the hole",
            mm(length),
            mm(along)
        ));
        return Some(match (role, head) {
            (
                Role::Sink,
                HoleHead::Countersink {
                    diameter: across,
                    angle,
                },
            ) => Refusal {
                parameter: "head.angle",
                message: format!(
                    "hole {id}'s countersink, {across} mm across at {angle}°, is too slender for OCCT to build as a cone"
                ),
                cause,
                suggestion: "give the countersink a wider angle".to_owned(),
            },
            _ => Refusal {
                parameter: "extent.drill_point.angle",
                message: format!(
                    "hole {id}'s drill point, {}° on a {diameter} mm hole, is too slender for OCCT to build as a cone",
                    angle.map_or_else(String::new, |a| a.to_string())
                ),
                cause,
                suggestion: "give the drill point a wider angle, or the hole a larger diameter"
                    .to_owned(),
            },
        });
    }
    None
}

/// The refusal of a section the faces request would refuse, if it would: a check after the
/// specific ones, so nothing the kernel refuses reaches it unsaid.
fn unbuildable(section: &Section) -> Option<Refusal> {
    let invalid = section.faces(SketchPlane::Xy).check().err()?;
    Some(Refusal::new(
        "diameter",
        format!(
            "the hole's profile can't be built from its values: {}",
            invalid.message
        ),
        "change the hole's diameter, head, or depth",
    ))
}

/// A through-all hole's section, `length` the through-all length the rebuild worked out
/// from its base and its points ([`silico_protocol::through_all_length`]), or its refusal
/// (section 7.5, the rebuild's): a head as deep as that length, or within OCCT's tolerance
/// of it; a countersink too slender to build; or a section the faces request refuses, in
/// the hole's words, as a blind hole's is.
pub fn through(
    id: &str,
    diameter: Length,
    head: HoleHead,
    length: f64,
) -> Result<Section, Refusal> {
    let what = format!("the {} mm it goes through all of its base", mm(length));
    if let Some(mut refusal) = head_reaches(id, diameter, head, length, &what) {
        if let HoleHead::Counterbore { .. } = head {
            refusal.suggestion = "make the counterbore shallower than the base is deep, or give the hole a blind depth".to_owned();
        }
        return Err(refusal);
    }
    let drawn = section(diameter, head, End::Through { length });
    match drawn_refused(id, diameter, head, None, &drawn) {
        Some(refusal) => Err(refusal),
        None => Ok(drawn),
    }
}

/// A through-all hole's faces, as its rebuild draws them on `frame` once its base is built
/// (section 7.3): its length 2.02 times the diagonal of the box round the base, as its
/// measure gives it (`bounds`), and the box round its hole points (`points_box`, its lowest
/// corner then its highest), as the pocket's rule takes the base and the profile (`through_all_length`); or, named `id`, its refusal: that length past a
/// kilometre (`extent`), or a head that reaches it.
pub fn through_faces(
    id: &FeatureId,
    base: &FeatureId,
    bounds: Option<[[f64; 3]; 2]>,
    points_box: &[[f64; 3]; 2],
    frame: silico_protocol::FaceFrame,
    diameter: Length,
    head: HoleHead,
) -> Result<FaceRegions, Error> {
    let mut low = [f64::INFINITY; 3];
    let mut high = [f64::NEG_INFINITY; 3];
    let corners = bounds
        .into_iter()
        .flatten()
        .chain(points_box.iter().copied());
    for corner in corners {
        for k in 0..3 {
            low[k] = low[k].min(corner[k]);
            high[k] = high[k].max(corner[k]);
        }
    }
    let length = silico_protocol::through_all_length([low, high]).map_err(|_| {
        let across = silico_protocol::vec3::norm(silico_protocol::vec3::sub(high, low));
        through_too_long(
            id.as_str(),
            base,
            across,
            silico_protocol::THROUGH_ALL_FACTOR * across,
        )
        .into_error(id.as_str())
    })?;
    let section = through(id.as_str(), diameter, head, length)
        .map_err(|refusal| refusal.into_error(id.as_str()))?;
    Ok(section.faces(SketchPlane::Face(frame)))
}

/// A through-all hole refused because its length, through all of its base and its points
/// (a box `across` mm across), is past a kilometre.
pub fn through_too_long(id: &str, base: &FeatureId, across: f64, length: f64) -> Refusal {
    Refusal::new(
        "extent",
        format!(
            "hole {id} goes through all of its base {base} and its points, {} mm across, which is {} mm: a hole may go at most {} mm (a kilometre)",
            mm(across),
            mm(length),
            silico_protocol::format_number(MAX_LENGTH)
        ),
        "give the hole a blind depth, or make the base smaller",
    )
}

/// The refusal of two hole points at one place once solved (section 7.2): the first pair, in
/// the points' ID order, within OCCT's tolerance of each other in 3D, `placed` each point
/// with its place, in ID order. One point shared as two circles' centre is one hole; two at
/// one place would cut one hole twice, each copy's elements named for a different point.
pub fn coincident(
    id: &FeatureId,
    sketch: &FeatureId,
    placed: &[(&ElementId, [f64; 2], [f64; 3])],
) -> Option<Error> {
    for (i, (a, at, a3)) in placed.iter().enumerate() {
        for (b, _, b3) in placed.iter().skip(i + 1) {
            let apart = silico_protocol::vec3::norm(silico_protocol::vec3::sub(*b3, *a3));
            if apart > LENGTH_TOLERANCE {
                continue;
            }
            return Some(
                Error::new(
                    ErrorCode::InvalidInput,
                    format!(
                        "hole {id}'s sketch {sketch} puts points {a} and {b} at one place, ({}, {}), so two holes would be cut there",
                        mm(at[0]),
                        mm(at[1])
                    ),
                )
                .with_feature(id.as_str())
                .with_parameter("sketch")
                .with_elements([a.to_string(), b.to_string()])
                .with_elements_total(2)
                .with_cause(format!(
                    "the two points are {} mm apart once the sketch is solved, within OCCT's 1e-7 mm",
                    silico_protocol::format_number(apart)
                ))
                .with_suggestion(
                    "merge the points into one (silico fmt --merge-touching, or Coincident in the sketch), or move one of them",
                ),
            );
        }
    }
    None
}

/// The refusal of hole points too far apart for the kernel to place (section 7.4), `placed`
/// each point with its place, in ID order, the first the tool's: the first point past a
/// kilometre of the model's origin on an axis, where its revolution's axis can't be; or,
/// first in ID order, a point more than a kilometre from the first on an axis, so its copy's
/// move is past what a copies request takes. Named by both points, as two at one place are
/// ([`coincident`]).
pub fn too_far(
    id: &FeatureId,
    sketch: &FeatureId,
    placed: &[(&ElementId, [f64; 2], [f64; 3])],
) -> Option<Error> {
    let (first, _, origin) = placed.first()?;
    // Past it, or not a number.
    let past = |v: [f64; 3]| (0..3).find(|&k| v[k].abs() > MAX_LENGTH || v[k].is_nan());
    let axis = |k: usize| ["x", "y", "z"].get(k).copied().unwrap_or("x");
    if let Some(k) = past(*origin) {
        return Some(
            Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "hole {id}'s first point, {first} of sketch {sketch}, is {} mm from the model's origin along {}, past the {} mm (a kilometre) a hole's axis may be",
                    mm(origin[k].abs()),
                    axis(k),
                    silico_protocol::format_number(MAX_LENGTH)
                ),
            )
            .with_feature(id.as_str())
            .with_parameter("sketch")
            .with_element(first.to_string())
            .with_suggestion("move the sketch's points nearer the model's origin"),
        );
    }
    placed.iter().skip(1).find_map(|(point, _, at)| {
        let offset = silico_protocol::vec3::sub(*at, *origin);
        let k = past(offset)?;
        Some(
            Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "hole {id}'s sketch {sketch} puts point {point} {} mm from its first point, {first}, along {}, past the {} mm (a kilometre) a hole's points may be from its first",
                    mm(offset[k].abs()),
                    axis(k),
                    silico_protocol::format_number(MAX_LENGTH)
                ),
            )
            .with_feature(id.as_str())
            .with_parameter("sketch")
            .with_elements([first.to_string(), point.to_string()])
            .with_elements_total(2)
            .with_suggestion(
                "move the points within a kilometre of each other, or drill the far ones with a hole of their own",
            ),
        )
    })
}

/// The rebuild's refusal of a hole's sketch with no point a hole goes at (section 7.5): none
/// that isn't construction (FreeCAD's "Finding axis failed", FH:1993). The rebuild's, not
/// the gate's, so the sketch can be edited through a state with none, the hole failing
/// meanwhile, as a pad's profile sketch can: what a sketch lacks for a later feature is the
/// rebuild's to say, a count past a cap ([`too_many_points`]) the gate's.
pub fn no_point(sketch_id: &str, sketch: &Sketch) -> Option<Refusal> {
    if !hole_points(sketch).is_empty() {
        return None;
    }
    let all = if sketch.points.is_empty() {
        "and it has none"
    } else {
        "and all of its points are"
    };
    Some(Refusal::new(
        "sketch",
        format!(
            "sketch {sketch_id} has no point a hole goes at: a hole goes at each of its points that isn't construction, {all}"
        ),
        "add a point to the sketch where the hole goes, or switch a point that's construction to a point that isn't",
    ))
}

/// The gate's refusal of a hole's sketch by its points (section 7.5): more than
/// [`MOST_HOLES`] that aren't construction.
pub fn too_many_points(sketch_id: &str, sketch: &Sketch) -> Option<Refusal> {
    let n = hole_points(sketch).len();
    (n > MOST_HOLES).then(|| {
        Refusal::new(
            "sketch",
            format!(
                "sketch {sketch_id} has {n} points a hole goes at, past the {MOST_HOLES} holes one hole feature cuts"
            ),
            "split the holes between hole features, or make some of the points construction",
        )
    })
}

/// The words of `holes_changed_nothing` (decision 8) for hole `id`, whose holes at the
/// points `missed` of sketch `sketch` (none of their faces in the result) and at `landed`
/// (each of their faces in the result also the base's or an earlier hole's, M6.0 section
/// 4.3's rule) remove nothing, each list in ID order: a clause for each that has any, the
/// missed first.
pub fn changed_nothing_message(
    id: &FeatureId,
    sketch: &FeatureId,
    missed: &[&ElementId],
    landed: &[&ElementId],
) -> String {
    let clause = |points: &[&ElementId], landed: bool| -> Option<String> {
        let texts: Vec<String> = points.iter().map(ToString::to_string).collect();
        let why = match (landed, texts.len() > 1) {
            (false, false) => "no face of it is in the result",
            (false, true) => "no face of theirs is in the result",
            (true, false) => {
                "each of its faces in the result is also the base's or an earlier hole's"
            }
            (true, true) => {
                "each face of theirs in the result is also the base's or an earlier hole's"
            }
        };
        match texts.as_slice() {
            [] => None,
            [one] => Some(format!(
                "the hole at point {one} of sketch {sketch} removes nothing ({why})"
            )),
            _ => Some(format!(
                "the holes at points {} of sketch {sketch} remove nothing ({why})",
                crate::pattern::first_said(&texts)
            )),
        }
    };
    let clauses: Vec<String> = [clause(missed, false), clause(landed, true)]
        .into_iter()
        .flatten()
        .collect();
    format!("hole {id}: {}", clauses.join("; "))
}

#[cfg(test)]
mod tests;
