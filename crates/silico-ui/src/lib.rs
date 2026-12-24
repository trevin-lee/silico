//! What Silico's two apps share while the port to GPUI runs (docs/design/gpui-port.md,
//! sections 5 and 8): the egui app's logic that isn't egui's, moved out of `silico-app` so
//! the GPUI app (`silico-app-gpui`) reads the same values and says the same words. Nothing
//! here links a toolkit: colours are plain sRGB bytes, which each app turns into its own
//! colour type. The rest of `silico-app`'s shared logic moves here as each pane is ported.

pub mod navigate;
pub mod theme;
pub mod timeline;
pub mod transition;
pub mod words;
