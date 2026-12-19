//! Upstream: `timeline` in `@ui-sdk/core`, `packages/core/src/components/timeline/timeline.ts`.
//!
//! ```
//! # use gpui::AppContext as _;
//! # use gpui_ui_sdk::timeline::*;
//! # let mut cx = gpui::TestAppContext::single();
//! # let items = vec![TimelineItem::new("kickoff", "Kickoff")];
//! let timeline = cx.new(|cx| Timeline::new(items, TimelineOptions::default(), cx));
//! ```
//!
//! Event timelines and editing ranges on tracks.

mod spans;
pub use spans::*;

use gpui::prelude::FluentBuilder;
use std::{collections::HashMap, rc::Rc};

use gpui::{
    AnyElement, App, Context, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, Window,
    accesskit::{AriaCurrent, Node, Orientation, Role},
    div, px, rgb,
};

mod editor;
pub use editor::*;

/// The axis along which events are laid out and arrow navigation moves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TimelineOrientation {
    /// Events run horizontally.
    #[doc(alias = "horizontal")]
    Horizontal,
    /// Events run vertically.
    #[default]
    #[doc(alias = "vertical")]
    Vertical,
}

/// An event's progress in a sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimelineStatus {
    /// The event is complete.
    #[doc(alias = "complete")]
    Complete,
    /// The current step and preferred initial tab stop.
    #[doc(alias = "current")]
    Current,
    /// The event is upcoming.
    #[doc(alias = "upcoming")]
    Upcoming,
}

impl TimelineStatus {
    fn apply(self, node: &mut Node) {
        if self == Self::Current {
            node.set_aria_current(AriaCurrent::Step);
        }
    }
}

/// Configuration for a timeline list or feed.
#[derive(Clone, Debug)]
pub struct TimelineOptions {
    /// Accessible name, especially for feeds.
    pub label: SharedString,
    /// Layout and navigation axis.
    pub orientation: TimelineOrientation,
    /// Whether arrow navigation wraps.
    pub loop_focus: bool,
    /// Whether to present the events as a feed with Page Up and Page Down navigation.
    pub feed: bool,
    /// Whether a feed is loading.
    pub busy: bool,
    /// Whether horizontal items and arrows run right to left.
    pub rtl: bool,
}

impl TimelineOptions {
    fn apply_busy(&self, node: &mut Node) {
        if self.feed && self.busy {
            node.set_busy();
        } else {
            node.clear_busy();
        }
    }
}

impl Default for TimelineOptions {
    fn default() -> Self {
        Self {
            label: "Timeline".into(),
            orientation: TimelineOrientation::Vertical,
            loop_focus: true,
            feed: false,
            busy: false,
            rtl: false,
        }
    }
}

/// An event in the timeline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimelineItem {
    /// Stable identity used to move focus to this event.
    pub value: SharedString,
    /// Event title and accessible name.
    pub title: SharedString,
    /// Optional date or time text.
    pub time: Option<SharedString>,
    /// Optional details.
    pub description: Option<SharedString>,
    /// Optional progress status.
    pub status: Option<TimelineStatus>,
}

impl TimelineItem {
    /// Creates a titled event with a stable identity.
    pub fn new(value: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            title: title.into(),
            time: None,
            description: None,
            status: None,
        }
    }
}

/// State available to an event renderer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimelineItemState {
    /// The event's progress.
    pub status: Option<TimelineStatus>,
    /// Layout direction.
    pub orientation: TimelineOrientation,
    /// Zero-based position.
    pub index: usize,
    /// Number of events in the timeline.
    pub count: usize,
}

/// Renders the content inside an event, including any nested controls.
pub type TimelineItemRenderer =
    Rc<dyn Fn(&TimelineItem, TimelineItemState, &mut Window, &mut App) -> AnyElement>;

/// The identity of an event focused through timeline navigation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimelineFocused(pub SharedString);

/// A focusable event list or feed with a single roving tab stop.
pub struct Timeline {
    items: Vec<TimelineItem>,
    options: TimelineOptions,
    handles: HashMap<SharedString, FocusHandle>,
    empty: FocusHandle,
    stop: Option<SharedString>,
    remembered: Option<SharedString>,
    renderer: Option<TimelineItemRenderer>,
}

impl std::fmt::Debug for Timeline {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Timeline")
            .field("items", &self.items)
            .field("options", &self.options)
            .field("handles", &self.handles)
            .field("empty", &self.empty)
            .field("stop", &self.stop)
            .field("remembered", &self.remembered)
            .finish_non_exhaustive()
    }
}

impl Timeline {
    /// Creates a timeline with events in their display order.
    pub fn new(items: Vec<TimelineItem>, options: TimelineOptions, cx: &mut Context<Self>) -> Self {
        let mut timeline = Self {
            items: Vec::new(),
            options,
            handles: HashMap::new(),
            empty: cx.focus_handle(),
            stop: None,
            remembered: None,
            renderer: None,
        };
        timeline.set_items(items, cx);
        timeline
    }

    /// Returns the displayed events in navigation order.
    #[must_use]
    pub fn items(&self) -> &[TimelineItem] {
        &self.items
    }

    /// Returns the current layout and feed settings.
    #[must_use]
    pub fn options(&self) -> &TimelineOptions {
        &self.options
    }

    /// Updates layout and feed settings.
    pub fn set_options(&mut self, options: TimelineOptions, cx: &mut Context<Self>) {
        self.options = options;
        cx.notify();
    }

    /// Supplies a custom event body while preserving item focus and accessibility.
    #[must_use]
    pub fn with_renderer(mut self, renderer: TimelineItemRenderer) -> Self {
        self.renderer = Some(renderer);
        self
    }

    /// Replaces the event order and preserves focus identities that still exist.
    pub fn set_items(&mut self, items: Vec<TimelineItem>, cx: &mut Context<Self>) {
        let mut old = std::mem::take(&mut self.handles);
        self.handles = items
            .iter()
            .map(|item| {
                let handle = old.remove(&item.value).unwrap_or_else(|| cx.focus_handle());
                (item.value.clone(), handle)
            })
            .collect();
        self.items = items;
        self.stop = self
            .remembered
            .as_ref()
            .filter(|value| self.handles.contains_key(*value))
            .cloned()
            .or_else(|| {
                self.items
                    .iter()
                    .find(|item| item.status == Some(TimelineStatus::Current))
                    .or_else(|| self.items.first())
                    .map(|item| item.value.clone())
            });
        cx.notify();
    }

    /// Focuses an event by identity, or the current tab stop when no identity is supplied.
    pub fn focus(
        &mut self,
        value: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let value = value.or(self.stop.as_deref());
        let Some((id, handle)) = value.and_then(|value| self.handles.get_key_value(value)) else {
            return false;
        };
        handle.focus(window, cx);
        let id = id.clone();
        self.record_focus(id, cx);
        true
    }

    fn record_focus(&mut self, value: SharedString, cx: &mut Context<Self>) {
        self.remembered = Some(value.clone());
        if self.stop.as_ref() != Some(&value) {
            self.stop = Some(value.clone());
            cx.emit(TimelineFocused(value));
            cx.notify();
        }
    }

    fn keydown(
        &mut self,
        event: &KeyDownEvent,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let modifiers = event.keystroke.modifiers;
        if window.default_prevented()
            || modifiers.control
            || modifiers.alt
            || modifiers.platform
            || modifiers.shift
            || modifiers.function
        {
            return;
        }
        let key = event.keystroke.key.as_str();
        let page = self.options.feed && matches!(key, "pageup" | "pagedown");
        let item = &self.items[index];
        if !page && !self.handles[&item.value].is_focused(window) {
            return;
        }
        let (back, next) = match (self.options.orientation, self.options.rtl) {
            (TimelineOrientation::Vertical, _) => ("up", "down"),
            (TimelineOrientation::Horizontal, false) => ("left", "right"),
            (TimelineOrientation::Horizontal, true) => ("right", "left"),
        };
        let last = self.items.len() - 1;
        let wrap = self.options.loop_focus && !page;
        let target = match key {
            "home" => Some(0),
            "end" => Some(last),
            key if key == back || (page && key == "pageup") => {
                index.checked_sub(1).or(wrap.then_some(last))
            }
            key if key == next || (page && key == "pagedown") => {
                if index < last {
                    Some(index + 1)
                } else {
                    wrap.then_some(0)
                }
            }
            _ => None,
        };
        if let Some(target) = target {
            let value = self.items[target].value.clone();
            self.focus(Some(value.as_ref()), window, cx);
            window.prevent_default();
            cx.stop_propagation();
        }
    }
}

impl Focusable for Timeline {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.stop
            .as_ref()
            .and_then(|stop| self.handles.get(stop))
            .unwrap_or(&self.empty)
            .clone()
    }
}

impl EventEmitter<TimelineFocused> for Timeline {}

impl Render for Timeline {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::theme::Palette::get(cx);
        if let Some(item) = self
            .items
            .iter()
            .find(|item| self.handles[&item.value].is_focused(window))
        {
            self.remembered = Some(item.value.clone());
            self.stop = Some(item.value.clone());
        }
        let feed = self.options.feed;
        let options = self.options.clone();
        let orientation = self.options.orientation;
        let count = self.items.len();
        let horizontal = orientation == TimelineOrientation::Horizontal;
        let rtl = self.options.rtl;
        div()
            .id("timeline")
            .role(if feed { Role::Feed } else { Role::List })
            .aria_label(self.options.label.clone())
            .a11y_synthetic_children(move |builder| {
                let root = builder.parent_node();
                options.apply_busy(root);
                root.set_orientation(if horizontal {
                    Orientation::Horizontal
                } else {
                    Orientation::Vertical
                });
            })
            .flex()
            .when(!horizontal, |root| root.flex_col())
            .when(horizontal && rtl, |root| root.flex_row_reverse())
            .gap_2()
            .children(self.items.iter().enumerate().map(|(index, item)| {
                let tab_stop = self.stop.as_ref() == Some(&item.value);
                let handle = self.handles[&item.value].clone().tab_stop(tab_stop);
                let state = TimelineItemState {
                    status: item.status,
                    orientation,
                    index,
                    count,
                };
                let content = self.renderer.as_ref().map_or_else(
                    || default_item(palette, item, state).into_any_element(),
                    |renderer| renderer(item, state, window, cx),
                );
                let description = item
                    .time
                    .iter()
                    .chain(item.description.iter())
                    .map(AsRef::<str>::as_ref)
                    .collect::<Vec<_>>()
                    .join(", ");
                let id = item.value.clone();
                div()
                    .id(id.clone())
                    .role(if feed { Role::Article } else { Role::ListItem })
                    .track_focus(&handle)
                    .tab_stop(tab_stop)
                    .aria_label(item.title.clone())
                    .when(!description.is_empty(), |item| {
                        item.aria_description(description)
                    })
                    .when_some(item.status, |item, status| {
                        item.a11y_synthetic_children(move |builder| {
                            status.apply(builder.parent_node())
                        })
                    })
                    .when(feed, |item| {
                        item.aria_position_in_set(index + 1).aria_size_of_set(count)
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            if !this.handles[&id].contains_focused(window, cx) {
                                this.focus(Some(id.as_ref()), window, cx);
                            }
                        }),
                    )
                    .on_key_down(cx.listener(move |this, event, window, cx| {
                        this.keydown(event, index, window, cx)
                    }))
                    .focus_visible(|style| style.bg(rgb(palette.highlight)))
                    .child(content)
            }))
    }
}

fn default_item(
    palette: crate::theme::Palette,
    item: &TimelineItem,
    state: TimelineItemState,
) -> impl IntoElement {
    let marker = match state.status {
        Some(TimelineStatus::Complete) => rgb(palette.success),
        Some(TimelineStatus::Current) => rgb(palette.accent),
        _ => rgb(palette.muted),
    };
    let last = state.index + 1 == state.count;
    let horizontal = state.orientation == TimelineOrientation::Horizontal;
    div()
        .flex()
        .gap_2()
        .p_2()
        .when(horizontal, |body| body.flex_col())
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .when(!horizontal, |rail| rail.flex_col())
                .child(div().size(px(10.)).rounded_full().bg(marker))
                .when(!last, |rail| {
                    rail.child(
                        div()
                            .flex_1()
                            .bg(rgb(palette.border))
                            .when(horizontal, |line| line.h(px(1.)))
                            .when(!horizontal, |line| line.w(px(1.))),
                    )
                }),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .children(item.time.iter().cloned())
                .child(item.title.clone())
                .children(item.description.iter().cloned()),
        )
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "timeline")))]
mod tests;
