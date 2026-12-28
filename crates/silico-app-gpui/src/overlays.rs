//! What's drawn over the viewport's view: the ViewCube, with Home view and its menu's ▾ beside it,
//! at the top right; the triad and the view label at the bottom left; the nav bar at the foot; and
//! the menus a right click, the ▾, and the nav bar's Display settings open. Each looks and says
//! what the egui app's does (docs/design/m5-ui/), from what both share: where each part of the cube
//! and the triad is (`silico_ui::view_cube`, `silico_ui::triad`), the nav bar's tools
//! (`silico_ui::navigation_bar`), the values (`silico_ui::theme`), and the words.
//!
//! The cube and the triad are painted ([`paint`]) by the camera the frame under them is drawn
//! with, so neither is ever a frame behind the model. What a click on the cube takes, and the
//! label, are elements, laid out before that: a view that moved as it was painted asks for a
//! frame more (`Shell::paint_viewport`). Each element here takes the mouse from the view under
//! it; the triad and the label leave it to the view. With no document shown there's no view, so
//! none of it is drawn.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    Action, AnyElement, AnyView, App, AppContext as _, Bounds, ClickEvent, Context, FillOptions,
    FillRule, FontWeight, Hsla, InteractiveElement, IntoElement, LineCap, MouseButton,
    MouseDownEvent, ParentElement as _, PathBuilder, PathStyle, Pixels, Point, Render, Role,
    SharedString, StatefulInteractiveElement as _, StrokeOptions, Styled as _, TextAlign, TextRun,
    Toggled, Window, canvas, div, point, px, size, svg,
};
use gpui_core::{
    DismissReason, MenuSelect, Popover, PopoverColors, PopoverSide, PopupMenu, PopupMenuColors,
    PopupMenuItem, Press,
};
use silico_core::kernel::Clients;
use silico_core::views::NamedView;
use silico_protocol::Camera;
use silico_ui::icons::{ICON_SIZE, Icon, IconSize};
use silico_ui::navigate::ISOMETRIC;
use silico_ui::navigation_bar::{TOOLS, Tool};
use silico_ui::triad::{self, LABELLED_VIEWS};
use silico_ui::view_camera::ViewAsk;
use silico_ui::view_cube::{CubePart, Offset, SeenFace, ViewCube};
use silico_ui::words::{self, view_words};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::prelude::{FontRef, LocationRef, MetadataProvider as _, Size};

use crate::actions::{self, Fit, HomeView, LookAt};
use crate::theme::{self, Rgba8, rgba};
use crate::{Drag, Shell, UI_FONT};

/// The side of each of the two buttons beside the ViewCube: a small icon, 4 of padding round it.
const CUBE_BUTTON: f32 = ICON_SIZE + 8.0;

/// How much of the canvas's right the ViewCube and its buttons take, their margin with it, and
/// the space left of them: what's written over the view stays left of it.
pub(crate) const CUBE_COLUMN: f32 = theme::VIEW_CUBE_MARGIN
    + theme::VIEW_CUBE_SIDE
    + theme::VIEW_CUBE_BUTTONS_GAP
    + CUBE_BUTTON
    + 8.0;

/// How far from what it hangs from gpui-core's popover opens: below a point, and, as the egui
/// app's Display settings does, above its button.
const POPOVER_GAP: f32 = 4.0;

/// What Display settings' tooltip says under its name.
///
/// SEAM: the egui app's says "grid" too, whose switch comes with the ground grid (the port's
/// step 3), its button on the bar with it.
const DISPLAY_SETTINGS_DOES: &str = "Visual style, camera";

/// The menus' items that aren't a named view's, which go by the view's own name.
const FIT: &str = "fit";
const HOME: &str = "home";
const CLEAR: &str = "clear";
const ORTHOGRAPHIC: &str = "orthographic";
const PERSPECTIVE: &str = "perspective";
/// The one visual style there is, always the view's: choosing it only closes its menu.
const SHADED: &str = "shaded";

/// A menu open over the viewport.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Menu {
    /// The canvas's, its top left corner at a right click, in the window's points.
    Canvas(Point<Pixels>),
    /// The ViewCube's, its top left corner there.
    Cube(Point<Pixels>),
    /// Display settings', over its button on the nav bar.
    Display,
}

// ---- Painted: the cube and the triad ----

/// The triad and the ViewCube painted over the canvas at `bounds`, as `camera` sees them, the
/// letters in the font the canvas writes in. A camera that makes no frame has neither.
pub fn paint(bounds: Bounds<Pixels>, camera: &Camera, window: &mut Window, cx: &mut App) {
    let _span = tracing::debug_span!("overlays").entered();
    paint_triad(bounds, camera, window, cx);
    if let Some(cube) = ViewCube::seen_by(camera) {
        paint_cube(bounds, &cube, window);
    }
}

/// `at` moved by `offset`.
fn moved(at: Point<Pixels>, [x, y]: Offset) -> Point<Pixels> {
    at + point(px(x), px(y))
}

/// `path` painted in `colour`; one that encloses nothing isn't.
fn paint_path(path: PathBuilder, colour: Rgba8, window: &mut Window) {
    if let Ok(path) = path.build() {
        window.paint_path(path, rgba(colour));
    }
}

/// A line from one of `ends` to the other, `width` wide, its ends as `cap` has them.
fn paint_line(
    ends: [Point<Pixels>; 2],
    width: f32,
    cap: LineCap,
    colour: Rgba8,
    window: &mut Window,
) {
    let mut path = PathBuilder::stroke(px(width)).with_style(PathStyle::Stroke(StrokeOptions {
        line_width: width,
        line_cap: cap,
        ..StrokeOptions::default()
    }));
    path.move_to(ends[0]);
    path.line_to(ends[1]);
    paint_path(path, colour, window);
}

/// The triad, its origin [`theme::TRIAD_INSET`] in from the canvas's left and bottom: each axis
/// and its letter, the farthest from the viewer first, then the dot over the origin. One seen end
/// on has no line, its letter at the origin.
fn paint_triad(bounds: Bounds<Pixels>, camera: &Camera, window: &mut Window, cx: &mut App) {
    let Some(axes) = triad::axes(camera) else {
        return;
    };
    let origin = moved(
        bounds.bottom_left(),
        [theme::TRIAD_INSET, -theme::TRIAD_INSET],
    );
    for axis in axes {
        if axis.end != [0.0, 0.0] {
            let ends = [origin, moved(origin, axis.end)];
            paint_line(
                ends,
                theme::TRIAD_WIDTH,
                LineCap::Round,
                axis.colour,
                window,
            );
        }
        let at = moved(origin, axis.letter_at);
        paint_letter(axis.letter, at, axis.colour, window, cx);
    }
    let radius = px(theme::TRIAD_ORIGIN_RADIUS);
    let dot = Bounds::centered_at(origin, size(radius * 2.0, radius * 2.0));
    window.paint_quad(gpui::fill(dot, rgba(theme::TRIAD_ORIGIN_FILL)).corner_radii(radius));
}

/// An axis's letter, its middle across at `at` and its baseline [`theme::TRIAD_LABEL_DROP`] below.
fn paint_letter(
    letter: &'static str,
    at: Point<Pixels>,
    colour: Rgba8,
    window: &mut Window,
    cx: &mut App,
) {
    let run = TextRun {
        len: letter.len(),
        font: window.text_style().font(),
        color: Hsla::from(rgba(colour)),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let height = px(theme::TRIAD_LABEL_SIZE);
    let line = window
        .text_system()
        .shape_line(letter.into(), height, &[run], None);
    // In a line as high as its ascent and its descent, the baseline is its ascent down.
    let corner = moved(at, [0.0, theme::TRIAD_LABEL_DROP]) - point(line.width / 2.0, line.ascent);
    let line_height = line.ascent + line.descent;
    if let Err(e) = line.paint(corner, line_height, TextAlign::Left, None, window, cx) {
        tracing::warn!(error = %e, letter, "a triad's letter wasn't drawn");
    }
}

/// The ViewCube: each face it shows, filled inside its border and labelled where it's to be, then
/// its edges, each once, and its axis stubs.
fn paint_cube(bounds: Bounds<Pixels>, cube: &ViewCube, window: &mut Window) {
    let half = theme::VIEW_CUBE_SIDE / 2.0;
    let middle = moved(cube_corner(bounds), [half, half]);
    let font = FontRef::new(silico_font::INTER_MEDIUM).ok();
    for face in cube.faces() {
        let on = OnFace { middle, face };
        on.paint_square(1.0, theme::VIEW_CUBE_BORDER, window);
        let inside = 1.0 - 2.0 * theme::VIEW_CUBE_BORDER_WIDTH;
        on.paint_square(inside, face.fill, window);
        if let Some(font) = font.as_ref().filter(|_| face.labelled) {
            on.paint_label(&view_words(face.view).to_uppercase(), font, window);
        }
    }
    for ends in cube.edges() {
        let ends = ends.map(|end| moved(middle, end));
        paint_line(
            ends,
            theme::VIEW_CUBE_EDGE_WIDTH,
            LineCap::Butt,
            theme::VIEW_CUBE_EDGE,
            window,
        );
    }
    for (ends, colour) in cube.stubs() {
        let ends = ends.map(|end| moved(middle, end));
        paint_line(
            ends,
            theme::VIEW_CUBE_STUB_WIDTH,
            LineCap::Butt,
            colour,
            window,
        );
    }
}

/// The top left corner of the ViewCube's square over the canvas at `bounds`.
fn cube_corner(bounds: Bounds<Pixels>) -> Point<Pixels> {
    let across = theme::VIEW_CUBE_MARGIN + theme::VIEW_CUBE_SIDE;
    moved(bounds.top_right(), [-across, theme::VIEW_CUBE_MARGIN])
}

/// A face of the ViewCube on the screen, the cube's middle at `middle`.
struct OnFace {
    middle: Point<Pixels>,
    face: SeenFace,
}

impl OnFace {
    /// Where the face's point `u` half sides across from its middle and `v` down is.
    fn at(&self, u: f32, v: f32) -> Point<Pixels> {
        let SeenFace {
            centre,
            across,
            down,
            ..
        } = self.face;
        moved(
            self.middle,
            [
                centre[0] + u * across[0] + v * down[0],
                centre[1] + u * across[1] + v * down[1],
            ],
        )
    }

    /// The square of half side `half` about its middle, filled.
    fn paint_square(&self, half: f32, colour: Rgba8, window: &mut Window) {
        let corners = [(-half, -half), (half, -half), (half, half), (-half, half)];
        let mut path = PathBuilder::fill();
        path.add_polygon(&corners.map(|(u, v)| self.at(u, v)), true);
        paint_path(path, colour, window);
    }

    /// `words` lying on it, in `font`: its glyphs' own outlines, since GPUI draws text upright
    /// alone. Their middle across is the face's, and the middle of their line
    /// [`theme::VIEW_CUBE_LABEL_DROP`] of the face's side below it.
    fn paint_label(&self, words: &str, font: &FontRef<'_>, window: &mut Window) {
        // In the font's own units.
        let (size, location) = (Size::unscaled(), LocationRef::default());
        let (glyph_of, advances) = (font.charmap(), font.glyph_metrics(size, location));
        let glyphs: Vec<_> = words
            .chars()
            .filter_map(|c| {
                let glyph = glyph_of.map(c)?;
                Some((glyph, advances.advance_width(glyph)?))
            })
            .collect();
        let line = font.metrics(size, location);
        // Half sides to a unit of the font's.
        let scale = 2.0 * theme::VIEW_CUBE_LABEL_SIZE / f32::from(line.units_per_em);
        let width: f32 = glyphs.iter().map(|(_, advance)| advance).sum();
        let middle = line.ascent.midpoint(line.descent);
        let mut letters = Letters {
            path: PathBuilder::fill().with_style(PathStyle::Fill(FillOptions {
                fill_rule: FillRule::NonZero,
            })),
            on: self,
            scale,
            from: [
                -width * scale / 2.0,
                2.0 * theme::VIEW_CUBE_LABEL_DROP + middle * scale,
            ],
        };
        let outlines = font.outline_glyphs();
        for (glyph, advance) in glyphs {
            if let Some(outline) = outlines.get(glyph)
                && let Err(e) = outline.draw(DrawSettings::unhinted(size, location), &mut letters)
            {
                tracing::warn!(error = %e, words, "a letter of the ViewCube's wasn't drawn");
            }
            letters.from[0] += advance * scale;
        }
        paint_path(letters.path, theme::VIEW_CUBE_LABEL, window);
    }
}

/// A label's outlines gathered on its face, `scale` half sides to a unit of the font's, each
/// glyph's from `from`, in half sides: the pen's place across, and the baseline down.
struct Letters<'a> {
    path: PathBuilder,
    on: &'a OnFace,
    scale: f32,
    from: [f32; 2],
}

impl Letters<'_> {
    /// Where the glyph's point (`x`, `y`) is, y up from the baseline.
    fn at(&self, x: f32, y: f32) -> Point<Pixels> {
        let [across, down] = self.from;
        self.on.at(across + x * self.scale, down - y * self.scale)
    }
}

impl OutlinePen for Letters<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        let to = self.at(x, y);
        self.path.move_to(to);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let to = self.at(x, y);
        self.path.line_to(to);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (control, to) = (self.at(x1, y1), self.at(x, y));
        self.path.curve_to(to, control);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (one, other, to) = (self.at(x1, y1), self.at(x2, y2), self.at(x, y));
        self.path.cubic_bezier_to(to, one, other);
    }

    fn close(&mut self) {
        self.path.close();
    }
}

// ---- Elements: what takes the mouse and the keyboard ----

/// `icon` in the small size, on a button that's `on` or not: strong on one that is, and while
/// `group` is hovered.
fn icon(icon: Icon, group: &'static str, on: bool) -> impl IntoElement {
    let colour = if on {
        theme::TEXT_STRONG
    } else {
        theme::TEXT_DEFAULT
    };
    svg()
        .data(icon.svg(IconSize::Small).as_bytes())
        .flex_none()
        .size(px(ICON_SIZE))
        .text_color(rgba(colour))
        .group_hover(group, |style| style.text_color(rgba(theme::TEXT_STRONG)))
}

/// A press, by any button, that leaves the keyboard where it is: in the menu open already, or with
/// what had it. (gpui-core's `Press::focus_on_press` is of the primary button's alone.)
fn keyboard_kept(_: &MouseDownEvent, window: &mut Window, _: &mut App) {
    window.prevent_default();
}

/// One of the two buttons beside the ViewCube, `label` what a screen reader calls it.
fn cube_button(id: &'static str, label: &'static str, shown: Icon) -> Press {
    Press::new(id)
        .accessibility_label(label)
        .on_any_mouse_down(keyboard_kept)
        .debug_selector(move || id.to_owned())
        .occlude()
        .group(id)
        .flex()
        .items_center()
        .justify_center()
        .size(px(CUBE_BUTTON))
        .rounded(px(f32::from(theme::SMALL_CORNER_RADIUS)))
        .bg(rgba(theme::VIEW_CUBE_BUTTON_BG))
        .child(icon(shown, id, false))
}

/// A button of the nav bar, `word` what it's called and its id, with its `icons`; one that's `on`
/// filled, and any while it's hovered.
fn nav_button(word: &'static str, icons: &[Icon], on: bool) -> Press {
    Press::new(word)
        .accessibility_label(word)
        .on_any_mouse_down(keyboard_kept)
        .debug_selector(move || format!("nav-{word}"))
        .group(word)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(theme::APP_BAR_BUTTON_GAP))
        .h(px(theme::NAVIGATION_BAR_BUTTON_HEIGHT))
        .min_w(px(theme::NAVIGATION_BAR_BUTTON_WIDTH))
        .px(px(theme::APP_BAR_BUTTON_PADDING))
        .rounded(px(f32::from(theme::SMALL_CORNER_RADIUS)))
        .when(on, |button| button.bg(rgba(theme::APP_BAR_BUTTON_ON_BG)))
        .hover(|style| style.bg(rgba(theme::APP_BAR_BUTTON_HOVER_BG)))
        .children(icons.iter().map(|&shown| icon(shown, word, on)))
}

/// Where the ▾ beside the ViewCube is, over the canvas at `bounds`: under Home view.
fn options_at(bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    let left = theme::VIEW_CUBE_BUTTONS_GAP + CUBE_BUTTON;
    let down = CUBE_BUTTON + theme::VIEW_CUBE_BUTTONS_SPACING;
    Bounds {
        origin: moved(cube_corner(bounds), [-left, down]),
        size: size(px(CUBE_BUTTON), px(CUBE_BUTTON)),
    }
}

/// A tooltip: what it's of, the caps of its key or its gesture if it has one, and what it does, if
/// that wants saying.
struct Tip {
    title: SharedString,
    caps: Vec<String>,
    does: Option<&'static str>,
}

/// What shows a [`Tip`] for an element.
fn tip(
    title: SharedString,
    caps: Vec<String>,
    does: Option<&'static str>,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    move |_, cx| {
        let (title, caps) = (title.clone(), caps.clone());
        cx.new(|_| Tip { title, caps, does }).into()
    }
}

/// The caps of the key that runs `action`, for its tooltip; none for one with no key.
fn caps_of(action: &dyn Action, cx: &App) -> Vec<String> {
    actions::caps_of(action, &cx.key_bindings().borrow()).unwrap_or_default()
}

/// A key's cap, `words` on it, and over its border where they reach it: GPUI draws an element's
/// border over what's in it, so the cap itself is behind them.
fn key_cap(words: String) -> impl IntoElement {
    let cap = div()
        .absolute()
        .inset_0()
        .rounded(px(f32::from(theme::KEY_CAP_CORNER_RADIUS)))
        .border(px(theme::KEY_CAP_BORDER))
        .border_b(px(theme::KEY_CAP_BORDER_BOTTOM))
        .border_color(rgba(theme::KEY_CAP_STROKE))
        .bg(rgba(theme::KEY_CAP_BG));
    div()
        .debug_selector(|| format!("cap-{words}"))
        .relative()
        .flex()
        .justify_center()
        .h(px(theme::KEY_CAP_HEIGHT))
        .min_w(px(theme::KEY_CAP_MIN_WIDTH))
        .px(px(theme::KEY_CAP_BORDER + theme::KEY_CAP_PADDING))
        .pt(px(theme::KEY_CAP_BORDER))
        .whitespace_nowrap()
        .line_height(px(theme::KEY_CAP_LINE_HEIGHT))
        .text_size(px(theme::KEY_CAP_TEXT_SIZE))
        .text_color(rgba(theme::KEY_CAP_TEXT))
        .child(cap)
        .child(words)
}

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let caps = (!self.caps.is_empty()).then(|| {
            div()
                .flex()
                .gap(px(theme::KEY_CAP_GAP))
                .children(self.caps.iter().cloned().map(key_cap))
        });
        let [side, over] = theme::TOOLTIP_PADDING.map(|points| px(f32::from(points)));
        // GPUI puts it at the pointer: down from it and to its right, clear of what it's of.
        div().pl(px(10.0)).pt(px(18.0)).child(
            div()
                .debug_selector(|| format!("tip-{}", self.title))
                .px(side)
                .py(over)
                .rounded(px(f32::from(theme::TOOLTIP_CORNER_RADIUS)))
                .border_1()
                .border_color(rgba(theme::PANEL_BORDER))
                .bg(rgba(theme::FLOATING_BG))
                .shadow(vec![theme::shadow(theme::TOOLTIP_SHADOW)])
                .font_family(UI_FONT)
                .font_weight(FontWeight::MEDIUM)
                .line_height(px(16.0))
                .text_size(px(12.0))
                .text_color(rgba(theme::TEXT_STRONG))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(theme::TOOLTIP_TITLE_GAP))
                        .child(self.title.clone())
                        .children(caps),
                )
                .when_some(self.does, |tip, does| {
                    tip.child(
                        div()
                            .debug_selector(|| does.to_owned())
                            .mt(px(theme::TOOLTIP_DESCRIPTION_GAP))
                            .text_size(px(theme::HEADER_SIZE))
                            .text_color(rgba(theme::TEXT_SUBDUED))
                            .child(does),
                    )
                }),
        )
    }
}

/// An empty menu in the app's look, opened by the pointer: nothing in it highlighted yet.
fn menu(id: &'static str) -> PopupMenu {
    let colour = |colour: Rgba8| Some(Hsla::from(rgba(colour)));
    PopupMenu::new(id)
        .start_blank(true)
        .row_height(px(24.0))
        .text_size(px(12.0))
        .heading_size(px(10.0))
        .colors(PopupMenuColors {
            highlight: colour(theme::SELECTION_BG),
            highlight_text: colour(theme::ON_SELECTION),
            muted: colour(theme::TEXT_SUBDUED),
            separator: colour(theme::PANEL_BORDER),
            check: None,
            heading: colour(theme::TEXT_SUBDUED),
        })
}

/// The action the menus' item `id` runs, for one that runs one, as a key or the menu bar does.
fn action(id: &str) -> Option<Box<dyn Action>> {
    match id {
        FIT => Some(Fit.boxed_clone()),
        HOME => Some(HomeView.boxed_clone()),
        view => actions::action_of(NamedView::named(view)?),
    }
}

/// The key that runs the item `id`'s action, as it's shown ([`actions::key_of`]).
fn key_of(id: &str, cx: &App) -> Option<SharedString> {
    let key = actions::key_of(&*action(id)?, &cx.key_bindings().borrow());
    key.map(SharedString::from)
}

/// A menu's item, with the key that runs its action, if one does.
fn item(id: &'static str, label: impl Into<SharedString>, cx: &App) -> PopupMenuItem {
    let item = PopupMenuItem::new(id, label);
    match key_of(id, cx) {
        Some(key) => item.shortcut(key),
        None => item,
    }
}

/// The canvas's menu.
fn canvas_menu(cx: &App) -> PopupMenu {
    menu("canvas-menu")
        .item(item(FIT, words::FIT, cx))
        .item(item(HOME, words::HOME_VIEW, cx))
        .item(PopupMenuItem::new(CLEAR, words::CLEAR_SELECTION))
}

/// `menu` with the projections in it, under *Camera*, the view's checked.
fn projections(menu: PopupMenu, perspective: bool) -> PopupMenu {
    menu.heading(words::CAMERA.to_uppercase())
        .item(PopupMenuItem::new(ORTHOGRAPHIC, words::ORTHOGRAPHIC).checked(!perspective))
        .item(PopupMenuItem::new(PERSPECTIVE, words::PERSPECTIVE).checked(perspective))
}

/// Display settings' menu: the visual style, the one the renderer draws; and the projection.
///
/// SEAM: the egui app's has the ground grid's switch last, which comes with the grid (the port's
/// step 3).
fn display_menu(perspective: bool) -> PopupMenu {
    let style = PopupMenuItem::new(SHADED, words::SHADED_WITH_VISIBLE_EDGES).checked(true);
    let menu = menu("display-menu")
        .check_leading(true)
        .heading(words::VISUAL_STYLE.to_uppercase())
        .item(style)
        .separator();
    projections(menu, perspective)
}

/// The ViewCube's menu: Home view; the named views, by their keys' order; and the projection.
fn cube_menu(perspective: bool, cx: &App) -> PopupMenu {
    let views = LABELLED_VIEWS.into_iter().map(|view| {
        let label = match view {
            ISOMETRIC => words::ISOMETRIC.to_owned(),
            view => view_words(view),
        };
        item(view.name(), label, cx)
    });
    let menu = menu("cube-menu")
        .check_leading(true)
        .item(item(HOME, words::HOME_VIEW, cx))
        .separator()
        .heading(words::VIEWS.to_uppercase())
        .items(views)
        .separator();
    projections(menu, perspective)
}

impl<P: Clients + 'static> Shell<P> {
    /// What's drawn over the view, in the order it's painted: nothing with no document shown,
    /// when none of it could do anything.
    pub(crate) fn overlays(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if self.shown.is_none() {
            return Vec::new();
        }
        let shell = cx.entity();
        let painted = canvas(
            |_, _, _| (),
            move |bounds, (), window, cx| {
                // The camera as the viewport, painted before this, has just drawn it.
                let camera = shell.read(cx).viewport.seen().clone();
                paint(bounds, &camera, window, cx);
            },
        );
        vec![
            painted.absolute().size_full().into_any_element(),
            self.view_label(),
            self.view_cube(cx),
            self.nav_bar(cx),
            self.open_menu(cx).into_any_element(),
        ]
    }

    /// The view label, beside the triad: the projection, and the view's name at one it names.
    fn view_label(&self) -> AnyElement {
        let words = SharedString::from(triad::view_label(self.viewport.labelled()));
        div()
            .id("view-label")
            .role(Role::Label)
            .aria_label(words.clone())
            .debug_selector(|| "view-label".to_owned())
            .absolute()
            .left(px(theme::VIEW_LABEL_LEFT))
            .bottom(px(theme::VIEW_LABEL_BOTTOM))
            .whitespace_nowrap()
            .line_height(px(theme::VIEW_LABEL_LINE_HEIGHT))
            .text_size(px(theme::VIEW_LABEL_SIZE))
            .text_color(rgba(theme::VIEW_LABEL_TEXT))
            .child(words)
            .into_any_element()
    }

    /// The ViewCube, painted by [`paint`]: its square, turned by a drag from anywhere on it, each
    /// part of it a click takes; and at its left Home view, and the ▾ its menu opens under, as it
    /// does at a right click on the cube.
    fn view_cube(&self, cx: &mut Context<Self>) -> AnyElement {
        let home = cube_button("view-cube-home", words::HOME_VIEW, Icon::Home)
            .tooltip(tip(words::HOME_VIEW.into(), caps_of(&HomeView, cx), None))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.home(cx)));
        let open = self.cube_menu_open();
        let options = cube_button("view-cube-options", words::CUBE_MENU, Icon::Down)
            .aria_expanded(open)
            .tooltip(tip(
                words::CUBE_MENU.into(),
                Vec::new(),
                Some(words::CUBE_MENU_DOES),
            ))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                let open = this.cube_menu_open();
                this.menu = this.viewport_at.filter(|_| !open).map(|bounds| {
                    Menu::Cube(moved(
                        options_at(bounds).bottom_left(),
                        theme::VIEW_CUBE_MENU_FROM_BUTTON,
                    ))
                });
                cx.notify();
            }));
        let parts = ViewCube::seen_by(self.viewport.seen()).map(|cube| cube.parts());
        let square = div()
            .id("view-cube")
            .role(Role::Canvas)
            .aria_label(words::ORBIT_THE_VIEW)
            .debug_selector(|| "view-cube".to_owned())
            .track_focus(&self.cube_focus)
            .relative()
            .size(px(theme::VIEW_CUBE_SIDE));
        let square = Self::on_the_cube(square, cx).children(
            parts
                .into_iter()
                .flatten()
                .map(|part| Self::cube_part(part, cx)),
        );
        div()
            .id("view-cube-group")
            .role(Role::Group)
            .aria_label(words::VIEW_CUBE)
            .absolute()
            .top(px(theme::VIEW_CUBE_MARGIN))
            .right(px(theme::VIEW_CUBE_MARGIN))
            .flex()
            .items_start()
            .gap(px(theme::VIEW_CUBE_BUTTONS_GAP))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(theme::VIEW_CUBE_BUTTONS_SPACING))
                    .child(home)
                    .child(options),
            )
            .child(square)
            .into_any_element()
    }

    /// `part` of the ViewCube: a click gives its view, unless the press it ends turned the cube.
    fn cube_part(part: CubePart, cx: &mut Context<Self>) -> AnyElement {
        let CubePart { view, middle, side } = part;
        let words = SharedString::from(view_words(view));
        let [left, top] = middle.map(|c| (theme::VIEW_CUBE_SIDE - side) / 2.0 + c);
        Self::on_the_cube(Press::new(view.name()), cx)
            .accessibility_label(words.clone())
            .debug_selector(move || format!("view-cube-{}", view.name()))
            .absolute()
            .left(px(left))
            .top(px(top))
            .size(px(side))
            .tooltip(tip(words, Vec::new(), None))
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                if !(this.cube_turned && matches!(event, ClickEvent::Mouse(_))) {
                    this.look(ViewAsk::Named(view), cx);
                }
            }))
            .into_any_element()
    }

    /// Whether the ViewCube's menu is the one open.
    fn cube_menu_open(&self) -> bool {
        matches!(self.menu, Some(Menu::Cube(_)))
    }

    /// `element`, the ViewCube's square or a part of it, taking the mouse from what's under it: a
    /// primary press on it may turn the view, and a right click, but for one while it's dragged,
    /// opens the cube's menu. No press moves the keyboard: with the menu open already, it's in it.
    fn on_the_cube<E: InteractiveElement>(element: E, cx: &mut Context<Self>) -> E {
        element
            .occlude()
            .on_any_mouse_down(keyboard_kept)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    this.cube_turned = false;
                    this.drag = Some(Drag::Cube {
                        from: event.position,
                    });
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    if this.drag.is_none() {
                        let at = moved(event.position, theme::VIEW_CUBE_MENU_FROM_CLICK);
                        this.menu = Some(Menu::Cube(at));
                        cx.notify();
                    }
                }),
            )
    }

    /// The nav bar, at the pane's foot, about its middle: Orbit, Pan, and Zoom, each a primary
    /// drag's tool while it's chosen; Fit and Look At, as their keys do them; and Display settings,
    /// its menu over it. A press anywhere on it is its own, never the view's.
    ///
    /// SEAM: the egui app's ends with Grid, which comes with the ground grid (the port's step 3).
    fn nav_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let fit = nav_button(words::FIT, &[Icon::Fit], false)
            .tooltip(tip(words::FIT.into(), caps_of(&Fit, cx), None))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.look(ViewAsk::Fit, cx)));
        let look_at = nav_button(words::LOOK_AT, &[Icon::LookAt], false)
            .tooltip(tip(
                words::LOOK_AT.into(),
                caps_of(&LookAt, cx),
                Some(words::LOOK_AT_ON_THE_BAR),
            ))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.look_at(cx)));
        let separator = div()
            .flex_none()
            .w(px(1.0))
            .h(px(theme::NAVIGATION_BAR_SEPARATOR_HEIGHT))
            .mx(px(theme::NAVIGATION_BAR_SEPARATOR_MARGIN))
            .bg(rgba(theme::NAVIGATION_BAR_BORDER));
        let bar = div()
            .id("viewport-nav")
            .role(Role::Toolbar)
            .aria_label(words::NAVIGATION_BAR)
            .debug_selector(|| "viewport-nav".to_owned())
            .occlude()
            .flex()
            .items_center()
            .gap(px(theme::NAVIGATION_BAR_GAP))
            .p(px(theme::NAVIGATION_BAR_PADDING))
            .rounded(px(f32::from(theme::NORMAL_CORNER_RADIUS)))
            .bg(rgba(theme::NAVIGATION_BAR_BG))
            .border_1()
            .border_color(rgba(theme::NAVIGATION_BAR_BORDER))
            .shadow(vec![theme::shadow(theme::NAVIGATION_BAR_SHADOW)])
            .children(TOOLS.map(|tool| self.nav_tool(tool, cx)))
            .child(fit)
            .child(look_at)
            .child(separator)
            .child(self.nav_display(cx));
        // The bar alone takes the mouse: its row, across the pane, leaves the rest to the view.
        div()
            .absolute()
            .bottom(px(theme::NAVIGATION_BAR_MARGIN))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(bar)
            .into_any_element()
    }

    /// `tool`'s button on the nav bar: chosen by a click, in place of any other, and let go by
    /// another.
    fn nav_tool(&self, tool: Tool, cx: &mut Context<Self>) -> Press {
        let on = self.tool() == Some(tool.navigation);
        nav_button(tool.word, &[tool.icon], on)
            .aria_toggled(if on { Toggled::True } else { Toggled::False })
            .tooltip(tip(
                tool.word.into(),
                actions::gesture_caps(tool.gesture),
                tool.does,
            ))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.choose(tool.navigation, cx);
            }))
    }

    /// Display settings' button on the nav bar: its menu opened by a click, and closed by another.
    fn nav_display(&self, cx: &mut Context<Self>) -> Press {
        let shell = cx.entity();
        let placed = canvas(
            move |bounds, _, cx| shell.update(cx, |shell, _| shell.display_at = bounds),
            |_, (), _, _| (),
        );
        nav_button(words::DISPLAY_SETTINGS, &[Icon::Display, Icon::Down], false)
            .aria_expanded(self.menu == Some(Menu::Display))
            .tooltip(tip(
                words::DISPLAY_SETTINGS.into(),
                Vec::new(),
                Some(DISPLAY_SETTINGS_DOES),
            ))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                let open = this.menu == Some(Menu::Display);
                this.menu = (!open).then_some(Menu::Display);
                cx.notify();
            }))
            .relative()
            .child(placed.absolute().inset_0())
    }

    /// The menu open over the viewport, if one is: closed by Escape, by a press outside it, and by
    /// a choice.
    fn open_menu(&self, cx: &mut Context<Self>) -> Popover {
        // Drawn closed too, so the keyboard goes back to what had it.
        let popover = Popover::new("viewport-menu")
            .role(Role::Group)
            .match_trigger_width(false)
            .close_when_scrolled_away(false)
            .colors(PopoverColors {
                background: rgba(theme::FLOATING_BG).into(),
                foreground: rgba(theme::TEXT_DEFAULT).into(),
                border: rgba(theme::PANEL_BORDER).into(),
            })
            .track_scroll(&self.menu_scroll)
            // 200 with its border, a point each side.
            .min_w(px(198.0))
            .p(px(4.0))
            .on_dismiss(cx.listener(|this, reason: &DismissReason, window, cx| {
                // A press on the ▾ is its click's to close its menu by, or it would open it again.
                let on_options = this.cube_menu_open()
                    && this.viewport_at.is_some_and(|bounds| {
                        options_at(bounds).contains(&window.mouse_position())
                    });
                if *reason != DismissReason::ClickOutside || !on_options {
                    this.menu = None;
                    cx.notify();
                }
            }));
        let Some(open) = self.menu else {
            return popover.open(false);
        };
        let perspective = self.viewport.perspective();
        let from = |corner: Point<Pixels>| moved(corner, [0.0, -POPOVER_GAP]);
        let (popover, label, menu) = match open {
            Menu::Canvas(corner) => {
                let popover = popover.anchor(from(corner));
                (popover, "Viewport menu", canvas_menu(cx))
            }
            Menu::Cube(corner) => {
                let popover = popover.anchor(from(corner));
                (popover, words::CUBE_MENU, cube_menu(perspective, cx))
            }
            // Hung from its button, a press on which is its click's to close it by.
            Menu::Display => {
                let popover = popover.side(PopoverSide::Top).anchor(self.display_at);
                (popover, words::DISPLAY_SETTINGS, display_menu(perspective))
            }
        };
        popover.open(true).accessibility_label(label).child(
            // In a window too short for it, scrolled to what's highlighted; before that, to
            // what's checked.
            menu.keep_highlight_in_view(&self.menu_scroll)
                .on_select(cx.listener(|this, chosen: &MenuSelect, window, cx| {
                    this.chosen(&chosen.id, window, cx);
                })),
        )
    }

    /// What the open menu's item `id` does, the menu closed.
    fn chosen(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        cx.notify();
        match id {
            CLEAR => self.clear_selection(cx),
            ORTHOGRAPHIC => self.project(false, cx),
            PERSPECTIVE => self.project(true, cx),
            id => {
                if let Some(action) = action(id) {
                    window.dispatch_action(action, cx);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui::{TestAppContext, TestDispatcher};

    use super::*;

    #[test]
    fn a_menus_item_shows_the_key_that_runs_it() {
        let held = if cfg!(target_os = "macos") {
            "⌘"
        } else {
            "Ctrl+"
        };
        let cx = TestAppContext::build(TestDispatcher::new(0), None);
        cx.update(|cx| {
            cx.bind_keys(actions::keys());
            for (id, key) in [
                (FIT, Some("F6".to_owned())),
                (HOME, Some("Home".to_owned())),
                ("front", Some(format!("{held}1"))),
                ("top_front_right", Some(format!("{held}7"))),
                (CLEAR, None),
                (PERSPECTIVE, None),
            ] {
                assert_eq!(key_of(id, cx).as_deref(), key.as_deref(), "{id}");
            }
        });
    }

    #[test]
    fn a_letters_quadratic_curve_is_a_curve_of_its_path() {
        // The app's own font has none (CFF's curves are cubic), so no label shows this. The face
        // is 8 points to a half side, its middle at (100, 100), and the font 8 units to one: a
        // point to a unit, y up.
        let on = OnFace {
            middle: point(px(100.0), px(100.0)),
            face: SeenFace {
                view: NamedView::Front,
                fill: theme::VIEW_CUBE_LABEL,
                centre: [0.0, 0.0],
                across: [8.0, 0.0],
                down: [0.0, 8.0],
                labelled: true,
            },
        };
        let mut letters = Letters {
            path: PathBuilder::fill(),
            on: &on,
            scale: 0.125,
            from: [0.0, 0.0],
        };
        letters.move_to(0.0, 0.0);
        letters.quad_to(2.0, 8.0, 8.0, 0.0);
        letters.close();
        let mut by_hand = PathBuilder::fill();
        by_hand.move_to(point(px(100.0), px(100.0)));
        by_hand.curve_to(point(px(108.0), px(100.0)), point(px(102.0), px(92.0)));
        by_hand.close();
        // GPUI's path isn't compared by `==`, but its `Debug` writes every number of its curves.
        let written = |path: PathBuilder| format!("{:?}", path.build().unwrap());
        assert_eq!(written(letters.path), written(by_hand));
    }

    #[test]
    fn what_is_written_over_the_view_stays_left_of_the_cube_and_its_buttons() {
        // The cube 16 in from the right and 92 wide, 4 to its buttons, 22 wide, and 8 more.
        assert_eq!(CUBE_COLUMN, 142.0);
    }
}
