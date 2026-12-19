//! What a shell's rebuild says when its solid can't be hollowed (docs/ports/shell.md, §7,
//! *The rebuild's refusals*): the kernel's thick-solid refusals, worded as the shell's, its
//! faces named as the document names them.
//!
//! The kernel's thick solid (M6.9) refuses as data, naming its faces by number; the shell's
//! step words each refusal, naming the faces by their names in the base feature's solid,
//! whose element map the step found its removed faces in. The words are kept with the step's
//! result, by its key, which holds the base's naming key but not the shell's own ID, so they
//! say "the shell", never its ID: the error's `feature` names it when it's reported (a shell
//! removed and added again under another ID takes the kept words, which must still be true).

use silico_protocol::{
    ElementRef, Failure, OffsetStatus, REACHES_OUTSIDE, Refusal, format_number, format_significant,
};

use crate::document::{FeatureId, ShellDirection};
use crate::naming::ElementMap;
use crate::references::cut_short;
use crate::{Error, ErrorCode};

/// What a shell's OCCT offset that stopped, or threw, suggests: OCCT names no face, and it
/// stops where a wall is as thick as a fillet's radius or more (a face's offset collapsing),
/// or wider than a face, and where it's a nanometre or so thin, the gate's least
/// (docs/ports/shell.md, §2; break-it found a thinner wall suggested to one of 1 nm), so it
/// says another thickness, either way.
pub(crate) const STOPPED: &str = "try another thickness, or remove fewer faces: a wall as thick as, or thicker than, a fillet's radius, or than a face is wide, can't be offset, nor can one a few nanometres thin";

/// What a shell whose step hung suggests, beside asking again: the one hang probed, the
/// intersection join at exactly a fillet's radius, which OCCT never returns from
/// (docs/ports/shell.md, §2).
pub(crate) const HUNG: &str = "check with fresh (silico check --fresh) to ask the kernel again; if the shell hangs again, try the arc join, or a thickness other than a fillet's radius";

/// The shell being worded for: its base feature (whose solid it hollows), its thickness as
/// the kernel takes it (negative into the solid: its side is its sign), and its base's element
/// map, which names the faces the kernel numbers.
pub(crate) struct Shell<'a> {
    pub(crate) base: &'a FeatureId,
    pub(crate) thickness: f64,
    pub(crate) map: &'a ElementMap,
}

impl Shell<'_> {
    /// Its side: inside the solid where the kernel's thickness is negative.
    fn direction(&self) -> ShellDirection {
        if self.thickness < 0.0 {
            ShellDirection::Inside
        } else {
            ShellDirection::Outside
        }
    }

    /// Face `n` of the base's solid by its name, or by its number where the map has none,
    /// cut short as an error shows a name (`references::cut_short`).
    fn face(&self, n: u32) -> String {
        let element = ElementRef::face(n);
        self.map.name(element).map_or_else(
            || element.to_string(),
            |name| cut_short(crate::document::ElementName::from(&*name).as_str()),
        )
    }

    /// `error`, the kernel's refusal of the shell's thick solid, worded as the shell's: the
    /// refusals a document can come to (docs/ports/shell.md, §7), each with its code,
    /// parameter, and elements. Any other error (a crash, a hang, a refusal the gate rules
    /// out) is the kernel's, as it said it.
    pub(crate) fn refused(&self, error: Error) -> Error {
        let Some(("ThickSolid", failure)) = error.worker_failure() else {
            return error;
        };
        let failure: Failure = failure.clone();
        let base = self.base;
        match &failure.refusal {
            Refusal::EveryFaceRemoved { faces } => Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "the shell removes every face of {base}'s solid ({faces}), leaving none to make a wall of"
                ),
            )
            .with_parameter("faces")
            .with_suggestion("keep at least one face of the solid"),
            Refusal::NotOneSolid { solids, loose, .. } => {
                let what = if loose.any() {
                    format!("{solids} solids and elements in none")
                } else {
                    format!("{solids} solids")
                };
                Error::new(
                    ErrorCode::InvalidInput,
                    format!(
                        "the shell hollows one solid, and {base}'s result is {what}"
                    ),
                )
                .with_parameter("base")
                .with_suggestion(
                    "shell a feature whose result is one solid: join the solids first, or shell each before they meet",
                )
            }
            Refusal::OffsetNotDone { status } => Error::new(
                ErrorCode::KernelFailed,
                format!(
                    "the kernel couldn't shell {base}'s solid: OCCT's offset stopped ({})",
                    status.name()
                ),
            )
            .with_suggestion(match status {
                OffsetStatus::NotConnectedShell
                | OffsetStatus::C0Geometry
                | OffsetStatus::BadNormalsOnGeometry
                | OffsetStatus::MixedConnectivity => failure
                    .refusal
                    .describe(failure.cause.as_deref(), &|e| e.to_string())
                    .suggestion
                    .unwrap_or_else(|| STOPPED.to_owned()),
                _ => STOPPED.to_owned(),
            }),
            Refusal::Occt { .. } => {
                let worded = Error::new(
                    ErrorCode::KernelFailed,
                    format!("the kernel couldn't shell {base}'s solid: OCCT failed"),
                )
                .with_suggestion(STOPPED);
                match &failure.cause {
                    Some(cause) => worded.with_cause(cause.clone()),
                    None => worded,
                }
            }
            Refusal::NothingOffset => Error::new(
                ErrorCode::KernelFailed,
                format!(
                    "the shell offsets no face of {base}'s solid: OCCT gave it back unchanged"
                ),
            )
            .with_suggestion(
                "make the wall thinner than half the solid's least width; if a removed face is a blind hole's floor, try the arc join",
            ),
            Refusal::OffsetsOff { offsets, .. } => {
                let side = self.direction();
                let lies: Vec<String> = offsets
                    .iter()
                    .map(|off| {
                        let face = self.face(off.face);
                        match off.distance.is_finite() {
                            // To the nanometre, the document's resolution.
                            true => format!(
                                "{face} (its offset lies {} mm from it)",
                                format_number((off.distance * 1e6).round() / 1e6)
                            ),
                            false => format!("{face} (its offset couldn't be measured against it)"),
                        }
                    })
                    .collect();
                let other = match side {
                    ShellDirection::Inside => ShellDirection::Outside,
                    ShellDirection::Outside => ShellDirection::Inside,
                };
                Error::new(
                    ErrorCode::KernelFailed,
                    format!(
                        "the shell can't make a wall {} mm thick {} {}: the thickness passes the face's curvature",
                        format_number(self.thickness.abs()),
                        side.as_str(),
                        crate::error::listed(&lies)
                    ),
                )
                .with_parameter("thickness")
                .with_elements(offsets.iter().map(|off| self.face(off.face)))
                .with_suggestion(format!(
                    "make the wall thinner than the face's smallest radius of curvature on the side it's thickened to, or set direction to {}",
                    other.as_str()
                ))
            }
            Refusal::ReachesOutside { distance } => Error::new(
                ErrorCode::InvalidResult,
                format!(
                    "the shell of {base}'s solid reaches {} mm outside it: the wall is thicker than a floor or flange on a removed face",
                    format_significant(*distance)
                ),
            )
            .with_parameter("thickness")
            .with_suggestion(REACHES_OUTSIDE),
            Refusal::ResultInvalid { .. } => Error::new(
                ErrorCode::InvalidResult,
                format!("the kernel's shell of {base}'s solid isn't a valid solid"),
            )
            .with_cause(
                failure
                    .refusal
                    .describe(failure.cause.as_deref(), &|e| e.to_string())
                    .message,
            )
            .with_suggestion(
                "try another thickness or join: a wall as thick as half the solid's width, or thinner than the kernel's precision, isn't a solid",
            ),
            // A face missing, or a value the gate takes but the kernel doesn't: the step
            // found the faces in the base's map, and the gate held the values to the
            // kernel's rules, so the kernel's words stand.
            _ => error,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use silico_protocol::{FaceOffset, LooseElements, Operation as OcctOperation, Primitive};

    fn id(text: &str) -> FeatureId {
        FeatureId::new(text).unwrap()
    }

    /// The base's map: a box's, so its faces are named `bbbbbbbb.box.FaceN`.
    fn map() -> ElementMap {
        ElementMap::primitive(
            id("bbbbbbbb"),
            &Primitive::Box {
                dx: 20.0,
                dy: 20.0,
                dz: 20.0,
            },
        )
    }

    /// `refusal`, said by the kernel for its thick solid (with OCCT's `cause`, if any),
    /// worded for a shell of `bbbbbbbb`, 6 mm `direction`.
    fn worded(refusal: Refusal, cause: Option<&str>, direction: ShellDirection) -> Error {
        let map = map();
        let base = id("bbbbbbbb");
        let shell = Shell {
            base: &base,
            thickness: match direction {
                ShellDirection::Inside => -6.0,
                ShellDirection::Outside => 6.0,
            },
            map: &map,
        };
        let failure = Failure {
            refusal,
            cause: cause.map(str::to_owned),
        };
        shell.refused(crate::worker::failure_error("ThickSolid", failure))
    }

    #[track_caller]
    fn said(
        error: &Error,
        code: ErrorCode,
        message: &str,
        parameter: Option<&str>,
        elements: &[&str],
        suggestion: &str,
    ) {
        assert_eq!(error.code(), code, "{error:?}");
        // Its feature is said where it's reported, not in the words kept by the step's key.
        assert_eq!(error.feature(), None, "{error:?}");
        assert_eq!(error.message(), message);
        assert_eq!(error.parameter(), parameter, "{error:?}");
        assert_eq!(error.elements(), elements, "{error:?}");
        assert_eq!(error.elements_total(), elements.len() as u64);
        assert_eq!(error.suggestion(), Some(suggestion));
    }

    #[test]
    fn a_wall_reaching_outside_its_base_is_the_shells_invalid_result() {
        // docs/ports/shell.md, §7, #735: a cup's 1 mm floor shelled 4 inward, 3 below it.
        said(
            &worded(
                Refusal::ReachesOutside {
                    distance: 3.000_000_1,
                },
                None,
                ShellDirection::Inside,
            ),
            ErrorCode::InvalidResult,
            "the shell of bbbbbbbb's solid reaches 3 mm outside it: the wall is thicker than a floor or flange on a removed face",
            Some("thickness"),
            &[],
            "make the wall thinner than the thinnest floor or flange the removed face bounds",
        );
        said(
            &worded(
                Refusal::ReachesOutside {
                    distance: 0.123_456_789,
                },
                None,
                ShellDirection::Inside,
            ),
            ErrorCode::InvalidResult,
            "the shell of bbbbbbbb's solid reaches 0.123457 mm outside it: the wall is thicker than a floor or flange on a removed face",
            Some("thickness"),
            &[],
            "make the wall thinner than the thinnest floor or flange the removed face bounds",
        );
        said(
            &worded(
                Refusal::ReachesOutside { distance: 2.3e-7 },
                None,
                ShellDirection::Inside,
            ),
            ErrorCode::InvalidResult,
            "the shell of bbbbbbbb's solid reaches 2.3e-7 mm outside it: the wall is thicker than a floor or flange on a removed face",
            Some("thickness"),
            &[],
            "make the wall thinner than the thinnest floor or flange the removed face bounds",
        );
    }

    #[test]
    fn an_offset_off_its_face_is_the_shells_naming_the_face_and_the_other_side() {
        // docs/ports/shell.md, §7: the cylinder at 6 inward, its side's offset 4 from it.
        let off = Refusal::OffsetsOff {
            offsets: vec![FaceOffset {
                face: 3,
                distance: 4.000_000_000_3,
            }],
            thickness: 6.0,
        };
        said(
            &worded(off.clone(), None, ShellDirection::Inside),
            ErrorCode::KernelFailed,
            "the shell can't make a wall 6 mm thick inside bbbbbbbb.box.Face3 (its offset lies 4 mm from it): the thickness passes the face's curvature",
            Some("thickness"),
            &["bbbbbbbb.box.Face3"],
            "make the wall thinner than the face's smallest radius of curvature on the side it's thickened to, or set direction to outside",
        );
        said(
            &worded(off, None, ShellDirection::Outside),
            ErrorCode::KernelFailed,
            "the shell can't make a wall 6 mm thick outside bbbbbbbb.box.Face3 (its offset lies 4 mm from it): the thickness passes the face's curvature",
            Some("thickness"),
            &["bbbbbbbb.box.Face3"],
            "make the wall thinner than the face's smallest radius of curvature on the side it's thickened to, or set direction to inside",
        );
        // Every face off, each named, one not measured said so; a face the map hasn't
        // (none here: a box has six) by its number.
        let two = Refusal::OffsetsOff {
            offsets: vec![
                FaceOffset {
                    face: 1,
                    distance: 1.5,
                },
                FaceOffset {
                    face: 9,
                    distance: f64::NAN,
                },
            ],
            thickness: 6.0,
        };
        said(
            &worded(two, None, ShellDirection::Inside),
            ErrorCode::KernelFailed,
            "the shell can't make a wall 6 mm thick inside bbbbbbbb.box.Face1 (its offset lies 1.5 mm from it) and Face9 (its offset couldn't be measured against it): the thickness passes the face's curvature",
            Some("thickness"),
            &["bbbbbbbb.box.Face1", "Face9"],
            "make the wall thinner than the face's smallest radius of curvature on the side it's thickened to, or set direction to outside",
        );
    }

    #[test]
    fn each_refusal_of_the_kernels_is_the_shells_with_its_code_parameter_and_elements() {
        let inside = ShellDirection::Inside;
        said(
            &worded(Refusal::NothingOffset, None, inside),
            ErrorCode::KernelFailed,
            "the shell offsets no face of bbbbbbbb's solid: OCCT gave it back unchanged",
            None,
            &[],
            "make the wall thinner than half the solid's least width; if a removed face is a blind hole's floor, try the arc join",
        );
        said(
            &worded(Refusal::EveryFaceRemoved { faces: 6 }, None, inside),
            ErrorCode::InvalidInput,
            "the shell removes every face of bbbbbbbb's solid (6), leaving none to make a wall of",
            Some("faces"),
            &[],
            "keep at least one face of the solid",
        );
        for (loose, what) in [
            (LooseElements::default(), "2 solids"),
            (
                LooseElements {
                    faces: 1,
                    edges: 0,
                    vertices: 0,
                },
                "2 solids and elements in none",
            ),
        ] {
            said(
                &worded(
                    Refusal::NotOneSolid {
                        operation: OcctOperation::ThickSolid,
                        solids: 2,
                        loose,
                    },
                    None,
                    inside,
                ),
                ErrorCode::InvalidInput,
                &format!("the shell hollows one solid, and bbbbbbbb's result is {what}"),
                Some("base"),
                &[],
                "shell a feature whose result is one solid: join the solids first, or shell each before they meet",
            );
        }
        // OCCT stopped: its status said, and what to try, which names a fillet's radius
        // where the status says nothing of its own.
        for status in [
            OffsetStatus::UnknownError,
            OffsetStatus::NoError,
            OffsetStatus::CannotTrimEdges,
        ] {
            said(
                &worded(Refusal::OffsetNotDone { status }, None, inside),
                ErrorCode::KernelFailed,
                &format!(
                    "the kernel couldn't shell bbbbbbbb's solid: OCCT's offset stopped ({})",
                    status.name()
                ),
                None,
                &[],
                STOPPED,
            );
        }
        said(
            &worded(
                Refusal::OffsetNotDone {
                    status: OffsetStatus::NotConnectedShell,
                },
                None,
                inside,
            ),
            ErrorCode::KernelFailed,
            "the kernel couldn't shell bbbbbbbb's solid: OCCT's offset stopped (NotConnectedShell)",
            None,
            &[],
            "the faces left aren't connected to each other: remove fewer faces",
        );
        // OCCT threw: its words the cause.
        let threw = worded(
            Refusal::Occt {
                operation: OcctOperation::ThickSolid,
                edges: Vec::new(),
            },
            Some("Standard_ConstructionError"),
            inside,
        );
        said(
            &threw,
            ErrorCode::KernelFailed,
            "the kernel couldn't shell bbbbbbbb's solid: OCCT failed",
            None,
            &[],
            STOPPED,
        );
        assert_eq!(threw.cause(), Some("Standard_ConstructionError"));
        let invalid = worded(
            Refusal::ResultInvalid {
                operation: OcctOperation::ThickSolid,
                edges: Vec::new(),
            },
            None,
            inside,
        );
        said(
            &invalid,
            ErrorCode::InvalidResult,
            "the kernel's shell of bbbbbbbb's solid isn't a valid solid",
            None,
            &[],
            "try another thickness or join: a wall as thick as half the solid's width, or thinner than the kernel's precision, isn't a solid",
        );
        assert!(
            invalid.cause().is_some_and(|c| !c.is_empty()),
            "{invalid:?}"
        );
    }

    #[test]
    fn an_error_that_isnt_the_kernels_thick_solid_refusal_is_as_it_came() {
        let map = map();
        let base = id("bbbbbbbb");
        let shell = Shell {
            base: &base,
            thickness: -2.0,
            map: &map,
        };
        let timeout = Error::new(ErrorCode::WorkerTimeout, "the kernel worker timed out");
        assert_eq!(shell.refused(timeout.clone()), timeout);
        // Another operation's refusal, though it's an offset's words.
        let other = crate::worker::failure_error("Fillet", Failure::new(Refusal::NothingOffset));
        assert_eq!(shell.refused(other.clone()), other);
        // A face missing: the step found every face in the map, so the kernel's words stand.
        let missing = crate::worker::failure_error(
            "ThickSolid",
            Failure::new(Refusal::ElementMissing {
                parameter: "faces".to_owned(),
                element: ElementRef::face(9),
                count: 6,
            }),
        );
        assert_eq!(shell.refused(missing.clone()), missing);
    }
}
