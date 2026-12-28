//! A sketch as both apps draw and fit it, with nothing of a toolkit's: its geometry
//! ([`geometry`]) and its box ([`bounds`]). The rest of the egui app's sketch overlay moves here
//! as sketch mode is ported (docs/design/gpui-port.md, section 8).

pub mod bounds;
pub mod geometry;
