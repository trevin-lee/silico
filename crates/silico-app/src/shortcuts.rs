//! The app's one command registry (docs/design/m5-ui/DESIGN.md, *Keyboard*: "the sheet is
//! generated from the same command registry as menus, tooltips and search, so a shortcut is
//! never documented in one place and different in another"; the prototype's `CMD`, in
//! js/app.js): each command the keyboard or the pointer reaches, with its name, its keys,
//! its group, and what it does. The shortcut sheet (`crate::sheet`) lists it, the tooltips
//! and the buttons' key caps name their keys from it, and the app's key handling
//! (`App::keys`) takes its keys from it, so none can differ from another.
//!
//! Orbit, Pan, and Zoom (`Chord::Pointer`) are descriptive only: the viewport takes those
//! gestures itself (`crate::viewport`'s navigation, its Shift and middle button and wheel
//! written there), and nothing here matches them; the sheet lists them as the prototype
//! does.
//!
//! Sketch mode's group, `Sketch` (*while a sketch is open*), comes between Dialogs and Help
//! as the prototype orders them: L line, R rectangle, C circle, A arc, P point, T trim,
//! D Smart Dimension, X construction, and Ctrl+Enter Finish Sketch, each its SKETCH tab's
//! button's (`crate::toolbar`); the app takes them only while a sketch is open. Among them,
//! before Finish Sketch, *Sketch without relations*: Ctrl (⌘ on macOS) held as the pointer
//! acts (`Chord::Held`), descriptive only, as Orbit's is: the sketch tools read it from the
//! pointer's events themselves.
//!
//! Every command of the prototype's `CMD` is here, Measure among them though the app hasn't
//! built it yet (its button and its search row say so), and the toolbar's buttons take
//! their names, lines, and icons from here (`crate::toolbar`), as the prototype's `tbBtn`
//! takes them from `CMD`: no second table. Its Create, Modify, and Inspect groups have no
//! keys, so no column on the sheet, as the prototype's sheet has none for them. Select Other
//! (`Chord::Pointer`'s right click) is descriptive only, as Orbit's is: the canvas's context
//! menu takes the click itself (`crate::select_other`). F5, SolidWorks' key for its filter
//! toolbar, which the app hasn't, isn't here: the app takes it itself and says where the
//! filters are (`App::keys`), as the prototype's F5 is no command of its `CMD` and isn't
//! on its sheet.
//!
//! S opens the command search (`crate::search`), which lists the registry too, each
//! command with its icon, its group, and its keys, and reaches by name those with no keys
//! (Revert to saved, What's wrong, Suppress, the Find commands, and the toolbar's
//! commands), as the prototype's does.

use eframe::egui::{self, Key, KeyboardShortcut, Modifiers, Ui};
use silico_ui::navigation_bar::{self, Gesture};
use silico_ui::words;

use crate::icons::Icon;
use crate::start;

/// A command the registry holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Command {
    New,
    Open,
    Save,
    SaveAs,
    Revert,
    Close,
    Undo,
    Redo,
    Search,
    Rename,
    Delete,
    Suppress,
    FindInBrowser,
    FindInTimeline,
    Rebuild,
    RebuildAll,
    Reload,
    Stop,
    WhatsWrong,
    CreateSketch,
    Pad,
    Pocket,
    Revolve,
    Groove,
    Fillet,
    Chamfer,
    Union,
    Subtract,
    Intersect,
    Measure,
    Fit,
    Home,
    Front,
    Back,
    Left,
    Right,
    Top,
    Bottom,
    Isometric,
    LookAt,
    Orbit,
    Pan,
    Zoom,
    FilterFace,
    FilterEdge,
    FilterVertex,
    ClearSelection,
    SelectOther,
    Hide,
    Ok,
    Cancel,
    Line,
    Rectangle,
    Circle,
    Arc,
    Point,
    Trim,
    Extend,
    Split,
    Dimension,
    Construction,
    NoRelations,
    FinishSketch,
    Shortcuts,
}

/// The registry's groups, in its order: the sheet's (the prototype's `order`), and the
/// toolbar's Create, Modify, and Inspect after Rebuild, where the prototype's `CMD` has them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    File,
    Edit,
    Rebuild,
    Create,
    Modify,
    Inspect,
    View,
    Selection,
    Dialogs,
    Sketch,
    Help,
}

/// The sheet's groups, in its order (the prototype's `order`): every group with a command
/// that has keys. Create, Modify, and Inspect have none, so no column, as the prototype's
/// sheet has none for them.
pub const GROUPS: [Group; 8] = [
    Group::File,
    Group::Edit,
    Group::Rebuild,
    Group::View,
    Group::Selection,
    Group::Dialogs,
    Group::Sketch,
    Group::Help,
];

impl Group {
    /// Its name, as the sheet heads its column (in capitals there).
    pub fn name(self) -> &'static str {
        match self {
            Group::File => "File",
            Group::Edit => "Edit",
            Group::Rebuild => "Rebuild",
            Group::Create => "Create",
            Group::Modify => "Modify",
            Group::Inspect => "Inspect",
            Group::View => "View",
            Group::Selection => "Selection",
            Group::Dialogs => "Dialogs",
            Group::Sketch => "Sketch",
            Group::Help => "Help",
        }
    }

    /// What the sheet says beside its name, if anything (the prototype's `notes`).
    pub fn note(self) -> Option<&'static str> {
        match self {
            Group::Selection => Some("outside sketches"),
            Group::Sketch => Some("while a sketch is open"),
            Group::View => Some("Fusion’s mouse"),
            _ => None,
        }
    }
}

/// One way to reach a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chord {
    /// A key and its modifiers, matched as egui's `consume_shortcut` matches them: an extra
    /// Shift or Alt aside, and the system's repeat of a key held down too.
    Key(KeyboardShortcut),
    /// A key with exactly its modifiers (so Shift+H and Alt+H stay free for other
    /// commands), freshly pressed, never the system's repeat of one held down.
    Exact(KeyboardShortcut),
    /// The pointer's gesture, with its modifiers held: descriptive only, for the sheet. The
    /// viewport takes the gesture itself; [`take`] never matches it.
    Pointer(Modifiers, &'static str),
    /// Modifiers held as the pointer acts, whatever its gesture: descriptive only, for the
    /// sheet, its caps the modifiers' and then `hold` (the prototype's `['Mod', 'hold']`).
    /// It only describes what the sketch tools read themselves, Ctrl as each pointer event
    /// carries it (`modifiers.command`); [`take`] never matches it. Not a [`Chord::Pointer`]:
    /// a modifier held is no gesture of the pointer's.
    Held(Modifiers),
}

/// A command as the registry holds it.
#[derive(Debug, Clone, Copy)]
pub struct Entry {
    pub command: Command,
    /// Its name, as its button, its menu item, and the sheet say it.
    pub label: &'static str,
    pub group: Group,
    /// Every chord that reaches it, the first the one shown (but [`Entry::elsewhere`]).
    pub keys: &'static [Chord],
    /// Off macOS, the chord shown in place of the first, if another is (Redo's Ctrl+Y,
    /// where Shift+Command+Z is macOS's).
    pub elsewhere: Option<Chord>,
    /// What it does, in a line, if more than its name says.
    pub description: Option<&'static str>,
    /// Its icon, where the prototype's `CMD` gives it one (the command search's row shows a
    /// chevron for one without).
    pub icon: Option<Icon>,
}

impl Entry {
    /// The entry with `icon`.
    const fn with_icon(self, icon: Icon) -> Entry {
        Entry {
            icon: Some(icon),
            ..self
        }
    }
}

const fn key(modifiers: Modifiers, key: Key) -> Chord {
    Chord::Key(KeyboardShortcut::new(modifiers, key))
}

const fn command(key: Key) -> Chord {
    Chord::Key(KeyboardShortcut::new(Modifiers::COMMAND, key))
}

const fn bare(key: Key) -> Chord {
    Chord::Key(KeyboardShortcut::new(Modifiers::NONE, key))
}

/// `gesture` as a chord.
pub const fn pointer(gesture: Gesture) -> Chord {
    let modifiers = if gesture.shift {
        Modifiers::SHIFT
    } else {
        Modifiers::NONE
    };
    Chord::Pointer(modifiers, gesture.pointer)
}

const SHIFT_COMMAND: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

/// Esc: the nearest thing first (DESIGN.md, *Keyboard*, §3), which several commands share.
const ESCAPE: Chord = bare(Key::Escape);

const fn entry(
    command: Command,
    label: &'static str,
    group: Group,
    keys: &'static [Chord],
    description: Option<&'static str>,
) -> Entry {
    Entry {
        command,
        label,
        group,
        keys,
        elsewhere: None,
        description,
        icon: None,
    }
}

const NEW: Entry = entry(
    Command::New,
    "New part",
    Group::File,
    &[command(Key::N)],
    Some("Opens an untitled part"),
)
.with_icon(Icon::NewDoc);
const OPEN: Entry = entry(
    Command::Open,
    "Open…",
    Group::File,
    &[command(Key::O)],
    None,
)
.with_icon(Icon::Open);
const SAVE: Entry = entry(
    Command::Save,
    "Save",
    Group::File,
    &[command(Key::S)],
    Some("Writes your edits to the file"),
)
.with_icon(Icon::Save);
const SAVE_AS: Entry = entry(
    Command::SaveAs,
    "Save As…",
    Group::File,
    &[key(SHIFT_COMMAND, Key::S)],
    None,
);
/// No keys, as the prototype has none (`CMD.revert`): the File menu gives it.
const REVERT: Entry = entry(
    Command::Revert,
    "Revert to saved",
    Group::File,
    &[],
    Some("Drops every unsaved edit"),
);
const CLOSE: Entry = entry(
    Command::Close,
    "Close",
    Group::File,
    &[command(Key::W)],
    None,
);
const UNDO: Entry =
    entry(Command::Undo, "Undo", Group::Edit, &[command(Key::Z)], None).with_icon(Icon::Undo);
/// Shift+Command+Z first: egui would match Command+Z with its Shift aside, so it's taken
/// before Undo's, as Redo, never an Undo.
const REDO: Entry = Entry {
    elsewhere: Some(command(Key::Y)),
    ..entry(
        Command::Redo,
        "Redo",
        Group::Edit,
        &[key(SHIFT_COMMAND, Key::Z), command(Key::Y)],
        None,
    )
}
.with_icon(Icon::Redo);
/// The command search (the prototype's `CMD.search`, its words and its S): S alone, freshly
/// pressed, outside a text field, a menu, and a modal, anywhere, the start page and sketch
/// mode too, as the prototype's `keydown` takes it (`crate::search`).
const SEARCH: Entry = entry(
    Command::Search,
    "Search commands",
    Group::Edit,
    &[letter(Key::S)],
    Some("Every command by name, with its shortcut"),
)
.with_icon(Icon::Search);
/// The selected feature's name typed over in its own field, in the timeline or the browser,
/// where it was selected (the prototype's `CMD.rename`, `renameSelected`).
const RENAME: Entry = entry(
    Command::Rename,
    "Rename",
    Group::Edit,
    &[Chord::Exact(KeyboardShortcut::new(
        Modifiers::NONE,
        Key::F2,
    ))],
    None,
);
/// The prototype's `CMD.del`: Del, the Mac's ⌫ (its `KEYNAME.Del`), Backspace and Delete
/// alike as its `keydown` takes them; each freshly pressed, never a key held down's repeat,
/// so holding it deletes one feature. Its description is the prototype's `del`'s words.
const DELETE: Entry = Entry {
    elsewhere: Some(Chord::Exact(KeyboardShortcut::new(
        Modifiers::NONE,
        Key::Delete,
    ))),
    ..entry(
        Command::Delete,
        "Delete",
        Group::Edit,
        &[
            Chord::Exact(KeyboardShortcut::new(Modifiers::NONE, Key::Backspace)),
            Chord::Exact(KeyboardShortcut::new(Modifiers::NONE, Key::Delete)),
        ],
        Some("Removes the selected feature, rewiring what follows it"),
    )
};
/// No keys, as the prototype has none (`ACT.suppress`): the timeline's and the browser's
/// menus give it, Unsuppress for a feature suppressed.
const SUPPRESS: Entry = entry(
    Command::Suppress,
    "Suppress",
    Group::Edit,
    &[],
    Some("The feature, and what depends on it, left out of the rebuild"),
);
/// No keys: the timeline's menu gives it (the prototype's `contextmenu`).
const FIND_IN_BROWSER: Entry = entry(
    Command::FindInBrowser,
    "Find in browser",
    Group::Edit,
    &[],
    Some("Selects the feature and scrolls to its row"),
);
/// No keys: the browser's menu gives it.
const FIND_IN_TIMELINE: Entry = entry(
    Command::FindInTimeline,
    "Find in timeline",
    Group::Edit,
    &[],
    Some("Selects the feature and scrolls to its item"),
);
const REBUILD: Entry = entry(
    Command::Rebuild,
    "Rebuild",
    Group::Rebuild,
    &[command(Key::B)],
    Some("Resumes a stopped rebuild"),
)
.with_icon(Icon::Rebuild);
const REBUILD_ALL: Entry = entry(
    Command::RebuildAll,
    "Rebuild everything",
    Group::Rebuild,
    &[key(SHIFT_COMMAND, Key::B)],
    Some("Every feature, ignoring the cache"),
);
/// Trevin's ask of 2026-11-09: the part's file read from disk again now, then every feature
/// rebuilt, as Rebuild everything rebuilds them; asked first if it would drop unsaved
/// edits. ⌘R on macOS, Ctrl+R elsewhere; R alone is sketch mode's Rectangle. The File
/// menu's Reload too.
const RELOAD: Entry = entry(
    Command::Reload,
    "Reload",
    Group::Rebuild,
    &[command(Key::R)],
    Some("Reads the file from disk again, then rebuilds every feature"),
);
const STOP: Entry = entry(
    Command::Stop,
    "Stop rebuild",
    Group::Rebuild,
    &[ESCAPE],
    None,
)
.with_icon(Icon::Stop);
/// No keys: the status bar's errors, the timeline's, and the browser's document row open it
/// (the prototype's `whatsWrong`, which its search reaches by name).
const WHATS_WRONG: Entry = entry(
    Command::WhatsWrong,
    "What's wrong",
    Group::Rebuild,
    &[],
    Some("Every problem in the document"),
)
.with_icon(Icon::Error);
// The toolbar's commands (the prototype's `CMD`, each its words and its icon; no keys, as
// it gives them none): its buttons and drop-downs take them from here (`crate::toolbar`).

/// Create Sketch: its pick of a plane or a flat face begun (`crate::plane_pick`).
const CREATE_SKETCH: Entry = entry(
    Command::CreateSketch,
    "Create Sketch",
    Group::Create,
    &[],
    Some("Pick an origin plane or a flat face, then sketch on it"),
)
.with_icon(Icon::Sketch);
const PAD: Entry = entry(
    Command::Pad,
    "Pad",
    Group::Create,
    &[],
    Some("Extrudes a sketch's profile into solid"),
)
.with_icon(Icon::Pad);
const POCKET: Entry = entry(
    Command::Pocket,
    "Pocket",
    Group::Create,
    &[],
    Some("Cuts a sketch's profile out of the solid"),
)
.with_icon(Icon::Pocket);
const REVOLVE: Entry = entry(
    Command::Revolve,
    "Revolve",
    Group::Create,
    &[],
    Some("Sweeps a profile around an axis"),
)
.with_icon(Icon::Revolve);
const GROOVE: Entry = entry(
    Command::Groove,
    "Groove",
    Group::Create,
    &[],
    Some("Cuts a profile swept around an axis"),
)
.with_icon(Icon::Groove);
const FILLET: Entry = entry(
    Command::Fillet,
    "Fillet",
    Group::Modify,
    &[],
    Some("Rounds the selected edges"),
)
.with_icon(Icon::Fillet);
const CHAMFER: Entry = entry(
    Command::Chamfer,
    "Chamfer",
    Group::Modify,
    &[],
    Some("Bevels the selected edges"),
)
.with_icon(Icon::Chamfer);
const UNION: Entry =
    entry(Command::Union, "Union", Group::Modify, &[], None).with_icon(Icon::Union);
const SUBTRACT: Entry =
    entry(Command::Subtract, "Subtract", Group::Modify, &[], None).with_icon(Icon::Subtract);
const INTERSECT: Entry =
    entry(Command::Intersect, "Intersect", Group::Modify, &[], None).with_icon(Icon::Intersect);
/// Not built yet: its button and its search row say so.
const MEASURE: Entry = entry(
    Command::Measure,
    "Measure",
    Group::Inspect,
    &[],
    Some("Distance, angle, and size of what you select"),
)
.with_icon(Icon::Measure);
const FIT: Entry = entry(
    Command::Fit,
    words::FIT,
    Group::View,
    &[bare(Key::F6)],
    Some(words::FIT_DOES),
)
.with_icon(Icon::Fit);
const HOME: Entry = entry(
    Command::Home,
    words::HOME_VIEW,
    Group::View,
    &[bare(Key::Home)],
    None,
)
.with_icon(Icon::Home);
const FRONT: Entry = entry(
    Command::Front,
    "Front",
    Group::View,
    &[command(Key::Num1)],
    None,
);
const BACK: Entry = entry(
    Command::Back,
    "Back",
    Group::View,
    &[command(Key::Num2)],
    None,
);
const LEFT: Entry = entry(
    Command::Left,
    "Left",
    Group::View,
    &[command(Key::Num3)],
    None,
);
const RIGHT: Entry = entry(
    Command::Right,
    "Right",
    Group::View,
    &[command(Key::Num4)],
    None,
);
const TOP: Entry = entry(
    Command::Top,
    "Top",
    Group::View,
    &[command(Key::Num5)],
    None,
);
const BOTTOM: Entry = entry(
    Command::Bottom,
    "Bottom",
    Group::View,
    &[command(Key::Num6)],
    None,
);
const ISOMETRIC: Entry = entry(
    Command::Isometric,
    words::ISOMETRIC,
    Group::View,
    &[command(Key::Num7)],
    None,
);
/// Look At (the prototype's `lookAt`; SolidWorks' Normal To is Ctrl+8): the view square to
/// the selected face, or in sketch mode to the sketch (`Tab::look_at`).
const LOOK_AT: Entry = entry(
    Command::LookAt,
    words::LOOK_AT,
    Group::View,
    &[command(Key::Num8)],
    Some(words::LOOK_AT_DOES),
)
.with_icon(Icon::LookAt);
const ORBIT: Entry = entry(
    Command::Orbit,
    navigation_bar::ORBIT.word,
    Group::View,
    &[pointer(navigation_bar::ORBIT.gesture)],
    None,
)
.with_icon(navigation_bar::ORBIT.icon);
const PAN: Entry = entry(
    Command::Pan,
    navigation_bar::PAN.word,
    Group::View,
    &[pointer(navigation_bar::PAN.gesture)],
    None,
)
.with_icon(navigation_bar::PAN.icon);
const ZOOM: Entry = entry(
    Command::Zoom,
    "Zoom to the pointer",
    Group::View,
    &[pointer(navigation_bar::ZOOM.gesture)],
    None,
)
.with_icon(navigation_bar::ZOOM.icon);
const CLEAR_SELECTION: Entry = entry(
    Command::ClearSelection,
    words::CLEAR_SELECTION,
    Group::Selection,
    &[ESCAPE],
    None,
);
/// The selection filters (the prototype's `filterFace`, `filterEdge`, `filterVertex`;
/// SolidWorks' X, E, and V, docs/ux/solidworks.md §1), each toggling its kind in the set
/// (M5.0, open item 24), as SELECT's buttons do: exactly the key, freshly pressed, so a key
/// held down doesn't flicker the filter, and Shift or Alt with it stay free. Outside
/// sketches only (the group's note): sketch mode's X is Construction.
const FILTER_FACE: Entry = entry(
    Command::FilterFace,
    "Faces",
    Group::Selection,
    &[Chord::Exact(KeyboardShortcut::new(Modifiers::NONE, Key::X))],
    Some("Toggles whether faces can be selected"),
)
.with_icon(Icon::SelFace);
const FILTER_EDGE: Entry = entry(
    Command::FilterEdge,
    "Edges",
    Group::Selection,
    &[Chord::Exact(KeyboardShortcut::new(Modifiers::NONE, Key::E))],
    Some("Toggles whether edges can be selected"),
)
.with_icon(Icon::SelEdge);
const FILTER_VERTEX: Entry = entry(
    Command::FilterVertex,
    "Vertices",
    Group::Selection,
    &[Chord::Exact(KeyboardShortcut::new(Modifiers::NONE, Key::V))],
    Some("Toggles whether vertices can be selected"),
)
.with_icon(Icon::SelVertex);
/// Select Other (the prototype's `selectOther`, its words): a right click on the canvas, its
/// context menu's *Select Other…* listing what's under the pointer (`crate::select_other`).
/// Descriptive only, as Orbit's is: the canvas takes the click itself.
const SELECT_OTHER: Entry = entry(
    Command::SelectOther,
    "Select Other",
    Group::Selection,
    &[Chord::Pointer(Modifiers::NONE, "Right-click")],
    Some("What lies under the pointer, nearest first. Tab or the wheel steps"),
);
const HIDE: Entry = entry(
    Command::Hide,
    "Hide or show",
    Group::Selection,
    &[Chord::Exact(KeyboardShortcut::new(Modifiers::NONE, Key::H))],
    Some("The selected body, sketch, or plane"),
);
const OK: Entry = entry(Command::Ok, "OK", Group::Dialogs, &[bare(Key::Enter)], None);
const CANCEL: Entry = entry(Command::Cancel, "Cancel", Group::Dialogs, &[ESCAPE], None);
/// A sketch tool's letter: only the letter, freshly pressed (Shift or Alt with it is another
/// key's, and a letter held down chooses once).
const fn letter(key: Key) -> Chord {
    Chord::Exact(KeyboardShortcut::new(Modifiers::NONE, key))
}

const LINE: Entry = entry(
    Command::Line,
    "Line",
    Group::Sketch,
    &[letter(Key::L)],
    Some("Click, click: a chain of lines. Double-click ends it"),
)
.with_icon(Icon::Line);
const RECTANGLE: Entry = entry(
    Command::Rectangle,
    "Rectangle",
    Group::Sketch,
    &[letter(Key::R)],
    None,
)
.with_icon(Icon::Rect);
const CIRCLE: Entry = entry(
    Command::Circle,
    "Circle",
    Group::Sketch,
    &[letter(Key::C)],
    None,
)
.with_icon(Icon::Circle);
const ARC: Entry =
    entry(Command::Arc, "Arc", Group::Sketch, &[letter(Key::A)], None).with_icon(Icon::Arc);
const POINT: Entry = entry(
    Command::Point,
    "Point",
    Group::Sketch,
    &[letter(Key::P)],
    None,
)
.with_icon(Icon::Point);
const TRIM: Entry = entry(
    Command::Trim,
    "Trim",
    Group::Sketch,
    &[letter(Key::T)],
    None,
)
.with_icon(Icon::Trim);
/// SolidWorks' Extend Entities, a tool of its own beside Trim's drag-extend, as the
/// prototype's `sExtend` is; no key, as it has none.
const EXTEND: Entry = entry(
    Command::Extend,
    "Extend",
    Group::Sketch,
    &[],
    Some("Extends a line or arc to the next curve"),
)
.with_icon(Icon::Extend);
const SPLIT: Entry =
    entry(Command::Split, "Split", Group::Sketch, &[], None).with_icon(Icon::Split);
const DIMENSION: Entry = entry(
    Command::Dimension,
    "Smart Dimension",
    Group::Sketch,
    &[letter(Key::D)],
    Some("Pick a line, a circle, or two entities, then type the value"),
)
.with_icon(Icon::Dimension);
/// Construction's help line, the button's and the shortcut sheet's: the approved
/// prototype's (app.js), then Silico's own clauses: selected points switched too (a hole
/// goes at every point that isn't construction, docs/ports/hole.md, decision 2), and what
/// it does with none selected, which the prototype doesn't cover.
pub const CONSTRUCTION_HELP: &str = "Toggles the selected curves between profile and \
    construction, and selected points too; with none selected, whether the next curves are \
    drawn as construction";

/// Construction: X switches the selected curves and points between profile and
/// construction, or, with none selected, the palette's setting for the curves drawn next.
const CONSTRUCTION: Entry = entry(
    Command::Construction,
    "Construction",
    Group::Sketch,
    &[letter(Key::X)],
    Some(CONSTRUCTION_HELP),
)
.with_icon(Icon::Construction);
/// Sketch without relations (the prototype's `sNoRel`, its words): Ctrl, ⌘ on macOS, held
/// as a sketch tool's click is made, so the pointer adds no relations it infers; a click on
/// a point still shares it, and a tool's own relations stay (`silico_core::sketch_tools`).
const NO_RELATIONS: Entry = entry(
    Command::NoRelations,
    "Sketch without relations",
    Group::Sketch,
    &[Chord::Held(Modifiers::COMMAND)],
    Some("Holding it stops the pointer adding relations"),
);
const FINISH_SKETCH: Entry = entry(
    Command::FinishSketch,
    "Finish Sketch",
    Group::Sketch,
    &[command(Key::Enter)],
    Some("Keeps your changes and rebuilds"),
)
.with_icon(Icon::Check);
const SHORTCUTS: Entry = entry(
    Command::Shortcuts,
    "Keyboard shortcuts",
    Group::Help,
    &[bare(Key::Questionmark)],
    None,
)
.with_icon(Icon::Help);

/// Every command, in the order the sheet lists each group's.
pub const REGISTRY: [Entry; 64] = [
    NEW,
    OPEN,
    SAVE,
    SAVE_AS,
    REVERT,
    CLOSE,
    UNDO,
    REDO,
    SEARCH,
    RENAME,
    DELETE,
    SUPPRESS,
    FIND_IN_BROWSER,
    FIND_IN_TIMELINE,
    REBUILD,
    REBUILD_ALL,
    RELOAD,
    STOP,
    WHATS_WRONG,
    CREATE_SKETCH,
    PAD,
    POCKET,
    REVOLVE,
    GROOVE,
    FILLET,
    CHAMFER,
    UNION,
    SUBTRACT,
    INTERSECT,
    MEASURE,
    FIT,
    HOME,
    FRONT,
    BACK,
    LEFT,
    RIGHT,
    TOP,
    BOTTOM,
    ISOMETRIC,
    LOOK_AT,
    ORBIT,
    PAN,
    ZOOM,
    FILTER_FACE,
    FILTER_EDGE,
    FILTER_VERTEX,
    CLEAR_SELECTION,
    SELECT_OTHER,
    HIDE,
    OK,
    CANCEL,
    LINE,
    RECTANGLE,
    CIRCLE,
    ARC,
    POINT,
    TRIM,
    EXTEND,
    SPLIT,
    DIMENSION,
    CONSTRUCTION,
    NO_RELATIONS,
    FINISH_SKETCH,
    SHORTCUTS,
];

impl Command {
    /// Its entry in the registry.
    pub const fn entry(self) -> &'static Entry {
        match self {
            Command::New => &NEW,
            Command::Open => &OPEN,
            Command::Save => &SAVE,
            Command::SaveAs => &SAVE_AS,
            Command::Revert => &REVERT,
            Command::Close => &CLOSE,
            Command::Undo => &UNDO,
            Command::Redo => &REDO,
            Command::Search => &SEARCH,
            Command::Rename => &RENAME,
            Command::Delete => &DELETE,
            Command::Suppress => &SUPPRESS,
            Command::FindInBrowser => &FIND_IN_BROWSER,
            Command::FindInTimeline => &FIND_IN_TIMELINE,
            Command::Rebuild => &REBUILD,
            Command::RebuildAll => &REBUILD_ALL,
            Command::Reload => &RELOAD,
            Command::Stop => &STOP,
            Command::WhatsWrong => &WHATS_WRONG,
            Command::CreateSketch => &CREATE_SKETCH,
            Command::Pad => &PAD,
            Command::Pocket => &POCKET,
            Command::Revolve => &REVOLVE,
            Command::Groove => &GROOVE,
            Command::Fillet => &FILLET,
            Command::Chamfer => &CHAMFER,
            Command::Union => &UNION,
            Command::Subtract => &SUBTRACT,
            Command::Intersect => &INTERSECT,
            Command::Measure => &MEASURE,
            Command::Fit => &FIT,
            Command::Home => &HOME,
            Command::Front => &FRONT,
            Command::Back => &BACK,
            Command::Left => &LEFT,
            Command::Right => &RIGHT,
            Command::Top => &TOP,
            Command::Bottom => &BOTTOM,
            Command::Isometric => &ISOMETRIC,
            Command::LookAt => &LOOK_AT,
            Command::Orbit => &ORBIT,
            Command::Pan => &PAN,
            Command::Zoom => &ZOOM,
            Command::ClearSelection => &CLEAR_SELECTION,
            Command::SelectOther => &SELECT_OTHER,
            Command::FilterFace => &FILTER_FACE,
            Command::FilterEdge => &FILTER_EDGE,
            Command::FilterVertex => &FILTER_VERTEX,
            Command::Hide => &HIDE,
            Command::Ok => &OK,
            Command::Cancel => &CANCEL,
            Command::Line => &LINE,
            Command::Rectangle => &RECTANGLE,
            Command::Circle => &CIRCLE,
            Command::Arc => &ARC,
            Command::Point => &POINT,
            Command::Trim => &TRIM,
            Command::Extend => &EXTEND,
            Command::Split => &SPLIT,
            Command::Dimension => &DIMENSION,
            Command::Construction => &CONSTRUCTION,
            Command::NoRelations => &NO_RELATIONS,
            Command::FinishSketch => &FINISH_SKETCH,
            Command::Shortcuts => &SHORTCUTS,
        }
    }

    /// Its name.
    pub const fn label(self) -> &'static str {
        self.entry().label
    }

    /// The chord shown for it on `ctx`'s platform, if it has one.
    pub fn shown(self, ctx: &egui::Context) -> Option<Chord> {
        let entry = self.entry();
        match entry.elsewhere {
            Some(other) if ctx.os() != egui::os::OperatingSystem::Mac => Some(other),
            _ => entry.keys.first().copied(),
        }
    }

    /// The caps of its shown chord, as the platform names them: none if it has none.
    pub fn caps(self, ctx: &egui::Context) -> Vec<String> {
        self.shown(ctx)
            .map(|chord| caps(ctx, chord))
            .unwrap_or_default()
    }

    /// Its shown chord's caps as one text (`Ctrl+B`, `⌘B` on macOS), as a menu item gives
    /// it.
    pub fn keys_text(self, ctx: &egui::Context) -> String {
        joined(ctx, &self.caps(ctx))
    }
}

/// `caps` as one text: run together on macOS (`⌘⇧B`), and joined by `+` elsewhere
/// (`Ctrl+Shift+B`).
pub fn joined(ctx: &egui::Context, caps: &[String]) -> String {
    if ctx.os() == egui::os::OperatingSystem::Mac {
        caps.concat()
    } else {
        caps.join("+")
    }
}

/// What a key's cap says where the prototype names it otherwise than egui (its `KEYNAME`):
/// Esc, ↵ for Enter, and Del, which is ⌫ on macOS (its Backspace); and the start page's ↑
/// and ↓ (app.js's `renderStart`), where egui has triangles.
fn key_name(key: Key) -> &'static str {
    match key {
        Key::Escape => "Esc",
        Key::Enter => "↵",
        Key::Delete => "Del",
        Key::Backspace => "⌫",
        Key::ArrowUp => "↑",
        Key::ArrowDown => "↓",
        key => key.symbol_or_name(),
    }
}

/// The cap of `key` alone, as the prototype names it (`key_name`).
pub fn key_cap(key: Key) -> String {
    key_name(key).to_owned()
}

/// The last cap of a [`Chord::Held`]: the prototype's word for a modifier held.
const HOLD: &str = "hold";

/// A cap for each of `chord`'s modifiers, Command (Ctrl off macOS) first, then Shift, then
/// its key's or its gesture's, as the platform names them.
pub fn caps(ctx: &egui::Context, chord: Chord) -> Vec<String> {
    let (modifiers, last) = match chord {
        Chord::Key(shortcut) | Chord::Exact(shortcut) => {
            (shortcut.modifiers, key_name(shortcut.logical_key))
        }
        Chord::Pointer(modifiers, gesture) => (modifiers, gesture),
        Chord::Held(modifiers) => (modifiers, HOLD),
    };
    let mut caps = start::modifier_caps(ctx, modifiers);
    caps.push(last.to_owned());
    caps
}

/// Whether `command` was pressed this frame by any of its chords: each taken, so no widget
/// after reads it again.
pub fn take(ui: &mut Ui, command: Command) -> bool {
    let mut taken = false;
    for chord in command.entry().keys {
        taken |= take_chord(ui, *chord);
    }
    taken
}

/// Whether `command` was pressed this frame by any of its chords, as [`take`] would find
/// it, taking nothing.
pub fn pressed(ctx: &egui::Context, command: Command) -> bool {
    ctx.input(|input| first_press(&input.events, command).is_some())
}

/// Whether `command`, pressed this frame, came after the frame's first release of the left
/// button among its events, as the window gave them: what that release ends (a line's
/// gesture, a button's click) is done by then, so the command is to act once the canvas and
/// the window have had it; one pressed before it, or in a frame with none, acts as it's
/// taken. Read before [`take`] takes it: taking a key moves no other event.
pub fn after_release(ctx: &egui::Context, command: Command) -> bool {
    ctx.input(|input| {
        let release = input.events.iter().position(|event| {
            matches!(
                event,
                egui::Event::PointerButton {
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    ..
                }
            )
        });
        release.is_some_and(|release| {
            first_press(&input.events, command).is_some_and(|press| press > release)
        })
    })
}

/// Where among `events` the first of `command`'s presses is, by any of its chords, as
/// [`take`] would find it.
fn first_press(events: &[egui::Event], command: Command) -> Option<usize> {
    events.iter().position(|event| {
        command
            .entry()
            .keys
            .iter()
            .any(|chord| match (chord, event) {
                (
                    Chord::Key(shortcut),
                    egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    },
                ) => {
                    *key == shortcut.logical_key && modifiers.matches_logically(shortcut.modifiers)
                }
                (
                    Chord::Exact(shortcut),
                    egui::Event::Key {
                        key,
                        pressed: true,
                        repeat: false,
                        modifiers,
                        ..
                    },
                ) => *key == shortcut.logical_key && *modifiers == shortcut.modifiers,
                _ => false,
            })
    })
}

/// Whether `chord` was pressed this frame, taking it if so.
fn take_chord(ui: &mut Ui, chord: Chord) -> bool {
    match chord {
        Chord::Key(shortcut) => ui.input_mut(|input| input.consume_shortcut(&shortcut)),
        Chord::Exact(shortcut) => take_exact(ui, shortcut),
        Chord::Pointer(..) | Chord::Held(..) => false,
    }
}

/// Whether `shortcut` was pressed this frame with exactly its modifiers (egui's own match
/// ignores Shift and Alt), and freshly, never the system's repeat of a key held down:
/// taking it if so.
fn take_exact(ui: &mut Ui, shortcut: KeyboardShortcut) -> bool {
    ui.input_mut(|input| {
        let mut pressed = false;
        input.events.retain(|event| {
            let fresh = matches!(
                event,
                egui::Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } if *key == shortcut.logical_key && *modifiers == shortcut.modifiers
            );
            pressed |= fresh;
            !fresh
        });
        pressed
    })
}

/// Whether the filter `query` finds `entry`, its case aside: in its name, its description,
/// or its shown chord's caps, run together or joined by `+` (`ctrl+b`, `⌘b`, `f6`). An
/// empty query (spaces aside) finds every entry.
pub fn finds(ctx: &egui::Context, entry: &Entry, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return true;
    }
    let caps = entry.command.caps(ctx);
    [
        entry.label.to_lowercase(),
        entry.description.unwrap_or_default().to_lowercase(),
        caps.concat().to_lowercase(),
        caps.join("+").to_lowercase(),
    ]
    .iter()
    .any(|text| text.contains(&query))
}

#[cfg(test)]
mod tests {
    use eframe::egui::os::OperatingSystem;

    use super::*;

    fn on(os: OperatingSystem) -> egui::Context {
        let ctx = egui::Context::default();
        ctx.set_os(os);
        ctx
    }

    #[test]
    fn each_command_has_the_prototypes_icon() {
        // app.js's `CMD`, each command's `icon`, or none where it gives none (Suppress and
        // the two Find commands aren't in `CMD`: none). The command search's row shows it, and
        // a chevron for none; the toolbar's button draws it. Every command in the registry is
        // in the table, once.
        let table = [
            (Command::New, Some(Icon::NewDoc)),
            (Command::Open, Some(Icon::Open)),
            (Command::Save, Some(Icon::Save)),
            (Command::SaveAs, None),
            (Command::Revert, None),
            (Command::Close, None),
            (Command::Undo, Some(Icon::Undo)),
            (Command::Redo, Some(Icon::Redo)),
            (Command::Search, Some(Icon::Search)),
            (Command::Rename, None),
            (Command::Delete, None),
            (Command::Suppress, None),
            (Command::FindInBrowser, None),
            (Command::FindInTimeline, None),
            (Command::Rebuild, Some(Icon::Rebuild)),
            (Command::RebuildAll, None),
            (Command::Reload, None),
            (Command::Stop, Some(Icon::Stop)),
            (Command::WhatsWrong, Some(Icon::Error)),
            (Command::CreateSketch, Some(Icon::Sketch)),
            (Command::Pad, Some(Icon::Pad)),
            (Command::Pocket, Some(Icon::Pocket)),
            (Command::Revolve, Some(Icon::Revolve)),
            (Command::Groove, Some(Icon::Groove)),
            (Command::Fillet, Some(Icon::Fillet)),
            (Command::Chamfer, Some(Icon::Chamfer)),
            (Command::Union, Some(Icon::Union)),
            (Command::Subtract, Some(Icon::Subtract)),
            (Command::Intersect, Some(Icon::Intersect)),
            (Command::Measure, Some(Icon::Measure)),
            (Command::Fit, Some(Icon::Fit)),
            (Command::Home, Some(Icon::Home)),
            (Command::Front, None),
            (Command::Back, None),
            (Command::Left, None),
            (Command::Right, None),
            (Command::Top, None),
            (Command::Bottom, None),
            (Command::Isometric, None),
            (Command::LookAt, Some(Icon::LookAt)),
            (Command::Orbit, Some(Icon::Orbit)),
            (Command::Pan, Some(Icon::Pan)),
            (Command::Zoom, Some(Icon::Zoom)),
            (Command::ClearSelection, None),
            (Command::FilterFace, Some(Icon::SelFace)),
            (Command::FilterEdge, Some(Icon::SelEdge)),
            (Command::FilterVertex, Some(Icon::SelVertex)),
            (Command::SelectOther, None),
            (Command::Hide, None),
            (Command::Ok, None),
            (Command::Cancel, None),
            (Command::Line, Some(Icon::Line)),
            (Command::Rectangle, Some(Icon::Rect)),
            (Command::Circle, Some(Icon::Circle)),
            (Command::Arc, Some(Icon::Arc)),
            (Command::Point, Some(Icon::Point)),
            (Command::Trim, Some(Icon::Trim)),
            (Command::Extend, Some(Icon::Extend)),
            (Command::Split, Some(Icon::Split)),
            (Command::Dimension, Some(Icon::Dimension)),
            (Command::Construction, Some(Icon::Construction)),
            (Command::NoRelations, None),
            (Command::FinishSketch, Some(Icon::Check)),
            (Command::Shortcuts, Some(Icon::Help)),
        ];
        assert_eq!(table.len(), REGISTRY.len());
        for entry in &REGISTRY {
            let mine: Vec<_> = table
                .iter()
                .filter(|(command, _)| *command == entry.command)
                .collect();
            assert_eq!(mine.len(), 1, "{:?} in the table", entry.command);
            assert_eq!(entry.icon, mine[0].1, "{:?}", entry.command);
        }
    }

    #[test]
    fn the_prototypes_toolbar_commands_and_select_other_are_in_the_registry_under_its_words() {
        // Typed from js/app.js's `CMD`: each command the toolbar draws, Revert, and Select
        // Other, its label, its group, its keys (none but Select Other's right click), and
        // its `desc`; Extend's line is the app's own, the prototype giving it none.
        let table: [(Command, &str, &str, Option<&str>); 15] = [
            (
                Command::Revert,
                "Revert to saved",
                "File",
                Some("Drops every unsaved edit"),
            ),
            (
                Command::CreateSketch,
                "Create Sketch",
                "Create",
                Some("Pick an origin plane or a flat face, then sketch on it"),
            ),
            (
                Command::Pad,
                "Pad",
                "Create",
                Some("Extrudes a sketch's profile into solid"),
            ),
            (
                Command::Pocket,
                "Pocket",
                "Create",
                Some("Cuts a sketch's profile out of the solid"),
            ),
            (
                Command::Revolve,
                "Revolve",
                "Create",
                Some("Sweeps a profile around an axis"),
            ),
            (
                Command::Groove,
                "Groove",
                "Create",
                Some("Cuts a profile swept around an axis"),
            ),
            (
                Command::Fillet,
                "Fillet",
                "Modify",
                Some("Rounds the selected edges"),
            ),
            (
                Command::Chamfer,
                "Chamfer",
                "Modify",
                Some("Bevels the selected edges"),
            ),
            (Command::Union, "Union", "Modify", None),
            (Command::Subtract, "Subtract", "Modify", None),
            (Command::Intersect, "Intersect", "Modify", None),
            (
                Command::Measure,
                "Measure",
                "Inspect",
                Some("Distance, angle, and size of what you select"),
            ),
            (
                Command::SelectOther,
                "Select Other",
                "Selection",
                Some("What lies under the pointer, nearest first. Tab or the wheel steps"),
            ),
            (
                Command::Extend,
                "Extend",
                "Sketch",
                Some("Extends a line or arc to the next curve"),
            ),
            (Command::Split, "Split", "Sketch", None),
        ];
        let nix = on(OperatingSystem::Nix);
        for (command, label, group, description) in table {
            let entry = command.entry();
            assert_eq!(entry.label, label, "{command:?}");
            assert_eq!(entry.group.name(), group, "{command:?}");
            assert_eq!(entry.description, description, "{command:?}");
            assert!(REGISTRY.iter().any(|each| each.command == command));
            if command == Command::SelectOther {
                assert_eq!(command.caps(&nix), ["Right-click"]);
                assert_eq!(command.caps(&on(OperatingSystem::Mac)), ["Right-click"]);
            } else {
                assert!(entry.keys.is_empty(), "{command:?}");
            }
        }
        // Select Other between Clear selection and Hide or show, as `CMD` orders them.
        let selection: Vec<Command> = REGISTRY
            .iter()
            .filter(|entry| entry.group == Group::Selection)
            .map(|entry| entry.command)
            .collect();
        assert_eq!(
            selection,
            [
                Command::FilterFace,
                Command::FilterEdge,
                Command::FilterVertex,
                Command::ClearSelection,
                Command::SelectOther,
                Command::Hide
            ]
        );
        // The prototype's `CMD` has 61 commands; the registry has each, and Suppress, Find
        // in browser, and Find in timeline, which its menus give: 64.
        assert_eq!(REGISTRY.len(), 64);
    }

    #[test]
    fn every_command_with_keys_is_in_a_group_the_sheet_lists() {
        // The sheet lists `GROUPS` alone: a group outside it (Create, Modify, Inspect) holds
        // no command with keys, or the sheet would leave it out.
        for entry in &REGISTRY {
            if !entry.keys.is_empty() {
                assert!(GROUPS.contains(&entry.group), "{:?}", entry.command);
            }
        }
        for group in [Group::Create, Group::Modify, Group::Inspect] {
            assert!(!GROUPS.contains(&group));
            assert!(REGISTRY.iter().any(|entry| entry.group == group));
        }
    }

    #[test]
    fn every_command_is_in_the_registry_once_under_its_own_entry() {
        let mut seen = std::collections::BTreeSet::new();
        for entry in &REGISTRY {
            assert!(seen.insert(entry.command), "{:?} twice", entry.command);
            assert_eq!(entry.command.entry().command, entry.command);
            assert_eq!(entry.command.entry().label, entry.label);
        }
        // Each group's entries stand together, in the groups' order.
        let groups: Vec<Group> = REGISTRY.iter().map(|entry| entry.group).collect();
        assert!(
            groups.windows(2).all(|pair| pair[0] <= pair[1]),
            "{groups:?}"
        );
    }

    /// Each pair of commands in `registry` that share a key, but Esc's (the nearest thing
    /// first) and a key in Selection and in Sketch, groups that never apply at once:
    /// Selection's keys are taken only with no sketch open, Sketch's only with one.
    fn shared_keys(registry: &[Entry]) -> Vec<(Command, Command)> {
        let mut keys: Vec<(KeyboardShortcut, &Entry)> = Vec::new();
        for entry in registry {
            for chord in entry.keys {
                if let Chord::Key(shortcut) | Chord::Exact(shortcut) = chord {
                    keys.push((*shortcut, entry));
                }
            }
        }
        let apart = |a: Group, b: Group| {
            matches!(
                (a, b),
                (Group::Selection, Group::Sketch) | (Group::Sketch, Group::Selection)
            )
        };
        let mut shared = Vec::new();
        for (at, (shortcut, entry)) in keys.iter().enumerate() {
            for (other, by) in &keys[at + 1..] {
                if shortcut == other
                    && shortcut.logical_key != Key::Escape
                    && !apart(entry.group, by.group)
                {
                    shared.push((entry.command, by.command));
                }
            }
        }
        shared
    }

    #[test]
    fn no_two_commands_share_a_key_but_escs_nearest_thing_first() {
        // DESIGN.md, *Keyboard*: Esc stops a dialog's preview, then cancels the dialog, then
        // clears the selection, then stops the rebuild: one key, its order the app's. And X,
        // Faces in Selection (outside sketches) and Construction in Sketch (while a sketch is
        // open), groups that never apply at once.
        assert_eq!(shared_keys(&REGISTRY), []);
        let mut keys: Vec<(KeyboardShortcut, Command)> = Vec::new();
        for entry in &REGISTRY {
            for chord in entry.keys {
                if let Chord::Key(shortcut) | Chord::Exact(shortcut) = chord {
                    keys.push((*shortcut, entry.command));
                }
            }
        }
        let escape: Vec<Command> = keys
            .iter()
            .filter(|(shortcut, _)| shortcut.logical_key == Key::Escape)
            .map(|(_, command)| *command)
            .collect();
        assert_eq!(
            escape,
            [Command::Stop, Command::ClearSelection, Command::Cancel]
        );
        let x: Vec<Command> = keys
            .iter()
            .filter(|(shortcut, _)| *shortcut == KeyboardShortcut::new(Modifiers::NONE, Key::X))
            .map(|(_, command)| *command)
            .collect();
        assert_eq!(x, [Command::FilterFace, Command::Construction]);
    }

    #[test]
    fn a_key_in_two_groups_is_refused_but_in_selection_and_sketch() {
        static X: [Chord; 1] = [letter(Key::X)];
        static ESC: [Chord; 1] = [ESCAPE];
        let x_in = |command, group| entry(command, "X", group, &X, None);
        // Selection's X and Sketch's, either way round: never at once.
        for (a, b) in [
            (Group::Selection, Group::Sketch),
            (Group::Sketch, Group::Selection),
        ] {
            assert_eq!(
                shared_keys(&[x_in(Command::FilterFace, a), x_in(Command::Construction, b)]),
                [],
                "{a:?} and {b:?}"
            );
        }
        // Any other two groups, or two in one of them, refused: either of the pair with a
        // group that applies at the same time, or two of Selection's, or two of Sketch's.
        for (a, b) in [
            (Group::Selection, Group::View),
            (Group::Edit, Group::Selection),
            (Group::Sketch, Group::Dialogs),
            (Group::Help, Group::Sketch),
            (Group::Selection, Group::Selection),
            (Group::Sketch, Group::Sketch),
            (Group::File, Group::Rebuild),
        ] {
            assert_eq!(
                shared_keys(&[x_in(Command::FilterFace, a), x_in(Command::Construction, b)]),
                [(Command::FilterFace, Command::Construction)],
                "{a:?} and {b:?}"
            );
        }
        // A third with the key, in View, refused against each of the pair the groups let be.
        assert_eq!(
            shared_keys(&[
                x_in(Command::FilterFace, Group::Selection),
                x_in(Command::Construction, Group::Sketch),
                x_in(Command::Hide, Group::View),
            ]),
            [
                (Command::FilterFace, Command::Hide),
                (Command::Construction, Command::Hide)
            ]
        );
        // Esc, the nearest thing first, shared in any groups.
        assert_eq!(
            shared_keys(&[
                entry(Command::Stop, "Stop", Group::Rebuild, &ESC, None),
                entry(Command::Cancel, "Cancel", Group::Dialogs, &ESC, None),
            ]),
            []
        );
    }

    #[test]
    fn the_standard_views_are_solidworks_numbers_and_f6_fits() {
        // docs/design/m5-ui/DESIGN.md, *Keyboard* ("⌘1–⌘7 standard views (SolidWorks'
        // numbering)"), and js/app.js's `CMD`: Ctrl+1 to Ctrl+7 front, back, left, right,
        // top, bottom, isometric.
        for (command, digit) in [
            (Command::Front, Key::Num1),
            (Command::Back, Key::Num2),
            (Command::Left, Key::Num3),
            (Command::Right, Key::Num4),
            (Command::Top, Key::Num5),
            (Command::Bottom, Key::Num6),
            (Command::Isometric, Key::Num7),
        ] {
            assert_eq!(
                command.entry().keys,
                [Chord::Key(KeyboardShortcut::new(Modifiers::COMMAND, digit))]
            );
        }
        let ctx = on(OperatingSystem::Nix);
        assert_eq!(Command::Fit.caps(&ctx), ["F6"]);
        assert_eq!(Command::Home.caps(&ctx), ["Home"]);
        assert_eq!(Command::RebuildAll.caps(&ctx), ["Ctrl", "Shift", "B"]);
        assert_eq!(Command::Hide.caps(&ctx), ["H"]);
        assert_eq!(Command::Shortcuts.caps(&ctx), ["?"]);
    }

    #[test]
    fn the_sketch_group_is_the_prototypes_letters_and_ctrl_enter_between_dialogs_and_help() {
        // js/app.js's `CMD`: sLine L, sRect R, sCircle C, sArc A, sPoint P, sTrim T, sExtend
        // and sSplit no keys (so no row on the sheet), sDim D, sConstruction X, sNoRel Mod
        // held, finishSketch Mod Enter, all `group: 'Sketch'`; its sheet's `order` puts
        // Sketch after Dialogs, before Help, noted "while a sketch is open".
        let sketch: Vec<(Command, &[Chord])> = REGISTRY
            .iter()
            .filter(|entry| entry.group == Group::Sketch)
            .map(|entry| (entry.command, entry.keys))
            .collect();
        let exact = |key| Chord::Exact(KeyboardShortcut::new(Modifiers::NONE, key));
        assert_eq!(
            sketch,
            [
                (Command::Line, &[exact(Key::L)][..]),
                (Command::Rectangle, &[exact(Key::R)]),
                (Command::Circle, &[exact(Key::C)]),
                (Command::Arc, &[exact(Key::A)]),
                (Command::Point, &[exact(Key::P)]),
                (Command::Trim, &[exact(Key::T)]),
                (Command::Extend, &[]),
                (Command::Split, &[]),
                (Command::Dimension, &[exact(Key::D)]),
                (Command::Construction, &[exact(Key::X)]),
                (Command::NoRelations, &[Chord::Held(Modifiers::COMMAND)]),
                (
                    Command::FinishSketch,
                    &[Chord::Key(KeyboardShortcut::new(
                        Modifiers::COMMAND,
                        Key::Enter
                    ))]
                ),
            ]
        );
        let at = |group| GROUPS.iter().position(|each| *each == group);
        assert_eq!(at(Group::Sketch), Some(6));
        assert_eq!(at(Group::Dialogs), Some(5));
        assert_eq!(at(Group::Help), Some(7));
        assert_eq!(Group::Sketch.name(), "Sketch");
        assert_eq!(Group::Sketch.note(), Some("while a sketch is open"));
        let mac = on(OperatingSystem::Mac);
        let nix = on(OperatingSystem::Nix);
        assert_eq!(Command::FinishSketch.caps(&mac), ["⌘", "↵"]);
        assert_eq!(Command::FinishSketch.keys_text(&nix), "Ctrl+↵");
        assert_eq!(Command::Dimension.caps(&nix), ["D"]);
        assert_eq!(Command::Dimension.label(), "Smart Dimension");
        // sNoRel's `['Mod', 'hold']`, its label and its words.
        assert_eq!(Command::NoRelations.caps(&mac), ["⌘", "hold"]);
        assert_eq!(Command::NoRelations.keys_text(&nix), "Ctrl+hold");
        let held = Command::NoRelations.entry();
        assert_eq!(held.label, "Sketch without relations");
        assert_eq!(
            held.description,
            Some("Holding it stops the pointer adding relations")
        );
    }

    #[test]
    fn caps_are_the_prototypes_keynames_on_each_platform() {
        // app.js's KEYNAME: Mod ⌘ on macOS and Ctrl elsewhere, Shift ⇧ or Shift, Enter ↵,
        // Esc; Redo's Shift+Mod+Z on macOS, Mod+Y elsewhere.
        let mac = on(OperatingSystem::Mac);
        let nix = on(OperatingSystem::Nix);
        let windows = on(OperatingSystem::Windows);
        assert_eq!(Command::SaveAs.caps(&mac), ["⌘", "⇧", "S"]);
        assert_eq!(Command::SaveAs.caps(&nix), ["Ctrl", "Shift", "S"]);
        assert_eq!(Command::Redo.caps(&mac), ["⌘", "⇧", "Z"]);
        assert_eq!(Command::Redo.caps(&nix), ["Ctrl", "Y"]);
        assert_eq!(Command::Redo.caps(&windows), ["Ctrl", "Y"]);
        assert_eq!(Command::Ok.caps(&nix), ["↵"]);
        assert_eq!(Command::Cancel.caps(&mac), ["Esc"]);
        assert_eq!(Command::Orbit.caps(&mac), ["⇧", "Middle-drag"]);
        assert_eq!(Command::Orbit.caps(&nix), ["Shift", "Middle-drag"]);
        assert_eq!(Command::Zoom.caps(&nix), ["Wheel"]);
        assert_eq!(Command::Front.keys_text(&mac), "⌘1");
        assert_eq!(Command::Front.keys_text(&nix), "Ctrl+1");
        assert_eq!(Command::Redo.shown(&nix), Some(command(Key::Y)));
        assert_eq!(Command::Redo.shown(&mac), Some(key(SHIFT_COMMAND, Key::Z)));
        // `KEYNAME.Del`: ⌫ on macOS (its Backspace), Del elsewhere (Delete); F2 as it is.
        assert_eq!(Command::Delete.caps(&mac), ["⌫"]);
        assert_eq!(Command::Delete.caps(&nix), ["Del"]);
        assert_eq!(Command::Delete.caps(&windows), ["Del"]);
        assert_eq!(Command::Rename.caps(&mac), ["F2"]);
        assert_eq!(Command::Rename.caps(&nix), ["F2"]);
    }

    #[test]
    fn pressed_finds_an_exact_chord_only_freshly_with_exactly_its_modifiers_and_a_key_as_egui_does()
    {
        // Ctrl as the platform's keyboard sends it off macOS: Ctrl, and Command with it.
        let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
        let key = |key: Key, modifiers: Modifiers, pressed: bool| egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers,
        };
        let down = |pressed: Key, modifiers: Modifiers| key(pressed, modifiers, true);
        let up = |released: Key, modifiers: Modifiers| key(released, modifiers, false);
        // Whether `command` was pressed in a frame of `events` on `ctx`, whose keys held
        // down from frames before make a press of one of them egui's repeat of it.
        let frame = |ctx: &egui::Context, command: Command, events: Vec<egui::Event>| {
            let mut found = false;
            ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| found = pressed(ui.ctx(), command),
            )
            .textures_delta
            .clear();
            found
        };
        // The same, in a frame of its own, no key held before it.
        let pressed_in = |command: Command, events: Vec<egui::Event>| {
            frame(&on(OperatingSystem::Nix), command, events)
        };
        // `Chord::Exact`: the key alone, freshly pressed. Rename's F2 (the prototype's
        // `CMD.rename`), and Delete's ⌫ and Del, either of them.
        assert!(pressed_in(
            Command::Rename,
            vec![down(Key::F2, Modifiers::NONE)]
        ));
        assert!(pressed_in(
            Command::Delete,
            vec![down(Key::Backspace, Modifiers::NONE)]
        ));
        assert!(pressed_in(
            Command::Delete,
            vec![down(Key::Delete, Modifiers::NONE)]
        ));
        // Its near misses: a modifier with it (Shift and Alt too, which egui's own match puts
        // aside), its release, another key, and the system's repeat of the key held down.
        for modifiers in [Modifiers::SHIFT, Modifiers::ALT, ctrl, Modifiers::MAC_CMD] {
            assert!(
                !pressed_in(Command::Rename, vec![down(Key::F2, modifiers)]),
                "F2 with {modifiers:?}"
            );
            assert!(
                !pressed_in(Command::Delete, vec![down(Key::Backspace, modifiers)]),
                "⌫ with {modifiers:?}"
            );
        }
        assert!(!pressed_in(
            Command::Rename,
            vec![up(Key::F2, Modifiers::NONE)]
        ));
        assert!(!pressed_in(
            Command::Rename,
            vec![down(Key::F3, Modifiers::NONE)]
        ));
        assert!(!pressed_in(
            Command::Delete,
            vec![down(Key::D, Modifiers::NONE)]
        ));
        let held = on(OperatingSystem::Nix);
        assert!(frame(
            &held,
            Command::Rename,
            vec![down(Key::F2, Modifiers::NONE)]
        ));
        assert!(
            !frame(&held, Command::Rename, vec![down(Key::F2, Modifiers::NONE)]),
            "the repeat of F2 held down"
        );
        // Let go and pressed again: fresh.
        assert!(frame(
            &held,
            Command::Rename,
            vec![up(Key::F2, Modifiers::NONE), down(Key::F2, Modifiers::NONE)]
        ));
        // A near miss before the chord in the frame hides it from none.
        assert!(pressed_in(
            Command::Rename,
            vec![
                down(Key::F2, Modifiers::SHIFT),
                up(Key::F2, Modifiers::SHIFT),
                down(Key::F2, Modifiers::NONE)
            ]
        ));
        // `Chord::Key`, as egui's `consume_shortcut` matches it: Save's Ctrl+S, an extra Shift
        // aside (so Save As is taken first) and a repeat too; never S alone, its release, or
        // Ctrl with another key.
        assert!(pressed_in(Command::Save, vec![down(Key::S, ctrl)]));
        assert!(pressed_in(
            Command::Save,
            vec![down(Key::S, ctrl | Modifiers::SHIFT)]
        ));
        let held = on(OperatingSystem::Nix);
        assert!(frame(&held, Command::Save, vec![down(Key::S, ctrl)]));
        assert!(
            frame(&held, Command::Save, vec![down(Key::S, ctrl)]),
            "the repeat of Ctrl+S held down"
        );
        assert!(!pressed_in(
            Command::Save,
            vec![down(Key::S, Modifiers::NONE)]
        ));
        assert!(!pressed_in(Command::Save, vec![up(Key::S, ctrl)]));
        assert!(!pressed_in(Command::Save, vec![down(Key::O, ctrl)]));
        // Nothing pressed, nothing found.
        assert!(!pressed_in(Command::Save, Vec::new()));
        assert!(!pressed_in(Command::Rename, Vec::new()));
    }

    #[test]
    fn whats_wrong_is_a_rebuild_command_with_no_keys_left_off_the_sheet() {
        // js/app.js's `CMD.whatsWrong`: "What's wrong", no keys, the Rebuild group, "Every
        // problem in the document"; after Stop rebuild, as the prototype orders its group.
        let entry = Command::WhatsWrong.entry();
        assert_eq!(entry.label, "What's wrong");
        assert_eq!(entry.group, Group::Rebuild);
        assert!(entry.keys.is_empty());
        assert_eq!(entry.description, Some("Every problem in the document"));
        let rebuild: Vec<Command> = REGISTRY
            .iter()
            .filter(|entry| entry.group == Group::Rebuild)
            .map(|entry| entry.command)
            .collect();
        assert_eq!(
            rebuild,
            [
                Command::Rebuild,
                Command::RebuildAll,
                Command::Reload,
                Command::Stop,
                Command::WhatsWrong
            ]
        );
        assert_eq!(
            Command::WhatsWrong.caps(&on(OperatingSystem::Nix)),
            Vec::<String>::new()
        );
    }

    #[test]
    fn the_filter_finds_by_name_description_or_key_its_case_aside() {
        let nix = on(OperatingSystem::Nix);
        let mac = on(OperatingSystem::Mac);
        let found = |ctx: &egui::Context, query: &str| -> Vec<Command> {
            REGISTRY
                .iter()
                .filter(|entry| finds(ctx, entry, query))
                .map(|entry| entry.command)
                .collect()
        };
        assert_eq!(found(&nix, "").len(), REGISTRY.len());
        assert_eq!(found(&nix, "  ").len(), REGISTRY.len());
        // Revert to saved's name has it too.
        assert_eq!(
            found(&nix, "SAVE"),
            [Command::Save, Command::SaveAs, Command::Revert]
        );
        assert_eq!(found(&nix, "f6"), [Command::Fit]);
        assert_eq!(found(&nix, "ctrl+b"), [Command::Rebuild]);
        assert_eq!(found(&nix, "shift+b"), [Command::RebuildAll]);
        // Command first, then Shift, as every cap is ordered (the prototype's `Mod Shift`).
        assert_eq!(found(&mac, "⌘b"), [Command::Rebuild]);
        assert_eq!(found(&mac, "⌘⇧b"), [Command::RebuildAll]);
        assert_eq!(found(&nix, "cache"), [Command::RebuildAll]);
        assert_eq!(found(&nix, "middle-drag"), [Command::Orbit, Command::Pan]);
        assert!(found(&nix, "no such thing").is_empty());
        // A held key's caps, as the sheet shows them, and its words: Sketch without
        // relations alone has "hold" (its caps; "Holding" in its words too).
        assert_eq!(found(&nix, "ctrl+hold"), [Command::NoRelations]);
        assert_eq!(found(&mac, "⌘hold"), [Command::NoRelations]);
        assert_eq!(found(&nix, "hold"), [Command::NoRelations]);
        assert_eq!(found(&mac, "relations"), [Command::NoRelations]);
    }

    #[test]
    fn a_held_chord_is_never_a_keys_press() {
        // Sketch without relations is Ctrl held as the pointer acts: no key of its own, so
        // nothing a frame brings (Ctrl down alone, a Ctrl+key, a Ctrl+click, a key with
        // every modifier) is its press, and nothing is taken for it. Ctrl as the platform's
        // keyboard sends it off macOS, Ctrl and Command, and ⌘ on macOS.
        for (os, held) in [
            (OperatingSystem::Nix, Modifiers::CTRL | Modifiers::COMMAND),
            (
                OperatingSystem::Mac,
                Modifiers::MAC_CMD | Modifiers::COMMAND,
            ),
        ] {
            let ctx = on(os);
            let every = Modifiers::CTRL | Modifiers::COMMAND | Modifiers::SHIFT | Modifiers::ALT;
            let frames: Vec<Vec<egui::Event>> = vec![
                vec![egui::Event::ModifiersChanged(held)],
                vec![egui::Event::Key {
                    key: Key::L,
                    physical_key: Some(Key::L),
                    pressed: true,
                    repeat: false,
                    modifiers: held,
                }],
                vec![
                    egui::Event::PointerMoved(egui::pos2(10.0, 10.0)),
                    egui::Event::PointerButton {
                        pos: egui::pos2(10.0, 10.0),
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: held,
                    },
                ],
                vec![egui::Event::Key {
                    key: Key::Enter,
                    physical_key: Some(Key::Enter),
                    pressed: true,
                    repeat: true,
                    modifiers: every,
                }],
            ];
            for events in frames {
                let (mut found, mut taken) = (false, false);
                ctx.run_ui(
                    egui::RawInput {
                        events: events.clone(),
                        ..Default::default()
                    },
                    |ui| {
                        found = pressed(ui.ctx(), Command::NoRelations);
                        taken = take(ui, Command::NoRelations);
                    },
                )
                .textures_delta
                .clear();
                assert!(!found && !taken, "{os:?}: {events:?}");
            }
        }
    }

    #[test]
    fn reload_is_command_r_beside_rebuild_and_r_alone_stays_sketch_modes_rectangle() {
        // Trevin's ask of 2026-11-09: ⌘R on macOS, Ctrl+R elsewhere, in the Rebuild group
        // after Rebuild everything; R alone is sketch mode's Rectangle (the prototype's
        // `sRect`), and neither is the other.
        assert_eq!(Command::Reload.label(), "Reload");
        assert_eq!(Command::Reload.entry().group, Group::Rebuild);
        let at = |command: Command| {
            REGISTRY
                .iter()
                .position(|entry| entry.command == command)
                .unwrap()
        };
        assert_eq!(at(Command::Reload), at(Command::RebuildAll) + 1);
        assert_eq!(Command::Reload.caps(&on(OperatingSystem::Mac)), ["⌘", "R"]);
        assert_eq!(
            Command::Reload.caps(&on(OperatingSystem::Nix)),
            ["Ctrl", "R"]
        );
        assert_eq!(
            Command::Reload.caps(&on(OperatingSystem::Windows)),
            ["Ctrl", "R"]
        );
        assert_eq!(Command::Rectangle.caps(&on(OperatingSystem::Mac)), ["R"]);
        let key = |modifiers: Modifiers| egui::Event::Key {
            key: Key::R,
            physical_key: Some(Key::R),
            pressed: true,
            repeat: false,
            modifiers,
        };
        let pressed_on = |os: OperatingSystem, command: Command, modifiers: Modifiers| {
            let ctx = on(os);
            let mut found = false;
            ctx.run_ui(
                egui::RawInput {
                    events: vec![key(modifiers)],
                    ..Default::default()
                },
                |ui| found = pressed(ui.ctx(), command),
            )
            .textures_delta
            .clear();
            found
        };
        // ⌘R as macOS sends it, Ctrl+R as the others do (Ctrl, and Command with it).
        let mac_command = Modifiers::MAC_CMD | Modifiers::COMMAND;
        let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
        for (os, command) in [
            (OperatingSystem::Mac, mac_command),
            (OperatingSystem::Nix, ctrl),
            (OperatingSystem::Windows, ctrl),
        ] {
            assert!(pressed_on(os, Command::Reload, command), "{os:?}");
            assert!(!pressed_on(os, Command::Rectangle, command), "{os:?}");
            assert!(
                pressed_on(os, Command::Rectangle, Modifiers::NONE),
                "{os:?}"
            );
            assert!(!pressed_on(os, Command::Reload, Modifiers::NONE), "{os:?}");
        }
    }
}
