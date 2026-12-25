//! The app (docs/design/m5.0-app.md, sections 2 to 4): one `Sessions`, a tab for each open
//! document, and the frame loop. Each frame polls only what answers at once (`status`,
//! `published`, and each command's `try_take`), starts the commands the person asks for,
//! and draws; it never waits on a command (invariant 4). The core's waker asks for the
//! frame after anything changes, and with nothing pending one frame a second compares the
//! files on disk.

use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use eframe::egui::{self, Key, Modifiers, Ui};
use silico_core::command::{Closed, Opened, Response, Running, SessionId, Sessions};
use silico_core::disk::{DISK_CHECK_INTERVAL, Disk};
use silico_core::kernel::Clients;

use crate::banner::{self, Banner, Style, Tone};
use crate::bar;
use crate::browse::{self, Ask, Browse, Browsing, Pick};
use crate::changes::{self, Changes};
use crate::export::{self, ExportForm, Shown};
use crate::icons::Icon;
use crate::modal::{self, Button, Kind};
use crate::pane_widths::{KeptLayout, Widths};
use crate::panes::{self, Pane, Panes};
use crate::properties;
use crate::recent::Recents;
use crate::search::{self, Search};
use crate::sheet::{self, Sheet};
use crate::shortcuts::{self, Command};
use crate::sketch::{self, bar::BarAction};
use crate::start::{self, Warm};
use crate::tab::{DiskChoice, StoppedAt, Tab, TimelineStep, said};
use crate::theme::{self, FieldKind};
use crate::thumbs::Thumbs;
use crate::toast::{Toast, Toasts};
use crate::toolbar;

/// How long past [`DISK_CHECK_INTERVAL`] the idle frame comes: a comparison is due once the
/// last one ended a whole interval ago, so a frame exactly an interval after the one that
/// started it would come a little early, and the next comparison a whole interval late
/// (#267's idle cadence). This much covers a comparison's own read on any likely file.
pub const IDLE_MARGIN: Duration = Duration::from_millis(100);

/// The delay of the frame the app asks for when nothing it waits on has answered: one each
/// [`DISK_CHECK_INTERVAL`], whose `status` starts the next comparison (section 3, *Idle*).
pub const IDLE_FRAME: Duration = DISK_CHECK_INTERVAL.saturating_add(IDLE_MARGIN);

/// What F5 says (the prototype's toast, interact.js): SolidWorks' key for its filter
/// toolbar, which the app has none of (DESIGN.md, open question 2).
pub const FILTERS_SAID: &str =
    "F5 shows the selection filters. They live in the toolbar, under SELECT.";

/// The wall clock the start page says each recent document's time against: a test's, to set
/// by hand, or [`system_time`]. None when it gives no time, and then no time is said.
pub type WallClock = Arc<dyn Fn() -> Option<jiff::Timestamp> + Send + Sync>;

/// The system's clock as a time, if it can be one (jiff's `Timestamp::now` would panic on a
/// clock outside its range).
pub fn system_time() -> Option<jiff::Timestamp> {
    jiff::Timestamp::try_from(std::time::SystemTime::now()).ok()
}

/// What's said of a path that can't be used because it isn't UTF-8 (an Open's pick, a drop).
fn not_utf8(path: &std::ffi::OsStr) -> String {
    format!(
        "{} can't be used: its path isn't UTF-8",
        std::path::Path::new(path).display()
    )
}

/// What Reload says with a feature dialog open (⌘R, Ctrl+R elsewhere): as Rebuild everything
/// does nothing in a dialog, the dialog's OK or Cancel comes first.
pub const RELOAD_IN_DIALOG: &str = "Finish or cancel the dialog first: Reload drops what it holds.";

/// What the toast says once a stop the person asked for has stopped the rebuild (the
/// prototype's `stopRebuild`): how far it got, as `status` counts the plan's steps, if it
/// says, and the key that starts it again, `keys` (Rebuild's, `Ctrl+B`, `⌘B` on macOS).
pub fn stopped_words(at: StoppedAt, keys: &str) -> String {
    match at {
        StoppedAt::Step { done, steps } => {
            format!("Rebuild stopped at step {done} of {steps}. Rebuild ({keys}) resumes it.")
        }
        StoppedAt::Uncounted => format!("Rebuild stopped. Rebuild ({keys}) resumes it."),
    }
}

/// The selection filters' keys pressed this frame, X, E, and V (`crate::shortcuts`), each
/// taken and its kind given, in that order; none taken while a sketch is open (`in_sketch`),
/// whose X is Construction and whose picking is its own. `queued`, a command the search ran,
/// counts as its keys pressed.
pub fn filter_keys(
    ui: &mut Ui,
    in_sketch: bool,
    queued: Option<Command>,
) -> Vec<toolbar::FilterKind> {
    if in_sketch {
        return Vec::new();
    }
    [
        (Command::FilterFace, toolbar::FilterKind::Faces),
        (Command::FilterEdge, toolbar::FilterKind::Edges),
        (Command::FilterVertex, toolbar::FilterKind::Vertices),
    ]
    .into_iter()
    .filter(|(command, _)| shortcuts::take(ui, *command) | (queued == Some(*command)))
    .map(|(_, kind)| kind)
    .collect()
}

/// What Revert to saved's question says it does ([`Asking::Revert`]), in Close's words.
const REVERT_DROPS: &str = "It has unsaved edits. Reverting to the saved file drops them.";

/// Revert to saved's question's button that drops the edits, in Reload's words.
const REVERT_DISCARD: &str = "Revert, discard my edits";

/// Whether Revert to saved is on for `tab` (the File menu's, and the search's): with edits
/// (its transaction), but not while the tab closes, whose close drops them already.
fn revertible(tab: &Tab) -> bool {
    tab.transaction && !tab.closing()
}

/// `f` given the toolbar's view of `tab` (`toolbar::Shown`), the tab shown if there is one:
/// what the toolbar draws, and what the command search reads of its buttons.
fn toolbar_shown<R>(tab: Option<&Tab>, f: impl FnOnce(&toolbar::Shown<'_>) -> R) -> R {
    let can_open = |kind| tab.is_some_and(|tab| tab.can_create(kind));
    let why_closed = |kind| tab.and_then(|tab| tab.why_closed(kind));
    f(&toolbar::Shown {
        in_sketch: tab.is_some_and(Tab::in_sketch),
        create_sketch: Some(tab.is_some_and(Tab::can_sketch)),
        picking: tab.is_some_and(|tab| tab.plane_pick.is_some()),
        can_open: &can_open,
        why_closed: &why_closed,
        selected: tab.is_some_and(Tab::selection_clearable),
        filter: tab.map_or_else(crate::selection::Filter::default, |tab| {
            tab.selection().filter
        }),
        tool: tab
            .and_then(|tab| tab.sketch.as_ref())
            .and_then(|mode| mode.tools.choice()),
        construction: tab
            .and_then(|tab| tab.sketch.as_ref())
            .is_some_and(|mode| mode.settings.construction),
    })
}

/// What a click on the toolbar asked (`act`), done to `tab`, as the toolbar's button or the
/// command search, which runs the same buttons, asks it. Whether the frame after is to be
/// asked for.
fn toolbar_act<P: Clients + 'static>(
    tab: &mut Tab,
    sessions: &Arc<Sessions<P>>,
    remembered: &crate::dialog::Remembered,
    act: toolbar::Act,
) -> bool {
    match act {
        toolbar::Act::Dialog(kind) => {
            tab.open_dialog(sessions, kind, remembered);
            true
        }
        toolbar::Act::ClearSelection => {
            tab.selection_mut().clear();
            false
        }
        toolbar::Act::Filter(kind) => {
            let selection = tab.selection_mut();
            selection.filter = kind.toggled(selection.filter);
            false
        }
        toolbar::Act::AllFilters => {
            tab.selection_mut().filter = crate::selection::Filter::default();
            false
        }
        toolbar::Act::CreateSketch => {
            tab.begin_plane_pick();
            true
        }
        toolbar::Act::FinishSketch => {
            tab.finish_sketch(sessions, true);
            true
        }
        toolbar::Act::SketchTool(choice) => {
            tab.sketch_toggle(choice);
            false
        }
        toolbar::Act::Construction => {
            tab.sketch_construction(sessions);
            true
        }
        toolbar::Act::Relate(relation) => {
            tab.sketch_relate(sessions, relation);
            true
        }
    }
}

/// Whether Save is on for `tab` (the app bar's Save, its keys, and the search's): off while a
/// dialog or a sketch is open, its OK or Finish, or its Cancel, ending its edits first; on
/// for an untitled part with no edits too, its first save writing it, but not while it
/// closes or a Save As of its runs.
fn save_offered(tab: &Tab) -> bool {
    !tab.editing()
        && if tab.is_untitled() {
            !tab.closing() && !tab.saving_as()
        } else {
            tab.unsaved()
        }
}

/// Where F2 renames, and Del deletes, the feature selected in `tab`: where it was selected,
/// but in the timeline for a row of a browser collapsed (`collapsed`) since, where its
/// field can be seen.
fn key_place(tab: &Tab, collapsed: bool) -> crate::feature_menu::Place {
    match tab.selected_in {
        crate::feature_menu::Place::Browser if collapsed => crate::feature_menu::Place::Timeline,
        place => place,
    }
}

/// What the search says of a document's command with no document shown (the start page).
pub const NO_DOCUMENT: &str = "No document open";

/// The timeline's arrows pressed this frame (interact.js's `keydown`: → and ←), each taken,
/// in the order pressed: a press and each repeat of one held down, as a browser's list
/// walks; with Shift too, as the prototype takes them, but never with Alt, Ctrl or Command
/// (the prototype's `altKey` and `isMod` go elsewhere).
fn timeline_steps(ui: &mut Ui) -> Vec<TimelineStep> {
    ui.input_mut(|input| {
        let mut steps = Vec::new();
        input.events.retain(|event| match event {
            egui::Event::Key {
                key: key @ (Key::ArrowRight | Key::ArrowLeft),
                pressed: true,
                modifiers,
                ..
            } if !modifiers.alt && !modifiers.ctrl && !modifiers.command && !modifiers.mac_cmd => {
                steps.push(if *key == Key::ArrowRight {
                    TimelineStep::Next
                } else {
                    TimelineStep::Previous
                });
                false
            }
            _ => true,
        });
        steps
    })
}

/// Whether Enter, pressed this frame, is an open dialog's OK, taking it if so: while typing
/// in a field or with nothing focused (a focused button's or checkbox's Enter is its own
/// click), and only a fresh press, never the system's repeat of one held down (an Enter held
/// on the menu item that opened the dialog would otherwise go on to be its OK).
fn enter_is_ok(ui: &mut Ui) -> bool {
    // Only a focus inside the dialog counts: one left on a widget no longer drawn (the
    // menu item that opened it), or behind a modal (the menu button it went back to), takes
    // no Enter of its own.
    let focused = ui.memory(|memory| memory.focused()).filter(|id| {
        ui.ctx().read_response(*id).is_some_and(|response| {
            ui.memory(|memory| memory.allows_interaction(response.layer_id))
        })
    });
    if !focused.is_none_or(|id| egui::TextEdit::load_state(ui.ctx(), id).is_some()) {
        return false;
    }
    ui.input_mut(|input| {
        let mut pressed = false;
        input.events.retain(|event| {
            let fresh = matches!(
                event,
                egui::Event::Key {
                    key: Key::Enter,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } if modifiers.matches_logically(Modifiers::NONE)
            );
            pressed |= fresh;
            !fresh
        });
        pressed
    })
}

/// Sketch mode's tools' commands in the registry (the prototype's keys, DESIGN.md
/// *Keyboard*: L line, R rectangle, C circle, A arc, P point, T trim, and D Smart
/// Dimension), each the tool its SKETCH tab's button chooses (`crate::toolbar`).
const SKETCH_TOOLS: [(Command, sketch::tools::Choice); 7] = {
    use silico_core::sketch_tools::ToolKind;
    use sketch::tools::Choice;
    [
        (Command::Line, Choice::Draw(ToolKind::Line)),
        (Command::Rectangle, Choice::Draw(ToolKind::CornerRectangle)),
        (Command::Circle, Choice::Draw(ToolKind::Circle)),
        (Command::Arc, Choice::Draw(ToolKind::ThreePointArc)),
        (Command::Point, Choice::Draw(ToolKind::Point)),
        (Command::Trim, Choice::Trim),
        (Command::Dimension, Choice::Dimension),
    ]
};

/// Where sketch mode's panels stand in the canvas, as the prototype's: the sketch bar below
/// its top, centred; the palette at its right, below the ViewCube, as far from the canvas's
/// right (and, at most, its bottom) as `PALETTE_MARGIN`.
const SKETCH_BAR_FROM_TOP: f32 = 10.0;
/// The least the sketch bar stands in from the canvas's left, as far as it stands below its
/// top, and from its right, clear of the ViewCube as a banner is (#466).
const SKETCH_BAR_FROM_SIDE: f32 = SKETCH_BAR_FROM_TOP;
const SKETCH_BAR_FROM_RIGHT: f32 = theme::BANNER_MARGIN_RIGHT;
const PALETTE_MARGIN: f32 = 12.0;
const PALETTE_FROM_CORNER: egui::Vec2 =
    egui::Vec2::new(-PALETTE_MARGIN - theme::SKETCH_PALETTE_WIDTH, 118.0);

/// Where the sketch bar showing `bar` stands over `canvas`, its top left, and the most it may
/// be wide ([`sketch_bar_room`], [`sketch_bar_left`]), from its widths laid out in the
/// app's style.
fn sketch_bar_place(
    ctx: &egui::Context,
    canvas: egui::Rect,
    bar: &sketch::bar::BarView,
) -> (egui::Pos2, f32) {
    let style = ctx.global_style();
    let rest = sketch::bar::rest_width(ctx, &style, bar);
    let most = sketch_bar_room(canvas.width(), rest);
    let width = sketch::bar::bar_width(ctx, &style, bar, most);
    let left = sketch_bar_left(canvas, width);
    // On a whole pixel, down, so the area's own rounding to pixels never moves it right.
    let ppp = ctx.pixels_per_point();
    let left = (left * ppp).floor() / ppp;
    (egui::pos2(left, canvas.top() + SKETCH_BAR_FROM_TOP), most)
}

/// The most the sketch bar may be wide over a canvas `canvas_width` wide, all of it but its
/// name `rest` wide: the room between [`SKETCH_BAR_FROM_SIDE`] from the canvas's left and
/// [`SKETCH_BAR_FROM_RIGHT`] from its right, clear of the ViewCube as a banner is
/// (`crate::banner`); or, where that room is narrower, the rest and the name's least
/// ([`sketch::bar::NAME_LEAST`]), so a usual name is whole.
fn sketch_bar_room(canvas_width: f32, rest: f32) -> f32 {
    let clear = canvas_width - SKETCH_BAR_FROM_SIDE - SKETCH_BAR_FROM_RIGHT;
    clear.max(rest + sketch::bar::NAME_LEAST)
}

/// The sketch bar's left over `canvas`, the bar `width` wide: centred, moved left as far as
/// keeps its right [`SKETCH_BAR_FROM_RIGHT`] from the canvas's right, but never nearer the
/// canvas's left than [`SKETCH_BAR_FROM_SIDE`]. A bar wider than that room runs right from
/// there, over the ViewCube only as far as it must.
fn sketch_bar_left(canvas: egui::Rect, width: f32) -> f32 {
    let centred = canvas.center().x - width / 2.0;
    let clear_of_cube = canvas.right() - SKETCH_BAR_FROM_RIGHT - width;
    centred
        .min(clear_of_cube)
        .max(canvas.left() + SKETCH_BAR_FROM_SIDE)
}

/// The bands sketch mode's panels cover, in pixels at `pixels_per_point`: from the canvas's
/// top to as far below the sketch bar as it stands below the top, and from the canvas's
/// right to as far left of the palette as it stands in from the right. A fit in sketch mode
/// keeps its box out of them (`navigate::Inset`). Measured from the bar and the palette as
/// the last frame drew them over `canvas`, so a band is what's on the screen; before they've
/// been drawn, from where they're placed and their sizes.
fn sketch_inset(
    pixels_per_point: f32,
    canvas: Option<egui::Rect>,
    panels: Option<sketch::Panels>,
) -> crate::navigate::Inset {
    let (top, right) = match (canvas, panels) {
        (Some(canvas), Some(sketch::Panels { bar, palette })) => (
            (bar.bottom() - canvas.top()) + (bar.top() - canvas.top()),
            (canvas.right() - palette.left()) + (canvas.right() - palette.right()),
        ),
        _ => (
            2.0 * SKETCH_BAR_FROM_TOP + theme::SKETCH_BAR_HEIGHT,
            2.0 * PALETTE_MARGIN + theme::SKETCH_PALETTE_WIDTH,
        ),
    };
    // Up to a whole pixel, so a band covers its panel; a few hundred at most, and the cast
    // saturates past u32 anyway.
    let pixels = |points: f32| (points * pixels_per_point).ceil().max(0.0) as u32;
    crate::navigate::Inset {
        top: pixels(top),
        right: pixels(right),
        bottom: 0,
        left: 0,
    }
}

/// What the app is asking the person.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Asking {
    /// A path to open, typed: Open's fallback when its panel won't open.
    Open,
    /// Whether to save a changed document before closing it (docs/ux/solidworks.md, §6),
    /// by its session, whatever opens or closes meanwhile.
    Close(SessionId),
    /// Whether to save the changed documents before quitting.
    Quit,
    /// A path to save `session`'s document to, typed (Save As, and an untitled part's
    /// Save): the Save panel's fallback when it won't open. Then closed, if `then_close`
    /// (Close's or Quit's Save of an untitled part), whose Cancel refuses that close.
    SaveAs {
        session: SessionId,
        then_close: bool,
    },
    /// Whether to replace the file a typed Save As of `session`'s document found at
    /// `path`; then closed, if `then_close`.
    Replace {
        session: SessionId,
        path: String,
        then_close: bool,
    },
    /// What to export of session's document, and where (M5.12): the form is `export`.
    Export(SessionId),
    /// What changed on disk while `session`'s edits are held (DESIGN.md, 6d's Show
    /// changes): the tab's `held_changes`.
    Changes(SessionId),
    /// Whether to drop `session`'s unsaved edits to reload its file (Reload, Trevin's ask of
    /// 2026-11-09), naming them: the tab's `held_changes`' own.
    Reload(SessionId),
    /// Whether to drop `session`'s unsaved edits to go back to its file (Revert to saved,
    /// [`App::revert`]), as Close and Reload ask before they drop them.
    Revert(SessionId),
}

/// How long a close waits for its tabs' changes to be answered before it asks all the same,
/// in seconds (Fable, 2026-12-24, #802): most are by then, so the question comes ready to
/// answer.
const CLOSE_WAIT: f64 = 0.25;

/// Which close is asked for, or held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Held {
    /// The tab's of that session.
    Tab(SessionId),
    /// The window's, which closes every tab.
    Window,
}

impl Held {
    /// Whether it closes the tab of session `id`.
    fn closes(self, id: SessionId) -> bool {
        self == Held::Window || self == Held::Tab(id)
    }

    /// The question it asks.
    fn question(self) -> Asking {
        match self {
            Held::Tab(id) => Asking::Close(id),
            Held::Window => Asking::Quit,
        }
    }
}

/// What's on top of the window (#487): nothing, or the modal open there. In the order they
/// stack, the lowest first, each drawn under any after it: what's drawn at a level takes
/// input only while nothing after it is open, and everything under the one on top is inert
/// (`modal::inert`), as SolidWorks' and Fusion's modals leave the window behind them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum OnTop {
    /// No modal: the window takes input.
    Window,
    /// The over-define prompt (SD7), drawn with sketch mode's canvas.
    Offer,
    /// The shortcut sheet.
    Sheet,
    /// What's Wrong.
    WhatsWrong,
    /// The command search (`S`), which a question asked or an over-define offer come
    /// meanwhile closes (`after_drawing`).
    Search,
    /// What the app is asking ([`Asking`]), drawn last, over everything.
    Asking,
}

/// The name of the modal of what the app is asking.
const ASKING: &str = "asking";

impl OnTop {
    /// The layer egui draws the modal on: none for the window.
    fn layer(self) -> Option<egui::LayerId> {
        let id = match self {
            OnTop::Window => return None,
            OnTop::Offer => sketch::dimension::offer_id(),
            OnTop::Sheet => sheet::id(),
            OnTop::WhatsWrong => crate::whats_wrong::id(),
            OnTop::Search => search::id(),
            OnTop::Asking => egui::Id::new(ASKING),
        };
        Some(egui::LayerId::new(egui::Order::Foreground, id))
    }
}

/// The document's keys taken this frame ([`App::command_keys`]), and the tab shown as they
/// came, acted on where each came among the frame's events ([`App::act_document_keys`]):
/// one after the frame's first left release once the canvas has had it, so an edit that
/// release made (a line let go, a Finish clicked) is saved, undone, finished, or asked
/// about, as an edit made before the frame is (#523); one before it as it's taken, before
/// the canvas has the release (#535's review).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DocumentKeys {
    tab: SessionId,
    /// ⌘S (Ctrl+S): Save, or an untitled part's Save panel.
    save: bool,
    /// ⌘↵ (Ctrl+Enter): Finish Sketch.
    finish: bool,
    /// ⌘Z: Undo.
    undo: bool,
    /// ⌘⇧Z or Ctrl+Y: Redo.
    redo: bool,
    /// ⌘R: Reload.
    reload: bool,
    /// ⌘W: Close.
    close: bool,
}

impl DocumentKeys {
    /// Whether any key is here.
    fn any(&self) -> bool {
        self.save || self.finish || self.undo || self.redo || self.reload || self.close
    }
}

/// What a native dialog's answer goes to.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Browsed {
    /// The path field of the question it was asked from (its Browse…), if that question is
    /// still asked when it comes.
    Field(Asking),
    /// Open's own panel (File > Open…, Command+O, the start page's Open…): the file picked
    /// is opened, whatever is asked meanwhile.
    Open,
    /// The Save panel of `session`'s document (Save As, and an untitled part's Save): its
    /// document saved as the file picked, if its tab is still open and not closing, then
    /// closed if `then_close`; a cancel, if it was to close, refuses the close.
    SaveAs {
        session: SessionId,
        then_close: bool,
    },
}

/// What an open was asked for: the document at a path, or an untitled part, shown by the
/// name it was given.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Part {
    File(String),
    Untitled(String),
}

impl Part {
    /// The path asked for: none for an untitled part.
    fn path(&self) -> Option<&str> {
        match self {
            Part::File(path) => Some(path),
            Part::Untitled(_) => None,
        }
    }
}

/// An open under way: its number, the order it was asked in, what it was asked for, and its
/// command, running.
struct Opening<R = Running<Opened>> {
    number: u64,
    part: Part,
    running: R,
}

/// An open that answered: its number, what it was asked for, and its answer.
type Answered<T = Response<Opened>> = (u64, Part, T);

/// The opens under way split into those that have answered, each with its answer, and those
/// still pending, both in the order asked: every answered one taken at once, none waiting on
/// another, so an open stuck reading its file (on a network mount that stopped answering,
/// say) holds back no open asked after it.
fn split_answered<R, T>(
    opening: Vec<Opening<R>>,
    mut try_take: impl FnMut(R) -> Result<T, R>,
) -> (Vec<Answered<T>>, Vec<Opening<R>>) {
    let mut answered = Vec::new();
    let mut pending = Vec::new();
    for Opening {
        number,
        part,
        running,
    } in opening
    {
        match try_take(running) {
            Ok(answer) => answered.push((number, part, answer)),
            Err(running) => pending.push(Opening {
                number,
                part,
                running,
            }),
        }
    }
    (answered, pending)
}

/// The app's state: everything the window draws, and what it's waiting for.
pub struct App<P: Clients + 'static> {
    sessions: Arc<Sessions<P>>,
    tabs: Vec<Tab>,
    /// The tab shown, by its session.
    active: Option<SessionId>,
    opening: Vec<Opening>,
    /// The number the next open is asked with.
    next_open: u64,
    /// How many untitled parts New has asked for in this run: the next is named by one
    /// more, so no name is given twice in a run, whatever has closed since (macOS's rule).
    untitled: u64,
    /// The untitled parts whose Save panel a quit's Save all has still to open, in turn,
    /// one at a time: let go if the quit stops.
    quit_saves: VecDeque<SessionId>,
    /// Each tab's open number, by its session: the tabs stand in that order, the order their
    /// opens were asked in, whatever order they answered in (each session opens on a thread
    /// of its own); and an open answering after one asked later than it, whose tab is still
    /// open, isn't shown over that one.
    open_numbers: BTreeMap<SessionId, u64>,
    asking: Option<Asking>,
    /// The typed-path Open's field, kept from the last time it was open; and the typed Save
    /// As's, empty each time it opens.
    open_path: String,
    save_as_path: String,
    /// The export dialog's form, while it's open.
    export: Option<ExportForm>,
    /// The shortcut sheet, while it's open (DESIGN.md, state 7).
    sheet: Option<Sheet>,
    /// The command search, while it's open (`S`).
    search: Option<Search>,
    /// A command the search ran that its keys do: done next frame by the keys' own code, as
    /// a press of them is ([`command_keys`](Self::command_keys)).
    queued: Option<Command>,
    tree: egui_tiles::Tree<Pane>,
    /// The property panel's name field, while it's typed in.
    name: Option<panes::NameField>,
    /// The last refusal not of a tab's (an open's), as said to the person.
    message: Option<String>,
    /// The number of the open whose refusal `message` says: none if it says something else,
    /// or nothing.
    message_from: Option<u64>,
    /// Quitting: once every tab has closed, the window does.
    quitting: bool,
    /// Frames drawn: what the tests watch climb while commands are held.
    frames: u64,
    /// The values each kind of dialog was last OK'd with in this run, in any tab: a new
    /// one of that kind opens with them (SolidWorks' PropertyManager remembers its last
    /// used state for the session).
    remembered: crate::dialog::Remembered,
    /// Times the core's waker asked for a frame.
    wakes: Arc<AtomicU64>,
    waker_set: bool,
    /// Enter or Esc pressed this frame with a modal already open at its start: the modal's
    /// OK or Cancel, taken before anything else could read it.
    modal_key: Option<Key>,
    /// Each widget a modal took the keyboard's focus from (`App::frame`), and the modal on
    /// top as it did, the earliest first: given it back once that modal has gone, as
    /// SolidWorks' and Windows' dialogs give the focus back to the control that held it.
    focus_behind: Vec<(egui::Id, OnTop)>,
    /// The document's keys pressed this frame after its first left release, Save, Finish,
    /// Undo, Redo, Reload, and Close: acted on once the canvas has had the frame's events
    /// (`after_drawing`), so an edit that release made (a line's) is in what they act on, as
    /// an edit made before the frame is.
    document_keys: Option<DocumentKeys>,
    /// The canvas's place in the window, as the panes last laid it out: where sketch mode's
    /// palette floats.
    canvas: Option<egui::Rect>,
    /// What the viewport's renderer holds, and how its frames reach it (M5.6).
    drawing: crate::viewport::Drawing,
    /// What opens the native file dialogs, the Browse… buttons beside the path fields: none
    /// shown without it.
    browser: Option<Box<dyn Browse>>,
    /// The native dialog open, for what its answer goes to: the question it was asked from,
    /// if it's still asked when it comes, or Open, which opens it.
    browsing: Option<Browsing<Browsed>>,
    /// The folder of the last path a native dialog picked: where the next starts, if its
    /// document's folder isn't known.
    last_folder: Option<PathBuf>,
    /// The Home tab shown, over the open documents' (the start page, which shows anyway
    /// while none is open).
    home: bool,
    /// The tab last scrolled into view in the app bar: a tab shown since, by a click or an
    /// open, is scrolled to until it's in view, once.
    tab_in_view: Option<SessionId>,
    /// The documents opened lately, if the app keeps a list.
    recents: Option<Recents>,
    /// Whether the start page was shown last frame: shown again, its documents are looked
    /// for again (their times, and which are missing). True at first, as the list's thread
    /// looks for them as it starts.
    start_was_shown: bool,
    /// The wall clock the start page's times are said against.
    wall: WallClock,
    /// The start page's thumbnails, if the app keeps them.
    thumbs: Option<Thumbs>,
    /// Opens asked of documents whose sessions the thumbnails are still closing (their tabs
    /// gone), each path with `create`: sent once that close has answered.
    held_opens: Vec<(String, bool)>,
    /// The closes of sessions whose opens answered while a quit closed the tabs (`take_open`),
    /// never tabs: the window closes once they've answered too.
    late_closes: Vec<Running<Closed>>,
    /// The close asked for and not yet gone on with, if one is, its tabs' changes not all
    /// answered or its question up, and since when ([`resume_close`](App::resume_close)). It
    /// goes with `asking`: while that's a close's question, this is that close, and the time
    /// is no longer read.
    held_close: Option<(Held, f64)>,
    /// How high its question's line of what it waits for was drawn, if it was: its room kept
    /// once the line has gone, so no button moves.
    close_line: f32,
    /// The side panes' widths, as dragged, and where they're kept, if anywhere.
    columns: crate::columns::Columns,
    /// The warm start's state, if the app warms its workers.
    warm: Option<Warm>,
    /// The `silico` an MCP client is told to run (Copy MCP config).
    silico: String,
    /// The platform's Documents folder: the workspace Copy MCP config names when no
    /// document is shown and none listed in Recent will do.
    documents: Option<PathBuf>,
    /// What makes each tab's boxes for Select Other's cast, if not [`Pickable::new`]: a
    /// test's.
    ///
    /// [`Pickable::new`]: silico_render::render::Pickable::new
    boxing: Option<crate::boxes::Build>,
    /// The toasts shown over the canvas's bottom right (DESIGN.md's *Toasts*), each with
    /// when it was shown, by egui's clock: F5's word on where the filters are, a box's, an
    /// undo's, a save's, a stop's.
    toasts: Toasts,
    /// egui's clock at the start of the frame being drawn: when a toast said by a call
    /// given no context (an open refused while quitting, [`open`](Self::open)) is shown.
    /// Infinite while the window is hidden, for the next frame drawn.
    frame_time: f64,
}

/// A row of Show changes' "Their change (on disk)": the changed feature's name in the key
/// column, in the info tone (`.k`, `var(--outside)`), and the field and its values beside it.
fn theirs_row(row: &changes::Row) -> (String, egui::Color32, String) {
    (
        row.feature.clone(),
        theme::CHANGED_OUTSIDE,
        format!("{} · {}", row.field, row.text),
    )
}

/// A row of Show changes' "Your unsaved edits": "Edit" in the key column, and the feature,
/// the field, and its values beside it.
fn mine_row(row: &changes::Row) -> (String, egui::Color32, String) {
    (
        "Edit".to_owned(),
        theme::PROPERTY_KEY,
        format!("{} · {} · {}", row.feature, row.field, row.text),
    )
}

/// One of Show changes' lists (DESIGN.md, 6d), as its own diff answered: "Reading what
/// changed…" while it's asked; its rows (`.prop`, unpadded), each `row` giving its key, the
/// key's colour, and its value, then how many more; or its refusal, said, with its cause
/// under it (the reader's message, for a file on disk that doesn't read as a document).
/// `list` names its rows apart from the other list's.
fn held_list(
    ui: &mut egui::Ui,
    list: &str,
    changes: Option<&Changes>,
    row: fn(&changes::Row) -> (String, egui::Color32, String),
) {
    match changes {
        None | Some(Changes::Asking) => {
            modal::text(ui, "Reading what changed…", theme::MODAL_TEXT);
        }
        Some(Changes::Listed(listed)) => {
            // SEAM (M7.9): `diff`'s `parameters` aren't listed yet, so a change to the
            // parameters alone reads as no change (docs/roadmap/m7-parameters.md, M7.9).
            if listed.rows.is_empty() {
                modal::text(ui, "No feature changed.", theme::MODAL_TEXT);
            }
            for (at, change) in listed.rows.iter().enumerate() {
                let (key, colour, value) = row(change);
                properties::list_row(ui, (list, at), &key, colour, &value);
            }
            if let Some(more) = &listed.more {
                modal::text(ui, more, theme::MODAL_TEXT);
            }
        }
        Some(Changes::Refused { said, cause }) => {
            modal::text(ui, said, theme::ERROR_TEXT);
            if let Some(cause) = cause {
                modal::text(ui, cause, theme::ERROR_TEXT);
            }
        }
    }
}

impl<P: Clients + 'static> App<P> {
    /// An app on `sessions`, with no document open.
    pub fn new(sessions: Arc<Sessions<P>>) -> Self {
        App {
            sessions,
            tabs: Vec::new(),
            active: None,
            opening: Vec::new(),
            next_open: 0,
            untitled: 0,
            quit_saves: VecDeque::new(),
            open_numbers: BTreeMap::new(),
            asking: None,
            open_path: String::new(),
            save_as_path: String::new(),
            export: None,
            sheet: None,
            search: None,
            queued: None,
            tree: panes::layout(),
            name: None,
            message: None,
            message_from: None,
            quitting: false,
            frames: 0,
            remembered: crate::dialog::Remembered::default(),
            wakes: Arc::new(AtomicU64::new(0)),
            waker_set: false,
            modal_key: None,
            focus_behind: Vec::new(),
            document_keys: None,
            canvas: None,
            drawing: crate::viewport::Drawing::default(),
            browser: None,
            browsing: None,
            last_folder: None,
            home: false,
            tab_in_view: None,
            recents: None,
            start_was_shown: true,
            wall: Arc::new(system_time),
            thumbs: None,
            held_opens: Vec::new(),
            late_closes: Vec::new(),
            held_close: None,
            close_line: 0.0,
            columns: crate::columns::Columns::new(),
            warm: None,
            silico: "silico".to_owned(),
            documents: directories::UserDirs::new()
                .and_then(|dirs| dirs.document_dir().map(std::path::Path::to_path_buf)),
            toasts: Toasts::default(),
            frame_time: 0.0,
            boxing: None,
        }
    }

    /// The app, each tab's boxes for Select Other's cast (`crate::boxes`) made by `build`, on
    /// the tab's thread for them: a test's, to see where it runs and to hold it.
    #[must_use]
    pub fn boxing(mut self, build: crate::boxes::Build) -> Self {
        self.boxing = Some(build);
        self
    }

    /// The app, Copy MCP config falling back to `documents` as the workspace (else to the
    /// platform's Documents folder): a test's, or none.
    #[must_use]
    pub fn documents_folder(mut self, documents: Option<PathBuf>) -> Self {
        self.documents = documents;
        self
    }

    /// The app, its start page saying each recent document's time against `wall` (a test's
    /// clock), not the system's.
    #[must_use]
    pub fn dated(mut self, wall: WallClock) -> Self {
        self.wall = wall;
        self
    }

    /// The app, keeping the documents it opens in `recents`, which its start page lists.
    #[must_use]
    pub fn remembering(mut self, recents: Recents) -> Self {
        self.recents = Some(recents);
        self
    }

    /// The app, drawing a thumbnail of each document for its start page's Recent as its tab
    /// closes and as the start page is shown over it (`crate::thumbs`), kept by `thumbs`.
    #[must_use]
    pub fn thumbnailing(mut self, thumbs: Thumbs) -> Self {
        self.thumbs = Some(thumbs);
        self
    }

    /// The start page's thumbnails, if the app keeps them.
    pub fn thumbs(&self) -> Option<&Thumbs> {
        self.thumbs.as_ref()
    }

    /// The app, laying its side panes out as `layout` keeps them (their widths, and whether
    /// the browser is collapsed) once it has read them, and keeping there what each drag of
    /// a border, and each collapse or show of the browser, leaves.
    #[must_use]
    pub fn keeping_layout(mut self, layout: KeptLayout) -> Self {
        self.columns.keeping(layout);
        self
    }

    /// The side panes' widths, as dragged (or read, or the prototype's), each its border
    /// included: what [`keeping_layout`](Self::keeping_layout)' file keeps.
    pub fn pane_widths(&self) -> Widths {
        self.columns.chosen()
    }

    /// Whether the browser is collapsed to its strip (its chevrons, Collapse browser and Show
    /// browser): kept with the widths, in [`keeping_layout`](Self::keeping_layout)' file.
    pub fn browser_collapsed(&self) -> bool {
        self.columns.collapsed()
    }

    /// Where the side panes' widths are kept: nowhere (read at once, the prototype's) unless
    /// [`keeping_layout`](Self::keeping_layout) gave a file.
    pub fn kept_layout(&self) -> &KeptLayout {
        self.columns.kept()
    }

    /// The app, its status bar saying how `warm`, its workers' warm start, stands while no
    /// document is open.
    #[must_use]
    pub fn warming(mut self, warm: Warm) -> Self {
        self.warm = Some(warm);
        self
    }

    /// The app, Copy MCP config naming `silico` as the command to run (else `silico`, as
    /// found on the client's `PATH`).
    #[must_use]
    pub fn serving_with(mut self, silico: String) -> Self {
        self.silico = silico;
        self
    }

    /// Whether the start page is shown: the Home tab, or no document open.
    pub fn start_shown(&self) -> bool {
        self.home || self.tabs.is_empty()
    }

    /// The tab shown, if What's Wrong is open over it (not under the start page).
    fn whats_wrong_shown(&mut self) -> Option<&mut Tab> {
        if self.start_shown() {
            return None;
        }
        let at = self.active_place()?;
        self.tabs.get_mut(at).filter(|tab| tab.whats_wrong)
    }

    /// The tab shown, if its sketch mode's over-define prompt is open over it (not under
    /// the start page, where sketch mode's canvas isn't drawn).
    fn offer_shown(&mut self) -> Option<&mut Tab> {
        if self.start_shown() {
            return None;
        }
        let at = self.active_place()?;
        self.tabs.get_mut(at).filter(|tab| {
            tab.sketch
                .as_ref()
                .is_some_and(|mode| mode.offer().is_some())
        })
    }

    /// The modal on top of the window, if one is open: what's drawn under it is inert.
    fn on_top(&self) -> OnTop {
        if self.asking.is_some() {
            return OnTop::Asking;
        }
        if self.search.is_some() {
            return OnTop::Search;
        }
        let shown = if self.start_shown() {
            None
        } else {
            self.active_place().and_then(|at| self.tabs.get(at))
        };
        if shown.is_some_and(|tab| tab.whats_wrong) {
            OnTop::WhatsWrong
        } else if self.sheet.is_some() {
            OnTop::Sheet
        } else if shown
            .and_then(|tab| tab.sketch.as_ref())
            .is_some_and(|mode| mode.offer().is_some())
        {
            OnTop::Offer
        } else {
            OnTop::Window
        }
    }

    /// The documents opened lately, if the app keeps a list.
    pub fn recents(&self) -> Option<&Recents> {
        self.recents.as_ref()
    }

    /// The workspace Copy MCP config names ([`start::workspace`]): the folder of the
    /// document shown, else (none shown, or an untitled part, which has no folder) of the
    /// newest recent one found, else the Documents folder.
    fn workspace(&self) -> Option<PathBuf> {
        let shown = self
            .active_place()
            .and_then(|at| self.tabs.get(at))
            .and_then(|tab| tab.path.as_deref());
        let recents = self.recents.as_ref().map(Recents::list).unwrap_or_default();
        start::workspace(shown, recents, self.documents.as_deref())
    }

    /// The MCP config Copy MCP config copies: the `silico` it was given, serving
    /// [`workspace`](Self::workspace)'s folder, if there is one.
    pub fn mcp_config(&self) -> String {
        let workspace = self.workspace();
        start::mcp_config(
            &self.silico,
            workspace.as_deref().and_then(std::path::Path::to_str),
        )
    }

    /// The app, a Browse… button beside each path field opening `browser`'s file dialog:
    /// the platform's own ([`browse::Native`]), or a test's.
    #[must_use]
    pub fn browsing(mut self, browser: Box<dyn Browse>) -> Self {
        self.browser = Some(browser);
        self
    }

    /// The app, its viewport's frames drawn through `present` (M5.6): egui's paint callback
    /// on the GPU (`renderer::OnGpu`), or a test's own.
    #[must_use]
    pub fn presenting(mut self, present: Box<dyn crate::renderer::Present>) -> Self {
        self.drawing = crate::viewport::Drawing::new(present);
        self
    }

    /// The app with no renderer, for `why`: its viewport draws nothing, and says why.
    #[must_use]
    pub fn not_drawing(mut self, why: String) -> Self {
        self.drawing = crate::viewport::Drawing::unavailable(why);
        self
    }

    /// [`presenting`](Self::presenting), with `clock` saying the time the viewport waits on
    /// (a refused read's retry): a test's, to move by hand.
    #[must_use]
    pub fn presenting_clocked(
        mut self,
        present: Box<dyn crate::renderer::Present>,
        clock: silico_core::disk::Clock,
    ) -> Self {
        self.drawing = crate::viewport::Drawing::clocked(present, clock);
        self
    }

    /// The last refusal said that isn't a tab's (an open's).
    pub fn message(&self) -> Option<&str> {
        self.message.as_deref()
    }

    /// Frames drawn so far.
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// Times the core's waker asked for a frame.
    pub fn wakes(&self) -> u64 {
        self.wakes.load(Ordering::SeqCst)
    }

    /// The sessions the app runs its commands on.
    pub fn sessions(&self) -> &Arc<Sessions<P>> {
        &self.sessions
    }

    /// Each open document's tab, in the order their opens were asked in.
    pub fn tabs(&self) -> &[Tab] {
        &self.tabs
    }

    /// Each open document's tab, to act on as the window's controls do (a client driving
    /// the app without its window, a test).
    pub fn tabs_mut(&mut self) -> &mut [Tab] {
        &mut self.tabs
    }

    /// Opens the document at `path`, as the Open dialog does: a tab once it has opened. Of a
    /// document whose tab just closed while its session is still closing (its picture
    /// drawn first, `crate::thumbs`), once that close has answered, since the core refuses
    /// an open of a file another session holds. Every open goes through here (Open's panel
    /// and typed path, a recent document, a drop, an open held for a close): none while a
    /// quit closes the tabs ([`refused_quitting`](Self::refused_quitting)), which catches
    /// a panel or question open before the quit began, as Open itself is refused once it
    /// has (`ask_open`).
    pub fn open(&mut self, path: &str, create: bool) {
        if self.refused_quitting(|| {
            start::not_opened_quitting(&[crate::recent::name_of(path).to_owned()])
        }) {
            return;
        }
        if self
            .thumbs
            .as_ref()
            .is_some_and(|thumbs| thumbs.still_closing(path))
        {
            self.held_opens.push((path.to_owned(), create));
            return;
        }
        let running = self.sessions.open(path, create);
        self.opening(Part::File(path.to_owned()), running);
    }

    /// A new, untitled part (File > New, Command+N, the start page's New part, the app bar's
    /// New part): opened at once, asking nothing, with no file until its first save (`open`
    /// with no path). Named "Untitled", then "Untitled 2", "Untitled 3", and so on, one more
    /// each time, never a name given before in this run. Not while a quit closes the tabs
    /// ([`refused_quitting`](Self::refused_quitting)).
    pub fn new_part(&mut self) {
        if self.refused_quitting(|| start::NEW_PART_QUITTING.to_owned()) {
            return;
        }
        self.untitled += 1;
        let name = match self.untitled {
            1 => "Untitled".to_owned(),
            n => format!("Untitled {n}"),
        };
        let running = self.sessions.open_untitled();
        self.opening(Part::Untitled(name), running);
    }

    /// Whether a quit is closing the tabs, so nothing opens (New, Open, a recent document, a
    /// drop, an open held for a close): if so, `said` is shown in a toast, from the start of
    /// this frame ([`frame_time`](Self::frame_time)). A part or document
    /// opened then would be a tab the quit never closes, so the window would never close,
    /// and the quit, never ended, would refuse every later open. Every route that opens
    /// asks for the frame after, which shows the toast.
    fn refused_quitting(&mut self, said: impl FnOnce() -> String) -> bool {
        if self.quitting {
            self.toasts.push(Toast::info(said()), self.frame_time);
        }
        self.quitting
    }

    /// The open of `part`, `running`, numbered in the order asked: a tab once it opens.
    fn opening(&mut self, part: Part, running: Running<Opened>) {
        let number = self.next_open;
        self.next_open += 1;
        self.opening.push(Opening {
            number,
            part,
            running,
        });
    }

    /// One frame: every tab polled, the person's input taken, and the window drawn.
    pub fn frame(&mut self, ui: &mut Ui) {
        self.frames += 1;
        if !self.waker_set {
            // The core's waker asks egui for a frame, off the UI thread, never drawing.
            let ctx = ui.ctx().clone();
            let wakes = Arc::clone(&self.wakes);
            self.sessions.on_change(move || {
                wakes.fetch_add(1, Ordering::SeqCst);
                ctx.request_repaint();
            });
            // And the threads that keep the recent documents and the panes' widths, and warm
            // the workers.
            if let Some(recents) = &self.recents {
                recents.waking(ui.ctx());
            }
            if let Some(thumbs) = &self.thumbs {
                thumbs.waking(ui.ctx());
            }
            self.columns.waking(ui.ctx());
            if let Some(warm) = &self.warm {
                warm.waking(ui.ctx());
            }
            self.waker_set = true;
        }
        self.frame_time = ui.input(|input| input.time);
        self.poll(self.frame_time);
        let start_shown = self.start_shown();
        if let Some(thumbs) = &mut self.thumbs {
            thumbs.frame(
                ui.ctx(),
                &self.sessions,
                &mut self.tabs,
                self.recents.as_ref(),
                start_shown,
                // A quit draws nothing: the window closes with its last tab, before a picture
                // could be written. Its question counts, since its answer closes tabs at once.
                self.quitting || matches!(self.asking, Some(Asking::Quit)),
            );
        }
        // An open held for a session closing: sent once it has closed.
        let held = std::mem::take(&mut self.held_opens);
        for (path, create) in held {
            self.open(&path, create);
        }
        // The candidate a card's row was hovered on last frame, lit in the canvas from now.
        for tab in &mut self.tabs {
            if tab.take_candidate_hover() {
                ui.ctx().request_repaint();
            }
        }
        // A name being typed, clicked away from: sent before any control the click lands on
        // acts, so it comes first in the tab's queue.
        let renamed = self.rename_clicked_away(ui.ctx());
        let (mut next_frame, dialog_key) = self.keys(ui);
        // Files dropped on the window, opened as Open's pick is.
        next_frame |= self.take_drops(ui);
        // Under a modal (the shortcut sheet, What's Wrong, and the over-define prompt too; one
        // its keys just opened, `?`, as well), the window takes no input (#487): drawn inert,
        // so no button behind it is clicked, by the pointer or through the accessibility tree,
        // where each is off; the keys are the modal's (`keys`). What it holds goes on: its
        // tabs polled, rebuilt, and watched on disk as ever. The canvas's Select Other and
        // sketch mode's canvas menu close, and so does any egui menu open (the File menu, a
        // feature's), whose items would stand over the window on a layer of their own; sketch
        // mode's floating panels are drawn inert (`sketch_canvas`), and what the pointer held
        // in the canvas ends (`crate::viewport`). A modal that opens or closes later in the
        // frame (a click's) has the window drawn so from the next, asked for at once
        // (`after_drawing`).
        let top = self.on_top();
        if let Some(modal) = top.layer() {
            // The keyboard's focus taken from what holds it behind the modal (a field the
            // modal came over), before anything is drawn: egui gives a focused field the
            // frame's typing before it finds the field off. The modal's own fields keep it.
            // It's given back once the modal has gone (`give_focus_back`, in `after_drawing`).
            let ctx = ui.ctx().clone();
            if let Some(id) = ctx.memory(|memory| memory.focused())
                && ctx
                    .read_response(id)
                    .is_some_and(|focused| focused.layer_id != modal)
            {
                ctx.memory_mut(|memory| memory.surrender_focus(id));
                self.focus_behind.retain(|(taken, _)| *taken != id);
                self.focus_behind.push((id, top));
            }
            if let Some(tab) = self.active_place().and_then(|at| self.tabs.get_mut(at)) {
                // A dialog's arrow held takes the frame's events as ever (a release before the
                // modal's key finishes its click, a move its drag), and keeps the value it was
                // dragged to when the canvas cancels what the pointer still holds after them
                // (`crate::viewport`), its stream ending there; while what else the canvas
                // held ends undone: a sketch drag from its begin state, a box selecting
                // nothing, a tool's gesture adding nothing.
                tab.arrow_under_modal();
                tab.close_select_other(ui.ctx());
                // And sketch mode's canvas menu, so the next Esc is the modal's, never the
                // menu's behind it (`Tab::escape_first` closes a menu first).
                if let Some(mode) = tab.sketch.as_mut() {
                    mode.menu_at = None;
                }
            }
            egui::Popup::close_all(ui.ctx());
            modal::inert(ui);
        }
        next_frame |= renamed;
        next_frame |= self.take_browsed();
        self.app_bar(ui, &mut next_frame);
        // The canvas's hover is the pointer's over the tab shown: each tab not shown (one
        // the app bar just left too) lets its hover go before anything says or draws it.
        let shown = self.active_place();
        for (at, tab) in self.tabs.iter_mut().enumerate() {
            if Some(at) != shown {
                tab.canvas_unshown();
            }
        }
        let start_shown = self.start_shown();
        // Home over the tab shown hides its canvas too: its Create Sketch pick ends, as a tab
        // left does (`Tab::canvas_unshown`).
        if start_shown && let Some(tab) = shown.and_then(|at| self.tabs.get_mut(at)) {
            tab.end_plane_pick();
        }
        if start_shown && !self.start_was_shown {
            // Shown again: each recent document looked for again, off this thread, so a
            // document saved meanwhile shows its new time.
            if let Some(recents) = &self.recents {
                recents.look();
            }
        }
        self.start_was_shown = start_shown;
        if start_shown {
            // The start page alone between the bars: no toolbar, panes, or dialog.
            self.status_bar(ui, &mut next_frame);
            // Recent's arrow keys: never a field's, nor under a modal (the sheet's too) or a
            // menu.
            let keys = self.asking.is_none()
                && self.sheet.is_none()
                && !ui.ctx().text_edit_focused()
                && !egui::Popup::is_any_open(ui.ctx());
            let now = (self.wall)();
            let (act, page) = egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(theme::PANEL_BG))
                .show(ui, |ui| {
                    if self.tabs.is_empty() {
                        // Nothing is drawn: the renderer lets go of what it held.
                        self.drawing.nothing_shown(ui.painter());
                    }
                    let shown = start::Shown {
                        recents: self.recents.as_ref(),
                        thumbs: self.thumbs.as_ref(),
                        workspace_known: self.workspace().is_some(),
                        now,
                        keys,
                    };
                    (start::page(ui, &shown), ui.max_rect())
                })
                .inner;
            self.start_act(ui, act, &mut next_frame);
            // What the tabs asked to say meanwhile is dropped, as a tab not shown's is (see
            // below): never shown later out of its context.
            for tab in &mut self.tabs {
                tab.take_toasts();
                tab.take_stopped();
            }
            // The app's own (a drop's refusal, a removal from Recent), over the page's
            // bottom right.
            self.toasts.show(ui.ctx(), page);
            self.raise_toast(ui.ctx(), None);
            self.after_drawing(ui, next_frame, top);
            return;
        }
        self.toolbar(ui, &mut next_frame);
        self.status_bar(ui, &mut next_frame);
        // What sketch mode adds to each view's fits: its geometry, and the bands its bar and
        // palette cover, set before the viewport takes the frame's asked view.
        let ppp = ui.ctx().pixels_per_point();
        for tab in &mut self.tabs {
            let panels = tab.sketch.as_ref().and_then(|mode| mode.panels);
            tab.frame_view(sketch_inset(ppp, self.canvas, panels));
        }
        // Over the status bar, across the window's width, under a docked dialog too; drawn
        // before the viewport, which highlights the faces of the feature hovered in it.
        let active = self.active_place();
        crate::timeline::show(
            ui,
            active.and_then(|at| self.tabs.get_mut(at)),
            &self.sessions,
            &mut next_frame,
        );
        // The panes reach the bars and the window's sides, as `#main` fills its grid area.
        let main = egui::Frame::NONE.fill(theme::PANEL_BG);
        egui::CentralPanel::default().frame(main).show(ui, |ui| {
            let active = self.active_place();
            let shown = active.and_then(|at| self.tabs.get(at)).map(|tab| tab.id);
            // A left drag held in a tab no longer shown ends there, before the pane draws.
            crate::viewport::end_unshown(
                ui.ctx(),
                &self.sessions,
                &mut self.drawing,
                shown,
                &mut self.tabs,
                &self.remembered,
            );
            let App {
                tree,
                tabs,
                sessions,
                name,
                drawing,
                remembered,
                columns,
                ..
            } = self;
            let mut browser_toggled = false;
            let area = ui.available_rect_before_wrap();
            let laid = columns.laid(area.width());
            panes::fit(tree, &laid);
            // egui_tiles draws each pane in a `Ui` of its own, off as the window is under a
            // modal: with none of egui's fade, as `modal::inert` has none.
            let ctx = ui.ctx().clone();
            modal::unfaded(&ctx, top > OnTop::Window, |fade| {
                let mut panes = Panes {
                    tab: active.and_then(|at| tabs.get_mut(at)),
                    sessions,
                    name,
                    next_frame: &mut next_frame,
                    drawing,
                    dialog_key,
                    remembered,
                    fade,
                    browser_collapsed: columns.collapsed(),
                    browser_toggled: &mut browser_toggled,
                };
                tree.ui(&mut panes, ui);
            });
            // Over the panes' borders, after them, so a press there drags the border.
            columns.handles(ui, area, laid);
            // The browser's chevron: collapsed or shown, laid out so from the next frame.
            if browser_toggled {
                columns.toggle_browser(ui.ctx());
            }
            // Over the canvas, drawn after it, so it takes the pointer over its place.
            let canvas = tree
                .tiles
                .find_pane(&Pane::Viewport)
                .and_then(|viewport| tree.tiles.rect(viewport))
                .unwrap_or_else(|| ui.max_rect());
            // Where sketch mode's panels float.
            self.canvas = Some(canvas);
            self.disk_banner(ui, canvas, &mut next_frame);
            self.toasts.show(ui.ctx(), canvas);
        });
        let modify_layer = self.sketch_canvas(ui, &mut next_frame);
        self.raise_toast(ui.ctx(), modify_layer);
        // The toasts the tab shown asked for this frame (a box's, an undo's, a save's, a
        // stop's), drawn from the next, in the order asked; those a tab not shown asked for
        // (its drag ended as it was left) dropped, never shown later out of its context.
        let active = self.active_place();
        let mut asked = Vec::new();
        let rebuild_keys = Command::Rebuild.keys_text(ui.ctx());
        for (at, tab) in self.tabs.iter_mut().enumerate() {
            let mut toasts = tab.take_toasts();
            if let Some(at) = tab.take_stopped() {
                toasts.push(Toast::info(stopped_words(at, &rebuild_keys)));
            }
            if Some(at) == active {
                asked = toasts;
            }
        }
        if !asked.is_empty() {
            let now = ui.input(|input| input.time);
            for toast in asked {
                self.toasts.push(toast, now);
            }
            ui.ctx().request_repaint();
        }
        self.after_drawing(ui, next_frame, top);
    }

    /// The keyboard's focus given back to each widget a modal took it from, the frame drawn
    /// with the modal it was taken under gone (`top`, the modal the frame was drawn under, is
    /// below it): as SolidWorks' and Windows' dialogs give it back to the control that held
    /// it, so what's typed after the modal reaches the field it went to before. Only to one
    /// drawn this frame, and on. One drawn inert under a lower modal still open (an
    /// over-define offer that waited under a question shows once it has gone) waits for it
    /// to go too, kept with what's under it. One not drawn now (its tab closed, or not shown)
    /// is let go: drawn inert under the modal, it's off in what egui read of it last frame,
    /// and egui would otherwise hold the focus on a widget that isn't there. At the frame's
    /// end, after the widgets are drawn: egui keeps the focus off what's under the modal it
    /// drew the frame before, so a focus asked for at the frame's top would be given up as
    /// its widget is drawn; asked for now, the widget has it from the next frame.
    fn give_focus_back(&mut self, ctx: &egui::Context, top: OnTop) {
        while let Some(&(id, under)) = self.focus_behind.last()
            && top < under
        {
            let drawn = ctx.read_response(id);
            let on = drawn.as_ref().is_some_and(egui::Response::enabled);
            if !on && drawn.is_some() && top > OnTop::Window {
                break;
            }
            self.focus_behind.pop();
            if on {
                ctx.memory_mut(|memory| memory.request_focus(id));
            }
        }
    }

    /// The active tab's rename field, if a press of the pointer this frame lands away from
    /// it: its name finished there and then, before the window's controls are drawn, so
    /// what the click does (a dialog opened, a save, an undo) comes after it. Whether the
    /// name was sent.
    fn rename_clicked_away(&mut self, ctx: &egui::Context) -> bool {
        self.send_rename_if(|renaming| crate::feature_menu::clicked_away(ctx, renaming))
    }

    /// The active tab's name being typed in its own field, if `now` says so of it: sent as
    /// Enter sends it ([`Tab::finish_rename`]), its field closed. Whether it was sent.
    fn send_rename_if(&mut self, now: impl FnOnce(&crate::feature_menu::Renaming) -> bool) -> bool {
        let Some(tab) = self.active_place().and_then(|at| self.tabs.get_mut(at)) else {
            return false;
        };
        if !tab.renaming.as_ref().is_some_and(now) {
            return false;
        }
        let Some(renaming) = tab.renaming.take() else {
            return false;
        };
        tab.finish_rename(&self.sessions, renaming.feature, &renaming.text)
    }

    /// What the start page's `act` asks: a new untitled part, Open's panel, the command
    /// search, the shortcut sheet, a recent document opened (or its tab shown, if it's
    /// open), a missing one removed from Recent (said in a toast, as the prototype's
    /// `openRecent` says it), or the MCP config copied.
    fn start_act(&mut self, ui: &Ui, act: start::Act, next_frame: &mut bool) {
        match act {
            start::Act::None => {}
            start::Act::New => {
                self.new_part();
                *next_frame = true;
            }
            start::Act::Open => self.ask_open(ui.ctx()),
            start::Act::Search => self.search = Some(Search::default()),
            start::Act::Shortcuts => self.sheet = Some(Sheet::default()),
            start::Act::Recent(path) => *next_frame |= self.open_recent(&path),
            // Said once the list's thread tells it's done (`poll`).
            start::Act::Remove(path) => {
                if let Some(recents) = &self.recents {
                    recents.remove(&path);
                }
            }
            start::Act::CopyMcpConfig => ui.ctx().copy_text(self.mcp_config()),
        }
    }

    /// The files dropped on the window this frame, in the order dropped (DESIGN.md's start
    /// page: "Drop a .silico file anywhere in this window to open it"), with a document
    /// shown or none: each `.silico` one ([`start::names_a_document`]) opened as Open's pick
    /// is, its refusals the same, or its tab shown if it's open already, as a recent
    /// document's click does; the rest named in a toast, none of them opened. None is opened
    /// while a quit closes the tabs (as no open is then, [`open`](Self::open)), or while a
    /// question is asked over the window (New, Open, and Recent can't be reached then
    /// either): each is named in a toast, unopened. Whether an open was started.
    fn take_drops(&mut self, ui: &Ui) -> bool {
        let dropped: Vec<PathBuf> = ui.input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .map(|file| file.path().to_path_buf())
                .collect()
        });
        if dropped.is_empty() {
            return false;
        }
        let name = |path: &PathBuf| {
            path.file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy()
                .into_owned()
        };
        let now = ui.input(|input| input.time);
        // Under a modal, as no other input acts behind one (#487): said, and opened by none.
        let top = self.on_top();
        if self.quitting || top != OnTop::Window {
            let names: Vec<String> = dropped.iter().map(name).collect();
            let said = match top {
                _ if self.quitting => start::not_opened_quitting(&names),
                OnTop::Sheet => start::not_opened_until_closed("the shortcut sheet", &names),
                OnTop::WhatsWrong => start::not_opened_until_closed("What's Wrong", &names),
                OnTop::Search => start::not_opened_until_closed("the command search", &names),
                OnTop::Asking | OnTop::Offer | OnTop::Window => start::not_opened_asking(&names),
            };
            self.toasts.push(Toast::info(said), now);
            ui.ctx().request_repaint();
            return false;
        }
        let mut started = false;
        let mut refused = Vec::new();
        for path in dropped {
            if !start::names_a_document(&path) {
                refused.push(name(&path));
                continue;
            }
            match path.into_os_string().into_string() {
                Ok(path) => started |= self.open_recent(&path),
                Err(path) => {
                    // As Open's pick of such a path is said.
                    self.message = Some(not_utf8(&path));
                    self.message_from = None;
                }
            }
        }
        if !refused.is_empty() {
            self.toasts
                .push(Toast::info(start::not_documents(&refused)), now);
            ui.ctx().request_repaint();
        }
        started
    }

    /// The recent document at `path` (or a document dropped on the window) opened: its tab
    /// shown if it's open, nothing done if its open is under way (a double-click, a second
    /// click before the first answers, or the same file dropped twice), else opened. Both
    /// compared by their absolute paths. Whether an open was started.
    fn open_recent(&mut self, path: &str) -> bool {
        let same = |other: &str| {
            std::path::absolute(other).is_ok_and(|at| at == std::path::Path::new(path))
        };
        if let Some(tab) = self
            .tabs
            .iter()
            .find(|tab| tab.path.as_deref().is_some_and(same))
        {
            self.active = Some(tab.id);
            self.home = false;
            return false;
        }
        if self
            .opening
            .iter()
            .any(|opening| opening.part.path().is_some_and(same))
            || self.held_opens.iter().any(|(held, _)| same(held))
        {
            return false;
        }
        self.open(path, false);
        true
    }

    /// The frame's end, the window drawn: what's asked, as a modal; the window closed once
    /// a quit has closed every tab, or kept open while one holds edits; and the next frame
    /// asked for, if `next_frame` (or what's done here) says it's to be, or if the modal on
    /// top is no longer `top`, the one the window was drawn under.
    fn after_drawing(&mut self, ui: &mut Ui, mut next_frame: bool, top: OnTop) {
        // A border's drag whose release the panes didn't see (they're gone) ended.
        self.columns.settle(ui.ctx());
        // The dialog OK'd this frame, if one was (one tab's panes draw a frame), remembered.
        for tab in &mut self.tabs {
            if let Some(oked) = tab.take_oked() {
                self.remembered.keep(&oked);
            }
        }
        // The search, closed by a question asked meanwhile (a quit, a replace), or sketch
        // mode's over-define prompt, which are over everything.
        if self.asking.is_some() || self.offered() {
            self.search = None;
        }
        if let Some(mut open) = self.search.take() {
            match search::show(ui.ctx(), &mut open, &|command| self.search_row(command)) {
                search::Asked::None => self.search = Some(open),
                search::Asked::Close => search::let_go(ui.ctx()),
                search::Asked::Run(command) => next_frame |= self.run_searched(ui.ctx(), command),
            }
        }
        // The sheet under a question asked over it meanwhile (a quit, a replace), inert.
        let behind = self.on_top() > OnTop::Sheet;
        if let Some(open) = self.sheet.as_mut()
            && sheet::show(ui.ctx(), open, behind)
        {
            self.sheet = None;
        }
        // What's Wrong, the shown tab's, the same.
        let behind = self.on_top() > OnTop::WhatsWrong;
        let sessions = Arc::clone(&self.sessions);
        if let Some(tab) = self.whats_wrong_shown() {
            let (asked, hovered) = crate::whats_wrong::show(ui.ctx(), tab, behind);
            tab.hover_candidate(hovered);
            match asked {
                crate::whats_wrong::Asked::None => {}
                crate::whats_wrong::Asked::Close => tab.whats_wrong = false,
                crate::whats_wrong::Asked::Card(asked) => {
                    // Edit, Edit Sketch, and Show in timeline each close it, as the
                    // prototype's Edit and Show do; Use and Remove the edge leave it open
                    // (`useCand` and `removeRef` close nothing).
                    if matches!(
                        asked,
                        crate::properties::CardAct::Edit(_)
                            | crate::properties::CardAct::EditSketch(..)
                            | crate::properties::CardAct::Show(_)
                    ) {
                        tab.whats_wrong = false;
                    }
                    next_frame |= tab.card_asked(&sessions, asked);
                }
            }
        }
        if let Some(keys) = self.document_keys.take() {
            self.act_document_keys(ui, keys);
        }
        // Before its question is drawn, so that's never drawn with a refusal in.
        self.resume_close(ui.ctx());
        self.ask(ui, &mut next_frame);
        next_frame |= self.next_quit_save(ui.ctx());
        self.end_quit(ui.ctx());
        self.refuse_close(ui.ctx());
        // A modal opened or closed after the window was drawn (a click's, a quit's): the
        // window drawn again at once, inert under it or taking input again.
        next_frame |= self.on_top() != top;
        self.give_focus_back(ui.ctx(), top);
        if next_frame {
            // A command started is polled next frame, even if it answered at once; a key
            // taken has its change drawn there.
            ui.ctx().request_repaint();
        }
        // With nothing pending, a frame each interval, whose `status` compares the files on
        // disk; with something pending, the same, the waker telling of each answer.
        ui.ctx().request_repaint_after(IDLE_FRAME);
    }

    /// The window closed, once a quit has closed every tab.
    fn end_quit(&self, ctx: &egui::Context) {
        if self.quitting && self.tabs.is_empty() && self.late_closes.is_empty() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// The window's close refused, if it's asked to while a tab holds edits, text typed in a
    /// field, or a Restore still reading, which it never drops unasked: the person is asked, at
    /// once or once it's been held ([`hold_close`](Self::hold_close)), unless a quit is already
    /// closing the tabs, which closes the window once every one has gone. Whether it was
    /// refused.
    fn refuse_close(&mut self, ctx: &egui::Context) -> bool {
        if !ctx.input(|input| input.viewport().close_requested()) {
            return false;
        }
        let stays = !self.quitting && self.hold_close(Held::Window);
        if !stays && !self.tabs.iter().any(Tab::unsaved) {
            return false;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        if !self.quitting && !stays {
            self.ask_close(Held::Window);
        }
        true
    }

    /// The opens under way and every tab polled; tabs whose sessions closed dropped; and
    /// what the recent documents' thread has told, a document it dropped said.
    fn poll(&mut self, now: f64) {
        self.columns.poll();
        let polled = self.recents.as_mut().map(Recents::poll).unwrap_or_default();
        // Said once the list's thread has dropped it, its list without it taken just now.
        if let Some(path) = polled.removed.last() {
            self.toasts.push(
                Toast::check(format!(
                    "Removed {} from Recent",
                    crate::recent::name_of(path)
                )),
                now,
            );
        }
        // Its list's file couldn't be written: still listed, as the file has it.
        if let Some(path) = polled.not_removed.last() {
            self.toasts.push(
                Toast::info(format!(
                    "{} couldn't be removed from Recent: its list couldn't be written",
                    crate::recent::name_of(path)
                )),
                now,
            );
        }
        for recent in polled.gone {
            self.message = Some(format!(
                "{} isn't in {} any more, so it's no longer listed in Recent",
                recent.name(),
                recent.folder()
            ));
            self.message_from = None;
        }
        let (answered, pending) =
            split_answered(std::mem::take(&mut self.opening), Running::try_take);
        self.opening = pending;
        // A late open's close, answered or refused, waited for no more.
        self.late_closes = std::mem::take(&mut self.late_closes)
            .into_iter()
            .filter_map(|close| close.try_take().err())
            .collect();
        self.take_opens(answered);
        let mut refused = Vec::new();
        for tab in &mut self.tabs {
            let path = tab.path.clone();
            tab.poll(&self.sessions);
            // Saved as another file (an untitled part's first save among them): listed in
            // Recent as an open is.
            if tab.path != path
                && let Some(path) = &tab.path
            {
                if let Some(recents) = &self.recents {
                    recents.opened(path);
                }
                // An export form opened while it was untitled: a relative path is in its
                // folder from now on.
                if let Some(form) = self.export.as_mut().filter(|form| form.session == tab.id) {
                    form.saved_as(path);
                }
            }
            // Asked once nothing else is: kept on the tab meanwhile.
            if self.asking.is_none()
                && let Some((path, then_close)) = tab.take_replace_asked()
            {
                self.asking = Some(Asking::Replace {
                    session: tab.id,
                    path,
                    then_close,
                });
            }
            // An export written: its dialog closes.
            if tab.take_exported() && self.asking == Some(Asking::Export(tab.id)) {
                self.asking = None;
                self.export = None;
            }
            if tab.take_close_refused() {
                refused.push(tab.name().to_owned());
            }
        }
        // A tab's save or revert was refused: it stays, holding its edits, and a quit stops.
        for name in refused {
            self.close_refused(&name);
        }
        // The pictures asked as tabs closed, taken before the tabs go: they answer after.
        if let Some(thumbs) = &mut self.thumbs {
            for tab in &mut self.tabs {
                if let Some(closing) = tab.take_closing_picture() {
                    thumbs.closing(closing);
                }
            }
        }
        let open_numbers = &mut self.open_numbers;
        self.tabs.retain(|tab| {
            if tab.closed {
                open_numbers.remove(&tab.id);
            }
            !tab.closed
        });
        if self.active_place().is_none() {
            self.active = self.tabs.last().map(|tab| tab.id);
        }
    }

    /// A tab's close refused (its save or revert refused, or its Save panel cancelled): a
    /// quit under way stops, said, and the Save panels it had still to open are let go; a
    /// Save panel open is to close its part no more, so a later pick saves it and leaves it
    /// open.
    fn close_refused(&mut self, name: &str) {
        if self.quitting {
            self.quitting = false;
            self.quit_saves.clear();
            if let Some(Browsing {
                what: Browsed::SaveAs { then_close, .. },
                ..
            }) = &mut self.browsing
            {
                *then_close = false;
            }
            self.message = Some(format!("Quit stopped: {name} wasn't closed"));
            self.message_from = None;
        }
    }

    /// The next of a quit's untitled parts to save, once nothing is asked and no panel is
    /// open: its Save panel opened, the part closed once it's saved. One whose Save As (a
    /// panel's pick from before the quit) is queued or running is waited for, and then
    /// closed if that left it with no edits, saved (and closed) if it gave it a file and
    /// edits were made after, or asked again if it's still untitled (its Save As refused,
    /// and said). One gone or already closing is passed over. Whether a command was
    /// started.
    fn next_quit_save(&mut self, ctx: &egui::Context) -> bool {
        while self.quitting && self.asking.is_none() && self.browsing.is_none() {
            let Some(&id) = self.quit_saves.front() else {
                return false;
            };
            let Some(tab) = self
                .tabs
                .iter_mut()
                .find(|tab| tab.id == id && !tab.closing())
            else {
                self.quit_saves.pop_front();
                continue;
            };
            if tab.saving_as() {
                return false;
            }
            self.quit_saves.pop_front();
            if !tab.unsaved() {
                tab.close(&self.sessions);
                return true;
            }
            if !tab.is_untitled() {
                tab.save(&self.sessions, true);
                return true;
            }
            self.ask_save_as(id, true, ctx);
        }
        false
    }

    /// The opens that answered since the last poll, `(number, part, response)` each, taken in
    /// the order they were asked, so what's said comes out the same whether they answered in
    /// one poll or in several.
    fn take_opens(&mut self, answered: Vec<Answered>) {
        for (number, part, response) in answered {
            self.take_open(number, part, response);
        }
    }

    /// An open that answered, taken at once, whatever is still opening: its refusal said, or
    /// its tab put after every tab whose open was asked before it, and shown unless the tab of
    /// an open asked after it is open (a late answer never takes the tab shown). An open asked
    /// after the one whose refusal is said clears it (as one does any other message); one
    /// asked before it, answering late, never does.
    fn take_open(&mut self, number: u64, part: Part, response: Response<Opened>) {
        let opened = match response.result {
            Ok(opened) => opened,
            Err(problems) => {
                self.message = Some(said(&problems));
                self.message_from = Some(number);
                // A recent document's: dropped from the list if nothing is at its path.
                if let Some(path) = part.path()
                    && let Some(recents) =
                        self.recents.as_ref().filter(|recents| recents.holds(path))
                {
                    recents.check(path);
                }
                return;
            }
        };
        // Asked before a quit began and answering during it: its session closed at once,
        // never a tab nor listed in Recent, as no open asked during the quit is (`open`); the
        // window closes once that close has answered too.
        if self.quitting {
            let name = match &part {
                Part::File(path) => crate::recent::name_of(path).to_owned(),
                Part::Untitled(name) => name.clone(),
            };
            self.late_closes.push(self.sessions.close(&opened.session));
            self.toasts.push(
                Toast::info(start::not_opened_quitting(&[name])),
                self.frame_time,
            );
            return;
        }
        // An untitled part isn't listed until its first save gives it a file.
        if let Some(recents) = &self.recents
            && let Some(path) = part.path()
        {
            recents.opened(path);
        }
        if self.message_from.is_none_or(|from| number > from) {
            self.message = None;
            self.message_from = None;
        }
        let id = opened.session;
        let at = self
            .tabs
            .iter()
            .position(|tab| {
                self.open_numbers
                    .get(&tab.id)
                    .is_some_and(|&asked| asked > number)
            })
            .unwrap_or(self.tabs.len());
        let shown = self
            .open_numbers
            .values()
            .max()
            .is_none_or(|&newest| number > newest);
        let mut tab = match part {
            Part::File(path) => Tab::opened(id, path, &opened.problems),
            Part::Untitled(name) => Tab::untitled(id, name, &opened.problems),
        };
        if let Some(build) = &self.boxing {
            tab.boxing(Arc::clone(build));
        }
        self.tabs.insert(at, tab);
        self.open_numbers.insert(id, number);
        if shown {
            self.active = Some(id);
            self.home = false;
        }
    }

    /// Whether Save As is offered: a tab shown, not closing (its edits go with it), and no
    /// dialog open on it (its OK or Cancel ends its edits first, as for Save).
    fn save_as_offered(&self) -> bool {
        self.active_place()
            .and_then(|at| self.tabs.get(at))
            .is_some_and(|tab| !tab.closing() && !tab.editing())
    }

    /// The place among the tabs of the one shown, if one is.
    fn active_place(&self) -> Option<usize> {
        let active = self.active?;
        self.tabs.iter().position(|tab| tab.id == active)
    }

    /// The keyboard's commands, each by its keys in the registry (`crate::shortcuts`), which
    /// the sheet, the tooltips, and the buttons' caps read too. Ctrl+S saves and
    /// Ctrl+Shift+S asks where to save as (neither while a dialog is open), Ctrl+W closes,
    /// Ctrl+Z undoes and Ctrl+Y or Ctrl+Shift+Z redoes (docs/ux/solidworks.md, §6;
    /// DESIGN.md, *Keyboard*), Esc stops what's running and Ctrl+B rebuilds what was
    /// stopped (§5, *Rebuild*), and H hides or shows the selected body or sketch, outside a
    /// text field. Outside a text field too, `?` opens the shortcut sheet, and S the command
    /// search (outside a menu too); F6 fits the shown
    /// tab's view, Home gives its home view, and Ctrl+1 to Ctrl+7 its standard views
    /// (SolidWorks' numbering); Ctrl+Shift+B rebuilds everything, ignoring the cache; and,
    /// with a feature selected, F2 types its name over in its own field, Del (or ⌫)
    /// deletes it, and → and ← select the timeline's next or previous feature, clamped at
    /// its ends, with no menu open nor a widget focused (the prototype's `keydown`), Esc
    /// dropping a name being typed and the document's commands (Save, Close, Undo, and the
    /// rest) sending it before they act.
    /// In sketch mode, Del (or ⌫) deletes the sketch's selection instead, never a feature,
    /// the arrows walk nothing,
    /// F2 says why it renames nothing (as its menu item is off), and Ctrl+Enter finishes
    /// the sketch.
    /// With a modal open (the sheet, What's Wrong, and the over-define prompt too), none
    /// acts: Esc is the modal's Cancel (the sheet's close; the prompt's after a drag held),
    /// and Enter its OK. With the search open, its keys are its own (`search::keys`). With a
    /// dialog open, Enter and Esc are the dialog's, taken
    /// here and given to it once its inputs have taken this frame's typing (`Panes::dialog`,
    /// in `crate::panes`). Whether the frame after is to be asked for (a command started, a
    /// modal's key taken, the prompt's Esc, or an Esc [`command_keys`](Self::command_keys)
    /// takes; not the sheet's or What's Wrong's Esc, which closes it and asks nothing), and
    /// the dialog's key.
    fn keys(&mut self, ui: &mut Ui) -> (bool, Option<Key>) {
        self.modal_key = None;
        // A command the search ran last frame: let go if a modal or the like has come since,
        // as a press would be.
        let queued = self.queued.take();
        // The modal on top takes the keys, in the order the modals stack ([`OnTop`]).
        match self.on_top() {
            OnTop::Asking => {
                // A modal open since the last frame: Esc is its Cancel, and Enter its OK
                // unless a button or a checkbox of its has focus, whose own click Enter then
                // is. Taken only now, so an Enter that opened the modal (on a focused menu
                // item) isn't also its OK.
                let escape = shortcuts::take(ui, Command::Cancel);
                let enter = !escape && enter_is_ok(ui);
                self.modal_key = match (escape, enter) {
                    (true, _) => Some(Key::Escape),
                    (false, true) => Some(Key::Enter),
                    (false, false) => None,
                };
                return (escape || enter, None);
            }
            OnTop::Search => {
                // The search's keys: Esc closes it, the arrows move its highlight, and Enter
                // runs it; no other command acts under it.
                let Some(mut open) = self.search.take() else {
                    return (false, None);
                };
                return match search::keys(ui, &mut open, &|command| self.search_row(command)) {
                    search::Asked::None => {
                        self.search = Some(open);
                        (false, None)
                    }
                    search::Asked::Close => {
                        search::let_go(ui.ctx());
                        (false, None)
                    }
                    search::Asked::Run(command) => (self.run_searched(ui.ctx(), command), None),
                };
            }
            OnTop::WhatsWrong => {
                // What's Wrong too: Esc closes it, and no other command acts under it.
                if shortcuts::take(ui, Command::Cancel)
                    && let Some(tab) = self.whats_wrong_shown()
                {
                    tab.whats_wrong = false;
                }
                return (false, None);
            }
            OnTop::Sheet => {
                // The sheet is a modal too: Esc closes it, and no other command acts under it.
                if shortcuts::take(ui, Command::Cancel) {
                    self.sheet = None;
                }
                return (false, None);
            }
            OnTop::Offer => {
                // The over-define prompt too (SD7): Esc goes first to what takes it before
                // the prompt (a sketch drag held, ended from its begin state), then is its
                // Cancel (`Tab::escape_first`), the frame after asked for; 1 and 2 are its
                // choices, which it takes as it's drawn; no other command acts under it.
                let esc = shortcuts::take(ui, Command::Stop);
                let sessions = Arc::clone(&self.sessions);
                if esc && let Some(tab) = self.offer_shown() {
                    tab.escape_first(&sessions);
                }
                return (esc, None);
            }
            OnTop::Window => {}
        }
        let renamed = self.rename_before_command(ui.ctx());
        let (next_frame, dialog_key) = self.command_keys(ui, queued);
        (next_frame || renamed, dialog_key)
    }

    /// The commands' shortcuts that act on a document, which send a name being typed in
    /// its own field first, as a click away does (SolidWorks commits a name typed in place
    /// when another command is invoked): Esc drops it instead, and the rest never act
    /// while it's typed.
    const COMMANDS_AFTER_RENAME: [Command; 10] = [
        Command::New,
        Command::Open,
        Command::Save,
        Command::SaveAs,
        Command::Close,
        Command::Undo,
        Command::Redo,
        Command::Rebuild,
        Command::RebuildAll,
        Command::Reload,
    ];

    /// The active tab's rename field, which has had the focus, if a shortcut of
    /// [`COMMANDS_AFTER_RENAME`](Self::COMMANDS_AFTER_RENAME) was pressed this frame: its
    /// name sent there and then, through the path Enter takes, so the command acts on the
    /// renamed document. Whether the name was sent.
    fn rename_before_command(&mut self, ctx: &egui::Context) -> bool {
        let asked = Self::COMMANDS_AFTER_RENAME
            .iter()
            .any(|&command| shortcuts::pressed(ctx, command));
        asked && self.send_rename_if(crate::feature_menu::Renaming::focused)
    }

    /// The document's keys `keys` acted on: those pressed before the frame's first left
    /// release (or in a frame with none) as they're taken, before the canvas has the frame's
    /// events; those after it once the canvas has had them, so the release (a line's, a
    /// dimension's, a Finish's click) has made its edit, which each then acts on, as on one
    /// made in an earlier frame. On the tab shown as they came, in the order they always
    /// were: Save, Finish, Undo, Redo, an untitled part's Save panel, Reload, and Close. None
    /// over a question asked meanwhile (a click's, or one a key before it asked), as no key
    /// acts under one; an over-define offer come meanwhile (a click on another tab's button
    /// shows a tab whose offer came while it was hidden) waits under a question asked.
    fn act_document_keys(&mut self, ui: &Ui, keys: DocumentKeys) {
        let sessions = Arc::clone(&self.sessions);
        let id = keys.tab;
        let free = |app: &Self| app.on_top() <= OnTop::Offer;
        // An untitled part's Save asks where, through the Save panel, once the tab is let go:
        // with no edits too, as its first save writes the document all the same.
        let mut save_panel = false;
        if keys.save
            && free(self)
            && let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id)
        {
            if tab.is_untitled() {
                // Not while a Save As of its runs: its answer gives it its file.
                save_panel = !tab.editing() && !tab.closing() && !tab.saving_as();
            } else if tab.unsaved() && !tab.editing() {
                tab.save(&sessions, false);
            } else if !tab.editing() && !tab.nothing_to_save() {
                // Nothing unsaved, but the file not known to match (no comparison ended yet,
                // or it changed, went, or can't be read): the save queued. With a transaction
                // open (its edits undone back to `begin`'s document), it's the commit, the
                // core's answer deciding; with none, it only asks `nothing_to_save` again,
                // sending nothing.
                tab.save(&sessions, false);
            }
        }
        if free(self)
            && let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id)
        {
            if keys.finish {
                tab.finish_sketch(&sessions, true);
            }
            if keys.undo && tab.undoable() {
                tab.step(&sessions, true);
            } else if keys.undo {
                // The prototype's `undo` with nothing to take back: said so, where it's so.
                tab.nothing_to_step(true);
            }
            if keys.redo && tab.redoable() {
                tab.step(&sessions, false);
            } else if keys.redo {
                tab.nothing_to_step(false);
            }
        }
        if save_panel && free(self) {
            let ctx = ui.ctx().clone();
            self.ask_save_as(id, false, &ctx);
        }
        if keys.reload && free(self) {
            let now = ui.input(|input| input.time);
            self.reload(id, now);
        }
        if keys.close && free(self) {
            self.close(id);
        }
    }

    /// The keyboard's commands with no modal open: [`keys`](Self::keys)'s, a name being
    /// typed already sent where one asks it. Whether the frame after is to be asked for: a
    /// command started, or an Esc taken past Home and Select Other's menu (whose Esc leaves
    /// Home, or closes the menu, and asks nothing), whatever that Esc does, with a document
    /// shown or none; and the dialog's key.
    fn command_keys(&mut self, ui: &mut Ui, queued: Option<Command>) -> (bool, Option<Key>) {
        // Each command's keys pressed this frame, taken, or the command the search ran
        // (`queued`), which is done here as its keys are, never by a copy.
        let take = |ui: &mut Ui, command: Command| {
            shortcuts::take(ui, command) | (queued == Some(command))
        };
        // Never a letter typed, nor a key a text field moves its cursor with (Home).
        let typing = ui.ctx().text_edit_focused();
        if !typing && take(ui, Command::Shortcuts) {
            self.sheet = Some(Sheet::default());
            return (false, None);
        }
        // S: the command search, anywhere (the start page, sketch mode, a dialog open), but
        // in a field, or over a menu, a modal, or what holds the keys
        // ([`search_held`](Self::search_held)).
        if !typing && !self.search_held(ui.ctx()) && take(ui, Command::Search) {
            self.search = Some(Search::default());
            return (false, None);
        }
        // Ctrl+N and Ctrl+O: a new untitled part and Open's panel, as the File menu's and
        // the start page's.
        for command in [Command::New, Command::Open] {
            if take(ui, command) {
                if command == Command::New {
                    self.new_part();
                    return (true, None);
                }
                let ctx = ui.ctx().clone();
                self.ask_open(&ctx);
                return (false, None);
            }
        }
        // The start page over the open documents (Home): no document's shortcut acts on the
        // one hidden; Esc and Ctrl+W leave Home for it.
        if self.home {
            let leave = shortcuts::take(ui, Command::Stop) || shortcuts::take(ui, Command::Close);
            if leave {
                self.home = false;
            }
            return (false, None);
        }
        if let Some(tab) = self
            .active_place()
            .and_then(|at| self.tabs.get_mut(at))
            .filter(|tab| tab.select_other().holds_keys())
        {
            // Select Other's menu takes the keys while it's open (or a right click waits to
            // open it) and its tab shown (the prototype's menus): Esc closes it, Tab and the
            // arrows step it, Enter chooses; no other document's command acts under it, as
            // none does under a modal.
            for key in crate::select_other::keys(ui.ctx()) {
                tab.select_other_key(key);
            }
            return (false, None);
        }
        // Before Ctrl+S, which a Ctrl+Shift+S also is, its Shift aside.
        let save_as = take(ui, Command::SaveAs);
        if save_as
            && self.save_as_offered()
            && let Some(id) = self.active
        {
            let ctx = ui.ctx().clone();
            self.ask_save_as(id, false, &ctx);
            return (false, None);
        }
        let in_dialog = self
            .active_place()
            .and_then(|at| self.tabs.get(at))
            .is_some_and(Tab::in_dialog);
        // A feature dialog's OK, as a modal's is (a focused button's Enter its own click).
        let enter = in_dialog && enter_is_ok(ui);
        // Redo before Undo (its Shift+Ctrl+Z first, which egui would match as Ctrl+Z with
        // the Shift aside): a Redo, as Ctrl+Y is, never an Undo. Rebuild everything before
        // Rebuild for the same reason, taken while typing too, so it's never a Rebuild; but
        // done only outside a text field.
        //
        // The document's keys, each taken with where it came among the frame's events: after
        // its first left release or not (`DocumentKeys`), each read before it's taken, and
        // Undo's after Redo's ⌘⇧Z is taken.
        let placed = |ui: &mut Ui, command| {
            let late = shortcuts::after_release(ui.ctx(), command);
            (take(ui, command), late)
        };
        let (redo, redo_late) = placed(ui, Command::Redo);
        let (save, save_late) = placed(ui, Command::Save);
        let (close, close_late) = placed(ui, Command::Close);
        let (undo, undo_late) = placed(ui, Command::Undo);
        let rebuild_all = take(ui, Command::RebuildAll) && !typing;
        let rebuild = take(ui, Command::Rebuild);
        // ⌘R (Ctrl+R elsewhere) before sketch mode's letters, though R alone is Rectangle's
        // and an exact chord's. Done while typing too, as Save is: it's no key of a field's,
        // and what it would drop is asked about first.
        let (reload, reload_late) = placed(ui, Command::Reload);
        // Esc, pressed: with a menu open (a feature's right-click menu, a drop-down) it closes
        // the menu alone, as the prototype's `keydown` has it, left for the menu to take;
        // else it's taken here, and whatever it does below, the frame after is asked for
        // (`esc` in what this returns), so what it sent (an over-define prompt's Undo, a
        // drag's end) is polled at once.
        let esc = !egui::Popup::is_any_open(ui.ctx()) && shortcuts::take(ui, Command::Stop);
        // H hides or shows the selection (DESIGN.md, *Keyboard*), never a letter typed.
        let hide = !typing && take(ui, Command::Hide);
        // F2 renames the selected feature, and Del (or ⌫) deletes it: never a field's keys.
        // In sketch mode Del (or ⌫) is the sketch's, below.
        let rename = !typing && take(ui, Command::Rename);
        let delete = !typing && take(ui, Command::Delete);
        // The view's keys, never a field's (Home moves its cursor).
        let view = if typing {
            None
        } else {
            crate::viewport::VIEW_COMMANDS
                .into_iter()
                // Each taken, the last pressed given.
                .fold(
                    None,
                    |asked, (command, ask)| {
                        if take(ui, command) { Some(ask) } else { asked }
                    },
                )
        };
        // Look At (⌘8), never a field's: its view depends on the selection or the sketch.
        let look_at = !typing && take(ui, Command::LookAt);
        let in_sketch = self
            .active_place()
            .and_then(|at| self.tabs.get(at))
            .is_some_and(Tab::in_sketch);
        // Ctrl+Enter (⌘↵) finishes the sketch, as the toolbar's Finish Sketch does.
        let (finish, finish_late) = if in_sketch {
            placed(ui, Command::FinishSketch)
        } else {
            (false, false)
        };
        // Del (or ⌫) in sketch mode deletes the sketch's selection, never a feature (the
        // prototype's `keydown` gives a sketch its own keys and goes no further).
        let (sketch_delete, delete) = (delete && in_sketch, delete && !in_sketch);
        // Sketch mode's keys (the registry's Sketch group), unless a field is being typed in:
        // a tool's letter chooses it, or leaves it if it's on, as its button does; X
        // Construction, as its button; and Enter ends a chain.
        let sketch_keys = in_sketch && !typing;
        let letter = sketch_keys
            .then(|| {
                SKETCH_TOOLS
                    .iter()
                    .find(|(command, _)| take(ui, *command))
                    .map(|(_, choice)| *choice)
            })
            .flatten();
        let construction = sketch_keys && take(ui, Command::Construction);
        // Only a plain Enter: Shift or Alt with it is another key's.
        let sketch_enter = sketch_keys
            && ui.input(|input| !input.modifiers.shift && !input.modifiers.alt)
            && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter));
        // The selection filters' X, E, and V, only with no sketch open: a sketch's X is
        // Construction, taken above, and its picking is its own.
        let filters = if typing {
            Vec::new()
        } else {
            filter_keys(ui, in_sketch, queued)
        };
        // F5: where the filters are (the prototype's, no command of the registry's).
        let filters_said =
            !typing && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::F5));
        // → and ←: the timeline's next or previous feature (the prototype's, no command of
        // the registry's), never a field's keys, nor a menu's (which step its items), nor
        // with a widget focused (egui moves the focus by them), nor in sketch mode (whose
        // keys go no further, as the prototype's sketch takes them).
        let focused = ui.ctx().memory(|memory| memory.focused()).is_some();
        let steps = if typing || focused || in_sketch || egui::Popup::is_any_open(ui.ctx()) {
            Vec::new()
        } else {
            timeline_steps(ui)
        };
        // No document shown (the start page): nothing below acts, but an Esc taken asks for
        // its frame, as one with a document shown does.
        let Some(tab) = self.active_place().and_then(|at| self.tabs.get_mut(at)) else {
            return (esc, None);
        };
        if hide {
            tab.toggle_selected_shown();
        }
        for kind in filters {
            let selection = tab.selection_mut();
            selection.filter = kind.toggled(selection.filter);
        }
        if filters_said {
            // The toolbar shows SOLID, whose SELECT panel holds the filters, whenever no
            // sketch is open: there's no other tab to switch from (a sketch's SKETCH is its
            // mode's, left by Finish or Cancel).
            let now = ui.input(|input| input.time);
            self.toasts.push(Toast::info(FILTERS_SAID), now);
        }
        let selected = tab.selection().feature().cloned();
        // Each only where its menu item would be on: else its reason is said, as the item's
        // hover says it. A row selected in a browser collapsed since is renamed in the
        // timeline, where its field can be seen.
        let place = key_place(tab, self.columns.collapsed());
        let can = |tab: &Tab, id: &silico_core::document::FeatureId, item| {
            let entry = tab.entry(id.as_str())?;
            Some(crate::feature_menu::off(tab, entry, item, place))
        };
        if rename && let Some(id) = selected.clone() {
            match can(tab, &id, crate::feature_menu::Item::Rename) {
                Some(None) => tab.start_rename(id, place),
                Some(Some(why)) => tab.message = Some(why),
                None => {}
            }
        }
        let mut deleted = false;
        if delete && let Some(id) = selected {
            match can(tab, &id, crate::feature_menu::Item::Delete) {
                Some(None) => {
                    tab.remove_feature(&self.sessions, id);
                    deleted = true;
                }
                Some(Some(why)) => tab.message = Some(why),
                None => {}
            }
        }
        for step in steps {
            tab.select_beside(step);
        }
        // Whether Esc goes on down its chain (section 3's order, the prototype's `escChain`):
        // a dialog's Esc, or `Tab::escape`. Not with a feature's name being typed: the name
        // is dropped, nothing sent (the field lost its focus to the Esc already).
        let chain = if esc && tab.renaming.is_some() {
            tab.renaming = None;
            false
        } else {
            esc
        };
        // Nor with a navigation bar's tool chosen: Esc is given first to what takes it before
        // the chain (`Tab::escape_first`); or else it lets the tool go, back to Select (the
        // chain's first step; the Orbit button's tooltip says so), before a dialog's Esc and
        // the rest of the chain.
        let chain = if chain && tab.view.tool.is_some() {
            if !tab.escape_first(&self.sessions) {
                tab.view.tool = None;
            }
            false
        } else {
            chain
        };
        if let Some(ask) = view {
            tab.view.ask(ask);
        }
        if look_at {
            tab.look_at();
        }
        let sessions = &self.sessions;
        if let Some(choice) = letter {
            tab.sketch_toggle(choice);
        }
        if construction {
            tab.sketch_construction(sessions);
        }
        if sketch_enter {
            tab.sketch_enter(sessions);
        }
        if sketch_delete {
            tab.sketch_delete(sessions);
        }
        if rebuild_all {
            tab.rebuild_all(sessions);
        }
        if rebuild {
            tab.rebuild(sessions);
        }
        let dialog_key = match (enter, chain && in_dialog) {
            (true, _) => Some(Key::Enter),
            (false, true) => Some(Key::Escape),
            (false, false) => None,
        };
        // Esc, with no dialog open: the reload's banner dismissed first, then the selection
        // cleared, then a rebuild running stopped, as the stop does (section 3's order).
        if chain && !in_dialog {
            tab.escape(sessions);
        }
        // Save, Finish, Undo, Redo, Reload, and Close: each pressed before the frame's first
        // left release acted on now, before the canvas has it; each after it once the canvas
        // has had the frame's events (`after_drawing`).
        if let Some(tab) = self.active {
            let pressed = |late: bool| DocumentKeys {
                tab,
                save: save && save_late == late,
                finish: finish && finish_late == late,
                undo: undo && undo_late == late,
                redo: redo && redo_late == late,
                reload: reload && reload_late == late,
                close: close && close_late == late,
            };
            let (now, later) = (pressed(false), pressed(true));
            self.document_keys = later.any().then_some(later);
            if now.any() {
                self.act_document_keys(ui, now);
            }
        }
        (
            save || undo
                || reload
                || redo
                || esc
                || close
                || enter
                || rebuild
                || rebuild_all
                || deleted
                || sketch_delete
                || construction
                || finish
                || sketch_enter,
            dialog_key,
        )
    }

    /// Whether something open holds the keys S would open the search over: a menu or popup
    /// (egui's, a feature's right-click menu among them), Select Other's menu, or sketch
    /// mode's canvas menu, in the tab shown. A modal (sketch mode's over-define prompt among
    /// them) holds every key itself ([`keys`](Self::keys)), so S never reaches here under one.
    fn search_held(&self, ctx: &egui::Context) -> bool {
        let tab = self
            .active_place()
            .filter(|_| !self.home)
            .and_then(|at| self.tabs.get(at));
        egui::Popup::is_any_open(ctx)
            || tab.is_some_and(|tab| {
                tab.select_other().holds_keys()
                    || tab
                        .sketch
                        .as_ref()
                        .is_some_and(|mode| mode.menu_at.is_some())
            })
    }

    /// Whether the tab shown holds sketch mode's over-define prompt (its offer).
    fn offered(&self) -> bool {
        self.active_place()
            .filter(|_| !self.start_shown())
            .and_then(|at| self.tabs.get(at))
            .and_then(|tab| tab.sketch.as_ref())
            .is_some_and(|mode| mode.offer().is_some())
    }

    /// `command`'s row in the search now: its name, and whether it can run and if not why,
    /// exactly where its button, its menu item, or its keys would do it, by the same rule
    /// they follow, the reason theirs where they give one. With no document shown (the start
    /// page) only New, Open, the search, and the sheet run.
    fn search_row(&self, command: Command) -> search::Row {
        use crate::feature_menu::{Item, Place};
        use search::{Can, Row};
        let on = |on: bool| if on { Can::Run } else { Can::Off(None) };
        let row = |can| Row {
            label: command.label(),
            can,
        };
        // As New and Open refuse while a quit closes the tabs (`refused_quitting`), in their
        // toasts' words.
        if self.quitting {
            match command {
                Command::New => return row(Can::Off(Some(start::NEW_PART_QUITTING.to_owned()))),
                Command::Open => return row(Can::Off(Some(start::OPEN_QUITTING.to_owned()))),
                _ => {}
            }
        }
        let tab = self
            .active_place()
            .filter(|_| !self.start_shown())
            .and_then(|at| self.tabs.get(at));
        let Some(tab) = tab else {
            return row(match command {
                Command::New | Command::Open | Command::Search | Command::Shortcuts => Can::Run,
                _ => Can::Off(Some(NO_DOCUMENT.to_owned())),
            });
        };
        // A feature menu's item, for the feature selected: named and off with its reason as
        // the menu has it, or off with none selected (no menu is open for none).
        let feature = |item: Item, place: Place| {
            let Some(entry) = tab
                .selection()
                .feature()
                .and_then(|id| tab.entry(id.as_str()))
            else {
                return row(Can::Off(None));
            };
            Row {
                label: crate::feature_menu::label(item, entry, place),
                can: match crate::feature_menu::off(tab, entry, item, place) {
                    None => Can::Run,
                    Some(why) => Can::Off(Some(why)),
                },
            }
        };
        let place = key_place(tab, self.columns.collapsed());
        match command {
            Command::New | Command::Open | Command::Search | Command::Shortcuts => row(Can::Run),
            Command::Save => row(on(save_offered(tab))),
            Command::SaveAs => row(on(self.save_as_offered())),
            Command::Revert => row(on(revertible(tab))),
            // Ctrl+W and File's Close close the tab shown, whatever it holds, asking first
            // if it holds edits.
            Command::Close => row(Can::Run),
            Command::Undo => row(on(tab.undoable())),
            Command::Redo => row(on(tab.redoable())),
            Command::Rename => feature(Item::Rename, place),
            // In sketch mode Del deletes the sketch's selection.
            Command::Delete if tab.in_sketch() => row(on(tab.sketch_deletable())),
            Command::Delete => feature(Item::Delete, place),
            Command::Suppress => feature(Item::Suppress, place),
            Command::FindInBrowser => feature(Item::Find, Place::Timeline),
            Command::FindInTimeline => feature(Item::Find, Place::Browser),
            Command::Rebuild => row(on(tab.can_rebuild())),
            Command::RebuildAll => row(on(tab.can_rebuild_all())),
            Command::Reload => row(match tab.reloadable() {
                Ok(()) => Can::Run,
                Err(why) => Can::Off(why.map(str::to_owned)),
            }),
            Command::Stop => row(on(tab.stoppable())),
            Command::WhatsWrong if tab.anything_wrong() => row(Can::Run),
            Command::WhatsWrong => {
                row(Can::Off(Some(crate::whats_wrong::NOTHING_WRONG.to_owned())))
            }
            Command::Fit
            | Command::Home
            | Command::Front
            | Command::Back
            | Command::Left
            | Command::Right
            | Command::Top
            | Command::Bottom
            | Command::Isometric => row(Can::Run),
            // Off where its keys only say why, in their words.
            Command::LookAt => row(match tab.look_at_target() {
                Ok(_) => Can::Run,
                Err(said) => Can::Off(Some(said)),
            }),
            Command::FilterFace | Command::FilterEdge | Command::FilterVertex => {
                row(on(tab.select_shown()))
            }
            Command::ClearSelection => row(on(tab.select_shown() && tab.selection_clearable())),
            Command::Hide => row(on(tab.hideable().is_some())),
            // The toolbar's buttons with no keys, on or off as the toolbar draws them, off
            // with their tooltips' reasons (not built yet, or what the part lacks).
            Command::CreateSketch
            | Command::Pad
            | Command::Pocket
            | Command::Revolve
            | Command::Groove
            | Command::Fillet
            | Command::Chamfer
            | Command::Union
            | Command::Subtract
            | Command::Intersect
            | Command::Measure
            | Command::Extend
            | Command::Split => row(
                match toolbar_shown(Some(tab), |shown| toolbar::searched(command, shown)) {
                    Some(Ok(_)) => Can::Run,
                    Some(Err(why)) => Can::Off(why.map(str::to_owned)),
                    None => Can::Off(None),
                },
            ),
            // The SKETCH tab's, while a sketch is open.
            Command::Line
            | Command::Rectangle
            | Command::Circle
            | Command::Arc
            | Command::Point
            | Command::Trim
            | Command::Dimension
            | Command::Construction
            | Command::FinishSketch => row(on(tab.in_sketch())),
            // Never listed (`search::LEFT_OUT`).
            Command::Orbit
            | Command::Pan
            | Command::Zoom
            | Command::SelectOther
            | Command::Ok
            | Command::Cancel
            | Command::NoRelations => row(Can::Off(None)),
        }
    }

    /// `command`, run from the search, the search closed and its field let go: as its keys
    /// do it, by their own code next frame ([`queued`](Self::queued)); or, for those whose
    /// key is Esc's chain (Stop rebuild, Clear selection) or that have none, as its button
    /// or menu item does it, through the same function. Whether the frame after is to be
    /// asked for.
    fn run_searched(&mut self, ctx: &egui::Context, command: Command) -> bool {
        use crate::feature_menu::{Item, Place};
        search::let_go(ctx);
        let place = self
            .active_place()
            .and_then(|at| self.tabs.get(at))
            .map(|tab| key_place(tab, self.columns.collapsed()));
        let shown = self
            .active_place()
            .filter(|_| !self.start_shown())
            .and_then(|at| self.tabs.get_mut(at));
        let sessions = &self.sessions;
        let remembered = &self.remembered;
        // A feature menu's item for the feature selected, as its menu does it.
        let menu_item = |tab: &mut Tab, item: Item, place: Place| {
            let act = tab
                .selection()
                .feature()
                .and_then(|id| tab.entry(id.as_str()))
                .map(|entry| crate::feature_menu::act_of(item, entry, place));
            if let Some(act) = act {
                crate::feature_menu::act(tab, sessions, act);
            }
        };
        match command {
            // The status bar's Stop.
            Command::Stop => {
                if let Some(tab) = shown {
                    tab.stop(sessions);
                }
            }
            // SELECT's Clear selection.
            Command::ClearSelection => {
                if let Some(tab) = shown {
                    tab.selection_mut().clear();
                }
            }
            // The File menu's Revert to saved, asking as it asks.
            Command::Revert => {
                if let Some(id) = shown.map(|tab| tab.id) {
                    self.revert(id);
                }
            }
            // The toolbar's buttons with no keys, as a click on the button does it, if it's on.
            Command::CreateSketch
            | Command::Pad
            | Command::Pocket
            | Command::Revolve
            | Command::Groove
            | Command::Fillet
            | Command::Chamfer
            | Command::Union
            | Command::Subtract
            | Command::Intersect
            | Command::Measure
            | Command::Extend
            | Command::Split => {
                if let Some(tab) = shown
                    && let Some(Ok(act)) =
                        toolbar_shown(Some(tab), |shown| toolbar::searched(command, shown))
                {
                    toolbar_act(tab, sessions, remembered, act);
                }
            }
            // The status bar's errors.
            Command::WhatsWrong => {
                if let Some(tab) = shown {
                    tab.whats_wrong = true;
                }
            }
            // The feature menus' items: Suppress where the feature was selected, the
            // timeline's Find in browser, and the browser's Find in timeline.
            Command::Suppress => {
                if let (Some(tab), Some(place)) = (shown, place) {
                    menu_item(tab, Item::Suppress, place);
                }
            }
            Command::FindInBrowser => {
                if let Some(tab) = shown {
                    menu_item(tab, Item::Find, Place::Timeline);
                }
            }
            Command::FindInTimeline => {
                if let Some(tab) = shown {
                    menu_item(tab, Item::Find, Place::Browser);
                }
            }
            // Each by its keys' own code.
            Command::New
            | Command::Open
            | Command::Save
            | Command::SaveAs
            | Command::Close
            | Command::Undo
            | Command::Redo
            | Command::Search
            | Command::Rename
            | Command::Delete
            | Command::Rebuild
            | Command::RebuildAll
            | Command::Reload
            | Command::Fit
            | Command::Home
            | Command::Front
            | Command::Back
            | Command::Left
            | Command::Right
            | Command::Top
            | Command::Bottom
            | Command::Isometric
            | Command::LookAt
            | Command::FilterFace
            | Command::FilterEdge
            | Command::FilterVertex
            | Command::Hide
            | Command::Line
            | Command::Rectangle
            | Command::Circle
            | Command::Arc
            | Command::Point
            | Command::Trim
            | Command::Dimension
            | Command::Construction
            | Command::FinishSketch
            | Command::Shortcuts => self.queued = Some(command),
            // Never listed (`search::LEFT_OUT`).
            Command::Orbit
            | Command::Pan
            | Command::Zoom
            | Command::SelectOther
            | Command::Ok
            | Command::Cancel
            | Command::NoRelations => {
                return false;
            }
        }
        ctx.request_repaint();
        true
    }

    /// The newest toast shown now, if one is, and when it was shown, by egui's clock.
    pub fn toast(&self) -> Option<(&str, f64)> {
        self.toasts
            .shown()
            .last()
            .map(|shown| (shown.toast.text.as_str(), shown.at))
    }

    /// The toasts shown this frame, if any are, raised over everything else of its order
    /// (egui's `Middle`, under every modal): over sketch mode's bar and palette and the
    /// timeline's rename field, as the prototype's `#toasts` (z 650) are over `.sketch-bar`
    /// (26) and `.palette` (22), so a press that raises one of them (egui raises an area
    /// clicked) never stands it over the toast; and right over the Modify box (`.modify-box`,
    /// 40), if it's drawn (`modify`), which raises itself each frame too: egui's end-of-pass
    /// sort keeps the order of the layers that each ask to be on top, so a box first shown
    /// after the toast would stay over it, but a layer's sublayer is placed straight after it.
    fn raise_toast(&self, ctx: &egui::Context, modify: Option<egui::LayerId>) {
        if self.toasts.shown().is_empty() {
            return;
        }
        let layer = crate::toast::layer();
        ctx.move_to_top(layer);
        if let Some(modify) = modify {
            ctx.set_sublayer(modify, layer);
        }
    }

    /// Every toast shown now, oldest first, each with when it was shown.
    pub fn toasts(&self) -> &[crate::toast::Shown] {
        self.toasts.shown()
    }

    /// Reload the tab of session `id` (Trevin's ask of 2026-11-09): asking first, naming
    /// them, if it would drop unsaved edits, as Close asks before it drops them; never of a
    /// file gone from disk, whose Reload drops nothing ([`Tab::reload`]).
    fn reload(&mut self, id: SessionId, now: f64) {
        let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) else {
            return;
        };
        match tab.reloadable() {
            Ok(()) => {}
            Err(None) => return,
            // As Rebuild everything does nothing in a dialog: the dialog's OK or Cancel
            // first.
            Err(Some(why)) => {
                self.toasts.push(Toast::info(why), now);
                return;
            }
        }
        // An untitled part's edits are all it is: it's only rebuilt, never asked about.
        if tab.unsaved() && !tab.file_gone() && !tab.is_untitled() {
            tab.show_changes(&self.sessions);
            self.asking = Some(Asking::Reload(id));
        } else {
            tab.reload(&self.sessions);
        }
    }

    /// Revert to saved for the tab of session `id` (the File menu's item, and the command
    /// search's): nothing while it isn't revertible ([`revertible`]); else asking first,
    /// as Close and Reload ask, if it would drop unsaved edits, as SolidWorks' Reload warns
    /// before it loses unsaved changes (docs/ux/solidworks.md, §6). *Departure from the
    /// approved prototype,* whose `revert` drops them asking nothing (docs/design/m5.0-app.md,
    /// section 4). With none, the `rollback` is sent at once, as before.
    fn revert(&mut self, id: SessionId) {
        let Some(tab) = self
            .tabs
            .iter_mut()
            .find(|tab| tab.id == id)
            .filter(|tab| revertible(tab))
        else {
            return;
        };
        if tab.unsaved() {
            self.asking = Some(Asking::Revert(id));
        } else {
            tab.revert(&self.sessions, false);
        }
    }

    /// Whether `close`, just asked for, is held, or called off: text typed in a field of a
    /// tab it closes is sent first, so it's asked about as any edit is, never dropped; and
    /// while a change is still to answer, [`resume_close`](Self::resume_close) goes on with
    /// it. The window's, held, takes every tab's, so a tab's asked for meanwhile is its.
    fn hold_close(&mut self, close: Held) -> bool {
        let held = self.held_close.map(|(held, _)| held);
        if held == Some(Held::Window) && close != Held::Window {
            return true;
        }
        for tab in self.tabs.iter_mut().filter(|tab| close.closes(tab.id)) {
            tab.send_typed(&self.sessions);
        }
        if self.call_off_if_refused(close) {
            return true;
        }
        let waits = self.unanswered(close);
        // Asked again, its wait isn't started over.
        if waits && held != Some(close) {
            self.held_close = Some((close, self.frame_time));
        }
        waits
    }

    /// Whether a change of a tab `close` closes is still to answer.
    fn unanswered(&self, close: Held) -> bool {
        let mut closing = self.tabs.iter().filter(|tab| close.closes(tab.id));
        closing.any(Tab::holds_close)
    }

    /// `close` called off if a change of a tab it closes was refused: that tab shown, saying
    /// why, and the close's question gone, if one is up. Whether it was.
    fn call_off_if_refused(&mut self, close: Held) -> bool {
        let mut closing = self.tabs.iter().filter(|tab| close.closes(tab.id));
        let Some(id) = closing.find(|tab| tab.refuses_close()).map(|tab| tab.id) else {
            return false;
        };
        self.held_close = None;
        self.active = Some(id);
        self.home = false;
        if let Some(Asking::Close(_) | Asking::Quit) = self.asking {
            self.asking = None;
        }
        true
    }

    /// `close`'s question asked, the close held till it's answered. An export dialog it
    /// replaces is cancelled, as its Cancel would.
    fn ask_close(&mut self, close: Held) {
        if let Some(Asking::Export(id)) = self.asking
            && let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id)
        {
            tab.stop_export();
        }
        self.export = None;
        self.asking = Some(close.question());
        self.held_close = Some((close, self.frame_time));
        self.close_line = 0.0;
    }

    /// The close held gone on with (Fable, 2026-12-24, #802): called off by a change refused;
    /// asked about once it has waited [`CLOSE_WAIT`] for its tabs' changes, its Save off, and
    /// what it waits for said, till they're answered; and, once they all are, asked for again,
    /// or left to its question, if that's up and anything is unsaved.
    fn resume_close(&mut self, ctx: &egui::Context) {
        let Some((close, since)) = self.held_close else {
            return;
        };
        let asked = self.asking == Some(close.question());
        // A tab's never asked over a question the person has opened meanwhile.
        let over = !asked && self.asking.is_some() && close != Held::Window;
        if over || self.call_off_if_refused(close) {
            return;
        }
        if self.unanswered(close) {
            // Only a frame drawn asks: a close held while the window is hidden waits from the
            // first that shows it.
            if asked || self.frame_time.is_infinite() {
                return;
            }
            let since = since.min(self.frame_time);
            self.held_close = Some((close, since));
            let left = CLOSE_WAIT - (self.frame_time - since);
            if left <= 0.0 {
                self.ask_close(close);
            } else {
                ctx.request_repaint_after_secs(left as f32);
            }
            return;
        }
        let mut closing = self.tabs.iter().filter(|tab| close.closes(tab.id));
        // Whether they leave anything unsaved is known once a `status` read after them says.
        if !closing.clone().all(Tab::synced) {
            ctx.request_repaint();
            return;
        }
        if asked && closing.any(Tab::unsaved) {
            return;
        }
        self.held_close = None;
        if asked {
            self.asking = None;
        }
        match close {
            Held::Tab(id) => self.close(id),
            Held::Window => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
        }
    }

    /// What the question of `close` says it waits for, while a change of a tab it closes is
    /// still to answer (Fable's words, 2026-12-24, #802).
    fn close_waits_for(&self, close: Held) -> Option<String> {
        let waiting = |tab: &&Tab| close.closes(tab.id) && tab.holds_close();
        let tabs: Vec<&Tab> = self.tabs.iter().filter(waiting).collect();
        let on = match (close, tabs.as_slice()) {
            (_, []) => return None,
            (Held::Tab(_), [tab, ..]) => tab.change_on(),
            (Held::Window, [tab]) => Some(tab.name().to_owned()),
            (Held::Window, tabs) => {
                let names: Vec<&str> = tabs.iter().map(|tab| tab.name()).collect();
                return Some(format!(
                    "Changes to {} aren't finished yet. Save all waits for them; Don't save \
                     stops them.",
                    names.join(", ")
                ));
            }
        };
        let on = on.map(|on| format!(" to {on}")).unwrap_or_default();
        let save = match close {
            Held::Tab(_) => "Save",
            Held::Window => "Save all",
        };
        Some(format!(
            "A change{on} isn't finished yet. {save} waits for it; Don't save stops it."
        ))
    }

    /// Close the tab of session `id`, held while a change of it is still to answer, text typed
    /// in it among them ([`hold_close`](Self::hold_close)): asking first if it holds edits
    /// (decision 1).
    fn close(&mut self, id: SessionId) {
        if self.hold_close(Held::Tab(id)) {
            return;
        }
        let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) else {
            return;
        };
        if tab.unsaved() {
            self.ask_close(Held::Tab(id));
        } else {
            tab.close(&self.sessions);
        }
    }

    /// The native dialog's answer, if it has come, never waited for: Open's panel's pick
    /// opened; the Save panel's pick saved as ([`saved_as`](Self::saved_as)); a path picked
    /// through Browse… filling the path field of the question it was asked from (the
    /// typed-path Open's opens it), if that question is still asked; a cancel, or a question
    /// no longer asked, changes nothing (but a cancelled Save panel that was to close its
    /// tab refuses the close), nor does Export's while its export runs or asks whether to
    /// replace. Whether a command was started.
    fn take_browsed(&mut self) -> bool {
        let Some(answer) = self.browsing.as_mut().and_then(Browsing::poll) else {
            return false;
        };
        let Some(Browsing { what, .. }) = self.browsing.take() else {
            return false;
        };
        let Some(path) = answer else {
            if let Browsed::SaveAs {
                session,
                then_close: true,
            } = what
            {
                self.save_panel_refused(session);
            }
            return false;
        };
        if let Some(folder) = path
            .parent()
            .filter(|folder| !folder.as_os_str().is_empty())
        {
            self.last_folder = Some(folder.to_path_buf());
        }
        let path = match path.into_os_string().into_string() {
            Ok(path) => path,
            Err(path) => {
                self.message = Some(not_utf8(&path));
                self.message_from = None;
                if let Browsed::SaveAs {
                    session,
                    then_close: true,
                } = what
                {
                    self.save_panel_refused(session);
                }
                return false;
            }
        };
        let what = match what {
            Browsed::Field(what) if self.asking.as_ref() == Some(&what) => what,
            Browsed::Field(_) => return false,
            Browsed::Open => {
                // Open's panel: the file picked opened, as Browse…'s pick in the typed-path
                // Open is, its tab and the recent documents following once it answers.
                self.open(&path, false);
                return true;
            }
            Browsed::SaveAs {
                session,
                then_close,
            } => return self.saved_as(session, path, then_close),
        };
        match what {
            Asking::Open => {
                self.open(&path, false);
                // As a typed path's open takes it.
                self.open_path.clear();
                self.asking = None;
                return true;
            }
            Asking::SaveAs { .. } => self.save_as_path = path,
            Asking::Export(id) => {
                // Its path field is off while the export runs or asks whether to replace.
                let idle = self
                    .tabs
                    .iter()
                    .any(|tab| tab.id == id && !tab.exporting() && tab.export_replacing.is_none());
                if let Some(form) = self
                    .export
                    .as_mut()
                    .filter(|form| idle && form.session == id)
                {
                    form.browsed(path);
                }
            }
            Asking::Close(_)
            | Asking::Quit
            | Asking::Replace { .. }
            | Asking::Changes(_)
            | Asking::Reload(_)
            | Asking::Revert(_) => {}
        }
        false
    }

    /// The Save panel's pick, `path`, for `session`'s document: saved as it, `.silico`
    /// added if its name hasn't it ([`browse::document_path`]) (`commit` with the path, and
    /// `replace` if the panel asked about a file there: if it was picked as it is, but not
    /// if `.silico` was added, so a file by that name is asked about), then closed if
    /// `then_close`, if its tab is still open and not closing (Don't save chosen while a
    /// panel of the portal's was open); else nothing. Its own file picked is a Save (the core
    /// refuses a Save As to it, and the tab saves instead). Whether a command was started.
    fn saved_as(&mut self, session: SessionId, path: String, then_close: bool) -> bool {
        let Some(tab) = self
            .tabs
            .iter_mut()
            .find(|tab| tab.id == session && !tab.closing())
        else {
            return false;
        };
        let (path, added) = browse::document_path(path);
        // Its own file picked (by any path to it) is refused by the core as its own, which
        // the tab then takes as a Save.
        tab.save_as(&self.sessions, path, !added, then_close);
        true
    }

    /// `session`'s Save panel, which was to close its tab, cancelled (or its pick unusable):
    /// the close refused, so a quit stops.
    fn save_panel_refused(&mut self, session: SessionId) {
        if let Some(name) = self
            .tabs
            .iter()
            .find(|tab| tab.id == session)
            .map(|tab| tab.name().to_owned())
        {
            self.close_refused(&name);
        }
    }

    /// The Browse… button beside a path field, if the app has native dialogs: off while one
    /// is open.
    fn browse_button(&self) -> Option<modal::Button<'static>> {
        self.browser
            .as_ref()
            .map(|_| browse::button(self.browsing.is_none()))
    }

    /// Open (File > Open…, Command+O, the start page's Open…): the platform's own open panel
    /// at once, the file picked opened when it answers ([`take_browsed`](Self::take_browsed)),
    /// a cancel doing nothing. With no native dialogs, or one that won't open, or while
    /// another native dialog is open (a Browse…'s), the typed-path Open asked instead; while
    /// Open's own panel is open, nothing.
    fn ask_open(&mut self, ctx: &egui::Context) {
        // Nothing asked while a quit closes the tabs, whose pick would only be refused: a
        // panel or question open holds up the quit's Save panels (`next_quit_save`).
        if self.refused_quitting(|| start::OPEN_QUITTING.to_owned()) {
            ctx.request_repaint();
            return;
        }
        let typed = Asking::Open;
        match &self.browsing {
            Some(browsing) if browsing.what == Browsed::Open => return,
            Some(_) => {
                self.asking = Some(typed);
                return;
            }
            None => {}
        }
        let Some(ask) = self.ask_of(&typed) else {
            return;
        };
        if !self.start_browsing(Browsed::Open, &ask, ctx) {
            self.asking = Some(typed);
        }
    }

    /// Save As (File > Save As…, Command+Shift+S), and an untitled part's Save (Command+S,
    /// the app bar's Save, and Close's and Quit's, which then close it, `then_close`): the
    /// platform's own Save panel for `session`'s document at once, which saves it as the
    /// file picked when it answers ([`saved_as`](Self::saved_as)). With no native dialogs,
    /// or one that won't open, or while another native dialog is open, the typed Save As
    /// asked instead; while this document's own Save panel is open, nothing more (but a
    /// close asked meanwhile is taken on by it).
    fn ask_save_as(&mut self, session: SessionId, then_close: bool, ctx: &egui::Context) {
        let typed = Asking::SaveAs {
            session,
            then_close,
        };
        match &mut self.browsing {
            Some(Browsing {
                what:
                    Browsed::SaveAs {
                        session: open,
                        then_close: closes,
                    },
                ..
            }) if *open == session => {
                *closes |= then_close;
                return;
            }
            Some(_) => {
                self.save_as_path.clear();
                self.asking = Some(typed);
                return;
            }
            None => {}
        }
        let Some(ask) = self.ask_of(&typed) else {
            return;
        };
        let panel = Browsed::SaveAs {
            session,
            then_close,
        };
        if !self.start_browsing(panel, &ask, ctx) {
            self.save_as_path.clear();
            self.asking = Some(typed);
        }
    }

    /// The native dialog of `asking`'s path field, opened, its answer polled each frame; if
    /// none will open, said.
    fn browse(&mut self, asking: Asking, ctx: &egui::Context) {
        if self.browsing.is_some() {
            return;
        }
        let Some(ask) = self.ask_of(&asking) else {
            return;
        };
        if !self.start_browsing(Browsed::Field(asking), &ask, ctx) {
            self.message = Some("The file dialog didn't open: type the path".to_owned());
            self.message_from = None;
        }
    }

    /// The native dialog `ask`, opened for `what`, its answer polled each frame: whether one
    /// opened (none without native dialogs).
    fn start_browsing(&mut self, what: Browsed, ask: &Ask, ctx: &egui::Context) -> bool {
        let Some(answer) = self
            .browser
            .as_mut()
            .and_then(|browser| browser.browse(ask))
        else {
            return false;
        };
        self.browsing = Some(Browsing::new(what, answer, ctx));
        true
    }

    /// What the native dialog of `asking`'s path field is asked: where it starts, its
    /// filters, and its title. None for a question with no path, or of a tab or form gone.
    fn ask_of(&self, asking: &Asking) -> Option<Ask> {
        let tab = |id: SessionId| self.tabs.iter().find(|tab| tab.id == id);
        // The document's folder, or else the last a dialog picked in (else the platform's).
        let folder = |document: Option<&str>| {
            document
                .and_then(browse::folder_of)
                .or_else(|| self.last_folder.clone())
        };
        let ask = match asking {
            Asking::Open => {
                let shown = self.active_place().and_then(|at| self.tabs.get(at));
                Ask {
                    pick: Pick::Open,
                    title: "Open document".to_owned(),
                    filters: vec![browse::DOCUMENTS],
                    folder: folder(shown.and_then(|tab| tab.path.as_deref())),
                    file_name: None,
                }
            }
            Asking::SaveAs { session, .. } => {
                let tab = tab(*session)?;
                Ask {
                    pick: Pick::Save,
                    title: format!("Save {} as", tab.name()),
                    filters: vec![browse::DOCUMENTS],
                    folder: folder(tab.path.as_deref()),
                    // An untitled part's: its name, a document's.
                    file_name: match &tab.path {
                        Some(path) => browse::file_name_of(path),
                        None => Some(format!("{}.silico", tab.name())),
                    },
                }
            }
            Asking::Export(id) => {
                let tab = tab(*id)?;
                let form = self.export.as_ref().filter(|form| form.session == *id)?;
                // An untitled part's: the folder of the path in its field, if that's a full
                // one (it has no folder of its own).
                let typed = std::path::Path::new(&form.path)
                    .is_absolute()
                    .then_some(form.path.as_str());
                Ask {
                    pick: Pick::Save,
                    title: format!("Export {}", tab.name()),
                    filters: browse::export_filters(form.step),
                    folder: folder(tab.path.as_deref().or(typed)),
                    file_name: browse::file_name_of(&form.path),
                }
            }
            Asking::Close(_)
            | Asking::Quit
            | Asking::Replace { .. }
            | Asking::Changes(_)
            | Asking::Reload(_)
            | Asking::Revert(_) => {
                return None;
            }
        };
        Some(ask)
    }

    /// The application bar (section 8; docs/design/m5-ui/DESIGN.md, *Layout*): Home, the
    /// File menu, Save, Undo and Redo, the open documents' tabs, an asterisk on a changed
    /// one's (docs/ux/solidworks.md, §6), scrolling across when they overflow, New part after
    /// them, and Search commands and Keyboard shortcuts at the right. On macOS it's the
    /// window's title bar (`bar`).
    fn app_bar(&mut self, ui: &mut Ui, next_frame: &mut bool) {
        egui::Panel::top("app_bar")
            .exact_size(theme::TOP_BAR_HEIGHT)
            .frame(egui::Frame::NONE.fill(theme::TOP_BAR_BG))
            .show_separator_line(false)
            .show(ui, |ui| {
                let bar = ui.max_rect();
                bar::move_window(ui, bar);
                bar::border(ui, bar);
                // The row above the border, its items centred in it.
                let row =
                    egui::Rect::from_min_max(bar.min, egui::pos2(bar.right(), bar.bottom() - 1.0));
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(row)
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = theme::APP_BAR_ITEM_SPACING;
                        bar::inset(ui);
                        self.app_bar_buttons(ui, next_frame);
                        bar::separator(ui);
                        self.document_tabs(ui, next_frame);
                        self.app_bar_trailing(ui, next_frame);
                    },
                );
            });
    }

    /// The app bar's buttons: Home, at the far left (the start page, over the open
    /// documents), the File menu, Save, Undo, and Redo.
    fn app_bar_buttons(&mut self, ui: &mut Ui, next_frame: &mut bool) {
        let start_shown = self.start_shown();
        let home = bar::button(ui, Icon::Home, None, "Home", true, Some(start_shown));
        let home = bar::tooltip(
            home,
            "Home",
            None,
            Some("New, Open, and the documents opened lately"),
        );
        if home.clicked() {
            self.home = true;
        }
        let file = bar::button(ui, Icon::Menu, Some("File"), "File", true, None);
        bar::menu(&file, |ui| self.file_menu(ui, next_frame));
        // Off on Home, as the shortcuts are (the prototype's `S.view === 'doc'`): the
        // document is hidden.
        let tab = self
            .active_place()
            .filter(|_| !start_shown)
            .and_then(|at| self.tabs.get_mut(at));
        // Off while a dialog or a sketch is open: its OK or Finish, or its Cancel, ends its
        // edits first. On for an untitled part with no edits too, its first save writing it,
        // but not while it closes or a Save As of its runs.
        let unsaved = tab.as_ref().is_some_and(|tab| save_offered(tab));
        let said = tab.as_ref().filter(|_| unsaved).map(|tab| match tab.path {
            Some(_) => format!("Writes your edits to {}", tab.name()),
            None => format!("Asks where to save {}, then writes it", tab.name()),
        });
        let save = bar::button(ui, Icon::Save, None, Command::Save.label(), unsaved, None);
        let shortcut = Command::Save.shown(ui.ctx());
        if bar::tooltip(save, Command::Save.label(), shortcut, said.as_deref()).clicked()
            && let Some(tab) = tab
        {
            // An untitled part's asks where, through the Save panel.
            if tab.is_untitled() {
                let (id, ctx) = (tab.id, ui.ctx().clone());
                self.ask_save_as(id, false, &ctx);
            } else {
                tab.save(&self.sessions, false);
                *next_frame = true;
            }
        }
        let tab = self
            .active_place()
            .filter(|_| !start_shown)
            .and_then(|at| self.tabs.get(at));
        let (undoable, redoable) =
            tab.map_or((false, false), |tab| (tab.undoable(), tab.redoable()));
        // Each names the step it would take, as the prototype's `data-tip` does ("Undo: Edit
        // Pad"); off, or with no step it can name, its word alone.
        let titled = |word: &str, step: Option<String>| match step {
            Some(step) => format!("{word}: {step}"),
            None => word.to_owned(),
        };
        let undo_title = titled(Command::Undo.label(), tab.and_then(|tab| tab.undo_step()));
        let redo_title = titled(Command::Redo.label(), tab.and_then(|tab| tab.redo_step()));
        // Redo's shortcut as the prototype names it: Shift+Command+Z on macOS, Ctrl+Y
        // elsewhere (each works on both): the registry's.
        for (undo, icon, command, enabled, title) in [
            (true, Icon::Undo, Command::Undo, undoable, undo_title),
            (false, Icon::Redo, Command::Redo, redoable, redo_title),
        ] {
            let word = command.label();
            let button = bar::button(ui, icon, None, word, enabled, None);
            if bar::tooltip(button, &title, command.shown(ui.ctx()), None).clicked()
                && let Some(tab) = self.active_place().and_then(|at| self.tabs.get_mut(at))
            {
                tab.step(&self.sessions, undo);
                *next_frame = true;
            }
        }
    }

    /// The File menu's items: New, Open…, Save As…, Export…, Revert to saved, Reload, and
    /// Close.
    fn file_menu(&mut self, ui: &mut Ui, next_frame: &mut bool) {
        let open = !self.tabs.is_empty();
        let revertible = self
            .active_place()
            .and_then(|at| self.tabs.get(at))
            .is_some_and(revertible);
        // New asks nothing: an untitled part at once.
        if ui.button("New").clicked() {
            self.new_part();
            *next_frame = true;
            ui.close();
        }
        if ui.button("Open…").clicked() {
            let ctx = ui.ctx().clone();
            self.ask_open(&ctx);
            ui.close();
        }
        if ui
            .add_enabled(self.save_as_offered(), egui::Button::new("Save As…"))
            .clicked()
        {
            if let Some(id) = self.active {
                let ctx = ui.ctx().clone();
                self.ask_save_as(id, false, &ctx);
            }
            ui.close();
        }
        // Off while the tab closes, as Save As is.
        if ui
            .add_enabled(self.save_as_offered(), egui::Button::new("Export…"))
            .clicked()
        {
            if let Some(tab) = self.active_place().and_then(|at| self.tabs.get_mut(at)) {
                tab.export_opened();
                self.export = Some(match &tab.path {
                    Some(path) => ExportForm::new(tab.id, path),
                    None => ExportForm::untitled(tab.id, tab.name(), self.documents.as_deref()),
                });
                self.asking = Some(Asking::Export(tab.id));
            }
            ui.close();
        }
        if ui
            .add_enabled(revertible, egui::Button::new(Command::Revert.label()))
            .clicked()
        {
            if let Some(id) = self.active {
                self.revert(id);
                *next_frame = true;
            }
            ui.close();
        }
        // Reload (⌘R, Ctrl+R elsewhere), off while the tab closes, as Revert is, and in a
        // dialog, as Rebuild everything is.
        let reloadable = self
            .active_place()
            .and_then(|at| self.tabs.get(at))
            .is_some_and(|tab| tab.reloadable().is_ok());
        let label = Command::Reload.label();
        if ui
            .add_enabled(reloadable, egui::Button::new(label))
            .clicked()
        {
            if let Some(id) = self.active {
                let now = ui.input(|input| input.time);
                self.reload(id, now);
                *next_frame = true;
            }
            ui.close();
        }
        if ui.add_enabled(open, egui::Button::new("Close")).clicked() {
            if let Some(id) = self.active {
                self.close(id);
            }
            *next_frame = true;
            ui.close();
        }
    }

    /// After the tabs (the prototype's `#appbar`): New part, 4 beyond the last tab, and at
    /// the bar's right Search commands and Keyboard shortcuts, each opening what its key
    /// opens (`Ctrl+N`, `S`, `?`).
    fn app_bar_trailing(&mut self, ui: &mut Ui, next_frame: &mut bool) {
        ui.add_space(theme::APP_BAR_NEW_MARGIN);
        let new = bar::button(ui, Icon::Plus, None, Command::New.label(), true, None);
        let shortcut = Command::New.shown(ui.ctx());
        if bar::tooltip(new, Command::New.label(), shortcut, None).clicked() {
            self.new_part();
            *next_frame = true;
        }
        // The rest of the row is `.ab-spacer`'s; the two at its right end, 8 short of it.
        let right = ui.max_rect().right() - theme::APP_BAR_PADDING;
        ui.add_space((right - bar::RIGHT_GROUP_WIDTH - ui.cursor().left()).max(0.0));
        for (icon, command) in [
            (Icon::Search, Command::Search),
            (Icon::Help, Command::Shortcuts),
        ] {
            let button = bar::button(ui, icon, None, command.label(), true, None);
            let shortcut = command.shown(ui.ctx());
            if bar::tooltip(button, command.label(), shortcut, None).clicked() {
                match command {
                    Command::Search => self.search = Some(Search::default()),
                    _ => self.sheet = Some(Sheet::default()),
                }
            }
        }
    }

    /// The open documents' tabs, after the separator: a click shows one's document, and its
    /// ×, shown while it's hovered or shown, closes it. A tab newly shown is scrolled into
    /// view.
    fn document_tabs(&mut self, ui: &mut Ui, next_frame: &mut bool) {
        let start_shown = self.start_shown();
        let mut show = None;
        let mut close = None;
        let in_view = &mut self.tab_in_view;
        bar::tab_strip(ui, |ui| {
            for (at, tab) in self.tabs.iter().enumerate() {
                let active = Some(tab.id) == self.active && !start_shown;
                let drawn = bar::doc_tab(
                    ui,
                    &bar::DocTab {
                        name: tab.name(),
                        path: tab.path.as_deref(),
                        unsaved: tab.unsaved(),
                        active,
                        first: at == 0,
                        errors: tab.errors() > 0,
                        changed: !tab.outside.is_empty(),
                    },
                );
                // Scrolled to until it's in view; then left where the person scrolls.
                if active && *in_view != Some(tab.id) && drawn.in_view(ui) {
                    *in_view = Some(tab.id);
                }
                if drawn.close.clicked() {
                    close = Some(tab.id);
                } else if drawn.tab.clicked() {
                    show = Some(tab.id);
                }
            }
        });
        if let Some(id) = show {
            self.active = Some(id);
            self.home = false;
        }
        if let Some(id) = close {
            self.close(id);
            *next_frame = true;
        }
    }

    /// The toolbar (section 8; `toolbar`): the Design workspace's SOLID tab and its panels,
    /// CREATE's tools each opening its feature's dialog (M5.8): the features that sweep a
    /// sketch's profile (those that cut, only with a body to cut), solids being made
    /// sketch-first (Trevin's decision of 2026-11-09), never as primitives; and
    /// SELECT's Clear selection. In a sketch, SKETCH's: a tool chosen, or left if it's on,
    /// Construction turned on or off, as their keys do, a relation made of the selection, and
    /// Finish Sketch.
    fn toolbar(&mut self, ui: &mut Ui, next_frame: &mut bool) {
        let mut tab = self
            .active
            .and_then(|active| self.tabs.iter_mut().find(|tab| tab.id == active));
        let act = toolbar_shown(tab.as_deref(), |shown| toolbar::show(ui, shown));
        if let (Some(tab), Some(act)) = (tab.as_mut(), act) {
            *next_frame |= toolbar_act(tab, &self.sessions, &self.remembered, act);
        }
    }

    /// The status bar (`crate::status`): the rebuild (`status.rebuild`) or the session's own
    /// reload, the stop button (`cancel` naming the rebuild, on while it runs, whatever
    /// command runs: section 3, *Stop*), Rebuild, the last refusal, the file on disk (its
    /// chip offering again the choice kept), whether the document is saved, and Shortcuts,
    /// which opens the shortcut sheet.
    fn status_bar(&mut self, ui: &mut Ui, next_frame: &mut bool) {
        let shortcuts = egui::Panel::bottom("status_bar")
            .exact_size(theme::STATUS_BAR_HEIGHT)
            .resizable(false)
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                let message = self.message.clone();
                let Some(tab) = self.active_place().and_then(|at| self.tabs.get_mut(at)) else {
                    // No document: how the warm start stands (decision 10).
                    let warming = self.warm.as_ref().map(Warm::state);
                    let asked = crate::status::bar(ui, &crate::status::unopened(warming, message));
                    return asked.shortcuts;
                };
                let asked = crate::status::bar(ui, &crate::status::of(tab, message));
                if asked.stop {
                    tab.stop(&self.sessions);
                    *next_frame = true;
                }
                if asked.rebuild {
                    tab.rebuild(&self.sessions);
                    *next_frame = true;
                }
                if asked.whats_wrong {
                    tab.whats_wrong = true;
                }
                if asked.disk
                    && tab.disk_choice == DiskChoice::Kept
                    && let Some(disk) = tab.status.as_ref().and_then(|status| status.disk)
                {
                    // The edits kept over a file changed on disk: the choice offered again.
                    tab.disk_choice = DiskChoice::Offered(disk);
                }
                asked.shortcuts
            })
            .inner;
        if shortcuts {
            self.sheet = Some(Sheet::default());
        }
    }

    /// Sketch mode's panels in the canvas while a sketch is open in the tab shown (the
    /// prototype's): the sketch bar at the canvas's top centre, its Finish Sketch and Cancel
    /// taken, and the Sketch Palette at its right, each of the order under the modals
    /// ([`modal::UNDER_MODALS`]). The Modify box's layer, if it's drawn.
    fn sketch_canvas(&mut self, ui: &mut Ui, next_frame: &mut bool) -> Option<egui::LayerId> {
        // A tab not shown has no menu open: it closes as the tab is hidden.
        let shown_at = self.active_place();
        for (at, tab) in self.tabs.iter_mut().enumerate() {
            if Some(at) != shown_at
                && let Some(mode) = tab.sketch.as_mut()
            {
                mode.menu_at = None;
            }
        }
        // Under a modal, the bar, the palette, and the Modify box are inert, and the canvas's
        // menu closed. The over-define prompt waits under one asked over it: egui raises an
        // area first shown over every other of its order (its end-of-pass sort keeps that
        // order, whichever asks to be on top), so drawn then it would stand over the modal
        // on top, which [`OnTop`] has over it; it shows once that one has gone, as a replace's
        // question waits for no other to be asked. Under the command search, it waits for
        // the search to close, which it does as the offer comes (`after_drawing`), so the
        // prompt's 1 and 2 are never typed in the search's field.
        let top = self.on_top();
        let (behind, offer_waits) = (top > OnTop::Window, top > OnTop::Offer);
        let sessions = &self.sessions;
        let tab = self.active_place().and_then(|at| self.tabs.get_mut(at))?;
        let name = tab.sketch_name();
        let (revision, enabled, id) = (tab.revision, !tab.closing(), tab.id);
        let mode = tab.sketch.as_mut()?;
        let canvas = self.canvas.unwrap_or_else(|| ui.ctx().content_rect());
        let bar = mode.bar_view(&name, enabled);
        let view = mode.palette_view(revision, tab.drag.as_ref());
        // Smart Dimension's Modify box, at its dimension's text, and the over-define prompt
        // (SD7), each the prototype's.
        let modify = mode.modify_view();
        // Known by the tab's session and the sketch mode's opening, so each sketch mode's
        // boxes are its own.
        let owner = sketch::dimension::modify_owner(&id, mode.serial);
        let modify_layer = modify.as_ref().map(|view| {
            let area = sketch::dimension::modify_area(owner, view.opened);
            egui::LayerId::new(modal::UNDER_MODALS, area)
        });
        let offer = mode.offer_view(&name).filter(|_| !offer_waits);
        if behind {
            mode.menu_at = None;
        }
        let menu = mode.menu_at.map(|at| (at, mode.tools.busy()));
        let mut action = BarAction::None;
        let (bar_at, bar_width) = sketch_bar_place(ui.ctx(), canvas, &bar);
        let area = egui::Area::new(sketch::dimension::bar_area(&id))
            .order(modal::UNDER_MODALS)
            .fixed_pos(bar_at)
            .pivot(egui::Align2::LEFT_TOP);
        let bar_drawn = modal::area(ui.ctx(), area, behind, |ui| {
            action = sketch::bar::sketch_bar(ui, &bar, bar_width);
        })
        .response
        .rect;
        // Pinned at the canvas's top right, under the ViewCube, as the prototype's is, and
        // kept above the canvas's bottom by the prototype's margin: its body scrolls if it
        // doesn't fit.
        let palette_at = canvas.right_top() + PALETTE_FROM_CORNER;
        let palette_height = canvas.bottom() - PALETTE_MARGIN - palette_at.y;
        let area = egui::Area::new(sketch::dimension::palette_area(&id))
            .order(modal::UNDER_MODALS)
            .fixed_pos(palette_at);
        let shown = modal::area(ui.ctx(), area, behind, |ui| {
            sketch::bar::palette(ui, &view, &mut mode.settings, palette_height)
        });
        let (look_at, palette) = (shown.inner, shown.response.rect);
        mode.panels = Some(sketch::Panels {
            bar: bar_drawn,
            palette,
        });
        match action {
            BarAction::None => {}
            BarAction::Finish => tab.finish_sketch(sessions, true),
            BarAction::Cancel => tab.finish_sketch(sessions, false),
        }
        // The palette's Look At, as ⌘8 is.
        if look_at {
            tab.look_at();
        }
        *next_frame |= action != BarAction::None;
        // Whole in the canvas, and clear of the palette.
        if let Some(asked) = modify.and_then(|view| {
            sketch::dimension::modify_box(ui.ctx(), owner, &view, canvas, palette, behind)
        }) {
            tab.sketch_modify(sessions, asked);
            *next_frame = true;
        }
        // The canvas's right-click menu, at the click (the prototype's): what it asks done,
        // and closed by it, or by any button pressed outside it (a click, a drag, a right
        // click, there or off the canvas).
        if let Some((at, busy)) = menu {
            let mut asked = sketch::bar::MenuAction::None;
            let ppp = ui.ctx().pixels_per_point();
            let area = egui::Id::new(("sketch_menu", id.to_string()));
            let layer = egui::LayerId::new(egui::Order::Foreground, area);
            let opening = !ui.ctx().memory(|m| m.areas().visible_last_frame(&layer));
            let shown = egui::Area::new(area)
                .fixed_pos(sketch::bar::menu_corner(at, ppp))
                .order(egui::Order::Foreground)
                .show(ui.ctx(), |ui| {
                    ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                        node.set_role(egui::accesskit::Role::Menu);
                        node.set_label("Sketch menu");
                    });
                    // Framed as every menu is (`.menu`, the theme's), as the canvas's.
                    crate::menu::frame(ui).show(ui, |ui| {
                        asked = sketch::bar::canvas_menu(ui, busy);
                    });
                });
            match asked {
                sketch::bar::MenuAction::None => {}
                sketch::bar::MenuAction::EndChain => tab.sketch_end_chain(sessions),
                // As the bar's button and D choose it.
                sketch::bar::MenuAction::Dimension => {
                    tab.sketch_toggle(sketch::tools::Choice::Dimension);
                }
                sketch::bar::MenuAction::Finish => tab.finish_sketch(sessions, true),
                sketch::bar::MenuAction::Cancel => tab.finish_sketch(sessions, false),
            }
            let menu_rect = shown.response.rect;
            let away =
                ui.input(|i| sketch::bar::pressed_off_menu(&i.events, menu_rect, ppp, opening));
            if (asked != sketch::bar::MenuAction::None || away)
                && let Some(mode) = tab.sketch.as_mut()
            {
                mode.menu_at = None;
            }
            *next_frame |= asked != sketch::bar::MenuAction::None;
        }
        if let Some(choice) =
            offer.and_then(|view| sketch::dimension::offer_prompt(ui.ctx(), &view))
        {
            tab.sketch_offer(sessions, choice);
            *next_frame = true;
        }
        modify_layer
    }

    /// The banner over the canvas (section 4; DESIGN.md's 6c and 6d): a file changed on
    /// disk while edits are held, amber (gone, red), offering Reload (`rollback`, after which
    /// the session reloads it) or to keep the edits (a commit is then a conflict); or else,
    /// once the session has reloaded its file with nothing held, in the info tone, saying so until
    /// it's dismissed.
    fn disk_banner(&mut self, ui: &mut Ui, canvas: egui::Rect, next_frame: &mut bool) {
        let Some(tab) = self.active_place().and_then(|at| self.tabs.get_mut(at)) else {
            return;
        };
        if let DiskChoice::Offered(disk) = tab.disk_choice {
            // The newer news: the file changed again, with edits held now.
            tab.reloaded = None;
            let (tone, what, sub) = match disk {
                Disk::Gone => (
                    Tone::Error,
                    "is gone from disk",
                    &[(
                        "The part is still open here, with your edits: keep them, or reload, \
                         which drops them.",
                        Style::Plain,
                    )][..],
                ),
                _ => (
                    Tone::Warning,
                    "changed on disk",
                    &[
                        (
                            "Another program wrote the file: an agent through ",
                            Style::Plain,
                        ),
                        ("silico serve", Style::Mono),
                        (
                            ", git, or an editor. Your edits are safe here, and Save won't \
                             write over the change.",
                            Style::Plain,
                        ),
                    ][..],
                ),
            };
            let title = format!("{} {what} while you have unsaved edits.", tab.name());
            // Reload is off while the tab closes: its close drops the edits already. Show
            // changes goes first, as the prototype has it, for a file changed, not gone.
            let reload = ("Reload, discard my edits", !tab.closing());
            let keep = ("Keep my edits…", true);
            let changed = [("Show changes", tab.transaction().is_some()), reload, keep];
            let gone = [reload, keep];
            let buttons: &[(&str, bool)] = match disk {
                Disk::Gone => &gone,
                _ => &changed,
            };
            let clicked = banner::show(
                ui,
                canvas,
                &Banner {
                    tone,
                    title: &title,
                    sub,
                    list: None,
                    buttons,
                    tips: &[],
                    dismiss: false,
                },
            );
            let clicked = match clicked {
                banner::Clicked::Button(at) => buttons.get(at).map(|(words, _)| *words),
                banner::Clicked::None | banner::Clicked::Dismiss => None,
            };
            match clicked {
                Some("Show changes") => {
                    tab.show_changes(&self.sessions);
                    self.asking = Some(Asking::Changes(tab.id));
                    *next_frame = true;
                }
                Some("Reload, discard my edits") => {
                    tab.revert(&self.sessions, false);
                    *next_frame = true;
                }
                Some(_) => tab.disk_choice = DiskChoice::Kept,
                None => {}
            }
            return;
        }
        let Some(reloaded) = tab.reloaded.clone() else {
            return;
        };
        let title = format!(
            "Reloaded {}: another program changed it on disk",
            tab.name()
        );
        let sub = format!(
            "Revision {} → {}. You had no unsaved edits, so nothing of yours was lost. \
             Changed features are marked ",
            reloaded.from.number(),
            reloaded.to.number()
        );
        // What changed (`.diff`), as the reload's diff answered: nothing while it's asked;
        // its refusal, said; then the earlier reloads whose changes it replaced unlisted;
        // and Restore's refusal, if it was refused. A line each.
        let (rows, more): (&[crate::changes::Row], Option<&str>) = match &reloaded.changes {
            Changes::Asking => (&[], None),
            Changes::Listed(listed) => (&listed.rows, listed.more.as_deref()),
            Changes::Refused { said, .. } => (&[], Some(said.as_str())),
        };
        let unlisted = changes::unlisted(&reloaded.unlisted);
        let after: Vec<&str> = [more, unlisted.as_deref(), reloaded.refused.as_deref()]
            .into_iter()
            .flatten()
            .collect();
        let list = (!rows.is_empty() || !after.is_empty()).then_some(banner::List {
            rows,
            after: &after,
        });
        // Named by the revision it puts back (Fable's decision of 2026-11-04, section 2:
        // never "my version", which may be another program's earlier save). Off while a
        // dialog or a sketch is open, the tab closes, a Restore is under way, once it was
        // refused, or once the session is known not to hold that revision (said, as
        // Restore's read could only be refused).
        let restore = format!("Restore revision {}", reloaded.from.number());
        let gone = format!(
            "Silico no longer holds revision {}: the file changed again before what changed \
             was read, so it can't be put back",
            reloaded.from.number()
        );
        let on = !tab.editing()
            && !tab.closing()
            && !tab.restoring()
            && reloaded.refused.is_none()
            && reloaded.from_held;
        let clicked = banner::show(
            ui,
            canvas,
            &Banner {
                tone: Tone::Info,
                title: &title,
                sub: &[
                    (&sub, Style::Plain),
                    ("●", Style::Dot(theme::CHANGED_OUTSIDE)),
                    (" until you look at them.", Style::Plain),
                ],
                list,
                buttons: &[(&restore, on)],
                tips: &[(!reloaded.from_held).then_some(gone.as_str())],
                dismiss: true,
            },
        );
        match clicked {
            banner::Clicked::Dismiss => tab.reloaded = None,
            banner::Clicked::Button(_) => {
                tab.restore(&self.sessions, reloaded.from);
                *next_frame = true;
            }
            banner::Clicked::None => {}
        }
    }

    /// What the app is asking, as a modal (`modal`): a path, or whether to save.
    fn ask(&mut self, ui: &mut Ui, next_frame: &mut bool) {
        let Some(asking) = self.asking.clone() else {
            return;
        };
        // Enter and Esc are the dialog's own, as keys took them: its OK and its Cancel
        // (section 3).
        let key = self.modal_key.take();
        let (enter, escape) = (key == Some(Key::Enter), key == Some(Key::Escape));
        // OK's key cap, as the registry names it.
        let enter_cap = Command::Ok.keys_text(ui.ctx());
        let mut done = false;
        let mut browse = false;
        // Show changes' Save mine as…: a Save As of the edits held, once the modal has gone.
        let mut save_mine = None;
        // An untitled part's Save, asked by Close or Quit, through its Save panel once the
        // question has gone; and a close refused (a typed Save As cancelled that was to close).
        let mut save_panel = None;
        let mut refused = None;
        modal::show(ui.ctx(), egui::Id::new(ASKING), |ui| match asking {
            Asking::Open => {
                modal::head(ui, Some(Icon::Open), "Open document");
                let beside = self.browse_button();
                modal::body(ui, |ui| {
                    let label = modal::label(ui, "Path");
                    let edit = egui::TextEdit::singleline(&mut self.open_path);
                    let edit = theme::field(ui, edit, "open-path", FieldKind::Modify, false);
                    let (_, button) = modal::field(ui, edit, label.id, beside);
                    browse = button.is_some_and(browse::clicked);
                });
                let ([], [cancel, ok]) = modal::foot(
                    ui,
                    [],
                    [
                        Button::new("Cancel", Kind::Secondary),
                        Button::new("Open", Kind::Primary).cap(&enter_cap),
                    ],
                );
                // The path as typed; only an empty one (spaces aside) opens nothing.
                if (ok || enter) && !self.open_path.trim().is_empty() {
                    let path = std::mem::take(&mut self.open_path);
                    self.open(&path, false);
                    *next_frame = true;
                    done = true;
                }
                if cancel || escape {
                    done = true;
                }
            }
            Asking::SaveAs {
                session: id,
                then_close,
            } => {
                let name = self
                    .tabs
                    .iter()
                    .find(|tab| tab.id == id)
                    .map(|tab| tab.name().to_owned());
                // An untitled part's path must be a full one: it has no folder.
                let document = self
                    .tabs
                    .iter()
                    .find(|tab| tab.id == id)
                    .map(|tab| tab.path.clone());
                let typed = self.save_as_path.trim();
                let no_folder = !typed.is_empty()
                    && document.as_ref().is_some_and(|document| {
                        export::beside(document.as_deref(), &self.save_as_path).is_none()
                    });
                let title = format!("Save {} as", name.as_deref().unwrap_or("the document"));
                modal::head(ui, Some(Icon::Save), &title);
                let beside = self.browse_button();
                modal::body(ui, |ui| {
                    let label = modal::label(ui, "Path");
                    let edit = egui::TextEdit::singleline(&mut self.save_as_path);
                    let edit = theme::field(ui, edit, "save-as-path", FieldKind::Modify, false);
                    let (_, button) = modal::field(ui, edit, label.id, beside);
                    browse = button.is_some_and(browse::clicked);
                    if no_folder {
                        ui.add_space(theme::MODAL_LABEL_MARGIN_TOP);
                        modal::text(ui, export::NO_FOLDER, theme::ERROR_TEXT);
                    }
                });
                let ([], [cancel, save]) = modal::foot(
                    ui,
                    [],
                    [
                        Button::new("Cancel", Kind::Secondary),
                        Button::new("Save", Kind::Primary).cap(&enter_cap),
                    ],
                );
                if (save || enter) && !self.save_as_path.trim().is_empty() && !no_folder {
                    let typed = std::mem::take(&mut self.save_as_path);
                    if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id)
                        // A relative path is in the document's folder.
                        && let Some(path) = export::beside(tab.path.as_deref(), &typed)
                    {
                        // A document's name: `.silico` added if it hasn't it. A file there
                        // by that name is asked about.
                        let (path, _) = browse::document_path(path.to_string_lossy().into_owned());
                        tab.save_as(&self.sessions, path, false, then_close);
                    }
                    *next_frame = true;
                    done = true;
                }
                if cancel || escape {
                    done = true;
                    if then_close {
                        refused = Some(id);
                    }
                }
            }
            Asking::Reload(id) => {
                let sessions = &self.sessions;
                let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) else {
                    done = true;
                    return;
                };
                modal::head(
                    ui,
                    Some(Icon::Rebuild),
                    &format!("Reload {} from disk?", tab.name()),
                );
                // The edits' list, asked again until it can be: an edit's `begin` still out
                // when the question came, its transaction isn't there to list from yet.
                if tab.held_changes.is_none() {
                    tab.show_changes(sessions);
                }
                let held = tab.held_changes.as_ref();
                modal::body(ui, |ui| {
                    modal::text(
                        ui,
                        "It has unsaved edits. Reloading drops them:",
                        theme::MODAL_TEXT,
                    );
                    modal::label(ui, "Your unsaved edits");
                    held_list(ui, "mine", held.map(|held| &held.mine), mine_row);
                });
                // As the close question lays out its buttons: what drops the edits on the
                // left, Cancel on the right.
                let ([reload], [cancel]) =
                    modal::foot(
                        ui,
                        [Button::new("Reload, discard my edits", Kind::Danger)
                            .enabled(!tab.closing())],
                        [Button::new("Cancel", Kind::Secondary)],
                    );
                if reload {
                    tab.reload(sessions);
                    *next_frame = true;
                    done = true;
                }
                if cancel || escape {
                    done = true;
                }
            }
            Asking::Revert(id) => {
                let sessions = &self.sessions;
                // Gone by itself once nothing is left to revert ([`revertible`]): the
                // transaction ended meanwhile (a save queued before the question landed),
                // or the tab closes or has gone.
                let Some(tab) = self
                    .tabs
                    .iter_mut()
                    .find(|tab| tab.id == id)
                    .filter(|tab| revertible(tab))
                else {
                    done = true;
                    return;
                };
                modal::head(
                    ui,
                    Some(Icon::Warn),
                    &format!("Revert {} to saved?", tab.name()),
                );
                modal::body(ui, |ui| {
                    modal::text(ui, REVERT_DROPS, theme::MODAL_TEXT);
                });
                // As the close question lays out its buttons: what drops the edits on the
                // left, Cancel on the right. Enter is no one's, as in Close's and Reload's:
                // the search's Enter that asked never drops the edits too.
                let ([revert], [cancel]) = modal::foot(
                    ui,
                    [Button::new(REVERT_DISCARD, Kind::Danger)],
                    [Button::new("Cancel", Kind::Secondary)],
                );
                if revert {
                    tab.revert(sessions, false);
                    *next_frame = true;
                    done = true;
                }
                if cancel || escape {
                    done = true;
                }
            }
            Asking::Changes(id) => {
                let sessions = &self.sessions;
                let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) else {
                    done = true;
                    return;
                };
                modal::head(ui, Some(Icon::Rebuild), "What changed on disk");
                let held = tab.held_changes.as_ref();
                modal::body(ui, |ui| {
                    // The prototype's rows (`.prop`, unpadded), each list from its own diff.
                    modal::label(ui, "Their change (on disk)");
                    held_list(ui, "theirs", held.map(|held| &held.theirs), theirs_row);
                    modal::label(ui, "Your unsaved edits");
                    held_list(ui, "mine", held.map(|held| &held.mine), mine_row);
                    // `.hint-block`, in Silico's words: the prototype's names `silico
                    // textconv`, but these rows are the core's `diff`'s.
                    properties::hint_at(
                        ui,
                        &[(
                            "A feature-level summary of the two documents, as Silico's diff \
                             reads them.",
                            false,
                        )],
                        theme::MODAL_HINT_MARGIN,
                    );
                });
                let ([], [close, reload, save_as]) = modal::foot(
                    ui,
                    [],
                    [
                        Button::new("Close", Kind::Secondary),
                        Button::new("Reload theirs", Kind::Secondary).enabled(!tab.closing()),
                        Button::new("Save mine as…", Kind::Primary),
                    ],
                );
                if reload {
                    tab.revert(sessions, false);
                    *next_frame = true;
                    done = true;
                }
                if save_as {
                    save_mine = Some(id);
                    done = true;
                }
                if close || escape {
                    done = true;
                }
            }
            Asking::Export(id) => {
                let sessions = &self.sessions;
                let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) else {
                    done = true;
                    return;
                };
                let Some(form) = self.export.as_mut().filter(|form| form.session == id) else {
                    done = true;
                    return;
                };
                modal::head(ui, None, &format!("Export {}", tab.name()));
                let replacing = tab
                    .export_replacing
                    .as_ref()
                    .map(|asked| asked.path.clone());
                let said = tab.export_said.clone();
                let shown = Shown {
                    running: tab.exporting(),
                    replacing: replacing.as_deref(),
                    said: said.as_deref(),
                    browse: self.browser.as_ref().map(|_| self.browsing.is_none()),
                };
                let action = match form.ui(ui, tab.browser.bodies(), &shown) {
                    export::Action::None if escape => export::Action::Cancel,
                    export::Action::None if enter => form.enter(tab.browser.bodies(), &shown),
                    action => action,
                };
                match action {
                    export::Action::None => {}
                    export::Action::Browse => browse = true,
                    export::Action::Export(request) => {
                        tab.export(sessions, request);
                        *next_frame = true;
                    }
                    export::Action::Replace => {
                        tab.replace_export(sessions);
                        *next_frame = true;
                    }
                    export::Action::Cancel => {
                        tab.stop_export();
                        *next_frame = true;
                        done = true;
                    }
                }
            }
            Asking::Replace {
                session: id,
                path,
                then_close,
            } => {
                modal::head(ui, Some(Icon::Warn), "Replace the file?");
                modal::body(ui, |ui| {
                    modal::text(
                        ui,
                        &format!("{path} already exists. Replace it?"),
                        theme::MODAL_TEXT,
                    );
                });
                let ([], [cancel, replace]) = modal::foot(
                    ui,
                    [],
                    [
                        Button::new("Cancel", Kind::Secondary),
                        Button::new("Replace", Kind::Danger),
                    ],
                );
                if replace {
                    if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) {
                        tab.save_as(&self.sessions, path.clone(), true, then_close);
                    }
                    *next_frame = true;
                    done = true;
                }
                if cancel || escape {
                    done = true;
                    if then_close {
                        refused = Some(id);
                    }
                }
            }
            Asking::Close(id) => {
                let waits = self.close_waits_for(Held::Tab(id));
                let name = self
                    .tabs
                    .iter()
                    .find(|tab| tab.id == id)
                    .map(|tab| tab.name().to_owned());
                let title = format!(
                    "Save changes to {} before closing?",
                    name.as_deref().unwrap_or("the document")
                );
                modal::head(ui, Some(Icon::Save), &title);
                modal::body(ui, |ui| {
                    modal::text(
                        ui,
                        "It has unsaved edits. Closing without saving drops them.",
                        theme::MODAL_TEXT,
                    );
                    waits_line(ui, waits.as_deref(), &mut self.close_line);
                });
                let ([drop], [cancel, save]) = modal::foot(
                    ui,
                    [Button::new("Don't save", Kind::Danger)],
                    [
                        Button::new("Cancel", Kind::Secondary),
                        Button::new("Save", Kind::Primary).enabled(waits.is_none()),
                    ],
                );
                let sessions = &self.sessions;
                if save {
                    match self.tabs.iter_mut().find(|tab| tab.id == id) {
                        // An untitled part's asks where first.
                        Some(tab) if tab.is_untitled() => save_panel = Some(id),
                        Some(tab) => tab.save(sessions, true),
                        None => {}
                    }
                    *next_frame = true;
                    done = true;
                }
                if drop {
                    if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) {
                        tab.revert(sessions, true);
                    }
                    *next_frame = true;
                    done = true;
                }
                if cancel || escape {
                    done = true;
                }
            }
            Asking::Quit => {
                let waits = self.close_waits_for(Held::Window);
                let names: Vec<&str> = self
                    .tabs
                    .iter()
                    .filter(|tab| tab.unsaved() || tab.holds_close())
                    .map(Tab::name)
                    .collect();
                modal::head(ui, Some(Icon::Save), "Save changes before quitting?");
                modal::body(ui, |ui| {
                    modal::text(
                        ui,
                        &format!(
                            "Unsaved: {}. Quitting without saving drops their edits.",
                            names.join(", ")
                        ),
                        theme::MODAL_TEXT,
                    );
                    waits_line(ui, waits.as_deref(), &mut self.close_line);
                });
                let ([drop], [cancel, save]) = modal::foot(
                    ui,
                    [Button::new("Don't save", Kind::Danger)],
                    [
                        Button::new("Cancel", Kind::Secondary),
                        Button::new("Save all", Kind::Primary).enabled(waits.is_none()),
                    ],
                );
                let sessions = &self.sessions;
                if save || drop {
                    self.quit_saves.clear();
                    for tab in &mut self.tabs {
                        match (tab.unsaved(), save) {
                            // Its own Save panel open already (Command+S, the portal's
                            // leaving the window usable): that panel closes it, as Close's
                            // Save would have it.
                            (true, true)
                                if tab.is_untitled()
                                    && matches!(
                                        &self.browsing,
                                        Some(Browsing {
                                            what: Browsed::SaveAs { session, .. },
                                            ..
                                        }) if *session == tab.id
                                    ) =>
                            {
                                if let Some(Browsing {
                                    what: Browsed::SaveAs { then_close, .. },
                                    ..
                                }) = &mut self.browsing
                                {
                                    *then_close = true;
                                }
                            }
                            // An untitled part's Save panel, each in turn, after this
                            // question has gone ([`next_quit_save`]); one whose Save As
                            // runs waits for it.
                            (true, true) if tab.is_untitled() => {
                                self.quit_saves.push_back(tab.id);
                            }
                            (true, true) => tab.save(sessions, true),
                            (true, false) => tab.revert(sessions, true),
                            (false, _) => tab.close(sessions),
                        }
                    }
                    self.quitting = true;
                    *next_frame = true;
                    done = true;
                }
                if cancel || escape {
                    done = true;
                }
            }
        });
        if browse
            && !done
            && let Some(asking) = self.asking.clone()
        {
            self.browse(asking, ui.ctx());
        }
        if done {
            match self.asking {
                Some(Asking::Export(_)) => self.export = None,
                // Answered, or called off: it waits no more.
                Some(Asking::Close(_) | Asking::Quit) => self.held_close = None,
                Some(Asking::Changes(id) | Asking::Reload(id)) => {
                    if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == id) {
                        tab.hide_changes();
                    }
                }
                _ => {}
            }
            self.asking = None;
        }
        if let Some(id) = save_mine {
            self.ask_save_as(id, false, ui.ctx());
        }
        if let Some(id) = refused {
            self.save_panel_refused(id);
        }
        if let Some(id) = save_panel {
            self.ask_save_as(id, true, ui.ctx());
        }
    }
}

/// A close's question's line of what it waits for, `waits`, if anything: once that's
/// answered, the room it was drawn in, `height`, kept.
fn waits_line(ui: &mut Ui, waits: Option<&str>, height: &mut f32) {
    match waits {
        Some(waits) => *height = modal::text(ui, waits, theme::MODAL_TEXT).rect.height(),
        None => ui.add_space(*height),
    }
}

impl<P: Clients + 'static> eframe::App for App<P> {
    /// Before each frame, and alone, with no frame drawn, while the window is minimized or
    /// covered whole, where the platform says so (Wayland doesn't, and calls neither): then at
    /// each wake of the core's or a file dialog's. What has been answered is taken here, so a
    /// save asked before the window was hidden is sent once the edits before it are in, and a
    /// quit goes on to its end. The window is brought back once a quit stops or comes to need
    /// an answer, and when it's told to close (by a taskbar's Close, say) with edits unsaved,
    /// text typed and not sent, or a change still to answer, which eframe would do with
    /// nothing asked: refused here, for a frame drawn to ask, unless a quit is closing the tabs
    /// already. A window that's seen has its close judged at its frame's end (`after_drawing`),
    /// after the edits made in that frame.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|input| input.viewport().visible()) != Some(false) {
            return;
        }
        let quitting = self.quitting;
        // What's said now is shown from the next frame drawn (`Toasts::show`).
        self.frame_time = f64::INFINITY;
        self.take_browsed();
        let (asking, browsing) = (self.asking.is_some(), self.browsing.is_some());
        self.poll(self.frame_time);
        self.resume_close(ctx);
        self.next_quit_save(ctx);
        self.end_quit(ctx);
        let asks = !asking && self.asking.is_some() || !browsing && self.browsing.is_some();
        let held_up = quitting && (!self.quitting || asks);
        if self.refuse_close(ctx) || held_up {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.frame(ui);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use silico_core::cache::Cache;
    use silico_core::command::{SessionId, Sessions};
    use silico_core::fake::{FakeKernel, FakeSketches};
    use silico_core::sketch::SketchSolver;
    use tempfile::TempDir;

    use super::{
        Answered, App, Opening, Part, held_list, mine_row, sketch_bar_left, sketch_bar_place,
        sketch_bar_room, sketch_inset, split_answered, theirs_row,
    };
    use crate::changes::{Changes, Listed, Row};
    use crate::tab::said;
    use crate::theme;

    #[test]
    fn the_system_time_is_the_clock_std_reads() {
        // std's clock read on either side of it: the time it gives lies between them.
        let seconds = || {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs()
        };
        let before = i64::try_from(seconds()).unwrap();
        let given = super::system_time().unwrap().as_second();
        let after = i64::try_from(seconds()).unwrap();
        assert!(
            before <= given && given <= after,
            "{before} <= {given} <= {after}"
        );
        assert!(before > 1_700_000_000, "{before}");
    }

    #[test]
    fn a_stop_says_how_far_it_got_as_status_counted_it_or_only_that_it_stopped() {
        use crate::tab::StoppedAt;
        // The prototype's `stopRebuild` words, with the app's key.
        assert_eq!(
            super::stopped_words(StoppedAt::Step { done: 3, steps: 4 }, "Ctrl+B"),
            "Rebuild stopped at step 3 of 4. Rebuild (Ctrl+B) resumes it."
        );
        assert_eq!(
            super::stopped_words(StoppedAt::Uncounted, "⌘B"),
            "Rebuild stopped. Rebuild (⌘B) resumes it."
        );
    }

    #[test]
    fn the_sketch_bars_room_is_clear_of_the_viewcube_unless_that_leaves_a_name_too_little() {
        // All of the bar but its name 400 wide: the room between 10 from the canvas's left
        // and 148 from its right (its width less 158), but never less than the rest and the
        // name's 96, 496: the two meet at a canvas 400 + 96 + 158 = 654 wide.
        for (canvas, most) in [
            (340.0, 496.0),
            (456.0, 496.0),
            (653.0, 496.0),
            (654.0, 496.0),
            (655.0, 497.0),
            (736.0, 578.0),
        ] {
            assert_eq!(sketch_bar_room(canvas, 400.0), most, "{canvas}");
        }
    }

    #[test]
    fn the_sketch_bar_is_centred_moved_left_of_the_viewcube_and_kept_off_the_canvass_left() {
        use eframe::egui::{Rect, pos2};
        // A canvas from x = 200, `width` wide; the bar `bar` wide; its left and right, by
        // hand. Centred is the canvas's middle less half the bar; clear of the ViewCube, the
        // canvas's right less 148 less the bar; never left of the canvas's left and 10.
        let canvas =
            |width: f32| Rect::from_min_max(pos2(200.0, 100.0), pos2(200.0 + width, 700.0));
        for (width, bar, left) in [
            // A long name in the room the canvas gives it (`sketch_bar_room`, the rest 400):
            // at 655 and 654 its right at the 148 (855 − 148 = 707, 854 − 148 = 706) and its
            // left at the 10 (210); at 653, 456, and 340 the rest and 96, 496, from the 10,
            // its right 706 past the 148 (705, 508, 392) as far as it must be.
            (655.0, 497.0, 210.0),
            (654.0, 496.0, 210.0),
            (653.0, 496.0, 210.0),
            (456.0, 496.0, 210.0),
            (340.0, 496.0, 210.0),
            // At 736 (1280's), centred until it would reach the 148, at a bar 736 − 296 =
            // 440 wide: 439 centred, 568 − 219.5 = 348.5; 440 both, 348; 441 at the 148,
            // 936 − 148 − 441 = 347.
            (736.0, 300.0, 418.0),
            (736.0, 439.0, 348.5),
            (736.0, 440.0, 348.0),
            (736.0, 441.0, 347.0),
            // Then at the 148 until it meets the 10, at 736 − 158 = 578 wide: 577 from 211;
            // 578 from 210; 579 from 210 too, its right 789 one past the 148's 788.
            (736.0, 577.0, 211.0),
            (736.0, 578.0, 210.0),
            (736.0, 579.0, 210.0),
        ] {
            let got = sketch_bar_left(canvas(width), bar);
            assert_eq!(got, left, "{width}, {bar}");
            let right = got + bar;
            let limit = 200.0 + width - 148.0;
            assert_eq!(
                right <= limit,
                bar <= width - 158.0,
                "{width}, {bar}: {right}"
            );
        }
    }

    #[test]
    fn the_sketch_bars_left_is_rounded_down_to_a_whole_pixel() {
        use crate::sketch::bar::{BarView, StateShown};
        use eframe::egui::{Rect, pos2};
        use std::sync::Mutex;
        // A canvas from x = 200.8, 340 wide, and a sketch named 400 W's: too long for the
        // room clear of the ViewCube, so the bar stands 10 from the canvas's left, 210.8.
        // Rounded down to a whole pixel: at 1 pixel a point, 210; at 1.5, pixel 316.2 down to
        // 316, 316 / 1.5; at 2, pixel 421.6 down to 421, 210.5. Its top 10 below the canvas's.
        for (ppp, left) in [(1.0, 210.0), (1.5, 316.0 / 1.5), (2.0, 210.5)] {
            let placed = Arc::new(Mutex::new(None));
            let into = Arc::clone(&placed);
            let mut h = egui_kittest::Harness::builder()
                .with_size(eframe::egui::vec2(1000.0, 400.0))
                .with_pixels_per_point(ppp)
                .build_ui(move |ui| {
                    let canvas = Rect::from_min_max(pos2(200.8, 100.0), pos2(540.8, 380.0));
                    let bar = BarView {
                        name: "W".repeat(400),
                        plane: "XY".to_owned(),
                        state: Some(StateShown {
                            words: "Fully defined".to_owned(),
                            colour: theme::TEXT_DEFAULT,
                        }),
                        enabled: true,
                    };
                    *into.lock().unwrap() = Some(sketch_bar_place(ui.ctx(), canvas, &bar).0);
                });
            theme::apply(&h.ctx);
            h.run_steps(2);
            let at = placed.lock().unwrap().unwrap();
            assert_eq!(at, pos2(left, 110.0), "{ppp}");
            assert_eq!((at.x * ppp).fract(), 0.0, "{ppp}: {at:?}");
        }
    }

    #[test]
    fn sketch_modes_bands_are_the_drawn_panels_and_as_far_again_in_pixels_rounded_up() {
        use crate::navigate::Inset;
        use crate::sketch::Panels;
        use eframe::egui::{Rect, pos2};
        // A canvas from (200, 100) to (1000, 700) points; the bar 10 below its top and 32
        // tall, the palette 12 in from its right and 212 wide.
        let canvas = Rect::from_min_max(pos2(200.0, 100.0), pos2(1000.0, 700.0));
        let panels = Panels {
            bar: Rect::from_min_max(pos2(400.0, 110.0), pos2(800.0, 142.0)),
            palette: Rect::from_min_max(pos2(776.0, 218.0), pos2(988.0, 600.0)),
        };
        // Top: 42 to the bar's bottom and 10 more, 52; right: 224 to the palette's left and
        // 12 more, 236. At two pixels a point, 104 and 472.
        let both = |top, right| Inset {
            top,
            right,
            bottom: 0,
            left: 0,
        };
        assert_eq!(
            sketch_inset(2.0, Some(canvas), Some(panels)),
            both(104, 472)
        );
        // A bar drawn 40 tall, not the 32 its constant says: the band follows what's drawn,
        // 50 + 10 = 60, so 120.
        let taller = Panels {
            bar: Rect::from_min_max(pos2(400.0, 110.0), pos2(800.0, 150.0)),
            ..panels
        };
        assert_eq!(
            sketch_inset(2.0, Some(canvas), Some(taller)),
            both(120, 472)
        );
        // Before they're drawn, where they're placed and their sizes: the same 52 and 236.
        assert_eq!(sketch_inset(2.0, Some(canvas), None), both(104, 472));
        assert_eq!(sketch_inset(2.0, None, Some(panels)), both(104, 472));
        // At one and a half, 78 and 354; a bar half a point lower, 52.5 × 1.5 = 78.75, up
        // to 79, so the band covers it.
        assert_eq!(sketch_inset(1.5, Some(canvas), Some(panels)), both(78, 354));
        let lower = Panels {
            bar: Rect::from_min_max(pos2(400.0, 110.0), pos2(800.0, 142.5)),
            ..panels
        };
        assert_eq!(sketch_inset(1.5, Some(canvas), Some(lower)), both(79, 354));
    }

    /// A block: any document the gate takes.
    const BLOCK: &str = r#"{
  "silico": 1,
  "units": {"length": "mm", "resolution": "1nm"},
  "naming": 11,
  "features": [
    {"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": 40, "width": 20, "height": 10}
  ]
}
"#;

    type Fake = Arc<FakeKernel>;

    /// The app on sessions of the fake kernel, as the app's tests have them, with nothing
    /// open; and the directory its files are made in.
    fn app() -> (App<Fake>, TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let secret = dir.path().join("secret");
        let sketches = FakeSketches::new();
        let sessions = Sessions::with_stand_ins(
            Arc::new(FakeKernel::new(2).unwrap()),
            move |cache| Cache::with_secret(cache, &secret),
            move || Ok(Box::new(sketches.clone()) as Box<dyn SketchSolver>),
        );
        (App::new(Arc::new(sessions)), dir)
    }

    /// The open of `name` in `dir`, asked as the app's `number`th and waited for: a block
    /// written there first if `write`, or no file at all, which `open` refuses.
    fn answered(app: &App<Fake>, dir: &TempDir, number: u64, name: &str, write: bool) -> Answered {
        let path = dir.path().join(name);
        if write {
            std::fs::write(&path, BLOCK).unwrap();
        }
        let answer = asked(app, number, &path);
        assert_eq!(answer.2.result.is_ok(), write, "{name}'s open");
        answer
    }

    /// The open of `path`, asked as the app's `number`th and waited for.
    fn asked(app: &App<Fake>, number: u64, path: &std::path::Path) -> Answered {
        let path = path.to_str().unwrap().to_owned();
        let response = app.sessions().open(&path, false).wait();
        (number, Part::File(path), response)
    }

    /// What the app says once a refusal and an open, asked as its `refused`th and `opened`th,
    /// are taken, in one poll (in the order asked) or in two (the refusal's first); and what
    /// the refusal said.
    fn said_after(refused: u64, opened: u64, one_poll: bool) -> (Option<String>, String) {
        let (mut app, dir) = app();
        let refusal = answered(&app, &dir, refused, "missing.silico", false);
        let open = answered(&app, &dir, opened, "one.silico", true);
        let said_of_it = said(refusal.2.result.as_ref().unwrap_err());
        if one_poll {
            let mut poll = vec![refusal, open];
            poll.sort_by_key(|(number, ..)| *number);
            app.take_opens(poll);
        } else {
            app.take_opens(vec![refusal]);
            app.take_opens(vec![open]);
        }
        assert_eq!(names(&app), ["one.silico"]);
        (app.message().map(str::to_owned), said_of_it)
    }

    fn session(answered: &Answered) -> SessionId {
        answered.2.result.as_ref().unwrap().session
    }

    fn names(app: &App<Fake>) -> Vec<&str> {
        app.tabs().iter().map(|tab| tab.name()).collect()
    }

    #[test]
    fn tabs_stand_in_the_order_their_opens_were_asked_whatever_order_they_answer_in() {
        let (mut app, dir) = app();
        let one = answered(&app, &dir, 1, "one.silico", true);
        let two = answered(&app, &dir, 2, "two.silico", true);
        let three = answered(&app, &dir, 3, "three.silico", true);
        let shown = session(&three);
        // Three answers first, then one, then two, each in a poll of its own.
        app.take_opens(vec![three]);
        assert_eq!(names(&app), ["three.silico"]);
        app.take_opens(vec![one]);
        assert_eq!(names(&app), ["one.silico", "three.silico"]);
        app.take_opens(vec![two]);
        assert_eq!(names(&app), ["one.silico", "two.silico", "three.silico"]);
        // The last asked is shown, though it answered first.
        assert_eq!(app.active, Some(shown));
        assert_eq!(app.message(), None);
    }

    #[test]
    fn opens_answering_together_out_of_order_stand_in_the_order_asked() {
        let (mut app, dir) = app();
        let one = answered(&app, &dir, 1, "one.silico", true);
        let two = answered(&app, &dir, 2, "two.silico", true);
        let three = answered(&app, &dir, 3, "three.silico", true);
        let shown = session(&three);
        app.take_opens(vec![three, one, two]);
        assert_eq!(names(&app), ["one.silico", "two.silico", "three.silico"]);
        assert_eq!(app.active, Some(shown));
    }

    #[test]
    fn an_open_asked_after_a_refusal_clears_it_in_the_same_poll_or_a_later_one() {
        for one_poll in [true, false] {
            let (message, _) = said_after(1, 2, one_poll);
            assert_eq!(message, None, "in one poll: {one_poll}");
        }
    }

    #[test]
    fn an_open_asked_before_a_refusal_never_clears_it_in_the_same_poll_or_a_later_one() {
        for one_poll in [true, false] {
            let (message, said_of_it) = said_after(2, 1, one_poll);
            assert_eq!(message, Some(said_of_it), "in one poll: {one_poll}");
        }
    }

    #[test]
    fn of_two_refusals_in_one_poll_the_one_asked_last_is_said() {
        let (mut app, dir) = app();
        let first = answered(&app, &dir, 1, "missing.silico", false);
        // A directory: refused for what it is, not for being missing, so said otherwise.
        let folder = dir.path().join("folder.silico");
        std::fs::create_dir(&folder).unwrap();
        let third = asked(&app, 3, &folder);
        let said_of_first = said(first.2.result.as_ref().unwrap_err());
        let said_of_third = said(third.2.result.as_ref().unwrap_err());
        assert_ne!(said_of_first, said_of_third);
        app.take_opens(vec![first, third]);
        assert_eq!(app.message(), Some(said_of_third.as_str()));
        assert!(app.tabs().is_empty());
        // A poll in which nothing answers leaves it as it is.
        app.take_opens(Vec::new());
        assert_eq!(app.message(), Some(said_of_third.as_str()));
    }

    #[test]
    fn an_open_answering_after_one_asked_later_never_takes_the_tab_shown() {
        let (mut app, dir) = app();
        let one = answered(&app, &dir, 1, "one.silico", true);
        let two = answered(&app, &dir, 2, "two.silico", true);
        let shown = session(&two);
        app.take_opens(vec![two]);
        assert_eq!(app.active, Some(shown));
        app.take_opens(vec![one]);
        assert_eq!(app.active, Some(shown));
        assert_eq!(names(&app), ["one.silico", "two.silico"]);
    }

    #[test]
    fn a_refusal_stays_said_when_an_open_asked_before_it_answers_in_a_later_poll() {
        let (mut app, dir) = app();
        let one = answered(&app, &dir, 1, "one.silico", true);
        let refused = answered(&app, &dir, 2, "missing.silico", false);
        let said_of_it = said(refused.2.result.as_ref().unwrap_err());
        app.take_opens(vec![refused]);
        assert_eq!(app.message(), Some(said_of_it.as_str()));
        app.take_opens(vec![one]);
        assert_eq!(app.message(), Some(said_of_it.as_str()));
        assert_eq!(names(&app), ["one.silico"]);
        // One asked after it, opening, clears it.
        let two = answered(&app, &dir, 3, "two.silico", true);
        app.take_opens(vec![two]);
        assert_eq!(app.message(), None);
    }

    #[test]
    fn an_open_answering_after_a_later_one_whose_tab_has_closed_is_shown() {
        let (mut app, dir) = app();
        let one = answered(&app, &dir, 1, "one.silico", true);
        let two = answered(&app, &dir, 2, "two.silico", true);
        let three = answered(&app, &dir, 3, "three.silico", true);
        let (first, second, third) = (session(&one), session(&two), session(&three));
        app.take_opens(vec![one, three]);
        assert_eq!(app.active, Some(third));
        // The third's tab closed: the first is shown in its place.
        assert!(app.sessions().close(&third).wait().result.is_ok());
        app.poll(0.0);
        assert_eq!(app.active, Some(first));
        // The second, answering now, was asked after every open still open: it's shown.
        app.take_opens(vec![two]);
        assert_eq!(app.active, Some(second));
        assert_eq!(names(&app), ["one.silico", "two.silico"]);
    }

    #[test]
    fn answered_opens_are_taken_in_the_order_asked_around_one_still_pending() {
        // Each stub open answers `Some` at once, or `None`, pending (stuck reading its file).
        let opening: Vec<Opening<Option<u32>>> = [(1, Some(10)), (2, None), (3, Some(30))]
            .into_iter()
            .map(|(number, running)| Opening {
                number,
                part: Part::File(format!("{number}.silico")),
                running,
            })
            .collect();
        let (answered, pending) = split_answered(opening, |running| running.ok_or(None));
        assert_eq!(
            answered,
            [
                (1, Part::File("1.silico".to_owned()), 10),
                (3, Part::File("3.silico".to_owned()), 30)
            ]
        );
        let pending: Vec<(u64, Option<&str>)> = pending
            .iter()
            .map(|opening| (opening.number, opening.part.path()))
            .collect();
        assert_eq!(pending, [(2, Some("2.silico"))]);
    }

    #[test]
    fn an_open_answering_after_a_later_one_was_refused_is_shown() {
        // The later open made no tab, so the earlier one, answering after it, takes none
        // from it.
        let (mut app, dir) = app();
        let one = answered(&app, &dir, 1, "one.silico", true);
        let refused = answered(&app, &dir, 2, "missing.silico", false);
        let shown = session(&one);
        app.take_opens(vec![refused]);
        app.take_opens(vec![one]);
        assert_eq!(app.active, Some(shown));
        assert_eq!(names(&app), ["one.silico"]);
    }

    #[test]
    fn a_closed_tabs_open_number_goes_with_it() {
        let (mut app, dir) = app();
        let one = answered(&app, &dir, 1, "one.silico", true);
        let two = answered(&app, &dir, 2, "two.silico", true);
        let (first, second) = (session(&one), session(&two));
        app.take_opens(vec![one, two]);
        assert!(app.sessions().close(&first).wait().result.is_ok());
        app.poll(0.0);
        assert_eq!(names(&app), ["two.silico"]);
        assert_eq!(app.open_numbers.keys().collect::<Vec<_>>(), [&second]);
    }

    #[test]
    fn a_recent_document_clicked_again_before_its_open_answers_opens_once() {
        let (mut app, dir) = app();
        let path = dir.path().join("one.silico");
        std::fs::write(&path, BLOCK).unwrap();
        let path = path.to_str().unwrap();
        assert!(app.open_recent(path));
        // A double-click's second click, or another before the open answers: nothing more.
        assert!(!app.open_recent(path));
        assert_eq!(app.opening.len(), 1);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while app.tabs().is_empty() {
            assert!(std::time::Instant::now() < deadline, "never opened");
            app.poll(0.0);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        // Opened: a click shows its tab, from Home, and opens nothing.
        app.home = true;
        assert!(!app.open_recent(path));
        assert!(app.opening.is_empty());
        assert_eq!(names(&app), ["one.silico"]);
        assert!(!app.home);
        assert_eq!(app.message(), None);
    }

    #[test]
    fn opens_are_numbered_in_the_order_asked() {
        let (mut app, dir) = app();
        for name in ["one.silico", "two.silico"] {
            let path = dir.path().join(name);
            std::fs::write(&path, BLOCK).unwrap();
            app.open(path.to_str().unwrap(), false);
        }
        let numbers: Vec<u64> = app.opening.iter().map(|opening| opening.number).collect();
        assert_eq!(numbers, [0, 1]);
    }

    #[test]
    fn a_commands_shortcut_before_the_rename_field_has_had_the_focus_leaves_the_field_open() {
        use eframe::egui::{Context, Event, Key, Modifiers, RawInput};
        use silico_core::command::{Revision, TimelineAnswer};
        use silico_core::document::FeatureId;
        use silico_core::timeline::{Entry, Health};

        use crate::feature_menu::Place;

        let (mut app, dir) = app();
        let one = answered(&app, &dir, 1, "one.silico", true);
        app.take_opens(vec![one]);
        let block = FeatureId::new("k7f2qx3m").unwrap();
        let tab = &mut app.tabs[0];
        tab.timeline = Some(TimelineAnswer {
            revision: Revision::OPENED,
            model: Some(Revision::OPENED),
            problems: 0,
            features: Some(vec![Entry {
                id: block.clone(),
                kind: "box",
                name: "Block".to_owned(),
                suppressed: false,
                inputs: Vec::new(),
                health: Health::Healthy,
                problems: 0,
                warnings: 0,
            }]),
            bodies: Vec::new(),
        });
        // F2 on the block: its field asked for, not yet drawn, so it hasn't had the focus and
        // nothing can have been typed in it.
        tab.start_rename(block.clone(), Place::Timeline);
        assert!(!tab.renaming.as_ref().unwrap().focused());
        // Ctrl+S in the next frame, before the field is drawn: nothing typed to send, so the
        // field stays open for the name F2 asked for, and the save goes on.
        let ctrl_s = Event::Key {
            key: Key::S,
            physical_key: Some(Key::S),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::CTRL | Modifiers::COMMAND,
        };
        let ctx = Context::default();
        let mut sent = None;
        ctx.run_ui(
            RawInput {
                events: vec![ctrl_s],
                ..Default::default()
            },
            |ui| sent = Some(app.rename_before_command(ui.ctx())),
        )
        .textures_delta
        .clear();
        assert_eq!(sent, Some(false));
        let renaming = app.tabs[0].renaming.as_ref();
        assert_eq!(
            renaming.map(|renaming| (&renaming.feature, renaming.text.as_str())),
            Some((&block, "Block")),
            "the field closed"
        );
    }

    #[test]
    fn a_command_the_search_ran_runs_once_its_keys_pressed_in_the_same_pass_too() {
        use eframe::egui::{Context, Event, Key, Modifiers, RawInput};

        // The search's command (`queued`) counts as its keys pressed; pressed as well in
        // the pass it's done in, it's the same press, so it's done (the sheet opens).
        let (mut app, _dir) = app();
        let question = Event::Key {
            key: Key::Questionmark,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let ctx = Context::default();
        ctx.run_ui(
            RawInput {
                events: vec![question],
                ..Default::default()
            },
            |ui| {
                app.command_keys(ui, Some(crate::shortcuts::Command::Shortcuts));
            },
        )
        .textures_delta
        .clear();
        assert!(app.sheet.is_some());
    }

    #[test]
    fn a_filter_the_search_ran_is_toggled_once_its_key_pressed_with_it_or_not() {
        use eframe::egui::{Event, Key, Modifiers};
        use egui_kittest::Harness;

        use crate::toolbar::FilterKind;

        // The search's queued filter counts as its key pressed: alone, once; with its key
        // pressed in the same frame too, still once (either is the press).
        struct Seen {
            queued: Option<crate::shortcuts::Command>,
            taken: Vec<FilterKind>,
        }
        let mut h = Harness::builder().build_ui_state(
            |ui, seen: &mut Seen| {
                let taken = super::filter_keys(ui, false, seen.queued);
                seen.taken.extend(taken);
            },
            Seen {
                queued: None,
                taken: Vec::new(),
            },
        );
        h.run();
        for pressed in [false, true] {
            h.state_mut().taken.clear();
            h.state_mut().queued = Some(crate::shortcuts::Command::FilterEdge);
            if pressed {
                h.event(Event::Key {
                    key: Key::E,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                });
            }
            h.step();
            h.state_mut().queued = None;
            assert_eq!(h.state().taken, [FilterKind::Edges], "pressed: {pressed}");
        }
    }

    #[test]
    fn x_e_and_v_are_the_filters_outside_a_sketch_and_left_for_it_inside_one() {
        use eframe::egui::{Event, Key, Modifiers};
        use egui_kittest::Harness;

        use crate::toolbar::FilterKind;

        /// The filters taken in a step's passes, and whether X was left in one for what
        /// comes after (sketch mode's Construction).
        #[derive(Default)]
        struct Seen {
            in_sketch: bool,
            taken: Vec<FilterKind>,
            x_left: bool,
        }
        let mut h = Harness::builder().build_ui_state(
            |ui, seen: &mut Seen| {
                let taken = super::filter_keys(ui, seen.in_sketch, None);
                let x = ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::X));
                seen.taken.extend(taken);
                seen.x_left |= x;
            },
            Seen::default(),
        );
        h.run();
        let press = |h: &mut Harness<'_, Seen>, key: Key, modifiers: Modifiers| {
            h.state_mut().taken.clear();
            h.state_mut().x_left = false;
            // Pressed and let go, so the next press isn't egui's repeat of a key held down.
            for pressed in [true, false] {
                h.event(Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers,
                });
            }
            h.run();
            (h.state().taken.clone(), h.state().x_left)
        };
        // Outside a sketch: X faces, E edges, V vertices, each taken, so X is no one else's.
        assert_eq!(
            press(&mut h, Key::X, Modifiers::NONE),
            (vec![FilterKind::Faces], false)
        );
        assert_eq!(
            press(&mut h, Key::E, Modifiers::NONE).0,
            [FilterKind::Edges]
        );
        assert_eq!(
            press(&mut h, Key::V, Modifiers::NONE).0,
            [FilterKind::Vertices]
        );
        // Exactly the key: Shift+X or Ctrl+E is no filter's.
        assert!(press(&mut h, Key::X, Modifiers::SHIFT).0.is_empty());
        assert!(press(&mut h, Key::E, Modifiers::COMMAND).0.is_empty());
        // In a sketch: none of them, and X left for sketch mode.
        h.state_mut().in_sketch = true;
        for key in [Key::E, Key::V] {
            assert!(press(&mut h, key, Modifiers::NONE).0.is_empty(), "{key:?}");
        }
        assert_eq!(press(&mut h, Key::X, Modifiers::NONE), (Vec::new(), true));
    }

    /// What [`held_list`] paints for `changes`, as Show changes draws its list `list` with
    /// `row`: each text, and its colour.
    fn held_list_painted(
        list: &'static str,
        changes: Option<Changes>,
        row: fn(&Row) -> (String, eframe::egui::Color32, String),
    ) -> Vec<(String, eframe::egui::Color32)> {
        use eframe::egui::Shape;
        fn flatten(shape: &Shape, out: &mut Vec<(String, eframe::egui::Color32)>) {
            match shape {
                Shape::Vec(shapes) => shapes.iter().for_each(|shape| flatten(shape, out)),
                Shape::Text(shown) => {
                    let colour = shown
                        .override_text_color
                        .unwrap_or(shown.galley.job.sections[0].format.color);
                    out.push((shown.galley.text().to_owned(), colour));
                }
                _ => {}
            }
        }
        let mut h = egui_kittest::Harness::builder()
            .with_size(eframe::egui::Vec2::new(520.0, 300.0))
            .build_ui(move |ui| held_list(ui, list, changes.as_ref(), row));
        h.run_steps(2);
        let mut out = Vec::new();
        for clipped in &h.output().shapes {
            flatten(&clipped.shape, &mut out);
        }
        out
    }

    /// The colour `text` was painted in, painted once.
    #[track_caller]
    fn painted_in(
        painted: &[(String, eframe::egui::Color32)],
        text: &str,
    ) -> eframe::egui::Color32 {
        let found: Vec<_> = painted.iter().filter(|(shown, _)| shown == text).collect();
        assert_eq!(
            found.len(),
            1,
            "{text:?} painted {} times: {painted:?}",
            found.len()
        );
        found[0].1
    }

    fn one_row(feature: &str, field: &str, text: &str) -> Option<Changes> {
        Some(Changes::Listed(Listed {
            rows: vec![Row {
                feature: feature.to_owned(),
                field: field.to_owned(),
                text: text.to_owned(),
            }],
            more: None,
            changes: 1,
            features: 1,
        }))
    }

    #[test]
    fn show_changes_lists_their_features_in_the_info_tone_and_your_edits_as_edits() {
        // The prototype's 6d rows: under "Their change (on disk)", the feature's name in
        // the key column in the info tone (`.k`, `var(--outside)`, `--info` #adbbff; Trevin's
        // change of 2026-11-09, from purple), the field and its
        // values beside it; under "Your unsaved edits", "Edit" in the key's grey.
        let theirs = held_list_painted("theirs", one_row("Pin", "radius", "5 → 3"), theirs_row);
        assert_eq!(
            painted_in(&theirs, "Pin"),
            eframe::egui::Color32::from_rgb(0xad, 0xbb, 0xff)
        );
        assert_eq!(painted_in(&theirs, "radius · 5 → 3"), theme::PROPERTY_VALUE);
        let mine = held_list_painted("mine", one_row("Block", "height", "10 → 12"), mine_row);
        assert_eq!(painted_in(&mine, "Edit"), theme::PROPERTY_KEY);
        assert_eq!(
            painted_in(&mine, "Block · height · 10 → 12"),
            theme::PROPERTY_VALUE
        );
        assert_ne!(theme::PROPERTY_KEY, theme::CHANGED_OUTSIDE);
    }

    #[test]
    fn a_list_says_it_is_reading_has_nothing_or_was_refused_with_its_cause() {
        for asking in [None, Some(Changes::Asking)] {
            let painted = held_list_painted("theirs", asking, theirs_row);
            painted_in(&painted, "Reading what changed…");
        }
        let empty = Some(Changes::Listed(Listed {
            rows: Vec::new(),
            more: None,
            changes: 0,
            features: 0,
        }));
        painted_in(
            &held_list_painted("mine", empty, mine_row),
            "No feature changed.",
        );
        // A refusal, red: what the core said, and under it its cause, the reader's message.
        let refused = Some(Changes::Refused {
            said: "to, the file on disk, doesn't read as a document".to_owned(),
            cause: Some("expected a key".to_owned()),
        });
        let painted = held_list_painted("theirs", refused, theirs_row);
        assert_eq!(
            painted_in(&painted, "to, the file on disk, doesn't read as a document"),
            theme::ERROR_TEXT
        );
        assert_eq!(painted_in(&painted, "expected a key"), theme::ERROR_TEXT);
        assert!(
            !painted
                .iter()
                .any(|(text, _)| text == "Reading what changed…")
        );
    }

    // ---- #351's mutants: what sketch mode's panels say of the frame ----

    #[test]
    fn sketch_modes_panels_asked_nothing_leave_the_next_frames_ask_as_it_was() {
        // `next_frame` says whether the frame after is asked for at once (a command started,
        // or a key taken): the sketch bar and the palette, Finish Sketch and Cancel
        // unclicked, ask for none, and never take back an ask made before them.
        let (mut app, dir) = app();
        let open = answered(&app, &dir, 1, "one.silico", true);
        let id = session(&open);
        app.take_opens(vec![open]);
        app.tabs_mut()[0].sketch = Some(crate::sketch::SketchMode::new(1, None));
        app.active = Some(id);
        let ctx = eframe::egui::Context::default();
        ctx.set_fonts(theme::fonts());
        // A first pass, in which the panels' areas only take their sizes.
        let mut output = ctx.run_ui(eframe::egui::RawInput::default(), |ui| {
            app.sketch_canvas(ui, &mut false);
        });
        output.textures_delta.clear();
        for before in [false, true] {
            let mut after = None;
            let mut output = ctx.run_ui(eframe::egui::RawInput::default(), |ui| {
                let mut next_frame = before;
                app.sketch_canvas(ui, &mut next_frame);
                after = Some(next_frame);
            });
            output.textures_delta.clear();
            assert_eq!(after, Some(before), "asked before: {before}");
            // Drawn, so not passed over: the sketch bar's Finish Sketch among what's painted.
            fn texts(shape: &eframe::egui::Shape, into: &mut Vec<String>) {
                match shape {
                    eframe::egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| texts(s, into)),
                    eframe::egui::Shape::Text(text) => into.push(text.galley.text().to_owned()),
                    _ => {}
                }
            }
            let mut painted = Vec::new();
            for clipped in &output.shapes {
                texts(&clipped.shape, &mut painted);
            }
            assert!(
                painted.iter().any(|text| text == "Finish Sketch"),
                "{painted:?}"
            );
        }
    }
}
