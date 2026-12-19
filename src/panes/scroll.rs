use super::{PaneAxis, PaneContent};
use gpui::accesskit::{Action, ActionData, Role};
use gpui::prelude::FluentBuilder;
use gpui::{
    Bounds, Context, FocusHandle, Focusable, InteractiveElement, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Render, ScrollHandle,
    SharedString, StatefulInteractiveElement, Styled, Task, Window, canvas, div, fill, point, px,
    rgb, size,
};
use std::{cell::Cell, rc::Rc, time::Duration};

const EDGE_TOLERANCE: Pixels = px(1.);

/// Controls when a scroll area's scrollbars are shown.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ScrollbarVisibility {
    /// Show a scrollbar whenever its axis overflows.
    #[default]
    Auto,
    /// Show each configured scrollbar even when its axis fits.
    Always,
    /// Show an overflowing scrollbar during scrolling or dragging.
    Scroll,
    /// Show an overflowing scrollbar during scrolling, dragging, or area hover.
    Hover,
}

#[derive(Debug, Default)]
struct AxisVisibility {
    shown: bool,
    scrolling: bool,
    end_scroll: Option<Task<()>>,
    hide: Option<Task<()>>,
}

/// A native overflow viewport with a draggable scrollbar.
#[derive(Debug)]
pub struct ScrollArea {
    label: SharedString,
    content: PaneContent,
    axis: PaneAxis,
    scroll: ScrollHandle,
    focus: FocusHandle,
    bar_focus: [FocusHandle; 2],
    tracks: [Rc<Cell<Bounds<Pixels>>>; 2],
    both_axes: bool,
    rtl: bool,
    drag_anchor: Option<(PaneAxis, Pixels, Pixels)>,
    activation: Option<gpui::Subscription>,
    stick_to_end: bool,
    following_end: bool,
    track_press: Option<(PaneAxis, Pixels, f32)>,
    repeat: Option<Task<()>>,
    visibility: ScrollbarVisibility,
    hide_delay: Duration,
    hovering: bool,
    bars: [AxisVisibility; 2],
    last_offset: gpui::Point<Pixels>,
    last_max: gpui::Point<Pixels>,
}

impl ScrollArea {
    /// Creates a viewport that fills its parent and scrolls along the given axis.
    pub fn new(
        label: impl Into<SharedString>,
        axis: PaneAxis,
        content: PaneContent,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            label: label.into(),
            content,
            axis,
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle().tab_stop(false),
            bar_focus: [cx.focus_handle(), cx.focus_handle()],
            tracks: std::array::from_fn(|_| Rc::new(Cell::new(Bounds::default()))),
            both_axes: false,
            rtl: false,
            drag_anchor: None,
            activation: None,
            stick_to_end: false,
            following_end: false,
            track_press: None,
            repeat: None,
            visibility: ScrollbarVisibility::Auto,
            hide_delay: Duration::from_millis(600),
            hovering: false,
            bars: std::array::from_fn(|_| AxisVisibility::default()),
            last_offset: point(px(0.), px(0.)),
            last_max: point(px(0.), px(0.)),
        }
    }

    /// Creates a viewport with independent horizontal and vertical scrollbars.
    pub fn new_both(
        label: impl Into<SharedString>,
        content: PaneContent,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut area = Self::new(label, PaneAxis::Vertical, content, cx);
        area.both_axes = true;
        area
    }

    /// Changes when the configured scrollbars are shown.
    pub fn set_scrollbar_visibility(
        &mut self,
        visibility: ScrollbarVisibility,
        cx: &mut Context<Self>,
    ) {
        self.visibility = visibility;
        self.refresh_bars(cx);
    }

    /// Sets how long transient scrollbars linger after scrolling or hover ends.
    pub fn set_scroll_hide_delay(&mut self, delay: Duration, cx: &mut Context<Self>) {
        self.hide_delay = delay;
        for bar in &mut self.bars {
            bar.hide = None;
        }
        self.refresh_bars(cx);
    }

    fn refresh_bars(&mut self, cx: &mut Context<Self>) {
        for (index, axis) in [PaneAxis::Horizontal, PaneAxis::Vertical]
            .into_iter()
            .enumerate()
        {
            if axis != self.axis && !self.both_axes {
                continue;
            }
            let overflow = self.maximum(axis) >= EDGE_TOLERANCE;
            let interacting = self
                .drag_anchor
                .is_some_and(|(active, _, _)| active == axis)
                || self
                    .track_press
                    .is_some_and(|(active, _, _)| active == axis);
            let bar = &mut self.bars[index];
            let shown = self.visibility == ScrollbarVisibility::Always
                || overflow
                    && (self.visibility == ScrollbarVisibility::Auto
                        || bar.scrolling
                        || interacting
                        || self.visibility == ScrollbarVisibility::Hover && self.hovering);
            if shown
                || !overflow
                || self.visibility == ScrollbarVisibility::Auto
                || self.hide_delay.is_zero()
            {
                bar.hide = None;
                if bar.shown != shown {
                    bar.shown = shown;
                    cx.notify();
                }
            } else if bar.shown && bar.hide.is_none() {
                let delay = self.hide_delay;
                bar.hide = Some(cx.spawn(async move |area, cx| {
                    cx.background_executor().timer(delay).await;
                    let _ = area.update(cx, |this, cx| {
                        this.bars[index].hide = None;
                        this.bars[index].shown = false;
                        cx.notify();
                    });
                }));
            }
        }
    }

    fn update_metrics(&mut self, cx: &mut Context<Self>) {
        let mut offset = self.scroll.offset();
        let max = self.scroll.max_offset();
        if self.rtl
            && max.x != self.last_max.x
            && (offset.x == self.last_offset.x || offset.x == -max.x)
        {
            // Preserve the distance from the right when layout changes the horizontal extent.
            let previous = self.last_max.x + self.last_offset.x;
            offset.x = (previous - max.x).clamp(-max.x, px(0.));
            self.scroll.set_offset(offset);
        }
        for (index, axis) in [PaneAxis::Horizontal, PaneAxis::Vertical]
            .into_iter()
            .enumerate()
        {
            if axis.coordinate(offset) != axis.coordinate(self.last_offset) {
                let bar = &mut self.bars[index];
                bar.scrolling = true;
                bar.end_scroll = Some(cx.spawn(async move |area, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(150))
                        .await;
                    let _ = area.update(cx, |this, cx| {
                        this.bars[index].scrolling = false;
                        this.bars[index].end_scroll = None;
                        this.refresh_bars(cx);
                    });
                }));
            }
        }
        let delta = self.position(self.axis)
            - self.logical_position(self.axis, self.last_offset, self.last_max);
        let after = self.distance_to_end();
        if self.stick_to_end {
            self.following_end = follows_end(self.following_end, delta, after);
            if self.following_end && after >= EDGE_TOLERANCE {
                self.scroll_to_end(cx);
            }
        }
        self.last_offset = offset;
        self.last_max = max;
        self.focus = self
            .focus
            .clone()
            .tab_stop(max.x >= EDGE_TOLERANCE || max.y >= EDGE_TOLERANCE);
        self.refresh_bars(cx);
        cx.notify();
    }

    fn bar_focus(&self, axis: PaneAxis) -> &FocusHandle {
        &self.bar_focus[usize::from(axis == PaneAxis::Vertical)]
    }

    /// Sets whether the horizontal leading edge is on the right.
    pub fn set_rtl(&mut self, rtl: bool, cx: &mut Context<Self>) {
        if rtl != self.rtl {
            let horizontal = PaneAxis::Horizontal;
            let position = self.position(horizontal);
            self.rtl = rtl;
            self.scroll_axis_to(horizontal, position, cx);
            self.last_offset.x = self.scroll.offset().x;
            self.last_max.x = self.maximum(horizontal);
            self.finish_press(cx);
        }
    }

    fn rtl_axis(&self, axis: PaneAxis) -> bool {
        self.rtl && axis == PaneAxis::Horizontal
    }

    fn physical_direction(&self, axis: PaneAxis) -> f32 {
        if self.rtl_axis(axis) { -1. } else { 1. }
    }

    /// Returns the native handle for reading metrics or scrolling to a child.
    #[must_use]
    pub fn scroll_handle(&self) -> ScrollHandle {
        self.scroll.clone()
    }

    /// Replaces the viewport content.
    pub fn set_content(&mut self, content: PaneContent, cx: &mut Context<Self>) {
        if self.stick_to_end && self.following_end && self.is_at_end() {
            self.scroll_to_end(cx);
        }
        self.content = content;
        cx.notify();
    }

    /// Whether the viewport is at its leading edge.
    #[must_use]
    pub fn is_at_start(&self) -> bool {
        self.distance_to_start() < EDGE_TOLERANCE
    }

    /// Whether the viewport is at its trailing edge.
    #[must_use]
    pub fn is_at_end(&self) -> bool {
        self.distance_to_end() < EDGE_TOLERANCE
    }

    /// Returns the scrollable distance from the leading edge.
    #[must_use]
    pub fn distance_to_start(&self) -> Pixels {
        self.position(self.axis)
            .clamp(px(0.), self.maximum(self.axis))
    }

    /// Returns the scrollable distance to the trailing edge.
    #[must_use]
    pub fn distance_to_end(&self) -> Pixels {
        self.scroll_extent() - self.distance_to_start()
    }

    /// Returns the fraction of the scroll extent already traversed.
    #[must_use]
    pub fn progress(&self) -> f32 {
        let maximum = self.scroll_extent();
        if maximum > px(0.) {
            self.distance_to_start() / maximum
        } else {
            0.
        }
    }

    fn scroll_extent(&self) -> Pixels {
        let maximum = self.maximum(self.axis);
        if maximum >= EDGE_TOLERANCE {
            maximum
        } else {
            px(0.)
        }
    }

    /// Scrolls to the leading edge.
    pub fn scroll_to_start(&self, cx: &mut Context<Self>) {
        self.scroll_to(px(0.), cx);
    }

    /// Scrolls to the trailing edge using the next layout's content extent.
    pub fn scroll_to_end(&self, cx: &mut Context<Self>) {
        match self.axis {
            PaneAxis::Vertical => self.scroll.scroll_to_bottom(),
            PaneAxis::Horizontal => {
                let mut offset = self.scroll.offset();
                offset.x = if self.rtl { px(0.) } else { px(-f32::MAX) };
                self.scroll.set_offset(offset);
            }
        }
        cx.notify();
    }

    /// Follows appended content when the viewport is already at the end.
    pub fn set_stick_to_end(&mut self, stick: bool, cx: &mut Context<Self>) {
        if stick != self.stick_to_end {
            self.stick_to_end = stick;
            self.following_end = stick;
            if stick {
                self.scroll_to_end(cx);
            }
        }
    }

    fn position(&self, axis: PaneAxis) -> Pixels {
        self.logical_position(axis, self.scroll.offset(), self.scroll.max_offset())
    }

    fn logical_position(
        &self,
        axis: PaneAxis,
        offset: gpui::Point<Pixels>,
        max: gpui::Point<Pixels>,
    ) -> Pixels {
        let physical_offset = axis.coordinate(offset);
        if self.rtl_axis(axis) {
            axis.coordinate(max) + physical_offset
        } else {
            -physical_offset
        }
    }

    fn maximum(&self, axis: PaneAxis) -> Pixels {
        axis.coordinate(self.scroll.max_offset())
    }

    /// Scrolls to a nonnegative distance in pixels along the active axis.
    pub fn scroll_to(&self, position: Pixels, cx: &mut Context<Self>) {
        self.scroll_axis_to(self.axis, position, cx);
    }

    fn scroll_axis_to(&self, axis: PaneAxis, position: Pixels, cx: &mut Context<Self>) {
        let max = self.maximum(axis);
        let position = position.clamp(px(0.), max);
        let position = if self.rtl_axis(axis) {
            position - max
        } else {
            -position
        };
        let mut offset = self.scroll.offset();
        match axis {
            PaneAxis::Horizontal => offset.x = position,
            PaneAxis::Vertical => offset.y = position,
        }
        self.scroll.set_offset(offset);
        cx.notify();
    }

    fn key(&self, event: &KeyDownEvent, window: &Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        if key.modifiers.control || key.modifiers.alt || key.modifiers.platform {
            return;
        }
        if !self.focus.is_focused(window)
            && !self.bar_focus.iter().any(|focus| focus.is_focused(window))
        {
            return;
        }
        let axis = if !self.both_axes {
            self.axis
        } else if PaneAxis::Horizontal.direction(&key.key).is_some() {
            PaneAxis::Horizontal
        } else if PaneAxis::Vertical.direction(&key.key).is_some() {
            PaneAxis::Vertical
        } else if self.bar_focus(PaneAxis::Horizontal).is_focused(window) {
            PaneAxis::Horizontal
        } else {
            PaneAxis::Vertical
        };
        let page = axis.dimension(self.scroll.bounds().size);
        let position = self.position(axis);
        let target = match key.key.as_str() {
            "home" => px(0.),
            "end" => self.maximum(axis),
            "pageup" => position - page,
            "pagedown" => position + page,
            "space" if key.modifiers.shift => position - page,
            "space" => position + page,
            key => match axis.direction(key) {
                Some(direction) => {
                    position + px(40.) * direction as f32 * self.physical_direction(axis)
                }
                None => return,
            },
        };
        if target.clamp(px(0.), self.maximum(axis)) != position {
            self.scroll_axis_to(axis, target, cx);
            cx.stop_propagation();
        }
    }

    fn thumb(&self, axis: PaneAxis, track: Bounds<Pixels>) -> (Pixels, Pixels) {
        let length = axis.dimension(track.size);
        let viewport = axis.dimension(self.scroll.bounds().size);
        let maximum = self.maximum(axis);
        thumb_geometry(
            length,
            viewport,
            maximum,
            -axis.coordinate(self.scroll.offset()),
        )
    }

    fn drag_to(
        &self,
        axis: PaneAxis,
        coordinate: Pixels,
        track: Bounds<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let (_, thumb) = self.thumb(axis, track);
        let travel = axis.dimension(track.size) - thumb;
        if let Some((_, anchor, _)) = self
            .drag_anchor
            .filter(|(active, _, _)| *active == axis && travel > px(0.))
        {
            let max = self.maximum(axis);
            let physical = max * ((coordinate - axis.coordinate(track.origin) - anchor) / travel);
            let logical = if self.rtl_axis(axis) {
                max - physical
            } else {
                physical
            };
            self.scroll_axis_to(axis, logical, cx);
        }
    }

    fn finish_press(&mut self, cx: &mut Context<Self>) {
        self.drag_anchor = None;
        self.track_press = None;
        self.repeat = None;
        self.refresh_bars(cx);
    }

    fn page_toward(&self, axis: PaneAxis, track: Bounds<Pixels>, cx: &mut Context<Self>) -> bool {
        let Some((pressed_axis, coordinate, direction)) = self.track_press else {
            return false;
        };
        if pressed_axis != axis {
            return false;
        }
        let local = coordinate - axis.coordinate(track.origin);
        let (start, length) = self.thumb(axis, track);
        let still_before_thumb = direction < 0. && local < start;
        let still_after_thumb = direction > 0. && local > start + length;
        if !still_before_thumb && !still_after_thumb {
            return false;
        }
        let page = (axis.dimension(self.scroll.bounds().size) * 0.875)
            .round()
            .max(px(1.));
        let position = self.position(axis);
        let target = (position + page * direction * self.physical_direction(axis))
            .clamp(px(0.), self.maximum(axis));
        if target == position {
            return false;
        }
        self.scroll_axis_to(axis, target, cx);
        true
    }

    fn scrollbar(&self, axis: PaneAxis, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let palette = crate::theme::Palette::get(cx);
        let track = self.tracks[usize::from(axis == PaneAxis::Vertical)].clone();
        let prepaint_track = track.clone();
        let start_track = track.clone();
        let drag_track = track.clone();
        let paint_entity = cx.weak_entity();
        let motion = cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
            if this
                .drag_anchor
                .is_some_and(|(active, _, _)| active == axis)
                && event.pressed_button == Some(MouseButton::Left)
            {
                this.drag_to(axis, axis.coordinate(event.position), drag_track.get(), cx);
                cx.stop_propagation();
            } else if event.pressed_button != Some(MouseButton::Left)
                && (this.drag_anchor.is_some() || this.track_press.is_some())
            {
                this.finish_press(cx);
            } else if let Some((active, coordinate, _)) = &mut this.track_press
                && *active == axis
            {
                *coordinate = axis.coordinate(event.position);
            }
        });
        let release = cx.listener(|this, event: &MouseUpEvent, _, cx| {
            if event.button == MouseButton::Left {
                this.finish_press(cx);
            }
        });
        let indicator = canvas(
            move |bounds, _, _| {
                prepaint_track.set(bounds);
            },
            move |bounds, (), window, cx| {
                window.on_mouse_event(move |event, phase, window, cx| {
                    if phase.capture() {
                        motion(event, window, cx);
                    }
                });
                window.on_mouse_event(move |event, phase, window, cx| {
                    if phase.capture() {
                        release(event, window, cx);
                    }
                });
                if let Some(area) = paint_entity.upgrade() {
                    let area = area.read(cx);
                    if area.maximum(axis) >= EDGE_TOLERANCE
                        || area.visibility == ScrollbarVisibility::Always
                    {
                        let (offset, length) = area.thumb(axis, bounds);
                        let thumb = match axis {
                            PaneAxis::Horizontal => Bounds::new(
                                bounds.origin + point(offset, px(2.)),
                                size(length, bounds.size.height - px(4.)),
                            ),
                            PaneAxis::Vertical => Bounds::new(
                                bounds.origin + point(px(2.), offset),
                                size(bounds.size.width - px(4.), length),
                            ),
                        };
                        window.paint_quad(fill(thumb, rgb(palette.muted)).corner_radii(px(4.)));
                    }
                }
            },
        )
        .size_full();
        let entity = cx.weak_entity();
        let bar = div()
            .id(match axis {
                PaneAxis::Horizontal => "horizontal-scrollbar",
                PaneAxis::Vertical => "vertical-scrollbar",
            })
            .track_focus(
                &self
                    .bar_focus(axis)
                    .clone()
                    .tab_stop(self.maximum(axis) >= EDGE_TOLERANCE),
            )
            .focus(|style| style.bg(rgb(palette.highlight)))
            .role(Role::ScrollBar)
            .aria_label(format!("{} scrollbar", self.label))
            .aria_orientation(axis.orientation())
            .aria_min_numeric_value(0.)
            .aria_max_numeric_value(f64::from(f32::from(self.maximum(axis))))
            .aria_numeric_value(f64::from(f32::from(self.position(axis))))
            .on_a11y_action(Action::SetValue, move |data, _, cx| {
                if let Some(ActionData::NumericValue(value)) = data.filter(
                    |data| matches!(data, ActionData::NumericValue(value) if value.is_finite()),
                ) {
                    let _ = entity.update(cx, |this, cx| {
                        this.scroll_axis_to(axis, px(*value as f32), cx)
                    });
                }
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    if this.maximum(axis) < EDGE_TOLERANCE {
                        return;
                    }
                    this.bar_focus(axis).focus(window, cx);
                    let track = start_track.get();
                    let coordinate = axis.coordinate(event.position);
                    let local = coordinate - axis.coordinate(track.origin);
                    let (start, length) = this.thumb(axis, track);
                    let on_thumb = local >= start && local <= start + length;
                    this.finish_press(cx);
                    if on_thumb || event.modifiers.alt {
                        let anchor = if on_thumb { local - start } else { length / 2. };
                        this.drag_anchor = Some((axis, anchor, this.position(axis)));
                        if !on_thumb {
                            this.drag_to(axis, coordinate, track, cx);
                        }
                    } else {
                        let direction = if local < start { -1. } else { 1. };
                        this.track_press = Some((axis, coordinate, direction));
                        if this.page_toward(axis, track, cx) {
                            let track = start_track.clone();
                            this.repeat = Some(cx.spawn(async move |area, cx| {
                                let mut delay = Duration::from_millis(400);
                                loop {
                                    cx.background_executor().timer(delay).await;
                                    if !area
                                        .update(cx, |this, cx| {
                                            this.page_toward(axis, track.get(), cx)
                                        })
                                        .unwrap_or(false)
                                    {
                                        break;
                                    }
                                    delay = Duration::from_millis(60);
                                }
                            }));
                        }
                    }
                    this.refresh_bars(cx);
                    cx.stop_propagation();
                }),
            )
            .flex_none()
            .child(indicator);
        match axis {
            PaneAxis::Horizontal => bar.w_full().h(px(12.)),
            PaneAxis::Vertical => bar.h_full().w(px(12.)),
        }
    }
}

impl Focusable for ScrollArea {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for ScrollArea {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        if self.activation.is_none() {
            self.activation = Some(cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active()
                    && (this.drag_anchor.is_some() || this.track_press.is_some())
                {
                    this.finish_press(cx);
                }
            }));
        }
        let viewport = if self.both_axes {
            div()
                .flex()
                .flex_row()
                .items_start()
                .id("viewport")
                .overflow_scroll()
        } else {
            self.axis.scroll(self.axis.flex(div()).id("viewport"))
        }
        .track_scroll(&self.scroll)
        .flex_1()
        .min_w_0()
        .min_h_0()
        .child(div().flex_none().child(self.content.render(window, cx)));
        let entity = cx.weak_entity();
        let scroll = self.scroll.clone();
        let previous = (self.last_offset, self.last_max);
        let observation = canvas(
            move |_, window, _| {
                if (scroll.offset(), scroll.max_offset()) != previous {
                    window.on_next_frame(move |_, cx| {
                        let _ = entity.update(cx, |this, cx| this.update_metrics(cx));
                    });
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .inset_0();
        let vertical = (self.both_axes || self.axis == PaneAxis::Vertical) && self.bars[1].shown;
        let horizontal =
            (self.both_axes || self.axis == PaneAxis::Horizontal) && self.bars[0].shown;
        let mut root = div()
            .flex()
            .flex_col()
            .relative()
            .id("scroll-area")
            .size_full()
            .overflow_hidden()
            .track_focus(&self.focus)
            .role(Role::Region)
            .aria_label(self.label.clone())
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape"
                    && let Some((axis, _, initial)) = this.drag_anchor
                {
                    this.finish_press(cx);
                    this.scroll_axis_to(axis, initial, cx);
                    cx.stop_propagation();
                    return;
                }
                this.key(event, window, cx);
            }))
            .on_hover(cx.listener(|this, hovering: &bool, _, cx| {
                this.hovering = *hovering;
                this.refresh_bars(cx);
            }))
            .child(viewport)
            .child(observation);
        if vertical {
            root = root.child(
                self.scrollbar(PaneAxis::Vertical, cx)
                    .absolute()
                    .when(self.rtl, |bar| bar.left_0())
                    .when(!self.rtl, |bar| bar.right_0())
                    .top_0()
                    .bottom(px(if horizontal { 12. } else { 0. }))
                    .h_auto(),
            );
        }
        if horizontal {
            root = root.child(
                self.scrollbar(PaneAxis::Horizontal, cx)
                    .absolute()
                    .left(px(if vertical && self.rtl { 12. } else { 0. }))
                    .bottom_0()
                    .right(px(if vertical && !self.rtl { 12. } else { 0. }))
                    .w_auto(),
            );
        }
        for axis in [PaneAxis::Horizontal, PaneAxis::Vertical] {
            if !self.both_axes && axis != self.axis {
                continue;
            }
            let actions = match axis {
                PaneAxis::Horizontal => [Action::ScrollLeft, Action::ScrollRight],
                PaneAxis::Vertical => [Action::ScrollUp, Action::ScrollDown],
            };
            for (action, direction) in actions.into_iter().zip([-1., 1.]) {
                let entity = cx.weak_entity();
                root = root.on_a11y_action(action, move |_, _, cx| {
                    let _ = entity.update(cx, |this, cx| {
                        let page = axis.dimension(this.scroll.bounds().size);
                        this.scroll_axis_to(
                            axis,
                            this.position(axis) + page * direction * this.physical_direction(axis),
                            cx,
                        );
                    });
                });
            }
        }
        root
    }
}

fn thumb_geometry(
    length: Pixels,
    viewport: Pixels,
    maximum: Pixels,
    position: Pixels,
) -> (Pixels, Pixels) {
    if length <= px(0.) || viewport + maximum <= px(0.) {
        return (px(0.), px(0.));
    }
    if maximum <= px(0.) {
        return (px(0.), length);
    }
    let thumb = (length * (viewport / (viewport + maximum)))
        .clamp(px(0.), length)
        .max(px(16.).min(length));
    ((length - thumb) * (position / maximum).clamp(0., 1.), thumb)
}
fn follows_end(following: bool, delta: Pixels, distance: Pixels) -> bool {
    if following {
        delta >= px(0.) || distance < EDGE_TOLERANCE
    } else {
        delta > px(0.) && distance < EDGE_TOLERANCE
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "panes")))]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    #[test]
    fn thumb_geometry_accounts_for_visible_share_minimum_and_edges() {
        let thumb = |position| thumb_geometry(px(200.), px(200.), px(800.), px(position));
        assert_eq!(thumb(0.), (px(0.), px(40.)));
        assert_eq!(thumb(400.), (px(80.), px(40.)));
        assert_eq!(thumb(800.), (px(160.), px(40.)));
        assert_eq!(thumb(-50.), thumb(0.));
        assert_eq!(thumb(900.), thumb(800.));
        assert_eq!(
            thumb_geometry(px(200.), px(200.), px(99_800.), px(99_800.)),
            (px(184.), px(16.))
        );
        assert_eq!(
            thumb_geometry(px(0.), px(200.), px(800.), px(0.)),
            (px(0.), px(0.))
        );
        assert_eq!(
            thumb_geometry(px(200.), px(0.), px(0.), px(0.)),
            (px(0.), px(0.))
        );
    }

    #[test]
    fn end_following_tracks_direction_and_edge_distance() {
        assert!(!follows_end(true, px(-40.), px(40.)));
        assert!(follows_end(true, px(0.), px(300.)));
        assert!(follows_end(true, px(120.), px(0.)));
        assert!(follows_end(true, px(-100.), px(0.)));
        assert!(follows_end(false, px(30.), px(0.5)));
        assert!(!follows_end(false, px(30.), px(20.)));
        assert!(!follows_end(false, px(-100.), px(0.)));
    }

    #[gpui::test]
    fn scroll_metrics_measure_distances_progress_and_fitting_content(app: &mut TestAppContext) {
        let (view, cx) = app.add_window_view(|_, cx| {
            ScrollArea::new(
                "Log",
                PaneAxis::Vertical,
                PaneContent::new(|_, _| div().h(px(10.))),
                cx,
            )
        });
        view.read_with(cx, |area, _| {
            assert!(area.is_at_start() && area.is_at_end());
            assert_eq!(area.distance_to_start(), px(0.));
            assert_eq!(area.distance_to_end(), px(0.));
            assert_eq!(area.progress(), 0.);
            assert_eq!(area.scroll_handle().max_offset().y, px(0.));
        });
        view.update(cx, |area, cx| {
            area.set_content(PaneContent::new(|_, _| div().h(px(3000.))), cx);
        });
        cx.update(|window, app| window.draw(app).clear(app));
        view.update(cx, |area, cx| {
            let maximum = area.scroll_handle().max_offset().y;
            assert!(maximum > px(0.));
            area.scroll_to(maximum / 4., cx);
            assert_eq!(area.distance_to_start(), maximum / 4.);
            assert_eq!(area.distance_to_end(), maximum * 0.75);
            assert_eq!(area.progress(), 0.25);
        });
    }

    #[gpui::test]
    fn following_end_survives_growth_and_resumes_after_returning(app: &mut TestAppContext) {
        let height = Rc::new(Cell::new(px(3000.)));
        let measured = height.clone();
        let (view, cx) = app.add_window_view(|_, cx| {
            let mut area = ScrollArea::new(
                "Log",
                PaneAxis::Vertical,
                PaneContent::new(move |_, _| div().h(measured.get())),
                cx,
            );
            area.set_stick_to_end(true, cx);
            area
        });
        let draw = |cx: &mut gpui::VisualTestContext| {
            cx.update(|window, app| {
                for _ in 0..3 {
                    window.draw(app).clear(app);
                    window.simulate_next_frame(app);
                }
            });
        };
        draw(cx);
        assert!(view.read_with(cx, |area, _| area.is_at_end()));
        height.set(px(3500.));
        view.update(cx, |_, cx| cx.notify());
        draw(cx);
        assert!(view.read_with(cx, |area, _| area.is_at_end()));
        view.update(cx, |area, cx| area.scroll_to(px(120.), cx));
        draw(cx);
        height.set(px(4000.));
        view.update(cx, |_, cx| cx.notify());
        draw(cx);
        assert_eq!(
            view.read_with(cx, |area, _| area.distance_to_start()),
            px(120.)
        );
        view.update(cx, |area, cx| area.scroll_to_end(cx));
        draw(cx);
        height.set(px(4500.));
        view.update(cx, |_, cx| cx.notify());
        draw(cx);
        assert!(view.read_with(cx, |area, _| area.is_at_end()));
    }

    #[gpui::test]
    fn rtl_horizontal_scroll_starts_on_the_right_and_keys_walk_physically(
        app: &mut TestAppContext,
    ) {
        let (view, cx) = app.add_window_view(|_, cx| {
            let mut area = ScrollArea::new(
                "Row",
                PaneAxis::Horizontal,
                PaneContent::new(|_, _| div().w(px(3000.))),
                cx,
            );
            area.set_rtl(true, cx);
            area
        });
        cx.update(|window, app| {
            window.draw(app).clear(app);
            window.simulate_next_frame(app);
            window.draw(app).clear(app);
            view.read(app).focus_handle(app).focus(window, app);
        });
        let scroll = view.read_with(cx, |area, _| {
            assert!(area.is_at_start());
            area.scroll_handle()
        });
        let maximum = scroll.max_offset().x;
        assert!(maximum > px(40.));
        assert_eq!(scroll.offset().x, -maximum);
        cx.simulate_keystrokes("left");
        assert_eq!(scroll.offset().x, -maximum + px(40.));
        cx.simulate_keystrokes("end");
        assert_eq!(scroll.offset().x, px(0.));
        assert!(view.read_with(cx, |area, _| area.is_at_end()));
    }

    #[gpui::test]
    fn track_presses_and_thumb_drags_update_the_scroll_offset(app: &mut TestAppContext) {
        let (view, cx) = app.add_window_view(|_, cx| {
            ScrollArea::new(
                "Log",
                PaneAxis::Vertical,
                PaneContent::new(|window, _| div().h(window.viewport_size().height + px(2000.))),
                cx,
            )
        });
        cx.update(|window, app| {
            window.draw(app).clear(app);
            window.simulate_next_frame(app);
            window.draw(app).clear(app);
        });
        let track = view.read_with(cx, |area, _| area.tracks[1].get());
        let length = track.size.height;
        let y = |offset| track.origin + point(px(6.), offset);
        let click = |cx: &mut gpui::VisualTestContext, offset, modifiers| {
            let point = y(offset);
            cx.simulate_mouse_move(point, None, modifiers);
            cx.simulate_mouse_down(point, MouseButton::Left, modifiers);
            cx.simulate_mouse_up(point, MouseButton::Left, modifiers);
        };
        let position = |cx: &mut gpui::VisualTestContext| {
            view.read_with(cx, |area, _| area.distance_to_start())
        };
        click(cx, length - px(1.), Default::default());
        let page = (length * 0.875).round().min(px(2000.));
        assert_eq!(position(cx), page);
        click(cx, px(1.), Default::default());
        assert_eq!(position(cx), px(0.));

        let alt = gpui::Modifiers {
            alt: true,
            ..Default::default()
        };
        click(cx, length / 2., alt);
        assert!((position(cx) - px(1000.)).abs() < px(0.1));
        click(cx, px(1.), alt);
        assert_eq!(position(cx), px(0.));
        click(cx, length - px(1.), alt);
        assert_eq!(position(cx), px(2000.));

        view.update(cx, |area, cx| area.scroll_to_start(cx));
        let (_, thumb) = view.read_with(cx, |area, _| area.thumb(PaneAxis::Vertical, track));
        let start = y(thumb / 2.);
        let half = y(thumb / 2. + (length - thumb) / 2.);
        cx.simulate_mouse_move(start, None, Default::default());
        cx.simulate_mouse_down(start, MouseButton::Left, Default::default());
        assert_eq!(position(cx), px(0.));
        cx.simulate_mouse_move(half, MouseButton::Left, Default::default());
        assert!((position(cx) - px(1000.)).abs() < px(0.1));
        cx.simulate_mouse_move(y(-length), MouseButton::Left, Default::default());
        assert_eq!(position(cx), px(0.));
        cx.simulate_mouse_move(y(length * 2.), MouseButton::Left, Default::default());
        assert_eq!(position(cx), px(2000.));
        cx.simulate_mouse_up(y(length * 2.), MouseButton::Left, Default::default());
    }

    #[gpui::test]
    fn scroll_visibility_is_axis_specific_and_lingers(app: &mut TestAppContext) {
        let clock = app.executor();
        let (view, cx) = app.add_window_view(|_, cx| {
            let content = PaneContent::new(|_, _| div().size(px(3000.)));
            let mut area = ScrollArea::new_both("Content", content, cx);
            area.set_scrollbar_visibility(ScrollbarVisibility::Scroll, cx);
            area.set_scroll_hide_delay(Duration::from_millis(20), cx);
            area
        });
        cx.simulate_accessibility_activation();
        let refresh = |cx: &mut gpui::VisualTestContext| {
            cx.update(|window, app| {
                window.draw(app).clear(app);
                window.simulate_next_frame(app);
                window.draw(app).clear(app);
                window
                    .debug_a11y_tree_json()
                    .unwrap()
                    .matches("ScrollBar")
                    .count()
            })
        };
        assert_eq!(refresh(cx), 0);
        cx.simulate_mouse_move(point(px(40.), px(40.)), None, gpui::Modifiers::default());
        assert_eq!(refresh(cx), 0);
        view.update(cx, |area, cx| area.scroll_to(px(100.), cx));
        assert_eq!(refresh(cx), 1);
        cx.run_until_parked();
        clock.advance_clock(Duration::from_millis(150));
        cx.run_until_parked();
        assert_eq!(refresh(cx), 1);
        clock.advance_clock(Duration::from_millis(20));
        cx.run_until_parked();
        assert_eq!(refresh(cx), 0);
        view.update(cx, |area, cx| {
            area.set_scrollbar_visibility(ScrollbarVisibility::Hover, cx);
        });
        cx.simulate_mouse_move(point(px(40.), px(40.)), None, gpui::Modifiers::default());
        assert_eq!(refresh(cx), 2);
    }

    #[gpui::test]
    fn non_overflowing_viewport_skips_keyboard_tab_order(app: &mut TestAppContext) {
        let (view, cx) = app.add_window_view(|_, cx| {
            ScrollArea::new(
                "Log",
                PaneAxis::Vertical,
                PaneContent::new(|_, _| div().h(px(10.))),
                cx,
            )
        });
        cx.update(|window, app| {
            window.draw(app).clear(app);
            window.focus_next(app);
            assert!(!view.read(app).focus.is_focused(window));
        });
        view.update(cx, |view, cx| {
            view.set_content(PaneContent::new(|_, _| div().h(px(3000.))), cx);
        });
        cx.update(|window, app| {
            window.draw(app).clear(app);
            window.simulate_next_frame(app);
            window.draw(app).clear(app);
            window.focus_next(app);
            assert!(view.read(app).focus.is_focused(window));
        });
    }

    #[gpui::test]
    fn escape_rolls_back_thumb_drag_and_window_blur_keeps_its_offset(app: &mut TestAppContext) {
        for cancel in [true, false] {
            let (view, cx) = app.add_window_view(|_, cx| {
                ScrollArea::new(
                    "Log",
                    PaneAxis::Vertical,
                    PaneContent::new(|_, _| div().h(px(3000.))),
                    cx,
                )
            });
            let start = cx.update(|window, app| {
                window.activate_window();
                window.draw(app).clear(app);
                window.simulate_next_frame(app);
                window.draw(app).clear(app);
                point(window.viewport_size().width - px(6.), px(8.))
            });
            cx.simulate_mouse_move(start, None, gpui::Modifiers::default());
            cx.simulate_mouse_down(start, MouseButton::Left, gpui::Modifiers::default());
            let end = start + point(px(0.), px(60.));
            cx.simulate_mouse_move(end, MouseButton::Left, gpui::Modifiers::default());
            let moved = view.read_with(cx, |area, _| area.position(PaneAxis::Vertical));
            assert!(moved > px(0.));
            if cancel {
                cx.simulate_keystrokes("escape");
            } else {
                cx.deactivate_window();
            }
            view.read_with(cx, |area, _| {
                assert_eq!(
                    area.position(PaneAxis::Vertical),
                    if cancel { px(0.) } else { moved }
                );
                assert!(area.drag_anchor.is_none());
            });
        }
    }

    #[gpui::test]
    fn always_shows_a_bar_when_content_fits(app: &mut TestAppContext) {
        let (_, cx) = app.add_window_view(|_, cx| {
            let content = PaneContent::new(|_, _| div().size(px(10.)));
            let mut area = ScrollArea::new("Content", PaneAxis::Vertical, content, cx);
            area.set_scrollbar_visibility(ScrollbarVisibility::Always, cx);
            area
        });
        cx.simulate_accessibility_activation();
        cx.update(|window, app| {
            window.draw(app).clear(app);
            assert!(window.debug_a11y_tree_json().unwrap().contains("ScrollBar"));
        });
    }
}
