//! A draft: faces of a solid tapered by an angle about a neutral plane, so a moulded or cast
//! part leaves its mould; the kernel's request for the draft feature (docs/ports/draft.md,
//! §7.1). The worker runs OCCT's `BRepOffsetAPI_DraftAngle` and decides nothing
//! (ARCHITECTURE.md, invariant 2). The rules for the values, for the shape, and for the
//! history a draft reports live here, so the core refuses a bad request before sending it,
//! the worker refuses it again, and the core refuses a reply that breaks them.

use std::collections::BTreeMap;
use std::f64::consts::FRAC_PI_2;

use serde::{Deserialize, Serialize};

use crate::history::{ElementFate, ElementKind, ElementRef, History};
use crate::primitive::{InvalidParameter, format_number};
use crate::sweep::{check_point, check_unit};
use crate::{BuiltData, ElementCounts, LooseElements, Operation, Refusal, Topology};

/// OCCT's least draft angle, in radians: `BRepOffsetAPI_DraftAngle::Add` returns at once for
/// an angle of this or less either way, drafting nothing and saying nothing ("POP-DPF :
/// protection", docs/ports/draft.md, §1), so the core never asks for one.
pub const DRAFT_ANGLE_FLOOR: f64 = 1e-4;

/// A draft's values refused, before the shape is looked at: `faces` that are none or name a
/// face twice; an `angle` (radians, either sign) that isn't finite, is at OCCT's floor or
/// under it ([`DRAFT_ANGLE_FLOOR`]), or is a right angle or more; a neutral plane's `point`
/// that isn't a place within a kilometre of the origin on each axis; and a plane's `normal`
/// or a `pull` that isn't a unit vector, to the rounding a face frame's axes may have
/// (`FaceFrame::check`'s). Whether each face is the shape's depends on the shape, and the
/// worker checks it there ([`draft_faces`]).
pub fn check_draft(
    faces: &[u32],
    angle: f64,
    point: [f64; 3],
    normal: [f64; 3],
    pull: [f64; 3],
) -> Result<(), InvalidParameter> {
    crate::thick::check_face_set(faces, "a draft drafts at least one face")?;
    if !(angle.is_finite() && angle.abs() > DRAFT_ANGLE_FLOOR && angle.abs() < FRAC_PI_2) {
        return Err(InvalidParameter {
            parameter: "angle",
            message: format!(
                "the draft's angle must be above 1e-4 radians (OCCT's least, below which it drafts nothing) and below a right angle, either way, got {}",
                format_number(angle)
            ),
        });
    }
    check_point("point", "neutral plane's point", point)?;
    check_unit("normal", "neutral plane's normal", normal)?;
    check_unit("pull", "draft's pull", pull)?;
    Ok(())
}

/// The faces a draft drafts (their values already checked by [`check_draft`]) of a shape of
/// `counts` and `topology`, in increasing order, or its refusal before it's built
/// ([`draft_refusal`]). The kernel and the fake kernel both start by it, and give the faces
/// in this order: OCCT drafts them in the order it's given them, and a refusal names the
/// first it can't, so the same set always goes in the same order.
pub fn draft_faces(
    counts: ElementCounts,
    topology: &Topology,
    faces: &[u32],
) -> Result<Vec<u32>, Refusal> {
    crate::thick::increasing_unless(
        draft_refusal(counts, crate::loose_elements(counts, topology), faces),
        faces,
    )
}

/// The refusal of a draft of `faces` (their values already checked by [`check_draft`]) of a
/// shape of `counts` with `loose` elements in no solid ([`crate::loose_elements`]), if it's
/// refused before it's built: a shape that isn't one solid and nothing else, then a face it
/// hasn't.
pub fn draft_refusal(
    counts: ElementCounts,
    loose: LooseElements,
    faces: &[u32],
) -> Option<Refusal> {
    crate::thick::one_solid_refusal(Operation::Draft, counts, loose, faces)
}

/// Why OCCT's draft stopped: `BRepOffsetAPI_DraftAngle::Status()`, as the worker read it, by
/// its name in OCCT's `Draft_ErrorStatus`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DraftStatus {
    /// Not done, and no error said.
    NoError,
    /// A face's new surface couldn't be found: not a plane, cylinder, or cone; a plane
    /// parallel to the neutral plane; an axis off the pull.
    FaceRecomputation,
    /// An edge's new curve couldn't be found: drafted faces that meet nowhere, or past their
    /// ends.
    EdgeRecomputation,
    /// A vertex's new point couldn't be found.
    VertexRecomputation,
    /// A status Silico's bridge doesn't know (one a later OCCT added): OCCT's own number.
    Other { code: u32 },
}

impl DraftStatus {
    /// The status from the bridge's number for it: 0 to 3 for those it knows, by their names
    /// in OCCT's `Draft_ErrorStatus` (in that enumeration's order in 7.9.3), and 1000 plus
    /// OCCT's own number for one it doesn't. (4 to 999 are never sent, and read as they are.)
    pub fn from_code(code: u32) -> Self {
        match code {
            0 => DraftStatus::NoError,
            1 => DraftStatus::FaceRecomputation,
            2 => DraftStatus::EdgeRecomputation,
            3 => DraftStatus::VertexRecomputation,
            code if code >= 1000 => DraftStatus::Other { code: code - 1000 },
            code => DraftStatus::Other { code },
        }
    }

    /// OCCT's name for it, less `Draft_`.
    pub fn name(self) -> String {
        match self {
            DraftStatus::NoError => "NoError".to_owned(),
            DraftStatus::FaceRecomputation => "FaceRecomputation".to_owned(),
            DraftStatus::EdgeRecomputation => "EdgeRecomputation".to_owned(),
            DraftStatus::VertexRecomputation => "VertexRecomputation".to_owned(),
            DraftStatus::Other { code } => format!("error {code}, unknown to Silico"),
        }
    }
}

/// A draft's result: the shape and its history, every element of the input kept or modified
/// one for one into its image, and `drafted`, the input's faces OCCT drafted (each one listed
/// and each its tangent chains reached: docs/ports/draft.md, decision 4), numbered from 1, in
/// increasing order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DraftedData {
    pub built: BuiltData,
    pub drafted: Vec<u32>,
}

impl DraftedData {
    /// What breaks a draft's promises, if anything: its history not one to one
    /// ([`History::draft_fault`]), or `drafted` not in increasing order, naming a face the
    /// input hasn't, or naming one the history doesn't modify ([`drafted_fault`]). Run it,
    /// after [`History::validate`], on a draft that came from another process.
    pub fn fault(&self) -> Option<String> {
        if let Some(fault) = self.built.history.draft_fault() {
            return Some(fault.words(&|e| e.to_string()));
        }
        drafted_fault(&self.drafted, &self.built.history)
    }
}

/// What breaks `drafted`'s promises as a draft's drafted faces, the draft's history being
/// `history`, if anything: not in increasing order, naming a face the input hasn't, or
/// naming one the history keeps rather than modifies (a face drafted is a new face, on its
/// new surface, as the bridge reads it from `Generated`; a listed face OCCT leaves as it was,
/// already at the angle, isn't drafted, section 2's T2, so the faces listed aren't all
/// drafted). [`DraftedData::fault`] runs it on a worker's reply, and the core's rebuild cache
/// on a drafted set it reads back.
pub fn drafted_fault(drafted: &[u32], history: &History) -> Option<String> {
    if !drafted.windows(2).all(|w| w[0] < w[1]) {
        return Some("the drafted faces aren't in increasing order, or repeat one".to_owned());
    }
    let fates = history
        .inputs
        .first()
        .map_or(&[][..], |input| &input.faces[..]);
    let faces = fates.len();
    if let Some(face) = drafted.iter().find(|&&f| f == 0 || f as usize > faces) {
        return Some(format!(
            "the drafted faces name face {face}, which the input, of {faces} faces, hasn't"
        ));
    }
    let unmodified = |&&face: &&u32| {
        (face as usize)
            .checked_sub(1)
            .and_then(|at| fates.get(at))
            .is_some_and(|fate| fate.modified.is_empty())
    };
    if let Some(face) = drafted.iter().find(unmodified) {
        return Some(format!(
            "the drafted faces name face {face}, which the history doesn't modify: a face drafted is a new face"
        ));
    }
    None
}

/// How a draft's history fails to map the input's elements one for one onto the result's
/// (docs/ports/draft.md, §3 and decision 5): what lets every element keep its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ImageFault {
    /// An input element (`element`) with `images` images of its kind in the result: none, or
    /// more than one (kept and modified, or modified into several).
    NotOneImage { element: ElementRef, images: u32 },
    /// An input element (`element`) whose image is also the image of the input's earlier
    /// element of its kind numbered `other`: the result's element of the kind numbered `image`.
    Shared {
        element: ElementRef,
        other: u32,
        image: u32,
    },
    /// The result's element `element` (numbered as the result numbers it), the image of no
    /// input element.
    Unimaged { element: ElementRef },
    /// An input element (`element`) that generated something: a draft modifies, and generates
    /// nothing.
    Generated { element: ElementRef },
}

impl ImageFault {
    /// The input's elements at fault, in their order (two that share an image, the earlier
    /// first); none for an unimaged element, which is the result's.
    pub fn input_elements(self) -> Vec<ElementRef> {
        match self {
            ImageFault::NotOneImage { element, .. } | ImageFault::Generated { element } => {
                vec![element]
            }
            ImageFault::Shared { element, other, .. } => vec![
                ElementRef {
                    kind: element.kind,
                    index: other,
                },
                element,
            ],
            ImageFault::Unimaged { .. } => Vec::new(),
        }
    }

    /// The fault in words, naming the input's elements with `name` (the result's by their
    /// numbers there).
    pub fn words(self, name: &dyn Fn(ElementRef) -> String) -> String {
        match self {
            ImageFault::NotOneImage { element, images: 0 } => {
                format!("{} has no image in the result", name(element))
            }
            ImageFault::NotOneImage { element, images } => {
                format!("{} has {images} images in the result", name(element))
            }
            ImageFault::Shared {
                element,
                other,
                image,
            } => {
                let earlier = ElementRef {
                    kind: element.kind,
                    index: other,
                };
                format!(
                    "{} and {} have one image in the result, its {} {image}",
                    name(earlier),
                    name(element),
                    element.kind.word()
                )
            }
            ImageFault::Unimaged { element } => {
                format!(
                    "the result's {} {} is the image of no element of the solid",
                    element.kind.word(),
                    element.index
                )
            }
            ImageFault::Generated { element } => {
                format!(
                    "{} generated an element, where a draft only modifies",
                    name(element)
                )
            }
        }
    }
}

impl History {
    /// How this history, a draft's, fails to map its one input's faces, edges, and vertices
    /// one for one onto the result's, if it does (docs/ports/draft.md, §7.1): in turn for
    /// faces, edges, and vertices, the first input element that generated something or hasn't
    /// exactly one image of its kind (kept, or modified into one), then the first whose image
    /// an earlier one has, then the first result element that's no element's image. Run it
    /// after [`History::validate`] (which holds every image within the result's counts and of
    /// its element's kind). The kernel refuses a draft by it, and the core a reply that breaks
    /// it.
    pub fn draft_fault(&self) -> Option<ImageFault> {
        let input = self.inputs.first()?;
        let kinds: [(ElementKind, &Vec<ElementFate>); 3] = [
            (ElementKind::Face, &input.faces),
            (ElementKind::Edge, &input.edges),
            (ElementKind::Vertex, &input.vertices),
        ];
        for (kind, fates) in kinds {
            let mut images: BTreeMap<u32, u32> = BTreeMap::new();
            for (index, fate) in (1u32..).zip(fates) {
                let element = ElementRef { kind, index };
                if !fate.generated.is_empty() {
                    return Some(ImageFault::Generated { element });
                }
                let image = match (fate.kept, &fate.modified[..]) {
                    (Some(kept), []) => kept,
                    (None, [one]) => one.element.index,
                    (kept, modified) => {
                        let images = u32::from(kept.is_some())
                            .saturating_add(u32::try_from(modified.len()).unwrap_or(u32::MAX));
                        return Some(ImageFault::NotOneImage { element, images });
                    }
                };
                if let Some(&other) = images.get(&image) {
                    return Some(ImageFault::Shared {
                        element,
                        other,
                        image,
                    });
                }
                images.insert(image, index);
            }
            if let Some(index) = (1..=self.result.of(kind)).find(|i| !images.contains_key(i)) {
                return Some(ImageFault::Unimaged {
                    element: ElementRef { kind, index },
                });
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::FRAC_PI_2;

    use super::*;
    use crate::{Ends, InputHistory, Reported, ShapeData, Topology};

    const UP: [f64; 3] = [0.0, 0.0, 1.0];
    const FIVE_DEGREES: f64 = 0.087_266_462_599_716_47;

    fn check(faces: &[u32], angle: f64) -> Result<(), InvalidParameter> {
        check_draft(faces, angle, [0.0; 3], UP, UP)
    }

    fn refused(result: Result<(), InvalidParameter>) -> &'static str {
        match result {
            Ok(()) => "taken",
            Err(invalid) => invalid.parameter,
        }
    }

    #[test]
    fn an_angle_is_past_occts_floor_and_short_of_a_right_angle_either_way() {
        let above = |x: f64| x.next_up();
        let below = |x: f64| x.next_down();
        for angle in [
            FIVE_DEGREES,
            -FIVE_DEGREES,
            above(DRAFT_ANGLE_FLOOR),
            below(-DRAFT_ANGLE_FLOOR),
            below(FRAC_PI_2),
            above(-FRAC_PI_2),
        ] {
            assert_eq!(check(&[1], angle), Ok(()), "{angle}");
        }
        for angle in [
            0.0,
            -0.0,
            DRAFT_ANGLE_FLOOR,
            -DRAFT_ANGLE_FLOOR,
            below(DRAFT_ANGLE_FLOOR),
            FRAC_PI_2,
            -FRAC_PI_2,
            above(FRAC_PI_2),
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ] {
            assert_eq!(refused(check(&[1], angle)), "angle", "{angle}");
        }
        // The degrees the document's gate admits, as the core sends them: 5,729,578
        // nanodegrees is the least (1.0000000085e-4 radians), and 5,729,577 is under it.
        let radians = |nanodegrees: f64| nanodegrees * 1e-9 * std::f64::consts::PI / 180.0;
        assert_eq!(check(&[1], radians(5_729_578.0)), Ok(()));
        assert_eq!(refused(check(&[1], radians(5_729_577.0))), "angle");
    }

    #[test]
    fn faces_are_at_least_one_and_none_twice() {
        assert_eq!(refused(check(&[], FIVE_DEGREES)), "faces");
        assert_eq!(
            check(&[], FIVE_DEGREES).unwrap_err().message,
            "a draft drafts at least one face"
        );
        let twice = check(&[3, 6, 3], FIVE_DEGREES).unwrap_err();
        assert_eq!(twice.parameter, "faces");
        assert_eq!(twice.message, "face 3 is listed twice");
        assert_eq!(check(&[6, 3], FIVE_DEGREES), Ok(()));
    }

    #[test]
    fn a_point_is_within_a_kilometre_and_a_normal_and_pull_are_unit_vectors() {
        let with = |point: [f64; 3], normal: [f64; 3], pull: [f64; 3]| {
            refused(check_draft(&[1], FIVE_DEGREES, point, normal, pull))
        };
        let km = crate::MAX_LENGTH;
        assert_eq!(with([km, -km, km], UP, UP), "taken");
        for point in [
            [km.next_up(), 0.0, 0.0],
            [0.0, -km.next_up(), 0.0],
            [0.0, 0.0, f64::NAN],
            [f64::INFINITY, 0.0, 0.0],
        ] {
            assert_eq!(with(point, UP, UP), "point", "{point:?}");
        }
        // UNIT_SLACK is 4ε: a length of 1 ± 4ε taken, the next past refused, as a face
        // frame's axes are (`FaceFrame::check`); and an oblique unit vector taken.
        let slack = crate::sweep::UNIT_SLACK;
        let long = [0.0, 0.0, 1.0 + slack];
        let short = [0.0, 0.0, 1.0 - slack];
        let too_long = [0.0, 0.0, (1.0 + slack).next_up()];
        let too_short = [0.0, 0.0, (1.0 - slack).next_down()];
        let s = std::f64::consts::FRAC_1_SQRT_2;
        let oblique = [s, 0.0, s];
        for direction in [long, short, oblique] {
            assert_eq!(with([0.0; 3], direction, UP), "taken", "{direction:?}");
            assert_eq!(with([0.0; 3], UP, direction), "taken", "{direction:?}");
        }
        for direction in [
            too_long,
            too_short,
            [0.0; 3],
            [0.0, 0.0, f64::NAN],
            [0.0, 0.0, f64::INFINITY],
            [f64::NEG_INFINITY, 0.0, 0.0],
        ] {
            assert_eq!(with([0.0; 3], direction, UP), "normal", "{direction:?}");
            assert_eq!(with([0.0; 3], UP, direction), "pull", "{direction:?}");
        }
    }

    #[test]
    fn values_are_refused_in_their_order() {
        // No face before the angle, the angle before the point, the point before the normal,
        // the normal before the pull.
        let nan = [f64::NAN; 3];
        assert_eq!(refused(check_draft(&[], f64::NAN, nan, nan, nan)), "faces");
        assert_eq!(
            refused(check_draft(&[1, 1], f64::NAN, nan, nan, nan)),
            "faces"
        );
        assert_eq!(refused(check_draft(&[1], f64::NAN, nan, nan, nan)), "angle");
        assert_eq!(
            refused(check_draft(&[1], FIVE_DEGREES, nan, nan, nan)),
            "point"
        );
        assert_eq!(
            refused(check_draft(&[1], FIVE_DEGREES, [0.0; 3], nan, nan)),
            "normal"
        );
        assert_eq!(
            refused(check_draft(&[1], FIVE_DEGREES, [0.0; 3], UP, nan)),
            "pull"
        );
    }

    fn counts(faces: u32, edges: u32, vertices: u32, solids: u32) -> ElementCounts {
        ElementCounts {
            faces,
            edges,
            vertices,
            solids,
        }
    }

    #[test]
    fn a_draft_is_refused_before_occt_in_the_kernels_order() {
        let none = LooseElements::default();
        let cube = counts(6, 12, 8, 1);
        assert_eq!(draft_refusal(cube, none, &[1, 2, 3, 4]), None);
        assert_eq!(
            draft_refusal(cube, none, &[1, 2, 3, 4, 5, 6]),
            None,
            "the last face"
        );
        assert_eq!(
            draft_refusal(counts(12, 24, 16, 2), none, &[99]),
            Some(Refusal::NotOneSolid {
                operation: Operation::Draft,
                solids: 2,
                loose: none
            }),
            "two solids, before the face"
        );
        assert_eq!(
            draft_refusal(counts(1, 4, 4, 0), none, &[1]),
            Some(Refusal::NotOneSolid {
                operation: Operation::Draft,
                solids: 0,
                loose: none
            }),
            "a face alone"
        );
        for loose in [
            LooseElements {
                faces: 1,
                edges: 0,
                vertices: 0,
            },
            LooseElements {
                faces: 0,
                edges: 1,
                vertices: 0,
            },
            LooseElements {
                faces: 0,
                edges: 0,
                vertices: 1,
            },
        ] {
            assert_eq!(
                draft_refusal(counts(6, 13, 9, 1), loose, &[1]),
                Some(Refusal::NotOneSolid {
                    operation: Operation::Draft,
                    solids: 1,
                    loose
                }),
                "{loose:?}"
            );
        }
        for face in [0, 7] {
            assert_eq!(
                draft_refusal(cube, none, &[3, face, 9]),
                Some(Refusal::ElementMissing {
                    parameter: "faces".to_owned(),
                    element: ElementRef::face(face),
                    count: 6
                }),
                "the first face missing, {face}"
            );
        }
    }

    #[test]
    fn every_status_reads_back_from_its_number() {
        let named = [
            "NoError",
            "FaceRecomputation",
            "EdgeRecomputation",
            "VertexRecomputation",
        ];
        for (code, name) in (0u32..).zip(named) {
            assert_eq!(DraftStatus::from_code(code).name(), name);
        }
        assert_eq!(DraftStatus::from_code(4), DraftStatus::Other { code: 4 });
        assert_eq!(
            DraftStatus::from_code(999),
            DraftStatus::Other { code: 999 }
        );
        assert_eq!(DraftStatus::from_code(1004), DraftStatus::Other { code: 4 });
        // 1000 itself: OCCT's code 0 of a status the bridge doesn't know, not code 1000.
        assert_eq!(DraftStatus::from_code(1000), DraftStatus::Other { code: 0 });
        assert_eq!(
            DraftStatus::from_code(1004).name(),
            "error 4, unknown to Silico"
        );
    }

    fn kept(n: u32) -> ElementFate {
        ElementFate {
            kept: Some(n),
            ..ElementFate::default()
        }
    }

    fn modified(kind: ElementKind, n: u32) -> ElementFate {
        ElementFate {
            modified: vec![Reported {
                element: ElementRef { kind, index: n },
                position: 1,
            }],
            ..ElementFate::default()
        }
    }

    /// A box's history as a draft reports it: its four sides (faces 1 to 4) modified into
    /// themselves, its top and bottom kept, every edge and vertex modified into itself.
    fn drafted_box() -> History {
        let fates = |kind: ElementKind, n: u32, kept_ones: &[u32]| -> Vec<ElementFate> {
            (1..=n)
                .map(|i| {
                    if kept_ones.contains(&i) {
                        kept(i)
                    } else {
                        modified(kind, i)
                    }
                })
                .collect()
        };
        History {
            inputs: vec![InputHistory {
                faces: fates(ElementKind::Face, 6, &[5, 6]),
                edges: fates(ElementKind::Edge, 12, &[]),
                vertices: fates(ElementKind::Vertex, 8, &[]),
            }],
            result: counts(6, 12, 8, 1),
            ends: Ends::default(),
            topology: Topology::default(),
            cells: Vec::new(),
        }
    }

    fn fates(history: &mut History, kind: ElementKind) -> &mut Vec<ElementFate> {
        let input = &mut history.inputs[0];
        match kind {
            ElementKind::Face => &mut input.faces,
            ElementKind::Edge => &mut input.edges,
            _ => &mut input.vertices,
        }
    }

    #[test]
    fn a_one_to_one_history_has_no_fault_and_a_permutation_is_one_to_one() {
        assert_eq!(drafted_box().draft_fault(), None);
        let mut swapped = drafted_box();
        let faces = fates(&mut swapped, ElementKind::Face);
        faces[0] = modified(ElementKind::Face, 2);
        faces[1] = modified(ElementKind::Face, 1);
        assert_eq!(swapped.draft_fault(), None);
        // No history at all is no draft's: nothing to judge.
        assert_eq!(History::default().draft_fault(), None);
    }

    #[test]
    fn an_element_without_an_image_or_with_two_is_named_for_each_kind() {
        for (kind, at) in [
            (ElementKind::Face, 3),
            (ElementKind::Edge, 7),
            (ElementKind::Vertex, 8),
        ] {
            let element = ElementRef { kind, index: at };
            let mut none = drafted_box();
            fates(&mut none, kind)[at as usize - 1] = ElementFate::default();
            assert_eq!(
                none.draft_fault(),
                Some(ImageFault::NotOneImage { element, images: 0 }),
                "{kind:?}: none"
            );
            let mut two = drafted_box();
            let fate = &mut fates(&mut two, kind)[at as usize - 1];
            fate.kept = Some(at);
            assert_eq!(
                two.draft_fault(),
                Some(ImageFault::NotOneImage { element, images: 2 }),
                "{kind:?}: kept and modified"
            );
            let mut split = drafted_box();
            let fate = &mut fates(&mut split, kind)[at as usize - 1];
            fate.modified.push(Reported {
                element: ElementRef { kind, index: 1 },
                position: 2,
            });
            assert_eq!(
                split.draft_fault(),
                Some(ImageFault::NotOneImage { element, images: 2 }),
                "{kind:?}: modified into two"
            );
        }
    }

    #[test]
    fn two_elements_sharing_an_image_are_named_for_each_kind() {
        for (kind, at) in [
            (ElementKind::Face, 6),
            (ElementKind::Edge, 12),
            (ElementKind::Vertex, 2),
        ] {
            // Element `at` takes element 1's image; nothing is the image of `at`'s own.
            let mut shared = drafted_box();
            fates(&mut shared, kind)[at as usize - 1] = modified(kind, 1);
            assert_eq!(
                shared.draft_fault(),
                Some(ImageFault::Shared {
                    element: ElementRef { kind, index: at },
                    other: 1,
                    image: 1
                }),
                "{kind:?}"
            );
        }
    }

    #[test]
    fn a_result_element_no_input_maps_to_is_named_for_each_kind() {
        for (kind, extra) in [
            (ElementKind::Face, 7),
            (ElementKind::Edge, 13),
            (ElementKind::Vertex, 9),
        ] {
            let mut more = drafted_box();
            match kind {
                ElementKind::Face => more.result.faces = extra,
                ElementKind::Edge => more.result.edges = extra,
                _ => more.result.vertices = extra,
            }
            assert_eq!(
                more.draft_fault(),
                Some(ImageFault::Unimaged {
                    element: ElementRef { kind, index: extra }
                }),
                "{kind:?}"
            );
        }
        // The first unimaged, where an image lands past the others: Face 4 into Face 7, and
        // the result's Face 4 then the image of none.
        let mut moved = drafted_box();
        moved.result.faces = 7;
        fates(&mut moved, ElementKind::Face)[3] = modified(ElementKind::Face, 7);
        assert_eq!(
            moved.draft_fault(),
            Some(ImageFault::Unimaged {
                element: ElementRef::face(4)
            })
        );
    }

    #[test]
    fn a_generated_element_is_a_fault_and_faces_are_judged_before_edges() {
        let mut generated = drafted_box();
        fates(&mut generated, ElementKind::Edge)[1].generated = vec![Reported {
            element: ElementRef::face(1),
            position: 1,
        }];
        assert_eq!(
            generated.draft_fault(),
            Some(ImageFault::Generated {
                element: ElementRef::edge(2)
            })
        );
        // A face's fault is found before an edge's earlier in the lists.
        fates(&mut generated, ElementKind::Face)[5] = ElementFate::default();
        assert_eq!(
            generated.draft_fault(),
            Some(ImageFault::NotOneImage {
                element: ElementRef::face(6),
                images: 0
            })
        );
    }

    #[test]
    fn a_fault_is_worded_naming_the_inputs_elements() {
        let name = |e: ElementRef| format!("<{e}>");
        assert_eq!(
            ImageFault::NotOneImage {
                element: ElementRef::face(3),
                images: 0
            }
            .words(&name),
            "<Face3> has no image in the result"
        );
        assert_eq!(
            ImageFault::NotOneImage {
                element: ElementRef::edge(3),
                images: 2
            }
            .words(&name),
            "<Edge3> has 2 images in the result"
        );
        assert_eq!(
            ImageFault::Shared {
                element: ElementRef::edge(5),
                other: 2,
                image: 4
            }
            .words(&name),
            "<Edge2> and <Edge5> have one image in the result, its edge 4"
        );
        assert_eq!(
            ImageFault::Unimaged {
                element: ElementRef::face(7)
            }
            .words(&name),
            "the result's face 7 is the image of no element of the solid"
        );
        assert_eq!(
            ImageFault::Generated {
                element: ElementRef::edge(1)
            }
            .words(&name),
            "<Edge1> generated an element, where a draft only modifies"
        );
        assert_eq!(
            ImageFault::Unimaged {
                element: ElementRef::face(7)
            }
            .input_elements(),
            Vec::new()
        );
        assert_eq!(
            ImageFault::Generated {
                element: ElementRef::edge(1)
            }
            .input_elements(),
            vec![ElementRef::edge(1)]
        );
        assert_eq!(
            ImageFault::Shared {
                element: ElementRef::face(5),
                other: 2,
                image: 2
            }
            .input_elements(),
            vec![ElementRef::face(2), ElementRef::face(5)]
        );
    }

    fn drafted(drafted: Vec<u32>) -> DraftedData {
        DraftedData {
            built: BuiltData {
                shape: ShapeData::unchecked(crate::Blob::inline(Vec::new())),
                history: drafted_box(),
            },
            drafted,
        }
    }

    #[test]
    fn the_drafted_faces_are_in_order_and_the_inputs() {
        assert_eq!(drafted(vec![1, 2, 3, 4]).fault(), None);
        assert_eq!(
            drafted(Vec::new()).fault(),
            None,
            "nothing drafted is a fact"
        );
        // The input's last face, drafted where the history modifies it.
        let mut last = drafted(vec![6]);
        fates(&mut last.built.history, ElementKind::Face)[5] = modified(ElementKind::Face, 6);
        assert_eq!(last.fault(), None);
        // Out of order or repeated, and a face the box, of 6 faces, hasn't: each in its words.
        let order = "the drafted faces aren't in increasing order, or repeat one";
        let hasnt = |face: u32| {
            format!("the drafted faces name face {face}, which the input, of 6 faces, hasn't")
        };
        for (bad, words) in [
            (vec![2, 1], order.to_owned()),
            (vec![1, 1], order.to_owned()),
            (vec![0], hasnt(0)),
            (vec![7], hasnt(7)),
            (vec![1, 7], hasnt(7)),
            // Both: the order is checked first.
            (vec![7, 1], order.to_owned()),
        ] {
            assert_eq!(drafted(bad.clone()).fault(), Some(words), "{bad:?}");
        }
        // The top, face 6, which the history keeps as it was: no drafted face.
        assert_eq!(
            drafted(vec![1, 6]).fault().as_deref(),
            Some(
                "the drafted faces name face 6, which the history doesn't modify: a face drafted is a new face"
            )
        );
        let mut broken = drafted(vec![1]);
        fates(&mut broken.built.history, ElementKind::Face)[0] = ElementFate::default();
        assert_eq!(
            broken.fault().as_deref(),
            Some("Face1 has no image in the result")
        );
    }
}
