//! The window's panes side by side ([`Split::horizontal`]) or stacked ([`Split::vertical`]):
//! one pane takes the room the others leave ([`Pane::fill`]), and each other keeps a size of
//! its own, dragged by its border with that pane, or [`fixed`](Pane::fixed); a collapsed one
//! shows a strip in its place ([`Pane::strip`]).
//!
//! *Provisional* (docs/design/gpui-port.md, section 7): gpui-core's `SplitView` lays out a row
//! alone, its last pane taking the rest, and hides a collapsed pane whole. What Silico needs
//! past that is here, its builders named and shaped as `SplitView`'s and `Pane`'s, so it can
//! move into gpui-essentials without changing who calls it, if Trevin wants it there. It
//! knows nothing of Silico: no pane, theme, or file of the app's.
//! It leaves out `SplitView`'s handle that takes the focus and the arrow keys, its double press
//! that puts a pane back at its first size, and a pane's `max`.
//!
//! The host holds the sizes: it passes them in on every draw ([`Split::sizes`]) and is told
//! the new ones once a drag ends ([`Split::on_resize`]). While a drag runs, only the dragged
//! pane's border moves, the others held as they were shown when it began.
//!
//! In a window too small for the sizes asked, the panes give room back before the filling pane
//! goes below its least, each in proportion to how far it's above its own ([`laid`]), as the
//! egui app's columns do.

use std::rc::Rc;

use gpui::{
    Along as _, AnyElement, App, Axis, CursorStyle, DispatchPhase, ElementId, Entity, Hsla,
    InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement as _, Pixels, RenderOnce, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, canvas, deferred, div,
    prelude::FluentBuilder as _, px,
};

/// How wide a border takes a press, the border's own point in its middle.
const HIT: Pixels = px(9.0);

type OnResize = Rc<dyn Fn(&[Pixels], &mut Window, &mut App)>;

/// How a pane is sized.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sizing {
    /// At a size of its own, its border dragged.
    Dragged,
    /// At a size of its own, never changed.
    Fixed,
    /// The room the others leave.
    Fill,
}

/// One pane of a [`Split`]: its content, and how it's sized.
pub struct Pane {
    child: AnyElement,
    sizing: Sizing,
    size: Pixels,
    min: Pixels,
    collapsed: bool,
    strip: Option<(Pixels, AnyElement)>,
    label: Option<SharedString>,
}

impl Pane {
    /// A pane holding `child`, 240 points long to begin with, at least 120, its border
    /// dragged. The pane clips its content, which fills it if it's `size_full`.
    pub fn new(child: impl IntoElement) -> Self {
        Pane {
            child: child.into_any_element(),
            sizing: Sizing::Dragged,
            size: px(240.0),
            min: px(120.0),
            collapsed: false,
            strip: None,
            label: None,
        }
    }

    /// Its size, its border in it, where the host passes none ([`Split::sizes`]).
    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }

    /// The least a drag, or a window too small for every pane, makes it; for the filling
    /// pane, what the others leave it while they're above their own leasts.
    pub fn min(mut self, min: Pixels) -> Self {
        self.min = min;
        self
    }

    /// Never resized: at its [`size`](Self::size), its border with no handle.
    pub fn fixed(mut self) -> Self {
        self.sizing = Sizing::Fixed;
        self
    }

    /// The pane that takes the room the others leave: one of a split's panes.
    pub fn fill(mut self) -> Self {
        self.sizing = Sizing::Fill;
        self
    }

    /// Whether it's collapsed: its [`strip`](Self::strip) shown in its place, or, with none,
    /// nothing, and its room given to the filling pane.
    pub fn collapsed(mut self, collapsed: bool) -> Self {
        self.collapsed = collapsed;
        self
    }

    /// What it shows while it's collapsed: `child`, `size` points long, its border where the
    /// pane's is; the filling pane's, which has none, at its end.
    pub fn strip(mut self, size: Pixels, child: impl IntoElement) -> Self {
        self.strip = Some((size, child.into_any_element()));
        self
    }

    /// What it is to assistive technology; its border's handle is called the same.
    pub fn accessibility_label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }
}

/// Panes in a row or a column, one filling the room the others leave.
#[derive(IntoElement)]
pub struct Split {
    id: ElementId,
    axis: Axis,
    panes: Vec<Pane>,
    sizes: Vec<Pixels>,
    border: Hsla,
    on_resize: Option<OnResize>,
}

impl Split {
    /// Panes side by side, left to right.
    pub fn horizontal(id: impl Into<ElementId>) -> Self {
        Self::along(id, Axis::Horizontal)
    }

    /// Panes stacked, top to bottom.
    pub fn vertical(id: impl Into<ElementId>) -> Self {
        Self::along(id, Axis::Vertical)
    }

    fn along(id: impl Into<ElementId>, axis: Axis) -> Self {
        Split {
            id: id.into(),
            axis,
            panes: Vec::new(),
            sizes: Vec::new(),
            border: gpui::transparent_black(),
            on_resize: None,
        }
    }

    /// The next pane, left to right or top to bottom.
    pub fn pane(mut self, pane: Pane) -> Self {
        self.panes.push(pane);
        self
    }

    /// The dragged panes' sizes, in their order, collapsed ones' among them: what the host
    /// keeps, and what [`on_resize`](Self::on_resize) tells it. A pane past the last is at
    /// its own [`Pane::size`].
    pub fn sizes(mut self, sizes: impl IntoIterator<Item = Pixels>) -> Self {
        self.sizes = sizes.into_iter().collect();
        self
    }

    /// Told every dragged pane's size, in order, once a drag that moved a border ends: the
    /// dragged one's new, the others' as the host passed them. A host that doesn't keep them
    /// has the pane go back.
    pub fn on_resize(mut self, f: impl Fn(&[Pixels], &mut Window, &mut App) + 'static) -> Self {
        self.on_resize = Some(Rc::new(f));
        self
    }

    /// The colour of the point each pane shares with the filling one.
    pub fn border(mut self, colour: impl Into<Hsla>) -> Self {
        self.border = colour.into();
        self
    }
}

/// A border's drag under way.
#[derive(Debug, Clone, PartialEq)]
struct Drag {
    /// The pane's place among the dragged ones.
    pane: usize,
    /// Where the press was, along the split, and the pane's size as shown then.
    from: f32,
    start: f32,
    /// Each dragged pane's size as shown then, the dragged one's as it is now.
    sizes: Vec<f32>,
    moved: bool,
}

/// What a split keeps between frames.
#[derive(Default)]
struct State {
    /// How long it was laid out last.
    total: Option<Pixels>,
    drag: Option<Drag>,
}

/// The split as drawn this frame, for its handles and its drag.
struct Frame {
    /// The dragged panes' sizes as the host has them, in order.
    wanted: Vec<f32>,
    /// Their leasts, whether each is shown (one collapsed isn't), and whether each is after
    /// the filling pane, its border at its start.
    mins: Vec<f32>,
    shown: Vec<bool>,
    after: Vec<bool>,
    /// What the fixed panes and the strips take, and the filling pane's least.
    fixed: f32,
    fill_min: f32,
    total: f32,
    on_resize: Option<OnResize>,
}

impl Frame {
    /// Each dragged pane's size as shown (none for one collapsed), from `sizes`.
    fn laid(&self, sizes: &[f32]) -> Vec<f32> {
        let over = |values: &[f32]| -> Vec<f32> {
            let shown = values.iter().zip(&self.shown);
            shown
                .filter(|(_, shown)| **shown)
                .map(|(v, _)| *v)
                .collect()
        };
        let mut fitted = laid(
            &over(sizes),
            &over(&self.mins),
            self.total - self.fixed - self.fill_min,
        )
        .into_iter();
        self.shown
            .iter()
            .map(|shown| shown.then(|| fitted.next()).flatten().unwrap_or(0.0))
            .collect()
    }

    /// The drag's border moved to `at`: whether it moved.
    fn dragged(&self, drag: &mut Drag, at: f32) -> bool {
        let (Some(&min), Some(&after)) = (self.mins.get(drag.pane), self.after.get(drag.pane))
        else {
            return false;
        };
        let travel = if after {
            drag.from - at
        } else {
            at - drag.from
        };
        let others: f32 = drag
            .sizes
            .iter()
            .enumerate()
            .filter(|(k, _)| *k != drag.pane)
            .map(|(_, size)| size)
            .sum();
        let most = self.total - self.fixed - self.fill_min - others;
        let size = dragged_to(drag.start + travel, min, most);
        match drag.sizes.get_mut(drag.pane) {
            Some(now) if *now != size => {
                *now = size;
                drag.moved = true;
                true
            }
            _ => false,
        }
    }

    /// The sizes the host is told as `drag` ends: its own, but for the dragged pane's.
    fn told(&self, drag: &Drag) -> Vec<Pixels> {
        self.wanted
            .iter()
            .enumerate()
            .map(|(k, wanted)| {
                let now = drag.sizes.get(k).filter(|_| k == drag.pane);
                px(now.copied().unwrap_or(*wanted))
            })
            .collect()
    }
}

/// `sizes` made to fit `room` (what's left once the fixed panes, the strips, and the filling
/// pane's least are taken), no pane below its least in `mins`: as they are if they fit; else
/// each gives back in proportion to how far it's above its least, by whole points, the last
/// what's left to give; and once every one is at its least, no less, the filling pane going
/// below its own.
fn laid(sizes: &[f32], mins: &[f32], room: f32) -> Vec<f32> {
    let sizes: Vec<f32> = sizes.iter().zip(mins).map(|(s, m)| s.max(*m)).collect();
    let above: Vec<f32> = sizes.iter().zip(mins).map(|(s, m)| s - m).collect();
    let can_give: f32 = above.iter().sum();
    let over = sizes.iter().sum::<f32>() - room;
    if over <= 0.0 {
        return sizes;
    }
    if over >= can_give {
        return mins.to_vec();
    }
    // `can_give` is more than `over`, which is more than 0.
    let mut left = over;
    let mut gives: Vec<f32> = above
        .iter()
        .enumerate()
        .map(|(k, above_least)| {
            let share = if k + 1 == above.len() {
                left
            } else {
                (over * above_least / can_give).round()
            };
            let give = share.min(*above_least).min(left);
            left -= give;
            give
        })
        .collect();
    // What rounding left ungiven, from the first with any to give.
    for (give, above_least) in gives.iter_mut().zip(&above) {
        let more = (above_least - *give).min(left);
        *give += more;
        left -= more;
    }
    sizes.iter().zip(gives).map(|(s, g)| s - g).collect()
}

/// The size a border is dragged to: `wanted` to a whole point, at most `most` (what leaves the
/// filling pane its least), and never below `min`, which wins where the two cross.
fn dragged_to(wanted: f32, min: f32, most: f32) -> f32 {
    wanted.round().min(most.floor()).max(min)
}

/// The drag under way ended, and the host told if it moved a border.
fn end(state: &Entity<State>, frame: &Frame, window: &mut Window, cx: &mut App) {
    let ended = state.update(cx, |s, cx| {
        let ended = s.drag.take();
        if ended.is_some() {
            cx.notify();
        }
        ended
    });
    if let Some(drag) = ended.filter(|drag| drag.moved)
        && let Some(on_resize) = &frame.on_resize
    {
        on_resize(&frame.told(&drag), window, cx);
    }
}

impl RenderOnce for Split {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Split {
            id,
            axis,
            panes,
            sizes,
            border,
            on_resize,
        } = self;
        let state = window.use_keyed_state(id.clone(), cx, |_, _| State::default());
        // As long as it was laid out last; before that, as long as the window.
        let total = state
            .read(cx)
            .total
            .unwrap_or_else(|| window.viewport_size().along(axis));
        let fill = panes.iter().position(|p| p.sizing == Sizing::Fill);
        let is_after = |i: usize| fill.is_some_and(|fill| i > fill);
        let mut frame = Frame {
            wanted: Vec::new(),
            mins: Vec::new(),
            shown: Vec::new(),
            after: Vec::new(),
            fixed: 0.0,
            fill_min: 0.0,
            total: f32::from(total),
            on_resize,
        };
        for (i, pane) in panes.iter().enumerate() {
            if pane.sizing == Sizing::Dragged {
                let size = sizes.get(frame.wanted.len()).copied().unwrap_or(pane.size);
                frame.wanted.push(f32::from(size));
                frame.mins.push(f32::from(pane.min));
                frame.shown.push(!pane.collapsed);
                frame.after.push(is_after(i));
            }
            if pane.collapsed {
                frame.fixed += pane
                    .strip
                    .as_ref()
                    .map_or(0.0, |(size, _)| f32::from(*size));
            } else {
                match pane.sizing {
                    Sizing::Dragged => {}
                    Sizing::Fixed => frame.fixed += f32::from(pane.size),
                    Sizing::Fill => frame.fill_min = f32::from(pane.min),
                }
            }
        }
        let frame = Rc::new(frame);
        let drag = state.read(cx).drag.clone();
        // A drag on a border that's gone, its pane collapsed: ended, its size kept.
        if drag
            .as_ref()
            .is_some_and(|d| frame.shown.get(d.pane) != Some(&true))
        {
            let (state, frame) = (state.clone(), Rc::clone(&frame));
            window.defer(cx, move |window, cx| end(&state, &frame, window, cx));
        }
        let shown = frame.laid(drag.as_ref().map_or(&frame.wanted, |d| &d.sizes));
        let cursor = match axis {
            Axis::Horizontal => CursorStyle::ResizeLeftRight,
            Axis::Vertical => CursorStyle::ResizeUpDown,
        };

        let mut children: Vec<AnyElement> = Vec::new();
        let mut dragged = 0;
        for (i, pane) in panes.into_iter().enumerate() {
            let place = (pane.sizing == Sizing::Dragged).then(|| {
                dragged += 1;
                dragged - 1
            });
            let after = is_after(i);
            let (child, size) = match (pane.collapsed, pane.strip) {
                (true, None) => continue,
                (true, Some((size, strip))) => (strip, Some(size)),
                (false, _) => {
                    let size = match pane.sizing {
                        Sizing::Fill => None,
                        Sizing::Fixed => Some(pane.size),
                        Sizing::Dragged => {
                            Some(px(place.and_then(|k| shown.get(k)).copied().unwrap_or(0.0)))
                        }
                    };
                    (pane.child, size)
                }
            };
            let selector = format!("{id}-pane-{i}");
            let el = div()
                .id(("split-pane", i))
                .role(Role::Group)
                .when_some(pane.label.clone(), |d, label| d.aria_label(label))
                .debug_selector(move || selector)
                .relative()
                .min_w_0()
                .min_h_0()
                .border_color(border)
                .map(|d| match (axis, size) {
                    (Axis::Horizontal, None) => d.h_full().flex_1(),
                    (Axis::Vertical, None) => d.w_full().flex_1(),
                    (Axis::Horizontal, Some(size)) => d.h_full().flex_none().w(size),
                    (Axis::Vertical, Some(size)) => d.w_full().flex_none().h(size),
                })
                .when(size.is_some(), |d| match (axis, after) {
                    (Axis::Horizontal, false) => d.border_r_1(),
                    (Axis::Horizontal, true) => d.border_l_1(),
                    (Axis::Vertical, false) => d.border_b_1(),
                    (Axis::Vertical, true) => d.border_t_1(),
                })
                .child(div().size_full().overflow_hidden().child(child));
            let handle = place.filter(|_| !pane.collapsed).map(|k| {
                let selector = format!("{id}-hit-{i}");
                let (state, shown) = (state.clone(), shown.clone());
                // The border is the pane's edge's own point; the hit area reaches past it, over
                // the filling pane, and so is drawn after both.
                let out = (HIT - px(1.0)) / 2.0 + px(1.0);
                let hit = div()
                    .id(("split-hit", i))
                    .role(Role::Splitter)
                    .when_some(pane.label, |d, label| d.aria_label(label))
                    .debug_selector(move || selector)
                    .occlude()
                    .absolute()
                    .cursor(cursor)
                    .map(|d| match (axis, after) {
                        (Axis::Horizontal, false) => d.top_0().bottom_0().right(-out).w(HIT),
                        (Axis::Horizontal, true) => d.top_0().bottom_0().left(-out).w(HIT),
                        (Axis::Vertical, false) => d.left_0().right_0().bottom(-out).h(HIT),
                        (Axis::Vertical, true) => d.left_0().right_0().top(-out).h(HIT),
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        move |event: &MouseDownEvent, window, cx| {
                            // The focus stays where it is, and nothing under the border is pressed.
                            window.prevent_default();
                            cx.stop_propagation();
                            state.update(cx, |s, cx| {
                                s.drag = Some(Drag {
                                    pane: k,
                                    from: f32::from(event.position.along(axis)),
                                    start: shown.get(k).copied().unwrap_or(0.0),
                                    sizes: shown.clone(),
                                    moved: false,
                                });
                                cx.notify();
                            });
                        },
                    );
                deferred(hit)
            });
            children.push(el.children(handle).into_any_element());
        }

        // Its length measured, and a drag followed anywhere in the window till it's let go.
        let measured = state.clone();
        let follow = canvas(
            move |bounds, window, cx| {
                let now = bounds.size.along(axis);
                let changed = measured.update(cx, |s, _| s.total.replace(now) != Some(now));
                if changed && now != total {
                    // Laid out by a length it no longer has: again, after this frame.
                    let measured = measured.clone();
                    window.defer(cx, move |_, cx| measured.update(cx, |_, cx| cx.notify()));
                }
            },
            move |_, (), window, cx| {
                if state.read(cx).drag.is_none() {
                    return;
                }
                window.set_window_cursor_style(cursor);
                let (moving, moved) = (state.clone(), Rc::clone(&frame));
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture || moving.read(cx).drag.is_none() {
                        return;
                    }
                    // Nothing under the pointer is hovered while the border is held.
                    cx.stop_propagation();
                    if event.pressed_button != Some(MouseButton::Left) {
                        // Let go where the window couldn't see it.
                        end(&moving, &moved, window, cx);
                        return;
                    }
                    let at = f32::from(event.position.along(axis));
                    moving.update(cx, |s, cx| {
                        if let Some(drag) = &mut s.drag
                            && moved.dragged(drag, at)
                        {
                            cx.notify();
                        }
                    });
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                        end(&state, &frame, window, cx);
                    }
                });
            },
        )
        .absolute()
        .size_full();

        let row = div().id(id).relative().size_full().flex();
        let row = match axis {
            Axis::Horizontal => row.flex_row(),
            Axis::Vertical => row.flex_col(),
        };
        row.children(children).child(follow)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    use gpui::{
        Context, Modifiers, PlatformInput, Render, TestAppContext, TestDispatcher,
        VisualTestContext, point,
    };

    #[test]
    fn panes_that_fit_are_as_asked_but_never_below_their_leasts() {
        // 1280 less the canvas's least, 340: 940 for 248 and 296.
        assert_eq!(
            laid(&[248.0, 296.0], &[200.0, 232.0], 940.0),
            [248.0, 296.0]
        );
        // Room for them exactly.
        assert_eq!(
            laid(&[248.0, 296.0], &[200.0, 232.0], 544.0),
            [248.0, 296.0]
        );
        assert_eq!(laid(&[10.0, 296.0], &[200.0, 232.0], 940.0), [200.0, 296.0]);
        assert!(laid(&[], &[], 100.0).is_empty());
    }

    #[test]
    fn panes_give_room_back_in_proportion_to_what_they_hold_above_their_leasts() {
        // 300 and 432 want 732; 100 and 200 above their leasts. 90 over: 30 and 60.
        assert_eq!(
            laid(&[300.0, 432.0], &[200.0, 232.0], 642.0),
            [270.0, 372.0]
        );
        // 100 over: a third of it is 33.3, so 33 and the rest, 67.
        assert_eq!(
            laid(&[300.0, 432.0], &[200.0, 232.0], 632.0),
            [267.0, 365.0]
        );
        // 300 over is all they have, and past it they give no more.
        assert_eq!(
            laid(&[300.0, 432.0], &[200.0, 232.0], 432.0),
            [200.0, 232.0]
        );
        assert_eq!(laid(&[300.0, 432.0], &[200.0, 232.0], 10.0), [200.0, 232.0]);
        // Alone (the browser collapsed), a pane gives all that's over.
        assert_eq!(laid(&[296.0], &[232.0], 250.5), [250.5]);
        // One at its least gives nothing.
        assert_eq!(
            laid(&[200.0, 432.0], &[200.0, 232.0], 600.0),
            [200.0, 400.0]
        );
    }

    #[test]
    fn what_rounding_leaves_ungiven_is_given_by_the_first_with_any() {
        // 1 and 0.6 above their leasts, 1.5 over: the first's share, 0.94, rounds to 1; the
        // last gives the 0.5 left. Then 0.4 and 0.6, 0.9 over: 0.36 rounds to 0, the last
        // gives its whole 0.6, and the first the 0.3 left.
        let near = |sizes: Vec<f32>, want: [f32; 2]| {
            assert!(
                sizes.iter().zip(want).all(|(s, w)| (s - w).abs() < 1e-4),
                "{sizes:?}, not {want:?}"
            );
        };
        near(laid(&[11.0, 10.6], &[10.0, 10.0], 20.1), [10.0, 10.1]);
        near(laid(&[10.4, 10.6], &[10.0, 10.0], 20.1), [10.1, 10.0]);
    }

    #[test]
    fn a_border_is_dragged_to_a_whole_point_between_its_least_and_what_the_rest_leaves() {
        assert_eq!(dragged_to(300.4, 200.0, 500.0), 300.0);
        assert_eq!(dragged_to(300.5, 200.0, 500.0), 301.0);
        assert_eq!(dragged_to(150.0, 200.0, 500.0), 200.0);
        assert_eq!(dragged_to(900.0, 200.0, 500.7), 500.0);
        // Where the two cross, its least.
        assert_eq!(dragged_to(300.0, 200.0, 100.0), 200.0);
    }

    #[test]
    fn a_squeezed_splits_drag_keeps_the_filling_panes_least_and_the_others_kept_size() {
        // 1000 long, the filling pane's least 340: 660 for 300 and 432, 72 over. They're 100
        // and 200 above their leasts, so 24 and 48 less: 276 and 384.
        let frame = Frame {
            wanted: vec![300.0, 432.0],
            mins: vec![200.0, 232.0],
            shown: vec![true, true],
            after: vec![false, true],
            fixed: 0.0,
            fill_min: 340.0,
            total: 1000.0,
            on_resize: None,
        };
        let shown = frame.laid(&frame.wanted);
        assert_eq!(shown, [276.0, 384.0]);
        let drag = |pane: usize| Drag {
            pane,
            from: 500.0,
            start: shown[pane],
            sizes: shown.clone(),
            moved: false,
        };
        // The first, 76 left: at its least, 200. The other is kept as it was, not as shown.
        let mut first = drag(0);
        assert!(frame.dragged(&mut first, 424.0));
        assert_eq!(frame.told(&first), [px(200.0), px(432.0)]);
        // Right, the filling pane at its least already: nowhere to go.
        let mut first = drag(0);
        assert!(!frame.dragged(&mut first, 600.0));
        assert!(!first.moved);
        // The one after the filling pane, 100 right: 100 less.
        let mut second = drag(1);
        assert!(frame.dragged(&mut second, 600.0));
        assert_eq!(frame.told(&second), [px(300.0), px(284.0)]);
    }

    #[test]
    fn the_last_of_three_gives_what_the_others_shares_leave_whole() {
        // Each 100 above its least, 100 over: a third is 33.3, so 33, 33, and the 34 left.
        assert_eq!(laid(&[200.0; 3], &[100.0; 3], 500.0), [167.0, 167.0, 166.0]);
        // 1.2, 1.4, and 1 above, 3.564 over of the 3.6 they have: the shares 1.188 and 1.386
        // round to 1 each, and the last gives its whole 1. Of the 0.564 left the first gives
        // the 0.2 it still has, and the second the rest, 0.364.
        let fitted = laid(&[11.2, 11.4, 11.0], &[10.0; 3], 30.036);
        for (size, want) in fitted.iter().zip([10.0, 10.036, 10.0]) {
            assert!((size - want).abs() < 1e-4, "{fitted:?}");
        }
    }

    #[test]
    fn a_fixed_panes_room_isnt_the_dragged_panes() {
        // 1000 long, 60 of it fixed, the filling pane's least 340: 600 for 300 and 432, 132
        // over. They're 100 and 200 above their leasts, so 44 and 88 less: 256 and 344.
        let frame = Frame {
            wanted: vec![300.0, 432.0],
            mins: vec![200.0, 232.0],
            shown: vec![true, true],
            after: vec![false, true],
            fixed: 60.0,
            fill_min: 340.0,
            total: 1000.0,
            on_resize: None,
        };
        let shown = frame.laid(&frame.wanted);
        assert_eq!(shown, [256.0, 344.0]);
        // The filling pane is at its least: the first has nowhere to go.
        let mut drag = Drag {
            pane: 0,
            from: 500.0,
            start: 256.0,
            sizes: shown,
            moved: false,
        };
        assert!(!frame.dragged(&mut drag, 600.0));
        assert_eq!(drag.sizes, [256.0, 344.0]);
    }

    /// A window's root that draws what it's given, and counts its draws.
    struct Host {
        draw: Rc<dyn Fn() -> AnyElement>,
        draws: usize,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.draws += 1;
            (self.draw)()
        }
    }

    /// `f` given a window drawing what `draw` makes, 600 by 400 points at its corner: not as
    /// long as the window, which a split takes itself to be till it's measured.
    fn drawing(
        draw: impl Fn() -> AnyElement + 'static,
        f: impl FnOnce(&mut VisualTestContext, &Entity<Host>),
    ) {
        let mut cx = TestAppContext::build(TestDispatcher::new(0), None);
        let sized = move || {
            div()
                .relative()
                .w(px(600.0))
                .h(px(400.0))
                .child(draw())
                .into_any_element()
        };
        let (host, vcx) = cx.add_window_view(|_, _| Host {
            draw: Rc::new(sized),
            draws: 0,
        });
        f(vcx, &host);
        drop(host);
        cx.quit();
    }

    /// Where what `selector` names was drawn: its left, its top, its width, its height.
    fn drawn(vcx: &mut VisualTestContext, selector: &'static str) -> [f32; 4] {
        let at = vcx.debug_bounds(selector).expect(selector);
        [at.origin.x, at.origin.y, at.size.width, at.size.height].map(f32::from)
    }

    fn empty() -> gpui::Div {
        div().size_full()
    }

    #[test]
    fn a_collapsed_panes_strip_and_a_fixed_pane_take_their_room_from_the_rest() {
        let split = || {
            Split::horizontal("s")
                .pane(Pane::new(empty()).collapsed(true).strip(px(28.0), empty()))
                .pane(Pane::new(empty()).fixed().size(px(60.0)))
                .pane(Pane::new(empty()).fill().min(px(340.0)))
                .pane(Pane::new(empty()).size(px(300.0)).min(px(100.0)))
                .into_any_element()
        };
        drawing(split, |vcx, _| {
            // 600 less 28, 60, and 340: 172 of the 300 asked for.
            assert_eq!(drawn(vcx, "s-pane-0"), [0.0, 0.0, 28.0, 400.0]);
            assert_eq!(drawn(vcx, "s-pane-1"), [28.0, 0.0, 60.0, 400.0]);
            assert_eq!(drawn(vcx, "s-pane-2"), [88.0, 0.0, 340.0, 400.0]);
            assert_eq!(drawn(vcx, "s-pane-3"), [428.0, 0.0, 172.0, 400.0]);
        });
    }

    #[test]
    fn a_borders_hit_area_is_centred_on_it_on_the_side_the_filling_pane_is() {
        // A pane 100 long before the filling one, its border its last point, 99 to 100; and
        // after it, its border its first, 500 to 501 across and 300 to 301 down. 9 points
        // round each border's middle.
        for (axis, first, hit) in [
            (Axis::Horizontal, true, [95.0, 0.0, 9.0, 400.0]),
            (Axis::Horizontal, false, [496.0, 0.0, 9.0, 400.0]),
            (Axis::Vertical, true, [0.0, 95.0, 600.0, 9.0]),
            (Axis::Vertical, false, [0.0, 296.0, 600.0, 9.0]),
        ] {
            let split = move || {
                let dragged = Pane::new(empty()).size(px(100.0)).min(px(50.0));
                let fill = Pane::new(empty()).fill();
                let split = Split::along("s", axis);
                if first {
                    split.pane(dragged).pane(fill)
                } else {
                    split.pane(fill).pane(dragged)
                }
                .into_any_element()
            };
            let selector = if first { "s-hit-0" } else { "s-hit-1" };
            drawing(split, |vcx, _| {
                assert_eq!(drawn(vcx, selector), hit, "{axis:?}, first: {first}");
            });
        }
    }

    #[test]
    fn a_collapsed_filling_panes_strip_has_its_border_at_its_end() {
        let split = || {
            let strip = empty().debug_selector(|| "strip".to_owned());
            Split::horizontal("s")
                .pane(Pane::new(empty()).fixed().size(px(60.0)))
                .pane(
                    Pane::new(empty())
                        .fill()
                        .collapsed(true)
                        .strip(px(28.0), strip),
                )
                .into_any_element()
        };
        drawing(split, |vcx, _| {
            assert_eq!(drawn(vcx, "s-pane-1"), [60.0, 0.0, 28.0, 400.0]);
            // What it holds starts at its own start, the border's point past it.
            assert_eq!(drawn(vcx, "strip"), [60.0, 0.0, 27.0, 400.0]);
        });
    }

    #[test]
    fn a_split_as_long_as_the_window_is_laid_out_once() {
        drawing(
            || empty().into_any_element(),
            |vcx, host| {
                let draws = |vcx: &mut VisualTestContext| host.read_with(vcx, |h, _| h.draws);
                let before = draws(vcx);
                let window = vcx.update(|window, _| window.viewport_size());
                let (wide, high) = (f32::from(window.width), f32::from(window.height));
                host.update(vcx, |h, cx| {
                    h.draw = Rc::new(|| {
                        Split::horizontal("s")
                            .pane(Pane::new(empty()).fill())
                            .into_any_element()
                    });
                    cx.notify();
                });
                vcx.run_until_parked();
                assert_eq!(drawn(vcx, "s-pane-0"), [0.0, 0.0, wide, high]);
                // It took itself to be as long as the window, and it is.
                assert_eq!(draws(vcx), before + 1);
            },
        );
    }

    #[test]
    fn a_drag_is_followed_past_what_takes_the_mouse_and_ended_by_its_own_button_alone() {
        let told: Rc<RefCell<Vec<Vec<f32>>>> = Rc::default();
        let moves: Rc<Cell<usize>> = Rc::default();
        let (tell, count) = (Rc::clone(&told), Rc::clone(&moves));
        let split = move || {
            let (tell, count) = (Rc::clone(&tell), Rc::clone(&count));
            let under = empty().on_mouse_move(move |_, _, _| count.set(count.get() + 1));
            // Over the split's last 80 points, what keeps the mouse's moves and releases.
            let over = div()
                .absolute()
                .left(px(520.0))
                .top_0()
                .w(px(80.0))
                .h_full()
                .on_mouse_move(|_, _, cx| cx.stop_propagation())
                .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation());
            empty()
                .child(
                    Split::horizontal("s")
                        .on_resize(move |sizes, _, _| {
                            let sizes = sizes.iter().copied().map(f32::from).collect();
                            tell.borrow_mut().push(sizes);
                        })
                        .pane(Pane::new(empty()).size(px(100.0)).min(px(50.0)))
                        .pane(Pane::new(under).fill().min(px(100.0))),
                )
                .child(over)
                .into_any_element()
        };
        drawing(split, |vcx, _| {
            let at = |x: f32| point(px(x), px(200.0));
            let none = Modifiers::none();
            let left = MouseButton::Left;
            let wide = |vcx: &mut VisualTestContext| drawn(vcx, "s-pane-0")[2];
            vcx.simulate_mouse_down(at(99.5), left, none);
            // Over what keeps the move, then over the filling pane: followed, that pane's
            // least, 100, left it, and it's told of no move.
            vcx.simulate_mouse_move(at(549.5), left, none);
            assert_eq!(wide(vcx), 500.0);
            vcx.simulate_mouse_move(at(399.5), left, none);
            assert_eq!(wide(vcx), 400.0);
            assert_eq!(moves.get(), 0);
            // Another button let go: the drag goes on.
            vcx.simulate_mouse_up(at(399.5), MouseButton::Right, none);
            assert!(told.borrow().is_empty());
            vcx.simulate_mouse_move(at(549.5), left, none);
            assert_eq!(wide(vcx), 500.0);
            // Its own, over what keeps the release and clear of the border: ended at once, the
            // host told.
            vcx.simulate_mouse_up(at(549.5), left, none);
            assert_eq!(*told.borrow(), [[500.0]]);
            // The host keeps no size, so the pane is back at its own.
            assert_eq!(wide(vcx), 100.0);

            // A move in the same frame as the release is no longer the drag's: what's under
            // the pointer has it.
            vcx.simulate_mouse_down(at(99.5), left, none);
            vcx.simulate_mouse_move(at(149.5), left, none);
            assert_eq!(moves.get(), 0);
            vcx.update(|window, cx| {
                let up = MouseUpEvent {
                    button: left,
                    position: at(149.5),
                    ..Default::default()
                };
                window.dispatch_event(PlatformInput::MouseUp(up), cx);
                let moved = MouseMoveEvent {
                    position: at(400.0),
                    ..Default::default()
                };
                window.dispatch_event(PlatformInput::MouseMove(moved), cx);
            });
            assert_eq!(moves.get(), 1);
            assert_eq!(*told.borrow(), [[500.0], [150.0]]);
        });
    }
}
