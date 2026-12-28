//! The triad and the view label, at the viewport's bottom left: the approved prototype's
//! triad (docs/design/m5-ui/js/viewport.js, `drawOverlay`, "Triad, bottom left") and its view
//! label (styles.css's `.view-label`, placed beside the triad by app.js's `renderCanvasUI` and
//! written again by interact.js's `onView` whenever the view changes), each drawn with egui's
//! painter in screen space, as DESIGN.md's *egui mapping* has everything drawn over the
//! viewport.
//!
//! What each is, its axes and its words, is `silico_ui::triad`'s, which both apps draw; here
//! they're placed in the window and drawn with egui. The axes are drawn the farthest from the
//! viewer first, each its stroke and then its letter, so the nearest is on top; then a dot over
//! the origin.
//!
//! The viewport gives the label the camera drawn, but while a view transition is under way
//! the one it named as the transition began (`View::labelled_camera`), as the prototype's
//! `onView` writes its label again only once its transition ends; the triad always the
//! camera drawn.
//!
//! Neither takes the pointer (`pointer-events: none`), and neither hides in sketch mode or
//! under a dialog: the prototype draws both whenever the canvas shows. Each is data first
//! ([`triad`], [`view_label`]), turned into egui's shapes by one function of its own
//! ([`Triad::shapes`], [`ViewLabel::shape`]), so it's tested without a GPU. The viewport pane
//! paints the triad over the bodies and under what the tab's mode draws (the prototype's
//! overlay draws it first), and the label over that (the prototype's is HTML over the
//! overlay), the label's words a label in the accessibility tree too.

use eframe::egui::{FontId, Galley, Painter, Pos2, Rect, Shape, Stroke, Vec2, pos2};
use silico_protocol::Camera;
pub use silico_ui::triad::view_name;

use crate::theme;

/// One of the triad's axes, as drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TriadAxis {
    /// Its letter: `X`, `Y`, or `Z`.
    pub letter: &'static str,
    pub colour: eframe::egui::Color32,
    /// Its end, in the window's points: the origin, moved [`theme::TRIAD_LENGTH`] times the
    /// axis's part along the view's right, rightward, and along its up, upward (the screen's
    /// y down). At the origin for an axis seen end on.
    pub end: Pos2,
    /// Where its letter stands: [`theme::TRIAD_LABEL_PAST`] past `end`, along the axis as
    /// drawn. The letter's middle across is here, its baseline [`theme::TRIAD_LABEL_DROP`]
    /// below.
    pub letter_at: Pos2,
    /// How far it points toward the viewer: its part along the view's back, from the target
    /// toward the eye, from −1 (straight away) to 1 (straight at the viewer).
    pub toward: f64,
}

/// The triad, as drawn over a canvas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Triad {
    /// Its origin, in the window's points.
    pub origin: Pos2,
    /// Its axes, in the order they're drawn: the one pointing farthest from the viewer first
    /// (the least `toward`), the nearest last, on top; those pointing as far in X, Y, Z
    /// order (the prototype sorts them so, its sort stable).
    pub axes: [TriadAxis; 3],
}

/// The triad over the canvas `rect` (in the window's points), seen by `camera`; none for a
/// camera that makes no frame ([`Camera::frame`]), or a canvas whose corner isn't a finite
/// place.
pub fn triad(camera: &Camera, rect: Rect) -> Option<Triad> {
    let axes = silico_ui::triad::axes(camera)?;
    let origin = pos2(
        rect.left() + theme::TRIAD_INSET,
        rect.bottom() - theme::TRIAD_INSET,
    );
    if !origin.is_finite() {
        return None;
    }
    let axes = axes.map(|axis| TriadAxis {
        letter: axis.letter,
        colour: theme::color32(axis.colour),
        end: origin + Vec2::from(axis.end),
        letter_at: origin + Vec2::from(axis.letter_at),
        toward: axis.toward,
    });
    Some(Triad { origin, axes })
}

impl Triad {
    /// Its shapes, in the order they're painted: for each axis in its order, its stroke from
    /// the origin to its end, [`theme::TRIAD_WIDTH`] wide in its colour with a round cap at
    /// its end (a disc as wide as the stroke, its radius half the stroke's width; the cap at
    /// the origin is under the dot), then its letter, [`theme::TRIAD_LABEL_SIZE`] high in its
    /// colour, its middle across at `letter_at` and its baseline [`theme::TRIAD_LABEL_DROP`]
    /// below; then the dot over the origin. An axis seen end on has no stroke, its letter at
    /// the origin, as the prototype draws it (a line of no length, its caps under the dot).
    pub fn shapes(&self, painter: &Painter) -> Vec<Shape> {
        let _span = tracing::debug_span!("triad").entered();
        let mut shapes = Vec::new();
        for axis in &self.axes {
            if axis.end != self.origin {
                let stroke = Stroke::new(theme::TRIAD_WIDTH, axis.colour);
                shapes.push(Shape::line_segment([self.origin, axis.end], stroke));
                shapes.push(Shape::circle_filled(
                    axis.end,
                    theme::TRIAD_WIDTH / 2.0,
                    axis.colour,
                ));
            }
            let font = FontId::proportional(theme::TRIAD_LABEL_SIZE);
            let galley = painter.layout_no_wrap(axis.letter.to_owned(), font, axis.colour);
            let corner = pos2(
                axis.letter_at.x - galley.size().x / 2.0,
                axis.letter_at.y + theme::TRIAD_LABEL_DROP - baseline(&galley),
            );
            shapes.push(Shape::galley(corner, galley, axis.colour));
        }
        shapes.push(Shape::circle_filled(
            self.origin,
            theme::TRIAD_ORIGIN_RADIUS,
            theme::TRIAD_ORIGIN_FILL,
        ));
        shapes
    }
}

/// How far below a galley's top its first line's baseline is: its first glyph's (0 for a
/// galley with none).
pub(crate) fn baseline(galley: &Galley) -> f32 {
    galley.rows.first().map_or(0.0, |row| {
        row.pos.y + row.row.glyphs.first().map_or(0.0, |glyph| glyph.pos.y)
    })
}

/// The view label, as drawn: its words, and its line's bottom left in the window's points.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewLabel {
    pub words: String,
    pub bottom_left: Pos2,
}

/// The view label over the canvas `rect` (in the window's points), seen by `camera`: its
/// words ([`silico_ui::triad::view_label`]), and its line's bottom left
/// [`theme::VIEW_LABEL_LEFT`] in from the canvas's left and [`theme::VIEW_LABEL_BOTTOM`] up
/// from its bottom.
pub fn view_label(camera: &Camera, rect: Rect) -> ViewLabel {
    ViewLabel {
        words: silico_ui::triad::view_label(camera),
        bottom_left: pos2(
            rect.left() + theme::VIEW_LABEL_LEFT,
            rect.bottom() - theme::VIEW_LABEL_BOTTOM,
        ),
    }
}

impl ViewLabel {
    /// Its shape: its words, [`theme::VIEW_LABEL_SIZE`] high in [`theme::VIEW_LABEL_TEXT`],
    /// laid out on its line from its left, [`theme::VIEW_LABEL_LINE_HEIGHT`] high, centred
    /// down it (as CSS centres a line's text in its line, and the app's menus centre theirs);
    /// and its line's place, as wide as its words (the label's box shrinks to them).
    pub fn shape(&self, painter: &Painter) -> (Shape, Rect) {
        let font = FontId::proportional(theme::VIEW_LABEL_SIZE);
        let galley = painter.layout_no_wrap(self.words.clone(), font, theme::VIEW_LABEL_TEXT);
        let line = Rect::from_min_max(
            pos2(
                self.bottom_left.x,
                self.bottom_left.y - theme::VIEW_LABEL_LINE_HEIGHT,
            ),
            pos2(self.bottom_left.x + galley.size().x, self.bottom_left.y),
        );
        let corner = pos2(
            line.left(),
            line.top() + (theme::VIEW_LABEL_LINE_HEIGHT - galley.size().y) / 2.0,
        );
        (Shape::galley(corner, galley, theme::VIEW_LABEL_TEXT), line)
    }
}

#[cfg(test)]
mod tests;
