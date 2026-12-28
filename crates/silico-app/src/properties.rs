//! The property panel's parts (docs/design/m5-ui/DESIGN.md, *Layout*: one right panel, four
//! jobs; its `.panel-title`, `.prop-head`, `.section`, `.prop`, `.hint-block`, `.err-card`,
//! `.selbox`, `.seg`, and `.dlg-footer` rules, and `renderRight`, `docProps`,
//! `featureProps`, and `renderDialog`): what [`crate::panes`] draws the selected feature's
//! properties, the document's, and the docked feature dialog (`crate::dialog`) with.
//!
//! Every text is a label, so the accessibility tree has it as it's drawn.

use eframe::egui::text::{LayoutJob, TextFormat, TextWrapping};
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontFamily, FontId, Label, Layout, Margin, Rect, Response,
    Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo, WidgetType, pos2, vec2,
};

use silico_core::document::FeatureId;

use crate::icons::{Icon, IconImage as _, IconSize};
use crate::modal::{self, Kind};
use crate::repair::Broken;
use crate::tab::Said;
use crate::theme;

/// The panel's padding at its sides (`--pad`).
fn pad() -> f32 {
    f32::from(theme::VIEW_PADDING)
}

/// Text in `size` points, monospace if `mono`, in `colour`.
pub(crate) fn format(size: f32, colour: Color32, mono: bool) -> TextFormat {
    TextFormat {
        font_id: FontId::new(
            size,
            if mono {
                FontFamily::Monospace
            } else {
                FontFamily::Proportional
            },
        ),
        color: colour,
        ..Default::default()
    }
}

/// `text` in the body's type (`--fs`), in `colour`.
pub(crate) fn body(text: &str, colour: Color32) -> LayoutJob {
    LayoutJob::single_section(text.to_owned(), format(theme::BODY_SIZE, colour, false))
}

/// `add`, in `rect`, from its left, centred on its height, in a child of `ui` of its own,
/// named by `salt` among `ui`'s: `ui`'s cursor stays where it is (the caller has allocated
/// `rect`'s place already).
fn within<R>(
    ui: &mut Ui,
    rect: Rect,
    salt: impl egui::AsIdSalt,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    let mut child = ui.new_child(
        UiBuilder::new()
            .id_salt(salt)
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    centring(&mut child, rect);
    add(&mut child)
}

/// `ui`, a row from left to right in `rect`, centring what it adds on `rect`'s height: egui
/// centres a row's widgets on its widgets' height (`interact_size.y`), not its own.
fn centring(ui: &mut Ui, rect: Rect) {
    ui.spacing_mut().interact_size.y = rect.height();
}

/// A field's place (`.field`: [`theme::FIELD_HEIGHT`] high) in `ui`'s row, from where the
/// row has got to, `width` wide, centred on the row's height: for `Ui::put`.
pub(crate) fn field_rect(ui: &Ui, width: f32) -> Rect {
    let row = ui.max_rect();
    Rect::from_min_size(
        pos2(
            ui.cursor().left(),
            row.center().y - theme::FIELD_HEIGHT / 2.0,
        ),
        vec2(width, theme::FIELD_HEIGHT),
    )
}

/// A label of `job`, cut short with an ellipsis where it doesn't fit its ui's width (its
/// cell's: `.prop .k` and `.prop .v`'s `text-overflow: ellipsis`), its whole text the
/// tooltip then (egui's own, once it's cut). A label lays its words out by its ui's wrap
/// mode, whatever its job's wrap says: so it's told to truncate.
fn truncated(ui: &mut Ui, job: LayoutJob) -> Response {
    ui.add(Label::new(job).selectable(false).truncate())
}

/// A side panel's title (`.panel-title`, the browser's and the property panel's): `icon`,
/// if it has one (a dialog's), and `text` in capitals, on a [`theme::TITLE_BAR_HEIGHT`]
/// row; and at its right, if `close` names one, a close button (`.panel-title .ab-btn`)
/// labelled so, its tooltip the command it does (a dialog's Cancel, the selection's Clear
/// selection) with its keys: whether it was clicked.
pub(crate) fn title(
    ui: &mut Ui,
    icon: Option<Icon>,
    text: &str,
    close: Option<(&str, crate::shortcuts::Command)>,
) -> bool {
    let button = close.map(|(label, command)| PanelButton {
        icon: Icon::Close,
        label,
        tip: format!("{} ({})", command.label(), command.keys_text(ui.ctx())),
    });
    title_with(ui, icon, text, button)
}

/// A button of a side panel's (`.ab-btn`, in `.panel-title` or the collapsed browser's
/// strip): its icon, what it's labelled, and its tooltip (`data-tip`).
pub(crate) struct PanelButton<'a> {
    pub icon: Icon,
    pub label: &'a str,
    pub tip: String,
}

/// A side panel's title, as [`title`] draws it, with `button`, if it has one, at its right:
/// whether that was clicked.
pub(crate) fn title_with(
    ui: &mut Ui,
    icon: Option<Icon>,
    text: &str,
    button: Option<PanelButton<'_>>,
) -> bool {
    let (rect, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), theme::TITLE_BAR_HEIGHT),
        Sense::hover(),
    );
    let inner = Rect::from_min_max(
        pos2(rect.left() + theme::BROWSER_TITLE_PADDING, rect.top()),
        pos2(
            rect.right() - theme::PANEL_TITLE_PADDING_RIGHT,
            rect.bottom(),
        ),
    );
    let mut clicked = false;
    let words = match button {
        Some(button) => {
            let side = theme::PANEL_TITLE_BUTTON_SIZE;
            let place = Rect::from_min_size(
                pos2(inner.right() - side, inner.center().y - side / 2.0),
                Vec2::splat(side),
            );
            clicked = within(ui, place, ("title-close", text), |ui| {
                panel_button(ui, side, &button)
            })
            .clicked();
            Rect::from_min_max(
                inner.min,
                pos2(place.left() - theme::PANEL_TITLE_GAP, inner.bottom()),
            )
        }
        None => inner,
    };
    within(ui, words, ("title", text), |ui| {
        ui.spacing_mut().item_spacing = vec2(theme::PANEL_TITLE_GAP, 0.0);
        if let Some(icon) = icon {
            ui.add(icon.image(IconSize::Small).tint(theme::TEXT_STRONG));
        }
        let shown = text.to_uppercase();
        let mut job = LayoutJob::single_section(
            shown.clone(),
            TextFormat {
                extra_letter_spacing: theme::CAPITALS_LETTER_SPACING,
                ..format(theme::HEADER_SIZE, theme::TEXT_STRONG, false)
            },
        );
        job.wrap = TextWrapping::truncate_at_width(ui.available_width());
        let galley = ui.painter().layout_job(job);
        let (rect, response) = ui.allocate_exact_size(galley.size(), Sense::hover());
        ui.painter().galley(rect.min, galley, theme::TEXT_STRONG);
        // A heading in the accessibility tree, not one more of the pane's labels.
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, &shown));
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_role(egui::accesskit::Role::Heading);
        });
    });
    clicked
}

/// A side panel's button (`.ab-btn`), `side` square: its icon in Gray.750, white on Gray.300
/// hovered, labelled as `button` says, its tooltip `button`'s (`data-tip`, `data-tipk`).
pub(crate) fn panel_button(ui: &mut Ui, side: f32, button: &PanelButton<'_>) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, button.label));
    let ink = if response.hovered() {
        ui.painter().rect_filled(
            rect,
            theme::SMALL_CORNER_RADIUS,
            theme::APP_BAR_BUTTON_HOVER_BG,
        );
        theme::TEXT_STRONG
    } else {
        theme::TEXT_DEFAULT
    };
    theme::focus_ring(
        ui,
        &response,
        rect,
        theme::SMALL_CORNER_RADIUS,
        StrokeKind::Outside,
    );
    button.icon.image(IconSize::Small).tint(ink).paint_at(
        ui,
        Rect::from_center_size(rect.center(), Vec2::splat(IconSize::Small.points())),
    );
    response.on_hover_text(button.tip.as_str())
}

/// The head (`.prop-head`): `icon` in its box, `title` over `sub`. Its title's line and its
/// sub-line's, each as wide as the head's words may be.
pub(crate) fn head(ui: &mut Ui, icon: Icon, title: &str, sub: LayoutJob) -> [Rect; 2] {
    let words = 2.0 * theme::BODY_LINE_HEIGHT;
    let (rect, _) = ui.allocate_exact_size(
        vec2(
            ui.available_width(),
            theme::PROPERTY_HEAD_PADDING_TOP + words + theme::PROPERTY_HEAD_PADDING_BOTTOM,
        ),
        Sense::hover(),
    );
    let middle = rect.top() + theme::PROPERTY_HEAD_PADDING_TOP + words / 2.0;
    let side = theme::PROPERTY_HEAD_ICON_SIDE;
    let boxed = Rect::from_min_size(
        pos2(rect.left() + pad(), middle - side / 2.0),
        Vec2::splat(side),
    );
    ui.painter().rect_filled(
        boxed,
        theme::SMALL_CORNER_RADIUS,
        theme::PROPERTY_HEAD_ICON_BG,
    );
    icon.image(IconSize::Small)
        .tint(theme::PROPERTY_HEAD_ICON)
        .paint_at(
            ui,
            Rect::from_center_size(boxed.center(), Vec2::splat(IconSize::Small.points())),
        );
    let left = boxed.right() + theme::PROPERTY_HEAD_GAP;
    let right = rect.right() - pad();
    let top = rect.top() + theme::PROPERTY_HEAD_PADDING_TOP;
    let line =
        |at: f32| Rect::from_min_max(pos2(left, at), pos2(right, at + theme::BODY_LINE_HEIGHT));
    // Painted, not labelled: the document's name is its tab's, and a feature's its Name
    // field's, so the accessibility tree has each once (a selection's head, which no other
    // widget says, is labelled by its caller, over the lines given back).
    let lines = [line(top), line(top + theme::BODY_LINE_HEIGHT)];
    for (line, mut job) in lines.into_iter().zip([
        LayoutJob::single_section(
            title.to_owned(),
            format(theme::TITLE_SIZE, theme::PROPERTY_HEAD_TITLE, false),
        ),
        sub,
    ]) {
        job.wrap = TextWrapping::truncate_at_width(line.width());
        let galley = ui.painter().layout_job(job);
        let at = pos2(line.left(), line.center().y - galley.size().y / 2.0);
        ui.painter().galley(at, galley, theme::PROPERTY_HEAD_TITLE);
    }
    lines
}

/// A section's header (`.section`): `text` in capitals, and the rule after it.
pub(crate) fn section(ui: &mut Ui, text: &str) {
    let (rect, _) = ui.allocate_exact_size(
        vec2(
            ui.available_width(),
            theme::PROPERTY_SECTION_PADDING_TOP
                + theme::BODY_LINE_HEIGHT
                + theme::PROPERTY_SECTION_PADDING_BOTTOM,
        ),
        Sense::hover(),
    );
    let top = rect.top() + theme::PROPERTY_SECTION_PADDING_TOP;
    let line = Rect::from_min_max(
        pos2(rect.left() + pad(), top),
        pos2(rect.right() - pad(), top + theme::BODY_LINE_HEIGHT),
    );
    let job = LayoutJob::single_section(
        text.to_uppercase(),
        TextFormat {
            extra_letter_spacing: theme::CAPITALS_LETTER_SPACING,
            ..format(
                theme::PROPERTY_SECTION_SIZE,
                theme::PROPERTY_SECTION_TEXT,
                false,
            )
        },
    );
    let words = within(ui, line, ("section", text), |ui| {
        ui.add(Label::new(job).selectable(false))
    })
    .rect;
    let from = words.right() + theme::PROPERTY_SECTION_GAP;
    if from < line.right() {
        ui.painter().hline(
            from..=line.right(),
            line.center().y,
            Stroke::new(theme::BORDER_WIDTH, theme::PROPERTY_SECTION_RULE),
        );
    }
}

/// A property's row (`.prop`): `key` in its column, and what `value` adds in the rest, given
/// the key's label's ID (an input's `labelled_by`).
pub(crate) fn row<R>(ui: &mut Ui, key: &str, value: impl FnOnce(&mut Ui, egui::Id) -> R) -> R {
    let (rect, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), theme::PROPERTY_ROW_HEIGHT),
        Sense::hover(),
    );
    let key_rect = Rect::from_min_size(
        pos2(rect.left() + pad(), rect.top()),
        vec2(theme::PROPERTY_KEY_WIDTH, rect.height()),
    );
    let value_rect = Rect::from_min_max(
        pos2(key_rect.right() + theme::PROPERTY_ROW_GAP, rect.top()),
        pos2(rect.right() - pad(), rect.bottom()),
    );
    let key_text = key;
    let key = within(ui, key_rect, ("property-key", key_text), |ui| {
        truncated(ui, body(key_text, theme::PROPERTY_KEY))
    });
    // An ID of the key's own, so a field's focus stays put as the rows above it change.
    within(ui, value_rect, ("property", key_text), |ui| {
        value(ui, key.id)
    })
}

/// A row whose value is `value`'s text, cut short where it doesn't fit.
pub(crate) fn text_row(ui: &mut Ui, key: &str, value: LayoutJob) {
    row(ui, key, |ui, _| truncated(ui, value));
}

/// A row whose value is `value` in the monospace type (`.prop .v .mono`), cut short where it
/// doesn't fit, its whole its tooltip; and at the value's right (`.prop .v .copy`, `margin-
/// left: auto`, [`theme::PROPERTY_COPY_GAP`] after the text) the copy icon, Gray.550, white
/// hovered, a button labelled Copy, which puts `value` on the clipboard as it's written.
pub(crate) fn copy_row(ui: &mut Ui, key: &str, value: &str) {
    row(ui, key, |ui, _| {
        let whole = ui.max_rect();
        let side = IconSize::Small.points();
        let button = Rect::from_center_size(
            pos2(whole.right() - side / 2.0, whole.center().y),
            Vec2::splat(side),
        );
        let job = LayoutJob::single_section(
            value.to_owned(),
            format(theme::MONOSPACE_SIZE, theme::PROPERTY_VALUE, true),
        );
        // A label lays its words out in the width its ui has left, whatever its job's wrap
        // says: the ui is left the room before the icon and its gap, and no more.
        let room = whole.width() - side - theme::PROPERTY_COPY_GAP;
        ui.set_max_width(room.max(0.0));
        // Its whole value its one tooltip, cut or not (the prototype's `title`): egui's own,
        // shown once it's cut, would be a second.
        ui.add(
            Label::new(job)
                .selectable(false)
                .truncate()
                .show_tooltip_when_elided(false),
        )
        .on_hover_text(value);
        let response = ui.interact(button, ui.id().with("copy"), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Copy"));
        let ink = if response.hovered() {
            theme::TEXT_STRONG
        } else {
            theme::TEXT_SUBDUED
        };
        Icon::Copy
            .image(IconSize::Small)
            .tint(ink)
            .paint_at(ui, button);
        if response
            .on_hover_text("Copy, as an agent would write it")
            .clicked()
        {
            ui.ctx().copy_text(value.to_owned());
        }
    });
}

/// A row whose value is a link (`.link`): `text` in `--info`, white and underlined hovered,
/// cut short where it doesn't fit, labelled `text` as a link. Whether it was clicked.
pub(crate) fn link_row(ui: &mut Ui, key: &str, text: &str) -> bool {
    link_row_then(ui, key, text, None)
}

/// [`link_row`], with `after`, if given, in the value's own words after the link, the flex
/// gap from it (the prototype's `<span class="link">Bracket profile</span> · 1 region`),
/// cut short where it doesn't fit.
pub(crate) fn link_row_then(ui: &mut Ui, key: &str, text: &str, after: Option<&str>) -> bool {
    row(ui, key, |ui, _| {
        let room = ui.available_width();
        let laid = |ink: Color32, underline: Stroke| {
            let mut job = LayoutJob::single_section(
                text.to_owned(),
                TextFormat {
                    underline,
                    ..format(theme::BODY_SIZE, ink, false)
                },
            );
            job.wrap = TextWrapping::truncate_at_width(room);
            job
        };
        let size = ui
            .painter()
            .layout_job(laid(theme::INFO, Stroke::NONE))
            .size();
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Link, true, text));
        let job = if response.hovered() {
            laid(
                theme::TEXT_STRONG,
                Stroke::new(theme::BORDER_WIDTH, theme::TEXT_STRONG),
            )
        } else {
            laid(theme::INFO, Stroke::NONE)
        };
        let galley = ui.painter().layout_job(job);
        ui.painter().galley(
            pos2(rect.left(), rect.center().y - galley.size().y / 2.0),
            galley,
            theme::INFO,
        );
        let clicked = response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked();
        if let Some(after) = after {
            // `.prop .v`'s flex gap after the link; the words' own leading space a flex
            // item's, which it drops.
            ui.add_space(theme::PROPERTY_VALUE_GAP);
            truncated(ui, body(after, theme::PROPERTY_VALUE));
        }
        clicked
    })
}

/// A row of buttons under a view's rows (`selectionProps`' `display: flex; gap: 6px;
/// padding: 10px var(--pad); flex-wrap: wrap`): each as a modal paints it, in a line until
/// the next doesn't fit, [`theme::PROPERTY_BUTTONS_GAP`] apart each way. Which was clicked,
/// if one was (an off one never is).
pub(crate) fn buttons(ui: &mut Ui, buttons: &[modal::Button<'_>]) -> Option<usize> {
    buttons_off(ui, buttons, &[])
}

/// [`buttons`], each off one with its reason in `off` at its place, if it has one, as a
/// menu's off item gives it ([`crate::menu`]): its description in the accessibility tree,
/// and its tooltip.
pub(crate) fn buttons_off(
    ui: &mut Ui,
    buttons: &[modal::Button<'_>],
    off: &[Option<&str>],
) -> Option<usize> {
    if buttons.is_empty() {
        return None;
    }
    let widths: Vec<f32> = buttons
        .iter()
        .map(|button| modal::natural_width(ui, button))
        .collect();
    let outer = ui.available_width();
    let (places, height) = wrapped(
        &widths,
        (outer - 2.0 * pad()).max(0.0),
        theme::PROPERTY_BUTTONS_GAP,
    );
    let (whole, _) = ui.allocate_exact_size(
        vec2(outer, height + 2.0 * theme::PROPERTY_BUTTONS_PADDING),
        Sense::hover(),
    );
    let origin = whole.min.to_vec2() + vec2(pad(), theme::PROPERTY_BUTTONS_PADDING);
    // Painted in a child of their own, so the row's cursor stays under its padding.
    let salt = ("buttons", buttons.first().map(|button| button.text));
    let mut row = ui.new_child(UiBuilder::new().id_salt(salt).max_rect(whole));
    let mut clicked = None;
    for (at, (button, place)) in buttons.iter().zip(places).enumerate() {
        let mut response = modal::paint(&mut row, place.translate(origin), button);
        if let Some(reason) = off.get(at).copied().flatten().filter(|_| !button.enabled) {
            row.ctx().accesskit_node_builder(response.id, |node| {
                node.set_description(reason.to_owned());
            });
            response = response.on_disabled_hover_text(reason);
        }
        if response.clicked() {
            clicked = Some(at);
        }
    }
    clicked
}

/// Where buttons `widths` wide go as `flex-wrap` places them in a box `width` wide, `gap`
/// apart each way, from the box's top left: each in a line until the next doesn't fit.
/// Each one's place, and the height they take.
fn wrapped(widths: &[f32], width: f32, gap: f32) -> (Vec<Rect>, f32) {
    let (mut x, mut y) = (0.0f32, 0.0f32);
    let mut places = Vec::with_capacity(widths.len());
    for &wide in widths {
        if x > 0.0 && x + wide > width {
            x = 0.0;
            y += theme::BUTTON_HEIGHT + gap;
        }
        places.push(Rect::from_min_size(
            pos2(x, y),
            vec2(wide, theme::BUTTON_HEIGHT),
        ));
        x += wide + gap;
    }
    (places, y + theme::BUTTON_HEIGHT)
}

/// A length's nanometres in a millimetre, the steps the core gives a length in.
pub(crate) const NM_PER_MM: i128 = 10_i128.pow(silico_core::document::LENGTH_DECIMALS);

/// `steps` of a quantity a unit of which is `per` steps (a length's nanometres a mm, an
/// area's millionths a mm², an angle's nanodegrees a degree), as the prototype's `fmtF`
/// writes a measure (app.js: `toLocaleString('en-US', {minimumFractionDigits: 2,
/// maximumFractionDigits: 2})`): to exactly two decimals, rounded half away from zero as
/// `Intl.NumberFormat` rounds, its whole part grouped by threes with commas, `-` only
/// before what doesn't round to 0. Worked from the core's exact steps, never a float, so
/// it's the value the core gives, rounded once.
pub(crate) fn fixed(steps: i128, per: i128) -> String {
    written(steps, per, true)
}

/// [`fixed`], but as the prototype's `fmt` writes a value (`minimumFractionDigits: 0`):
/// at most two decimals, none of them a trailing 0.
pub(crate) fn trimmed(steps: i128, per: i128) -> String {
    written(steps, per, false)
}

/// [`fixed`] if `both` decimals are always written, else [`trimmed`].
fn written(steps: i128, per: i128, both: bool) -> String {
    let step = (per / 100).max(1);
    let (whole, rest) = (steps / step, steps % step);
    let hundredths = if 2 * rest.abs() >= step {
        whole + steps.signum()
    } else {
        whole
    };
    let sign = if hundredths < 0 { "-" } else { "" };
    let magnitude = hundredths.unsigned_abs();
    let units = grouped(magnitude / 100);
    match (both, magnitude % 100) {
        (true, part) => format!("{sign}{units}.{part:02}"),
        (false, 0) => format!("{sign}{units}"),
        (false, part) if part.is_multiple_of(10) => format!("{sign}{units}.{}", part / 10),
        (false, part) => format!("{sign}{units}.{part:02}"),
    }
}

/// `units`' digits, grouped by threes from the right with commas (`en-US`'s grouping).
fn grouped(units: u128) -> String {
    let digits = units.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// A direction (a normal, an axis) as the prototype writes one (`(${normal.join(', ')})`):
/// each component exactly, as JavaScript writes a number ([`script_number`]).
pub(crate) fn direction(direction: [f64; 3]) -> String {
    let [x, y, z] = direction.map(script_number);
    format!("({x}, {y}, {z})")
}

/// `value` as JavaScript's `Number.prototype.toString` writes it: the shortest decimal that
/// reads back as it, in an exponent's form where JavaScript uses one (under 1e-6 or from
/// 1e21 on, its exponent signed: `6.123233995736766e-17`, `1e+21`), never rounded further;
/// `-0` written `0`. Kernel noise in a unit vector stays readable, and exact.
fn script_number(value: f64) -> String {
    let value = if value == 0.0 { 0.0 } else { value };
    let magnitude = value.abs();
    if magnitude == 0.0 || (1e-6..1e21).contains(&magnitude) {
        return format!("{value}");
    }
    // Rust's `{:e}` is the same shortest digits, its exponent unsigned when it's positive.
    let written = format!("{value:e}");
    match written.split_once('e') {
        Some((digits, power)) if !power.starts_with('-') => format!("{digits}e+{power}"),
        _ => written,
    }
}

/// A row of a modal's list (`.prop` with `padding: 0`, as the prototype's "What changed on
/// disk" lists them): `key` in its column, in `key_colour` (the property key's, or the info tone
/// for a feature another program changed), and `value` in the rest, each cut short where
/// it doesn't fit; `list`, naming the list among the modal's, and `at`, its place among
/// the list's rows, naming it.
pub(crate) fn list_row(
    ui: &mut Ui,
    (list, at): (&str, usize),
    key: &str,
    key_colour: Color32,
    value: &str,
) {
    let (rect, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), theme::PROPERTY_ROW_HEIGHT),
        Sense::hover(),
    );
    let key_rect = Rect::from_min_size(
        rect.left_top(),
        vec2(theme::PROPERTY_KEY_WIDTH, rect.height()),
    );
    let value_rect = Rect::from_min_max(
        pos2(key_rect.right() + theme::PROPERTY_ROW_GAP, rect.top()),
        rect.right_bottom(),
    );
    within(ui, key_rect, ("list-key", list, at), |ui| {
        truncated(ui, body(key, key_colour))
    });
    within(ui, value_rect, ("list-value", list, at), |ui| {
        truncated(ui, body(value, theme::PROPERTY_VALUE))
    });
}

/// A hint (`.hint-block`): each of `parts` in turn, the emphasised ones Gray.800.
pub(crate) fn hint(ui: &mut Ui, parts: &[(&str, bool)]) {
    hint_at(
        ui,
        parts,
        Margin {
            left: theme::VIEW_PADDING,
            right: theme::VIEW_PADDING,
            top: theme::HINT_MARGIN as i8,
            bottom: theme::HINT_MARGIN as i8,
        },
    );
}

/// [`hint`], `margin` around it: a modal's (`margin: 12px 0 0`), or a panel's.
pub(crate) fn hint_at(ui: &mut Ui, parts: &[(&str, bool)], margin: Margin) {
    let mut job = LayoutJob::default();
    for (text, strong) in parts {
        let colour = if *strong {
            theme::HINT_STRONG
        } else {
            theme::HINT_TEXT
        };
        job.append(
            text,
            0.0,
            TextFormat {
                line_height: Some(theme::BODY_LINE_HEIGHT),
                ..format(theme::HEADER_SIZE, colour, false)
            },
        );
    }
    egui::Frame::new()
        .fill(theme::HINT_BG)
        .corner_radius(CornerRadius::same(theme::NORMAL_CORNER_RADIUS))
        .inner_margin(theme::HINT_PADDING)
        .outer_margin(margin)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(Label::new(job).wrap().selectable(false));
        });
}

/// The card saying another program changed the selected feature (`featureProps`'
/// `.err-card.info`): its head, the reload glyph and "Changed on disk"; what changed, `text`;
/// and Mark as seen (`.btn-ghost`), which takes its mark away. Whether that was clicked.
pub(crate) fn outside_card(ui: &mut Ui, text: &str) -> bool {
    let words = |text: &str, colour| {
        let mut job = LayoutJob::single_section(
            text.to_owned(),
            TextFormat {
                line_height: Some(theme::BODY_LINE_HEIGHT),
                ..format(theme::BODY_SIZE, colour, false)
            },
        );
        job.wrap.max_width = f32::INFINITY;
        job
    };
    let mut seen = false;
    egui::Frame::new()
        .fill(theme::OUTSIDE_CARD_BG)
        .stroke(Stroke::new(theme::BORDER_WIDTH, theme::OUTSIDE_CARD_BORDER))
        .corner_radius(CornerRadius::same(theme::NORMAL_CORNER_RADIUS))
        .outer_margin(Margin {
            left: theme::VIEW_PADDING,
            right: theme::VIEW_PADDING,
            top: theme::ERROR_CARD_MARGIN as i8,
            bottom: theme::ERROR_CARD_MARGIN as i8,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            egui::Frame::new()
                .inner_margin(theme::ERROR_CARD_HEAD_PADDING)
                .show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing = vec2(theme::ERROR_CARD_GAP, 0.0);
                        let side = IconSize::Small.points();
                        let (at, _) = ui.allocate_exact_size(
                            vec2(side, theme::BODY_LINE_HEIGHT),
                            Sense::hover(),
                        );
                        Icon::Rebuild
                            .image(IconSize::Small)
                            .tint(theme::OUTSIDE_CARD_HEAD)
                            .paint_at(ui, Rect::from_min_size(at.min, Vec2::splat(side)));
                        ui.add(
                            Label::new(words("Changed on disk", theme::TEXT_STRONG))
                                .selectable(false),
                        );
                    });
                });
            egui::Frame::new()
                .inner_margin(theme::ERROR_CARD_BODY_PADDING)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(
                        Label::new(words(text, theme::OUTSIDE_CARD_TEXT))
                            .wrap()
                            .selectable(false),
                    );
                    // `.ec-body p { margin: 0 0 6px }`, then the actions.
                    ui.add_space(theme::ERROR_CARD_FIX_GAP);
                    let button = modal::Button::new("Mark as seen", Kind::Ghost);
                    let (at, _) = ui.allocate_exact_size(
                        vec2(modal::natural_width(ui, &button), theme::BUTTON_HEIGHT),
                        Sense::hover(),
                    );
                    seen = modal::paint(ui, at, &button).clicked();
                });
        });
    seen
}

/// What an error card offers beside Copy as JSON (app.js's `errCard` and its `noEdit` and
/// `noShow`): Edit, if it's offered, and whether the feature's dialog can open now; Edit
/// Sketch, if it's offered (an error at a field naming one of its feature's sketches, a
/// loft's `sections.N`, a sweep's `path`: Fable's ruling on LO-18, 2026-12-19), and whether
/// sketch mode can open now; and Show in timeline.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Offer {
    pub edit: Option<bool>,
    pub sketch: Option<bool>,
    pub show: bool,
}

/// What an error card's button asked: the feature's dialog opened (Edit), or the feature
/// selected and the timeline scrolled to it (Show in timeline); a broken reference's
/// candidate written in its place (Use), or the broken name dropped (Remove the edge).
/// Copy as JSON is done where it's clicked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CardAct {
    /// Sketch mode's card's Make it driven, for the dimension named.
    MakeDriven(silico_core::document::ElementId),
    Edit(FeatureId),
    /// Edit Sketch of the sketch the field (the second) of the feature (the first) names:
    /// an error's feature and parameter ([`Tab::sketch_named`](crate::tab::Tab::sketch_named)).
    EditSketch(FeatureId, String),
    Show(FeatureId),
    Use {
        broken: Broken,
        candidate: String,
    },
    Remove(Broken),
}

/// What a broken reference's card offers to mend it (flow 6b): its candidates, each with
/// Use, and Remove the edge, on, or off and why; and the candidate the canvas's pointer is
/// over, if it's one, its row marked as a hover marks it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Repair {
    pub broken: Broken,
    pub remove: Result<(), String>,
    pub marked: Option<String>,
}

/// What a card's drawing gave: what its buttons asked, and the candidate whose row the
/// pointer is over, which the canvas lights.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CardOut {
    pub asked: Option<CardAct>,
    pub hovered: Option<String>,
}

/// The cards a dialog shows (its feature's error, a refusal), each with the name of the
/// feature it names and what it offers to mend a broken reference; and what they gave.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Cards {
    pub said: Vec<(Said, Option<String>, Option<Repair>)>,
    pub out: CardOut,
}

impl CardOut {
    /// `other`'s, after this one's: the first asked, and the first hovered.
    pub(crate) fn or(self, other: CardOut) -> CardOut {
        CardOut {
            asked: self.asked.or(other.asked),
            hovered: self.hovered.or(other.hovered),
        }
    }
}

/// The card's colours: an error's, or a warning's (`.err-card.warn`).
struct CardLook {
    fill: Color32,
    border: Color32,
    head: Color32,
    words: Color32,
    icon: Icon,
}

impl CardLook {
    fn of(warning: bool) -> Self {
        if warning {
            CardLook {
                fill: theme::WARNING_CARD_BG,
                border: theme::WARNING_CARD_BORDER,
                head: theme::WARNING_CARD_HEAD,
                words: theme::WARNING_CARD_BODY_TEXT,
                icon: Icon::Warn,
            }
        } else {
            CardLook {
                fill: theme::ERROR_CARD_BG,
                border: theme::ERROR_CARD_BORDER,
                head: theme::ERROR_CARD_HEAD,
                words: theme::ERROR_CARD_BODY_TEXT,
                icon: Icon::Error,
            }
        }
    }
}

/// An error card (`.err-card`; app.js's `errCard`; DESIGN.md, *Errors carry the agent's
/// words*), a warning's in its own colours if `said` is a warning's: its icon, its title
/// (`.ec-head .t`, [`card_title`]), and its code at the head's right (`.ec-code`); under
/// them the core's message (`.ec-body p`) where the title isn't it, its cause, its Feature
/// (`name`, if the timeline lists it, then its ID), Elements (each a chip, and how many in
/// all past those listed), and Parameter rows (`.ec-kv`), its suggestion after an arrow
/// (`.ec-fix`), the names it offers in place of a broken one, and its buttons
/// (`.ec-actions`): Edit and Show in timeline as `offer` offers them, and Copy as JSON, the
/// core's error as an agent gets it. Each part only where `said` has it: a refusal said in
/// words alone is its message and suggestion. What a button asked, if one was.
///
/// A broken reference's card, given `repair`, offers each candidate's Use and Remove the
/// edge (flow 6b), and says which candidate's row the pointer is over. Each candidate's
/// why is the core's ranking of it, in words ([`worded`]).
pub(crate) fn card(ui: &mut Ui, said: &Said, name: Option<&str>, offer: Offer) -> Option<CardAct> {
    repair_card(ui, said, name, offer, None).asked
}

/// [`card`], mending a broken reference as `repair` offers, if it's given.
pub(crate) fn repair_card(
    ui: &mut Ui,
    said: &Said,
    name: Option<&str>,
    offer: Offer,
    repair: Option<&Repair>,
) -> CardOut {
    card_with(ui, said, name, offer, repair.map(Mend::Repair))
}

/// Sketch mode's card ([`card`]), with the prototype's Make it driven (sketch.js's
/// `skMakeDriven`, `.btn-secondary`) first among its buttons if `driven` offers it: on for
/// the dimension it names, its tooltip saying which and what driven does; off, saying why.
pub(crate) fn driven_card(
    ui: &mut Ui,
    said: &Said,
    name: Option<&str>,
    offer: Offer,
    driven: Option<&crate::sketch::MakeDriven>,
) -> Option<CardAct> {
    card_with(ui, said, name, offer, driven.map(Mend::Driven)).asked
}

/// [`repair_card`], or [`driven_card`].
fn card_with(
    ui: &mut Ui,
    said: &Said,
    name: Option<&str>,
    offer: Offer,
    mend: Option<Mend<'_>>,
) -> CardOut {
    let look = CardLook::of(said.warning);
    let (title, message) = card_title(said, name);
    let mut asked = CardOut::default();
    egui::Frame::new()
        .fill(look.fill)
        .stroke(Stroke::new(theme::BORDER_WIDTH, look.border))
        .corner_radius(CornerRadius::same(theme::NORMAL_CORNER_RADIUS))
        .outer_margin(Margin {
            left: theme::VIEW_PADDING,
            right: theme::VIEW_PADDING,
            top: theme::ERROR_CARD_MARGIN as i8,
            bottom: theme::ERROR_CARD_MARGIN as i8,
        })
        .show(ui, |ui| {
            // `overflow: hidden`: the card as wide as its place, whatever it holds; what's
            // wider than its inside (an Edit with a long name, a long element's chip) cut
            // off at its border. Drawn in a child whose width alone the card takes.
            let inside = ui.max_rect();
            let width = ui.available_width();
            let mut content = ui.new_child(UiBuilder::new().max_rect(inside));
            content.shrink_clip_rect(Rect::from_x_y_ranges(
                inside.x_range(),
                ui.clip_rect().y_range(),
            ));
            content.set_width(width);
            content.spacing_mut().item_spacing = Vec2::ZERO;
            egui::Frame::new()
                .inner_margin(theme::ERROR_CARD_HEAD_PADDING)
                .show(&mut content, |ui| {
                    ui.set_width(ui.available_width());
                    card_head(ui, said, title, &look);
                });
            egui::Frame::new()
                .inner_margin(theme::ERROR_CARD_BODY_PADDING)
                .show(&mut content, |ui| {
                    ui.set_width(ui.available_width());
                    asked = card_body(ui, said, message, name, offer, &look, mend);
                });
            let used = content.min_rect();
            ui.advance_cursor_after_rect(Rect::from_min_size(used.min, vec2(width, used.height())));
        });
    asked
}

/// An error card's Edit Sketch, for what `said` says of the feature `id`: offered where
/// the error's field names one of the feature's sketches
/// ([`Tab::sketch_named`](crate::tab::Tab::sketch_named): a loft's `sections.N`, a sweep's
/// `sketch` or `path`, a pad's `sketch`), on if sketch mode can open now; never in a
/// document the gate refused, where a field's place among the sketches isn't sure.
pub(crate) fn sketch_offer(tab: &crate::tab::Tab, id: &FeatureId, said: &Said) -> Option<bool> {
    said.parameter()
        .and_then(|parameter| tab.sketch_named(id, parameter))
        .map(|_| tab.can_sketch())
}

/// A card for each of `listed`, of `tab`'s document (`errCard(p)`, as `docProps` and the
/// `whatswrong` modal list them): each by the name of the feature it names, with Edit
/// (enabled where its dialog can open now), Edit Sketch where the error's field names one
/// of that feature's sketches (enabled where sketch mode can open now), and Show in
/// timeline where the timeline lists that feature, a broken reference's candidates and
/// Remove the edge ([`Tab::repair`](crate::tab::Tab::repair)), and Copy as JSON; each
/// card's widgets under `salt` and its place. What a card's button asked, if one was, and
/// the candidate hovered.
pub(crate) fn document_cards(
    ui: &mut Ui,
    tab: &crate::tab::Tab,
    listed: &[Said],
    salt: &str,
) -> CardOut {
    let mut out = CardOut::default();
    for (place, said) in listed.iter().enumerate() {
        let entry = said.feature().and_then(|id| tab.entry(id));
        let offer = Offer {
            edit: Some(entry.is_some_and(|entry| tab.can_edit(&entry.id))),
            sketch: entry.and_then(|entry| sketch_offer(tab, &entry.id, said)),
            show: entry.is_some(),
        };
        let name = entry.map(|entry| entry.name.as_str());
        let repair = tab.repair(said);
        let card = ui
            .push_id((salt, place), |ui| {
                repair_card(ui, said, name, offer, repair.as_ref())
            })
            .inner;
        out = out.or(card);
    }
    out
}

/// `text` in the body's type on a line of the body's, in `colour`, unwrapped (a label
/// wraps it).
fn card_words(text: &str, colour: Color32) -> LayoutJob {
    let mut job = LayoutJob::single_section(
        text.to_owned(),
        TextFormat {
            line_height: Some(theme::BODY_LINE_HEIGHT),
            ..format(theme::BODY_SIZE, colour, false)
        },
    );
    job.wrap.max_width = f32::INFINITY;
    job
}

/// A card's title (`.ec-head .t`, the prototype's `pr.title`): the name of the feature
/// `said` names (`name`, if the timeline lists it, else its ID, as the Feature row falls
/// back), its message below it in the body. The core gives no title, so a card that names
/// no feature (the gate's own problems, a selection's refusal) keeps the core's message
/// here, and its body doesn't say it again. The title, and the message for the body if
/// the title isn't it.
fn card_title<'a>(said: &'a Said, name: Option<&'a str>) -> (&'a str, Option<&'a str>) {
    match said.feature() {
        Some(id) => (name.unwrap_or(id), Some(&said.message)),
        None => (&said.message, None),
    }
}

/// The head (`.ec-head`, `align-items: flex-start`): the icon at the top of the first line,
/// `title` in white beside it (`.t { flex: 1 }`), wrapped short of the code chip at the
/// head's right (`white-space: nowrap`).
fn card_head(ui: &mut Ui, said: &Said, title: &str, look: &CardLook) {
    let width = ui.available_width();
    let side = IconSize::Small.points();
    let code = said.code().map(|code| {
        ui.painter().layout_no_wrap(
            code.to_owned(),
            FontId::monospace(theme::ERROR_CARD_CODE_SIZE),
            theme::ERROR_CARD_ACCENT,
        )
    });
    let chip_width = code
        .as_ref()
        .map(|code| code.size().x + 2.0 * theme::ERROR_CARD_CODE_PADDING);
    let room = chip_width.map_or(0.0, |chip| chip + theme::ERROR_CARD_GAP);
    let mut job = card_words(title, theme::TEXT_STRONG);
    job.wrap.max_width = (width - side - theme::ERROR_CARD_GAP - room).max(1.0);
    let galley = ui.painter().layout_job(job);
    let (rect, _) = ui.allocate_exact_size(
        vec2(width, galley.size().y.max(theme::BODY_LINE_HEIGHT)),
        Sense::hover(),
    );
    look.icon
        .image(IconSize::Small)
        .tint(look.head)
        .paint_at(ui, Rect::from_min_size(rect.min, Vec2::splat(side)));
    modal::label_at(
        ui,
        pos2(rect.left() + side + theme::ERROR_CARD_GAP, rect.top()),
        galley,
    );
    if let (Some(code), Some(chip_width)) = (code, chip_width) {
        let chip = Rect::from_min_size(
            pos2(rect.right() - chip_width, rect.top()),
            vec2(chip_width, theme::BODY_LINE_HEIGHT),
        );
        ui.painter().rect_filled(
            chip,
            theme::ERROR_CARD_CODE_CORNER_RADIUS,
            theme::ERROR_CARD_CODE_BG,
        );
        let text = code.text().to_owned();
        ui.painter().galley(
            pos2(
                chip.left() + theme::ERROR_CARD_CODE_PADDING,
                chip.center().y - code.size().y / 2.0,
            ),
            code,
            theme::ERROR_CARD_ACCENT,
        );
        let response = ui.interact(chip, ui.id().with("error-code"), Sense::hover());
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &text));
        response.on_hover_text("The error's code, as agents receive it");
    }
}

/// The body (`.ec-body`): what [`card`] says under its head, the core's `message` first
/// (`.ec-body p`) unless the head says it, and what its buttons asked.
fn card_body(
    ui: &mut Ui,
    said: &Said,
    message: Option<&str>,
    name: Option<&str>,
    offer: Offer,
    look: &CardLook,
    mend: Option<Mend<'_>>,
) -> CardOut {
    for paragraph in message.into_iter().chain(said.cause.as_deref()) {
        ui.add(
            Label::new(card_words(paragraph, look.words))
                .wrap()
                .selectable(false),
        );
        ui.add_space(theme::ERROR_CARD_PARAGRAPH_MARGIN);
    }
    let rows = card_rows(said, name);
    if !rows.is_empty() {
        card_grid(ui, &rows, look);
        ui.add_space(theme::ERROR_CARD_ROWS_MARGIN);
    }
    if let Some(suggestion) = &said.suggestion {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = vec2(theme::ERROR_CARD_FIX_GAP, 0.0);
            ui.add(Label::new(card_words("→", theme::ERROR_CARD_ACCENT)).selectable(false));
            ui.add(
                Label::new(card_words(suggestion, theme::TEXT_STRONG))
                    .wrap()
                    .selectable(false),
            );
        });
        ui.add_space(theme::ERROR_CARD_FIX_MARGIN);
    }
    let repair = match mend {
        Some(Mend::Repair(repair)) => Some(repair),
        _ => None,
    };
    let mut out = candidates(ui, said.candidates(), said.ranking(), repair);
    out.asked = card_buttons(ui, said, name, offer, mend).or(out.asked);
    out
}

/// A row of the card's (`.ec-kv`): its key, what it says in the accessibility tree
/// ("Elements: Edge3, Edge5 (the first 2 of 5)"), and its value.
struct CardRow {
    key: &'static str,
    said: String,
    value: RowValue,
}

/// A row's value as it's drawn.
enum RowValue {
    /// The feature's name, if the timeline lists it, then its ID in the monospace font.
    Feature { name: Option<String>, id: String },
    /// Each element named, a chip each, then, if more are at fault than are named, how many
    /// in all.
    Elements {
        names: Vec<String>,
        more: Option<String>,
    },
    /// Words.
    Words(String),
}

/// The rows `said` has: its Feature (by `name` if the timeline lists it), its Elements,
/// and its Parameter, in the prototype's order.
fn card_rows(said: &Said, name: Option<&str>) -> Vec<CardRow> {
    let mut rows = Vec::new();
    if let Some(id) = said.feature() {
        rows.push(CardRow {
            key: "Feature",
            said: match name {
                Some(name) => format!("Feature: {name} {id}"),
                None => format!("Feature: {id}"),
            },
            value: RowValue::Feature {
                name: name.map(str::to_owned),
                id: id.to_owned(),
            },
        });
    }
    if let Some(line) = said.elements_line() {
        let named = said.elements.len() as u64;
        rows.push(CardRow {
            key: "Elements",
            said: line,
            value: RowValue::Elements {
                names: said.elements.clone(),
                more: (said.elements_total > named)
                    .then(|| format!("the first {named} of {}", said.elements_total)),
            },
        });
    }
    if let Some(parameter) = said.parameter() {
        rows.push(CardRow {
            key: "Parameter",
            said: format!("Parameter: {parameter}"),
            value: RowValue::Words(parameter.to_owned()),
        });
    }
    rows
}

/// An element's name as its chip shows it: whole up to
/// [`theme::ERROR_CARD_CHIP_LONGEST`] characters, else its first
/// [`theme::ERROR_CARD_CHIP_KEPT`] and an ellipsis (app.js's `e.slice(0, 32) + '…'`).
pub(crate) fn chip_text(name: &str) -> String {
    if name.chars().count() > theme::ERROR_CARD_CHIP_LONGEST {
        let kept: String = name.chars().take(theme::ERROR_CARD_CHIP_KEPT).collect();
        format!("{kept}…")
    } else {
        name.to_owned()
    }
}

/// The rows' grid (`.ec-kv`, `grid-template-columns: auto 1fr`): each key in the accent,
/// in a column as wide as the widest, and its value after the gap, the rows 2 apart; each
/// row one label in the accessibility tree, saying its key and its value.
fn card_grid(ui: &mut Ui, rows: &[CardRow], look: &CardLook) {
    let small = |text: &str, colour: Color32| {
        LayoutJob::single_section(
            text.to_owned(),
            TextFormat {
                line_height: Some(theme::BODY_LINE_HEIGHT),
                ..format(theme::ERROR_CARD_ROW_SIZE, colour, false)
            },
        )
    };
    let keys: Vec<_> = rows
        .iter()
        .map(|row| {
            ui.painter()
                .layout_job(small(row.key, theme::ERROR_CARD_ACCENT))
        })
        .collect();
    let column = keys.iter().map(|key| key.size().x).fold(0.0, f32::max);
    let width = ui.available_width();
    let value_left = column + theme::ERROR_CARD_ROW_GAP;
    let value_width = (width - value_left).max(1.0);
    for (at, (row, key)) in rows.iter().zip(keys).enumerate() {
        if at > 0 {
            ui.add_space(theme::ERROR_CARD_ROW_SPACING);
        }
        let painter = ui.painter().clone();
        let place = ui.cursor().min;
        let height = match &row.value {
            RowValue::Feature { name, id } => {
                let mut job = LayoutJob::default();
                if let Some(name) = name {
                    job.append(
                        &format!("{name} "),
                        0.0,
                        TextFormat {
                            line_height: Some(theme::BODY_LINE_HEIGHT),
                            ..format(theme::ERROR_CARD_ROW_SIZE, look.words, false)
                        },
                    );
                }
                job.append(
                    id,
                    0.0,
                    TextFormat {
                        line_height: Some(theme::BODY_LINE_HEIGHT),
                        ..format(
                            theme::MONOSPACE_SIZE,
                            look.words.gamma_multiply(theme::ERROR_CARD_ID_OPACITY),
                            true,
                        )
                    },
                );
                job.wrap.max_width = value_width;
                let galley = painter.layout_job(job);
                let height = galley.size().y;
                painter.galley(place + vec2(value_left, 0.0), galley, look.words);
                height
            }
            RowValue::Words(words) => {
                let mut job = small(words, look.words);
                job.wrap.max_width = value_width;
                let galley = painter.layout_job(job);
                let height = galley.size().y;
                painter.galley(place + vec2(value_left, 0.0), galley, look.words);
                height
            }
            RowValue::Elements { names, more } => element_chips(
                ui,
                place + vec2(value_left, 0.0),
                value_width,
                names,
                more.as_deref(),
                look,
            ),
        };
        let height = height.max(theme::BODY_LINE_HEIGHT);
        painter.galley(place, key, theme::ERROR_CARD_ACCENT);
        let (_, response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &row.said));
    }
}

/// The Elements row's value, from `at`, `width` wide: each of `names` a chip (`.el-chip`),
/// a space apart, wrapping as words do, then `more` in the row's words at the ID's opacity.
/// Its height.
fn element_chips(
    ui: &Ui,
    at: egui::Pos2,
    width: f32,
    names: &[String],
    more: Option<&str>,
    look: &CardLook,
) -> f32 {
    let painter = ui.painter();
    let line = theme::BODY_LINE_HEIGHT;
    let space = painter
        .layout_no_wrap(
            " ".to_owned(),
            FontId::proportional(theme::ERROR_CARD_ROW_SIZE),
            look.words,
        )
        .size()
        .x;
    let (mut x, mut y) = (0.0f32, 0.0f32);
    let mut place = |item: f32| {
        if x > 0.0 && x + item > width {
            x = 0.0;
            y += line;
        }
        let left = x;
        x += item + space;
        pos2(at.x + left, at.y + y)
    };
    for name in names {
        let galley = painter.layout_no_wrap(
            chip_text(name),
            FontId::monospace(theme::ERROR_CARD_CHIP_SIZE),
            theme::ERROR_CARD_CHIP_TEXT,
        );
        let size = vec2(
            galley.size().x + 2.0 * theme::ERROR_CARD_CHIP_PADDING,
            galley.size().y,
        );
        let corner = place(size.x);
        let chip = Rect::from_min_size(pos2(corner.x, corner.y + (line - size.y) / 2.0), size);
        painter.rect_filled(
            chip,
            theme::ERROR_CARD_CHIP_CORNER_RADIUS,
            theme::ERROR_CARD_CHIP_BG,
        );
        painter.galley(
            pos2(chip.left() + theme::ERROR_CARD_CHIP_PADDING, chip.top()),
            galley,
            theme::ERROR_CARD_CHIP_TEXT,
        );
    }
    if let Some(more) = more {
        let colour = look.words.gamma_multiply(theme::ERROR_CARD_ID_OPACITY);
        let galley = painter.layout_job(LayoutJob::single_section(
            more.to_owned(),
            TextFormat {
                line_height: Some(line),
                ..format(theme::ERROR_CARD_ROW_SIZE, colour, false)
            },
        ));
        let corner = place(galley.size().x);
        painter.galley(corner, galley, colour);
    }
    y + line
}

/// The names a broken reference's error offers in its place (`errCard`'s candidates): a
/// heading in capitals, then each name in a row of its own (`.cand`), its name in the
/// monospace font, cut short with an ellipsis where it doesn't fit. Ranked by the core
/// (`ranking`), they're closest first: the heading says so, and under each name is its why
/// (`.why`), worded from its rank ([`worded`]), wrapped, the first's after "Closest · ";
/// the why alone is the row's description in the accessibility tree. Unranked (they follow
/// another rule, which the suggestion states), the heading says only CANDIDATES and no row
/// says it's closest. Given `repair`, each row's Use (`.btn-secondary`) at its right, the
/// row lit as `.cand:hover` lights it while the pointer is over it, or while the canvas's
/// pointer is over its edge (`repair`'s `marked`, the row selected in the accessibility
/// tree). What a Use asked, and the candidate whose row the pointer is over, given
/// `repair`.
fn candidates(
    ui: &mut Ui,
    names: &[String],
    ranking: &[silico_core::Rank],
    repair: Option<&Repair>,
) -> CardOut {
    let mut out = CardOut::default();
    if names.is_empty() {
        return out;
    }
    let ranked = !ranking.is_empty();
    let heading = LayoutJob::single_section(
        if ranked {
            "CANDIDATES, CLOSEST FIRST"
        } else {
            "CANDIDATES"
        }
        .to_owned(),
        TextFormat {
            line_height: Some(theme::BODY_LINE_HEIGHT),
            extra_letter_spacing: theme::CAPITALS_LETTER_SPACING,
            ..format(
                theme::ERROR_CARD_CANDIDATES_SIZE,
                theme::ERROR_CARD_ACCENT,
                false,
            )
        },
    );
    ui.add(Label::new(heading).selectable(false));
    ui.add_space(theme::ERROR_CARD_CANDIDATES_MARGIN);
    let pad = theme::ERROR_CARD_CANDIDATE_PADDING;
    for (at, name) in names.iter().enumerate() {
        let width = ui.available_width();
        let button = repair.map(|_| modal::Button::new("Use", Kind::Secondary));
        let button_width = button
            .as_ref()
            .map_or(0.0, |button| modal::natural_width(ui, button));
        let room = button
            .as_ref()
            .map_or(0.0, |_| button_width + theme::ERROR_CARD_CANDIDATE_GAP);
        let mut job = LayoutJob::single_section(
            name.clone(),
            TextFormat {
                line_height: Some(theme::BODY_LINE_HEIGHT),
                ..format(
                    theme::MONOSPACE_SIZE,
                    theme::ERROR_CARD_CANDIDATE_TEXT,
                    true,
                )
            },
        );
        let text_width = (width - pad.sum().x - room).max(1.0);
        job.wrap = TextWrapping::truncate_at_width(text_width);
        let named = ui.painter().layout_job(job);
        // Its why, as the core ranked it (its ranking one for each candidate, or none, by
        // construction: `Error::with_ranked`); the first's after "Closest · ".
        let reason = ranking.get(at).map(|rank| worded(name, rank));
        let line = match (&reason, at) {
            (Some(reason), 0) => format!("{CLOSEST}{reason}"),
            (Some(reason), _) => reason.clone(),
            (None, _) => String::new(),
        };
        let why = (!line.is_empty()).then(|| {
            let mut job = LayoutJob::single_section(
                line.clone(),
                TextFormat {
                    line_height: Some(theme::BODY_LINE_HEIGHT),
                    ..format(
                        theme::ERROR_CARD_CANDIDATE_WHY_SIZE,
                        theme::ERROR_CARD_ACCENT,
                        false,
                    )
                },
            );
            // Names whole, as the core writes them: wrapped, never cut.
            job.wrap = TextWrapping::wrap_at_width(text_width);
            ui.painter().layout_job(job)
        });
        let words = named.size().y + why.as_ref().map_or(0.0, |why| why.size().y);
        let inner = words.max(button.as_ref().map_or(0.0, |_| theme::BUTTON_HEIGHT));
        let (rect, response) =
            ui.allocate_exact_size(vec2(width, inner + pad.sum().y), Sense::hover());
        let hovered = ui.rect_contains_pointer(rect);
        let marked = repair.and_then(|repair| repair.marked.as_deref()) == Some(name.as_str());
        let fill = if hovered || marked {
            theme::ERROR_CARD_CANDIDATE_HOVER_BG
        } else {
            theme::ERROR_CARD_CANDIDATE_BG
        };
        ui.painter()
            .rect_filled(rect, theme::SMALL_CORNER_RADIUS, fill);
        let left = rect.left() + pad.leftf();
        let top = rect.top() + pad.topf() + (inner - words) / 2.0;
        let name_height = named.size().y;
        ui.painter()
            .galley(pos2(left, top), named, theme::ERROR_CARD_CANDIDATE_TEXT);
        if let Some(why) = why {
            ui.painter()
                .galley(pos2(left, top + name_height), why, theme::ERROR_CARD_ACCENT);
        }
        let said = if ranked && at == 0 {
            format!("{CLOSEST}{name}")
        } else {
            name.clone()
        };
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &said));
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_selected(marked);
            if let Some(reason) = &reason {
                node.set_description(reason.as_str());
            }
        });
        let response = response.on_hover_text(name.as_str());
        if let (Some(repair), Some(button)) = (repair, button) {
            let place = Rect::from_min_size(
                pos2(
                    rect.right() - pad.rightf() - button_width,
                    rect.center().y - theme::BUTTON_HEIGHT / 2.0,
                ),
                vec2(button_width, theme::BUTTON_HEIGHT),
            );
            let used = ui
                .push_id(("use", at), |ui| modal::paint(ui, place, &button))
                .inner;
            used.widget_info(|| {
                WidgetInfo::labeled(WidgetType::Button, true, format!("Use {name}"))
            });
            if used.clicked() {
                out.asked = Some(CardAct::Use {
                    broken: repair.broken.clone(),
                    candidate: name.clone(),
                });
            }
            if hovered || response.hovered() {
                out.hovered = Some(name.clone());
            }
        }
        ui.add_space(theme::ERROR_CARD_CANDIDATE_MARGIN);
    }
    out
}

/// What the closest candidate's row says under its name (`errCard`'s `'Closest · '`).
pub(crate) const CLOSEST: &str = "Closest · ";

/// Why the core ranked the candidate `name` where it is (`.cand .why`), worded from its
/// `rank` (Fable's decision for #417: the core gives `shared`, `unshared`, `same_feature`,
/// and `nearest` as data, the app words them), every name whole as the core writes it:
/// - made from what the broken name is made from: "Made from A and B, as the broken name
///   is", then, if the broken name is made from more, ", but not from C or D";
/// - none shared, a name by number: "Numbered 1 from C", or, if what's numbered nearest is
///   an element the candidate is made from, "Made from D, which is numbered 1 from C";
/// - either, if the candidate isn't the broken name's own feature's (which the core ranks
///   after its own), said first, of the candidate: "Another feature's: made from …".
///
/// Each list names at most [`MOST_NAMED`], the rest counted ("or 3 others"): a name can be
/// made from thousands (the reader's `MOST_WEIGHT`), and the card stays a card; the whole
/// list is the error's, which Copy as JSON gives. Nothing for a rank that's neither (never,
/// as the core ranks).
fn worded(name: &str, rank: &silico_core::Rank) -> String {
    let listed = |names: &[String], conjunction| {
        silico_ui::words::listed_at_most(names, conjunction, MOST_NAMED)
    };
    let broken = listed(&rank.unshared, "or");
    let said = match (rank.shared.as_slice(), &rank.nearest) {
        ([], Some(nearest)) if nearest.element == name => {
            format!("numbered {} from {broken}", nearest.gap)
        }
        ([], Some(nearest)) => format!(
            "made from {}, which is numbered {} from {broken}",
            nearest.element, nearest.gap
        ),
        ([], None) => return String::new(),
        (shared, _) if rank.unshared.is_empty() => {
            format!("made from {}, as the broken name is", listed(shared, "and"))
        }
        (shared, _) => format!(
            "made from {}, as the broken name is, but not from {broken}",
            listed(shared, "and")
        ),
    };
    if rank.same_feature {
        silico_ui::words::capitalised(&said)
    } else {
        format!("Another feature's: {said}")
    }
}

/// How many names of a list in a why are named before the rest is counted: enough to read,
/// few enough that the card stays a card.
const MOST_NAMED: usize = 5;

/// The words of a broken reference's card's Remove the edge (`errCard`'s `removeRef`).
pub(crate) const REMOVE_THE_EDGE: &str = "Remove the edge";

/// One of the card's buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Which {
    Driven,
    Edit,
    EditSketch,
    Remove,
    Show,
    Copy,
}

/// What a card offers to mend what it says: a broken reference's candidates and Remove the
/// edge ([`Repair`]), or sketch mode's Make it driven.
#[derive(Debug, Clone, Copy)]
enum Mend<'a> {
    Repair(&'a Repair),
    Driven(&'a crate::sketch::MakeDriven),
}

/// The card's Make it driven, as the prototype's card words it.
pub(crate) const MAKE_IT_DRIVEN: &str = "Make it driven";

/// What Make it driven's tooltip says of the dimension it makes driven: which, by its value
/// and ID, and what driven does (the over-define prompt's words for its choice).
fn driven_tip(id: &silico_core::document::ElementId, value: Option<&str>) -> String {
    let value = value.map_or_else(String::new, |value| format!("the {value} dimension, "));
    format!(
        "Makes {value}{id}, driven: it shows its measured value in parentheses, and constrains nothing."
    )
}

/// The card's buttons (`.ec-actions`, wrapped, 6 apart each way): Edit (the edit icon and
/// `name`, as `.btn-secondary`) if offered and the card names a feature, off if its dialog
/// can't open now; Edit Sketch (the sketch's icon, as `.btn-secondary`) if offered and the
/// card names a feature and a field, off if sketch mode can't open now; Show in timeline
/// (`.btn-ghost`) if offered and it names one; and Copy as JSON (`.btn-ghost`) if the core
/// said it, which puts its JSON on the clipboard. What Edit, Edit Sketch, or Show asked,
/// if one was clicked.
fn card_buttons(
    ui: &mut Ui,
    said: &Said,
    name: Option<&str>,
    offer: Offer,
    mend: Option<Mend<'_>>,
) -> Option<CardAct> {
    let (repair, driven) = match mend {
        Some(Mend::Repair(repair)) => (Some(repair), None),
        Some(Mend::Driven(driven)) => (None, Some(driven)),
        None => (None, None),
    };
    let feature = said.feature().and_then(FeatureId::new);
    let json = said.json();
    let edit_words = match name {
        Some(name) => format!("Edit {name}"),
        None => "Edit feature".to_owned(),
    };
    let mut buttons: Vec<(Which, modal::Button<'_>)> = Vec::new();
    if let Some(driven) = driven {
        buttons.push((
            Which::Driven,
            modal::Button::new(MAKE_IT_DRIVEN, Kind::Secondary).enabled(driven.target.is_ok()),
        ));
    }
    if feature.is_some()
        && let Some(on) = offer.edit
    {
        buttons.push((
            Which::Edit,
            modal::Button::new(&edit_words, Kind::Secondary)
                .icon(Icon::Edit)
                .enabled(on),
        ));
    }
    // After Edit, as the feature menus place Edit Sketch after Edit feature.
    let parameter = said.parameter();
    if feature.is_some()
        && parameter.is_some()
        && let Some(on) = offer.sketch
    {
        buttons.push((
            Which::EditSketch,
            modal::Button::new(crate::feature_menu::EDIT_SKETCH, Kind::Secondary)
                .icon(Icon::Sketch)
                .enabled(on),
        ));
    }
    // After Edit, as `errCard` places it; off, saying why, where it can't act.
    if let Some(repair) = repair {
        buttons.push((
            Which::Remove,
            modal::Button::new(REMOVE_THE_EDGE, Kind::Ghost).enabled(repair.remove.is_ok()),
        ));
    }
    if feature.is_some() && offer.show {
        buttons.push((
            Which::Show,
            modal::Button::new("Show in timeline", Kind::Ghost),
        ));
    }
    if json.is_some() {
        buttons.push((Which::Copy, modal::Button::new("Copy as JSON", Kind::Ghost)));
    }
    if buttons.is_empty() {
        return None;
    }
    // Placed as `flex-wrap` places them: in a line until the next doesn't fit.
    let width = ui.available_width();
    let widths: Vec<f32> = buttons
        .iter()
        .map(|(_, button)| modal::natural_width(ui, button))
        .collect();
    let (places, height) = wrapped(&widths, width, theme::ERROR_CARD_ACTIONS_GAP);
    let (whole, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let mut asked = None;
    for ((which, button), place) in buttons.iter().zip(places) {
        let rect = place.translate(whole.min.to_vec2());
        let response = modal::paint(ui, rect, button);
        let clicked = match which {
            Which::Copy => response
                .on_hover_text("Copies the structured error an agent receives")
                .clicked(),
            Which::Remove => match repair.map(|repair| &repair.remove) {
                Some(Err(why)) => response.on_disabled_hover_text(why.as_str()).clicked(),
                _ => response.clicked(),
            },
            // What it makes driven, or why it's off: its tooltip, and its description in the
            // accessibility tree, as an off button's reason is.
            Which::Driven => match driven {
                Some(crate::sketch::MakeDriven {
                    target: Ok(id),
                    value,
                }) => {
                    let tip = driven_tip(id, value.as_deref());
                    ui.ctx().accesskit_node_builder(response.id, |node| {
                        node.set_description(tip.as_str());
                    });
                    response.on_hover_text(tip).clicked()
                }
                Some(crate::sketch::MakeDriven {
                    target: Err(why), ..
                }) => {
                    ui.ctx().accesskit_node_builder(response.id, |node| {
                        node.set_description(why.as_str());
                    });
                    response.on_disabled_hover_text(why.as_str()).clicked()
                }
                // Never: it's pushed only with an offer.
                None => false,
            },
            Which::Edit | Which::EditSketch | Which::Show => response.clicked(),
        };
        if !clicked {
            continue;
        }
        match (which, &feature, &json) {
            (Which::Driven, _, _) => {
                asked = driven
                    .and_then(|driven| driven.target.clone().ok())
                    .map(CardAct::MakeDriven);
            }
            (Which::Edit, Some(id), _) => asked = Some(CardAct::Edit(id.clone())),
            (Which::EditSketch, Some(id), _) => {
                asked = parameter
                    .map(|parameter| CardAct::EditSketch(id.clone(), parameter.to_owned()));
            }
            (Which::Show, Some(id), _) => asked = Some(CardAct::Show(id.clone())),
            (Which::Remove, _, _) => {
                asked = repair.map(|repair| CardAct::Remove(repair.broken.clone()));
            }
            (Which::Copy, _, Some(json)) => ui.ctx().copy_text(json.clone()),
            _ => {}
        }
    }
    asked
}

/// A selection box (`.selbox`), the active one if `active`: a chip of `chosen`'s name with
/// `icon`, or `empty` in Gray.550 (`.subdued`) if nothing is chosen.
pub(crate) fn selection_box(
    ui: &mut Ui,
    active: bool,
    icon: Icon,
    chosen: Option<&str>,
    empty: &str,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), theme::FIELD_HEIGHT),
        Sense::hover(),
    );
    let (fill, border) = if active {
        (
            theme::SELECTION_BOX_ACTIVE_BG,
            theme::SELECTION_BOX_ACTIVE_BORDER,
        )
    } else {
        (theme::SELECTION_BOX_BG, Color32::TRANSPARENT)
    };
    ui.painter()
        .rect_filled(rect, theme::SMALL_CORNER_RADIUS, fill);
    if border != Color32::TRANSPARENT {
        // `border-left: 2px`, inside the box's rounded corner.
        let edge = Rect::from_min_size(rect.min, vec2(theme::SELECTION_BOX_BORDER, rect.height()));
        ui.painter().rect_filled(
            edge,
            CornerRadius {
                nw: theme::SMALL_CORNER_RADIUS,
                sw: theme::SMALL_CORNER_RADIUS,
                ne: 0,
                se: 0,
            },
            border,
        );
    }
    let inner = Rect::from_min_max(
        pos2(
            rect.left() + theme::SELECTION_BOX_BORDER + theme::SELECTION_BOX_PADDING_LEFT,
            rect.top(),
        ),
        pos2(
            rect.right() - theme::SELECTION_BOX_PADDING_RIGHT,
            rect.bottom(),
        ),
    );
    within(ui, inner, "selection", |ui| match chosen {
        Some(name) => chip(ui, icon, name),
        None => truncated(ui, body(empty, theme::TEXT_SUBDUED)),
    });
    response
}

/// A row under a selection box listing one of its items: `name`'s chip with `icon`, across
/// the row from the panel's padding (the value's column is too narrow for an element's
/// name, which a chip would cut short), its whole name its tooltip; and at the row's right
/// a button that removes it (`renderDialog`'s Clear, an `.ab-btn` 18 points square with a
/// ×), labelled "Remove `name`": whether it was clicked. Off unless `enabled`. `salt` names
/// the row among its siblings.
pub(crate) fn listed(
    ui: &mut Ui,
    salt: impl egui::AsIdSalt,
    icon: Icon,
    name: &str,
    enabled: bool,
) -> bool {
    let (rect, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), theme::PROPERTY_ROW_HEIGHT),
        Sense::hover(),
    );
    let id = ui.id().with(salt);
    let value = Rect::from_min_max(
        pos2(rect.left() + pad(), rect.top()),
        pos2(rect.right() - pad(), rect.bottom()),
    );
    let side = theme::SELECTION_BOX_CLEAR_SIDE;
    let button = Rect::from_center_size(
        pos2(value.right() - side / 2.0, value.center().y),
        Vec2::splat(side),
    );
    let chip_at = Rect::from_min_max(
        value.min,
        pos2(button.left() - theme::CHIP_GAP, value.bottom()),
    );
    within(ui, chip_at, id.with("chip"), |ui| {
        chip(ui, icon, name).on_hover_text(name)
    });
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(button, id.with("remove"), sense);
    let label = format!("Remove {name}");
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, &label));
    let ink = if response.hovered() && enabled {
        ui.painter().rect_filled(
            button,
            theme::SMALL_CORNER_RADIUS,
            theme::APP_BAR_BUTTON_HOVER_BG,
        );
        theme::TEXT_STRONG
    } else {
        theme::TEXT_DEFAULT
    };
    Icon::Close.image(IconSize::Small).tint(ink).paint_at(
        ui,
        Rect::from_center_size(button.center(), Vec2::splat(IconSize::Small.points())),
    );
    enabled && response.on_hover_text(label).clicked()
}

/// What a selection box says under it (`renderDialog`'s `.err-text`, 11 px, in a row whose
/// key is empty): `text`, wrapped, in `ink` ([`theme::SELECTION_BOX_SAID`] for a refusal,
/// [`theme::SELECTION_BOX_NOTE`] for a note).
pub(crate) fn said(ui: &mut Ui, text: &str, ink: Color32) {
    let job = LayoutJob::single_section(
        text.to_owned(),
        TextFormat {
            line_height: Some(theme::BODY_LINE_HEIGHT),
            ..format(theme::HEADER_SIZE, ink, false)
        },
    );
    let left = pad() + theme::PROPERTY_KEY_WIDTH + theme::PROPERTY_ROW_GAP;
    egui::Frame::new()
        .outer_margin(Margin {
            left: left as i8,
            right: theme::VIEW_PADDING,
            top: 0,
            bottom: theme::HINT_MARGIN as i8,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(Label::new(job).wrap().selectable(false));
        });
}

/// A chip (`.selbox .chip`): `icon` and `name`, labelled `name`.
fn chip(ui: &mut Ui, icon: Icon, name: &str) -> Response {
    let side = IconSize::Small.points();
    let room = ui.available_width() - 2.0 * theme::CHIP_PADDING - side - theme::CHIP_GAP;
    let mut job = LayoutJob::single_section(
        name.to_owned(),
        format(theme::HEADER_SIZE, theme::CHIP_TEXT, false),
    );
    job.wrap = TextWrapping::truncate_at_width(room.max(0.0));
    let galley = ui.painter().layout_job(job);
    let (rect, response) = ui.allocate_exact_size(
        vec2(
            2.0 * theme::CHIP_PADDING + side + theme::CHIP_GAP + galley.size().x,
            theme::CHIP_HEIGHT,
        ),
        Sense::hover(),
    );
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, name));
    ui.painter()
        .rect_filled(rect, theme::CHIP_CORNER_RADIUS, theme::CHIP_BG);
    let left = rect.left() + theme::CHIP_PADDING;
    icon.image(IconSize::Small).tint(theme::CHIP_TEXT).paint_at(
        ui,
        Rect::from_min_size(pos2(left, rect.center().y - side / 2.0), Vec2::splat(side)),
    );
    ui.painter().galley(
        pos2(
            left + side + theme::CHIP_GAP,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        theme::CHIP_TEXT,
    );
    response
}

/// A choice among `options` (a dialog's Extent or Axis), always a drop-down
/// (`.field.select`, as `renderDialog` draws Extent, `<button class="field select">` with
/// its down icon), labelled `key`, showing the `chosen` one, a menu of them opened by a
/// click: the one picked, if one was. Off unless `enabled`.
pub(crate) fn select(
    ui: &mut Ui,
    key: &str,
    options: &[String],
    chosen: usize,
    enabled: bool,
) -> Option<usize> {
    let shown = options.get(chosen).cloned().unwrap_or_default();
    let at = field_rect(ui, ui.available_width());
    let response = ui
        .add_enabled_ui(enabled, |ui| {
            ui.put(at, |ui: &mut Ui| {
                let (rect, response) = ui.allocate_exact_size(at.size(), Sense::click());
                let enabled = ui.is_enabled();
                response.widget_info(|| WidgetInfo {
                    label: Some(key.to_owned()),
                    current_text_value: Some(shown.clone()),
                    enabled,
                    ..WidgetInfo::new(WidgetType::ComboBox)
                });
                let fill = if enabled && response.hovered() {
                    theme::FIELD_HOVER_BG
                } else {
                    theme::FIELD_BG
                };
                ui.painter()
                    .rect_filled(rect, theme::SMALL_CORNER_RADIUS, fill);
                theme::focus_ring(
                    ui,
                    &response,
                    rect,
                    theme::SMALL_CORNER_RADIUS,
                    StrokeKind::Inside,
                );
                let inner = rect.shrink2(vec2(theme::BORDER_WIDTH + theme::SELECT_PADDING, 0.0));
                let arrow = Rect::from_min_size(
                    pos2(
                        inner.right() - theme::SELECT_ARROW_SIZE,
                        rect.center().y - theme::SELECT_ARROW_SIZE / 2.0,
                    ),
                    Vec2::splat(theme::SELECT_ARROW_SIZE),
                );
                Icon::Down
                    .image(IconSize::Small)
                    .tint(theme::SELECT_ARROW)
                    .paint_at(ui, arrow);
                let mut job = body(&shown, theme::SELECT_TEXT);
                job.wrap = TextWrapping::truncate_at_width(
                    (arrow.left() - theme::CHIP_GAP - inner.left()).max(0.0),
                );
                let galley = ui.painter().layout_job(job);
                ui.painter().galley(
                    pos2(inner.left(), rect.center().y - galley.size().y / 2.0),
                    galley,
                    theme::SELECT_TEXT,
                );
                response
            })
        })
        .inner;
    let mut picked = None;
    crate::bar::menu(&response, |ui| {
        ui.set_min_width(at.width());
        for (place, option) in options.iter().enumerate() {
            if ui
                .add(egui::Button::selectable(place == chosen, option))
                .clicked()
            {
                picked = Some(place);
                ui.close();
            }
        }
    });
    picked
}

/// What a dialog's preview line says (`.dlg-status`, state 3e).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preview {
    /// Its rebuild runs, as far as it's got: Esc stops it.
    Running(Option<(usize, usize)>),
    /// Its rebuild was stopped: Rebuild resumes it.
    Stopped,
    /// Built with errors: OK keeps the feature with them.
    Errors(u64),
    /// Built, at the revision, in the whole milliseconds the core says its rebuild took, if
    /// it says.
    UpToDate { revision: u64, ms: Option<u64> },
}

/// The preview's line (`.dlg-status`): its mark, its words, and, while it runs, what stops
/// it. `rebuild` names Rebuild's shortcut. Up to date, its time (`· 84 ms`), as the status
/// bar's rebuild's.
pub(crate) fn preview(ui: &mut Ui, preview: Preview, rebuild: &str) {
    let plural = |n: u64| if n == 1 { "" } else { "s" };
    let (mark, words, ink) = match preview {
        Preview::Running(progress) => (
            None,
            match progress {
                Some((done, steps)) => format!("Rebuilding the preview · {done} of {steps}"),
                None => "Rebuilding the preview".to_owned(),
            },
            theme::DIALOG_STATUS_RUNNING_TEXT,
        ),
        Preview::Stopped => (
            Some(Icon::Stop),
            format!("Preview stopped. Rebuild {rebuild} resumes it."),
            theme::DIALOG_STATUS_TEXT,
        ),
        Preview::Errors(errors) => (
            Some(Icon::Error),
            format!(
                "The preview has {errors} error{}. OK keeps the feature with them.",
                plural(errors)
            ),
            theme::ERROR_TEXT,
        ),
        Preview::UpToDate { revision, ms } => (
            Some(Icon::Check),
            match ms {
                Some(ms) => format!("Preview up to date · revision {revision} · {ms} ms"),
                None => format!("Preview up to date · revision {revision}"),
            },
            theme::DIALOG_STATUS_TEXT,
        ),
    };
    egui::Frame::new()
        .fill(theme::DIALOG_STATUS_BG)
        .corner_radius(CornerRadius::same(theme::SMALL_CORNER_RADIUS))
        .inner_margin(theme::DIALOG_STATUS_PADDING)
        .outer_margin(Margin {
            left: theme::VIEW_PADDING,
            right: theme::VIEW_PADDING,
            top: theme::DIALOG_STATUS_MARGIN as i8,
            bottom: 0,
        })
        .show(ui, |ui| {
            // `align-items: center`: the mark centred on the words, however many lines.
            let width = ui.available_width();
            let side = match mark {
                Some(_) => IconSize::Small.points(),
                None => theme::SPINNER_SIZE,
            };
            let small = |text: &str, colour| {
                LayoutJob::single_section(
                    text.to_owned(),
                    TextFormat {
                        line_height: Some(theme::BODY_LINE_HEIGHT),
                        ..format(theme::HEADER_SIZE, colour, false)
                    },
                )
            };
            let esc = matches!(preview, Preview::Running(_)).then(|| {
                ui.painter()
                    .layout_job(small("Esc stops it", theme::TEXT_SUBDUED))
            });
            // Running, the words are followed by `<span style="flex:1">` and then Esc's: a gap
            // each side of the spacer, which is none wide once the words fill the line.
            let room = width
                - side
                - theme::DIALOG_STATUS_GAP
                - esc
                    .as_ref()
                    .map_or(0.0, |esc| esc.size().x + 2.0 * theme::DIALOG_STATUS_GAP);
            let mut job = small(&words, ink);
            job.wrap.max_width = room.max(0.0);
            let galley = ui.painter().layout_job(job);
            let height = galley.size().y.max(side);
            let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
            let middle = rect.center().y;
            let at = Rect::from_min_size(pos2(rect.left(), middle - side / 2.0), Vec2::splat(side));
            match mark {
                Some(icon) => icon.image(IconSize::Small).tint(ink).paint_at(ui, at),
                None => crate::status::spinner(ui, at.center()),
            }
            let said = |ui: &mut Ui, galley: std::sync::Arc<egui::Galley>, left: f32, salt| {
                let place =
                    Rect::from_min_size(pos2(left, middle - galley.size().y / 2.0), galley.size());
                let text = galley.text().to_owned();
                let colour = galley
                    .job
                    .sections
                    .first()
                    .map_or(theme::DIALOG_STATUS_TEXT, |section| section.format.color);
                ui.painter().galley(place.min, galley, colour);
                ui.interact(place, ui.id().with(("preview", salt)), Sense::hover())
                    .widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &text));
            };
            said(ui, galley, at.right() + theme::DIALOG_STATUS_GAP, 0);
            if let Some(esc) = esc {
                let left = rect.right() - esc.size().x;
                said(ui, esc, left, 1);
            }
        });
}

/// A choice of a few (`.seg`): each of `options`, the `chosen` one on, each a selectable
/// button labelled as it reads, sharing the width; the one clicked, if one was. Off unless
/// `enabled`.
pub(crate) fn segmented(
    ui: &mut Ui,
    options: &[String],
    chosen: usize,
    enabled: bool,
) -> Option<usize> {
    segments(
        ui,
        options.len(),
        chosen,
        enabled,
        |place| {
            (
                WidgetType::SelectableLabel,
                options.get(place).map_or("", String::as_str),
                None,
            )
        },
        |ui, place, rect, ink| {
            if let Some(shown) = options.get(place) {
                let galley = ui.painter().layout_job(body(shown, ink));
                ui.painter()
                    .galley(rect.center() - galley.size() / 2.0, galley, ink);
            }
        },
    )
}

/// One of a [`segmented_icons`] choice's buttons (`.seg button` holding an `icon()`): its
/// icon, drawn upside down if `flipped` (the prototype's `transform: scaleY(-1)`), what a
/// screen reader names it by, and its tooltip.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct IconChoice {
    pub icon: Icon,
    pub flipped: bool,
    pub said: String,
    pub tip: String,
}

/// A choice of a few drawn as icons (`.seg`, each button `role="radio"`): each of
/// `choices`, the `chosen` one on and checked, each a radio button named by its words, its
/// tooltip its `tip`, sharing the width; the one clicked, if one was (the one on, too).
/// Off unless `enabled`.
pub(crate) fn segmented_icons(
    ui: &mut Ui,
    choices: &[IconChoice],
    chosen: usize,
    enabled: bool,
) -> Option<usize> {
    segments(
        ui,
        choices.len(),
        chosen,
        enabled,
        |place| {
            (
                WidgetType::RadioButton,
                choices.get(place).map_or("", |choice| choice.said.as_str()),
                choices.get(place).map(|choice| choice.tip.as_str()),
            )
        },
        |ui, place, rect, ink| {
            if let Some(choice) = choices.get(place) {
                let side = IconSize::Small.points();
                let at = Rect::from_center_size(rect.center(), Vec2::splat(side));
                let uv = if choice.flipped {
                    Rect::from_min_max(pos2(0.0, 1.0), pos2(1.0, 0.0))
                } else {
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))
                };
                choice
                    .icon
                    .image(IconSize::Small)
                    .uv(uv)
                    .tint(ink)
                    .paint_at(ui, at);
            }
        },
    )
}

/// `.seg`: `count` buttons sharing the width in Gray.200 (`SEGMENTED_BG`), the `chosen` one
/// on (`SEGMENTED_ON_BG`), each named as `named` says and painted by `paint` in its ink;
/// the one clicked, if one was. Off unless `enabled`.
fn segments<'a>(
    ui: &mut Ui,
    count: usize,
    chosen: usize,
    enabled: bool,
    named: impl Fn(usize) -> (WidgetType, &'a str, Option<&'a str>),
    paint: impl Fn(&mut Ui, usize, Rect, Color32),
) -> Option<usize> {
    let (rect, _) = ui.allocate_exact_size(
        vec2(
            ui.available_width(),
            theme::SEGMENTED_HEIGHT + 2.0 * theme::SEGMENTED_PADDING,
        ),
        Sense::hover(),
    );
    ui.painter()
        .rect_filled(rect, theme::SMALL_CORNER_RADIUS, theme::SEGMENTED_BG);
    let inner = rect.shrink(theme::SEGMENTED_PADDING);
    let shares = count.max(1) as f32;
    let width = (inner.width() - (shares - 1.0) * theme::SEGMENTED_PADDING) / shares;
    let mut clicked = None;
    for place in 0..count {
        let at = Rect::from_min_size(
            pos2(
                inner.left() + place as f32 * (width + theme::SEGMENTED_PADDING),
                inner.top(),
            ),
            vec2(width, theme::SEGMENTED_HEIGHT),
        );
        let on = place == chosen;
        let (kind, said, tip) = named(place);
        let response = ui
            .scope_builder(UiBuilder::new().max_rect(at), |ui| {
                ui.add_enabled_ui(enabled, |ui| {
                    let (rect, response) = ui.allocate_exact_size(at.size(), Sense::click());
                    let enabled = ui.is_enabled();
                    response.widget_info(|| WidgetInfo::selected(kind, enabled, on, said));
                    let ink = if on {
                        ui.painter().rect_filled(
                            rect,
                            theme::SEGMENTED_CORNER_RADIUS,
                            theme::SEGMENTED_ON_BG,
                        );
                        theme::SEGMENTED_ON_TEXT
                    } else if response.hovered() {
                        theme::SEGMENTED_HOVER_TEXT
                    } else {
                        theme::SEGMENTED_TEXT
                    };
                    theme::focus_ring(
                        ui,
                        &response,
                        rect,
                        theme::SEGMENTED_CORNER_RADIUS,
                        StrokeKind::Outside,
                    );
                    paint(ui, place, rect, ink);
                    match tip {
                        Some(tip) => crate::bar::tooltip(response, tip, None, None),
                        None => response,
                    }
                })
                .inner
            })
            .inner;
        if response.clicked() {
            clicked = Some(place);
        }
    }
    clicked
}

/// A footer button (`.dlg-footer .btn`) in `rect`: `text`, labelled so, then `cap` as a key
/// cap (`.btn .kbd`), of `kind`; off unless `enabled`.
pub(crate) fn footer_button(
    ui: &mut Ui,
    rect: Rect,
    text: &str,
    cap: &str,
    kind: Kind,
    enabled: bool,
) -> Response {
    modal::paint(
        ui,
        rect,
        &modal::Button::new(text, kind).cap(cap).enabled(enabled),
    )
}

/// The footer's place at the bottom of `rect` (`.dlg-footer`): its whole, and its two
/// buttons', side by side, sharing its width.
pub(crate) fn footer_places(rect: Rect) -> (Rect, Rect, Rect) {
    let height =
        2.0 * theme::DIALOG_FOOTER_PADDING + theme::DIALOG_BUTTON_HEIGHT + theme::BORDER_WIDTH;
    let footer = Rect::from_min_max(pos2(rect.left(), rect.bottom() - height), rect.max);
    let top = footer.top() + theme::BORDER_WIDTH + theme::DIALOG_FOOTER_PADDING;
    let left = footer.left() + pad();
    let width = (footer.width() - 2.0 * pad() - theme::DIALOG_FOOTER_GAP) / 2.0;
    let first = Rect::from_min_size(pos2(left, top), vec2(width, theme::DIALOG_BUTTON_HEIGHT));
    let second = first.translate(vec2(width + theme::DIALOG_FOOTER_GAP, 0.0));
    (footer, first, second)
}

/// The footer's fill and its border above it.
pub(crate) fn footer_paint(ui: &Ui, footer: Rect) {
    ui.painter().rect_filled(footer, 0, theme::PANEL_BG);
    ui.painter().hline(
        footer.x_range(),
        footer.top() + theme::BORDER_WIDTH / 2.0,
        Stroke::new(theme::BORDER_WIDTH, theme::DIALOG_FOOTER_BORDER),
    );
}

/// `unit`, painted inside the field at `field` (`.field .unit`): Gray.550, its padding and
/// the field's outline from its right, centred on its height.
pub(crate) fn unit(ui: &Ui, field: Rect, unit: &str) {
    if unit.is_empty() {
        return;
    }
    let galley = ui.painter().layout_job(body(unit, theme::FIELD_UNIT));
    let at = pos2(
        field.right() - theme::FOCUS_WIDTH - theme::FIELD_UNIT_PADDING - galley.size().x,
        field.center().y - galley.size().y / 2.0,
    );
    ui.painter().galley(at, galley, theme::FIELD_UNIT);
}

/// A value's unit inside its field (`.field .unit`), Gray.550: its width.
pub(crate) fn unit_width(ui: &Ui, unit: &str) -> f32 {
    if unit.is_empty() {
        return 0.0;
    }
    ui.painter()
        .layout_job(body(unit, theme::TEXT_SUBDUED))
        .size()
        .x
}

#[cfg(test)]
mod tests {
    use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
    use egui::accesskit::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;
    use crate::modal::tests::{
        at, at_opacity, cap_border, colour, drawn_characters, fills_at, font, icon_at, kbd_border,
        near, near_rect, painted, rects, sized, text_shape, widget,
    };

    #[test]
    fn a_select_and_a_segmented_choice_behind_a_modal_keep_their_own_look_on_or_off() {
        let options = ["Blind".to_owned(), "Through all".to_owned()];
        crate::modal::tests::drawn_alike_behind(|ui, on| {
            select(ui, "Extent", &options, 0, on);
        });
        crate::modal::tests::drawn_alike_behind(|ui, on| {
            segmented(ui, &options, 1, on);
        });
    }

    #[test]
    fn a_segmented_choices_words_are_centred_in_their_buttons() {
        // `.seg button { display: grid; place-items: center }`: each choice's words centred
        // in its button, the buttons as the Direction's are laid out (82 by 20, 1 apart, in
        // a 167 column at (10, 10), by hand).
        let top = Pos2::new(10.0, 10.0);
        let mut h = Harness::builder()
            .with_size(Vec2::new(200.0, 60.0))
            .build_ui(move |ui| {
                let column = Rect::from_min_size(top, Vec2::new(167.0, 40.0));
                ui.scope_builder(UiBuilder::new().max_rect(column), |ui| {
                    let options = ["One".to_owned(), "Through all".to_owned()];
                    segmented(ui, &options, 0, true);
                });
            });
        theme::apply(&h.ctx);
        h.run_steps(2);
        let first = Rect::from_min_size(top + Vec2::splat(1.0), Vec2::new(82.0, 20.0));
        let second = first.translate(Vec2::new(83.0, 0.0));
        for (words, button) in [("One", first), ("Through all", second)] {
            let shown = text_shape(&h, words);
            at(
                shown.pos,
                button.center() - shown.galley.size() / 2.0,
                words,
            );
        }
    }

    #[test]
    fn a_pads_direction_is_two_radios_in_a_seg_the_chosen_one_filled_reversed_upside_down() {
        // styles.css: `.seg { background: var(--g200); border-radius: var(--r-sm); padding:
        // 1px; gap: 1px }`; `.seg button { flex: 1; height: 20px; border-radius: 3px }`;
        // `.seg button.on { background: var(--g350) }`. In a 167 wide column, by hand: the
        // seg 167 by 22, each button (165 − 1) / 2 = 82 wide, the second 1 after the first.
        // app.js's `dlgRev`: Normal the pad icon, Reversed the same upside down
        // (`transform: scaleY(-1)`), each `data-tip` its words and its way.
        let tips = ["Normal (\u{2212}Y)".to_owned(), "Reversed (+Y)".to_owned()];
        let choices = crate::dialog::direction_choices(Some(&tips));
        assert_eq!(
            choices
                .iter()
                .map(|choice| (
                    choice.icon,
                    choice.flipped,
                    choice.said.as_str(),
                    choice.tip.as_str()
                ))
                .collect::<Vec<_>>(),
            [
                (Icon::Pad, false, "Normal", "Normal (\u{2212}Y)"),
                (Icon::Pad, true, "Reversed", "Reversed (+Y)"),
            ]
        );
        // Its ways not known yet: its words alone.
        let unknown = crate::dialog::direction_choices(None);
        assert_eq!(
            (unknown[0].tip.as_str(), unknown[1].tip.as_str()),
            ("Normal", "Reversed")
        );
        let top = Pos2::new(10.0, 10.0);
        let mut h = Harness::builder()
            .with_size(Vec2::new(200.0, 60.0))
            .build_ui_state(
                move |ui, chosen: &mut usize| {
                    let column = Rect::from_min_size(top, Vec2::new(167.0, 40.0));
                    ui.scope_builder(UiBuilder::new().max_rect(column), |ui| {
                        if let Some(place) = segmented_icons(ui, &choices, *chosen, true) {
                            *chosen = place;
                        }
                    });
                },
                0_usize,
            );
        theme::apply(&h.ctx);
        h.run_steps(2);
        let seg = Rect::from_min_size(top, Vec2::new(167.0, 22.0));
        let first = Rect::from_min_size(top + Vec2::splat(1.0), Vec2::new(82.0, 20.0));
        let second = first.translate(Vec2::new(83.0, 0.0));
        sized(widget(&h, Role::RadioButton, "Normal"), first, "Normal");
        sized(
            widget(&h, Role::RadioButton, "Reversed"),
            second,
            "Reversed",
        );
        use egui_kittest::kittest::NodeT;
        let toggled = |h: &Harness<'_, usize>, way: &str| {
            h.get_by_role_and_label(Role::RadioButton, way)
                .accesskit_node()
                .toggled()
        };
        use egui::accesskit::Toggled;
        assert_eq!(toggled(&h, "Normal"), Some(Toggled::True));
        assert_eq!(toggled(&h, "Reversed"), Some(Toggled::False));
        assert_eq!(
            fills_at(&h, seg),
            [(
                theme::SEGMENTED_BG,
                CornerRadius::same(theme::SMALL_CORNER_RADIUS)
            )]
        );
        assert_eq!(
            fills_at(&h, first),
            [(
                theme::SEGMENTED_ON_BG,
                CornerRadius::same(theme::SEGMENTED_CORNER_RADIUS)
            )]
        );
        assert!(fills_at(&h, second).is_empty());
        // Each icon at its button's centre, Small; Reversed's drawn upside down (its image's
        // rows read from the bottom).
        let icons: Vec<(Rect, Rect, Color32)> = rects(&h)
            .into_iter()
            .filter_map(|shape| {
                let brush = shape.brush.as_ref()?;
                Some((shape.rect, brush.uv, shape.fill))
            })
            .collect();
        let side = IconSize::Small.points();
        let at = |button: Rect| Rect::from_center_size(button.center(), Vec2::splat(side));
        assert_eq!(icons.len(), 2, "{icons:?}");
        sized(icons[0].0, at(first), "Normal's icon");
        sized(icons[1].0, at(second), "Reversed's icon");
        // Normal's image read top to bottom; Reversed's bottom to top (its top edge reads
        // the image's bottom row).
        assert_eq!(
            (
                icons[0].1.min.y,
                icons[0].1.max.y,
                icons[1].1.min.y,
                icons[1].1.max.y
            ),
            (0.0, 1.0, 1.0, 0.0)
        );
        // Each in its ink: the one on Gray.1000's strong text, the other subdued.
        assert_eq!(
            (icons[0].2, icons[1].2),
            (theme::SEGMENTED_ON_TEXT, theme::SEGMENTED_TEXT)
        );
        // Normal clicked, chosen already: still chosen.
        h.get_by_role_and_label(Role::RadioButton, "Normal").click();
        h.run();
        assert_eq!(*h.state(), 0);
        assert_eq!(toggled(&h, "Normal"), Some(Toggled::True));
        // Reversed clicked: chosen, and filled in Normal's place.
        h.get_by_role_and_label(Role::RadioButton, "Reversed")
            .click();
        h.run();
        assert_eq!(*h.state(), 1);
        assert_eq!(toggled(&h, "Reversed"), Some(Toggled::True));
        assert!(fills_at(&h, first).is_empty());
        assert_eq!(
            fills_at(&h, second),
            [(
                theme::SEGMENTED_ON_BG,
                CornerRadius::same(theme::SEGMENTED_CORNER_RADIUS)
            )]
        );
        crate::modal::tests::drawn_alike_behind(|ui, on| {
            segmented_icons(ui, &crate::dialog::direction_choices(None), 0, on);
        });
    }

    /// styles.css: `.dlg-footer .btn { flex: 1; height: 26px }`; `.btn { gap: 6px }`;
    /// `.btn .kbd { margin-left: 2px; opacity: .55 }`, its border and words the button's
    /// (`.btn-secondary`'s Gray.750); `.kbd { height: 16px }`.
    const BTN_GAP: f32 = 6.0;
    const KBD_MARGIN: f32 = 2.0;
    const KBD_H: f32 = 16.0;
    const KBD_OPACITY: f32 = 0.55;
    const G750: Color32 = Color32::from_rgb(0xcf, 0xcf, 0xcf);

    /// A rank as the core writes one (#417's `Rank`), its names as given, of the broken
    /// name's own feature.
    fn rank(shared: &[&str], unshared: &[&str], nearest: Option<(&str, u64)>) -> silico_core::Rank {
        silico_core::Rank {
            shared: shared.iter().map(|name| (*name).to_owned()).collect(),
            unshared: unshared.iter().map(|name| (*name).to_owned()).collect(),
            same_feature: true,
            nearest: nearest.map(|(element, gap)| silico_core::Nearest {
                element: element.to_owned(),
                gap,
            }),
        }
    }

    #[test]
    fn a_candidates_why_says_what_it_shares_with_the_broken_name_and_what_it_doesnt() {
        // m4.1's worked example (#417): the broken edge between the box's Face6 and the
        // cylinder's Face1, the candidate between its Face5 and the same Face1.
        let candidate = "m3tq8v0z.cut.Edge(G k7f2qx3m.box.Face5, G a91cw0de.cylinder.Face1)";
        assert_eq!(
            worded(
                candidate,
                &rank(&["a91cw0de.cylinder.Face1"], &["k7f2qx3m.box.Face6"], None)
            ),
            "Made from a91cw0de.cylinder.Face1, as the broken name is, but not from \
             k7f2qx3m.box.Face6"
        );
        // The cut's piece for a selection's gone face: made from everything the broken
        // name is made from (the face itself), so nothing it isn't; and another feature's.
        let mut cut = rank(&["b0000001.box.Face2"], &[], None);
        cut.same_feature = false;
        assert_eq!(
            worded("c0000001.cut.Face(I b0000001.box.Face2)", &cut),
            "Another feature's: made from b0000001.box.Face2, as the broken name is"
        );
        // Lists in words, in the core's order: what it's made from with "and", what it
        // isn't with "or" (none of them).
        assert_eq!(
            worded("x", &rank(&["A", "B"], &["C", "D", "E"], None)),
            "Made from A and B, as the broken name is, but not from C, D, or E"
        );
        assert_eq!(
            worded("x", &rank(&["A", "B", "C"], &[], None)),
            "Made from A, B, and C, as the broken name is"
        );
        // A list past five names five, the rest counted.
        let seven = ["N1", "N2", "N3", "N4", "N5", "N6", "N7"];
        assert_eq!(
            worded("x", &rank(&["A"], &seven, None)),
            "Made from A, as the broken name is, but not from N1, N2, N3, N4, N5, or 2 others"
        );
    }

    #[test]
    fn a_why_beside_its_rows_use_wraps_short_of_it_and_loses_no_character() {
        // A broken edge's card with Use on its row (flow 6b), 300 wide: m4.1's worked
        // example's why wraps under its name, its right short of Use by the row's gap, and
        // every character of it drawn, never cut.
        let candidate = "m3tq8v0z.cut.Edge(G k7f2qx3m.box.Face5, G a91cw0de.cylinder.Face1)";
        let error = silico_core::Error::new(
            silico_core::ErrorCode::ReferenceBroken,
            "An edge the fillet names is gone",
        )
        .with_feature("f0000001")
        .with_ranked([(
            candidate,
            rank(&["a91cw0de.cylinder.Face1"], &["k7f2qx3m.box.Face6"], None),
        )]);
        let said = Said::of(&error);
        let repair = Repair {
            broken: Broken {
                feature: FeatureId::new("f0000001").unwrap(),
                place: 0,
                name: "m3tq8v0z.cut.Edge(G k7f2qx3m.box.Face6, G a91cw0de.cylinder.Face1)"
                    .to_owned(),
                candidates: vec![candidate.to_owned()],
                read: silico_core::command::Revision::OPENED,
            },
            remove: Ok(()),
            marked: None,
        };
        let mut h = Harness::builder()
            .with_size(Vec2::new(300.0, 700.0))
            .build_ui(move |ui| {
                repair_card(
                    ui,
                    &said,
                    Some("Inside corner"),
                    Offer::default(),
                    Some(&repair),
                );
            });
        theme::apply(&h.ctx);
        h.run_steps(2);
        let words = "Closest · Made from a91cw0de.cylinder.Face1, as the broken name is, but \
                     not from k7f2qx3m.box.Face6";
        let why = text_shape(&h, words);
        assert!(
            why.galley.rows.len() >= 2,
            "{} lines",
            why.galley.rows.len()
        );
        assert!(!why.galley.elided);
        let whole: String = words.chars().filter(|chr| !chr.is_whitespace()).collect();
        assert_eq!(drawn_characters(&why), whole);
        let used = widget(&h, Role::Button, &format!("Use {candidate}"));
        let right = why.pos.x + why.galley.size().x;
        assert!(
            right <= used.left() - theme::ERROR_CARD_CANDIDATE_GAP + 0.5,
            "the why's right {right}, Use's left {}",
            used.left()
        );
    }

    #[test]
    fn a_candidate_by_number_says_how_far_its_number_is_from_the_broken_ones() {
        // The block's Edge5 gone: its Edge4 and Edge6, each 1 away (references.rs's
        // `Index::nearest`); a box's Face9, 3 past its last, Face6.
        let edge5 = ["k7f2qx3m.box.Edge5"];
        assert_eq!(
            worded(
                "k7f2qx3m.box.Edge4",
                &rank(&[], &edge5, Some(("k7f2qx3m.box.Edge4", 1)))
            ),
            "Numbered 1 from k7f2qx3m.box.Edge5"
        );
        assert_eq!(
            worded(
                "k7f2qx3m.box.Face6",
                &rank(
                    &[],
                    &["k7f2qx3m.box.Face9"],
                    Some(("k7f2qx3m.box.Face6", 3))
                )
            ),
            "Numbered 3 from k7f2qx3m.box.Face9"
        );
        // What's numbered nearest is an element the candidate is made from, not itself: a
        // candidate of another feature, as the core ranks one by number (its own feature's
        // are the elements numbered).
        let mut fillet = rank(&[], &edge5, Some(("k7f2qx3m.box.Edge4", 1)));
        fillet.same_feature = false;
        assert_eq!(
            worded("f0000001.fillet.Face(G k7f2qx3m.box.Edge4)", &fillet),
            "Another feature's: made from k7f2qx3m.box.Edge4, which is numbered 1 from \
             k7f2qx3m.box.Edge5"
        );
    }

    #[test]
    fn a_measure_is_written_as_fmt_f_writes_it_and_a_value_as_fmt_does() {
        // By hand, as `Number(n).toLocaleString('en-US', {minimumFractionDigits: d,
        // maximumFractionDigits: 2})` writes the exact decimal: half away from zero, the
        // whole part grouped by threes, no sign on what rounds to 0. In nanometres a mm.
        const MM: i128 = 1_000_000;
        for (nm, fixed_words, trimmed_words) in [
            (0, "0.00", "0"),
            (10_000_000, "10.00", "10"),
            (15_707_963, "15.71", "15.71"),
            // A half: away from zero, either way (`Intl`'s halfExpand).
            (125_000, "0.13", "0.13"),
            (-125_000, "-0.13", "-0.13"),
            (124_999, "0.12", "0.12"),
            (2_500_000, "2.50", "2.5"),
            (2_005_000, "2.01", "2.01"),
            (2_004_999, "2.00", "2"),
            // Under half a hundredth either side of 0: 0, unsigned.
            (-4_999, "0.00", "0"),
            (-5_000, "-0.01", "-0.01"),
            (999_995_000, "1,000.00", "1,000"),
            (1_234_567_891_000, "1,234,567.89", "1,234,567.89"),
            (-1_234_000_000, "-1,234.00", "-1,234"),
            (100_000_000_000, "100,000.00", "100,000"),
        ] {
            assert_eq!(fixed(nm, MM), fixed_words, "{nm} nm");
            assert_eq!(trimmed(nm, MM), trimmed_words, "{nm} nm");
        }
        // Nanodegrees a degree: 89.999999999° to two decimals is 90.00°.
        assert_eq!(fixed(89_999_999_999, 1_000_000_000), "90.00");
        assert_eq!(fixed(45_005_000_000, 1_000_000_000), "45.01");
    }

    #[test]
    fn a_direction_is_written_as_the_prototypes_javascript_writes_its_components() {
        assert_eq!(direction([0.0, 0.0, 1.0]), "(0, 0, 1)");
        assert_eq!(direction([-1.0, -0.0, 0.0]), "(-1, 0, 0)");
        assert_eq!(
            direction([std::f64::consts::FRAC_1_SQRT_2, 0.0, -0.5]),
            "(0.7071067811865476, 0, -0.5)"
        );
        // Kernel noise: cos(π/2) as an f64, as `String(Math.cos(Math.PI / 2))` writes it.
        assert_eq!(
            direction([6.123233995736766e-17, 0.0, -1.0]),
            "(6.123233995736766e-17, 0, -1)"
        );
        // JavaScript's bounds, by hand from `Number.prototype.toString`: 1e-6 is the least
        // written plainly, and anything under it, or from 1e21 on, with an exponent.
        for (value, written) in [
            (1e-6, "0.000001"),
            (-1.5e-6, "-0.0000015"),
            (9.99e-7, "9.99e-7"),
            (-1e-7, "-1e-7"),
            (5e-324, "5e-324"),
            (123_456_789_012_345_680_000.0, "123456789012345680000"),
            (1e21, "1e+21"),
            (-2.5e22, "-2.5e+22"),
        ] {
            assert_eq!(script_number(value), written, "{value:e}");
        }
    }

    /// At the property panel's least column, 232 (pane_widths.rs), less its border, 231: a
    /// row's value column (231 less `--pad` 12 at each side, the key's 96, and the 8 between,
    /// 103) is at least as wide as its key's, 96; and the dialog's footer gives Cancel and
    /// OK ((231 − 24 − 6) / 2 = 100.5 each) at least each one's own width with its key cap,
    /// in the app's fonts (Cancel's 95.6 the wider).
    #[test]
    fn at_the_least_property_panel_a_rows_columns_and_the_footers_buttons_fit() {
        let natural = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let measured = std::sync::Arc::clone(&natural);
        let mut h = Harness::builder()
            .with_size(Vec2::new(400.0, 200.0))
            .build_ui(move |ui| {
                let commands = [
                    crate::shortcuts::Command::Cancel,
                    crate::shortcuts::Command::Ok,
                ];
                let widths = commands.map(|command| {
                    let cap = command.keys_text(ui.ctx());
                    let button = modal::Button::new(command.label(), Kind::Secondary).cap(&cap);
                    modal::natural_width(ui, &button)
                });
                *measured.lock().unwrap() = widths.to_vec();
            });
        theme::apply(&h.ctx);
        h.run_steps(3);
        let natural = natural.lock().unwrap().clone();
        let least = crate::pane_widths::PROPERTIES_MIN_W - crate::columns::BORDER;
        let value = least - 2.0 * PAD - KEY_W - ROW_GAP;
        assert!(value >= KEY_W, "a value's column {value} under its key's");
        let (_, cancel, ok) =
            footer_places(Rect::from_min_size(Pos2::ZERO, Vec2::new(least, 400.0)));
        assert!(natural[0] > 90.0, "Cancel's own width: {}", natural[0]);
        for (place, natural) in [cancel, ok].iter().zip(&natural) {
            assert!(place.width() >= *natural, "{place:?} under {natural}");
        }
    }

    #[test]
    fn a_footer_buttons_key_cap_is_8_after_its_words_and_bordered_2_at_its_bottom() {
        let place = Rect::from_min_size(Pos2::new(40.0, 30.0), Vec2::new(150.0, 26.0));
        let mut h = Harness::builder()
            .with_size(Vec2::new(240.0, 90.0))
            .build_ui(move |ui| {
                footer_button(ui, place, "Cancel", "Esc", Kind::Secondary, true);
            });
        theme::apply(&h.ctx);
        h.run_steps(2);
        let button = widget(&h, Role::Button, "Cancel");
        let words = text_shape(&h, "Cancel");
        let boxed = rects(&h)
            .into_iter()
            .find(|shape| {
                shape.fill == Color32::TRANSPARENT
                    && near(shape.rect.height(), KBD_H)
                    && button.contains_rect(shape.rect)
            })
            .expect("Esc's box");
        assert!(boxed.stroke.is_empty(), "Esc's box: {:?}", boxed.stroke);
        assert!(
            near(
                boxed.rect.left(),
                words.pos.x + words.galley.size().x + BTN_GAP + KBD_MARGIN
            ),
            "Esc at {:?}, Cancel's words at {:?}, {:?} wide",
            boxed.rect,
            words.pos,
            words.galley.size()
        );
        assert!(near(boxed.rect.center().y, button.center().y));
        kbd_border(
            &cap_border(&h, boxed.rect),
            boxed.rect,
            at_opacity(G750, KBD_OPACITY),
            "Esc",
        );
    }

    /// `body`: `font: 12px/16px`; `--icon`; `--r`; `--pad`; `.btn`'s 22.
    const FS: f32 = 12.0;
    const LH: f32 = 16.0;
    const ICON: f32 = 14.0;
    const PAD: f32 = 12.0;
    const BTN_H: f32 = 22.0;
    /// `.prop`: `grid-template-columns: 96px 1fr; gap: 8px`, `--row-h` high, unpadded in a
    /// modal's list; `.prop .k` Gray.550, `.prop .v` Gray.800.
    const KEY_W: f32 = 96.0;
    const ROW_GAP: f32 = 8.0;
    const ROW_H: f32 = 24.0;
    const G800: Color32 = Color32::from_rgb(0xe0, 0xdf, 0xdf);

    #[test]
    fn a_link_rows_words_follow_the_link_6_after_it_in_the_values_type() {
        // app.js's `featureProps` Profile: `<span class="link">Bracket profile</span> · 1
        // region` in `.prop .v`, a flex row with `gap: 6px` (the words' leading space a flex
        // item's, dropped): the link in `--info` where the value's column starts, then the
        // words 6 after it, in the body's type, Gray.800, on its line.
        let mut h = Harness::builder()
            .with_size(Vec2::new(320.0, 60.0))
            .build_ui(|ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                link_row_then(ui, "Profile", "Plate", Some("· 1 region"));
            });
        theme::apply(&h.ctx);
        h.run_steps(2);
        let key = text_shape(&h, "Profile");
        let link = text_shape(&h, "Plate");
        let words = text_shape(&h, "· 1 region");
        assert!(
            near(link.pos.x, key.pos.x + KEY_W + ROW_GAP),
            "the link at {:?}",
            link.pos
        );
        assert_eq!(colour(&link), theme::INFO);
        assert!(
            near(words.pos.x, link.pos.x + link.galley.size().x + 6.0),
            "the words at {:?}, the link at {:?}, {:?} wide",
            words.pos,
            link.pos,
            link.galley.size()
        );
        font(&words, FS, "the words");
        assert_eq!(colour(&words), G800);
        assert!(near(
            words.pos.y + words.galley.size().y / 2.0,
            link.pos.y + link.galley.size().y / 2.0
        ));
        assert!(h.query_by_role_and_label(Role::Link, "Plate").is_some());
    }

    #[test]
    fn a_modals_list_row_is_drawn_as_prop_its_value_8_after_the_keys_96() {
        let place = Rect::from_min_size(Pos2::new(40.0, 30.0), Vec2::new(300.0, 100.0));
        let outside = Color32::from_rgb(0xad, 0xbb, 0xff);
        let mut h = Harness::builder()
            .with_size(Vec2::new(400.0, 160.0))
            .build_ui(move |ui| {
                ui.scope_builder(UiBuilder::new().max_rect(place), |ui| {
                    list_row(ui, ("theirs", 0), "Drill", outside, "name · 5 → 3");
                });
            });
        theme::apply(&h.ctx);
        h.run_steps(2);
        let key = text_shape(&h, "Drill");
        let value = text_shape(&h, "name · 5 → 3");
        let middle = place.top() + ROW_H / 2.0;
        at(
            key.pos,
            Pos2::new(place.left(), middle - key.galley.size().y / 2.0),
            "the key",
        );
        at(
            value.pos,
            Pos2::new(
                place.left() + KEY_W + ROW_GAP,
                middle - value.galley.size().y / 2.0,
            ),
            "the value",
        );
        font(&key, FS, "the key");
        font(&value, FS, "the value");
        assert_eq!(colour(&key), outside);
        assert_eq!(colour(&value), G800);
    }

    /// `renderDialog`'s Clear: `.ab-btn` 18 square (`style="height:18px;min-width:18px"`),
    /// `--r-sm` round; `.ab-btn:hover:not(:disabled)` Gray.300 behind Gray.1000.
    /// `.selbox .chip`: 16 high, Gray.300, `padding: 0 5px; gap: 4px`.
    const CLEAR: f32 = 18.0;
    const CHIP_H: f32 = 16.0;
    const CHIP_GAP: f32 = 4.0;
    const G300: Color32 = Color32::from_rgb(0x2c, 0x2b, 0x2b);
    const G1000: Color32 = Color32::WHITE;

    /// A box of names' row listing `name`, `enabled` or not, drawn in `place`, its Remove
    /// button hovered if `hover`.
    fn listed_in(place: Rect, name: &'static str, enabled: bool, hover: bool) -> Harness<'static> {
        let mut h = Harness::builder()
            .with_size(Vec2::new(300.0, 120.0))
            .build_ui(move |ui| {
                ui.scope_builder(UiBuilder::new().max_rect(place), |ui| {
                    listed(ui, "row", Icon::SelEdge, name, enabled);
                });
            });
        theme::apply(&h.ctx);
        h.run_steps(2);
        if hover {
            h.get_by_role_and_label(Role::Button, &format!("Remove {name}"))
                .hover();
            h.run_steps(2);
        }
        h
    }

    #[test]
    fn a_listed_names_row_runs_from_the_pad_its_remove_button_18_square_at_its_right() {
        // `.prop`'s `padding: 0 var(--pad)`, `--row-h` high: the row's chip from 12 in, the
        // button 18 square, centred in the row, its right 12 in from the row's; the chip,
        // a name too long for the row cut short, ends a chip's gap (4) before the button.
        let place = Rect::from_min_size(Pos2::new(40.0, 30.0), Vec2::new(200.0, 60.0));
        let name = "k7f2qx3m.fillet.Edge111111111111111111111111111111111111";
        let h = listed_in(place, name, true, false);
        let button = widget(&h, Role::Button, &format!("Remove {name}"));
        sized(
            button,
            Rect::from_min_size(
                Pos2::new(
                    place.right() - PAD - CLEAR,
                    place.top() + (ROW_H - CLEAR) / 2.0,
                ),
                Vec2::splat(CLEAR),
            ),
            "the Remove button",
        );
        let chip = rects(&h)
            .into_iter()
            .find(|shape| shape.fill == G300 && near(shape.rect.height(), CHIP_H))
            .expect("the chip")
            .rect;
        assert!(
            near(chip.left(), place.left() + PAD),
            "the chip at {chip:?}"
        );
        // Cut to fit, it ends within a narrow digit's width (under 8) of where it may.
        let end = button.left() - CHIP_GAP;
        assert!(
            chip.right() <= end + egui::emath::GUI_ROUNDING && chip.right() > end - 8.0,
            "the chip at {chip:?}, the button at {button:?}"
        );
    }

    #[test]
    fn a_listed_names_remove_button_is_lit_when_hovered_only_if_its_on() {
        let place = Rect::from_min_size(Pos2::new(40.0, 30.0), Vec2::new(200.0, 60.0));
        let name = "k7f2qx3m.box.Edge3";
        for enabled in [true, false] {
            let h = listed_in(place, name, enabled, true);
            let button = Rect::from_min_size(
                Pos2::new(
                    place.right() - PAD - CLEAR,
                    place.top() + (ROW_H - CLEAR) / 2.0,
                ),
                Vec2::splat(CLEAR),
            );
            let lit: Vec<Color32> = fills_at(&h, button)
                .into_iter()
                .map(|(fill, _)| fill)
                .collect();
            let tint = icon_at(
                &h,
                Rect::from_center_size(button.center(), Vec2::splat(ICON)),
            );
            if enabled {
                assert_eq!(lit, [G300], "hovered, on");
                assert_eq!(tint, Some(G1000), "hovered, on");
            } else {
                assert!(lit.is_empty(), "hovered, off: {lit:?}");
                assert!(
                    tint.is_some_and(|tint| tint != G1000),
                    "hovered, off: {tint:?}"
                );
            }
        }
    }

    #[test]
    fn what_a_box_of_names_says_is_in_the_value_column_11_px_on_16_px_lines() {
        // `<div class="prop"><span></span><span class="err-text" style="font-size:11px;
        // white-space:normal">`: in the value's column, 12 + 96 + 8 in from the panel's
        // left, wrapped, each line `body`'s 16 high.
        let place = Rect::from_min_size(Pos2::new(40.0, 30.0), Vec2::new(260.0, 200.0));
        let text = "k7f2qx3m.box.Face1 is a face: a fillet takes edges, so select one of the \
                    edges of the body it's built on";
        let red = Color32::from_rgb(0xff, 0x38, 0x65);
        let mut h = Harness::builder()
            .with_size(Vec2::new(360.0, 260.0))
            .build_ui(move |ui| {
                ui.scope_builder(UiBuilder::new().max_rect(place), |ui| {
                    said(ui, text, red);
                });
            });
        theme::apply(&h.ctx);
        h.run_steps(2);
        let said = text_shape(&h, text);
        at(
            said.pos,
            Pos2::new(place.left() + PAD + KEY_W + ROW_GAP, place.top()),
            "what's said",
        );
        font(&said, 11.0, "what's said");
        assert_eq!(colour(&said), red);
        let lines = said.galley.rows.len();
        assert!(lines > 1, "what's said didn't wrap");
        assert!(
            near(said.galley.size().y, lines as f32 * LH),
            "{lines} lines {} high",
            said.galley.size().y
        );
    }

    #[test]
    fn the_changed_on_disk_card_is_drawn_as_feature_props_info_err_card() {
        // `featureProps`' card: `.err-card.info` (`margin: 8px var(--pad)`, 1 border, `--r`)
        // in `--info-card-bg` #111a2d bordered `--info-card-border` #2b3c66; `.ec-head`
        // (`padding: 8px 10px 4px; gap: 8px`): the reload glyph in `--info` #adbbff,
        // "Changed on disk" white; `.ec-body` (`padding: 0 10px 8px 32px`),
        // `--info-card-text` #dce3ff: what changed (`p`, `margin: 0 0 6px`), then
        // Mark as seen (`.btn.btn-ghost`). Every line 16 high.
        let place = Rect::from_min_size(Pos2::new(40.0, 30.0), Vec2::new(295.0, 300.0));
        let text = "Block · height · 10 → 11, and the radius of its fillet too, which wraps";
        let mut h = Harness::builder()
            .with_size(Vec2::new(400.0, 360.0))
            .build_ui(move |ui| {
                ui.scope_builder(UiBuilder::new().max_rect(place), |ui| {
                    outside_card(ui, text);
                });
            });
        theme::apply(&h.ctx);
        h.run_steps(2);
        let head_ink = Color32::from_rgb(0xad, 0xbb, 0xff);
        let ink = Color32::from_rgb(0xdc, 0xe3, 0xff);
        let top = place.top() + 8.0;
        let inner = Pos2::new(place.left() + PAD + 1.0, top + 1.0);
        let icon = Rect::from_min_size(inner + Vec2::new(10.0, 8.0), Vec2::splat(ICON));
        assert_eq!(icon_at(&h, icon), Some(head_ink), "the card's icon");
        let head = text_shape(&h, "Changed on disk");
        at(
            head.pos,
            Pos2::new(icon.right() + 8.0, icon.top()),
            "the head",
        );
        font(&head, FS, "the head");
        assert_eq!(colour(&head), Color32::WHITE);
        assert!(near(head.galley.size().y, LH), "the head's line");
        let said = text_shape(&h, text);
        at(
            said.pos,
            Pos2::new(inner.x + 32.0, icon.top() + LH + 4.0),
            "what changed",
        );
        font(&said, FS, "what changed");
        assert_eq!(colour(&said), ink);
        let lines = said.galley.rows.len();
        assert!(lines > 1, "what changed didn't wrap");
        assert!(near(said.galley.size().y, lines as f32 * LH), "its lines");
        let seen = widget(&h, Role::Button, "Mark as seen");
        assert!(near(seen.left(), said.pos.x), "{seen:?}");
        assert!(near(seen.top(), said.pos.y + said.galley.size().y + 6.0));
        assert!(near(seen.height(), BTN_H));
        let card = Rect::from_min_max(
            Pos2::new(place.left() + PAD, top),
            Pos2::new(place.right() - PAD, seen.bottom() + 8.0 + 1.0),
        );
        let fills = fills_at(&h, card);
        assert_eq!(
            fills,
            [(
                Color32::from_rgb(0x11, 0x1a, 0x2d),
                egui::CornerRadius::same(6)
            )],
            "the card"
        );
    }

    // ---- The error card's rows and buttons, against `errCard` and `.err-card`'s rules ----

    /// styles.css's `.err-card` and its parts.
    mod ec {
        use eframe::egui::Color32;

        /// `.err-card`: `margin: 8px var(--pad)`, `1px solid #5c001a`, on
        /// `--alert-red-bg: rgba(236, 0, 79, 0.18)` (255 × .18 = 45.9, 46).
        pub const MARGIN: f32 = 8.0;
        pub const BORDER: f32 = 1.0;
        pub const BG: Color32 = Color32::from_rgba_unmultiplied_const(236, 0, 79, 46);
        /// `.ec-head`: `padding: 8px 10px 4px`; `.ec-body`: `padding: 0 10px 8px 32px`,
        /// `#ffe2e5`; `.ec-body p { margin: 0 0 6px }`.
        pub const HEAD_TOP: f32 = 8.0;
        pub const SIDE: f32 = 10.0;
        pub const HEAD_BOTTOM: f32 = 4.0;
        pub const BODY_LEFT: f32 = 32.0;
        pub const BODY_BOTTOM: f32 = 8.0;
        pub const BODY_TEXT: Color32 = Color32::from_rgb(0xff, 0xe2, 0xe5);
        pub const P_MARGIN: f32 = 6.0;
        /// `.ec-kv`: `gap: 2px 8px; font-size: var(--fs-small); margin-bottom: 6px`, on
        /// `body`'s 16 px line.
        pub const ROW_GAP: f32 = 2.0;
        pub const COLUMN_GAP: f32 = 8.0;
        pub const KV_MARGIN: f32 = 6.0;
        pub const FS_SMALL: f32 = 11.0;
        /// `.mono { opacity: .7 }` (`the first N of M` as the ID's): 255 × .7 = 178.5, 179.
        pub const FADED_ALPHA: u8 = 179;
        /// `.el-chip`: `padding: 0 5px; border-radius: 3px; background: rgba(0,0,0,.35)`
        /// (255 × .35 = 89.25, 89); the chips `.join(' ')`ed.
        pub const CHIP_PADDING: f32 = 5.0;
        pub const CHIP_RADIUS: u8 = 3;
        pub const CHIP_BG: Color32 = Color32::from_rgba_unmultiplied_const(0, 0, 0, 89);
        /// `.ec-actions { display: flex; flex-wrap: wrap; gap: 6px }`.
        pub const ACTIONS_GAP: f32 = 6.0;
        /// The card's width in the properties panel: `--right-w: 296px` less `#right`'s
        /// `border-left: 1px`, less `margin: 8px var(--pad)` (`--pad: 12px`) at each side,
        /// 296 − 1 − 2 × 12 = 271, whatever it holds (`overflow: hidden`).
        pub const PANEL_WIDTH: f32 = 271.0;
    }

    /// `said`'s card, by `name`, offering `offer`, drawn in `place`.
    fn card_in(
        place: Rect,
        said: Said,
        name: Option<&'static str>,
        offer: Offer,
    ) -> Harness<'static> {
        let mut h = Harness::builder()
            .with_size(Vec2::new(place.right() + 40.0, place.bottom() + 40.0))
            .build_ui(move |ui| {
                ui.scope_builder(UiBuilder::new().max_rect(place), |ui| {
                    card(ui, &said, name, offer);
                });
            });
        theme::apply(&h.ctx);
        h.run_steps(2);
        h
    }

    /// The card's body in `place` (`.ec-body`'s inside): its left and right, and its top
    /// under a title `title` high.
    fn ec_body(place: Rect, title: f32) -> (f32, f32, f32) {
        let head_top = place.top() + ec::MARGIN + ec::BORDER + ec::HEAD_TOP;
        (
            place.left() + PAD + ec::BORDER + ec::BODY_LEFT,
            place.right() - PAD - ec::BORDER - ec::SIDE,
            head_top + title + ec::HEAD_BOTTOM,
        )
    }

    /// Where `shown`'s first glyph sits: its baseline, in the window.
    fn baseline(shown: &egui::epaint::TextShape) -> f32 {
        let row = &shown.galley.rows[0];
        shown.pos.y + row.pos.y + row.row.glyphs[0].pos.y
    }

    /// A space at `.ec-kv`'s 11 px, as the font sets it.
    fn space<S>(h: &Harness<'_, S>) -> f32 {
        h.ctx.fonts_mut(|fonts| {
            fonts
                .layout_no_wrap(
                    " ".to_owned(),
                    FontId::proportional(ec::FS_SMALL),
                    Color32::WHITE,
                )
                .size()
                .x
        })
    }

    /// The `.ec-kv` keys `keys` as painted, each from the body's left, 11 px on a 16 line in
    /// the accent: the left of the values' column, 8 after the widest.
    #[track_caller]
    fn values_left<S>(h: &Harness<'_, S>, keys: &[&str], body_left: f32) -> f32 {
        let mut column = 0.0f32;
        for key in keys {
            let shown = text_shape(h, key);
            font(&shown, ec::FS_SMALL, key);
            assert!(near(shown.galley.size().y, LH), "{key}'s line");
            assert!(near(shown.pos.x, body_left), "{key} at {:?}", shown.pos);
            assert_eq!(colour(&shown), Color32::from_rgb(0xff, 0x99, 0xa6), "{key}");
            column = column.max(shown.galley.size().x);
        }
        body_left + column + ec::COLUMN_GAP
    }

    /// Inline items laid out as CSS lays out words, from `left` to `right` on lines `line`
    /// apart: each `(rect, its line's top)` after the one before it, `gap` from it on its
    /// line, or, where it wouldn't fit there, first on the next, at `left` (the first on
    /// a line staying there however wide). How many lines they take.
    #[track_caller]
    fn flowed(
        items: &[(Rect, f32)],
        left: f32,
        right: f32,
        gap: f32,
        line: f32,
        what: &str,
    ) -> usize {
        let mut lines = 1;
        for pair in items.windows(2) {
            let ((before, before_line), (item, item_line)) = (pair[0], pair[1]);
            if near(item_line, before_line) {
                assert!(
                    near(item.left(), before.right() + gap),
                    "{what}: {item:?} not {gap} after {before:?}"
                );
                assert!(
                    item.right() <= right + 0.5,
                    "{what}: {item:?} past {right} on its line"
                );
            } else {
                lines += 1;
                assert!(
                    near(item_line, before_line + line),
                    "{what}: {item:?}'s line"
                );
                assert!(
                    near(item.left(), left),
                    "{what}: {item:?} not first on its line"
                );
                assert!(
                    before.right() + gap + item.width() > right,
                    "{what}: {item:?} wrapped, though it fit after {before:?} in {right}"
                );
            }
        }
        lines
    }

    /// The Elements chips of `names`, each as painted: its rect, and its line's top.
    #[track_caller]
    fn chips<S>(h: &Harness<'_, S>, names: &[&str]) -> Vec<(Rect, f32)> {
        names
            .iter()
            .map(|name| {
                let shown = text_shape(h, name);
                let size = shown.galley.size();
                let chip = Rect::from_min_size(
                    shown.pos - Vec2::new(ec::CHIP_PADDING, 0.0),
                    Vec2::new(size.x + 2.0 * ec::CHIP_PADDING, size.y),
                );
                assert_eq!(
                    fills_at(h, chip),
                    [(ec::CHIP_BG, egui::CornerRadius::same(ec::CHIP_RADIUS))],
                    "{name}'s chip"
                );
                // Centred on its 16 line.
                (chip, chip.center().y - LH / 2.0)
            })
            .collect()
    }

    /// The error card's place in a 296 wide properties panel (less its border).
    fn panel_place(height: f32) -> Rect {
        Rect::from_min_size(Pos2::new(40.0, 30.0), Vec2::new(295.0, height))
    }

    #[test]
    fn the_elements_chips_wrap_as_words_their_count_after_them_and_the_parameter_under_them() {
        // `.ec-kv`'s Elements: the chips `.join(' ')`ed in the value's column, wrapping as
        // words do, a name too long for the column first on its line however wide; then
        // "the first 8 of 12" at the ID's 70%; Parameter 2 under the last line.
        const LONG: &str = "k7f2qx3m.box.Edge12345678901234567";
        let names = [
            LONG, "Edge11", "Edge12", "Edge13", "Edge14", "Edge15", "Edge16", "Edge17",
        ];
        let said = Said::of(
            &silico_core::Error::new(silico_core::ErrorCode::ReferenceBroken, "Edges are gone")
                .with_feature("c0000001")
                .with_elements(names)
                .with_elements_total(12)
                .with_parameter("edges"),
        );
        let place = panel_place(400.0);
        let offer = Offer {
            edit: None,
            sketch: None,
            show: false,
        };
        let h = card_in(place, said, Some("Hole"), offer);
        let title = text_shape(&h, "Hole").galley.size().y;
        let (body_left, body_right, body_top) = ec_body(place, title);
        let message = text_shape(&h, "Edges are gone");
        at(message.pos, Pos2::new(body_left, body_top), "the message");
        assert_eq!(colour(&message), ec::BODY_TEXT);
        let rows_top = body_top + message.galley.size().y + ec::P_MARGIN;
        let values = values_left(&h, &["Feature", "Elements", "Parameter"], body_left);
        at(
            text_shape(&h, "Feature").pos,
            Pos2::new(body_left, rows_top),
            "Feature",
        );
        // The feature's name on the key's baseline (one line, one font and size); the ID
        // after it on that line, faded.
        let feature = text_shape(&h, "Hole c0000001");
        at(feature.pos, Pos2::new(values, rows_top), "the feature");
        assert!(near(feature.galley.size().y, LH), "the feature's line");
        assert!(
            near(baseline(&feature), baseline(&text_shape(&h, "Feature"))),
            "the name off the key's baseline"
        );
        let elements_top = rows_top + LH + ec::ROW_GAP;
        at(
            text_shape(&h, "Elements").pos,
            Pos2::new(body_left, elements_top),
            "Elements",
        );
        let mut items = chips(&h, &names);
        let first = items[0].0;
        assert!(
            first.width() > body_right - values,
            "{LONG}'s chip fits the column: the case is gone"
        );
        assert!(near(first.left(), values), "the first chip at {first:?}");
        assert!(near(items[0].1, elements_top), "the first chip's line");
        // The count, in the row's words faded as the ID is, on a 16 line.
        let more = text_shape(&h, "the first 8 of 12");
        font(&more, ec::FS_SMALL, "the count");
        assert!(near(more.galley.size().y, LH), "the count's line");
        assert_eq!(colour(&more).a(), ec::FADED_ALPHA);
        items.push((
            Rect::from_min_size(more.pos, more.galley.size()),
            more.pos.y,
        ));
        let lines = flowed(&items, values, body_right, space(&h), LH, "the elements");
        assert!(lines >= 3, "{lines} lines: the chips didn't wrap twice");
        // Parameter, 2 under the last line, its value on a 16 line.
        let last_line = items[items.len() - 1].1;
        let parameter_top = last_line + LH + ec::ROW_GAP;
        at(
            text_shape(&h, "Parameter").pos,
            Pos2::new(body_left, parameter_top),
            "Parameter",
        );
        let parameter = text_shape(&h, "edges");
        at(parameter.pos, Pos2::new(values, parameter_top), "edges");
        assert!(near(parameter.galley.size().y, LH), "edges' line");
        font(&parameter, ec::FS_SMALL, "edges");
    }

    #[test]
    fn a_chip_that_just_fits_after_another_stays_on_its_line() {
        // Two chips and the space between them exactly as wide as the value's column: on
        // one line (CSS breaks a line only where the next word overflows it).
        let names = ["Edge11", "Edge2"];
        let said = || {
            Said::of(
                &silico_core::Error::new(silico_core::ErrorCode::ReferenceBroken, "Gone")
                    .with_feature("c0000001")
                    .with_elements(names),
            )
        };
        let offer = Offer::default();
        // Measured in a panel wide enough for both.
        let wide = card_in(panel_place(300.0), said(), Some("Hole"), offer);
        let measured = chips(&wide, &names);
        let column = ["Feature", "Elements"]
            .iter()
            .map(|key| text_shape(&wide, key).galley.size().x)
            .fold(0.0f32, f32::max);
        let both = measured[0].0.width() + space(&wide) + measured[1].0.width();
        // The panel the two fill: the card's margins, border and body padding, the keys'
        // column and its gap, and the two.
        let width =
            both + column + ec::COLUMN_GAP + 2.0 * (PAD + ec::BORDER) + ec::BODY_LEFT + ec::SIDE;
        let place = Rect::from_min_size(Pos2::new(40.0, 30.0), Vec2::new(width, 300.0));
        let h = card_in(place, said(), Some("Hole"), offer);
        let (body_left, body_right, _) = ec_body(place, LH);
        let values = values_left(&h, &["Feature", "Elements"], body_left);
        assert_eq!(body_right - values, both, "the column, the two exactly");
        let items = chips(&h, &names);
        assert_eq!(
            flowed(&items, values, body_right, space(&h), LH, "the chips"),
            1
        );
    }

    #[test]
    fn an_id_alone_is_on_the_rows_16_line_and_every_element_named_gives_no_count() {
        // A card for a feature the timeline doesn't list: its Feature row the ID alone
        // (`f ? f.name : pr.feature`), `.mono` on the row's 16 line (`body`'s line-height,
        // whatever the font's own); its one element named,
        // of one, so no count.
        let said = Said::of(
            &silico_core::Error::new(silico_core::ErrorCode::KernelFailed, "Fillet failed")
                .with_feature("c0000001")
                .with_elements(["Edge3"]),
        );
        let place = panel_place(300.0);
        let h = card_in(place, said, None, Offer::default());
        let ids: Vec<_> = painted(&h)
            .into_iter()
            .filter_map(|shape| match shape {
                egui::Shape::Text(shown) if shown.galley.text() == "c0000001" => Some(shown),
                _ => None,
            })
            .collect();
        // The title (the ID, as the Feature row falls back) and the row's value.
        assert_eq!(ids.len(), 2, "the ID painted {} times", ids.len());
        let value = ids
            .iter()
            .find(|shown| {
                shown.galley.job.sections[0].format.font_id.family == egui::FontFamily::Monospace
            })
            .expect("the ID in `.mono`");
        assert!(near(value.galley.size().y, LH), "the ID's line");
        let texts: Vec<String> = painted(&h)
            .into_iter()
            .filter_map(|shape| match shape {
                egui::Shape::Text(shown) => Some(shown.galley.text().to_owned()),
                _ => None,
            })
            .collect();
        assert!(
            !texts.iter().any(|text| text.starts_with("the first")),
            "{texts:?}"
        );
    }

    /// The card's buttons, in order, as the accessibility tree has them: each rect and its
    /// line's top.
    fn buttons<S>(h: &Harness<'_, S>, labels: &[&str]) -> Vec<(Rect, f32)> {
        labels
            .iter()
            .map(|label| {
                let rect = widget(h, Role::Button, label);
                assert!(near(rect.height(), BTN_H), "{label}: {rect:?}");
                (rect, rect.top())
            })
            .collect()
    }

    #[test]
    fn the_cards_buttons_wrap_as_ec_actions_flex_wrap_and_the_card_ends_8_under_them() {
        // `docProps`' card: Edit Hole, Show in timeline, and Copy as JSON, too wide together
        // for the body, wrapping (`flex-wrap: wrap; gap: 6px`): a line 22 high, the next 6
        // under it; the card's frame to 8 under the last (`.ec-body`'s padding) and its
        // border. Then a name so long its Edit is wider than the body: first on its line,
        // and cut off at the card's border, the card the panel's width (`overflow: hidden`).
        for name in [
            "Hole",
            "Hole through the whole block for the long mounting bolt",
        ] {
            let said = Said::of(
                &silico_core::Error::new(
                    silico_core::ErrorCode::InvalidInput,
                    "The tool names no feature",
                )
                .with_feature("c0000001"),
            );
            let place = panel_place(400.0);
            let offer = Offer {
                edit: Some(false),
                sketch: None,
                show: true,
            };
            let h = card_in(place, said, Some(name), offer);
            let titles: Vec<f32> = painted(&h)
                .into_iter()
                .filter_map(|shape| match shape {
                    egui::Shape::Text(shown) if shown.galley.text() == name => {
                        Some(shown.galley.size().y)
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(titles.len(), 1, "{name}'s title");
            let (body_left, body_right, body_top) = ec_body(place, titles[0]);
            let message = text_shape(&h, "The tool names no feature");
            let rows_top = body_top + message.galley.size().y + ec::P_MARGIN;
            let feature = text_shape(&h, &format!("{name} c0000001"));
            let actions_top = rows_top + feature.galley.size().y.max(LH) + ec::KV_MARGIN;
            let edit = format!("Edit {name}");
            let items = buttons(&h, &[&edit, "Show in timeline", "Copy as JSON"]);
            at(
                items[0].0.left_top(),
                Pos2::new(body_left, actions_top),
                &edit,
            );
            let lines = flowed(
                &items,
                body_left,
                body_right,
                ec::ACTIONS_GAP,
                BTN_H + ec::ACTIONS_GAP,
                name,
            );
            assert!(lines >= 2, "{name}: the buttons didn't wrap");
            let last = items[items.len() - 1].0;
            let card = Rect::from_min_max(
                Pos2::new(place.left() + PAD, place.top() + ec::MARGIN),
                Pos2::new(
                    place.right() - PAD,
                    last.bottom() + ec::BODY_BOTTOM + ec::BORDER,
                ),
            );
            let frames: Vec<Rect> = rects(&h)
                .into_iter()
                .filter(|shape| shape.fill == ec::BG)
                .map(|shape| shape.rect)
                .collect();
            let [frame] = frames.as_slice() else {
                panic!("{name}'s cards: {frames:?}")
            };
            // The panel's width, an Edit wider than the body or not (`overflow: hidden`).
            assert!(
                near(frame.width(), ec::PANEL_WIDTH),
                "{name}'s card {} wide, not {}",
                frame.width(),
                ec::PANEL_WIDTH
            );
            assert!(
                near_rect(*frame, card),
                "{name}'s card: {frame:?}, not {card:?}"
            );
            // An Edit wider than the body overflows it, and is cut off at the card's border.
            let edit_rect = items[0].0;
            if name != "Hole" {
                assert!(
                    edit_rect.right() > frame.right(),
                    "{name}: {edit_rect:?} fits the card {frame:?}: the case is gone"
                );
            }
            let fills: Vec<Rect> = h
                .output()
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::Rect(shape) if near_rect(shape.rect, edit_rect) => {
                        Some(clipped.clip_rect)
                    }
                    _ => None,
                })
                .collect();
            let [clip] = fills.as_slice() else {
                panic!("{edit}'s fills: {fills:?}")
            };
            assert!(
                near(clip.right(), frame.right() - ec::BORDER),
                "{edit} clipped at {clip:?}, not at the card's border at {}",
                frame.right() - ec::BORDER
            );
        }
    }

    #[test]
    fn a_button_that_just_fits_after_another_stays_on_its_line() {
        // Edit Hole, the gap, and Show in timeline exactly as wide as the body: Show stays
        // on Edit's line, Copy as JSON on the next.
        let said = || {
            Said::of(
                &silico_core::Error::new(silico_core::ErrorCode::InvalidInput, "No tool")
                    .with_feature("c0000001"),
            )
        };
        let offer = Offer {
            edit: Some(false),
            sketch: None,
            show: true,
        };
        let labels = ["Edit Hole", "Show in timeline", "Copy as JSON"];
        let wide = card_in(
            Rect::from_min_size(Pos2::new(40.0, 30.0), Vec2::new(600.0, 300.0)),
            said(),
            Some("Hole"),
            offer,
        );
        let measured = buttons(&wide, &labels);
        let both = measured[0].0.width() + ec::ACTIONS_GAP + measured[1].0.width();
        let width = both + 2.0 * (PAD + ec::BORDER) + ec::BODY_LEFT + ec::SIDE;
        let place = Rect::from_min_size(Pos2::new(40.0, 30.0), Vec2::new(width, 300.0));
        let h = card_in(place, said(), Some("Hole"), offer);
        let (body_left, body_right, _) = ec_body(place, LH);
        assert_eq!(body_right - body_left, both, "the body, the two exactly");
        let items = buttons(&h, &labels);
        assert!(near(items[1].1, items[0].1), "Show wrapped: {items:?}");
        assert_eq!(
            flowed(
                &items,
                body_left,
                body_right,
                ec::ACTIONS_GAP,
                BTN_H + ec::ACTIONS_GAP,
                "the buttons"
            ),
            2
        );
    }

    #[test]
    fn a_chip_keeps_a_name_of_34_characters_whole_and_cuts_a_longer_one_to_32_by_characters() {
        // 34 characters: whole.
        let whole = "k7f2qx3m.box.Edge12345678901234567";
        assert_eq!(whole.chars().count(), 34);
        assert_eq!(chip_text(whole), "k7f2qx3m.box.Edge12345678901234567");
        // 35: its first 32, then an ellipsis.
        let long = "k7f2qx3m.box.Edge123456789012345678";
        assert_eq!(long.chars().count(), 35);
        assert_eq!(chip_text(long), "k7f2qx3m.box.Edge123456789012345…");
        // 35 characters of two bytes each (70 bytes): cut at the 32nd character, not the
        // 32nd byte, and a name of 34 such characters (68 bytes) kept whole.
        let wide = "é".repeat(35);
        assert_eq!(chip_text(&wide), format!("{}…", "é".repeat(32)));
        assert_eq!(chip_text(&"é".repeat(34)), "é".repeat(34));
    }

    /// `.prop .v`: `display: flex; gap: 6px`; `.prop .v .copy { margin-left: auto }`.
    const V_GAP: f32 = 6.0;
    /// `--info`, `.link`'s.
    const INFO: Color32 = Color32::from_rgb(0xad, 0xbb, 0xff);

    #[test]
    fn a_copy_rows_value_too_long_is_cut_short_6_before_its_copy_icon_at_the_rows_right() {
        // `.prop` in a 295 wide panel, `--pad` in each side: the copy icon (`--icon`) at the
        // value's right, centred on the row; the value from 12 + 96 + 8 in, a name too long
        // for its column cut short with an ellipsis, ending within a glyph of `.mono`'s 11 px
        // (under 8) of 6 before the icon (`gap: 6px`), never past that.
        let place = Rect::from_min_size(Pos2::new(40.0, 30.0), Vec2::new(295.0, 60.0));
        let name = "k7f2qx3m.fillet.Edge111111111111111111111111111111111111111111";
        let mut h = Harness::builder()
            .with_size(Vec2::new(400.0, 120.0))
            .build_ui(move |ui| {
                ui.scope_builder(UiBuilder::new().max_rect(place), |ui| {
                    copy_row(ui, "Stable name", name);
                });
            });
        theme::apply(&h.ctx);
        h.run_steps(2);
        let copy = widget(&h, Role::Button, "Copy");
        sized(
            copy,
            Rect::from_min_size(
                Pos2::new(
                    place.right() - PAD - ICON,
                    place.top() + (ROW_H - ICON) / 2.0,
                ),
                Vec2::splat(ICON),
            ),
            "the copy button",
        );
        let shown = text_shape(&h, name);
        let left = place.left() + PAD + KEY_W + ROW_GAP;
        assert!(near(shown.pos.x, left), "the value at {:?}", shown.pos);
        let whole = h.ctx.fonts_mut(|fonts| {
            fonts
                .layout_no_wrap(name.to_owned(), FontId::monospace(11.0), Color32::WHITE)
                .size()
                .x
        });
        assert!(
            left + whole > copy.right(),
            "{name} fits the row: the case is gone"
        );
        let right = shown.pos.x + shown.galley.size().x;
        let end = copy.left() - V_GAP;
        assert!(
            right <= end + egui::emath::GUI_ROUNDING && right > end - 8.0,
            "the value ends at {right}, the copy icon at {copy:?}"
        );
        // Cut with an ellipsis on its one line, never wrapped; whole in the accessibility
        // tree, as Copy copies it.
        assert!(shown.galley.elided);
        assert_eq!(shown.galley.rows.len(), 1);
        let last = shown
            .galley
            .rows
            .last()
            .and_then(|row| row.glyphs.last())
            .map(|glyph| glyph.chr);
        assert_eq!(last, Some('…'));
        assert!(h.query_by_label(name).is_some());
        // Hovered: its whole value, once (the prototype's one `title`), never egui's own
        // tooltip for a cut label beside it.
        h.ctx
            .all_styles_mut(|style| style.interaction.tooltip_delay = 0.0);
        h.get_by_label(name).hover();
        h.run_steps(3);
        let said = painted(&h)
            .into_iter()
            .filter(|shape| matches!(shape, egui::Shape::Text(text) if text.galley.text() == name))
            .count();
        assert_eq!(said, 2, "the value and one tooltip");
    }

    #[test]
    fn a_text_rows_long_key_and_value_are_each_cut_short_within_their_column() {
        // `.prop .k` and `.prop .v`: `overflow: hidden; text-overflow: ellipsis; white-space:
        // nowrap`. In a 295 wide panel, a key longer than its 96 and a value longer than the
        // rest: each one line, cut with an ellipsis, ending within its own column.
        let place = Rect::from_min_size(Pos2::new(40.0, 30.0), Vec2::new(295.0, 60.0));
        let key = "A key far too long for its column of ninety-six";
        let value =
            "p0000001.pad.Edge(G s0000001.sketch.Vertex.pa000001, G s0000001.sketch.Edge.na000002)";
        let mut h = Harness::builder()
            .with_size(Vec2::new(400.0, 120.0))
            .build_ui(move |ui| {
                ui.scope_builder(UiBuilder::new().max_rect(place), |ui| {
                    text_row(ui, key, body(value, theme::PROPERTY_VALUE));
                });
            });
        theme::apply(&h.ctx);
        h.run_steps(2);
        for (text, right) in [
            (key, place.left() + PAD + KEY_W),
            (value, place.right() - PAD),
        ] {
            let shown = text_shape(&h, text);
            assert!(shown.galley.elided, "{text} cut");
            assert_eq!(shown.galley.rows.len(), 1, "{text} on one line");
            let end = shown.pos.x + shown.galley.size().x;
            // Cut at its column's right, within a glyph (under 8 at 11 and 12 px), never
            // short of that, nor past it.
            assert!(
                end <= right + egui::emath::GUI_ROUNDING && end > right - 8.0,
                "{text} ends at {end}, not within a glyph of its column's {right}"
            );
        }
        // The value cut, hovered: its whole text, egui's one tooltip.
        h.ctx
            .all_styles_mut(|style| style.interaction.tooltip_delay = 0.0);
        h.get_by_label(value).hover();
        h.run_steps(3);
        let said = painted(&h)
            .into_iter()
            .filter(|shape| matches!(shape, egui::Shape::Text(text) if text.galley.text() == value))
            .count();
        assert_eq!(said, 2, "the value and one tooltip");
    }

    #[test]
    fn a_link_is_info_at_rest_and_white_and_underlined_hovered() {
        // `.link { color: var(--info) }`, `.link:hover { color: #fff; text-decoration:
        // underline }`: a line under its words hovered, a pixel thick (a browser's at 12 px),
        // in their white; none at rest.
        let place = Rect::from_min_size(Pos2::new(40.0, 30.0), Vec2::new(295.0, 60.0));
        let mut h = Harness::builder()
            .with_size(Vec2::new(400.0, 120.0))
            .build_ui(move |ui| {
                ui.scope_builder(UiBuilder::new().max_rect(place), |ui| {
                    link_row(ui, "Made by", "Block");
                });
            });
        theme::apply(&h.ctx);
        h.run_steps(2);
        let shown = text_shape(&h, "Block");
        assert_eq!(colour(&shown), INFO, "at rest");
        assert_eq!(
            shown.galley.job.sections[0].format.underline,
            Stroke::NONE,
            "at rest"
        );
        h.get_by_role_and_label(Role::Link, "Block").hover();
        h.run_steps(2);
        let shown = text_shape(&h, "Block");
        assert_eq!(colour(&shown), Color32::WHITE, "hovered");
        assert_eq!(
            shown.galley.job.sections[0].format.underline,
            Stroke::new(1.0, Color32::WHITE),
            "hovered"
        );
    }

    /// `selectionProps`' buttons: `display: flex; gap: 6px; padding: 10px var(--pad);
    /// flex-wrap: wrap`.
    const BUTTONS_PADDING: f32 = 10.0;
    const BUTTONS_GAP: f32 = 6.0;

    #[test]
    fn a_views_buttons_share_a_line_they_just_fit_inside_its_padding_and_wrap_a_point_narrower() {
        // Fillet and Edit Block, measured in a wide row; then a row exactly as wide as the
        // two, the gap, and `--pad` at each side: on one line, Fillet 12 in and 10 down, Edit
        // Block 6 after it. A point narrower, Edit Block wraps, first on the next line, 6
        // under Fillet.
        let labels = ["Fillet", "Edit Block"];
        let drawn = |width: f32| {
            let place = Rect::from_min_size(Pos2::new(40.0, 30.0), Vec2::new(width, 100.0));
            let mut h = Harness::builder()
                .with_size(Vec2::new(width + 80.0, 160.0))
                .build_ui(move |ui| {
                    ui.scope_builder(UiBuilder::new().max_rect(place), |ui| {
                        super::buttons(
                            ui,
                            &[
                                modal::Button::new("Fillet", Kind::Secondary).icon(Icon::Fillet),
                                modal::Button::new("Edit Block", Kind::Ghost).icon(Icon::Edit),
                            ],
                        );
                    });
                });
            theme::apply(&h.ctx);
            h.run_steps(2);
            let [fillet, edit] = labels.map(|label| widget(&h, Role::Button, label));
            (place, fillet, edit)
        };
        let (_, fillet, edit) = drawn(600.0);
        let both = fillet.width() + BUTTONS_GAP + edit.width();
        let width = both + 2.0 * PAD;
        let (place, fillet, edit) = drawn(width);
        at(
            fillet.min,
            Pos2::new(place.left() + PAD, place.top() + BUTTONS_PADDING),
            "Fillet",
        );
        at(
            edit.min,
            Pos2::new(fillet.right() + BUTTONS_GAP, fillet.top()),
            "Edit Block, just fitting",
        );
        let (place, fillet, edit) = drawn(width - 1.0);
        at(
            fillet.min,
            Pos2::new(place.left() + PAD, place.top() + BUTTONS_PADDING),
            "Fillet",
        );
        at(
            edit.min,
            Pos2::new(place.left() + PAD, fillet.bottom() + BUTTONS_GAP),
            "Edit Block, wrapped",
        );
    }

    /// `--blue`, `.selbox.active`'s left border.
    const BLUE: Color32 = Color32::from_rgb(0x18, 0x6a, 0xdd);
    /// A name too long for any box here: cut short wherever it's drawn.
    const LONG: &str = "m3tq8v0z.cut.Edge(G k7f2qx3m.box.Face5, G a91cw0de.cylinder.Face1)";

    /// What `add` draws in a `width` by `height` place at (40, 30), two frames on.
    fn drawn_in(
        width: f32,
        height: f32,
        add: impl Fn(&mut Ui) + 'static,
    ) -> (Rect, Harness<'static>) {
        let place = Rect::from_min_size(Pos2::new(40.0, 30.0), Vec2::new(width, height));
        let mut h = Harness::builder()
            .with_size(Vec2::new(width + 80.0, height + 60.0))
            .build_ui(move |ui| {
                ui.scope_builder(UiBuilder::new().max_rect(place), |ui| add(ui));
            });
        theme::apply(&h.ctx);
        h.run_steps(2);
        (place, h)
    }

    /// The width `shown` was laid out to wrap or cut at.
    fn laid_out_in(shown: &egui::epaint::TextShape) -> f32 {
        shown.galley.job.wrap.max_width
    }

    #[test]
    fn an_active_selection_boxs_chip_sits_inside_its_border_and_padding_its_name_cut_short() {
        // styles.css: `.selbox { min-height: 22px; display: flex; align-items: center;
        // padding: 0 4px 0 6px; border-left: 2px solid }`, `.selbox.active { border-left-color:
        // var(--blue) }`, inside its `--r-sm` corners; `.selbox .chip { max-width: 100%;
        // padding: 0 5px; gap: 4px; height: 16px; border-radius: 3px; background: var(--g300);
        // color: var(--g800); text-overflow: ellipsis }`, its icon `--icon`, 14. A box 200
        // wide at (40, 30): the chip from 40 + 2 + 6 = 48, 3 down (16 centred on 22), its
        // icon at 48 + 5 = 53, 34 (14 centred on the chip's middle, 41), its name at
        // 53 + 14 + 4 = 71, centred on 41; the name cut at the content's 200 − 2 − 6 − 4 =
        // 188, less the chip's padding, icon, and gap, 188 − 10 − 14 − 4 = 160.
        let (place, h) = drawn_in(200.0, 22.0, |ui| {
            selection_box(ui, true, Icon::Body, Some(LONG), "Select an edge");
        });
        assert_eq!(
            fills_at(&h, Rect::from_min_size(place.min, Vec2::new(2.0, 22.0))),
            [(
                BLUE,
                egui::CornerRadius {
                    nw: 4,
                    sw: 4,
                    ne: 0,
                    se: 0
                }
            )],
            "the active box's left border"
        );
        let name = text_shape(&h, LONG);
        assert!(name.galley.elided, "the name isn't cut");
        assert!(
            near(laid_out_in(&name), 160.0),
            "the name cut at {}",
            laid_out_in(&name)
        );
        let chip = Rect::from_min_size(
            Pos2::new(48.0, 33.0),
            Vec2::new(5.0 + 14.0 + 4.0 + name.galley.size().x + 5.0, 16.0),
        );
        assert_eq!(
            fills_at(&h, chip),
            [(G300, egui::CornerRadius::same(3))],
            "the chip"
        );
        assert_eq!(
            icon_at(
                &h,
                Rect::from_min_size(Pos2::new(53.0, 34.0), Vec2::splat(14.0))
            ),
            Some(G800),
            "the chip's icon"
        );
        at(
            name.pos,
            Pos2::new(71.0, 41.0 - name.galley.size().y / 2.0),
            "the chip's name",
        );
    }

    #[test]
    fn a_selects_words_are_cut_4_short_of_its_arrow_and_its_menu_marks_the_chosen_one() {
        // styles.css: `.field { height: 22px; border: 1px solid transparent }`, `.field.select
        // { padding: 0 6px; justify-content: space-between; gap: 4px }`, its arrow `width:
        // 10px; height: 10px`. A select 160 wide at (40, 30), its row 22 high: its content
        // from 47 to 193, the arrow 10 square at its right, 183, centred on 41; its words
        // from 47, cut 4 short of the arrow, at 183 − 4 − 47 = 132.
        let options = ["Blind".to_owned(), LONG.to_owned()];
        let chosen = options.clone();
        let (_, mut h) = drawn_in(160.0, 22.0, move |ui| {
            select(ui, "Extent", &chosen, 1, true);
        });
        assert_eq!(
            icon_at(
                &h,
                Rect::from_min_size(Pos2::new(183.0, 36.0), Vec2::splat(10.0))
            ),
            Some(theme::SELECT_ARROW),
            "the arrow"
        );
        let words = text_shape(&h, LONG);
        assert!(words.galley.elided, "the words aren't cut");
        assert!(
            near(laid_out_in(&words), 132.0),
            "the words cut at {}",
            laid_out_in(&words)
        );
        at(
            words.pos,
            Pos2::new(47.0, 41.0 - words.galley.size().y / 2.0),
            "the words",
        );
        // Opened, its menu lists both, the chosen one, the second, marked as chosen alone.
        h.get_by_role_and_label(Role::ComboBox, "Extent").click();
        h.run_steps(2);
        use egui::accesskit::Toggled;
        use egui_kittest::kittest::NodeT;
        for (option, want) in [(&options[0], Toggled::False), (&options[1], Toggled::True)] {
            let toggled = h
                .get_by_role_and_label(Role::Button, option)
                .accesskit_node()
                .toggled();
            assert_eq!(toggled, Some(want), "{option}");
        }
    }

    #[test]
    fn a_heads_words_are_cut_at_the_pad_short_of_its_right() {
        // styles.css: `.prop-head { display: flex; align-items: center; gap: 8px; padding:
        // 6px var(--pad) 8px }`, its icon box 28 wide. A head 240 wide at (40, 30): its words
        // from 40 + 12 + 28 + 8 = 88 to 280 − 12 = 268, so a title is cut at 180.
        let (_, h) = drawn_in(240.0, 60.0, |ui| {
            head(
                ui,
                Icon::Fillet,
                LONG,
                body("Fillet · 2 edges", theme::PROPERTY_HEAD_SUB),
            );
        });
        let title = text_shape(&h, LONG);
        assert!(title.galley.elided, "the title isn't cut");
        assert!(
            near(laid_out_in(&title), 180.0),
            "the title cut at {}",
            laid_out_in(&title)
        );
        assert!(near(title.pos.x, 88.0), "the title at {:?}", title.pos);
    }

    #[test]
    fn a_panel_titles_words_are_cut_6_short_of_its_button_6_from_its_right() {
        // styles.css: `.panel-title { height: var(--title-h); display: flex; gap: 6px;
        // padding: 0 6px 0 var(--pad) }`, `.panel-title .ab-btn { height: 20px; min-width:
        // 20px }`. A title 200 wide at (40, 30), with no icon: its button from 240 − 6 − 20
        // = 214 to 234, centred on its 24; its words from 52, cut 6 short of the button, at
        // 214 − 6 − 52 = 156.
        let (_, h) = drawn_in(200.0, 24.0, |ui| {
            title_with(
                ui,
                None,
                LONG,
                Some(PanelButton {
                    icon: Icon::Close,
                    label: "Collapse",
                    tip: "Collapse the browser".to_owned(),
                }),
            );
        });
        sized(
            widget(&h, Role::Button, "Collapse"),
            Rect::from_min_size(Pos2::new(214.0, 32.0), Vec2::splat(20.0)),
            "the title's button",
        );
        let shown = LONG.to_uppercase();
        let words = text_shape(&h, &shown);
        assert!(words.galley.elided, "the title isn't cut");
        assert!(
            near(laid_out_in(&words), 156.0),
            "the title cut at {}",
            laid_out_in(&words)
        );
        assert!(near(words.pos.x, 52.0), "the title at {:?}", words.pos);
    }

    #[test]
    fn a_sections_rule_runs_6_after_its_words_to_the_pad_and_isnt_drawn_with_no_room() {
        // styles.css: `.section { padding: 6px var(--pad) 2px; display: flex; align-items:
        // center; gap: 6px }`, `.section::after { content: ""; flex: 1; height: 1px }`. A
        // section 300 wide at (40, 30): its words from 52, centred on its 16 line, 36 to 52;
        // its rule from 6 after them to 340 − 12 = 328, on the line's middle, 44. Then a
        // section as wide as its words, the gap, and the pad at each side: the rule has no
        // room, and nothing of it is drawn.
        let rules = |h: &Harness<'_>| -> Vec<[Pos2; 2]> {
            painted(h)
                .into_iter()
                .filter_map(|shape| match shape {
                    egui::Shape::LineSegment { points, .. } => Some(points),
                    _ => None,
                })
                .collect()
        };
        let (_, h) = drawn_in(300.0, 24.0, |ui| section(ui, "Health"));
        let words = widget(&h, Role::Label, "HEALTH");
        assert!(near(words.left(), 52.0), "the words at {words:?}");
        assert!(near(words.center().y, 44.0), "the words at {words:?}");
        let rule = rules(&h);
        assert_eq!(rule.len(), 1, "{rule:?}");
        at(
            rule[0][0],
            Pos2::new(words.right() + 6.0, 44.0),
            "the rule's start",
        );
        at(rule[0][1], Pos2::new(328.0, 44.0), "the rule's end");
        let width = words.right() - 40.0 + 6.0 + 12.0;
        let (_, h) = drawn_in(width, 24.0, |ui| section(ui, "Health"));
        assert_eq!(widget(&h, Role::Label, "HEALTH"), words);
        assert_eq!(rules(&h), Vec::<[Pos2; 2]>::new());
    }

    /// A card with two candidates for a broken edge, unranked, each row's Use offered, the
    /// second marked (the canvas's pointer over its edge), drawn while `shown` is.
    fn candidates_card(
        shown: std::rc::Rc<std::cell::Cell<bool>>,
        hovered: CardSeen,
    ) -> Harness<'static> {
        let error = silico_core::Error::new(
            silico_core::ErrorCode::ReferenceBroken,
            "An edge the fillet names is gone",
        )
        .with_feature("f0000001")
        .with_candidates(CANDIDATES);
        let said = Said::of(&error);
        let repair = Repair {
            broken: Broken {
                feature: FeatureId::new("f0000001").unwrap(),
                place: 0,
                name: "k7f2qx3m.box.Edge3".to_owned(),
                candidates: CANDIDATES.map(str::to_owned).to_vec(),
                read: silico_core::command::Revision::OPENED,
            },
            remove: Ok(()),
            marked: Some(CANDIDATES[1].to_owned()),
        };
        let place = panel_place(500.0);
        let mut h = Harness::builder()
            .with_size(Vec2::new(place.right() + 40.0, place.bottom() + 40.0))
            .build_ui(move |ui| {
                if shown.get() {
                    ui.scope_builder(UiBuilder::new().max_rect(place), |ui| {
                        let out = repair_card(
                            ui,
                            &said,
                            Some("Fillet1"),
                            Offer::default(),
                            Some(&repair),
                        );
                        hovered.set(out.hovered);
                    });
                }
            });
        theme::apply(&h.ctx);
        h.run_steps(2);
        h
    }

    /// What a card's drawing last gave as the candidate the pointer is over.
    type CardSeen = std::rc::Rc<std::cell::Cell<Option<String>>>;

    const CANDIDATES: [&str; 2] = ["k7f2qx3m.box.Edge2", "k7f2qx3m.box.Edge4"];

    #[test]
    fn a_candidates_row_centres_its_name_and_use_in_its_padding_lit_while_its_edge_is_marked() {
        // styles.css: `.cand { display: flex; align-items: center; gap: 8px; padding: 5px
        // 6px; border-radius: var(--r-sm); background: rgba(0,0,0,.25) }` (255 × .25 =
        // 63.75, 64), `.cand:hover { background: rgba(255,255,255,.08) }` (20.4, 20), as the
        // marked one is lit; `.btn { height: 22px }`. Each row 22 + 2 × 5 = 32 high: its name,
        // 16 high, from 6 in and 5 + (22 − 16) / 2 = 8 down; its Use 22 high, 5 down, 6 from
        // its right.
        let h = candidates_card(
            std::rc::Rc::new(std::cell::Cell::new(true)),
            CardSeen::default(),
        );
        let unlit = Color32::from_rgba_unmultiplied(0, 0, 0, 64);
        let lit = Color32::from_rgba_unmultiplied(255, 255, 255, 20);
        let mut rows: Vec<egui::epaint::RectShape> = rects(&h)
            .into_iter()
            .filter(|shape| shape.fill == unlit || shape.fill == lit)
            .collect();
        rows.sort_by(|a, b| a.rect.top().total_cmp(&b.rect.top()));
        assert_eq!(
            rows.iter().map(|row| row.fill).collect::<Vec<_>>(),
            [unlit, lit],
            "the rows, the second marked"
        );
        for (row, candidate) in rows.iter().zip(CANDIDATES) {
            let row = row.rect;
            assert!(near(row.height(), 32.0), "{candidate}'s row {row:?}");
            let name = text_shape(&h, candidate);
            assert!(near(name.galley.size().y, 16.0), "{candidate}'s line");
            at(
                name.pos,
                Pos2::new(row.left() + 6.0, row.top() + 8.0),
                candidate,
            );
            let used = widget(&h, Role::Button, &format!("Use {candidate}"));
            assert!(
                near(used.right(), row.right() - 6.0),
                "{candidate}'s Use {used:?}"
            );
            assert!(
                near(used.top(), row.top() + 5.0),
                "{candidate}'s Use {used:?}"
            );
            assert!(near(used.height(), 22.0), "{candidate}'s Use {used:?}");
        }
    }

    #[test]
    fn a_candidate_drawn_under_the_pointer_is_said_hovered_the_frame_its_row_appears() {
        // The pointer over where the second candidate's row is drawn, while no card is: the
        // first frame the card is drawn again, that candidate is the one the pointer is over
        // (the row's place is this frame's; egui's own hover is of the frame before, which
        // had no row).
        let shown = std::rc::Rc::new(std::cell::Cell::new(true));
        let hovered = CardSeen::default();
        let mut h = candidates_card(shown.clone(), hovered.clone());
        let row = widget(&h, Role::Label, CANDIDATES[1]);
        assert_eq!(hovered.take(), None, "with the pointer away");
        shown.set(false);
        h.step();
        h.hover_at(row.center());
        h.step();
        shown.set(true);
        h.step();
        assert_eq!(hovered.take().as_deref(), Some(CANDIDATES[1]));
    }

    #[test]
    fn a_running_previews_words_wrap_short_of_esc_by_the_gaps_round_the_spacer_between() {
        // app.js's running `.dlg-status`: `<span class="spinner">` (11 px), the words, `<span
        // style="flex:1">`, and `Esc stops it`; styles.css: `.dlg-status { margin: 8px
        // var(--pad) 0; padding: 6px 8px; display: flex; gap: 6px }`. In a place 300 wide,
        // the content is 300 − 2 × 12 − 2 × 8 = 260 wide, and the words wrap at it less the
        // spinner, Esc's words, and the gaps between the four items, the spacer none wide:
        // 260 − 11 − 3 × 6 − Esc's width. Stopped, with its 14 px icon and nothing after its
        // words: 260 − 14 − 6.
        let (_, h) = drawn_in(300.0, 100.0, |ui| {
            preview(ui, Preview::Running(Some((12, 40))), "Ctrl+B");
        });
        let esc = text_shape(&h, "Esc stops it");
        let words = painted(&h)
            .into_iter()
            .find_map(|shape| match shape {
                egui::Shape::Text(shown)
                    if shown.galley.text().starts_with("Rebuilding the preview") =>
                {
                    Some(shown)
                }
                _ => None,
            })
            .expect("the words");
        // epaint lays words out to a whole point's width (`Fonts::layout_job`).
        let room = (260.0 - 11.0 - 3.0 * 6.0 - esc.galley.size().x).round();
        assert!(
            near(laid_out_in(&words), room),
            "the words wrap at {}, not {room}",
            laid_out_in(&words)
        );
        let (_, h) = drawn_in(300.0, 100.0, |ui| preview(ui, Preview::Stopped, "Ctrl+B"));
        let words = text_shape(&h, "Preview stopped. Rebuild Ctrl+B resumes it.");
        assert!(
            near(laid_out_in(&words), 260.0 - 14.0 - 6.0),
            "stopped, the words wrap at {}",
            laid_out_in(&words)
        );
    }

    #[test]
    fn a_checkbox_in_a_rows_value_is_as_tall_as_the_row_so_all_its_height_clicks_it() {
        // `.prop`: `--row-h`, 24, its value centred on it. A checkbox (a dialog's Reversed)
        // is sized by egui to its row's height (`interact_size.y`), which `within` makes the
        // value's own: its box answers to clicks across the row's whole 24, from 30 to 54
        // in a row at (40, 30), not the theme's 20 of it (24 − 4).
        let (_, h) = drawn_in(296.0, 24.0, |ui| {
            row(ui, "Reversed", |ui, _| {
                let mut on = false;
                ui.add(egui::Checkbox::without_text(&mut on));
            });
        });
        let boxed = h.get_by_role(Role::CheckBox).rect();
        assert!(
            near(boxed.top(), 30.0) && near(boxed.bottom(), 54.0),
            "the box's place {boxed:?}"
        );
    }
}
