//! Wheel selection from `foundation/lists/scroll-picker.ts`.
//!
//! Use [`bind_scroll_picker`] to mount a wheel. GPUI focus handles identify
//! rows and native scroll offsets and measurements replace CSS scroll snap.

use crate::kernel::InputEvent;
use std::{fmt, rc::Rc};

/// Selection details for a wheel option.
#[derive(Clone, Debug)]
pub struct ScrollPickerSelectDetails {
    /// Focus handle identifying the selected native option.
    pub element: FocusHandle,
    /// The originating key or click, when present.
    pub event: Option<InputEvent>,
}

/// Callback for a wheel option selected by the user.
pub type ScrollPickerSelect = Rc<dyn Fn(usize, ScrollPickerSelectDetails)>;

/// Native wheel orientation and selection callback.
#[derive(Clone, Default)]
pub struct ScrollPickerOptions {
    /// Axis along which the picker scrolls.
    pub orientation: ScrollAxis,
    /// Invoked when a user interaction selects a different option.
    #[doc(alias = "onSelect")]
    pub on_select: Option<ScrollPickerSelect>,
}

impl fmt::Debug for ScrollPickerOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ScrollPickerOptions")
            .field("orientation", &self.orientation)
            .finish_non_exhaustive()
    }
}

/// Binds the wheel to native options, with a pixel estimate before layout.
#[doc(alias = "bindScrollPicker")]
pub fn bind_scroll_picker(
    options: ScrollPickerOptions,
    items: Vec<ScrollPickerOption>,
    selected: Option<usize>,
    item_extent: f32,
    cx: &mut App,
) -> gpui::Entity<ScrollPicker> {
    cx.new(|cx| {
        let mut picker = ScrollPicker::new(items, selected, options.orientation, item_extent, cx);
        picker.on_select = options.on_select;
        picker
    })
}

use crate::scroll::ScrollAxis;
use gpui::{
    App, AppContext, Context, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Window,
    accesskit::Role, div, px,
};
use std::{collections::VecDeque, time::Duration};
use web_time::Instant;

/// Converts a content coordinate into a fractional index among sorted centers.
#[must_use]
fn picker_position(centers: &[f64], at: f64) -> f64 {
    if centers.len() < 2 {
        return 0.0;
    }
    let low = centers
        .partition_point(|center| *center <= at)
        .saturating_sub(1)
        .min(centers.len() - 2);
    let span = centers[low + 1] - centers[low];
    if span > 0.0 {
        low as f64 + (at - centers[low]) / span
    } else {
        low as f64
    }
}

/// Finds the enabled option nearest a fractional index.
fn nearest_enabled(position: f64, count: usize, disabled: impl Fn(usize) -> bool) -> Option<usize> {
    if count == 0 {
        return None;
    }
    let start = (position.round() as usize).min(count - 1);
    let lean_right = position >= start as f64;
    for distance in 0..count {
        let left = start.checked_sub(distance);
        let right = start.checked_add(distance).filter(|index| *index < count);
        let sides = if lean_right {
            [right, left]
        } else {
            [left, right]
        };
        if let Some(index) = sides.into_iter().flatten().find(|index| !disabled(*index)) {
            return Some(index);
        }
    }
    None
}

/// An option in a native scroll picker.
#[derive(Clone, Debug)]
pub struct ScrollPickerOption {
    /// Accessible and visible option name.
    pub label: SharedString,
    /// Whether the option is excluded from user selection.
    pub disabled: bool,
}

#[derive(Debug)]
struct PickerDrag {
    from: f64,
    offset: f64,
    samples: VecDeque<(Instant, f64)>,
}

impl PickerDrag {
    fn sample(&mut self, position: f64) {
        let now = Instant::now();
        while self
            .samples
            .front()
            .is_some_and(|(time, _)| (now - *time).as_millis() > 70)
        {
            self.samples.pop_front();
        }
        self.samples.push_back((now, position));
    }

    fn projection(&self) -> f64 {
        let Some(&(latest, end)) = self.samples.back() else {
            return 0.0;
        };
        let Some(&(first, start)) = self.samples.front() else {
            return 0.0;
        };
        let time = (latest - first).as_secs_f64() * 1000.0;
        if time < 1.0 || latest.elapsed().as_millis() > 40 {
            return 0.0;
        }
        let rate = 0.998;
        ((end - start) / time).clamp(-8.0, 8.0) * rate / (1.0 - rate)
    }
}

// GPUI has no browser smooth-scroll curve. Use the same ease-out as Virtualizer.
const GLIDE: Duration = Duration::from_millis(200);
const REST: Duration = Duration::from_millis(120);

struct Glide {
    start: f64,
    started: Instant,
}

type OptionRenderer = Box<dyn Fn(&ScrollPickerOption, f64) -> gpui::Div>;

/// An accessible native wheel picker that centers the selected option.
pub struct ScrollPicker {
    label: Option<SharedString>,
    render_option: Option<OptionRenderer>,
    rtl: bool,
    glide: Option<Glide>,
    on_select: Option<ScrollPickerSelect>,
    options: Vec<ScrollPickerOption>,
    selected: Option<usize>,
    axis: ScrollAxis,
    item_extent: f64,
    viewport: f64,
    extents: Vec<f64>,
    centers: Vec<f64>,
    scroll: ScrollHandle,
    focus: FocusHandle,
    option_focus: Vec<FocusHandle>,
    rendered_selection: Option<usize>,
    offset: f64,
    drag: Option<PickerDrag>,
    dragged: bool,
    settle: Option<gpui::Task<()>>,
}

impl fmt::Debug for ScrollPicker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ScrollPicker")
            .field("options", &self.options)
            .field("selected", &self.selected)
            .field("axis", &self.axis)
            .finish_non_exhaustive()
    }
}

impl ScrollPicker {
    /// Creates a wheel with uniform items. The extent is clamped to at least one pixel.
    fn new(
        options: Vec<ScrollPickerOption>,
        selected: Option<usize>,
        axis: ScrollAxis,
        item_extent: f32,
        cx: &mut Context<Self>,
    ) -> Self {
        let item_extent = if item_extent.is_finite() {
            f64::from(item_extent.max(1.0))
        } else {
            1.0
        };
        let extents = vec![item_extent; options.len()];
        let centers = (0..options.len())
            .map(|index| (index as f64 + 0.5) * item_extent)
            .collect();
        let option_focus = options.iter().map(|_| cx.focus_handle()).collect();
        let mut picker = Self {
            label: None,
            render_option: None,
            rtl: false,
            glide: None,
            options,
            on_select: None,
            selected: None,
            axis,
            item_extent,
            extents,
            centers,
            viewport: 0.0,
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle().tab_stop(true),
            option_focus,
            rendered_selection: None,
            offset: 0.0,
            drag: None,
            dragged: false,
            settle: None,
        };
        picker.selected = selected.filter(|index| picker.enabled(*index));
        picker
    }

    /// Names the bound listbox for assistive technology.
    pub fn set_label(&mut self, label: impl Into<SharedString>, cx: &mut Context<Self>) {
        let label = label.into();
        if self.label.as_ref() != Some(&label) {
            self.label = Some(label);
            cx.notify();
        }
    }

    /// Draws each option's contents using its signed distance from the center in rows.
    /// The picker retains focus, input handling and the accessible option name.
    pub fn set_option_renderer(
        &mut self,
        render: impl Fn(&ScrollPickerOption, f64) -> gpui::Div + 'static,
        cx: &mut Context<Self>,
    ) {
        self.render_option = Some(Box::new(render));
        cx.notify();
    }

    /// Sets the reading direction of a horizontal wheel. Logical option indices stay in data order.
    pub fn set_rtl(&mut self, rtl: bool, cx: &mut Context<Self>) {
        if self.axis == ScrollAxis::Horizontal && self.rtl != rtl {
            self.rtl = rtl;
            self.realign(cx);
        }
    }

    /// The currently selected index.
    #[must_use]
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// Centers a new enabled selection without emitting a user selection event.
    /// Reflecting the current selection back leaves scrolling undisturbed.
    pub fn set_selected(&mut self, index: usize, cx: &mut Context<Self>) -> bool {
        if !self.enabled(index) {
            return false;
        }
        if self.selected != Some(index) {
            self.center(index, cx);
        }
        true
    }

    fn center(&mut self, index: usize, cx: &mut Context<Self>) {
        self.settle = None;
        self.drag = None;
        let animate = self.selected.is_some() && self.viewport > 0. && !cx.reduce_motion();
        self.selected = Some(index);
        let target = self.target(index);
        self.glide = if animate && (self.offset - target).abs() >= 1. {
            Some(Glide {
                start: self.offset,
                started: cx.background_executor().now(),
            })
        } else {
            self.write(target);
            None
        };
        cx.notify();
    }

    /// Sets measured option extents and recenters the current selection.
    /// Invalid geometry leaves the current sizes in place.
    pub fn set_option_extents(&mut self, extents: &[f32], cx: &mut Context<Self>) -> bool {
        if extents.len() != self.options.len()
            || extents.iter().any(|size| !size.is_finite() || *size <= 0.0)
        {
            return false;
        }
        let mut start = 0.0;
        self.extents = extents.iter().map(|size| f64::from(*size)).collect();
        self.centers = self
            .extents
            .iter()
            .map(|size| {
                let center = start + size / 2.0;
                start += size;
                center
            })
            .collect();
        self.realign(cx);
        true
    }

    fn target(&self, index: usize) -> f64 {
        self.centers[index] + self.inset(true) - self.viewport / 2.
    }

    fn realign(&mut self, cx: &mut Context<Self>) {
        self.glide = None;
        self.settle = None;
        self.drag = None;
        self.write(
            self.selected
                .map_or(self.offset, |index| self.target(index)),
        );
        cx.notify();
    }

    fn animate(&mut self, window: &Window, cx: &Context<Self>) {
        let (Some(glide), Some(selected)) = (&self.glide, self.selected) else {
            return;
        };
        let elapsed = cx
            .background_executor()
            .now()
            .saturating_duration_since(glide.started);
        let target = self.target(selected);
        if elapsed >= GLIDE || cx.reduce_motion() {
            self.glide = None;
            self.write(target);
        } else {
            let progress = elapsed.as_secs_f64() / GLIDE.as_secs_f64();
            self.write(target + (glide.start - target) * (1. - progress).powi(3));
            window.request_animation_frame();
        }
    }

    fn along(&self, point: gpui::Point<gpui::Pixels>) -> f64 {
        let value = f64::from(f32::from(self.axis.component(point)));
        if self.rtl { -value } else { value }
    }

    /// The option's signed distance from the center in item units.
    #[must_use]
    pub fn option_offset(&self, index: usize) -> f64 {
        // Match --picker-offset, including Math.round's tie toward +infinity.
        ((index as f64 - self.position()) * 1000. + 0.5).floor() / 1000.
    }

    fn position(&self) -> f64 {
        let at = self.offset + self.viewport / 2.0 - self.inset(true);
        let position = picker_position(&self.centers, at);
        // A native scroll offset can round to a neighboring pixel.
        let nearest = position.round();
        if nearest >= 0.
            && self
                .centers
                .get(nearest as usize)
                .is_some_and(|center| (center - at).abs() < 1.)
        {
            nearest
        } else {
            position
        }
    }

    fn inset(&self, leading: bool) -> f64 {
        let extent = if leading {
            self.extents.first()
        } else {
            self.extents.last()
        };
        extent.map_or(0.0, |extent| ((self.viewport - extent) / 2.0).max(0.0))
    }

    fn enabled(&self, index: usize) -> bool {
        self.options
            .get(index)
            .is_some_and(|option| !option.disabled)
    }

    fn write(&mut self, offset: f64) {
        let end = self
            .centers
            .last()
            .zip(self.extents.last())
            .map_or(0.0, |(center, extent)| center + extent / 2.0);
        let max = (end + self.inset(true) + self.inset(false) - self.viewport).max(0.0);
        self.offset = offset.clamp(0.0, max);
        self.axis.write(
            &self.scroll,
            if self.rtl {
                max - self.offset
            } else {
                self.offset
            },
        );
    }

    fn choose(&mut self, index: usize, cx: &mut Context<Self>) {
        self.choose_with(index, None, cx);
    }

    fn emit_selection(&self, index: usize, event: Option<InputEvent>, cx: &mut Context<Self>) {
        if let Some(on_select) = self.on_select.clone() {
            let element = self.option_focus[index].clone();
            cx.defer(move |_| on_select(index, ScrollPickerSelectDetails { element, event }));
        }
    }

    fn choose_with(&mut self, index: usize, event: Option<InputEvent>, cx: &mut Context<Self>) {
        if !self.enabled(index) {
            return;
        }
        let changed = self.selected != Some(index);
        // Settling a user gesture still centers a row already reported in motion.
        self.center(index, cx);
        if changed {
            self.emit_selection(index, event, cx);
        }
    }

    fn follow_position(&mut self, cx: &mut Context<Self>) {
        let index = self.position().round() as usize;
        if self.enabled(index) && self.selected != Some(index) {
            self.selected = Some(index);
            self.emit_selection(index, None, cx);
        }
    }

    fn finish_drag(&mut self, cx: &mut Context<Self>) {
        if let Some(drag) = self.drag.take()
            && self.dragged
        {
            let projected_center =
                self.offset - drag.projection() + self.viewport / 2.0 - self.inset(true);
            self.select_near(picker_position(&self.centers, projected_center), None, cx);
        }
    }

    fn select_near(&mut self, position: f64, event: Option<InputEvent>, cx: &mut Context<Self>) {
        if let Some(index) =
            nearest_enabled(position, self.options.len(), |index| !self.enabled(index))
        {
            self.choose_with(index, event, cx);
        }
    }
}

impl Focusable for ScrollPicker {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for ScrollPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use gpui::{MouseButton, ScrollEvent, prelude::FluentBuilder};

        self.animate(window, cx);
        if self.rendered_selection != self.selected
            && let (Some(previous), Some(selected)) = (self.rendered_selection, self.selected)
            && self.option_focus[previous].is_focused(window)
        {
            let previous = self.option_focus[previous].clone();
            let next = self.option_focus[selected].clone();
            window.defer(cx, move |window, cx| {
                if previous.is_focused(window) {
                    next.focus(window, cx);
                }
            });
        }
        self.rendered_selection = self.selected;

        let axis = self.axis;
        let (leading, trailing) = (px(self.inset(true) as f32), px(self.inset(false) as f32));
        let weak = cx.entity().downgrade();
        let scroll = self.scroll.clone();
        let viewport = div()
            .on_children_prepainted(move |_, window, cx| {
                let size = axis.extent(scroll.bounds());
                let weak = weak.clone();
                window.defer(cx, move |_, cx| {
                    let _ = weak.update(cx, |picker, cx| {
                        if picker.viewport != size {
                            picker.viewport = size;
                            if picker.glide.is_none()
                                && picker.settle.is_none()
                                && picker.drag.is_none()
                            {
                                picker.realign(cx);
                            } else {
                                cx.notify();
                            }
                        }
                    });
                });
            })
            .id("scroll-picker")
            .size_full()
            .role(Role::ListBox)
            .when_some(self.label.clone(), |list, label| list.aria_label(label))
            .aria_orientation(match axis {
                ScrollAxis::Vertical => gpui::accesskit::Orientation::Vertical,
                ScrollAxis::Horizontal => gpui::accesskit::Orientation::Horizontal,
            })
            .track_focus(&self.focus)
            .tab_stop(true)
            .track_scroll(&self.scroll)
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                if window.default_prevented() {
                    return;
                }
                let spacing = this
                    .centers
                    .last()
                    .zip(this.centers.first())
                    .filter(|_| this.centers.len() > 1)
                    .map_or(this.item_extent, |(last, first)| {
                        (last - first) / (this.centers.len() - 1) as f64
                    });
                let page = (this.viewport / spacing).round().max(2.0) as isize - 1;
                let from = this
                    .selected
                    .unwrap_or_else(|| this.position().round() as usize);
                let key = match event.keystroke.key.as_str() {
                    "left" if this.rtl => "right",
                    "right" if this.rtl => "left",
                    key => key,
                };
                let (step, initial) = match (this.axis, key) {
                    (_, "pageup" | "pagedown") if this.options.len() >= 2 => {
                        let delta = if event.keystroke.key == "pageup" {
                            -page
                        } else {
                            page
                        };
                        let target = from
                            .saturating_add_signed(delta)
                            .min(this.options.len() - 1);
                        this.select_near(target as f64, Some(InputEvent::Key(event.clone())), cx);
                        window.prevent_default();
                        cx.stop_propagation();
                        return;
                    }
                    (_, "home") => (1, 0),
                    (_, "end") => (-1, this.options.len().saturating_sub(1)),
                    (ScrollAxis::Vertical, "up") | (ScrollAxis::Horizontal, "left") => {
                        (-1, from.saturating_sub(1))
                    }
                    (ScrollAxis::Vertical, "down") | (ScrollAxis::Horizontal, "right") => {
                        (1, from.saturating_add(1))
                    }
                    _ => return,
                };
                let mut next = initial;
                while next < this.options.len() {
                    if this.enabled(next) {
                        this.choose_with(next, Some(InputEvent::Key(event.clone())), cx);
                        break;
                    }
                    let Some(index) = next.checked_add_signed(step) else {
                        break;
                    };
                    next = index;
                }
                window.prevent_default();
                cx.stop_propagation();
            }))
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                let mut delta = event.delta.pixel_delta(px(this.item_extent as f32));
                if event.modifiers.shift && delta.x == px(0.) {
                    delta.x = delta.y;
                    delta.y = px(0.);
                }
                let movement = this.along(delta);
                if movement == 0.0 {
                    // GPUI's overflow handler can apply the unshifted delta first.
                    this.write(this.offset);
                    cx.stop_propagation();
                    return;
                }
                this.glide = None;
                this.write(this.offset - movement);
                this.follow_position(cx);
                this.settle = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(REST).await;
                    let _ = this.update(cx, |picker, cx| {
                        picker.select_near(picker.position(), None, cx)
                    });
                }));
                cx.notify();
                cx.stop_propagation();
            }))
            .capture_any_mouse_down(cx.listener(|this, _, _, _| {
                this.glide = None;
                this.settle = None;
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseDownEvent, window, cx| {
                    this.focus.focus(window, cx);
                    this.dragged = false;
                    let from = this.along(event.position);
                    this.drag = Some(PickerDrag {
                        from,
                        offset: this.offset,
                        samples: VecDeque::from([(Instant::now(), from)]),
                    });
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &gpui::MouseMoveEvent, _, cx| {
                let position = this.along(event.position);
                if let Some(drag) = &mut this.drag {
                    let delta = position - drag.from;
                    if this.dragged || delta.abs() >= 4.0 {
                        drag.sample(position);
                        let offset = drag.offset - delta;
                        this.dragged = true;
                        this.write(offset);
                        this.follow_position(cx);
                        cx.notify();
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.finish_drag(cx);
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.finish_drag(cx);
                }),
            );
        let viewport = match axis {
            ScrollAxis::Vertical => viewport
                .flex()
                .flex_col()
                .overflow_y_scroll()
                .restrict_scroll_to_axis()
                .pt(leading)
                .pb(trailing),
            ScrollAxis::Horizontal => viewport
                .flex()
                .flex_row()
                .overflow_x_scroll()
                .restrict_scroll_to_axis()
                .pl(if self.rtl { trailing } else { leading })
                .pr(if self.rtl { leading } else { trailing }),
        };
        let entity = cx.entity().downgrade();
        let count = self.options.len();
        viewport.children((0..count).map(|physical| {
            let index = if self.rtl {
                count - physical - 1
            } else {
                physical
            };
            let option = &self.options[index];
            let extent = px(self.extents[index] as f32);
            let entity = entity.clone();
            let item = div()
                .id(index)
                .role(Role::ListBoxOption)
                .aria_selected(self.selected == Some(index))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .aria_label(option.label.clone())
                .when(option.disabled, |row| {
                    row.a11y_synthetic_children(|tree| tree.parent_node().set_disabled())
                })
                .map(|row| match &self.render_option {
                    Some(render) => row.child(render(option, self.option_offset(index))),
                    None => row.child(option.label.clone()),
                })
                .when(!option.disabled, |row| {
                    row.track_focus(&self.option_focus[index])
                        .on_a11y_action(gpui::accesskit::Action::Click, move |_, _, cx| {
                            let _ = entity.update(cx, |picker, cx| picker.choose(index, cx));
                        })
                        .on_click(
                            cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                                if !this.dragged {
                                    this.option_focus[index].focus(window, cx);
                                    this.choose_with(
                                        index,
                                        Some(InputEvent::Click(event.clone())),
                                        cx,
                                    );
                                }
                            }),
                        )
                });
            match axis {
                ScrollAxis::Vertical => item.h(extent).w_full(),
                ScrollAxis::Horizontal => item.w(extent).h_full(),
            }
        }))
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "lists")))]
mod tests {
    use super::*;
    use gpui::VisualContext;

    struct PickerHost {
        height: f32,
        picker: gpui::Entity<ScrollPicker>,
    }

    impl Render for PickerHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .w(px(180.))
                .h(px(self.height))
                .child(self.picker.clone())
        }
    }

    fn options(count: usize, disabled: Option<usize>) -> Vec<ScrollPickerOption> {
        (0..count)
            .map(|index| ScrollPickerOption {
                label: index.to_string().into(),
                disabled: Some(index) == disabled,
            })
            .collect()
    }

    fn mount_picker(
        cx: &mut gpui::TestAppContext,
        items: Vec<ScrollPickerOption>,
        selected: usize,
        item_extent: f32,
        on_select: Option<ScrollPickerSelect>,
    ) -> (gpui::Entity<ScrollPicker>, &mut gpui::VisualTestContext) {
        let (host, visual) = cx.add_window_view(|_, cx| PickerHost {
            height: 180.,
            picker: bind_scroll_picker(
                ScrollPickerOptions {
                    on_select,
                    ..Default::default()
                },
                items,
                Some(selected),
                item_extent,
                cx,
            ),
        });
        let picker = host.read_with(visual, |host, _| host.picker.clone());
        (picker, visual)
    }

    fn silent() -> Option<ScrollPickerSelect> {
        Some(Rc::new(|_, _| {
            panic!("layout or external changes must not select an option")
        }))
    }

    fn advance(visual: &mut gpui::VisualTestContext, ms: u64) {
        visual
            .executor()
            .advance_clock(std::time::Duration::from_millis(ms));
        visual.update(|window, cx| window.draw(cx).clear(cx));
        visual.run_until_parked();
    }

    #[gpui::test]
    fn picker_moves_between_choices_without_selecting_intermediate_rows(
        cx: &mut gpui::TestAppContext,
    ) {
        let events = Rc::new(std::cell::RefCell::new(Vec::new()));
        let recorded = events.clone();
        let (picker, visual) = mount_picker(
            cx,
            options(11, None),
            0,
            36.,
            Some(Rc::new(move |index, _| recorded.borrow_mut().push(index))),
        );
        visual.focus(&picker);
        visual.simulate_keystrokes("end");
        advance(visual, 80);
        let halfway = picker.read_with(visual, |picker, _| {
            assert_eq!(picker.selected(), Some(10));
            picker.axis.offset(&picker.scroll)
        });
        assert!(halfway > 0. && halfway < 360., "offset {halfway}");
        assert_eq!(*events.borrow(), [10]);

        // A middle press interrupts native smooth scrolling without finishing the jump.
        visual.simulate_event(gpui::MouseDownEvent {
            button: gpui::MouseButton::Middle,
            position: gpui::point(px(30.), px(30.)),
            ..Default::default()
        });
        advance(visual, 300);
        picker.read_with(visual, |picker, _| {
            assert_eq!(picker.axis.offset(&picker.scroll), halfway)
        });
        picker.update(visual, |picker, cx| assert!(picker.set_selected(0, cx)));
        advance(visual, 80);
        picker.read_with(visual, |picker, _| {
            let offset = picker.axis.offset(&picker.scroll);
            assert!(offset > 0. && offset < halfway);
        });
        visual.update(|_, cx| cx.set_reduce_motion(true));
        advance(visual, 1);
        picker.read_with(visual, |picker, _| {
            assert_eq!(picker.axis.offset(&picker.scroll), 0.)
        });
        visual.simulate_keystrokes("down");
        picker.read_with(visual, |picker, _| {
            assert_eq!(picker.axis.offset(&picker.scroll), 36.)
        });
        assert_eq!(*events.borrow(), [10, 1]);
    }

    #[gpui::test]
    fn horizontal_picker_reverses_position_keys_and_wheels_in_rtl(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| cx.set_reduce_motion(true));
        let (host, visual) = cx.add_window_view(|_, cx| PickerHost {
            height: 48.,
            picker: bind_scroll_picker(
                ScrollPickerOptions {
                    orientation: ScrollAxis::Horizontal,
                    ..Default::default()
                },
                options(5, None),
                Some(0),
                36.,
                cx,
            ),
        });
        let picker = host.read_with(visual, |host, _| host.picker.clone());
        picker.update(visual, |picker, cx| picker.set_rtl(true, cx));
        visual.focus(&picker);
        visual.run_until_parked();
        let check = |visual: &mut gpui::VisualTestContext, selected, physical| {
            visual.run_until_parked();
            picker.read_with(visual, |picker, _| {
                assert_eq!(picker.selected(), Some(selected));
                assert_eq!(picker.option_offset(selected), 0.);
                assert_eq!(picker.axis.offset(&picker.scroll), physical);
            });
        };
        check(visual, 0, 144.);
        visual.simulate_keystrokes("left");
        check(visual, 1, 108.);
        visual.simulate_keystrokes("right");
        check(visual, 0, 144.);
        // The item one place left of center is the next logical option.
        visual.simulate_click(gpui::point(px(54.), px(24.)), gpui::Modifiers::none());
        check(visual, 1, 108.);
        for (x, y, shift) in [(36., 0., false), (0., 36., true)] {
            visual.simulate_event(gpui::ScrollEvent {
                position: gpui::point(px(90.), px(24.)),
                delta: gpui::ScrollDelta::Pixels(gpui::point(px(x), px(y))),
                modifiers: gpui::Modifiers {
                    shift,
                    ..Default::default()
                },
                ..Default::default()
            });
        }
        check(visual, 3, 36.);
        picker.update(visual, |picker, cx| picker.set_rtl(false, cx));
        check(visual, 3, 108.);
    }

    #[gpui::test]
    fn custom_wheel_contents_follow_the_scroll_position_and_keep_option_semantics(
        cx: &mut gpui::TestAppContext,
    ) {
        let (picker, visual) = mount_picker(cx, options(4, Some(3)), 1, 36., None);
        visual.simulate_accessibility_activation();
        let offsets = Rc::new(std::cell::RefCell::new([0.; 4]));
        let observed = offsets.clone();
        picker.update(visual, |picker, cx| {
            picker.set_label("Hours", cx);
            picker.set_option_renderer(
                move |option, offset| {
                    observed.borrow_mut()[option.label.parse::<usize>().unwrap()] = offset;
                    div().child("custom")
                },
                cx,
            );
        });
        visual.run_until_parked();
        assert_eq!(*offsets.borrow(), [-1., 0., 1., 2.]);
        visual.focus(&picker);
        visual.simulate_keystrokes("down");
        advance(visual, 220);
        assert_eq!(*offsets.borrow(), [-2., -1., 0., 1.]);
        let tree = visual.update(|window, _| window.debug_a11y_tree_json().unwrap());
        let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
        let nodes = tree["nodes"].as_object().unwrap();
        let node = |role: &str, label: &str| {
            nodes
                .values()
                .map(|node| &node["aria"])
                .find(|aria| aria["label"] == label && aria["role"] == role)
                .unwrap_or_else(|| panic!("missing {role} {label} in {tree}"))
        };
        node("ListBox", "Hours");
        let current = node("ListBoxOption", "2");
        assert_eq!(current["selected"], true);
        let disabled = node("ListBoxOption", "3");
        assert_eq!(disabled["selected"], false);
        // GPUI's debug projection includes supported actions but omits the disabled flag.
        for action in ["Click", "Focus"] {
            let supports = |aria: &serde_json::Value| {
                aria["on_action"]
                    .as_array()
                    .is_some_and(|actions| actions.iter().any(|item| item == action))
            };
            assert!(supports(current), "{current}");
            assert!(!supports(disabled), "{disabled}");
        }
        visual.simulate_keystrokes("down");
        visual.run_until_parked();
        picker.read_with(visual, |picker, _| assert_eq!(picker.selected(), Some(2)));
    }

    #[gpui::test]
    fn picker_keeps_logical_scroll_units_across_display_scales(cx: &mut gpui::TestAppContext) {
        let (picker, visual) = mount_picker(cx, options(3, None), 1, 36., silent());
        for scale in [1., 2., 1.] {
            visual.simulate_scale_factor_change(scale);
            visual.run_until_parked();
            visual.update(|window, _| assert_eq!(window.scale_factor(), scale));
            picker.read_with(visual, |picker, _| {
                assert_eq!(picker.viewport, 180.);
                assert_eq!(picker.axis.offset(&picker.scroll), 36.);
                assert_eq!(picker.option_offset(1), 0.);
            });
        }
    }

    #[gpui::test]
    fn picker_tolerates_subpixel_scroll_rounding_only_inside_one_pixel(
        cx: &mut gpui::TestAppContext,
    ) {
        let (picker, visual) = mount_picker(cx, options(3, None), 1, 36., silent());
        for (movement, expected) in [(0.5, 0.), (0.5, -0.028)] {
            visual.simulate_event(gpui::ScrollEvent {
                position: gpui::point(px(30.), px(30.)),
                delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(-movement))),
                ..Default::default()
            });
            visual.run_until_parked();
            picker.read_with(visual, |picker, _| {
                assert_eq!(picker.option_offset(1), expected)
            });
        }
    }

    #[gpui::test]
    fn keyboard_navigation_centers_enabled_options(cx: &mut gpui::TestAppContext) {
        let (picker, visual) = mount_picker(cx, options(30, Some(1)), 0, 24., None);
        visual.focus(&picker);
        visual.simulate_keystrokes("down");
        picker.read_with(visual, |picker, _| assert_eq!(picker.selected(), Some(2)));
        visual.simulate_keystrokes("end");
        advance(visual, 220);
        picker.read_with(visual, |picker, _| {
            assert_eq!(picker.selected(), Some(29));
            assert_eq!(picker.axis.offset(&picker.scroll), 29.0 * 24.0);
        });
        picker.update(visual, |picker, cx| {
            let mut extents = [24.0; 30];
            extents[0] = 44.0;
            extents[29] = 34.0;
            assert!(picker.set_option_extents(&extents, cx));
        });
        visual.run_until_parked();
        picker.read_with(visual, |picker, _| {
            assert_eq!(picker.axis.offset(&picker.scroll), 29.0 * 24.0 + 15.0);
            assert_eq!(picker.option_offset(29), 0.0);
        });
    }

    #[gpui::test]
    fn page_down_reports_the_centered_option_once(cx: &mut gpui::TestAppContext) {
        let events = Rc::new(std::cell::RefCell::new(Vec::new()));
        let recorded = events.clone();
        let (picker, visual) = mount_picker(
            cx,
            options(3, None),
            1,
            36.,
            Some(Rc::new(move |index, _| recorded.borrow_mut().push(index))),
        );
        visual.run_until_parked();
        assert!(events.borrow().is_empty());
        visual.focus(&picker);
        visual.simulate_keystrokes("pagedown");
        assert_eq!(*events.borrow(), [2]);
        advance(visual, 220);
        assert_eq!(*events.borrow(), [2]);
        picker.read_with(visual, |picker, _| {
            assert_eq!(picker.selected(), Some(2));
            assert_eq!(picker.option_offset(2), 0.0);
        });
    }

    #[gpui::test]
    fn page_keys_respect_prevention_and_report_the_origination_once(cx: &mut gpui::TestAppContext) {
        use std::cell::{Cell, RefCell};

        struct View {
            picker: gpui::Entity<ScrollPicker>,
            prevent: Rc<Cell<bool>>,
        }
        impl Render for View {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let prevent = self.prevent.clone();
                div()
                    .h(px(90.))
                    .capture_key_down(move |event, window, _| {
                        if prevent.get() && event.keystroke.key == "pagedown" {
                            window.prevent_default();
                        }
                    })
                    .child(self.picker.clone())
            }
        }
        let prevent = Rc::new(Cell::new(true));
        let events = Rc::new(RefCell::new(Vec::new()));
        let observed = events.clone();
        let (view, visual) = cx.add_window_view(|_, cx| View {
            picker: bind_scroll_picker(
                ScrollPickerOptions {
                    on_select: Some(Rc::new(move |index, details| {
                        let Some(InputEvent::Key(event)) = details.event else {
                            panic!("missing Page key");
                        };
                        observed.borrow_mut().push((index, event.keystroke.key));
                    })),
                    ..Default::default()
                },
                options(3, None),
                Some(1),
                30.,
                cx,
            ),
            prevent: prevent.clone(),
        });
        let picker = view.read_with(visual, |view, _| view.picker.clone());
        visual.focus(&picker);
        visual.simulate_keystrokes("pagedown");
        visual.run_until_parked();
        assert!(events.borrow().is_empty());
        picker.read_with(visual, |picker, _| assert_eq!(picker.selected(), Some(1)));
        prevent.set(false);
        visual.simulate_keystrokes("pagedown pagedown");
        advance(visual, 220);
        assert_eq!(events.borrow().as_slice(), [(2, "pagedown".to_owned())]);
        picker.read_with(visual, |picker, _| {
            assert_eq!(picker.selected(), Some(2));
            assert_eq!(picker.option_offset(2), 0.);
        });
    }

    #[gpui::test]
    fn page_down_falls_back_from_a_disabled_last_option(cx: &mut gpui::TestAppContext) {
        let (picker, visual) = mount_picker(cx, options(4, Some(3)), 0, 36., None);
        visual.run_until_parked();
        visual.focus(&picker);
        visual.simulate_keystrokes("pagedown");
        picker.read_with(visual, |picker, _| assert_eq!(picker.selected(), Some(2)));
    }

    #[test]
    fn position_interpolates_unequal_centers_and_extrapolates() {
        let centers = [10.0, 20.0, 50.0];
        assert_eq!(picker_position(&centers, 5.0), -0.5);
        assert_eq!(picker_position(&centers, 35.0), 1.5);
        assert_eq!(picker_position(&centers, 80.0), 3.0);
    }

    #[test]
    fn disabled_neighbors_are_resolved_in_the_direction_of_the_center() {
        assert_eq!(nearest_enabled(2.2, 5, |index| index == 2), Some(3));
        assert_eq!(nearest_enabled(1.8, 5, |index| index == 2), Some(1));
        assert_eq!(nearest_enabled(0.0, 5, |_| true), None);
    }

    #[gpui::test]
    fn external_selection_centers_silently_and_moves_option_focus(cx: &mut gpui::TestAppContext) {
        let (view, visual) = mount_picker(cx, options(3, None), 1, 36., silent());
        visual.run_until_parked();
        let old = view.read_with(visual, |picker, _| {
            assert_eq!(picker.axis.offset(&picker.scroll), 36.);
            assert_eq!(
                (0..3)
                    .map(|index| picker.option_offset(index))
                    .collect::<Vec<_>>(),
                [-1., 0., 1.]
            );
            picker.option_focus[1].clone()
        });
        visual.update(|window, cx| old.focus(window, cx));
        view.update(visual, |picker, cx| assert!(picker.set_selected(0, cx)));
        advance(visual, 220);
        let next = view.read_with(visual, |picker, _| {
            assert_eq!(picker.axis.offset(&picker.scroll), 0.);
            picker.option_focus[0].clone()
        });
        visual.update(|window, _| assert!(next.is_focused(window)));
    }

    #[gpui::test]
    fn wheel_idle_centers_once_and_middle_press_cancels_settle(cx: &mut gpui::TestAppContext) {
        let events = Rc::new(std::cell::RefCell::new(Vec::new()));
        let recorded = events.clone();
        let (view, visual) = mount_picker(
            cx,
            options(5, None),
            1,
            36.,
            Some(Rc::new(move |index, _| recorded.borrow_mut().push(index))),
        );
        visual.run_until_parked();
        let wheel = |visual: &mut gpui::VisualTestContext, x, y, shift| {
            visual.simulate_event(gpui::ScrollEvent {
                position: gpui::point(px(30.), px(30.)),
                delta: gpui::ScrollDelta::Pixels(gpui::point(px(x), px(y))),
                modifiers: gpui::Modifiers {
                    shift,
                    ..Default::default()
                },
                ..Default::default()
            });
        };
        wheel(visual, 0., -24., false);
        visual.run_until_parked();
        view.read_with(visual, |picker, _| {
            assert_eq!(picker.axis.offset(&picker.scroll), 60.);
            assert_eq!(picker.selected(), Some(2));
            assert_eq!(picker.option_offset(1), -0.667);
            assert_eq!(picker.option_offset(2), 0.333);
        });
        visual.simulate_event(gpui::ScrollEvent {
            position: gpui::point(px(30.), px(30.)),
            touch_phase: gpui::TouchPhase::Ended,
            ..Default::default()
        });
        view.read_with(visual, |picker, _| {
            assert_eq!(picker.axis.offset(&picker.scroll), 60.)
        });
        // Reflecting on_select into the controlled value must not end the ongoing wheel gesture.
        view.update(visual, |picker, cx| assert!(picker.set_selected(2, cx)));
        wheel(visual, -40., 0., false);
        if !cfg!(target_os = "macos") {
            wheel(visual, 0., -40., true);
        }
        advance(visual, 119);
        view.read_with(visual, |picker, _| {
            assert_eq!(picker.axis.offset(&picker.scroll), 60.)
        });
        advance(visual, 1);
        advance(visual, 220);
        view.read_with(visual, |picker, _| {
            assert_eq!(picker.axis.offset(&picker.scroll), 72.)
        });

        assert_eq!(*events.borrow(), [2]);
        wheel(visual, 0., -24., false);
        visual.run_until_parked();
        visual.simulate_event(gpui::MouseDownEvent {
            button: gpui::MouseButton::Middle,
            position: gpui::point(px(30.), px(30.)),
            ..Default::default()
        });
        advance(visual, 350);
        view.read_with(visual, |picker, _| {
            assert_eq!(picker.axis.offset(&picker.scroll), 96.)
        });
    }

    #[test]
    fn picker_geometry_rounds_and_clamps() {
        let centers = [20., 60., 100., 140.];
        for (offset, position) in [
            (20., 0.),
            (100., 2.),
            (140., 3.),
            (70., 1.25),
            (80., 1.5),
            (0., -0.5),
            (160., 3.5),
        ] {
            assert_eq!(picker_position(&centers, offset), position);
        }
        assert_eq!(picker_position(&[], 50.), 0.);
        assert_eq!(picker_position(&[25.], 50.), 0.);
        for (position, nearest) in [(1.4, 1), (1.6, 2), (-0.8, 0), (7., 4)] {
            assert_eq!(nearest_enabled(position, 5, |_| false), Some(nearest));
        }
        assert_eq!(nearest_enabled(4., 5, |index| index >= 2), Some(1));
        assert_eq!(nearest_enabled(1., 3, |_| true), None);
    }

    #[gpui::test]
    fn a_picker_centers_silently_when_first_given_a_fractional_viewport(
        cx: &mut gpui::TestAppContext,
    ) {
        let (host, visual) = cx.add_window_view(|_, cx| PickerHost {
            height: 0.,
            picker: bind_scroll_picker(
                ScrollPickerOptions {
                    on_select: silent(),
                    ..Default::default()
                },
                options(3, None),
                Some(1),
                36.,
                cx,
            ),
        });
        let picker = host.read_with(visual, |host, _| host.picker.clone());
        picker.read_with(visual, |picker, _| assert_eq!(picker.viewport, 0.));
        host.update(visual, |host, cx| {
            host.height = 180.5;
            cx.notify();
        });
        visual.run_until_parked();
        picker.read_with(visual, |picker, _| {
            assert!(picker.viewport > 0.);
            assert_eq!(picker.axis.offset(&picker.scroll), 36.);
            assert_eq!(picker.option_offset(1), 0.);
        });
    }
}
