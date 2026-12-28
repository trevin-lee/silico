//! What's drawn over the viewport's view: the ViewCube, with Home view and its menu's ▾ beside it,
//! at the top right; the triad and the view label at the bottom left; the nav bar's Orbit; and the
//! menus a right click and the ▾ open. Each looks and says what the egui app's does
//! (docs/design/m5-ui/), from what both share: where each part of the cube and the triad is
//! (`silico_ui::view_cube`, `silico_ui::triad`), the values (`silico_ui::theme`), and the words.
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
    Window, canvas, div, point, px, size, svg,
};
use gpui_core::{
    DismissReason, MenuSelect, Popover, PopoverColors, PopupMenu, PopupMenuColors, PopupMenuItem,
    Press,
};
use silico_core::kernel::Clients;
use silico_core::views::NamedView;
use silico_protocol::Camera;
use silico_ui::icons::{ICON_SIZE, Icon, IconSize};
use silico_ui::navigate::ISOMETRIC;
use silico_ui::triad::{self, LABELLED_VIEWS};
use silico_ui::view_camera::ViewAsk;
use silico_ui::view_cube::{CubePart, Offset, SeenFace, ViewCube};
use silico_ui::words::{self, view_words};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::prelude::{FontRef, LocationRef, MetadataProvider as _, Size};

use crate::actions::{self, Fit, HomeView};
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

/// How far below its anchor gpui-core's popover opens.
const POPOVER_GAP: f32 = 4.0;

/// The menus' items that aren't a named view's, which go by the view's own name.
const FIT: &str = "fit";
const HOME: &str = "home";
const CLEAR: &str = "clear";
const ORTHOGRAPHIC: &str = "orthographic";
const PERSPECTIVE: &str = "perspective";

/// A menu open over the viewport, and where its top left corner goes, in the window's points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Menu {
    pub(crate) of: MenuOf,
    pub(crate) at: Point<Pixels>,
}

/// Whose menu it is: the canvas's, at a right click, or the ViewCube's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MenuOf {
    Canvas,
    Cube,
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

/// `icon` in the small size, `colour` at rest and strong while `group` is hovered.
fn icon(icon: Icon, group: &'static str) -> impl IntoElement {
    svg()
        .data(icon.svg(IconSize::Small).as_bytes())
        .flex_none()
        .size(px(ICON_SIZE))
        .text_color(rgba(theme::TEXT_DEFAULT))
        .group_hover(group, |style| style.text_color(rgba(theme::TEXT_STRONG)))
}

/// One of the two buttons beside the ViewCube, `label` what a screen reader calls it.
fn cube_button(id: &'static str, label: &'static str, shown: Icon) -> Press {
    Press::new(id)
        .accessibility_label(label)
        .focus_on_press(false)
        .debug_selector(move || id.to_owned())
        .occlude()
        .group(id)
        .flex()
        .items_center()
        .justify_center()
        .size(px(CUBE_BUTTON))
        .rounded(px(4.0))
        .bg(rgba(theme::VIEW_CUBE_BUTTON_BG))
        .child(icon(shown, id))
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

/// A tooltip: what it's of, its key if it has one, and what it does, if that wants saying.
struct Tip {
    title: SharedString,
    key: Option<SharedString>,
    does: Option<&'static str>,
}

/// What shows a [`Tip`] for an element.
fn tip(
    title: SharedString,
    key: Option<SharedString>,
    does: Option<&'static str>,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    move |_, cx| {
        let (title, key) = (title.clone(), key.clone());
        cx.new(|_| Tip { title, key, does }).into()
    }
}

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let key = self.key.clone().map(|key| {
            div()
                .px(px(4.0))
                .rounded(px(3.0))
                .border_1()
                .border_color(rgba(theme::GRAY_350))
                .text_size(px(10.0))
                .text_color(rgba(theme::TEXT_SUBDUED))
                .child(key)
        });
        // GPUI puts it at the pointer: down from it and to its right, clear of what it's of.
        div().pl(px(10.0)).pt(px(18.0)).child(
            div()
                .debug_selector(|| format!("tip-{}", self.title))
                .px(px(8.0))
                .py(px(6.0))
                .rounded(px(4.0))
                .border_1()
                .border_color(rgba(theme::PANEL_BORDER))
                .bg(rgba(theme::FLOATING_BG))
                .font_family(UI_FONT)
                .font_weight(FontWeight::MEDIUM)
                .line_height(px(16.0))
                .text_size(px(12.0))
                .text_color(rgba(theme::TEXT_STRONG))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(self.title.clone())
                        .children(key),
                )
                .when_some(self.does, |tip, does| {
                    tip.child(
                        div()
                            .mt(px(2.0))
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

/// The ViewCube's menu: Home view; the named views, by their keys' order; and the projection, the
/// view's checked.
fn cube_menu(perspective: bool, cx: &App) -> PopupMenu {
    let views = LABELLED_VIEWS.into_iter().map(|view| {
        let label = match view {
            ISOMETRIC => words::ISOMETRIC.to_owned(),
            view => view_words(view),
        };
        item(view.name(), label, cx)
    });
    menu("cube-menu")
        .check_leading(true)
        .item(item(HOME, words::HOME_VIEW, cx))
        .separator()
        .heading(words::VIEWS.to_uppercase())
        .items(views)
        .separator()
        .heading(words::CAMERA.to_uppercase())
        .item(PopupMenuItem::new(ORTHOGRAPHIC, words::ORTHOGRAPHIC).checked(!perspective))
        .item(PopupMenuItem::new(PERSPECTIVE, words::PERSPECTIVE).checked(perspective))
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
            .tooltip(tip(words::HOME_VIEW.into(), key_of(HOME, cx), None))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.home(cx)));
        let open = self.cube_menu_open();
        let options = cube_button("view-cube-options", words::CUBE_MENU, Icon::Down)
            .aria_expanded(open)
            .tooltip(tip(
                words::CUBE_MENU.into(),
                None,
                Some(words::CUBE_MENU_DOES),
            ))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                let open = this.cube_menu_open();
                this.menu = this.viewport_at.filter(|_| !open).map(|bounds| Menu {
                    of: MenuOf::Cube,
                    at: moved(
                        options_at(bounds).bottom_left(),
                        theme::VIEW_CUBE_MENU_FROM_BUTTON,
                    ),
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
            .tooltip(tip(words, None, None))
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                if !(this.cube_turned && matches!(event, ClickEvent::Mouse(_))) {
                    this.look(ViewAsk::Named(view), cx);
                }
            }))
            .into_any_element()
    }

    /// Whether the ViewCube's menu is the one open.
    fn cube_menu_open(&self) -> bool {
        self.menu.is_some_and(|menu| menu.of == MenuOf::Cube)
    }

    /// `element`, the ViewCube's square or a part of it, taking the mouse from what's under it: a
    /// primary press on it may turn the view, and a right click, but for one while it's dragged,
    /// opens the cube's menu. No press moves the keyboard: with the menu open already, it's in it.
    fn on_the_cube<E: InteractiveElement>(element: E, cx: &mut Context<Self>) -> E {
        element
            .occlude()
            .on_any_mouse_down(|_, window, _| window.prevent_default())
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
                        this.menu = Some(Menu {
                            of: MenuOf::Cube,
                            at: moved(event.position, theme::VIEW_CUBE_MENU_FROM_CLICK),
                        });
                        cx.notify();
                    }
                }),
            )
    }

    /// The nav bar, across the pane's foot: the spike's Orbit alone.
    ///
    /// SEAM: the egui app's bar, with Pan, Zoom, Fit, Look At, and Display settings, is the next
    /// part of the port's step 3.
    fn nav_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let orbit = div()
            .id("viewport-orbit")
            .role(Role::Button)
            .aria_label("Orbit")
            .debug_selector(|| "viewport-orbit".to_owned())
            .px(px(10.0))
            .py(px(4.0))
            .rounded(px(4.0))
            .bg(rgba(if self.orbit_tool {
                theme::SELECTION_BG
            } else {
                theme::WIDGET_BG
            }))
            .text_size(px(12.0))
            .cursor_pointer()
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_orbit(cx)))
            .child("Orbit");
        // The bar alone takes the mouse: its row, across the pane, leaves the rest to the view.
        div()
            .absolute()
            .bottom(px(12.0))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(
                div()
                    .id("viewport-nav")
                    .debug_selector(|| "viewport-nav".to_owned())
                    .occlude()
                    .p(px(4.0))
                    .rounded(px(6.0))
                    .bg(rgba(theme::BOTTOM_BAR_BG))
                    .border_1()
                    .border_color(rgba(theme::PANEL_BORDER))
                    .child(orbit),
            )
            .into_any_element()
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
        let (label, menu) = match open.of {
            MenuOf::Canvas => ("Viewport menu", canvas_menu(cx)),
            MenuOf::Cube => {
                let menu = cube_menu(self.viewport.perspective(), cx);
                (words::CUBE_MENU, menu)
            }
        };
        popover
            .open(true)
            .accessibility_label(label)
            .anchor(moved(open.at, [0.0, -POPOVER_GAP]))
            .child(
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
