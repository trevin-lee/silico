//! What a shell's rebuild says when its solid can't be hollowed (docs/ports/shell.md, §7,
//! *The rebuild's refusals*): the kernel's thick-solid refusals, worded as the shell's, its
//! faces named as the document names them.
//!
//! The kernel's thick solid (M6.9) refuses as data, naming its faces by number; the shell's
//! step words each refusal for the feature that asked, naming the faces by their names in the
//! base feature's solid, whose element map the step found its removed faces in.

use silico_protocol::{ElementRef, Failure, OffsetStatus, Refusal, format_number};

use crate::document::{FeatureId, ShellDirection};
use crate::naming::ElementMap;
use crate::{Error, ErrorCode};

/// What a shell's OCCT offset that stopped, or threw, suggests: OCCT names no face, and it
/// stops where a wall is as thick as a fillet's radius or more (a face's offset collapsing),
/// or wider than a face (docs/ports/shell.md, §2).
pub(crate) const STOPPED: &str = "try a thinner wall, or remove fewer faces: a wall as thick as, or thicker than, a fillet's radius, or than a face is wide, can't be offset";

/// What a shell whose step hung suggests, beside asking again: the one hang probed, the
/// intersection join at exactly a fillet's radius, which OCCT never returns from
/// (docs/ports/shell.md, §2).
pub(crate) const HUNG: &str = "check with fresh (silico check --fresh) to ask the kernel again; if the shell hangs again, try the arc join, or a thickness other than a fillet's radius";

/// The shell being worded for: its feature, its base feature (whose solid it hollows), its
/// thickness as the file writes it, its side, and its base's element map, which names the
/// faces the kernel numbers.
pub(crate) struct Shell<'a> {
    pub(crate) feature: &'a FeatureId,
    pub(crate) base: &'a FeatureId,
    pub(crate) thickness: f64,
    pub(crate) direction: ShellDirection,
    pub(crate) map: &'a ElementMap,
}

impl Shell<'_> {
    /// Face `n` of the base's solid by its name, or by its number where the map has none.
    fn face(&self, n: u32) -> String {
        let element = ElementRef::face(n);
        self.map.name(element).map_or_else(
            || element.to_string(),
            |name| {
                crate::document::ElementName::from(&*name)
                    .as_str()
                    .to_owned()
            },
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
        let (feature, base) = (self.feature, self.base);
        let worded = match &failure.refusal {
            Refusal::EveryFaceRemoved { faces } => Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "shell {feature} removes every face of {base}'s solid ({faces}), leaving none to make a wall of"
                ),
            )
            .with_parameter("faces")
            .with_suggestion("keep at least one face of the solid"),
            Refusal::NotOneSolid { solids, loose } => {
                let what = if loose.any() {
                    format!("{solids} solids and elements in none")
                } else {
                    format!("{solids} solids")
                };
                Error::new(
                    ErrorCode::InvalidInput,
                    format!(
                        "shell {feature} hollows one solid, and {base}'s result is {what}"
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
                    "shell {feature} offsets no face of {base}'s solid: OCCT gave it back unchanged"
                ),
            )
            .with_suggestion(
                "make the wall thinner than half the solid's least width; if a removed face is a blind hole's floor, try the arc join",
            ),
            Refusal::OffsetsOff { offsets, .. } => {
                let side = match self.direction {
                    ShellDirection::Inside => "inside",
                    ShellDirection::Outside => "outside",
                };
                let lies: Vec<String> = offsets
                    .iter()
                    .map(|off| {
                        let face = self.face(off.face);
                        match off.distance.is_finite() {
                            // To the nanometre, the document's resolution.
                            true => format!(
                                "{face}, whose offset lies {} mm from it",
                                format_number((off.distance * 1e6).round() / 1e6)
                            ),
                            false => format!("{face}, whose offset couldn't be measured against it"),
                        }
                    })
                    .collect();
                let other = match self.direction {
                    ShellDirection::Inside => "outside",
                    ShellDirection::Outside => "inside",
                };
                Error::new(
                    ErrorCode::KernelFailed,
                    format!(
                        "shell {feature} can't make a wall {} mm thick {side} {}: the thickness passes the face's curvature",
                        format_number(self.thickness),
                        crate::error::listed(&lies)
                    ),
                )
                .with_parameter("thickness")
                .with_elements(offsets.iter().map(|off| self.face(off.face)))
                .with_elements_total(offsets.len() as u64)
                .with_suggestion(format!(
                    "make the wall thinner than the face's smallest radius of curvature on the side it's thickened to, or set direction to {other}"
                ))
            }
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
            _ => return error,
        };
        worded.with_feature(feature.as_str())
    }
}
