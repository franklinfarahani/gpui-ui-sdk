//! Virtual rows from `foundation/lists/virtualizer.ts`.
//!
//! Use [`create_virtualizer`] to construct the measured native viewport.
//! GPUI reads row geometry in layout and provides its own list find input.

use std::rc::Rc;

/// Alignment of a row during an imperative scroll.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VirtualAlign {
    /// Scroll the least amount needed.
    #[default]
    #[doc(alias = "auto")]
    Auto,
    /// Place the row at the start of the viewport.
    #[doc(alias = "start")]
    Start,
    /// Center the row in the viewport.
    #[doc(alias = "center")]
    Center,
    /// Place the row at the end of the viewport.
    #[doc(alias = "end")]
    End,
}

/// Dynamic row data and layout options for a virtualizer.
pub struct VirtualizerOptions {
    /// Returns the number of rows.
    pub count: Box<dyn Fn() -> usize>,
    /// Returns a row's estimated extent before measurement.
    pub estimate: Box<dyn Fn(usize) -> f64>,
    /// Returns a stable key. Defaults to the index.
    pub key: Option<Box<dyn Fn(usize) -> SharedString>>,
    /// Number of extra rows rendered outside each end of the viewport.
    pub overscan: usize,
    /// Lay out rows along the horizontal axis.
    pub horizontal: bool,
    /// Offset between the start of the viewport content and the row list.
    #[doc(alias = "scrollMargin")]
    pub scroll_margin: f64,
    /// Rows kept rendered outside the viewport and overscan.
    pub keep: Option<Box<dyn Fn() -> Vec<usize>>>,
    /// Called when the viewport nears the end of a new row count.
    #[doc(alias = "onEnd")]
    pub on_end: Option<Rc<dyn Fn()>>,
    /// Number of rows used to determine whether the end is near.
    #[doc(alias = "endThreshold")]
    pub end_threshold: usize,
    /// Text fragments available to the viewport's find input.
    pub findable: Option<VirtualFindable>,
}

/// Returns the searchable text fragments for one virtual row.
pub type VirtualFindable = Rc<dyn Fn(usize) -> Vec<String>>;

impl Default for VirtualizerOptions {
    fn default() -> Self {
        Self {
            count: Box::new(|| 0),
            estimate: Box::new(|_| 1.0),
            key: None,
            overscan: 4,
            horizontal: false,
            scroll_margin: 0.0,
            keep: None,
            on_end: None,
            end_threshold: 10,
            findable: None,
        }
    }
}

impl std::fmt::Debug for VirtualizerOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VirtualizerOptions")
            .field("overscan", &self.overscan)
            .field("horizontal", &self.horizontal)
            .field("scroll_margin", &self.scroll_margin)
            .field("end_threshold", &self.end_threshold)
            .finish_non_exhaustive()
    }
}

impl VirtualizerOptions {
    fn rows(&self) -> Vec<VirtualRow> {
        (0..(self.count)())
            .map(|index| VirtualRow {
                key: self
                    .key
                    .as_ref()
                    .map_or_else(|| index.to_string().into(), |key| key(index)),
                estimate: (self.estimate)(index),
            })
            .collect()
    }
}

/// Creates a measured viewport using the app's row renderer.
#[must_use]
#[doc(alias = "createVirtualizer")]
pub fn create_virtualizer(
    options: VirtualizerOptions,
    row: impl Fn(&VirtualItem, &mut Window, &mut App) -> AnyElement + 'static,
    cx: &mut App,
) -> Entity<Virtualizer> {
    cx.new(|cx| {
        let mut model = MeasuredVirtualizer::new(options.overscan);
        model.set_rows(options.rows());
        model.set_scroll_margin(options.scroll_margin);
        if let Some(keep) = &options.keep {
            model.set_kept(keep());
        }
        let axis = if options.horizontal {
            ScrollAxis::Horizontal
        } else {
            ScrollAxis::Vertical
        };
        let mut list = Virtualizer::new(model, axis, row, cx);
        if let Some(findable) = options.findable.clone() {
            list.search_text = Some(Box::new(move |index, _| findable(index).join(" ")));
        }
        list.options = Some(options);
        list
    })
}

impl Virtualizer {
    /// Replaces the native handle for the viewport, preserving scroll position.
    pub fn connect(&mut self, handle: ScrollHandle, cx: &mut Context<Self>) {
        self.handle = handle;
        self.axis.write(&self.handle, self.model.offset());
        cx.notify();
    }

    /// Current mounted rows including overscan and kept items.
    #[must_use]
    pub fn items(&self) -> &[VirtualItem] {
        &self.snapshot.items
    }

    /// Total row extent, excluding the viewport margin.
    #[must_use]
    pub fn size(&self) -> f64 {
        self.model.size()
    }

    /// Subscribes to updates to the mounted rows.
    pub fn subscribe(
        list: &Entity<Self>,
        mut listener: impl FnMut(&mut App) + 'static,
        cx: &mut App,
    ) -> Subscription {
        cx.subscribe(list, move |_, _: &VirtualListChanged, cx| listener(cx))
    }

    /// Applies a measurement to the current row with this stable key.
    pub fn measure(&mut self, index: usize, key: &SharedString, size: f64, cx: &mut Context<Self>) {
        self.update_model(
            |model| {
                model.measure(index, key, size);
            },
            cx,
        );
    }

    /// Drops measurements and rereads dynamic row data.
    pub fn reset(&mut self, cx: &mut Context<Self>) {
        self.update_model(MeasuredVirtualizer::reset_measurements, cx);
        self.refresh(cx);
    }

    /// Rereads dynamic row data while retaining measurements by key.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(options) = &self.options else { return };
        let rows = options.rows();
        let keep = options.keep.as_ref().map_or_else(Vec::new, |keep| keep());
        self.update_model(
            |model| {
                model.set_rows(rows);
                model.set_kept(keep);
            },
            cx,
        );
    }

    /// Scrolls to a row using the requested alignment.
    #[doc(alias = "scrollToIndex")]
    pub fn scroll_to_index(&mut self, index: usize, align: VirtualAlign, cx: &mut Context<Self>) {
        self.scroll_to_row_default(index, align, cx);
    }

    /// Returns the text fragments supplied for a row.
    #[must_use]
    #[doc(alias = "findableText")]
    pub fn findable_text(&self, index: usize) -> Vec<String> {
        if index >= self.model.rows.len() {
            return Vec::new();
        }
        self.options
            .as_ref()
            .and_then(|options| options.findable.as_ref())
            .map_or_else(Vec::new, |findable| findable(index))
    }
}

use crate::lists::{StickToBottom, StickToBottomState};
use crate::scroll::ScrollAxis;
use crate::text::{TextChanged, TextInput};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable,
    IntoElement, ParentElement, Render, ScrollHandle, SharedString, StatefulInteractiveElement,
    Styled, Subscription, Window, div, px,
};
use std::{
    collections::{BTreeSet, HashMap},
    ops::Range,
    sync::Arc,
    time::Duration,
};
use web_time::Instant;

/// A virtual row's stable identity and unmeasured size.
#[derive(Clone, Debug)]
pub struct VirtualRow {
    /// Identity retained through reordering or filtering.
    pub key: SharedString,
    /// Initial extent in pixels.
    pub estimate: f64,
}

/// The current geometry of a row participating in rendering.
#[derive(Clone, Debug, PartialEq)]
pub struct VirtualItem {
    /// Index in the current order.
    pub index: usize,
    /// Stable row identity.
    pub key: SharedString,
    /// Start in content coordinates, excluding the scroll margin.
    pub start: f64,
    /// Latest extent in pixels, or the estimate until measured.
    pub size: f64,
    /// Whether this item is the active find match.
    pub found: bool,
}

/// A measured virtualizer with keyed measurements and scroll anchoring.
#[derive(Clone, Debug)]
pub struct MeasuredVirtualizer {
    rows: Vec<VirtualRow>,
    sizes: HashMap<SharedString, f64>,
    starts: Vec<f64>,
    overscan: usize,
    offset: f64,
    viewport: f64,
    margin: f64,
    landed: bool,
    keep: BTreeSet<usize>,
    ended_at: Option<usize>,
    scroll_revision: u64,
}

impl MeasuredVirtualizer {
    /// Creates an empty virtualizer with the supplied number of overscan rows.
    #[must_use]
    pub fn new(overscan: usize) -> Self {
        Self {
            rows: Vec::new(),
            sizes: HashMap::new(),
            starts: vec![0.0],
            overscan,
            offset: 0.0,
            viewport: 0.0,
            margin: 0.0,
            landed: false,
            keep: BTreeSet::new(),
            ended_at: None,
            scroll_revision: 0,
        }
    }

    /// Replaces row order, retaining prior measurements and the visible anchor.
    /// Invalid estimates and duplicate keys leave the prior order in place.
    pub fn set_rows(&mut self, rows: Vec<VirtualRow>) -> bool {
        let mut seen = std::collections::HashSet::new();
        let mut starts = vec![0.0];
        for row in &rows {
            if !row.estimate.is_finite() || row.estimate <= 0.0 || !seen.insert(&row.key) {
                return false;
            }
            let next = starts.last().copied().unwrap_or(0.0)
                + self.sizes.get(&row.key).copied().unwrap_or(row.estimate);
            if !f64::is_finite(next) {
                return false;
            }
            starts.push(next);
        }
        let visible = self.visible();
        let anchor = visible
            .filter_map(|old| {
                let key = &self.rows[old].key;
                seen.contains(key).then_some((key, self.starts[old]))
            })
            .next();
        if let Some((key, start)) = anchor
            && let Some(index) = rows.iter().position(|row| &row.key == key)
        {
            self.offset += starts[index] - start;
        }
        self.rows = rows;
        self.starts = starts;
        self.clamp_offset();
        self.landed = self
            .visible()
            .all(|index| !self.sizes.contains_key(&self.rows[index].key));
        true
    }

    /// Discards cached measurements after a change such as a new row style.
    pub fn reset_measurements(&mut self) {
        let rows = self.rows.clone();
        if rows.iter().map(|row| row.estimate).sum::<f64>().is_finite() {
            self.sizes.clear();
            self.set_rows(rows);
        }
    }

    /// Sets the space preceding the rows, such as a sticky header.
    pub fn set_scroll_margin(&mut self, margin: f64) {
        if margin.is_finite() && margin >= 0.0 && (self.size() + margin).is_finite() {
            self.margin = margin;
            self.clamp_offset();
        }
    }

    /// Returns the space preceding the rows.
    #[must_use]
    pub fn scroll_margin(&self) -> f64 {
        self.margin
    }

    /// Keeps the given rows mounted even when they leave the render window.
    pub fn set_kept(&mut self, indices: impl IntoIterator<Item = usize>) {
        self.keep = indices.into_iter().collect();
    }

    /// Returns the current offset in pixels.
    #[must_use]
    pub fn offset(&self) -> f64 {
        self.offset
    }

    /// Returns the total row extent, excluding the scroll margin.
    #[must_use]
    pub fn size(&self) -> f64 {
        self.starts[self.rows.len()]
    }

    fn clamp_offset(&mut self) {
        self.offset = self
            .offset
            .clamp(0.0, (self.size() + self.margin - self.viewport).max(0.0));
    }

    /// Updates the viewport size while retaining its offset where possible.
    pub fn set_viewport(&mut self, size: f64) {
        if size.is_finite() && size >= 0.0 {
            self.viewport = size;
            self.clamp_offset();
        }
    }

    /// Records a reader scroll or restored position.
    pub fn set_offset(&mut self, offset: f64) {
        if offset.is_finite() {
            self.scroll_revision = self.scroll_revision.wrapping_add(1);
            let previous = self.offset;
            self.offset = offset;
            self.clamp_offset();
            if self.offset != previous {
                self.landed = self
                    .visible()
                    .all(|i| !self.sizes.contains_key(&self.rows[i].key));
            }
        }
    }

    fn visible(&self) -> Range<usize> {
        let count = self.rows.len();
        if count == 0 {
            return 0..0;
        }
        let start = (self.offset - self.margin).max(0.0);
        let first = self
            .starts
            .partition_point(|edge| *edge <= start)
            .saturating_sub(1)
            .min(count - 1);
        let end = self
            .starts
            .partition_point(|edge| *edge < self.offset - self.margin + self.viewport);
        first..end.max(first + 1).min(count)
    }

    /// Returns the visible rows plus overscan and explicitly kept rows.
    #[must_use]
    pub fn items(&self) -> Vec<VirtualItem> {
        let range = self.visible();
        let from = range.start.saturating_sub(self.overscan);
        let to = range.end.saturating_add(self.overscan).min(self.rows.len());
        let indices: BTreeSet<_> = (from..to)
            .chain(self.keep.range(..self.rows.len()).copied())
            .collect();
        indices
            .into_iter()
            .map(|index| VirtualItem {
                index,
                key: self.rows[index].key.clone(),
                start: self.starts[index],
                size: self.starts[index + 1] - self.starts[index],
                found: false,
            })
            .collect()
    }

    /// Reports approaching the end once per row count, excluding overscan.
    pub fn reached_end(&mut self, threshold: usize) -> bool {
        let count = self.rows.len();
        if count == 0
            || self.ended_at == Some(count)
            || self.visible().end < count.saturating_sub(threshold)
        {
            return false;
        }
        self.ended_at = Some(count);
        true
    }

    /// Applies a row measurement and compensates for resizing above the view.
    /// A stale index/key pair, invalid extent, or unchanged extent is ignored.
    pub fn measure(&mut self, index: usize, key: &SharedString, size: f64) -> bool {
        if !size.is_finite()
            || size <= 0.0
            || self.rows.get(index).is_none_or(|row| &row.key != key)
        {
            return false;
        }
        if self.sizes.get(key) == Some(&size) {
            return false;
        }
        let start = self.starts[index];
        let delta = size - (self.starts[index + 1] - start);
        if !(self.size() + self.margin + delta).is_finite() {
            return false;
        }
        if start + self.margin < self.offset && (!self.landed || self.sizes.contains_key(key)) {
            self.offset += delta;
        }
        self.sizes.insert(key.clone(), size);
        for edge in &mut self.starts[index + 1..] {
            *edge += delta;
        }
        self.clamp_offset();
        delta != 0.0
    }

    /// Scrolls a row into view using its latest geometry.
    pub fn scroll_to_row(&mut self, index: usize, align: VirtualAlign) -> bool {
        if index >= self.rows.len() {
            return false;
        }
        let target = self.target(index, align, self.offset);
        if target == self.offset {
            return false;
        }
        self.scroll_revision = self.scroll_revision.wrapping_add(1);
        self.offset = target;
        self.landed = false;
        true
    }

    fn target(&self, index: usize, align: VirtualAlign, previous: f64) -> f64 {
        let start = self.starts[index];
        let end = self.starts[index + 1] + self.margin - self.viewport;
        let target = match align {
            VirtualAlign::Start => start,
            VirtualAlign::Center => (start + end) / 2.0,
            VirtualAlign::End => end,
            VirtualAlign::Auto => previous.clamp(start.min(end), start.max(end)),
        };
        target.clamp(0., (self.size() + self.margin - self.viewport).max(0.))
    }
}

type RowRenderer = dyn Fn(&VirtualItem, &mut Window, &mut App) -> AnyElement;

type RowSearchText = dyn Fn(usize, &VirtualRow) -> String;

#[derive(Debug)]
struct ListFind {
    input: Entity<TextInput>,
    _subscription: Subscription,
    matches: Vec<usize>,
    current: Option<usize>,
    highlighted: bool,
}

#[derive(Debug)]
struct RowMotion {
    index: usize,
    align: VirtualAlign,
    start: f64,
    started: Instant,
    duration: Duration,
}

/// The rows participating in native layout and the active find highlight.
#[derive(Debug, Default, PartialEq)]
pub struct VirtualListSnapshot {
    /// Mounted rows in index order.
    pub items: Vec<VirtualItem>,
    /// Highlighted row index, if present.
    pub found_row: Option<usize>,
}

/// Emitted when a virtual list publishes a different snapshot.
#[derive(Clone, Debug)]
pub struct VirtualListChanged(pub Arc<VirtualListSnapshot>);

/// A native scroll viewport that lays out and measures only mounted rows.
pub struct Virtualizer {
    model: MeasuredVirtualizer,
    options: Option<VirtualizerOptions>,
    axis: ScrollAxis,
    handle: ScrollHandle,
    focus: FocusHandle,
    row: Box<RowRenderer>,
    following: Option<StickToBottom>,
    search_text: Option<Box<RowSearchText>>,
    find: Option<ListFind>,
    motion: Option<RowMotion>,
    default_scroll_duration: Duration,
    snapshot: Arc<VirtualListSnapshot>,
    align_after_layout: Option<(usize, VirtualAlign, f64)>,
}

impl std::fmt::Debug for Virtualizer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VirtualList")
            .field("model", &self.model)
            .field("axis", &self.axis)
            .field("handle", &self.handle)
            .field("focus", &self.focus)
            .field("following", &self.following)
            .field("find", &self.find)
            .field("motion", &self.motion)
            .field("default_scroll_duration", &self.default_scroll_duration)
            .field("snapshot", &self.snapshot)
            .field("align_after_layout", &self.align_after_layout)
            .finish_non_exhaustive()
    }
}

impl Virtualizer {
    /// Creates a viewport using the provided row renderer.
    pub fn new(
        model: MeasuredVirtualizer,
        axis: ScrollAxis,
        row: impl Fn(&VirtualItem, &mut Window, &mut App) -> AnyElement + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        let handle = ScrollHandle::new();
        axis.write(&handle, model.offset());
        let snapshot = Arc::new(VirtualListSnapshot {
            items: model.items(),
            found_row: None,
        });
        Self {
            model,
            options: None,
            axis,
            handle,
            focus: cx.focus_handle().tab_stop(true),
            motion: None,
            default_scroll_duration: Duration::ZERO,
            snapshot,
            align_after_layout: None,
            row: Box::new(row),
            following: None,
            search_text: None,
            find: None,
        }
    }

    /// Enables Ctrl/Cmd+F. The callback supplies searchable text for each row,
    /// including rows outside the render window.
    #[must_use]
    pub fn with_find(mut self, text: impl Fn(&VirtualRow) -> String + 'static) -> Self {
        self.search_text = Some(Box::new(move |_, row| text(row)));
        self
    }

    /// Returns the highlighted row, if a find result is active.
    #[must_use]
    pub fn found_row(&self) -> Option<usize> {
        let find = self.find.as_ref()?;
        find.highlighted
            .then_some(find.current)
            .flatten()
            .map(|i| find.matches[i])
    }

    fn refresh_find(
        &mut self,
        preferred: Option<&SharedString>,
        reveal_new_query: bool,
        cx: &mut Context<Self>,
    ) {
        let (Some(find), Some(text)) = (&mut self.find, &self.search_text) else {
            return;
        };
        let query = find.input.read(cx).value().to_lowercase();
        find.matches.clear();
        if !query.is_empty() {
            find.matches.extend(
                self.model.rows.iter().enumerate().filter_map(|(i, row)| {
                    text(i, row).to_lowercase().contains(&query).then_some(i)
                }),
            );
        }
        let retained = preferred.and_then(|key| {
            find.matches
                .iter()
                .position(|&row| &self.model.rows[row].key == key)
        });
        find.current = retained.or_else(|| (!find.matches.is_empty()).then_some(0));
        if let Some(current) = find.current {
            if retained.is_none() && (reveal_new_query || find.highlighted) {
                self.reveal_match(current, cx);
            }
        } else {
            find.highlighted = false;
        }
        cx.notify();
    }

    fn hide_offscreen_match(&mut self) {
        if let Some(index) = self.found_row()
            && !self.model.visible().contains(&index)
            && let Some(find) = &mut self.find
        {
            find.highlighted = false;
        }
    }

    fn reveal_match(&mut self, current: usize, cx: &mut Context<Self>) {
        let Some(find) = &mut self.find else { return };
        find.current = Some(current);
        let row = find.matches[current];
        self.start_row_scroll(row, VirtualAlign::Center, Duration::ZERO, cx);
        if let Some(find) = &mut self.find {
            find.highlighted = true;
        }
        cx.notify();
    }

    fn find_key(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.search_text.is_none() {
            return;
        }
        let stroke = &event.keystroke;
        let key = stroke.key.as_str();
        let mods = stroke.modifiers;
        let input_focused = self
            .find
            .as_ref()
            .is_some_and(|find| find.input.read(cx).focus_handle(cx).is_focused(window));
        match key {
            "f" if (mods.control || mods.platform) && !mods.alt && !mods.shift => {
                if self.find.is_none() {
                    let input = cx.new(|cx| TextInput::new("Find in list", window, cx));
                    let subscription = cx.subscribe(&input, |this, _, _: &TextChanged, cx| {
                        this.refresh_find(None, true, cx);
                        this.publish_snapshot(cx);
                    });
                    self.find = Some(ListFind {
                        input,
                        _subscription: subscription,
                        matches: Vec::new(),
                        current: None,
                        highlighted: false,
                    });
                    cx.notify();
                }
                if let Some(find) = &self.find {
                    find.input.read(cx).focus_handle(cx).focus(window, cx);
                }
            }
            "escape" if input_focused => {
                self.find = None;
                self.publish_snapshot(cx);
                self.focus.focus(window, cx);
                cx.notify();
            }
            "enter" | "f3" | "g"
                if self.find.is_some()
                    && ((key == "enter" && input_focused)
                        || key == "f3"
                        || (key == "g" && (mods.control || mods.platform))) =>
            {
                if let Some(find) = &self.find
                    && let Some(current) = find.current
                    && !find.input.read(cx).is_composing()
                {
                    let count = find.matches.len();
                    let next = if mods.shift {
                        (current + count - 1) % count
                    } else {
                        (current + 1) % count
                    };
                    self.reveal_match(next, cx);
                    self.publish_snapshot(cx);
                } else if input_focused && key == "enter" {
                    return;
                }
            }
            _ => return,
        }
        window.prevent_default();
        cx.stop_propagation();
    }

    /// Returns the latest layout snapshot. Its identity is stable across
    /// updates that leave mounted geometry and the find highlight unchanged.
    #[must_use]
    pub fn snapshot(&self) -> Arc<VirtualListSnapshot> {
        self.snapshot.clone()
    }

    fn publish_snapshot(&mut self, cx: &mut Context<Self>) {
        let found_row = self.found_row();
        let mut items = self.model.items();
        for item in &mut items {
            item.found = found_row == Some(item.index);
        }
        if let Some(options) = &self.options
            && self.model.reached_end(options.end_threshold)
            && let Some(on_end) = options.on_end.clone()
        {
            cx.defer(move |_| on_end());
        }
        let next = VirtualListSnapshot { items, found_row };
        if next != *self.snapshot {
            self.snapshot = Arc::new(next);
            cx.emit(VirtualListChanged(self.snapshot.clone()));
        }
    }

    /// Sets the duration used by row scrolls without an explicit duration.
    #[must_use]
    pub fn with_default_scroll_duration(mut self, duration: Duration) -> Self {
        self.default_scroll_duration = duration;
        self
    }

    /// Scrolls to a row using the list's default duration.
    pub fn scroll_to_row_default(
        &mut self,
        index: usize,
        align: VirtualAlign,
        cx: &mut Context<Self>,
    ) -> bool {
        self.scroll_to_row(index, align, self.default_scroll_duration, cx)
    }

    /// Reads the virtualizer's latest geometry.
    #[must_use]
    pub fn model(&self) -> &MeasuredVirtualizer {
        &self.model
    }

    /// Changes row data or scroll position and schedules native layout.
    pub fn update_model(
        &mut self,
        update: impl FnOnce(&mut MeasuredVirtualizer),
        cx: &mut Context<Self>,
    ) {
        self.cancel_scroll();
        self.observe_native_scroll();
        let before = self.model.offset();
        let revision = self.model.scroll_revision;
        let current_match = self.find.as_ref().and_then(|find| {
            find.current
                .map(|i| self.model.rows[find.matches[i]].key.clone())
        });
        update(&mut self.model);
        let after = self.model.offset();
        if revision != self.model.scroll_revision && before != after {
            self.release_bottom(cx);
            self.apply_following(0.0);
            self.position_at(after);
        } else {
            self.apply_following(after - before);
        }
        if self.find.is_some() {
            self.refresh_find(current_match.as_ref(), false, cx);
            self.hide_offscreen_match();
        }
        self.axis.write(&self.handle, self.model.offset());
        self.publish_snapshot(cx);
        cx.notify();
    }

    /// Scroll to a row, following its measured position as layout changes.
    /// Zero duration and reduced motion jump immediately. Wheel and keyboard
    /// input, a new request or an explicit model update interrupt the animation.
    pub fn scroll_to_row(
        &mut self,
        index: usize,
        align: VirtualAlign,
        duration: Duration,
        cx: &mut Context<Self>,
    ) -> bool {
        let started = self.start_row_scroll(index, align, duration, cx);
        self.publish_snapshot(cx);
        started
    }

    fn start_row_scroll(
        &mut self,
        index: usize,
        align: VirtualAlign,
        duration: Duration,
        cx: &mut Context<Self>,
    ) -> bool {
        if index >= self.model.rows.len() {
            return false;
        }
        self.cancel_scroll();
        self.observe_native_scroll();
        let start = self.model.offset();
        let target = self.model.target(index, align, start);
        if target == start {
            return false;
        }
        self.release_bottom(cx);
        if duration.is_zero() || cx.reduce_motion() {
            self.align_after_layout = Some((index, align, start));
            self.position_at(target);
        } else {
            self.motion = Some(RowMotion {
                index,
                align,
                start,
                started: cx.background_executor().now(),
                duration,
            });
        }
        cx.notify();
        true
    }

    fn observe_native_scroll(&mut self) {
        let offset = self.axis.offset(&self.handle);
        if self.model.viewport > 0.0 && (offset - self.model.offset()).abs() > 0.01 {
            self.model.set_offset(offset);
            self.hide_offscreen_match();
            if let Some(tracker) = &mut self.following {
                tracker.scrolled(offset);
            }
        }
    }

    fn cancel_scroll(&mut self) {
        self.motion = None;
        self.align_after_layout = None;
    }

    fn position_at(&mut self, offset: f64) {
        self.model.set_offset(offset);
        self.model.landed = false;
        let offset = self.model.offset();
        self.axis.write(&self.handle, offset);
        if let Some(tracker) = &mut self.following {
            tracker.positioned(offset);
        }
    }

    fn animate(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(motion) = self.motion.as_ref() else {
            return;
        };
        let elapsed = cx
            .background_executor()
            .now()
            .saturating_duration_since(motion.started);
        let target = self.model.target(motion.index, motion.align, motion.start);
        if elapsed >= motion.duration || cx.reduce_motion() {
            self.align_after_layout = Some((motion.index, motion.align, motion.start));
            self.motion = None;
            self.position_at(target);
        } else {
            let progress = elapsed.as_secs_f64() / motion.duration.as_secs_f64();
            let eased = 1. - (1. - progress).powi(3);
            self.position_at(motion.start + eased * (target - motion.start));
            window.request_animation_frame();
        }
    }

    /// Enables bottom following for this viewport.
    pub fn follow_bottom(&mut self, tracker: StickToBottom, cx: &mut Context<Self>) {
        self.cancel_scroll();
        let mut tracker = tracker;
        if !tracker.get().following {
            tracker.positioned(self.model.offset());
        }
        self.following = Some(tracker);
        self.apply_following(0.0);
        self.axis.write(&self.handle, self.model.offset());
        self.publish_snapshot(cx);
        cx.notify();
    }

    /// Reads the bottom-following state if enabled.
    pub fn bottom_state(&self) -> Option<StickToBottomState> {
        self.following.as_ref().map(StickToBottom::get)
    }

    /// Scrolls to the end and resumes following.
    pub fn scroll_to_bottom(&mut self, cx: &mut Context<Self>) {
        self.cancel_scroll();
        if let Some(tracker) = &mut self.following {
            self.model.set_offset(tracker.scroll_to_bottom());
            self.axis.write(&self.handle, self.model.offset());
            self.publish_snapshot(cx);
            cx.notify();
        }
    }

    /// Releases bottom following and keeps the currently visible rows in place.
    pub fn release_bottom(&mut self, cx: &mut Context<Self>) {
        if let Some(tracker) = &mut self.following {
            tracker.release();
            cx.notify();
        }
    }

    /// Treats the next extent change as prepended content.
    pub fn prepend(&mut self) {
        if let Some(tracker) = &mut self.following {
            tracker.positioned(self.axis.offset(&self.handle));
            tracker.prepend();
        }
    }

    fn apply_following(&mut self, anchor_movement: f64) {
        if let Some(tracker) = &mut self.following {
            self.model.set_offset(tracker.resize(
                self.model.size() + self.model.margin,
                self.model.viewport,
                anchor_movement,
            ));
        }
    }
}

impl EventEmitter<VirtualListChanged> for Virtualizer {}

impl Focusable for Virtualizer {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Virtualizer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use gpui::InteractiveElement;

        self.animate(window, cx);
        let axis = self.axis;
        self.publish_snapshot(cx);
        let items = self.snapshot();
        let extent = px((self.model.size() + self.model.margin) as f32);
        let mut content = div().relative().flex_none();
        content = match axis {
            ScrollAxis::Vertical => content.h(extent).w_full(),
            ScrollAxis::Horizontal => content.w(extent).h_full(),
        };
        for item in &items.items {
            let start = px((item.start + self.model.margin) as f32);
            let row = div().id(item.key.clone()).absolute();
            let row = match axis {
                ScrollAxis::Vertical => row.top(start).left_0().right_0(),
                ScrollAxis::Horizontal => row.left(start).top_0().bottom_0(),
            };
            content = content.child(row.child((self.row)(item, window, cx)));
        }

        let entity = cx.entity().downgrade();
        let handle = self.handle.clone();
        content = content.on_children_prepainted(move |bounds, window, cx| {
            let viewport = axis.extent(handle.bounds());
            let samples: Vec<_> = items
                .items
                .iter()
                .zip(bounds)
                .map(|(item, rect)| (item.index, item.key.clone(), axis.extent(rect)))
                .collect();
            let entity = entity.clone();
            window.defer(cx, move |_, cx| {
                let _ = entity.update(cx, |this, cx| {
                    let (old_viewport, old_offset) = (this.model.viewport, this.model.offset());
                    let offset = axis.offset(&this.handle);
                    this.observe_native_scroll();
                    this.model.set_viewport(viewport);
                    let before = this.model.offset();
                    let mut changed = false;
                    for (index, key, size) in &samples {
                        changed |= this.model.measure(*index, key, *size);
                    }
                    this.apply_following(this.model.offset() - before);
                    if let Some((index, align, start)) = this.align_after_layout
                        && samples
                            .iter()
                            .any(|(i, key, _)| *i == index && *key == this.model.rows[index].key)
                    {
                        this.align_after_layout = None;
                        this.position_at(this.model.target(index, align, start));
                    }
                    if (this.model.offset() - offset).abs() > 0.01 {
                        axis.write(&this.handle, this.model.offset());
                    }
                    this.publish_snapshot(cx);
                    if changed
                        || old_viewport != viewport
                        || (this.model.offset() - old_offset).abs() > 0.01
                    {
                        cx.notify();
                    }
                });
            });
        });

        let viewport = div()
            .id("virtual-scroll")
            .size_full()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if let Some(find) = &mut this.find
                        && find.highlighted
                    {
                        find.highlighted = false;
                        this.publish_snapshot(cx);
                        cx.notify();
                    }
                }),
            )
            .track_focus(&self.focus)
            .tab_stop(true)
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                if window.default_prevented() || !this.focus.is_focused(window) {
                    return;
                }
                let old = this.model.offset();
                let page = this.model.viewport;
                let target = match (this.axis, event.keystroke.key.as_str()) {
                    (_, "home") => 0.0,
                    (_, "end") => this.model.size() + this.model.margin,
                    (_, "pageup") => old - page,
                    (_, "pagedown") => old + page,
                    (ScrollAxis::Vertical, "up") | (ScrollAxis::Horizontal, "left") => old - 40.0,
                    (ScrollAxis::Vertical, "down") | (ScrollAxis::Horizontal, "right") => {
                        old + 40.0
                    }
                    _ => return,
                };
                this.cancel_scroll();
                if let Some(find) = &mut this.find {
                    find.highlighted = false;
                }
                this.model.set_offset(target);
                let offset = this.model.offset();
                if let Some(tracker) = &mut this.following {
                    if target < old && this.model.size() + this.model.margin > page {
                        tracker.release();
                    }
                    tracker.scrolled(offset);
                }
                this.axis.write(&this.handle, offset);
                this.publish_snapshot(cx);
                window.prevent_default();
                cx.stop_propagation();
                cx.notify();
            }))
            .on_scroll(cx.listener(|this, event: &gpui::ScrollEvent, window, cx| {
                let delta = event.delta.pixel_delta(window.line_height());
                let movement = this.axis.component(delta);
                if movement == px(0.0) {
                    return;
                }
                this.cancel_scroll();
                if movement > px(0.0) && this.model.size() + this.model.margin > this.model.viewport
                {
                    this.release_bottom(cx);
                }
            }))
            .track_scroll(&self.handle)
            .child(content);
        let viewport = match axis {
            ScrollAxis::Vertical => viewport.overflow_y_scroll().restrict_scroll_to_axis(),
            ScrollAxis::Horizontal => viewport.overflow_x_scroll().restrict_scroll_to_axis(),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .on_key_down(cx.listener(Self::find_key))
            .children(self.find.as_ref().map(|find| {
                let count = find.matches.len();
                let current = find.current.map_or(0, |index| index + 1);
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().child(find.input.clone()))
                    .child(format!("{current} / {count}"))
            }))
            .child(viewport)
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "lists")))]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    fn rows(keys: impl IntoIterator<Item = usize>) -> Vec<VirtualRow> {
        keys.into_iter()
            .map(|key| VirtualRow {
                key: key.to_string().into(),
                estimate: 20.0,
            })
            .collect()
    }

    #[gpui::test]
    fn snapshot_identity_and_subscriptions_follow_mounted_geometry(cx: &mut TestAppContext) {
        let (view, visual) = cx.add_window_view(|_, cx| {
            let mut model = MeasuredVirtualizer::new(0);
            model.set_rows(rows(0..1000));
            Virtualizer::new(
                model,
                ScrollAxis::Vertical,
                |_, _, _| div().h(px(20.)).into_any_element(),
                cx,
            )
        });
        visual.run_until_parked();
        let initial = view.read_with(visual, |list, _| list.snapshot());
        let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let received = events.clone();
        let subscription = visual.update(|_, cx| {
            cx.subscribe(&view, move |_, update: &VirtualListChanged, _| {
                received.borrow_mut().push(update.0.clone());
            })
        });
        view.update(visual, |list, cx| {
            list.update_model(
                |model| {
                    model.set_rows(rows(0..1001));
                    model.set_offset(0.);
                },
                cx,
            );
            assert!(Arc::ptr_eq(&initial, &list.snapshot()));
        });
        visual.run_until_parked();
        assert!(events.borrow().is_empty());

        view.update(visual, |list, cx| {
            list.axis.write(&list.handle, 2000.);
            cx.notify();
        });
        visual.run_until_parked();
        let current = view.read_with(visual, |list, _| list.snapshot());
        assert_eq!(current.items[0].index, 100);
        assert_eq!(initial.items[0].index, 0);
        assert_eq!(events.borrow().len(), 1);
        assert!(Arc::ptr_eq(&events.borrow()[0], &current));

        drop(subscription);
        view.update(visual, |list, cx| {
            list.update_model(|model| model.set_offset(3000.), cx);
        });
        visual.run_until_parked();
        assert_eq!(events.borrow().len(), 1);
        assert_eq!(
            view.read_with(visual, |list, _| list.snapshot().items[0].index),
            150
        );
    }

    #[gpui::test]
    fn default_smooth_scroll_retains_alignment_as_prior_rows_measure(cx: &mut TestAppContext) {
        let (view, visual) = cx.add_window_view(|_, cx| {
            let mut model = MeasuredVirtualizer::new(2);
            model.set_rows(rows(0..1000));
            Virtualizer::new(
                model,
                ScrollAxis::Vertical,
                |_, _, _| div().h(px(32.)).into_any_element(),
                cx,
            )
            .with_default_scroll_duration(Duration::from_millis(200))
        });
        visual.run_until_parked();
        let start = view.update(visual, |list, cx| {
            assert!(list.scroll_to_row_default(500, VirtualAlign::Start, cx));
            assert!(list.motion.is_some());
            list.model.offset()
        });
        visual.executor().advance_clock(Duration::from_millis(100));
        visual.update(|window, cx| window.draw(cx).clear(cx));
        visual.run_until_parked();
        view.read_with(visual, |list, _| {
            assert!(list.model.offset() > start);
            assert!(list.model.offset() < list.model.starts[500]);
        });
        visual.executor().advance_clock(Duration::from_millis(100));
        visual.update(|window, cx| window.draw(cx).clear(cx));
        visual.run_until_parked();
        view.read_with(visual, |list, _| {
            assert!(list.model.starts[500] > 500. * 20.);
            assert_eq!(list.model.offset(), list.model.starts[500]);
            assert_eq!(list.axis.offset(&list.handle), list.model.starts[500]);
        });
    }

    #[gpui::test]
    fn auto_scroll_reads_the_native_offset_before_testing_visibility(cx: &mut TestAppContext) {
        let (view, visual) = cx.add_window_view(|_, cx| {
            let mut model = MeasuredVirtualizer::new(0);
            model.set_rows(rows(0..1000));
            Virtualizer::new(
                model,
                ScrollAxis::Vertical,
                |_, _, _| div().h(px(20.)).into_any_element(),
                cx,
            )
        });
        visual.run_until_parked();
        view.update(visual, |list, cx| {
            assert_eq!(list.model.offset(), 0.);
            list.axis.write(&list.handle, 150.);
            assert!(list.scroll_to_row(5, VirtualAlign::Auto, Duration::ZERO, cx));
            assert_eq!(list.axis.offset(&list.handle), 100.);
        });
        visual.run_until_parked();
        view.read_with(visual, |list, _| {
            assert_eq!(list.model.offset(), 100.);
            assert_eq!(list.snapshot().items[0].index, 5);
        });
    }

    #[gpui::test]
    fn configured_find_refresh_uses_live_text_and_skips_retired_indices(cx: &mut TestAppContext) {
        use gpui::{InteractiveElement, VisualContext};
        use std::{cell::RefCell, rc::Rc};

        struct View(Entity<Virtualizer>);
        impl Render for View {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().size_full().child(self.0.clone())
            }
        }
        let data = Rc::new(RefCell::new(vec![
            ("first", "old"),
            ("target", "needle"),
            ("third", "other"),
        ]));
        let count = data.clone();
        let keys = data.clone();
        let findable = data.clone();
        let render = data.clone();
        let (view, visual) = cx.add_window_view(|_, cx| {
            View(create_virtualizer(
                VirtualizerOptions {
                    count: Box::new(move || count.borrow().len()),
                    estimate: Box::new(|_| 24.),
                    key: Some(Box::new(move |index| keys.borrow()[index].0.into())),
                    findable: Some(Rc::new(move |index| {
                        let (name, text) = findable.borrow()[index];
                        vec![name.into(), text.into()]
                    })),
                    ..Default::default()
                },
                move |item, _, _| {
                    let (name, text) = render.borrow()[item.index];
                    div()
                        .id(item.key.clone())
                        .role(gpui::Role::ListBoxOption)
                        .aria_label(format!("{name} {text}"))
                        .h(px(24.))
                        .child(text)
                        .into_any_element()
                },
                cx,
            ))
        });
        let list = view.read_with(visual, |view, _| view.0.clone());
        visual.simulate_accessibility_activation();
        crate::testing::settle(visual);
        visual.focus(&list);
        visual.simulate_keystrokes("ctrl-f");
        visual.simulate_input("needle");
        crate::testing::settle(visual);
        list.read_with(visual, |list, _| assert_eq!(list.found_row(), Some(1)));

        list.update(visual, |list, cx| {
            *data.borrow_mut() = vec![("target", "changed")];
            list.refresh(cx);
            assert_eq!(list.findable_text(0), ["target", "changed"]);
            assert!(list.findable_text(1).is_empty());
        });
        crate::testing::settle(visual);
        list.read_with(visual, |list, _| {
            assert!(list.found_row().is_none());
            assert_eq!(
                list.items()
                    .iter()
                    .map(|item| item.index)
                    .collect::<Vec<_>>(),
                [0]
            );
        });
        visual.update(|window, _| {
            let tree = window.debug_a11y_tree_json().unwrap();
            assert!(tree.contains("target changed"), "{tree}");
            assert!(!tree.contains("target needle"), "{tree}");
        });
    }

    #[gpui::test]
    fn native_find_reveals_unmounted_rows_and_cycles_matches(cx: &mut TestAppContext) {
        use gpui::VisualContext;
        let (view, visual) = cx.add_window_view(|_, cx| {
            let mut model = MeasuredVirtualizer::new(0);
            model.set_rows(rows(0..900));
            Virtualizer::new(
                model,
                ScrollAxis::Vertical,
                |_, _, _| div().h(px(20.)).into_any_element(),
                cx,
            )
            .with_find(|row| match row.key.as_ref() {
                "500" | "800" => "Needle".into(),
                _ => row.key.to_string(),
            })
        });
        visual.run_until_parked();
        visual.focus(&view);
        view.read_with(visual, |list, _| {
            assert!(!list.model.items().iter().any(|item| item.index == 500));
        });
        visual.simulate_keystrokes("ctrl-f");
        visual.run_until_parked();
        visual.simulate_input("needle");
        for (keys, index) in [
            ("", 500),
            ("enter", 800),
            ("enter", 500),
            ("shift-enter", 800),
        ] {
            if !keys.is_empty() {
                visual.simulate_keystrokes(keys);
            }
            visual.run_until_parked();
            view.read_with(visual, |list, _| {
                assert_eq!(list.found_row(), Some(index));
                assert_eq!(list.snapshot().found_row, Some(index));
                let row = list
                    .model
                    .items()
                    .into_iter()
                    .find(|item| item.index == index)
                    .unwrap();
                let expected = row.start + (row.size - list.model.viewport) / 2.0;
                assert!((list.axis.offset(&list.handle) - expected).abs() < 0.01);
            });
        }
        let highlighted = view.read_with(visual, |list, _| list.snapshot());
        visual.simulate_click(gpui::point(px(50.), px(100.)), gpui::Modifiers::default());
        view.read_with(visual, |list, _| {
            let cleared = list.snapshot();
            assert_eq!(list.found_row(), None);
            assert_eq!(cleared.found_row, None);
            let mut expected_items = highlighted.items.clone();
            assert!(
                expected_items
                    .iter()
                    .any(|item| item.index == 800 && item.found)
            );
            for item in &mut expected_items {
                item.found = false;
            }
            assert_eq!(expected_items, cleared.items);
            assert!(!Arc::ptr_eq(&highlighted, &cleared));
        });

        let position = view.read_with(visual, |list, _| list.handle.bounds().center());
        visual.simulate_event(gpui::MouseDownEvent {
            button: gpui::MouseButton::Left,
            position,
            ..Default::default()
        });
        view.read_with(visual, |list, _| assert_eq!(list.found_row(), None));

        view.update(visual, |list, cx| {
            list.update_model(
                |model| {
                    model.set_rows(rows(0..700));
                },
                cx,
            );
        });
        visual.run_until_parked();
        view.read_with(visual, |list, _| {
            assert_eq!(list.found_row(), None);
            assert_eq!(list.find.as_ref().unwrap().matches, [500]);
        });

        view.update(visual, |list, cx| {
            list.update_model(
                |model| {
                    model.set_rows(rows(0..400));
                },
                cx,
            );
        });
        visual.run_until_parked();
        view.read_with(visual, |list, _| {
            assert_eq!(list.found_row(), None);
            assert!(list.find.as_ref().unwrap().matches.is_empty());
        });
    }

    #[gpui::test]
    fn programmatic_jump_near_the_end_keeps_following_paused(cx: &mut TestAppContext) {
        let (view, visual) = cx.add_window_view(|_, cx| {
            let mut model = MeasuredVirtualizer::new(0);
            model.set_rows(rows(0..200));
            let mut list = Virtualizer::new(
                model,
                ScrollAxis::Vertical,
                |_, _, _| div().h(px(20.)).into_any_element(),
                cx,
            );
            list.follow_bottom(StickToBottom::default(), cx);
            list
        });
        visual.run_until_parked();
        view.update(visual, |list, cx| {
            assert!(list.bottom_state().unwrap().following);
            let target = list.model.offset() - 10.0;
            list.update_model(|model| model.set_offset(target), cx);
            assert_eq!(list.model.offset(), target);
            assert!(!list.bottom_state().unwrap().following);
            assert!(list.bottom_state().unwrap().at_bottom);
            list.update_model(
                |model| {
                    model.set_rows(rows(0..205));
                },
                cx,
            );
            assert_eq!(list.model.offset(), target);
            assert!(list.bottom_state().unwrap().unseen);
            list.scroll_to_bottom(cx);
            assert!(list.bottom_state().unwrap().following);
            assert!(!list.bottom_state().unwrap().unseen);
        });
    }

    #[test]
    fn sticky_margin_keeps_aligned_rows_below_the_header() {
        let mut list = MeasuredVirtualizer::new(0);
        list.set_rows(rows(0..100));
        list.set_viewport(100.0);
        list.set_scroll_margin(20.0);
        list.scroll_to_row(10, VirtualAlign::Start);
        assert_eq!(list.offset(), 200.0);
        assert_eq!(list.items().first().unwrap().index, 9);
        list.scroll_to_row(20, VirtualAlign::Center);
        assert_eq!(list.offset(), 370.0);
    }

    #[gpui::test]
    fn smooth_jump_keeps_target_aligned_through_large_frame_steps(cx: &mut TestAppContext) {
        let (view, visual) = cx.add_window_view(|_, cx| {
            let mut model = MeasuredVirtualizer::new(2);
            model.set_rows(rows(0..500));
            Virtualizer::new(
                model,
                ScrollAxis::Vertical,
                |item, _, _| {
                    div()
                        .h(px(if item.index % 2 == 0 { 12. } else { 35. }))
                        .into_any_element()
                },
                cx,
            )
        });
        visual.run_until_parked();
        view.update(visual, |list, cx| {
            assert!(list.scroll_to_row(250, VirtualAlign::Start, Duration::from_millis(200), cx));
        });
        visual.executor().advance_clock(Duration::from_millis(100));
        visual.update(|window, cx| window.draw(cx).clear(cx));
        view.read_with(visual, |list, _| {
            assert!((1.0..list.model.starts[250]).contains(&list.model.offset()));
        });
        visual.executor().advance_clock(Duration::from_millis(100));
        visual.update(|window, cx| window.draw(cx).clear(cx));
        visual.run_until_parked();
        view.read_with(visual, |list, _| {
            assert_eq!(list.model.offset(), list.model.starts[250]);
            assert_eq!(list.axis.offset(&list.handle), list.model.offset());
        });
    }

    #[test]
    fn auto_alignment_is_stable_inside_an_oversized_row() {
        let mut list = MeasuredVirtualizer::new(0);
        list.set_rows(rows(0..4));
        list.set_viewport(10.);
        list.set_offset(24.);
        assert!(!list.scroll_to_row(1, VirtualAlign::Auto));
        assert_eq!(list.offset(), 24.);
    }

    #[gpui::test]
    fn smooth_position_tracks_time_and_yields_to_keyboard_input(cx: &mut TestAppContext) {
        use gpui::VisualContext;
        let (view, visual) = cx.add_window_view(|_, cx| {
            let mut model = MeasuredVirtualizer::new(2);
            model.set_rows(rows(0..200));
            Virtualizer::new(
                model,
                ScrollAxis::Vertical,
                |_, _, _| div().h(px(20.)).into_any_element(),
                cx,
            )
        });
        visual.run_until_parked();
        visual.focus(&view);
        view.update(visual, |list, cx| {
            assert!(list.scroll_to_row(80, VirtualAlign::Start, Duration::from_millis(200), cx))
        });
        visual.executor().advance_clock(Duration::from_millis(100));
        visual.update(|window, cx| window.draw(cx).clear(cx));
        view.read_with(visual, |list, _| {
            assert!((0.1..1600.).contains(&list.model.offset()))
        });
        visual.simulate_keystrokes("home");
        visual.executor().advance_clock(Duration::from_millis(200));
        visual.update(|window, cx| window.draw(cx).clear(cx));
        view.read_with(visual, |list, _| assert_eq!(list.model.offset(), 0.));
        view.update(visual, |list, cx| {
            list.axis.write(&list.handle, 2500.);
            cx.notify();
        });
        visual.run_until_parked();
        view.read_with(visual, |list, _| {
            assert_eq!(list.axis.offset(&list.handle), 2500.)
        });
        view.update(visual, |list, cx| {
            assert!(list.scroll_to_row(80, VirtualAlign::Start, Duration::ZERO, cx))
        });
        view.read_with(visual, |list, _| assert_eq!(list.model.offset(), 1600.));
    }

    #[test]
    fn landing_on_unmeasured_rows_leaves_offset_stable_until_known_rows_resize() {
        let mut list = MeasuredVirtualizer::new(2);
        list.set_rows(rows(0..100));
        list.set_viewport(60.0);
        list.set_offset(1000.0);
        assert!(list.measure(49, &"49".into(), 10.0));
        assert_eq!(list.offset(), 1000.0);
        assert!(list.measure(49, &"49".into(), 15.0));
        assert_eq!(list.offset(), 1005.0);
        assert!(!list.measure(49, &"50".into(), 30.0));
    }

    #[test]
    fn index_scroll_keeps_its_row_aligned_as_overscan_measures() {
        let mut list = MeasuredVirtualizer::new(1);
        list.set_rows(rows(0..100));
        list.set_viewport(60.0);
        list.scroll_to_row(50, VirtualAlign::Start);
        list.measure(49, &"49".into(), 28.0);
        list.measure(50, &"50".into(), 32.0);
        assert_eq!(list.offset(), 1008.0);
        assert_eq!(list.items()[1].start, 1008.0);
    }

    #[test]
    fn keyed_measurements_and_anchor_survive_prepend_and_filtering() {
        let mut list = MeasuredVirtualizer::new(0);
        list.set_rows(rows(1..10));
        list.set_viewport(20.0);
        list.measure(2, &"3".into(), 32.0);
        list.scroll_to_row(3, VirtualAlign::Start);
        assert_eq!(list.offset(), 72.0);
        list.set_rows(rows(0..10));
        assert_eq!(list.offset(), 92.0);
        list.set_rows(rows(2..10));
        assert_eq!(list.offset(), 52.0);
        assert_eq!(list.items()[0].key, "4");
    }

    #[gpui::test]
    fn end_alignment_reconciles_the_first_measurement(cx: &mut TestAppContext) {
        let (view, visual) = cx.add_window_view(|_, cx| {
            let mut model = MeasuredVirtualizer::new(2);
            model.set_rows(rows(0..200));
            Virtualizer::new(
                model,
                ScrollAxis::Vertical,
                |item, _, _| {
                    div()
                        .h(px(if item.index == 120 { 80. } else { 20. }))
                        .into_any_element()
                },
                cx,
            )
        });
        visual.run_until_parked();
        view.update(visual, |list, cx| {
            assert!(list.scroll_to_row(120, VirtualAlign::End, Duration::ZERO, cx))
        });
        visual.run_until_parked();
        view.read_with(visual, |list, _| {
            assert_eq!(list.model.starts[121], 2480.);
            assert_eq!(list.model.offset() + list.model.viewport, 2480.);
        });
    }

    #[gpui::test]
    fn native_layout_measures_rows_and_tracks_programmatic_scroll(cx: &mut TestAppContext) {
        let (view, visual) = cx.add_window_view(|_, cx| {
            let mut model = MeasuredVirtualizer::new(2);
            model.set_rows(rows(0..100));
            Virtualizer::new(
                model,
                ScrollAxis::Vertical,
                |_, _, _| div().h(px(32.0)).into_any_element(),
                cx,
            )
        });
        visual.run_until_parked();
        view.read_with(visual, |view, _| assert!(view.model.size() > 2000.0));
        view.update(visual, |view, cx| {
            view.update_model(
                |model| {
                    model.scroll_to_row(40, VirtualAlign::Start);
                },
                cx,
            )
        });
        visual.run_until_parked();
        view.read_with(visual, |view, _| {
            assert_eq!(view.axis.offset(&view.handle), view.model.offset());
            assert!(view.model.visible().contains(&40));
        });
    }

    #[test]
    fn measuring_changes_later_starts_and_keeps_the_size_by_key() {
        let mut list = MeasuredVirtualizer::new(0);
        list.set_rows(rows(0..4));
        list.set_viewport(200.);
        assert!(list.measure(1, &"1".into(), 50.));
        assert_eq!(
            list.items()
                .iter()
                .map(|item| item.start)
                .collect::<Vec<_>>(),
            [0., 20., 70., 90.]
        );
        assert_eq!(list.size(), 110.);
        list.set_rows(rows((0..4).rev()));
        let item = list
            .items()
            .into_iter()
            .find(|item| item.key == "1")
            .unwrap();
        assert_eq!((item.index, item.size), (2, 50.));
        list.set_rows(rows(10..1010));
        assert!(list.measure(0, &"10".into(), 32.));
        assert_eq!((list.starts[1], list.starts[2]), (32., 52.));
        assert!(list.measure(1, &"11".into(), 32.));
        assert_eq!(list.starts[2], 64.);
        assert_eq!(list.size(), 32. * 2. + 20. * 998.);
    }

    #[test]
    fn kept_rows_and_end_threshold_use_the_visible_range() {
        let mut list = MeasuredVirtualizer::new(0);
        list.set_rows(rows(0..30));
        list.set_viewport(100.);
        list.set_kept([29]);
        assert!(list.items().iter().any(|row| row.index == 29));
        assert!(!list.reached_end(5));
        list.set_offset(400.);
        assert!(list.reached_end(5));
        assert!(!list.reached_end(5));
        list.set_rows(rows(0..60));
        assert!(!list.reached_end(5));
        list.set_offset(1000.);
        assert!(list.reached_end(5));
        assert!(!list.reached_end(5));
    }

    #[test]
    fn restored_jump_and_filter_leave_first_measurements_at_the_requested_position() {
        let make_rows = |start| {
            rows(start..start + 1000)
                .into_iter()
                .map(|row| VirtualRow {
                    estimate: 64.,
                    ..row
                })
                .collect()
        };
        let mut list = MeasuredVirtualizer::new(2);
        list.set_rows(make_rows(0));
        list.set_viewport(720.);
        list.set_offset(2500.);
        for item in list.items() {
            list.measure(item.index, &item.key, 100.);
        }
        assert_eq!(list.offset(), 2500.);
        list.set_rows(make_rows(1000));
        list.set_offset(2400.);
        for item in list.items() {
            list.measure(item.index, &item.key, 100.);
        }
        assert_eq!(list.offset(), 2400.);
    }

    #[test]
    fn resize_after_a_jump_only_compensates_known_rows_above_the_view() {
        let mut list = MeasuredVirtualizer::new(2);
        list.set_rows(
            rows(0..1000)
                .into_iter()
                .map(|row| VirtualRow {
                    estimate: 64.,
                    ..row
                })
                .collect(),
        );
        list.set_viewport(720.);
        list.set_offset(2500.);
        let above = list.items().remove(0);
        assert!(list.measure(above.index, &above.key, 100.));
        assert_eq!(list.offset(), 2500.);
        assert!(list.measure(above.index, &above.key, 150.));
        assert_eq!(list.offset(), 2550.);
        for item in list.items() {
            if item.index != above.index {
                list.measure(item.index, &item.key, 100.);
            }
        }
        assert_eq!(list.offset(), 2550.);
        let shown = list
            .items()
            .into_iter()
            .find(|item| item.start >= list.offset())
            .unwrap();
        let before = shown.start - list.offset();
        list.set_offset(list.offset() - 200.);
        for item in list.items() {
            if !list.sizes.contains_key(&item.key) {
                list.measure(item.index, &item.key, 100.);
            }
        }
        assert!(list.offset() > 2350.);
        assert_eq!(list.starts[shown.index] - list.offset(), before + 200.);
    }

    #[gpui::test]
    fn clamped_jump_does_not_affect_later_reader_scroll_on_either_axis(cx: &mut TestAppContext) {
        for axis in [ScrollAxis::Vertical, ScrollAxis::Horizontal] {
            let (view, visual) = cx.add_window_view(move |_, cx| {
                let mut model = MeasuredVirtualizer::new(2);
                model.set_rows(rows(0..1000));
                Virtualizer::new(
                    model,
                    axis,
                    move |_, _, _| match axis {
                        ScrollAxis::Vertical => div().h(px(28.)).into_any_element(),
                        ScrollAxis::Horizontal => div().w(px(28.)).into_any_element(),
                    },
                    cx,
                )
            });
            visual.run_until_parked();
            for _ in 0..10 {
                view.update(visual, |list, cx| {
                    list.update_model(|model| model.set_offset(model.size()), cx);
                });
                visual.run_until_parked();
                if view.read_with(visual, |list, _| {
                    list.model.offset() == list.model.size() - list.model.viewport
                }) {
                    break;
                }
            }
            view.update(visual, |list, cx| {
                let bottom = list.axis.offset(&list.handle);
                assert_eq!(bottom, list.model.size() - list.model.viewport);
                assert!(!list.scroll_to_row(999, VirtualAlign::Start, Duration::ZERO, cx));
                assert_eq!(list.axis.offset(&list.handle), bottom);
                list.axis.write(&list.handle, 2500.);
                cx.notify();
            });
            visual.run_until_parked();
            view.read_with(visual, |list, _| {
                assert_eq!(list.axis.offset(&list.handle), 2500.)
            });
        }
    }

    #[gpui::test]
    fn prepend_reads_the_native_position_before_the_scroll_is_observed(cx: &mut TestAppContext) {
        let (view, visual) = cx.add_window_view(|_, cx| {
            let mut model = MeasuredVirtualizer::new(2);
            model.set_rows(rows(0..200));
            Virtualizer::new(
                model,
                ScrollAxis::Vertical,
                |_, _, _| div().h(px(20.)).into_any_element(),
                cx,
            )
        });
        visual.run_until_parked();
        view.update(visual, |list, cx| {
            list.follow_bottom(StickToBottom::new(false, 0.), cx);
            list.update_model(|model| model.set_offset(100.), cx);
            list.axis.write(&list.handle, 120.);
            list.update_model(
                |model| {
                    model.set_rows(rows([300, 301].into_iter().chain(0..200)));
                },
                cx,
            );
            assert_eq!(list.axis.offset(&list.handle), 160.);
            assert!(!list.bottom_state().unwrap().unseen);
            list.axis.write(&list.handle, 250.);
            list.prepend();
            list.update_model(
                |model| {
                    model.set_rows(rows([300, 301].into_iter().chain(0..215)));
                },
                cx,
            );
        });
        visual.run_until_parked();
        view.read_with(visual, |list, _| {
            assert_eq!(list.axis.offset(&list.handle), 550.);
            assert!(!list.bottom_state().unwrap().unseen);
        });
    }

    #[gpui::test]
    fn layout_records_a_resized_row_after_the_frame(cx: &mut TestAppContext) {
        let extent = std::rc::Rc::new(std::cell::Cell::new(20.));
        let row_extent = extent.clone();
        let (view, visual) = cx.add_window_view(move |_, cx| {
            let mut model = MeasuredVirtualizer::new(0);
            model.set_rows(rows(0..100));
            Virtualizer::new(
                model,
                ScrollAxis::Vertical,
                move |item, _, _| {
                    div()
                        .h(px(if item.index == 0 {
                            row_extent.get()
                        } else {
                            20.
                        }))
                        .into_any_element()
                },
                cx,
            )
        });
        visual.run_until_parked();
        view.update(visual, |list, cx| {
            assert_eq!(list.model.starts[1], 20.);
            extent.set(47.);
            cx.notify();
            assert_eq!(list.model.starts[1], 20.);
        });
        visual.run_until_parked();
        view.read_with(visual, |list, _| {
            assert_eq!(list.model.starts[1], 47.);
            assert_eq!(list.model.starts[2], 67.);
        });
    }

    #[test]
    fn virtual_window_reports_visible_rows_and_overscan() {
        let mut list = MeasuredVirtualizer::new(2);
        list.set_rows(rows(0..1000));
        list.set_viewport(100.);
        assert_eq!(list.size(), 20000.);
        assert_eq!(
            list.items()
                .iter()
                .map(|item| item.index)
                .collect::<Vec<_>>(),
            [0, 1, 2, 3, 4, 5, 6]
        );
        list.set_offset(1000.);
        let items = list.items();
        assert_eq!(items.first().unwrap().index, 48);
        assert_eq!(items.last().unwrap().index, 56);
        assert_eq!(
            (items[2].index, items[2].start, items[2].size),
            (50, 1000., 20.)
        );

        list.set_kept([500]);
        assert!(list.items().iter().any(|item| item.index == 500));
        list.scroll_to_row(900, VirtualAlign::Auto);
        assert_eq!(list.offset(), 17920.);
        list.scroll_to_row(10, VirtualAlign::Start);
        assert_eq!(list.offset(), 200.);
    }

    #[gpui::test]
    fn row_key_handler_can_start_smooth_scroll_without_parent_overriding_it(
        cx: &mut TestAppContext,
    ) {
        use gpui::InteractiveElement;
        let child_focus = std::rc::Rc::new(std::cell::OnceCell::new());
        let focus = child_focus.clone();
        let (view, visual) = cx.add_window_view(move |_, cx| {
            let child = cx.focus_handle();
            focus.set(child.clone()).unwrap();
            let entity = cx.entity().downgrade();
            let mut model = MeasuredVirtualizer::new(2);
            model.set_rows(rows(0..500));
            Virtualizer::new(
                model,
                ScrollAxis::Vertical,
                move |item, _, _| {
                    let row = div().h(px(if item.index % 2 == 0 { 18. } else { 25. }));
                    if item.index != 0 {
                        return row.into_any_element();
                    }
                    let entity = entity.clone();
                    row.id("row-key")
                        .track_focus(&child)
                        .on_key_down(move |event: &gpui::KeyDownEvent, window, cx| {
                            if event.keystroke.key == "end" {
                                entity
                                    .update(cx, |list, cx| {
                                        assert!(list.scroll_to_row(
                                            250,
                                            VirtualAlign::Start,
                                            Duration::from_millis(200),
                                            cx
                                        ));
                                    })
                                    .unwrap();
                                window.prevent_default();
                            }
                        })
                        .into_any_element()
                },
                cx,
            )
        });
        visual.run_until_parked();
        visual.update(|window, cx| child_focus.get().unwrap().focus(window, cx));
        visual.simulate_keystrokes("end");
        visual.executor().advance_clock(Duration::from_millis(100));
        visual.update(|window, cx| window.draw(cx).clear(cx));
        view.read_with(visual, |list, _| {
            assert!(list.model.offset() < list.model.starts[250])
        });
        visual.executor().advance_clock(Duration::from_millis(100));
        visual.update(|window, cx| window.draw(cx).clear(cx));
        visual.run_until_parked();
        view.read_with(visual, |list, _| {
            assert_eq!(list.axis.offset(&list.handle), list.model.starts[250])
        });
    }

    #[test]
    fn paused_keyed_rows_preserve_their_viewport_coordinates() {
        let mut list = MeasuredVirtualizer::new(0);
        let make_rows = |range: Range<usize>, estimate| {
            rows(range)
                .into_iter()
                .map(|row| VirtualRow { estimate, ..row })
                .collect()
        };
        list.set_rows(make_rows(0..10, 50.));
        list.set_viewport(100.);
        list.set_offset(220.);
        let mut log = StickToBottom::new(false, 0.);
        log.resize(list.size(), 100., 0.);
        log.scrolled(220.);

        let before = list.offset();
        list.set_rows(make_rows(2..11, 50.));
        assert_eq!(log.resize(list.size(), 100., list.offset() - before), 120.);
        assert_eq!(list.starts[2] - list.offset(), -20.);
        assert!(log.get().unseen);

        let before = list.offset();
        list.set_rows(make_rows(1..11, 50.));
        assert_eq!(log.resize(list.size(), 100., list.offset() - before), 170.);
        assert_eq!(list.starts[3] - list.offset(), -20.);
        assert!(log.get().unseen);

        list.set_rows(make_rows(20..21, 300.));
        list.set_offset(100.);
        list.set_rows(make_rows(19..21, 300.));
        assert_eq!(list.starts[1] - list.offset(), -100.);
    }

    #[gpui::test]
    fn child_keys_keep_bottom_following_until_the_scroller_uses_a_key(cx: &mut TestAppContext) {
        use gpui::{InteractiveElement, VisualContext};
        let child_focus = std::rc::Rc::new(std::cell::OnceCell::new());
        let focus = child_focus.clone();
        let (view, visual) = cx.add_window_view(move |_, cx| {
            let child = cx.focus_handle();
            focus.set(child.clone()).unwrap();
            let mut model = MeasuredVirtualizer::new(2);
            model.set_rows(rows(0..200));
            Virtualizer::new(
                model,
                ScrollAxis::Vertical,
                move |item, _, _| {
                    let row = div().h(px(20.));
                    if item.index == 199 {
                        row.id("child-control")
                            .track_focus(&child)
                            .on_key_down(|event, window, _| {
                                if event.keystroke.key == "pageup" {
                                    window.prevent_default();
                                }
                            })
                            .into_any_element()
                    } else {
                        row.into_any_element()
                    }
                },
                cx,
            )
        });
        view.update(visual, |list, cx| {
            list.follow_bottom(StickToBottom::default(), cx)
        });
        visual.run_until_parked();
        let bottom = view.read_with(visual, |list, _| list.model.offset());
        visual.update(|window, cx| child_focus.get().unwrap().focus(window, cx));
        visual.simulate_keystrokes("up home pageup");
        view.read_with(visual, |list, _| {
            assert_eq!(list.model.offset(), bottom);
            assert!(list.bottom_state().unwrap().following);
        });
        visual.focus(&view);
        visual.simulate_keystrokes("pageup");
        view.read_with(visual, |list, _| {
            assert!(list.model.offset() < bottom);
            assert!(!list.bottom_state().unwrap().following);
        });
    }
}
