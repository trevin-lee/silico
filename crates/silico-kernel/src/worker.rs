//! The kernel worker (ARCHITECTURE.md, Process model): the worker loop every worker shares
//! (`silico_worker`), serving OCCT's operations. Workers keep no state: shapes arrive and
//! leave as B-rep.
//!
//! [`run`] is the whole worker; the production binary passes it [`handle`], and the test
//! worker passes a handler that adds the test operations.

use std::io::Write;
use std::process::ExitCode;

use silico_protocol::{
    Blob, BuiltData, Description, DraftedData, Failure, FreecadMeasures, Generation, LoftSection,
    Op, Refusal, Reply, RequestId, ShapeData, ShapeSummary,
};

use crate::KernelError;

/// The production operations. Test operations get [`Refusal::TestOperation`].
pub fn handle(op: Op) -> Result<Reply, Failure> {
    match op {
        Op::MakePrimitive(primitive) => {
            let shape = crate::make(&primitive).map_err(failure)?;
            shape_reply(&shape)
        }
        Op::Summarize { shape } => {
            let shape = shape_of(&shape)?;
            let summary = crate::summarize(&shape).map_err(failure)?;
            check_finite(&summary)?;
            Ok(Reply::Summary(summary))
        }
        Op::MeasureAsFreecad { shape } => {
            let shape = shape_of(&shape)?;
            let measures = crate::measure_as_freecad(&shape).map_err(failure)?;
            check_freecad_finite(&measures)?;
            Ok(Reply::FreecadMeasures(measures))
        }
        Op::Classify { shape, point } => {
            let shape = shape_of(&shape)?;
            let place = crate::classify(&shape, point).map_err(failure)?;
            Ok(Reply::Classified { place })
        }
        Op::Describe {
            shape,
            kind,
            first,
            count,
        } => {
            let shape = shape_of(&shape)?;
            let (total, description) = crate::describe(
                &shape,
                kind,
                first,
                count.min(silico_protocol::DESCRIBE_BATCH),
            )
            .map_err(failure)?;
            described(first, total, description)
        }
        Op::DescribeAll { shape } => {
            let shape = shape_of(&shape)?;
            describe_all(&shape)
        }
        Op::Distance {
            shape,
            first,
            other,
            second,
        } => {
            let shape = shape_of(&shape)?;
            let other = other.as_ref().map(shape_of).transpose()?;
            let distance =
                crate::distance(&shape, first, other.as_ref(), second).map_err(failure)?;
            distance_finite(&distance)?;
            Ok(Reply::Distance(distance))
        }
        Op::PointDistance {
            shape,
            element,
            point,
        } => {
            let shape = shape_of(&shape)?;
            let distance = crate::point_distance(&shape, element, point).map_err(failure)?;
            distance_finite(&distance)?;
            Ok(Reply::Distance(distance))
        }
        Op::NearestFaces { shape, lines } => {
            let shape = shape_of(&shape)?;
            let nearest = crate::nearest_faces(&shape, &lines).map_err(failure)?;
            for near in nearest.iter().flatten() {
                nearest_finite(near)?;
            }
            Ok(Reply::NearestFaces(nearest))
        }
        Op::Fillet {
            shape,
            edges,
            radius,
        } => {
            let shape = shape_of(&shape)?;
            let rounded = crate::fillet(&shape, &edges, radius).map_err(failure)?;
            built_reply(rounded)
        }
        Op::Chamfer {
            shape,
            edges,
            size,
            flip,
        } => {
            let shape = shape_of(&shape)?;
            built_reply(crate::chamfer(&shape, &edges, size, flip).map_err(failure)?)
        }
        Op::Translate { shape, offset } => {
            let shape = shape_of(&shape)?;
            built_reply(crate::translate(&shape, offset).map_err(failure)?)
        }
        Op::Extrude {
            profile,
            length,
            direction,
        } => built_reply(crate::extrude(&profile, length, direction).map_err(failure)?),
        Op::Revolve {
            profile,
            axis,
            angle,
        } => built_reply(crate::revolve(&profile, &axis, angle).map_err(failure)?),
        Op::MakeFaces(regions) => built_reply(crate::make_faces(&regions).map_err(failure)?),
        Op::Prism {
            faces,
            start,
            vector,
        } => {
            let faces = shape_of(&faces)?;
            built_reply(crate::prism(&faces, start, vector).map_err(failure)?)
        }
        Op::PrismThroughAll {
            faces,
            base,
            direction,
        } => {
            let faces = shape_of(&faces)?;
            let base = shape_of(&base)?;
            built_reply(crate::prism_through_all(&faces, &base, direction).map_err(failure)?)
        }
        Op::Revolution {
            faces,
            axis,
            start,
            angle,
        } => {
            let faces = shape_of(&faces)?;
            built_reply(crate::revolution(&faces, &axis, start, angle).map_err(failure)?)
        }
        Op::HelixSweep {
            faces,
            axis,
            pitch,
            whole,
            part,
            hand,
            reversed,
        } => {
            let faces = shape_of(&faces)?;
            built_reply(
                crate::helix(&faces, &axis, pitch, whole, part, hand, reversed).map_err(failure)?,
            )
        }
        Op::Boolean { op, base, tool } => {
            let base = shape_of(&base)?;
            let tool = shape_of(&tool)?;
            built_reply(crate::boolean(op, &base, &tool).map_err(failure)?)
        }
        Op::Copies {
            base,
            tool,
            op,
            placements,
            with_tool,
        } => {
            let base = shape_of(&base)?;
            let tool = shape_of(&tool)?;
            built_reply(crate::copies(op, &base, &tool, &placements, with_tool).map_err(failure)?)
        }
        Op::ThickSolid {
            shape,
            faces,
            thickness,
            join,
        } => {
            let shape = shape_of(&shape)?;
            built_reply(crate::thick_solid(&shape, &faces, thickness, join).map_err(failure)?)
        }
        Op::Sweep {
            faces,
            path,
            orientation,
            placement,
        } => {
            let faces = shape_of(&faces)?;
            built_reply(crate::sweep_along(&faces, &path, orientation, placement).map_err(failure)?)
        }
        Op::Loft {
            sections,
            ruled,
            closed,
        } => {
            // The values first, before any face is decoded.
            silico_protocol::check_loft(&sections, ruled, closed)
                .map_err(|invalid| failure(crate::refused(None, invalid)))?;
            enum Decoded {
                Face(crate::Shape),
                Point([f64; 3]),
            }
            let mut decoded = Vec::with_capacity(sections.len());
            for section in &sections {
                decoded.push(match section {
                    LoftSection::Face(data) => Decoded::Face(shape_of(data)?),
                    LoftSection::Point(point) => Decoded::Point(*point),
                });
            }
            let parts: Vec<crate::LoftPart> = decoded
                .iter()
                .map(|d| match d {
                    Decoded::Face(face) => crate::LoftPart::Face(face),
                    Decoded::Point(point) => crate::LoftPart::Point(*point),
                })
                .collect();
            built_reply(crate::loft(&parts, ruled, closed).map_err(failure)?)
        }
        Op::Draft {
            shape,
            faces,
            angle,
            point,
            normal,
            pull,
        } => {
            let shape = shape_of(&shape)?;
            let drafted =
                crate::draft(&shape, &faces, angle, point, normal, pull).map_err(failure)?;
            Ok(Reply::Drafted(DraftedData {
                built: built_data(drafted.built)?,
                drafted: drafted.drafted,
            }))
        }
        Op::Tessellate {
            shape,
            deflection,
            at_least_the_floor: false,
        } => {
            let shape = shape_of(&shape)?;
            let mesh = crate::tessellate(&shape, deflection).map_err(failure)?;
            Ok(Reply::Mesh(mesh))
        }
        Op::Tessellate {
            shape,
            deflection,
            at_least_the_floor: true,
        } => {
            let shape = shape_of(&shape)?;
            let made = crate::tessellate_at_least_the_floor(&shape, deflection).map_err(failure)?;
            Ok(Reply::MeshAt(made))
        }
        Op::ExportMesh {
            shape,
            tolerance,
            force_face_deflection,
        } => {
            let shape = shape_of(&shape)?;
            let mesh =
                crate::export_mesh(&shape, tolerance, force_face_deflection).map_err(failure)?;
            Ok(Reply::ExportMesh(Box::new(mesh)))
        }
        Op::Echo { data } => Ok(Reply::Echo { data }),
        Op::Solve(_)
        | Op::DragBegin(_)
        | Op::DragMove { .. }
        | Op::DragEnd
        | Op::MoveOnce { .. }
        | Op::Render(_)
        | Op::ExportStep(_) => Err(Failure::new(Refusal::OtherWorkersOp {
            op: op.name().to_owned(),
        })),
        Op::Debug(_) => Err(Failure::new(Refusal::TestOperation {
            op: op.name().to_owned(),
        })),
    }
}

/// A shape from a request, with the validity it came with, if a worker checked it (if
/// not, it's checked when it's first needed).
fn shape_of(data: &ShapeData) -> Result<crate::Shape, Failure> {
    let shape = crate::from_brep(data.brep().as_bytes()).map_err(failure)?;
    Ok(match data.valid() {
        Some(valid) => shape.with_validity(valid),
        None => shape,
    })
}

/// A shape to send back, with its validity (checked now if it wasn't already).
fn shape_data(shape: &crate::Shape) -> Result<ShapeData, Failure> {
    Ok(ShapeData::checked(
        Blob::inline(crate::to_brep(shape).map_err(failure)?),
        shape.is_valid().map_err(failure)?,
    ))
}

fn shape_reply(shape: &crate::Shape) -> Result<Reply, Failure> {
    Ok(Reply::Shape(shape_data(shape)?))
}

/// An operation's result and its history.
fn built_reply(built: crate::Built) -> Result<Reply, Failure> {
    Ok(Reply::Built(built_data(built)?))
}

fn built_data(built: crate::Built) -> Result<BuiltData, Failure> {
    Ok(BuiltData {
        shape: shape_data(&built.shape)?,
        history: built.history,
    })
}

/// A shape OCCT read but can't integrate gives NaN or infinity: never a result.
fn check_finite(summary: &ShapeSummary) -> Result<(), Failure> {
    measures_finite(summary.volume, summary.area, summary.center, summary.bounds)
}

/// Every face, edge, and vertex of `shape` described ([`Op::DescribeAll`]): counted first
/// (a description of none of a kind counts it), and refused, before any is described, past
/// [`DESCRIBE_BATCH`](silico_protocol::DESCRIBE_BATCH) in all, so no request describes more
/// than a batch does; then each kind described from its first, and the whole checked as a
/// batch is ([`check_description`]). The refusal is the worker's fault, not a fact about the
/// shape: the core asks only of a shape its summary counts within a batch, so a count past
/// it is the worker disagreeing with the summary, asked again, never kept.
fn describe_all(shape: &crate::Shape) -> Result<Reply, Failure> {
    use silico_protocol::{DESCRIBE_BATCH, ElementKind};
    let total = |kind| {
        crate::describe(shape, kind, 1, 0)
            .map(|(total, _)| total)
            .map_err(failure)
    };
    let (faces, edges, vertices) = (
        total(ElementKind::Face)?,
        total(ElementKind::Edge)?,
        total(ElementKind::Vertex)?,
    );
    let all = u64::from(faces) + u64::from(edges) + u64::from(vertices);
    if all > u64::from(DESCRIBE_BATCH) {
        return Err(Failure::new(Refusal::Internal {
            what: format!(
                "the shape has {all} faces, edges, and vertices, more than the {DESCRIBE_BATCH} \
                 one request describes: ask a batch of each kind at a time"
            ),
        }));
    }
    let of = |kind, count| {
        crate::describe(shape, kind, 1, count)
            .map(|(_, description)| description)
            .map_err(failure)
    };
    let description = Description {
        faces: of(ElementKind::Face, faces)?.faces,
        edges: of(ElementKind::Edge, edges)?.edges,
        vertices: of(ElementKind::Vertex, vertices)?.vertices,
    };
    check_description(1, &description)?;
    Ok(Reply::DescribedAll(description))
}

/// A batch of a description, its first numbered `first`, as the worker sends it: refused,
/// naming the value by the kernel's number for its element, if one isn't finite, or is out
/// of what any element has (the core's own check, `Description::validate`, which the
/// worker runs too, so a description the core would refuse is refused as data, a fact
/// about the shape, not a worker's fault).
fn described(first: u32, total: u32, description: Description) -> Result<Reply, Failure> {
    check_description(first, &description)?;
    Ok(Reply::Described { total, description })
}

/// A description, its first of each kind numbered `first`, refused if a value isn't finite
/// or is out of what any element has ([`described`]).
fn check_description(first: u32, description: &Description) -> Result<(), Failure> {
    if let Some((quantity, value)) = description.non_finite(first) {
        return Err(Failure::new(Refusal::NotFinite {
            quantity: quantity.to_string(),
            value,
        }));
    }
    description.validate(first).map_err(|impossible| {
        Failure::new(Refusal::DescriptionImpossible {
            kind: impossible.element.kind,
            number: impossible.element.index,
            problem: impossible.problem,
        })
    })
}

/// A distance OCCT found, refused if its value or a point of its witness isn't finite.
fn distance_finite(d: &silico_protocol::Distance) -> Result<(), Failure> {
    let values = std::iter::once(("distance", d.distance))
        .chain(d.from.iter().map(|&c| ("distance's first point", c)))
        .chain(d.to.iter().map(|&c| ("distance's second point", c)));
    for (quantity, value) in values {
        if !value.is_finite() {
            return Err(Failure::new(Refusal::NotFinite {
                quantity: quantity.to_owned(),
                value,
            }));
        }
    }
    Ok(())
}

/// Whether a nearest face's distance and point are all finite, naming the first that isn't.
fn nearest_finite(near: &silico_protocol::Nearest) -> Result<(), Failure> {
    let point = near.at.iter().map(|&c| ("nearest face's point", c));
    let mut values = std::iter::once(("nearest face's distance", near.distance)).chain(point);
    match values.find(|(_, value)| !value.is_finite()) {
        None => Ok(()),
        Some((quantity, value)) => Err(Failure::new(Refusal::NotFinite {
            quantity: quantity.to_owned(),
            value,
        })),
    }
}

/// As [`check_finite`], for a shape measured as FreeCAD measures it.
fn check_freecad_finite(m: &FreecadMeasures) -> Result<(), Failure> {
    measures_finite(m.volume, m.area, m.center, m.bounds)
}

/// Whether a shape's measures are all finite, naming the first that isn't.
fn measures_finite(
    volume: f64,
    area: f64,
    [x, y, z]: [f64; 3],
    bounds: Option<[[f64; 3]; 2]>,
) -> Result<(), Failure> {
    let [low, high] = bounds.unwrap_or_default();
    all_finite([
        ("volume", volume),
        ("area", area),
        ("center x", x),
        ("center y", y),
        ("center z", z),
        ("bounding box's lowest x", low[0]),
        ("bounding box's lowest y", low[1]),
        ("bounding box's lowest z", low[2]),
        ("bounding box's highest x", high[0]),
        ("bounding box's highest y", high[1]),
        ("bounding box's highest z", high[2]),
    ])
}

fn all_finite<const N: usize>(values: [(&str, f64); N]) -> Result<(), Failure> {
    match values.into_iter().find(|(_, value)| !value.is_finite()) {
        None => Ok(()),
        Some((quantity, value)) => Err(Failure::new(Refusal::NotFinite {
            quantity: quantity.to_owned(),
            value,
        })),
    }
}

/// What the worker sends for `e`: why, as data, and OCCT's words.
fn failure(e: KernelError) -> Failure {
    Failure {
        refusal: e.refusal().clone(),
        cause: e.cause().map(str::to_owned),
    }
}

/// How the kernel worker reads and switches off floating-point traps: through OCCT.
pub const PLATFORM: silico_worker::Platform = silico_worker::Platform {
    traps: silico_worker::Traps::Checked {
        mask: crate::fp_trap_mask,
        disable: disable_fp_traps,
    },
    built_from: crate::OCCT_BUILD,
};

fn disable_fp_traps() -> Result<(), String> {
    crate::disable_fp_traps().map_err(|e| e.message().to_owned())
}

pub use silico_worker::check_fp_trap_mask;

/// The kernel worker process (see [`silico_worker::run`]).
pub fn run<F>(handle: F) -> ExitCode
where
    F: FnMut(RequestId, Generation, Op, &mut dyn Write) -> Result<Reply, Failure>,
{
    silico_worker::run(&PLATFORM, handle)
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_description_with_a_value_not_finite_is_refused_naming_it() {
        use super::{Refusal, Reply, described};
        use silico_protocol::{Description, EdgeCurve, EdgeDescription};
        let mut d = Description {
            faces: Vec::new(),
            edges: vec![EdgeDescription {
                curve: EdgeCurve::Line,
                length: 1.0,
                start: [0.0; 3],
                end: [1.0, 0.0, 0.0],
                middle: [0.5, f64::NAN, 0.0],
            }],
            vertices: Vec::new(),
        };
        // A batch from 1001: its first edge is the kernel's Edge1001.
        match described(1001, 1001, d.clone()).unwrap_err().refusal {
            Refusal::NotFinite { quantity, value } => {
                assert_eq!(quantity, "the kernel's Edge1001's middle");
                assert!(value.is_nan());
            }
            other => panic!("{other:?}"),
        }
        d.edges[0].middle[1] = 0.0;
        assert!(matches!(
            described(1, 1, d),
            Ok(Reply::Described { total: 1, .. })
        ));
    }

    #[test]
    fn a_description_finite_but_out_of_range_is_refused_as_impossible_and_one_in_range_passes() {
        // What the core's check would refuse from a worker as its fault is refused here, as
        // data about the shape: a face's area of -1, a plane's normal 1.5 long. Named by the
        // kernel's number (a batch from 7: its first face is Face7), as the check names it.
        use super::{Refusal, Reply, described};
        use silico_protocol::{Description, FaceDescription, Surface};
        let face = |surface, area| Description {
            faces: vec![FaceDescription {
                surface,
                area,
                centroid: [0.0; 3],
                orientation: silico_protocol::FaceOrientation::Forward,
            }],
            edges: Vec::new(),
            vertices: Vec::new(),
        };
        let plane = |z| Surface::Plane {
            normal: [0.0, 0.0, z],
            location: [0.0; 3],
        };
        for (description, said) in [
            (face(plane(1.0), -1.0), "the kernel's Face7's area is -1"),
            (
                face(plane(1.5), 1.0),
                "the kernel's Face7's normal [0.0, 0.0, 1.5] isn't a unit vector",
            ),
        ] {
            assert_eq!(
                described(7, 7, description).unwrap_err().refusal,
                Refusal::DescriptionImpossible {
                    kind: silico_protocol::ElementKind::Face,
                    number: 7,
                    problem: said.to_owned(),
                }
            );
        }
        // In range: an area of 0 (a face can be that small), a unit normal pointing down.
        for description in [face(plane(1.0), 0.0), face(plane(-1.0), 2.5)] {
            assert!(matches!(
                described(7, 7, description.clone()),
                Ok(Reply::Described { total: 7, description: sent }) if sent == description
            ));
        }
    }

    #[test]
    fn an_impossible_element_past_a_batchs_first_is_named_by_its_kind_and_number() {
        // A batch from 7: its second face is the kernel's Face8, its second edge Edge8, its
        // third Edge9. Each refused as impossible names that element as data, by kind and
        // number in the solid, never the batch's first. A vertex holds only its point, so
        // the only thing wrong with one is a value that isn't finite, refused as such
        // (`NotFinite`), never as impossible.
        use super::{Refusal, described};
        use silico_protocol::{
            Description, EdgeCurve, EdgeDescription, ElementKind, FaceDescription, Surface,
        };
        let face = |area| FaceDescription {
            surface: Surface::Plane {
                normal: [0.0, 0.0, 1.0],
                location: [0.0; 3],
            },
            area,
            centroid: [0.0; 3],
            orientation: silico_protocol::FaceOrientation::Forward,
        };
        let line = |length| EdgeDescription {
            curve: EdgeCurve::Line,
            length,
            start: [0.0; 3],
            end: [length, 0.0, 0.0],
            middle: [length / 2.0, 0.0, 0.0],
        };
        let only = |faces, edges, vertices| Description {
            faces,
            edges,
            vertices,
        };
        let mut degenerated = line(0.0);
        degenerated.curve = EdgeCurve::Degenerated;
        degenerated.end = [1.0, 0.0, 0.0];
        for (description, kind, number, said) in [
            (
                only(vec![face(1.0), face(-1.0)], Vec::new(), Vec::new()),
                ElementKind::Face,
                8,
                "the kernel's Face8's area is -1",
            ),
            (
                only(Vec::new(), vec![line(1.0), line(0.0)], Vec::new()),
                ElementKind::Edge,
                8,
                "the kernel's Edge8's length is 0",
            ),
            (
                only(
                    Vec::new(),
                    vec![line(1.0), line(2.0), degenerated],
                    Vec::new(),
                ),
                ElementKind::Edge,
                9,
                "the kernel's Edge9's end isn't its start, though the edge is degenerated",
            ),
        ] {
            assert_eq!(
                described(7, 9, description).unwrap_err().refusal,
                Refusal::DescriptionImpossible {
                    kind,
                    number,
                    problem: said.to_owned(),
                }
            );
        }
        let vertex = only(Vec::new(), Vec::new(), vec![[0.0; 3], [f64::NAN, 0.0, 0.0]]);
        assert!(matches!(
            described(7, 8, vertex).unwrap_err().refusal,
            Refusal::NotFinite { quantity, .. } if quantity == "the kernel's Vertex8's point"
        ));
    }

    #[test]
    fn a_kernel_error_reaches_the_app_as_its_refusal_and_occts_words_only() {
        use silico_protocol::{DressingKind, EdgeTrouble, Operation, Refusal, Trouble};

        use crate::KernelError;
        let refusals = [
            Refusal::EdgeMissing {
                edge: 13,
                count: 12,
            },
            Refusal::EdgesRefused {
                dressing: DressingKind::Fillet,
                troubles: vec![EdgeTrouble {
                    edge: 3,
                    trouble: Trouble::Smooth,
                }],
            },
            Refusal::ResultInvalid {
                operation: Operation::Extrusion,
                edges: Vec::new(),
            },
        ];
        for refusal in refusals {
            let f = super::failure(KernelError::new(refusal.clone()));
            assert_eq!((f.refusal, f.cause), (refusal, None));
        }
        let occt = Refusal::Occt {
            operation: Operation::Other,
            edges: Vec::new(),
        };
        let f = super::failure(KernelError::caused(
            occt.clone(),
            Some("StdFail_NotDone".to_owned()),
        ));
        assert_eq!(
            (f.refusal, f.cause.as_deref()),
            (occt, Some("StdFail_NotDone"))
        );
    }

    use silico_protocol::{FailureKind, FreecadMeasures, ShapeSummary};

    use super::{check_finite, check_freecad_finite};

    #[test]
    fn a_summary_that_isnt_finite_is_refused_naming_the_value() {
        let good = ShapeSummary {
            volume: 6000.0,
            area: 2200.0,
            center: [5.0, 10.0, 15.0],
            faces: 6,
            edges: 12,
            vertices: 8,
            bounds: Some([[0.0; 3], [10.0, 20.0, 30.0]]),
            valid: true,
        };
        assert!(check_finite(&good).is_ok());
        assert!(
            check_finite(&ShapeSummary {
                bounds: None,
                ..good.clone()
            })
            .is_ok()
        );
        type Spoil = fn(&mut ShapeSummary);
        let cases: [(&str, Spoil); 8] = [
            ("volume isn't finite (NaN)", |s| s.volume = f64::NAN),
            ("volume isn't finite (inf)", |s| s.volume = f64::INFINITY),
            ("area isn't finite (NaN)", |s| s.area = f64::NAN),
            ("center x isn't finite (NaN)", |s| s.center[0] = f64::NAN),
            ("center y isn't finite (-inf)", |s| {
                s.center[1] = f64::NEG_INFINITY
            }),
            ("center z isn't finite (inf)", |s| {
                s.center[2] = f64::INFINITY
            }),
            ("bounding box's lowest y isn't finite (NaN)", |s| {
                s.bounds = Some([[0.0, f64::NAN, 0.0], [10.0, 20.0, 30.0]]);
            }),
            ("bounding box's highest z isn't finite (inf)", |s| {
                s.bounds = Some([[0.0; 3], [10.0, 20.0, f64::INFINITY]]);
            }),
        ];
        for (want, spoil) in cases {
            let mut bad = good.clone();
            spoil(&mut bad);
            let failure = check_finite(&bad).unwrap_err();
            assert_eq!(failure.kind(), FailureKind::KernelFailed);
            let said = failure.refusal.describe(None, &|e| e.to_string());
            assert_eq!(said.message, format!("the shape's {want}"));
        }
        // Every corner of the box, NaN or infinite, each named.
        for (c, corner) in ["lowest", "highest"].iter().enumerate() {
            for (a, axis) in ["x", "y", "z"].iter().enumerate() {
                for (value, text) in [(f64::NAN, "NaN"), (f64::INFINITY, "inf")] {
                    let mut bounds = [[0.0; 3], [10.0, 20.0, 30.0]];
                    bounds[c][a] = value;
                    let bad = ShapeSummary {
                        bounds: Some(bounds),
                        ..good.clone()
                    };
                    let said = check_finite(&bad)
                        .unwrap_err()
                        .refusal
                        .describe(None, &|e| e.to_string());
                    assert_eq!(
                        said.message,
                        format!("the shape's bounding box's {corner} {axis} isn't finite ({text})")
                    );
                }
            }
        }
    }

    #[test]
    fn freecad_measures_that_arent_finite_are_refused() {
        let good = FreecadMeasures {
            volume: 6000.0,
            area: 2200.0,
            center: [5.0, 10.0, 15.0],
            bounds: Some([[0.0; 3], [10.0, 20.0, 30.0]]),
        };
        assert!(check_freecad_finite(&good).is_ok());
        let unbounded = FreecadMeasures {
            bounds: None,
            ..good.clone()
        };
        assert!(check_freecad_finite(&unbounded).is_ok());
        type Spoil = fn(&mut FreecadMeasures);
        let cases: [(&str, Spoil); 6] = [
            ("volume isn't finite (NaN)", |m| m.volume = f64::NAN),
            ("area isn't finite (inf)", |m| m.area = f64::INFINITY),
            ("center y isn't finite (NaN)", |m| m.center[1] = f64::NAN),
            ("center z isn't finite (-inf)", |m| {
                m.center[2] = f64::NEG_INFINITY;
            }),
            ("bounding box's lowest y isn't finite (NaN)", |m| {
                m.bounds = Some([[0.0, f64::NAN, 0.0], [10.0, 20.0, 30.0]]);
            }),
            ("bounding box's highest x isn't finite (inf)", |m| {
                m.bounds = Some([[0.0; 3], [f64::INFINITY, 20.0, 30.0]]);
            }),
        ];
        for (want, spoil) in cases {
            let mut bad = good.clone();
            spoil(&mut bad);
            let failure = check_freecad_finite(&bad).unwrap_err();
            assert_eq!(failure.kind(), FailureKind::KernelFailed);
            let said = failure.refusal.describe(None, &|e| e.to_string());
            assert_eq!(said.message, format!("the shape's {want}"));
        }
    }
}
