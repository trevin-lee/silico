//! What Silico's two apps share while the port to GPUI runs (docs/design/gpui-port.md,
//! sections 5 and 8): the egui app's logic that isn't egui's, moved out of `silico-app` so
//! the GPUI app (`silico-app-gpui`) reads the same values and says the same words. Nothing
//! here links a toolkit: colours are plain sRGB bytes, which each app turns into its own
//! colour type. Beside them, what an app keeps between runs (the side panes' widths,
//! `pane_widths`, in the app-data folder, `app_data`) and what a document's path says
//! (`files`), who to ask for a frame (`wake`), and the viewport's camera controls (`navigate`)
//! and how a view eases to another (`transition`). The rest of `silico-app`'s shared logic moves
//! here as each pane is ported.

pub mod app_data;
pub mod files;
pub mod navigate;
pub mod pane_widths;
pub mod theme;
pub mod timeline;
pub mod transition;
pub mod wake;
pub mod words;
