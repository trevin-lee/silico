//! What a construction plane's rebuild says (docs/ports/construction-planes.md).
//!
//! A plane is read, written, and checked by the gate, and what names it by ID waits on it, but
//! placing it (its normal and its distance from the origin, from its method's references) is
//! the next step's (Planes 2). Until then a plane's rebuild is refused, naming it, so a sketch
//! on it and a mirror about it are blocked on it rather than built somewhere else.

use crate::document::FeatureId;
use crate::{Error, ErrorCode};

/// The refusal of `plane`'s placing, said for the feature whose `parameter` names it (the
/// plane's own `method`, or a mirror's `plane`): this Silico reads and checks planes but
/// doesn't place them yet. The caller names the feature.
pub(crate) fn not_placed(plane: &FeatureId, parameter: &str) -> Error {
    Error::new(
        ErrorCode::InvalidInput,
        format!(
            "plane {} isn't placed: this version of Silico reads and checks construction planes but doesn't place them yet",
            plane.as_str()
        ),
    )
    .with_parameter(parameter)
    .with_suggestion(
        "sketch on an origin plane or a planar face, or mirror about one, until planes are placed",
    )
}
