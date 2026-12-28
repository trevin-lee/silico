//! What Silico's two apps share while the port to GPUI runs (docs/design/gpui-port.md,
//! sections 5 and 8): the egui app's logic that isn't egui's, moved out of `silico-app` so
//! the GPUI app (`silico-app-gpui`) reads the same values and says the same words. Nothing
//! here links a toolkit: colours are plain sRGB bytes, which each app turns into its own
//! colour type. Beside them, what an app keeps between runs (the side panes' widths,
//! `pane_widths`, in the app-data folder, `app_data`) and what a document's path says
//! (`files`), who to ask for a frame (`wake`), the viewport's camera controls (`navigate`), how a
//! view eases to another (`transition`), and the camera they move, with the views asked of it
//! (`view_camera`), what's drawn over the viewport (the ViewCube, `view_cube`, the triad and the
//! view label, `triad`, and the navigation bar's tools, `navigation_bar`), the icons (`icons`), an
//! element's own read (`element`), and a sketch's geometry and box (`sketch`). The rest of
//! `silico-app`'s shared logic moves here as each pane is ported.

pub mod app_data;
pub mod element;
pub mod files;
pub mod icons;
pub mod navigate;
pub mod navigation_bar;
pub mod pane_widths;
pub mod sketch;
pub mod theme;
pub mod timeline;
pub mod transition;
pub mod triad;
pub mod view_camera;
pub mod view_cube;
pub mod wake;
pub mod words;
