use crate::agent::{Control, State};
use crate::navigation::Item;
use crate::text::Typeahead;
use gpui::accesskit::{Action, ActionData, Role};
use gpui::{
    Context, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Render, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Window,
    div, px, relative, rgb,
};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};
use web_time::Instant;

use super::PaneContent;

/// One interval and any nested intervals in a waterfall timeline.
#[derive(Debug)]
pub struct WaterfallItem {
    /// Stable identifier used for selection and expansion.
    pub key: SharedString,
    /// Accessible and searchable row name.
    pub label: SharedString,
    /// Starting time in milliseconds.
    pub start: f64,
    /// Interval length in milliseconds.
    pub duration: f64,
    /// Optional native GPUI row label content.
    pub content: Option<PaneContent>,
    /// Optional native GPUI content inside the interval bar.
    pub bar: Option<PaneContent>,
    /// Child intervals shown when this row is expanded.
    pub children: Vec<Self>,
}

impl WaterfallItem {
    /// Creates a leaf interval.
    pub fn new(
        key: impl Into<SharedString>,
        label: impl Into<SharedString>,
        start: f64,
        duration: f64,
    ) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            start,
            duration,
            content: None,
            bar: None,
            children: Vec::new(),
        }
    }
}

/// A selection, highlight, or expansion change caused by the waterfall.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WaterfallEvent {
    /// The selected row changed.
    Selection(Option<SharedString>),
    /// Navigation highlighted a row.
    Highlight(SharedString),
    /// A parent row expanded or collapsed.
    Expanded {
        /// The parent row's key.
        key: SharedString,
        /// Whether its children are now visible.
        expanded: bool,
    },
}

struct Row<'a> {
    item: &'a WaterfallItem,
    parent: Option<&'a SharedString>,
    depth: usize,
    position: usize,
    siblings: usize,
}

fn append_rows<'a>(
    rows: &mut Vec<Row<'a>>,
    items: &'a [WaterfallItem],
    expanded: &HashSet<SharedString>,
    parent: Option<&'a SharedString>,
    depth: usize,
) {
    for (index, item) in items.iter().enumerate() {
        rows.push(Row {
            item,
            parent,
            depth,
            position: index + 1,
            siblings: items.len(),
        });
        if expanded.contains(&item.key) {
            append_rows(rows, &item.children, expanded, Some(&item.key), depth + 1);
        }
    }
}

fn natural_range(items: &[WaterfallItem], extent: &mut (f64, f64)) {
    for item in items {
        if item.start.is_finite() && item.duration.is_finite() {
            let end = item.start + item.duration.max(0.);
            extent.0 = extent.0.min(item.start);
            if end.is_finite() {
                extent.1 = extent.1.max(end);
            }
        }
        natural_range(&item.children, extent);
    }
}

fn span_placement(item: &WaterfallItem, start: f64, end: f64) -> (f64, f64) {
    let span = end - start;
    let left = ((item.start - start) / span).clamp(0., 1.);
    let right = ((item.start + item.duration.max(0.) - start) / span).clamp(left, 1.);
    (left, right - left)
}

fn format_time(time: f64, scale: f64, step: f64) -> String {
    let (divisor, unit, digits) = if scale.abs() < 1000. {
        (1., "ms", usize::from(time.abs() < 10.))
    } else if scale.abs() < 60_000. {
        (1000., "sec", 2)
    } else {
        (60_000., "min", 1)
    };
    let precision = (-(step / divisor).log10() - 1e-9).ceil().clamp(0., 6.) as usize;
    let precision = precision.max(digits);
    let number = format!("{:.*}", precision, time / divisor);
    let number = if precision > 0 {
        number.trim_end_matches('0').trim_end_matches('.')
    } else {
        &number
    };
    format!("{number} {unit}")
}

fn row_ancestors(items: &[WaterfallItem], key: &SharedString) -> Option<Vec<SharedString>> {
    for item in items {
        if &item.key == key {
            return Some(vec![item.key.clone()]);
        }
        if let Some(mut path) = row_ancestors(&item.children, key) {
            path.push(item.key.clone());
            return Some(path);
        }
    }
    None
}

fn axis_ticks(start: f64, end: f64, count: usize) -> Vec<(f64, String)> {
    let rough = (end - start) / (count as f64 + 1.);
    let power = 10_f64.powf(rough.log10().floor());
    let step = [1., 2., 5., 10.]
        .into_iter()
        .map(|factor| factor * power)
        .find(|step| *step >= rough && *step > 0.)
        .unwrap_or(end - start);
    let first = (start / step).ceil() * step;
    let scale = start.abs().max(end.abs());
    let precision = (-step.log10().floor()).clamp(0., 308.) as i32;
    let factor = 10_f64.powi(precision);
    let tick = |time: f64| {
        let scaled = time * factor;
        let rounded = if scaled.is_finite() {
            scaled.round() / factor
        } else {
            time
        };
        (rounded, format_time(rounded, scale, step))
    };
    if first.partial_cmp(&end) != Some(std::cmp::Ordering::Less) || count == 0 {
        return vec![(start, format_time(start, scale, step))];
    }
    let mut ticks = vec![tick(first)];
    for index in 1..count.min(100) {
        let time = first + index as f64 * step;
        if time > end - step + step * 1e-9 || time <= ticks.last().unwrap().0 {
            break;
        }
        ticks.push(tick(time));
    }
    ticks
}

type TimeFormatter = dyn Fn(f64) -> String;
type BarLabel = dyn Fn(&WaterfallItem, &str, &str) -> String;

/// A selectable, expandable tree of intervals aligned to a common time axis.
pub struct Waterfall {
    label: SharedString,
    items: Vec<WaterfallItem>,
    range: Option<(f64, f64)>,
    expanded: HashSet<SharedString>,
    selected: Option<SharedString>,
    highlighted: Option<SharedString>,
    focus: FocusHandle,
    row_focus: HashMap<SharedString, [FocusHandle; 3]>,
    column: usize,
    time_formatter: Option<Box<TimeFormatter>>,
    bar_label: Option<Box<BarLabel>>,
    scroll: ScrollHandle,
    search: Typeahead,
    epoch: Instant,
    tick_count: usize,
}

impl std::fmt::Debug for Waterfall {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Waterfall")
            .field("label", &self.label)
            .field("items", &self.items)
            .field("range", &self.range)
            .field("expanded", &self.expanded)
            .field("selected", &self.selected)
            .field("highlighted", &self.highlighted)
            .field("focus", &self.focus)
            .field("row_focus", &self.row_focus)
            .field("column", &self.column)
            .field("scroll", &self.scroll)
            .field("search", &self.search)
            .field("epoch", &self.epoch)
            .field("tick_count", &self.tick_count)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<WaterfallEvent> for Waterfall {}

impl Waterfall {
    /// Creates a waterfall timeline whose default range fits all intervals.
    pub fn new(
        label: impl Into<SharedString>,
        items: Vec<WaterfallItem>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            label: label.into(),
            items,
            range: None,
            expanded: HashSet::new(),
            selected: None,
            highlighted: None,
            focus: cx.focus_handle(),
            row_focus: HashMap::new(),
            column: 0,
            time_formatter: None,
            bar_label: None,
            scroll: ScrollHandle::new(),
            search: Typeahead::new(Duration::from_millis(700)),
            epoch: Instant::now(),
            tick_count: 5,
        }
    }

    /// Overrides time formatting for both axis ticks and interval descriptions.
    pub fn set_time_formatter(
        &mut self,
        formatter: impl Fn(f64) -> String + 'static,
        cx: &mut Context<Self>,
    ) {
        self.time_formatter = Some(Box::new(formatter));
        cx.notify();
    }

    /// Overrides the accessible bar label, receiving the formatted start and duration.
    pub fn set_bar_label(
        &mut self,
        label: impl Fn(&WaterfallItem, &str, &str) -> String + 'static,
        cx: &mut Context<Self>,
    ) {
        self.bar_label = Some(Box::new(label));
        cx.notify();
    }

    fn bar_description(&self, item: &WaterfallItem) -> String {
        let time = |value| {
            self.time_formatter
                .as_ref()
                .map_or_else(|| format_time(value, value, 0.), |format| format(value))
        };
        let (start, duration) = (time(item.start), time(item.duration));
        self.bar_label.as_ref().map_or_else(
            || format!("Starts at {start}, lasts {duration}"),
            |label| label(item, &start, &duration),
        )
    }

    fn span(&self, value: &str) -> Option<&WaterfallItem> {
        fn find<'a>(
            items: &'a [WaterfallItem],
            matches: &impl Fn(&WaterfallItem) -> bool,
        ) -> Option<&'a WaterfallItem> {
            for item in items {
                if matches(item) {
                    return Some(item);
                }
                if let Some(item) = find(&item.children, matches) {
                    return Some(item);
                }
            }
            None
        }

        find(&self.items, &|item| item.key.as_ref() == value).or_else(|| {
            let candidate = find(&self.items, &|item| item.label.as_ref() == value)?;
            find(&self.items, &|item| {
                item.label == candidate.label && !std::ptr::eq(item, candidate)
            })
            .is_none()
            .then_some(candidate)
        })
    }

    /// Selects a span by key or exact label, including spans inside collapsed branches.
    pub fn select_span(&mut self, value: &str, cx: &mut Context<Self>) -> bool {
        let Some(key) = self.span(value).map(|item| item.key.clone()) else {
            return false;
        };
        self.select(Some(key), cx);
        true
    }

    /// Sets a fixed time window or restores automatic fitting with `None`.
    pub fn set_range(&mut self, range: Option<(f64, f64)>, cx: &mut Context<Self>) {
        self.range = range
            .filter(|&(start, end)| start.is_finite() && (end - start).is_finite() && start < end);
        cx.notify();
    }

    /// Replaces the intervals, retaining selection and expansion for surviving keys.
    pub fn set_items(&mut self, items: Vec<WaterfallItem>, cx: &mut Context<Self>) {
        fn collect(
            items: &[WaterfallItem],
            keys: &mut HashSet<SharedString>,
            branches: &mut HashSet<SharedString>,
        ) {
            for item in items {
                keys.insert(item.key.clone());
                if !item.children.is_empty() {
                    branches.insert(item.key.clone());
                    collect(&item.children, keys, branches);
                }
            }
        }
        let previous_path = self
            .highlighted
            .as_ref()
            .and_then(|key| row_ancestors(&self.items, key));
        let mut keys = HashSet::new();
        let mut branches = HashSet::new();
        collect(&items, &mut keys, &mut branches);
        self.items = items;
        self.expanded.retain(|key| branches.contains(key));
        if let Some(key) = self.highlighted.as_ref() {
            let path = row_ancestors(&self.items, key).or(previous_path);
            self.restore_highlight(path.unwrap_or_default(), cx);
        }
        if self
            .selected
            .as_ref()
            .is_some_and(|key| !keys.contains(key))
        {
            self.select(None, cx);
        }
        cx.notify();
    }

    /// Returns the selected row key.
    #[must_use]
    pub fn selection(&self) -> Option<&SharedString> {
        self.selected.as_ref()
    }

    /// Sets or clears the selected row.
    pub fn select(&mut self, key: Option<SharedString>, cx: &mut Context<Self>) {
        if self.selected != key {
            self.selected = key;
            cx.emit(WaterfallEvent::Selection(self.selected.clone()));
            cx.notify();
        }
    }

    /// Expands every branch, including those currently hidden by an ancestor.
    pub fn expand_all(&mut self, cx: &mut Context<Self>) {
        fn collect(items: &[WaterfallItem], branches: &mut Vec<SharedString>) {
            for item in items.iter().filter(|item| !item.children.is_empty()) {
                branches.push(item.key.clone());
                collect(&item.children, branches);
            }
        }

        let mut branches = Vec::new();
        collect(&self.items, &mut branches);
        let mut changed = false;
        for key in branches {
            if self.expanded.insert(key.clone()) {
                changed = true;
                cx.emit(WaterfallEvent::Expanded {
                    key,
                    expanded: true,
                });
            }
        }
        if changed {
            cx.notify();
        }
    }

    /// Expands or collapses a row by key.
    pub fn set_expanded(&mut self, key: SharedString, expanded: bool, cx: &mut Context<Self>) {
        let changed = if expanded {
            fn has_branch(items: &[WaterfallItem], key: &SharedString) -> bool {
                items.iter().any(|item| {
                    (&item.key == key && !item.children.is_empty())
                        || has_branch(&item.children, key)
                })
            }
            has_branch(&self.items, &key) && self.expanded.insert(key.clone())
        } else {
            self.expanded.remove(&key)
        };
        if changed {
            if !expanded
                && let Some(active) = self.highlighted.as_ref().or(self.selected.as_ref())
                && let Some(path) = row_ancestors(&self.items, active)
                && path.contains(&key)
            {
                self.restore_highlight(path, cx);
            }
            cx.emit(WaterfallEvent::Expanded { key, expanded });
            cx.notify();
        }
    }

    fn restore_highlight(&mut self, path: Vec<SharedString>, cx: &mut Context<Self>) {
        let rows = self.rows();
        let target = path
            .into_iter()
            .find_map(|key| {
                rows.iter()
                    .position(|row| row.item.key == key)
                    .map(|index| (key, index))
            })
            .or_else(|| rows.first().map(|row| (row.item.key.clone(), 0)));
        if let Some((key, index)) = target {
            if self.highlighted.as_ref() != Some(&key) {
                self.column = 0;
            }
            self.highlight(key, index, cx);
        } else {
            self.highlighted = None;
        }
    }

    fn rows(&self) -> Vec<Row<'_>> {
        let mut rows = Vec::new();
        append_rows(&mut rows, &self.items, &self.expanded, None, 0);
        rows
    }

    fn highlight(&mut self, key: SharedString, index: usize, cx: &mut Context<Self>) {
        if self.highlighted.as_ref() != Some(&key) {
            self.highlighted = Some(key.clone());
            self.scroll.scroll_to_item(index);
            cx.emit(WaterfallEvent::Highlight(key));
            cx.notify();
        }
    }

    fn focus_target(
        &mut self,
        key: SharedString,
        index: usize,
        column: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.column = column;
        self.row_focus[&key][column].focus(window, cx);
        self.highlight(key, index, cx);
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        let modified = key.modifiers.platform || key.modifiers.control;
        if key.modifiers.alt {
            return;
        }
        let name = key.key.as_str();
        let rows = self.rows();
        if rows.is_empty() {
            return;
        }
        let focused = window.focused(cx);
        let current = self
            .highlighted
            .as_ref()
            .or(self.selected.as_ref())
            .and_then(|key| rows.iter().position(|row| &row.item.key == key))
            .unwrap_or(0);
        let Some(column) = self.row_focus[&rows[current].item.key]
            .iter()
            .position(|handle| Some(handle) == focused.as_ref())
        else {
            return;
        };
        let now = self.epoch.elapsed();
        let character = match name {
            "space" if self.search.active(now) => Some(' '),
            name => {
                let mut characters = name.chars();
                characters
                    .next()
                    .filter(|c| !c.is_control() && characters.next().is_none())
            }
        };
        if let Some(character) = character.filter(|_| !modified) {
            let entries: Vec<_> = rows
                .iter()
                .map(|row| Item::new(row.item.label.to_string()))
                .collect();
            let keys: Vec<_> = rows.iter().map(|row| row.item.key.clone()).collect();
            if let Some(target) = self.search.search(&entries, Some(current), character, now) {
                self.focus_target(keys[target].clone(), target, 0, window, cx);
            }
            cx.stop_propagation();
            return;
        }
        let index = current;
        let row = &rows[index];
        let item_key = row.item.key.clone();
        let expanded = self.expanded.contains(&item_key);
        let branch = !row.item.children.is_empty();
        let visible = (f32::from(self.scroll.bounds().size.height) / 30.) as usize;
        let page = if visible > 1 && visible < rows.len() {
            visible - 1
        } else {
            10
        };
        let last = rows.len() - 1;
        let (target, column) = match name {
            "down" if !modified => ((index + 1).min(last), column),
            "up" if !modified => (index.saturating_sub(1), column),
            "pagedown" => ((index + page).min(last), column),
            "pageup" => (index.saturating_sub(page), column),
            "home" if column > 0 && !modified => (index, 1),
            "end" if column > 0 && !modified => (index, 2),
            "home" => (0, column),
            "end" => (last, column),
            "right" if !modified && column == 0 && branch && !expanded => {
                self.set_expanded(item_key, true, cx);
                cx.stop_propagation();
                return;
            }
            "right" if !modified => (index, (column + 1).min(2)),
            "left" if !modified && column > 0 => (index, column - 1),
            "left" if !modified && expanded => {
                self.set_expanded(item_key, false, cx);
                cx.stop_propagation();
                return;
            }
            "left" if !modified => (
                row.parent
                    .and_then(|parent| rows.iter().position(|row| &row.item.key == parent))
                    .unwrap_or(index),
                0,
            ),
            "enter" | "space" if !modified => {
                self.select(Some(item_key), cx);
                cx.stop_propagation();
                return;
            }
            _ => return,
        };
        self.focus_target(rows[target].item.key.clone(), target, column, window, cx);
        cx.stop_propagation();
    }

    /// Sets the maximum number of tick labels along the time axis.
    pub fn set_tick_count(&mut self, count: usize, cx: &mut Context<Self>) {
        self.tick_count = count;
        cx.notify();
    }

    fn active_focus(&self) -> Option<&FocusHandle> {
        let key = self
            .highlighted
            .as_ref()
            .or_else(|| {
                self.selected
                    .as_ref()
                    .filter(|key| self.rows().iter().any(|row| &row.item.key == *key))
            })
            .or_else(|| self.items.first().map(|item| &item.key))?;
        Some(&self.row_focus.get(key)?[self.column])
    }

    fn extent(&self) -> (f64, f64) {
        self.range.unwrap_or_else(|| {
            let mut extent = (f64::INFINITY, f64::NEG_INFINITY);
            natural_range(&self.items, &mut extent);
            if !(extent.1 - extent.0).is_finite() {
                return (0., 1.);
            }
            if extent.1 <= extent.0 {
                extent.1 = extent.0 + 1.;
            }
            if extent.1 <= extent.0 {
                return (0., 1.);
            }
            extent
        })
    }
}

impl Control for Waterfall {
    fn name(&self) -> (&str, &str) {
        ("waterfall", &self.label)
    }

    fn inspect(&self) -> State {
        fn collect(items: &[WaterfallItem], choices: &mut Vec<(Value, String)>) {
            for item in items {
                choices.push((json!(item.key), item.label.to_string()));
                collect(&item.children, choices);
            }
        }
        let mut choices = Vec::new();
        collect(&self.items, &mut choices);
        let expanded: Vec<_> = choices
            .iter()
            .filter_map(|(key, _)| {
                key.as_str()
                    .filter(|key| self.expanded.iter().any(|entry| entry.as_ref() == *key))
            })
            .collect();
        State {
            value: json!(self.selected),
            properties: [("expanded".into(), json!(expanded))].into(),
            items: choices.iter().map(|(_, label)| label.clone()).collect(),
            choice_labels: Some(choices),
            actions: vec![
                "setValue",
                "setExpanded",
                "expand",
                "collapse",
                "expandAll",
                "collapseAll",
            ],
            ..State::default()
        }
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        match (action, args) {
            ("setValue", [Value::Null]) => self.select(None, cx),
            ("setValue", [Value::String(value)]) => {
                if !self.select_span(value, cx) {
                    return Err("Unknown or ambiguous span label, use its key".into());
                }
            }
            ("expand" | "collapse", [Value::String(value)]) => {
                let key = self
                    .span(value)
                    .filter(|item| !item.children.is_empty())
                    .map(|item| item.key.clone())
                    .ok_or("Expected a waterfall branch key or label")?;
                self.set_expanded(key, action == "expand", cx);
            }
            ("expandAll", []) => self.expand_all(cx),
            ("setExpanded", [Value::Array(_)]) | ("collapseAll", []) => {
                let mut expanded = HashSet::new();
                if let [Value::Array(values)] = args {
                    for value in values {
                        let item = value
                            .as_str()
                            .and_then(|value| self.span(value))
                            .filter(|item| !item.children.is_empty())
                            .ok_or("Expected waterfall branch keys or labels")?;
                        expanded.insert(item.key.clone());
                    }
                }
                let mut collapse: Vec<_> = self.expanded.difference(&expanded).cloned().collect();
                collapse.sort();
                for key in collapse {
                    self.set_expanded(key, false, cx);
                }
                let mut expand: Vec<_> = expanded.into_iter().collect();
                expand.sort();
                for key in expand {
                    self.set_expanded(key, true, cx);
                }
            }
            _ => return Err("Invalid waterfall action or span".into()),
        }
        Ok(())
    }
}

impl Focusable for Waterfall {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.active_focus().unwrap_or(&self.focus).clone()
    }
}

impl Render for Waterfall {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::theme::Palette::get(cx);
        let keys: HashSet<_> = self
            .rows()
            .into_iter()
            .map(|row| row.item.key.clone())
            .collect();
        let focused = window.focused(cx);
        let managed_focus = focused.as_ref().is_some_and(|focused| {
            focused == &self.focus
                || self
                    .row_focus
                    .values()
                    .any(|handles| handles.contains(focused))
        });
        self.row_focus.retain(|key, _| keys.contains(key));
        for key in keys {
            self.row_focus
                .entry(key)
                .or_insert_with(|| std::array::from_fn(|_| cx.focus_handle()));
        }
        let active_focus = self.active_focus().unwrap_or(&self.focus).clone();
        if managed_focus && focused.as_ref() != Some(&active_focus) {
            window.defer(cx, move |window, cx| {
                if window.focused(cx) == focused {
                    active_focus.focus(window, cx);
                }
            });
        }
        let active_focus = self.active_focus().unwrap_or(&self.focus);
        let (start, end) = self.extent();
        let span = end - start;
        let mut ticks = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden();
        for (time, label) in axis_ticks(start, end, self.tick_count) {
            let label = self
                .time_formatter
                .as_ref()
                .map_or(label, |format| format(time));
            let position = relative(((time - start) / span) as f32);
            ticks = ticks.child(
                div()
                    .absolute()
                    .left(position)
                    .top_0()
                    .bottom_0()
                    .border_l_1()
                    .border_color(rgb(palette.border))
                    .pl_1()
                    .child(label),
            );
        }
        let header = div()
            .flex()
            .h(px(26.))
            .flex_none()
            .child(div().w(px(180.)).flex_none().child("Name"))
            .child(ticks);
        let rows = self.rows();
        let mut list = div()
            .id("waterfall-rows")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll);
        for (index, row) in rows.iter().enumerate() {
            let item = row.item;
            let handles = &self.row_focus[&item.key];
            let cell = |column: usize| {
                div()
                    .id(column)
                    .track_focus(
                        &handles[column]
                            .clone()
                            .tab_stop(active_focus == &handles[column]),
                    )
                    .focus_visible(|style| style.border_1().border_color(rgb(palette.accent)))
            };
            let expanded = self.expanded.contains(&item.key);
            let branch = !item.children.is_empty();
            let selected = self.selected.as_ref() == Some(&item.key);
            let highlighted = self.highlighted.as_ref() == Some(&item.key);
            let mut label = cell(1)
                .role(Role::RowHeader)
                .aria_label(item.label.clone())
                .flex()
                .items_center()
                .gap_1()
                .w(px(180.))
                .flex_none()
                .overflow_hidden()
                .pl(px(row.depth as f32 * 14.));
            if branch {
                let key = item.key.clone();
                let accessible_key = key.clone();
                let entity = cx.weak_entity();
                label = label.child(
                    div()
                        .id((gpui::ElementId::from("waterfall-toggle"), key.clone()))
                        .role(Role::Button)
                        .aria_label(if expanded { "Collapse" } else { "Expand" })
                        .aria_expanded(expanded)
                        .cursor_pointer()
                        .child(if expanded { "▾" } else { "▸" })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.focus_target(key.clone(), index, 0, window, cx);
                            this.set_expanded(key.clone(), !expanded, cx);
                            cx.stop_propagation();
                        }))
                        .on_a11y_action(Action::Click, move |_, window, cx| {
                            let _ = entity.update(cx, |this, cx| {
                                this.focus_target(accessible_key.clone(), index, 0, window, cx);
                                this.set_expanded(accessible_key.clone(), !expanded, cx);
                            });
                        }),
                );
            } else {
                label = label.child(div().w(px(12.)).flex_none());
            }
            label = label.child(match &item.content {
                Some(content) => content.render(window, cx),
                None => div().child(item.label.clone()).into_any_element(),
            });
            let mut timeline = cell(2)
                .role(Role::GridCell)
                .aria_label(self.bar_description(item))
                .relative()
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_hidden();
            if item.start.is_finite() && item.duration.is_finite() {
                let (left, width) = span_placement(item, start, end);
                if item.start < end && item.start + item.duration.max(0.) >= start {
                    let mut bar = div()
                        .absolute()
                        .top(px(5.))
                        .bottom(px(5.))
                        .left(relative(left as f32))
                        .w(relative(width as f32))
                        .min_w(px(2.))
                        .rounded_sm()
                        .overflow_hidden()
                        .bg(rgb(palette.accent));
                    if let Some(content) = &item.bar {
                        bar = bar.child(content.render(window, cx));
                    }
                    timeline = timeline.child(bar);
                }
            }
            let activate = |column| {
                let key = item.key.clone();
                cx.listener(move |this, _: &gpui::ClickEvent, window, cx| {
                    this.focus_target(key.clone(), index, column, window, cx);
                    this.select(Some(key.clone()), cx);
                    cx.stop_propagation();
                })
            };
            let entity = cx.weak_entity();
            let activated = item.key.clone();
            let mut element = cell(0)
                .id((gpui::ElementId::from("waterfall-row"), item.key.clone()))
                .role(Role::Row)
                .aria_label(item.label.clone())
                .aria_level(row.depth + 1)
                .aria_position_in_set(row.position)
                .aria_size_of_set(row.siblings)
                .on_a11y_action(Action::Click, move |_, window, cx| {
                    let _ = entity.update(cx, |this, cx| {
                        this.focus_target(activated.clone(), index, 0, window, cx);
                        this.select(Some(activated.clone()), cx);
                    });
                })
                .flex()
                .items_center()
                .flex_none()
                .h(px(30.))
                .cursor_pointer()
                .on_click(activate(0))
                .child(label.on_click(activate(1)))
                .child(timeline.on_click(activate(2)));
            if selected {
                element = element.aria_selected(true);
            }
            if selected || highlighted {
                element = element.bg(rgb(if selected {
                    palette.selection
                } else {
                    palette.highlight
                }));
            }
            if branch {
                let entity = cx.weak_entity();
                let key = item.key.clone();
                element = element.aria_expanded(expanded).on_a11y_action(
                    if expanded {
                        Action::Collapse
                    } else {
                        Action::Expand
                    },
                    move |_, _, cx| {
                        let _ = entity
                            .update(cx, |this, cx| this.set_expanded(key.clone(), !expanded, cx));
                    },
                );
            }
            list = list.child(element);
        }
        let entity = cx.weak_entity();
        div()
            .id("waterfall")
            .size_full()
            .flex()
            .flex_col()
            .track_focus(&self.focus.clone().tab_stop(active_focus == &self.focus))
            .role(Role::TreeGrid)
            .on_a11y_action(Action::SetValue, move |data, _, cx| {
                if let Some(ActionData::Value(value)) = data {
                    let _ = entity.update(cx, |this, cx| this.select_span(value.as_ref(), cx));
                }
            })
            .aria_label(self.label.clone())
            .on_key_down(cx.listener(|this, event, window, cx| {
                this.key(event, window, cx);
            }))
            .child(header)
            .child(list)
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "panes")))]
mod tests {
    use super::*;
    use gpui::{AppContext, TestAppContext, VisualContext};

    #[test]
    fn waterfall_spans_are_clipped_to_the_visible_range() {
        let span = |start, duration| WaterfallItem::new("span", "Span", start, duration);
        assert_eq!(span_placement(&span(500., 500.), 0., 2000.), (0.25, 0.25));
        assert_eq!(span_placement(&span(0., 1000.), 500., 1500.), (0., 0.5));
        assert_eq!(span_placement(&span(3000., 10.), 0., 2000.), (1., 0.));
    }

    #[test]
    fn waterfall_axis_ticks_use_round_times_and_distinct_labels() {
        let positions = |start, end, count| {
            axis_ticks(start, end, count)
                .into_iter()
                .map(|(time, _)| time)
                .collect::<Vec<_>>()
        };
        assert_eq!(positions(0., 2000., 6), [0., 500., 1000., 1500.]);
        assert_eq!(positions(0., 1., 6), [0., 0.2, 0.4, 0.6, 0.8]);
        assert_eq!(positions(120., 980., 4), [200., 400., 600.]);
        assert_eq!(positions(120., 980., 2), [500.]);
        assert_eq!(positions(0., 820., 6), [0., 200., 400., 600.]);
        assert_eq!(positions(0., 920., 6), [0., 200., 400., 600.]);
        for count in [2, 3, 5, 8] {
            assert!(positions(0., 12345., count).len() <= count);
        }
        let labels = |start, end| {
            axis_ticks(start, end, 6)
                .into_iter()
                .map(|(_, label)| label)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            labels(5000., 5004.),
            ["5 sec", "5.001 sec", "5.002 sec", "5.003 sec"]
        );
        assert_eq!(
            labels(120_000., 120_050.),
            [
                "2 min",
                "2.0002 min",
                "2.0003 min",
                "2.0005 min",
                "2.0007 min"
            ]
        );
    }

    #[test]
    fn waterfall_times_use_milliseconds_seconds_and_minutes() {
        assert_eq!(format_time(340., 340., 0.), "340 ms");
        assert_eq!(format_time(1250., 1250., 0.), "1.25 sec");
        assert_eq!(format_time(90_000., 90_000., 0.), "1.5 min");
        assert_eq!(format_time(500., 2000., 0.), "0.5 sec");
    }

    #[gpui::test]
    fn waterfall_range_updates_axis_and_span_placement(app: &mut TestAppContext) {
        app.update(|cx| {
            let view = cx.new(|cx| {
                let mut page = WaterfallItem::new("page", "GET /", 0., 1000.);
                page.children
                    .push(WaterfallItem::new("api", "GET /api/user", 600., 300.));
                Waterfall::new(
                    "Trace",
                    vec![
                        page,
                        WaterfallItem::new("font", "GET /font.woff2", 1000., 1000.),
                    ],
                    cx,
                )
            });
            view.update(cx, |waterfall, cx| {
                assert_eq!(waterfall.extent(), (0., 2000.));
                waterfall.set_range(Some((500., 1000.)), cx);
                assert_eq!(waterfall.extent(), (500., 1000.));
                let (start, size) = span_placement(&waterfall.items[0].children[0], 500., 1000.);
                assert!((start - 0.2).abs() < 1e-10);
                assert!((size - 0.6).abs() < 1e-10);
                for (end, second_tick) in [(1000., 500.), (100., 50.)] {
                    waterfall.set_range(Some((0., end)), cx);
                    let (start, end) = waterfall.extent();
                    let times: Vec<_> = axis_ticks(start, end, 3)
                        .into_iter()
                        .map(|(time, _)| time)
                        .collect();
                    assert_eq!(times, [0., second_tick]);
                }
            });
        });
    }

    #[gpui::test]
    fn entering_waterfall_prefers_a_visible_selection(app: &mut TestAppContext) {
        let (view, cx) = app.add_window_view(|_, cx| {
            Waterfall::new(
                "Timeline",
                vec![
                    WaterfallItem::new("a", "First", 0., 1.),
                    WaterfallItem::new("b", "Second", 2., 3.),
                ],
                cx,
            )
        });
        view.update(cx, |v, cx| v.select(Some("b".into()), cx));
        cx.focus(&view);
        cx.simulate_keystrokes("enter");
        assert_eq!(
            view.read_with(cx, |v, _| v.selection().cloned()).as_deref(),
            Some("b")
        );
    }

    #[gpui::test]
    fn waterfall_restores_keyboard_highlight_to_visible_ancestor(app: &mut TestAppContext) {
        let items = || {
            let mut parent = WaterfallItem::new("parent", "Parent", 0., 10.);
            let mut child = WaterfallItem::new("child", "Child", 1., 8.);
            child
                .children
                .push(WaterfallItem::new("leaf", "Leaf", 2., 6.));
            parent.children.push(child);
            vec![parent, WaterfallItem::new("other", "Other", 3., 17.)]
        };
        let (view, cx) = app.add_window_view(|_, cx| Waterfall::new("Timeline", items(), cx));
        cx.update(|window, app| view.read(app).focus_handle(app).focus(window, app));
        view.update(cx, |view, cx| view.expand_all(cx));
        cx.simulate_keystrokes("end up enter");
        view.update(cx, |view, cx| {
            assert_eq!(view.extent(), (0., 20.));
            assert_eq!(view.selection().map(|key| key.as_ref()), Some("leaf"));
            view.set_expanded("parent".into(), false, cx);
            assert_eq!(view.highlighted.as_deref(), Some("parent"));
            assert_eq!(view.selection().map(|key| key.as_ref()), Some("leaf"));
        });
        cx.update(|window, app| {
            assert!(view.read(app).row_focus["parent"][0].is_focused(window));
        });
        cx.simulate_keystrokes("right down down enter");
        view.update(cx, |view, cx| {
            assert_eq!(view.highlighted.as_deref(), Some("leaf"));
            let mut replacement = items();
            replacement[0].children[0].children.clear();
            view.set_items(replacement, cx);
            assert_eq!(view.highlighted.as_deref(), Some("child"));
            assert_eq!(view.selection(), None);
        });
    }

    #[gpui::test]
    fn waterfall_controller_expands_nested_branches_and_selects_hidden_rows(
        app: &mut TestAppContext,
    ) {
        let (view, cx) = app.add_window_view(|_, cx| {
            let mut parent = WaterfallItem::new("parent", "Parent", 0., 10.);
            let mut child = WaterfallItem::new("child", "Child", 1., 8.);
            child
                .children
                .push(WaterfallItem::new("leaf", "Leaf", 2., 6.));
            parent.children.push(child);
            Waterfall::new("Timeline", vec![parent], cx)
        });
        view.update(cx, |view, cx| {
            view.expand_all(cx);
            assert_eq!(view.rows().len(), 3);
            view.set_expanded("child".into(), false, cx);
            assert_eq!(view.rows().len(), 2);
            view.set_expanded("leaf".into(), false, cx);
            assert_eq!(view.expanded.len(), 1);
            view.select(Some("leaf".into()), cx);
            assert_eq!(view.selection().map(|key| key.as_ref()), Some("leaf"));
        });
    }

    #[gpui::test]
    fn waterfall_focus_tracks_cells_and_selection(app: &mut TestAppContext) {
        let (view, cx) = app.add_window_view(|_, cx| {
            let mut build = WaterfallItem::new("build", "Build", 0., 900.);
            build
                .children
                .push(WaterfallItem::new("test", "Test", 0., 300.));
            Waterfall::new("Trace", vec![build], cx)
        });
        cx.focus(&view);
        cx.simulate_keystrokes("right right end down enter");
        cx.update(|window, app| {
            let waterfall = view.read(app);
            assert!(waterfall.row_focus["test"][2].is_focused(window));
            assert_eq!(waterfall.selection().map(AsRef::as_ref), Some("test"));
        });
        cx.simulate_keystrokes("home up left left");
        cx.update(|window, app| {
            let waterfall = view.read(app);
            assert!(waterfall.row_focus["build"][0].is_focused(window));
            assert!(waterfall.expanded.is_empty());
        });
    }

    #[gpui::test]
    fn waterfall_agent_inspects_hidden_spans_and_accepts_keys_or_labels(app: &mut TestAppContext) {
        let view = app.new(|cx| {
            let mut page = WaterfallItem::new("page", "Page", 0., 10.);
            let mut js = WaterfallItem::new("js", "JavaScript", 1., 8.);
            js.children
                .push(WaterfallItem::new("api", "API call", 2., 3.));
            page.children.push(js);
            Waterfall::new("Trace", vec![page], cx)
        });
        view.update(app, |view, cx| {
            assert_eq!(view.inspect().items, ["Page", "JavaScript", "API call"]);
            view.apply("expandAll", &[], cx).unwrap();
            assert_eq!(view.inspect().properties["expanded"], json!(["page", "js"]));
            view.apply("collapse", &[json!("JavaScript")], cx).unwrap();
            assert_eq!(view.inspect().properties["expanded"], json!(["page"]));
            assert!(view.apply("collapse", &[json!("api")], cx).is_err());
            view.apply("setValue", &[json!("API call")], cx).unwrap();
            assert_eq!(view.inspect().value, "api");
            view.apply("setValue", &[Value::Null], cx).unwrap();
            view.apply("setValue", &[json!("api")], cx).unwrap();
            assert_eq!(view.inspect().value, "api");
            view.apply("setExpanded", &[json!(["JavaScript"])], cx)
                .unwrap();
            assert_eq!(view.inspect().properties["expanded"], json!(["js"]));
            view.apply("collapseAll", &[], cx).unwrap();
            view.items
                .push(WaterfallItem::new("api2", "API call", 3., 1.));
            assert!(view.apply("setValue", &[json!("API call")], cx).is_err());
            view.apply("setValue", &[json!("api2")], cx).unwrap();
            assert_eq!(view.inspect().value, "api2");
            assert_eq!(view.inspect().properties["expanded"], json!([]));
        });
    }

    #[gpui::test]
    fn waterfall_selects_collapsed_span_by_label_and_rejects_unknown_span(
        app: &mut TestAppContext,
    ) {
        let (view, cx) = app.add_window_view(|_, cx| {
            let mut build = WaterfallItem::new("build", "Build", 0., 900.);
            build
                .children
                .push(WaterfallItem::new("test", "Test", 0., 300.));
            let mut waterfall = Waterfall::new("Trace", vec![build], cx);
            waterfall.select(Some("build".into()), cx);
            waterfall
        });
        view.update(cx, |waterfall, cx| {
            assert!(!waterfall.select_span("nope", cx));
            waterfall.set_expanded("nope".into(), true, cx);
            assert_eq!(waterfall.selection().map(AsRef::as_ref), Some("build"));
            assert!(waterfall.expanded.is_empty());
            assert!(waterfall.select_span("Test", cx));
            assert_eq!(waterfall.selection().map(AsRef::as_ref), Some("test"));
            assert!(waterfall.expanded.is_empty());
        });
    }

    #[gpui::test]
    fn waterfall_renders_default_and_custom_bar_labels(app: &mut TestAppContext) {
        let (view, cx) = app.add_window_view(|_, cx| {
            let item = WaterfallItem::new("api", "GET /api/user", 600., 300.);
            Waterfall::new("Trace", vec![item], cx)
        });
        cx.simulate_accessibility_activation();
        let tree = |cx: &mut gpui::VisualTestContext| {
            cx.update(|window, app| {
                window.draw(app).clear(app);
                window.debug_a11y_tree_json().unwrap()
            })
        };
        assert!(tree(cx).contains("Starts at 600 ms, lasts 300 ms"));
        view.update(cx, |waterfall, cx| {
            waterfall.set_bar_label(
                |item, start, duration| format!("{} {start} {duration}", item.label),
                cx,
            );
        });
        assert!(tree(cx).contains("GET /api/user 600 ms 300 ms"));
        view.update(cx, |waterfall, cx| {
            waterfall.set_time_formatter(|time| format!("{time}ms"), cx);
        });
        assert!(tree(cx).contains("GET /api/user 600ms 300ms"));
    }
}
