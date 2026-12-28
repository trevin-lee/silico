//! The viewport's navigation bar (docs/design/m5.0-app.md, section 8; docs/ux/fusion.md,
//! *ViewCube and Navigation Bar*; the prototype's `.nav-bar`, app.js's `renderCanvasUI`): its
//! tools, as both apps have them. The words of its other buttons are [`crate::words`]'s, and how it
//! looks is [`crate::theme`]'s.

use crate::icons::Icon;
use crate::navigate::Navigation;

/// What the pointer does, in words, and whether Shift is held as it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gesture {
    pub shift: bool,
    pub pointer: &'static str,
}

/// A tool of the bar's: a primary drag in the viewport is its navigation while it's chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tool {
    pub navigation: Navigation,
    pub icon: Icon,
    /// Its name: its tooltip's title (`data-tip`), and what a screen reader finds it by.
    pub word: &'static str,
    /// What navigates so with no tool chosen (`data-tipk`), in its tooltip as a key would be.
    pub gesture: Gesture,
    /// What its tooltip says under its name (`data-tipd`).
    pub does: Option<&'static str>,
}

/// Orbit. Its tooltip leaves out the prototype's last sentence ("Alt-drag also orbits in this
/// prototype"), which the apps don't do.
pub const ORBIT: Tool = Tool {
    navigation: Navigation::Orbit,
    icon: Icon::Orbit,
    word: "Orbit",
    gesture: Gesture {
        shift: true,
        pointer: "Middle-drag",
    },
    does: Some("Or click here, then drag with the left button. Esc returns to Select."),
};
pub const PAN: Tool = Tool {
    navigation: Navigation::Pan,
    icon: Icon::Pan,
    word: "Pan",
    gesture: Gesture {
        shift: false,
        pointer: "Middle-drag",
    },
    does: None,
};
pub const ZOOM: Tool = Tool {
    navigation: Navigation::Zoom,
    icon: Icon::Zoom,
    word: "Zoom",
    gesture: Gesture {
        shift: false,
        pointer: "Wheel",
    },
    does: Some("The wheel zooms toward the pointer"),
};

/// The bar's tools, in its order.
pub const TOOLS: [Tool; 3] = [ORBIT, PAN, ZOOM];
