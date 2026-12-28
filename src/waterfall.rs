//! Trace data from upstream `components/waterfall/waterfall.ts`.
//!
//! Use `visible_waterfall_rows(&items, &expanded)` to render open branches.
//! Visible rows borrow their original Rust data.

use gpui::SharedString;
use std::collections::HashSet;

/// A timed span and the spans started underneath it.
#[derive(Clone, Debug, PartialEq)]
pub struct WaterfallDataItem {
    /// Unique value within the trace.
    pub value: SharedString,
    /// Row label and typeahead text.
    pub label: SharedString,
    /// Start time in milliseconds.
    pub start: f64,
    /// Duration in milliseconds.
    pub duration: f64,
    /// Nested spans.
    pub children: Option<Vec<Self>>,
}

/// The root spans of a trace.
pub type WaterfallData = Vec<WaterfallDataItem>;

/// A visible span in the flattened trace.
#[derive(Clone, Debug, PartialEq)]
pub struct WaterfallDataRow<'a> {
    /// The original span.
    pub item: &'a WaterfallDataItem,
    /// Parent value, absent for a root span.
    pub parent: Option<&'a SharedString>,
    /// One-based nesting depth.
    pub level: usize,
    /// Zero-based visible position.
    pub index: usize,
}

/// Lists each visible span in depth-first order.
#[must_use]
#[doc(alias = "visibleWaterfallRows")]
pub fn visible_waterfall_rows<'a>(
    items: &'a [WaterfallDataItem],
    expanded: &[SharedString],
) -> Vec<WaterfallDataRow<'a>> {
    fn visit<'a>(
        items: &'a [WaterfallDataItem],
        parent: Option<&'a SharedString>,
        level: usize,
        expanded: &HashSet<&SharedString>,
        rows: &mut Vec<WaterfallDataRow<'a>>,
    ) {
        for item in items {
            rows.push(WaterfallDataRow {
                item,
                parent,
                level,
                index: rows.len(),
            });
            if expanded.contains(&item.value)
                && let Some(children) = &item.children
            {
                visit(children, Some(&item.value), level + 1, expanded, rows);
            }
        }
    }
    let mut rows = Vec::new();
    visit(items, None, 1, &expanded.iter().collect(), &mut rows);
    rows
}

/// A labeled position on the time axis.
#[derive(Clone, Debug, PartialEq)]
pub struct WaterfallTickData {
    /// Time in milliseconds.
    pub time: f64,
    /// Formatted time.
    pub label: String,
    /// Position as a percentage.
    pub position: f64,
}

use crate::{
    kernel::{
        Attrs, Change, ChangeDetails, ChangeOptions, ChangeReason, Controller, EventDetails,
        Focusable, InputEvent, PartContext, Primitive, PrimitiveContext, Scope, SlotDefinition,
        create_change, create_controller,
    },
    number::{NumberFormat, NumberFormatOptions, NumberStyle, format_number},
    parts::{Mount, PartElement, PartSpec, Root, RootPart},
};
use gpui::{AnyElement, App, Window, accesskit::Role};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::{Rc, Weak},
};
use web_time::Instant;

/// Why a span was expanded or collapsed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaterfallExpandedChangeReason {
    /// The row's indicator was pressed.
    #[doc(alias = "trigger-press")]
    TriggerPress,
    /// The keyboard moved through the trace.
    #[doc(alias = "list-navigation")]
    ListNavigation,
    /// The caller requested the change.
    #[doc(alias = "imperative")]
    Imperative,
}

/// Why span selection changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaterfallValueChangeReason {
    /// The row was pressed.
    #[doc(alias = "item-press")]
    ItemPress,
    /// The caller requested selection.
    #[doc(alias = "imperative")]
    Imperative,
}

/// Overrides for an imperative write.
pub type WaterfallChangeOptions<R> = ChangeOptions<R>;
type How<R> = EventDetails<R, InputEvent>;
type Listener<T, R> = Rc<dyn Fn(&T, &mut ChangeDetails<R, InputEvent>, &mut Window, &mut App)>;
type Highlight =
    Rc<dyn Fn(&SharedString, crate::lists::ListHighlightDetails, &mut Window, &mut App)>;
type Formatter = Rc<dyn Fn(f64) -> String>;
type Label = Rc<dyn Fn(&WaterfallDataItem, &WaterfallBarLabelDetails) -> SharedString>;

/// Formatted times for a span bar's accessible label.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaterfallBarLabelDetails {
    /// Formatted start.
    pub start: String,
    /// Formatted duration.
    pub duration: String,
}

/// Root options of a waterfall.
#[derive(Clone, Default)]
pub struct WaterfallOptions {
    /// Spans and their children.
    pub items: WaterfallData,
    /// Visible time range in milliseconds.
    pub range: Option<[f64; 2]>,
    /// Controlled selected span, which may be absent.
    pub value: Option<Option<SharedString>>,
    /// Initially selected span.
    #[doc(alias = "defaultValue")]
    pub default_value: Option<SharedString>,
    /// Receives a cancelable selection proposal.
    #[doc(alias = "onValueChange")]
    pub on_value_change: Option<Listener<Option<SharedString>, WaterfallValueChangeReason>>,
    /// Controlled expanded spans.
    pub expanded: Option<Vec<SharedString>>,
    /// Initially expanded spans.
    #[doc(alias = "defaultExpanded")]
    pub default_expanded: Vec<SharedString>,
    /// Receives a cancelable expansion proposal.
    #[doc(alias = "onExpandedChange")]
    pub on_expanded_change: Option<Listener<Vec<SharedString>, WaterfallExpandedChangeReason>>,
    /// Reports the visible index so a virtualized row can scroll into view.
    #[doc(alias = "onHighlight")]
    pub on_highlight: Option<Highlight>,
    /// Formats time in milliseconds.
    pub format: Option<Formatter>,
    /// Language tag for time formatting.
    pub locale: Option<SharedString>,
    /// Supplies the accessible label of a span's bar.
    #[doc(alias = "getBarLabel")]
    pub get_bar_label: Option<Label>,
    /// An external waterfall controller.
    pub controller: Option<WaterfallController>,
    /// Mirrors horizontal keyboard navigation for right-to-left reading order.
    pub rtl: bool,
    /// Number of rows advanced by a page key in an app-owned scrolling view.
    /// Defaults to ten when the app does not specify its measured viewport.
    pub page_size: Option<usize>,
    /// Enables diagnostics.
    pub debug: bool,
}

impl std::fmt::Debug for WaterfallOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WaterfallOptions")
            .field("items", &self.items)
            .field("range", &self.range)
            .field("value", &self.value)
            .field("expanded", &self.expanded)
            .finish_non_exhaustive()
    }
}

/// Root state of a waterfall.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WaterfallState {
    /// Visible time bounds.
    pub range: [f64; 2],
}

/// Identifies the span shown by a row.
#[derive(Clone, Debug, Default)]
pub struct WaterfallRowProps {
    /// Span key.
    pub value: SharedString,
}

/// Props of a row subpart supplied by context.
pub type WaterfallRowPartProps = ();

/// State of a span row.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WaterfallRowState {
    /// Nesting depth, one for root spans.
    pub level: usize,
    /// Whether the span has children.
    pub branch: bool,
    /// Whether the child rows are visible.
    pub expanded: bool,
    /// Whether this span is selected.
    pub selected: bool,
    /// Bar start as a percentage of the visible range.
    pub start: f64,
    /// Bar width as a percentage of the visible range.
    pub size: f64,
}

/// Axis configuration.
#[derive(Clone, Debug)]
pub struct WaterfallAxisProps {
    /// Maximum number of displayed tick labels.
    #[doc(alias = "maxTicks")]
    pub max_ticks: usize,
}

impl Default for WaterfallAxisProps {
    fn default() -> Self {
        Self { max_ticks: 6 }
    }
}

/// State of the axis.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WaterfallAxisState {
    /// The computed axis ticks.
    pub ticks: Vec<WaterfallTickData>,
}

/// The time represented by a mark or tick.
#[derive(Clone, Debug, Default)]
pub struct WaterfallTimeProps {
    /// Milliseconds from the trace origin.
    pub time: f64,
}

/// Render data for a mark or tick.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WaterfallTimeState {
    /// Milliseconds from the trace origin.
    pub time: f64,
    /// Formatted label.
    pub label: String,
    /// Percentage of the visible axis.
    pub position: f64,
    /// Whether the time falls outside the displayed range.
    pub outside: bool,
}

/// Trace selection and expansion stored by the primitive.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WaterfallStore {
    value: Option<SharedString>,
    expanded: Vec<SharedString>,
}

#[derive(Debug)]
struct PendingFocus {
    key: SharedString,
    column: usize,
    previous: Option<gpui::FocusHandle>,
}

type Cells = HashMap<SharedString, Vec<Weak<crate::kernel::PartHandle>>>;

/// The primitive's API.
#[derive(Debug)]
pub struct WaterfallApi {
    context: PrimitiveContext<Self>,
    value: Change<WaterfallStore, (), Option<SharedString>>,
    expanded: Change<WaterfallStore, (), Vec<SharedString>>,
    cells: RefCell<Cells>,
    stop: RefCell<Option<(SharedString, usize)>>,
    pending_focus: RefCell<Option<PendingFocus>>,
    stop_path: RefCell<Vec<SharedString>>,
    known_selection: RefCell<Option<SharedString>>,
    typeahead: RefCell<crate::text::Typeahead>,
    started: Instant,
    window: Cell<Option<gpui::AnyWindowHandle>>,
}

/// Primitive entry point for Waterfall.
pub type WaterfallPrimitive = WaterfallApi;

impl Primitive for WaterfallApi {
    const NAME: &'static str = "waterfall";
    type Options = WaterfallOptions;
    type State = WaterfallStore;
    type Key = ();

    fn controller(options: &Self::Options) -> Option<Controller<Self>> {
        options
            .controller
            .as_ref()
            .map(|controller| controller.0.clone())
    }

    fn options() -> crate::kernel::PropSchema {
        Self::options()
    }

    fn controlled(o: &Self::Options, mut visit: impl FnMut(&'static str, bool, bool)) {
        visit("value", o.value.is_some(), o.default_value.is_some());
        visit(
            "expanded",
            o.expanded.is_some(),
            !o.default_expanded.is_empty(),
        );
    }

    fn state(options: &Self::Options) -> WaterfallStore {
        WaterfallStore {
            value: options
                .value
                .clone()
                .unwrap_or_else(|| options.default_value.clone()),
            expanded: options
                .expanded
                .clone()
                .unwrap_or_else(|| options.default_expanded.clone()),
        }
    }

    fn setup(context: &PrimitiveContext<Self>) -> Self {
        let api = Self {
            context: context.clone(),
            cells: RefCell::default(),
            stop: RefCell::default(),
            pending_focus: RefCell::default(),
            stop_path: RefCell::default(),
            known_selection: RefCell::default(),
            typeahead: RefCell::default(),
            started: Instant::now(),
            window: Cell::default(),
            value: create_change(
                context.store().clone(),
                (),
                |s| &s.value,
                |s, v| s.value = v,
            ),
            expanded: create_change(
                context.store().clone(),
                (),
                |s| &s.expanded,
                |s, v| s.expanded = v,
            ),
        };
        api.sync(&context.options(), context);
        api
    }

    fn sync(&self, _: &Self::Options, context: &PrimitiveContext<Self>) {
        let options = context.options();
        self.value.sync(options.value.clone());
        self.expanded.sync(options.expanded.clone());
        let value = self.get_value();
        let known = value.filter(|key| span_at(&options.items, key, 1).is_some());
        let previous = self.known_selection.replace(known);
        if options.value.is_none()
            && previous.is_some()
            && previous == self.get_value()
            && self.known_selection.borrow().is_none()
        {
            self.context
                .store()
                .update(vec![()], false, |store| store.value = None);
        }
    }

    fn slots() -> crate::kernel::SlotFactory<Self> {
        Self::slots()
    }
}

fn walk(items: &[WaterfallDataItem], visit: &mut impl FnMut(&WaterfallDataItem)) {
    for item in items {
        visit(item);
        if let Some(children) = &item.children {
            walk(children, visit);
        }
    }
}

fn span_range(items: &[WaterfallDataItem]) -> [f64; 2] {
    let mut range = [f64::INFINITY, f64::NEG_INFINITY];
    walk(items, &mut |item| {
        range[0] = range[0].min(item.start);
        range[1] = range[1].max(item.start + item.duration.max(0.0));
    });
    if range[0].is_finite() {
        range
    } else {
        [0.0, 0.0]
    }
}

fn percent_at(time: f64, [start, end]: [f64; 2]) -> f64 {
    if end > start {
        (((time.clamp(start, end) - start) / (end - start)) * 1_000_000.0).round() / 10_000.0
    } else {
        0.0
    }
}

fn tick_step(span: f64, max: usize) -> f64 {
    let rough = span / (max as f64 + 1.0);
    let power = 10.0_f64.powf(rough.log10().floor());
    [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|factor| factor * power)
        .find(|step| *step >= rough)
        .unwrap_or(10.0 * power)
}

fn tick_times([start, end]: [f64; 2], max: usize) -> Vec<f64> {
    if end <= start || max < 1 {
        return vec![start];
    }
    let step = tick_step(end - start, max);
    if step <= 0.0 || !step.is_finite() {
        return vec![start];
    }
    let first = (start / step).ceil() * step;
    let precision = 10.0_f64.powf((-step.log10().floor()).max(0.0));
    let mut times = Vec::new();
    for index in 0..max {
        let time = first + index as f64 * step;
        if time > end - step + step * 1e-9 {
            break;
        }
        times.push((time * precision).round() / precision);
    }
    if times.is_empty() && first <= end {
        times.push(first);
    }
    times
}

fn format_time(options: &WaterfallOptions, time: f64, scale: f64, step: f64) -> String {
    if let Some(format) = &options.format {
        return format(time);
    }
    let (unit, ms, digits) = match scale.abs() {
        size if size < 1_000.0 => ("ms", 1.0, usize::from(time.abs() < 10.0)),
        size if size < 60_000.0 => ("sec", 1_000.0, 2),
        _ => ("min", 60_000.0, 1),
    };
    let step_digits = if step > 0.0 {
        (-(step / ms).log10() - 1e-9).ceil().clamp(0.0, 6.0) as usize
    } else {
        0
    };
    let format = NumberFormatOptions {
        style: NumberStyle::Unit(unit.into()),
        maximum_fraction_digits: Some(digits.max(step_digits)),
        ..Default::default()
    };
    format_number(
        Some(time / ms),
        options.locale.as_deref(),
        Some(NumberFormat::Options(&format)),
    )
}

fn span_at<'a>(
    items: &'a [WaterfallDataItem],
    value: &SharedString,
    level: usize,
) -> Option<(&'a WaterfallDataItem, usize)> {
    for item in items {
        if &item.value == value {
            return Some((item, level));
        }
        if let Some(children) = &item.children
            && let Some(found) = span_at(children, value, level + 1)
        {
            return Some(found);
        }
    }
    None
}

impl WaterfallApi {
    /// Opens a branch and preserves other expanded branches.
    pub fn expand(
        &self,
        key: SharedString,
        how: How<WaterfallExpandedChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        if !self.is_branch(&key) {
            return false;
        }
        self.set_branch(key, true, how, window, cx)
    }

    /// Closes a branch.
    pub fn collapse(
        &self,
        key: SharedString,
        how: How<WaterfallExpandedChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.set_branch(key, false, how, window, cx)
    }

    /// Switches a branch's expansion state.
    pub fn toggle(
        &self,
        key: SharedString,
        how: How<WaterfallExpandedChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        if self.is_expanded(&key) {
            self.collapse(key, how, window, cx)
        } else {
            self.expand(key, how, window, cx)
        }
    }

    /// Opens every branch.
    #[doc(alias = "expandAll")]
    pub fn expand_all(
        &self,
        how: How<WaterfallExpandedChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let branches = self.branches();
        self.set_expanded(branches, how, window, cx)
    }

    /// Closes every branch.
    #[doc(alias = "collapseAll")]
    pub fn collapse_all(
        &self,
        how: How<WaterfallExpandedChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.set_expanded(Vec::new(), how, window, cx)
    }

    /// Opens a span's ancestors and focuses the row when mounted.
    pub fn reveal(&self, key: &SharedString, window: &mut Window, cx: &mut App) {
        if span_at(&self.context.options().items, key, 1).is_none() {
            return;
        }
        let mut expanded = self.get_expanded();
        for ancestor in self.ancestors(key) {
            if !expanded.contains(&ancestor) {
                expanded.push(ancestor);
            }
        }
        if expanded != self.get_expanded()
            && !self.set_expanded(
                expanded,
                interaction(
                    ChangeOptions::default(),
                    WaterfallExpandedChangeReason::Imperative,
                ),
                window,
                cx,
            )
        {
            return;
        }
        self.move_to(key, 0, None, window, cx);
    }

    fn is_branch(&self, key: &SharedString) -> bool {
        self.row_state(key).branch
    }
    fn ancestors(&self, key: &SharedString) -> Vec<SharedString> {
        fn visit(
            items: &[WaterfallDataItem],
            key: &SharedString,
            path: &mut Vec<SharedString>,
        ) -> bool {
            for item in items {
                if &item.value == key {
                    return true;
                }
                if let Some(children) = &item.children {
                    path.push(item.value.clone());
                    if visit(children, key, path) {
                        return true;
                    }
                    path.pop();
                }
            }
            false
        }
        let mut path = Vec::new();
        visit(&self.context.options().items, key, &mut path);
        path
    }
    fn branches(&self) -> Vec<SharedString> {
        let mut branches = Vec::new();
        walk(&self.context.options().items, &mut |item| {
            if item
                .children
                .as_ref()
                .is_some_and(|children| !children.is_empty())
            {
                branches.push(item.value.clone());
            }
        });
        branches
    }

    /// All native waterfall slots.
    #[must_use]
    pub fn slots() -> crate::kernel::SlotFactory<Self> {
        crate::kernel::SlotFactory::default()
            .slot(WaterfallPart::slot())
            .slot(WaterfallRowPart::slot())
            .slot(WaterfallRowHeaderPart::slot())
            .slot(WaterfallCellPart::slot())
            .slot(WaterfallIndicatorPart::slot())
            .slot(WaterfallBarPart::slot())
            .slot(WaterfallAxisPart::slot())
            .slot(WaterfallMarkPart::slot())
            .slot(WaterfallTickPart::slot())
            .slot(WaterfallHeaderRowPart::slot())
            .slot(WaterfallColumnHeaderPart::slot())
    }

    /// The visible span keys in keyboard navigation order.
    #[must_use]
    pub fn roving(&self) -> Vec<SharedString> {
        visible_waterfall_rows(&self.context.options().items, &self.get_expanded())
            .into_iter()
            .map(|row| row.item.value.clone())
            .collect()
    }

    /// The native option schema.
    #[must_use]
    pub fn options() -> crate::kernel::PropSchema {
        use crate::kernel::PropKind::{Boolean, Callback, String, Value};
        crate::kernel::PropSchema::default()
            .with("items", Value)
            .with("range", Value)
            .with("value", String)
            .with("defaultValue", String)
            .with("onValueChange", Callback)
            .with("expanded", Value)
            .with("defaultExpanded", Value)
            .with("onExpandedChange", Callback)
            .with("onHighlight", Callback)
            .with("format", Value)
            .with("locale", String)
            .with("getBarLabel", Callback)
            .with("controller", Value)
            .with("debug", Boolean)
    }

    /// Identity of this waterfall.
    #[must_use]
    pub fn id(&self) -> &SharedString {
        self.context.id()
    }

    fn range(&self) -> [f64; 2] {
        let options = self.context.options();
        options.range.unwrap_or_else(|| span_range(&options.items))
    }

    fn time_state(&self, time: f64) -> WaterfallTimeState {
        let [start, end] = self.range();
        WaterfallTimeState {
            time,
            position: percent_at(time, [start, end]),
            label: format_time(
                &self.context.options(),
                time,
                start.abs().max(end.abs()),
                0.0,
            ),
            outside: time < start || time > end,
        }
    }

    fn ticks(&self, max: usize) -> Vec<WaterfallTickData> {
        let range = self.range();
        let options = self.context.options();
        let step = tick_step(range[1] - range[0], max);
        let scale = range[0].abs().max(range[1].abs());
        tick_times(range, max)
            .into_iter()
            .map(|time| WaterfallTickData {
                time,
                label: format_time(&options, time, scale, step),
                position: percent_at(time, range),
            })
            .collect()
    }

    fn sibling_position(&self, key: &SharedString) -> Option<(usize, usize)> {
        fn find(items: &[WaterfallDataItem], key: &SharedString) -> Option<(usize, usize)> {
            for (index, item) in items.iter().enumerate() {
                if &item.value == key {
                    return Some((index + 1, items.len()));
                }
                if let Some(position) = item
                    .children
                    .as_deref()
                    .and_then(|children| find(children, key))
                {
                    return Some(position);
                }
            }
            None
        }
        find(&self.context.options().items, key)
    }

    fn row_state(&self, key: &SharedString) -> WaterfallRowState {
        let options = self.context.options();
        let span = span_at(&options.items, key, 1);
        let range = self.range();
        let (start, size) = span.map_or((0.0, 0.0), |(item, _)| {
            let start = percent_at(item.start, range);
            let end = percent_at(item.start + item.duration.max(0.0), range);
            (start, ((end - start) * 10_000.0).round() / 10_000.0)
        });
        WaterfallRowState {
            start,
            size,
            level: span.map_or(1, |(_, level)| level),
            branch: span.is_some_and(|(item, _)| {
                item.children
                    .as_ref()
                    .is_some_and(|children| !children.is_empty())
            }),
            expanded: self.is_expanded(key),
            selected: self.value.get().as_ref() == Some(key),
        }
    }

    /// Returns the selected span.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> Option<SharedString> {
        self.value.get()
    }
    /// Returns the expanded span values.
    #[must_use]
    #[doc(alias = "getExpanded")]
    pub fn get_expanded(&self) -> Vec<SharedString> {
        self.expanded.get()
    }
    /// Whether a span is expanded.
    #[must_use]
    #[doc(alias = "isExpanded")]
    pub fn is_expanded(&self, key: &SharedString) -> bool {
        self.get_expanded().contains(key)
    }

    /// Proposes selecting a span.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        value: Option<SharedString>,
        how: How<WaterfallValueChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let options = self.context.options();
        let known = value
            .clone()
            .filter(|key| span_at(&options.items, key, 1).is_some());
        let accepted = self.value.request(value, how, |value, details| {
            if let Some(callback) = &options.on_value_change {
                callback(value, details, window, cx);
            }
        });
        if accepted {
            if options.value.is_none() {
                self.known_selection.replace(known);
            }
            self.context.notify(cx);
        }
        accepted
    }

    /// Proposes changing which spans are expanded.
    #[doc(alias = "setExpanded")]
    pub fn set_expanded(
        &self,
        mut value: Vec<SharedString>,
        how: How<WaterfallExpandedChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let mut seen = HashSet::new();
        value.retain(|key| seen.insert(key.clone()));
        let original = self.get_expanded();
        let options = self.context.options();
        let accepted = self.expanded.request(value, how, |value, details| {
            if let Some(callback) = &options.on_expanded_change {
                callback(value, details, window, cx);
            }
        });
        if accepted {
            if self.get_expanded() != original {
                self.repair_collapsed_focus(window, cx);
            }
            self.context.notify(cx);
        }
        accepted
    }

    fn set_branch(
        &self,
        key: SharedString,
        open: bool,
        how: How<WaterfallExpandedChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let mut next = self.expanded.get();
        if open && !next.contains(&key) {
            next.push(key);
        } else if !open {
            next.retain(|value| *value != key);
        }
        self.set_expanded(next, how, window, cx)
    }

    fn cells(&self, key: &SharedString) -> Vec<Rc<crate::kernel::PartHandle>> {
        let mut cells: Vec<_> = self
            .cells
            .borrow()
            .get(key)
            .into_iter()
            .flatten()
            .filter_map(Weak::upgrade)
            .filter(|part| part.is_connected())
            .collect();
        crate::kernel::in_document_order(&mut cells);
        cells
    }

    fn initial_stop(&self) -> Option<(SharedString, usize)> {
        let rows = self.roving();
        self.stop
            .borrow()
            .as_ref()
            .filter(|(key, _)| rows.contains(key))
            .cloned()
            .or_else(|| {
                self.get_value()
                    .filter(|key| rows.contains(key))
                    .map(|key| (key, 0))
            })
            .or_else(|| rows.first().map(|key| (key.clone(), 0)))
    }

    fn repair_collapsed_focus(&self, window: &mut Window, cx: &mut App) {
        let parts = self.context.parts();
        let Some(focused) = parts
            .all("row")
            .into_iter()
            .find(|row| row.focus().contains_focused(window, cx))
        else {
            return;
        };
        let visible = self.roving();
        if !visible.contains(focused.key()) {
            let mut ancestors = self.ancestors(focused.key());
            if ancestors.is_empty()
                && self
                    .stop
                    .borrow()
                    .as_ref()
                    .is_some_and(|(key, _)| key == focused.key())
            {
                ancestors.clone_from(&self.stop_path.borrow());
            }
            if let Some(target) = ancestors
                .into_iter()
                .rev()
                .find(|key| visible.contains(key))
                .or_else(|| visible.first().cloned())
            {
                self.move_to(&target, 0, None, window, cx);
            }
        }
    }

    fn move_to(
        &self,
        key: &SharedString,
        column: usize,
        event: Option<InputEvent>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(callback) = &self.context.options().on_highlight {
            let index = self.roving().iter().position(|row| row == key);
            callback(
                key,
                crate::lists::ListHighlightDetails { index, event },
                window,
                cx,
            );
        }
        if self
            .context
            .parts()
            .get("row", key)
            .is_some_and(|row| row.focus().is_rendered(window))
        {
            self.pending_focus.take();
            self.focus_row_cell(key, column, window, cx);
        } else {
            self.pending_focus.replace(Some(PendingFocus {
                key: key.clone(),
                column,
                previous: window.focused(cx),
            }));
        }
    }

    fn focus_row_cell(&self, key: &SharedString, column: usize, window: &mut Window, cx: &mut App) {
        let Some(row) = self.context.parts().get("row", key) else {
            return;
        };
        let cells = self.cells(key);
        let column = column.min(cells.len());
        let target = column
            .checked_sub(1)
            .and_then(|column| cells.get(column))
            .unwrap_or(&row);
        target.focus().focus(window, cx);
        self.stop.replace(Some((key.clone(), column)));
        self.stop_path.replace(self.ancestors(key));
        self.context.notify(cx);
    }

    /// Moves native focus to a span's mounted row or the current tab stop.
    pub fn focus(&self, value: Option<&str>, window: &mut Window, cx: &mut App) {
        let target = value
            .map(|key| (SharedString::from(key.to_owned()), 0))
            .or_else(|| self.initial_stop());
        if let Some((key, column)) = target {
            self.focus_row_cell(&key, column, window, cx);
        }
    }

    fn navigate(
        &self,
        key: &SharedString,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut App,
    ) {
        let modifiers = event.keystroke.modifiers;
        if modifiers.alt || window.default_prevented() {
            return;
        }
        let command = modifiers.control || modifiers.platform;
        let Some(row) = self.context.parts().get("row", key) else {
            return;
        };
        let Some(focused) = window.focused(cx) else {
            return;
        };
        let cells = self.cells(key);
        let column = if row.focus() == &focused {
            0
        } else if let Some(index) = cells.iter().position(|cell| cell.focus() == &focused) {
            index + 1
        } else {
            return;
        };
        let options = self.context.options();
        let rows = visible_waterfall_rows(&options.items, &self.expanded.get());
        let Some(index) = rows.iter().position(|row| row.item.value == *key) else {
            return;
        };
        let last = rows.len() - 1;
        let state = self.row_state(key);
        let input = Some(InputEvent::Key(event.clone()));
        let how = EventDetails {
            reason: WaterfallExpandedChangeReason::ListNavigation,
            event: input.clone(),
            source: crate::kernel::ChangeSource::Keyboard,
        };
        let options = self.context.options();
        let page_size = options.page_size.unwrap_or(10).max(1);
        let stroke = match (options.rtl, event.keystroke.key.as_str()) {
            (true, "left") => "right",
            (true, "right") => "left",
            (_, key) => key,
        };
        let target = match stroke {
            "home" if column > 0 && !command => Some((index, 1)),
            "end" if column > 0 && !command => Some((index, cells.len())),
            "home" => Some((0, column)),
            "end" => Some((last, column)),
            "up" if !command => Some((index.saturating_sub(1), column)),
            "down" if !command => Some(((index + 1).min(last), column)),
            "pageup" => Some((index.saturating_sub(page_size), column)),
            "pagedown" => Some((index.saturating_add(page_size).min(last), column)),
            "right" if !command => {
                if column == 0 && state.branch && !state.expanded {
                    self.set_branch(key.clone(), true, how, window, cx);
                    None
                } else {
                    Some((index, (column + 1).min(cells.len())))
                }
            }
            "left" if !command && column > 0 => Some((index, column - 1)),
            "left" if !command && state.expanded => {
                self.set_branch(key.clone(), false, how, window, cx);
                None
            }
            "left" if !command => rows[index]
                .parent
                .and_then(|parent| rows.iter().position(|row| &row.item.value == parent))
                .map(|index| (index, 0)),
            "enter" | "space"
                if !command
                    && (stroke != "space"
                        || !self.typeahead.borrow().active(self.started.elapsed())) =>
            {
                if !event.is_held {
                    self.set_value(
                        Some(key.clone()),
                        EventDetails {
                            reason: WaterfallValueChangeReason::ItemPress,
                            event: input.clone(),
                            source: crate::kernel::ChangeSource::Keyboard,
                        },
                        window,
                        cx,
                    );
                }
                None
            }
            _ if crate::text::is_typeahead_key(event) => {
                let Some(character) = crate::printable_key(&event.keystroke) else {
                    return;
                };
                let labels: Vec<_> = rows.iter().map(|row| row.item.label.as_ref()).collect();
                let Some(found) = self.typeahead.borrow_mut().search(
                    &labels,
                    Some(index),
                    character,
                    self.started.elapsed(),
                ) else {
                    return;
                };
                Some((found, 0))
            }
            _ => return,
        };
        window.prevent_default();
        cx.stop_propagation();
        if let Some((next, column)) = target {
            if next == index && matches!(stroke, "left" | "right" | "home" | "end") {
                self.focus_row_cell(key, column, window, cx);
            } else {
                self.move_to(&rows[next].item.value, column, input, window, cx);
            }
        }
    }
}

type Part<Props> = PartContext<WaterfallApi, Props>;

/// Implementation of the waterfall root.
#[derive(Debug)]
pub struct WaterfallPart;
impl PartSpec for WaterfallPart {
    type Primitive = WaterfallApi;
    type Props = ();
    type State = WaterfallState;
    fn slot() -> SlotDefinition<WaterfallApi, (), WaterfallState> {
        SlotDefinition::new("root", |_, part: &Part<()>| WaterfallState {
            range: part.instance.range(),
        })
        .role(Role::TreeGrid)
        // Rows handle keydown directly, and cells use navigate_cell.
        .keys(&[])
    }
}
impl RootPart for WaterfallPart {
    fn rendered(
        api: &Rc<crate::kernel::PrimitiveInstance<WaterfallApi>>,
        _: &Scope,
        window: &mut Window,
        cx: &mut App,
    ) {
        api.window.set(Some(window.window_handle()));
        api.repair_collapsed_focus(window, cx);
        if api.pending_focus.borrow().is_some() {
            let weak = Rc::downgrade(api);
            window.defer(cx, move |window, cx| {
                let Some(api) = weak.upgrade() else {
                    return;
                };
                let Some(pending) = api.pending_focus.take() else {
                    return;
                };
                if pending.previous == window.focused(cx) {
                    if api.context.parts().get("row", &pending.key).is_some() {
                        api.focus_row_cell(&pending.key, pending.column, window, cx);
                    } else {
                        api.pending_focus.replace(Some(pending));
                    }
                }
            });
        }
    }
}

/// Unstyled root of a trace overview.
pub type Waterfall = Root<WaterfallPart>;

impl Waterfall {
    /// Creates a new waterfall from options.
    #[track_caller]
    #[must_use]
    pub fn with_options(options: WaterfallOptions) -> Self {
        Self::make(options)
    }
}

/// Implementation of a row.
#[derive(Debug)]
pub struct WaterfallRowPart;
impl PartSpec for WaterfallRowPart {
    type Primitive = WaterfallApi;
    type Props = WaterfallRowProps;
    type State = WaterfallRowState;
    fn provide(part: &Part<WaterfallRowProps>) -> Scope {
        part.around.clone().with(part.props.clone())
    }
    fn place(mount: Mount<Self>, window: &mut Window, cx: &mut App) -> AnyElement {
        use gpui::StatefulInteractiveElement as _;

        let part = mount.context();
        let level = part.instance.row_state(&part.props.value).level;
        mount.style(|row| row.aria_level(level)).build(window, cx)
    }

    fn slot() -> SlotDefinition<WaterfallApi, WaterfallRowProps, WaterfallRowState> {
        SlotDefinition::new("row", |_, part: &Part<WaterfallRowProps>| {
            part.instance.row_state(&part.props.value)
        })
        .key(|props| props.value.clone())
        .role(Role::Row)
        .present(|_, part| {
            let expanded = part.instance.get_expanded();
            part.instance
                .ancestors(&part.props.value)
                .iter()
                .all(|key| expanded.contains(key))
        })
        .attrs(|_, part| {
            let state = part.instance.row_state(&part.props.value);
            let position = part.instance.sibling_position(&part.props.value);
            Attrs {
                selected: part.instance.get_value().map(|_| state.selected),
                expanded: state.branch.then_some(state.expanded),
                position_in_set: position.map(|(index, _)| index),
                size_of_set: position.map(|(_, count)| count),
                ..Attrs::default()
            }
        })
        .focusable(|_, part| {
            if part.instance.initial_stop().as_ref() == Some(&(part.props.value.clone(), 0)) {
                Focusable::Tab
            } else {
                Focusable::Programmatic
            }
        })
        .bind_native(|part, window, cx| {
            let weak = Rc::downgrade(&part.instance);
            let focus = part.handle.focus().clone();
            let key = part.props.value.clone();
            let watch = window.on_focus_in(&focus.clone(), cx, move |window, cx| {
                if focus.is_focused(window)
                    && let Some(api) = weak.upgrade()
                {
                    api.stop.replace(Some((key.clone(), 0)));
                    api.stop_path.replace(api.ancestors(&key));
                    api.context.notify(cx);
                }
            });
            crate::kernel::Subscription::new(move || drop(watch))
        })
        .on_key_down(|part, event, window, cx| {
            part.instance.navigate(&part.props.value, event, window, cx)
        })
        .press(|part, press, window, cx| {
            part.instance.set_value(
                Some(part.props.value.clone()),
                EventDetails {
                    reason: WaterfallValueChangeReason::ItemPress,
                    event: press.event.cloned().map(InputEvent::Click),
                    source: press.source,
                },
                window,
                cx,
            );
        })
    }
}

/// A selectable span row.
pub type WaterfallRow = PartElement<WaterfallRowPart>;

fn parent(part: &Part<()>) -> Option<Rc<WaterfallRowProps>> {
    part.around.find::<WaterfallRowProps>()
}
fn row_state(part: &Part<()>) -> WaterfallRowState {
    parent(part).map_or_else(WaterfallRowState::default, |props| {
        part.instance.row_state(&props.value)
    })
}

fn register_cell(part: &Part<()>) {
    let Some(row) = parent(part) else {
        return;
    };
    let cell = Rc::downgrade(&part.handle);
    let mut groups = part.instance.cells.borrow_mut();
    for (key, group) in groups.iter_mut() {
        if key != &row.value {
            group.retain(|member| !member.ptr_eq(&cell) && member.strong_count() > 0);
        }
    }
    let group = groups.entry(row.value.clone()).or_default();
    group.retain(|member| member.strong_count() > 0);
    if !group.iter().any(|member| member.ptr_eq(&cell)) {
        group.push(cell);
    }
    groups.retain(|_, members| !members.is_empty());
}

fn bind_cell(part: &Part<()>, window: &mut Window, cx: &mut App) -> crate::kernel::Subscription {
    let cell = Rc::downgrade(&part.handle);
    let weak = Rc::downgrade(&part.instance);
    let focus = part.handle.focus().clone();
    let watch = window.on_focus_in(&focus.clone(), cx, move |window, cx| {
        if focus.is_focused(window)
            && let (Some(api), Some(cell)) = (weak.upgrade(), cell.upgrade())
        {
            let key = api.cells.borrow().iter().find_map(|(key, members)| {
                members
                    .iter()
                    .any(|member| member.as_ptr() == Rc::as_ptr(&cell))
                    .then(|| key.clone())
            });
            if let Some(key) = key
                && let Some(column) = api
                    .cells(&key)
                    .iter()
                    .position(|candidate| Rc::ptr_eq(candidate, &cell))
            {
                api.stop.replace(Some((key.clone(), column + 1)));
                api.stop_path.replace(api.ancestors(&key));
                api.context.notify(cx);
            }
        }
    });
    crate::kernel::Subscription::new(move || drop(watch))
}

fn cell_focus(_: &WaterfallStore, part: &Part<()>) -> Focusable {
    if let Some(row) = parent(part)
        && let Some((key, column)) = part.instance.initial_stop()
        && key == row.value
        && column > 0
        && part
            .instance
            .cells(&key)
            .get(column - 1)
            .is_some_and(|cell| Rc::ptr_eq(cell, &part.handle))
    {
        Focusable::Tab
    } else {
        Focusable::Programmatic
    }
}

fn navigate_cell(part: &Part<()>, event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut App) {
    if part.handle.focus().is_focused(window)
        && let Some(row) = parent(part)
    {
        part.instance.navigate(&row.value, event, window, cx);
    }
}

/// Render state of the row-header part.
pub type WaterfallRowHeaderState = WaterfallRowState;
/// Implementation of the row-header slot.
#[derive(Debug)]
pub struct WaterfallRowHeaderPart;
impl PartSpec for WaterfallRowHeaderPart {
    type Primitive = WaterfallApi;
    type Props = ();
    type State = WaterfallRowHeaderState;
    fn key(_: &(), scope: &Scope) -> SharedString {
        scope
            .find::<WaterfallRowProps>()
            .map_or_else(SharedString::default, |row| row.value.clone())
    }

    fn bind(part: &Part<()>, _: SharedString, _: &mut Window, _: &mut App) {
        register_cell(part);
    }

    fn slot() -> SlotDefinition<WaterfallApi, (), WaterfallRowHeaderState> {
        SlotDefinition::new("row-header", |_, part: &Part<()>| row_state(part))
            .role(Role::RowHeader)
            .attrs(|_, part| {
                let options = part.instance.context.options();
                let label = parent(part).and_then(|props| {
                    span_at(&options.items, &props.value, 1).map(|(item, _)| item.label.clone())
                });
                Attrs {
                    label,
                    ..Attrs::default()
                }
            })
            .focusable(cell_focus)
            .bind_native(bind_cell)
            .on_key_down(navigate_cell)
    }
}
/// The row-header part.
pub type WaterfallRowHeader = PartElement<WaterfallRowHeaderPart>;

/// Render state of the cell part.
pub type WaterfallCellState = WaterfallRowState;
/// Implementation of the cell slot.
#[derive(Debug)]
pub struct WaterfallCellPart;
impl PartSpec for WaterfallCellPart {
    type Primitive = WaterfallApi;
    type Props = ();
    type State = WaterfallCellState;
    fn bind(part: &Part<()>, _: SharedString, _: &mut Window, _: &mut App) {
        register_cell(part);
    }

    fn slot() -> SlotDefinition<WaterfallApi, (), WaterfallCellState> {
        SlotDefinition::new("cell", |_, part: &Part<()>| row_state(part))
            .role(Role::GridCell)
            .focusable(cell_focus)
            .bind_native(bind_cell)
            .on_key_down(navigate_cell)
    }
}
/// The cell part.
pub type WaterfallCell = PartElement<WaterfallCellPart>;

/// Render state of the indicator part.
pub type WaterfallIndicatorState = WaterfallRowState;
/// Implementation of the indicator slot.
#[derive(Debug)]
pub struct WaterfallIndicatorPart;
impl PartSpec for WaterfallIndicatorPart {
    type Primitive = WaterfallApi;
    type Props = ();
    type State = WaterfallIndicatorState;
    fn slot() -> SlotDefinition<WaterfallApi, (), WaterfallIndicatorState> {
        SlotDefinition::new("indicator", |_, part: &Part<()>| row_state(part))
            .attrs(|_, _| Attrs {
                hidden: true,
                ..Default::default()
            })
            .present(|_, part| row_state(part).branch)
            .press(|part, press, window, cx| {
                if let Some(props) = parent(part) {
                    part.instance.set_branch(
                        props.value.clone(),
                        !part.instance.is_expanded(&props.value),
                        EventDetails {
                            reason: WaterfallExpandedChangeReason::TriggerPress,
                            event: press.event.cloned().map(InputEvent::Click),
                            source: press.source,
                        },
                        window,
                        cx,
                    );
                }
            })
    }
}
/// The indicator part.
pub type WaterfallIndicator = PartElement<WaterfallIndicatorPart>;

/// Render state of the bar part.
pub type WaterfallBarState = WaterfallRowState;
/// Implementation of the bar slot.
#[derive(Debug)]
pub struct WaterfallBarPart;
impl PartSpec for WaterfallBarPart {
    type Primitive = WaterfallApi;
    type Props = ();
    type State = WaterfallBarState;
    fn bind(part: &Part<()>, _: SharedString, _: &mut Window, _: &mut App) {
        register_cell(part);
    }

    fn slot() -> SlotDefinition<WaterfallApi, (), WaterfallBarState> {
        SlotDefinition::new("bar", |_, part: &Part<()>| row_state(part))
            .role(Role::GridCell)
            .focusable(cell_focus)
            .bind_native(bind_cell)
            .on_key_down(navigate_cell)
            .attrs(|_, part| {
                let options = part.instance.context.options();
                let label = parent(part).and_then(|props| {
                    let (item, _) = span_at(&options.items, &props.value, 1)?;
                    let label = WaterfallBarLabelDetails {
                        start: format_time(&options, item.start, item.start, 0.0),
                        duration: format_time(&options, item.duration, item.duration, 0.0),
                    };
                    Some(options.get_bar_label.as_ref().map_or_else(
                        || format!("Starts at {}, lasts {}", label.start, label.duration).into(),
                        |callback| callback(item, &label),
                    ))
                });
                Attrs {
                    label,
                    ..Attrs::default()
                }
            })
    }
}
/// The bar part.
pub type WaterfallBar = PartElement<WaterfallBarPart>;

/// Implementation of the header-row slot.
#[derive(Debug)]
pub struct WaterfallHeaderRowPart;
impl PartSpec for WaterfallHeaderRowPart {
    type Primitive = WaterfallApi;
    type Props = ();
    type State = ();
    fn slot() -> SlotDefinition<WaterfallApi, (), ()> {
        SlotDefinition::new("header-row", |_, _| ()).role(Role::Row)
    }
}
/// The header-row part.
pub type WaterfallHeaderRow = PartElement<WaterfallHeaderRowPart>;

/// Implementation of the column-header slot.
#[derive(Debug)]
pub struct WaterfallColumnHeaderPart;
impl PartSpec for WaterfallColumnHeaderPart {
    type Primitive = WaterfallApi;
    type Props = ();
    type State = ();
    fn slot() -> SlotDefinition<WaterfallApi, (), ()> {
        SlotDefinition::new("column-header", |_, _| ()).role(Role::ColumnHeader)
    }
}
/// The column-header part.
pub type WaterfallColumnHeader = PartElement<WaterfallColumnHeaderPart>;

/// Props of a time tick.
pub type WaterfallTickProps = WaterfallTimeProps;
/// State of a time tick.
pub type WaterfallTickState = WaterfallTimeState;
/// Implementation of the tick slot.
#[derive(Debug)]
pub struct WaterfallTickPart;
impl PartSpec for WaterfallTickPart {
    type Primitive = WaterfallApi;
    type Props = WaterfallTickProps;
    type State = WaterfallTickState;
    fn slot() -> SlotDefinition<WaterfallApi, WaterfallTickProps, WaterfallTickState> {
        SlotDefinition::new("tick", |_, part: &Part<WaterfallTickProps>| {
            part.instance.time_state(part.props.time)
        })
    }
}
/// A tick on the time axis.
pub type WaterfallTick = PartElement<WaterfallTickPart>;

/// Props of a time mark.
pub type WaterfallMarkProps = WaterfallTimeProps;
/// State of a time mark.
pub type WaterfallMarkState = WaterfallTimeState;
/// Implementation of the mark slot.
#[derive(Debug)]
pub struct WaterfallMarkPart;
impl PartSpec for WaterfallMarkPart {
    type Primitive = WaterfallApi;
    type Props = WaterfallMarkProps;
    type State = WaterfallMarkState;
    fn slot() -> SlotDefinition<WaterfallApi, WaterfallMarkProps, WaterfallMarkState> {
        SlotDefinition::new("mark", |_, part: &Part<WaterfallMarkProps>| {
            part.instance.time_state(part.props.time)
        })
    }
}
/// A mark on the time axis.
pub type WaterfallMark = PartElement<WaterfallMarkPart>;

/// Implementation of the axis slot.
#[derive(Debug)]
pub struct WaterfallAxisPart;
impl PartSpec for WaterfallAxisPart {
    type Primitive = WaterfallApi;
    type Props = WaterfallAxisProps;
    type State = WaterfallAxisState;
    fn slot() -> SlotDefinition<WaterfallApi, WaterfallAxisProps, WaterfallAxisState> {
        SlotDefinition::new("axis", |_, part: &Part<WaterfallAxisProps>| {
            WaterfallAxisState {
                ticks: part.instance.ticks(part.props.max_ticks),
            }
        })
    }
}
/// The displayed time axis.
pub type WaterfallAxis = PartElement<WaterfallAxisPart>;

/// An external reference to a waterfall.
#[derive(Clone, Debug, Default)]
pub struct WaterfallController(Controller<WaterfallApi>);

/// Creates a controller to pass to a waterfall.
#[must_use]
#[doc(alias = "createWaterfallController")]
pub fn create_waterfall_controller() -> WaterfallController {
    WaterfallController(create_controller())
}

impl WaterfallController {
    /// Expands ancestors and focuses the row.
    pub fn reveal(&self, key: &SharedString, window: &mut Window, cx: &mut App) {
        if let Some(api) = self.0.instance() {
            api.reveal(key, window, cx);
        }
    }

    /// Opens the branch.
    pub fn expand(
        &self,
        key: SharedString,
        options: WaterfallChangeOptions<WaterfallExpandedChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.0.instance().is_some_and(|api| {
            api.expand(
                key,
                interaction(options, WaterfallExpandedChangeReason::Imperative),
                window,
                cx,
            )
        })
    }

    /// Closes the branch.
    pub fn collapse(
        &self,
        key: SharedString,
        options: WaterfallChangeOptions<WaterfallExpandedChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.0.instance().is_some_and(|api| {
            api.collapse(
                key,
                interaction(options, WaterfallExpandedChangeReason::Imperative),
                window,
                cx,
            )
        })
    }

    /// Changes the branch's expansion.
    pub fn toggle(
        &self,
        key: SharedString,
        options: WaterfallChangeOptions<WaterfallExpandedChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.0.instance().is_some_and(|api| {
            api.toggle(
                key,
                interaction(options, WaterfallExpandedChangeReason::Imperative),
                window,
                cx,
            )
        })
    }

    /// Opens all branches.
    #[doc(alias = "expandAll")]
    pub fn expand_all(
        &self,
        options: WaterfallChangeOptions<WaterfallExpandedChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.0.instance().is_some_and(|api| {
            api.expand_all(
                interaction(options, WaterfallExpandedChangeReason::Imperative),
                window,
                cx,
            )
        })
    }

    /// Closes all branches.
    #[doc(alias = "collapseAll")]
    pub fn collapse_all(
        &self,
        options: WaterfallChangeOptions<WaterfallExpandedChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.0.instance().is_some_and(|api| {
            api.collapse_all(
                interaction(options, WaterfallExpandedChangeReason::Imperative),
                window,
                cx,
            )
        })
    }

    /// Reads the selected span.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> Option<SharedString> {
        self.0.instance().and_then(|api| api.get_value())
    }
    /// Reads the expanded spans.
    #[must_use]
    #[doc(alias = "getExpanded")]
    pub fn get_expanded(&self) -> Vec<SharedString> {
        self.0
            .instance()
            .map_or_else(Vec::new, |api| api.get_expanded())
    }
    /// Whether a span is expanded.
    #[must_use]
    #[doc(alias = "isExpanded")]
    pub fn is_expanded(&self, key: &SharedString) -> bool {
        self.0.instance().is_some_and(|api| api.is_expanded(key))
    }
    /// Proposes a selection.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        value: Option<SharedString>,
        options: WaterfallChangeOptions<WaterfallValueChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.0.instance().is_some_and(|api| {
            api.set_value(
                value,
                interaction(options, WaterfallValueChangeReason::Imperative),
                window,
                cx,
            )
        })
    }
    /// Proposes a new expansion set.
    #[doc(alias = "setExpanded")]
    pub fn set_expanded(
        &self,
        value: Vec<SharedString>,
        options: WaterfallChangeOptions<WaterfallExpandedChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.0.instance().is_some_and(|api| {
            api.set_expanded(
                value,
                interaction(options, WaterfallExpandedChangeReason::Imperative),
                window,
                cx,
            )
        })
    }
    /// Focuses a mounted row.
    pub fn focus(&self, value: Option<&str>, window: &mut Window, cx: &mut App) {
        if let Some(api) = self.0.instance() {
            api.focus(value, window, cx);
        }
    }
}

fn interaction<R>(options: WaterfallChangeOptions<R>, reason: R) -> How<R> {
    let source = ChangeOptions {
        reason: None::<ChangeReason>,
        event: options.event.clone(),
    }
    .resolve(ChangeReason::Imperative)
    .source;
    EventDetails {
        reason: options.reason.unwrap_or(reason),
        event: options.event,
        source,
    }
}

/// Agent access to a mounted waterfall.
///
/// The binding uses the existing controller for selection and expansion.
#[derive(Clone, Debug)]
pub struct WaterfallAgentBinding {
    label: SharedString,
    controller: WaterfallController,
}

impl WaterfallAgentBinding {
    /// Creates an agent binding for the supplied mounted controller.
    #[must_use]
    pub fn new(label: impl Into<SharedString>, controller: WaterfallController) -> Self {
        Self {
            label: label.into(),
            controller,
        }
    }

    fn key(api: &WaterfallApi, value: &serde_json::Value) -> Result<SharedString, String> {
        let text = value.as_str().ok_or("Expected a span key or label")?;
        let options = api.context.options();
        let key = SharedString::from(text.to_owned());
        if span_at(&options.items, &key, 1).is_some() {
            return Ok(key);
        }
        let wanted = crate::fold(text);
        let mut matches = Vec::new();
        walk(&options.items, &mut |item| {
            if crate::fold(&item.label) == wanted {
                matches.push(item.value.clone());
            }
        });
        match matches.pop() {
            Some(key) if matches.is_empty() => Ok(key),
            _ => Err("Unknown or ambiguous span label, use its key".into()),
        }
    }

    fn run(
        api: &WaterfallApi,
        action: &str,
        args: &[serde_json::Value],
        window: &mut Window,
        cx: &mut App,
    ) -> Result<(), String> {
        let branch = |value| {
            let key = Self::key(api, value)?;
            if api.is_branch(&key) {
                Ok(key)
            } else {
                Err("Expected a waterfall branch key or label".to_owned())
            }
        };
        let change = EventDetails {
            reason: WaterfallExpandedChangeReason::Imperative,
            event: None,
            source: crate::kernel::ChangeSource::Agent,
        };
        let accepted = match (action, args) {
            ("setValue", [value]) => {
                let value = if value.is_null() {
                    None
                } else {
                    Some(Self::key(api, value)?)
                };
                if value == api.get_value() {
                    return Ok(());
                }
                api.set_value(
                    value,
                    EventDetails {
                        reason: WaterfallValueChangeReason::Imperative,
                        event: None,
                        source: crate::kernel::ChangeSource::Agent,
                    },
                    window,
                    cx,
                )
            }
            ("expand" | "collapse", [value]) => {
                let key = branch(value)?;
                let open = action == "expand";
                if api.is_expanded(&key) == open {
                    return Ok(());
                }
                api.set_branch(key, open, change, window, cx)
            }
            ("expandAll", []) => {
                let value = api.branches();
                if value == api.get_expanded() {
                    return Ok(());
                }
                api.set_expanded(value, change, window, cx)
            }
            ("collapseAll", []) => {
                if api.get_expanded().is_empty() {
                    return Ok(());
                }
                api.collapse_all(change, window, cx)
            }
            ("setExpanded", [value]) => {
                let values = value
                    .as_array()
                    .map_or(std::slice::from_ref(value), Vec::as_slice);
                let value = values.iter().map(branch).collect::<Result<Vec<_>, _>>()?;
                if value == api.get_expanded() {
                    return Ok(());
                }
                api.set_expanded(value, change, window, cx)
            }
            _ => return Err("Invalid waterfall action or span".into()),
        };
        accepted
            .then_some(())
            .ok_or_else(|| "The waterfall change was canceled".into())
    }
}

impl crate::agent::Control for WaterfallAgentBinding {
    fn name(&self) -> (&str, &str) {
        ("waterfall", &self.label)
    }

    fn inspect(&self) -> crate::agent::State {
        use serde_json::json;
        let Some(api) = self.controller.0.instance() else {
            return crate::agent::State::default();
        };
        let options = api.context.options();
        let mut choices = Vec::new();
        walk(&options.items, &mut |item| {
            choices.push((json!(item.value), item.label.to_string()))
        });
        crate::agent::State {
            value: json!(api.get_value()),
            properties: [
                ("expanded".into(), json!(api.get_expanded())),
                ("expandableItems".into(), json!(api.branches())),
            ]
            .into(),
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
            ..Default::default()
        }
    }

    fn resolve_choice(&self, value: &serde_json::Value) -> Result<serde_json::Value, String> {
        let api = self
            .controller
            .0
            .instance()
            .ok_or("The waterfall is unmounted")?;
        Ok(serde_json::json!(Self::key(&api, value)?))
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[serde_json::Value],
        cx: &mut gpui::Context<Self>,
    ) -> Result<(), String> {
        let api = self
            .controller
            .0
            .instance()
            .ok_or("The waterfall is unmounted")?;
        let owner = api.window.get().ok_or("The waterfall's window is closed")?;
        owner
            .update(cx, |_, window, cx| {
                Self::run(&api, action, args, window, cx)
            })
            .map_err(|error| error.to_string())??;
        cx.notify();
        Ok(())
    }

    fn apply_in(
        &mut self,
        action: &str,
        args: &[serde_json::Value],
        window: &mut Window,
        cx: &mut gpui::Context<Self>,
    ) -> Result<Option<gpui::Task<Result<(), String>>>, String> {
        let api = self
            .controller
            .0
            .instance()
            .ok_or("The waterfall is unmounted")?;
        Self::run(&api, action, args, window, cx)?;
        cx.notify();
        Ok(None)
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "waterfall")))]
mod tests {
    use super::*;

    fn span(value: &'static str, children: Option<Vec<WaterfallDataItem>>) -> WaterfallDataItem {
        WaterfallDataItem {
            value: value.into(),
            label: value.into(),
            start: 0.0,
            duration: 20.0,
            children,
        }
    }

    #[test]
    fn the_visible_rows_follow_the_expanded_spans() {
        let items = vec![
            span("root", Some(vec![span("child", None)])),
            span("other", None),
        ];
        let closed = visible_waterfall_rows(&items, &[]);
        assert_eq!(
            closed
                .iter()
                .map(|r| r.item.value.as_ref())
                .collect::<Vec<_>>(),
            ["root", "other"]
        );
        let open = visible_waterfall_rows(&items, &["root".into()]);
        assert_eq!(open[1].index, 1);
        assert_eq!(open[1].level, 2);
        assert_eq!(open[1].parent, Some(&items[0].value));
        assert!(std::ptr::eq(
            open[1].item,
            &items[0].children.as_ref().unwrap()[0]
        ));
        assert_eq!(open[2].index, 2);
    }

    #[test]
    fn ticks_fall_on_round_times_and_never_pass_the_limit() {
        assert_eq!(
            tick_times([0.0, 2_000.0], 6),
            [0.0, 500.0, 1_000.0, 1_500.0]
        );
        assert_eq!(tick_times([0.0, 1.0], 6), [0.0, 0.2, 0.4, 0.6, 0.8]);
        assert_eq!(tick_times([120.0, 980.0], 4), [200.0, 400.0, 600.0]);
        assert_eq!(tick_times([120.0, 980.0], 2), [500.0]);
        for max in [2, 3, 5, 8] {
            assert!(tick_times([0.0, 12_345.0], max).len() <= max);
        }
    }

    #[test]
    fn waterfall_times_use_milliseconds_seconds_and_minutes() {
        let options = WaterfallOptions::default();
        assert_eq!(format_time(&options, 340.0, 340.0, 0.0), "340 ms");
        assert_eq!(format_time(&options, 1_250.0, 1_250.0, 0.0), "1.25 sec");
        assert_eq!(format_time(&options, 90_000.0, 90_000.0, 0.0), "1.5 min");
        assert_eq!(format_time(&options, 500.0, 2_000.0, 0.0), "0.5 sec");
    }

    struct Example(WaterfallOptions);
    impl gpui::Render for Example {
        fn render(
            &mut self,
            _: &mut Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            use gpui::ParentElement as _;
            Waterfall::with_options(self.0.clone()).child(
                WaterfallRow::with_props(WaterfallRowProps {
                    value: "root".into(),
                })
                .child(WaterfallRowHeader::with_props(()).child("Root"))
                .child(WaterfallIndicator::with_props(()).child(">"))
                .child(WaterfallBar::with_props(())),
            )
        }
    }

    #[gpui::test]
    fn the_controller_expands_collapses_and_selects(cx: &mut gpui::TestAppContext) {
        let controller = create_waterfall_controller();
        let (_, cx) = cx.add_window_view(|_, _| {
            Example(WaterfallOptions {
                controller: Some(controller.clone()),
                items: vec![span("root", Some(vec![span("child", None)]))],
                ..Default::default()
            })
        });
        cx.simulate_accessibility_activation();
        crate::testing::settle(cx);
        cx.update(|window, _| {
            let tree: serde_json::Value =
                serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
            let nodes = tree["nodes"].as_object().unwrap();
            assert!(nodes.values().any(|node| node["aria"]["role"] == "Row"));
            assert!(!nodes.values().any(|node| node["aria"]["role"] == "Button"));
        });
        cx.update(|window, cx| {
            assert!(controller.expand_all(WaterfallChangeOptions::default(), window, cx));
            assert_eq!(controller.get_expanded(), vec![SharedString::from("root")]);
            assert!(controller.collapse(
                "root".into(),
                WaterfallChangeOptions::default(),
                window,
                cx
            ));
            assert!(!controller.is_expanded(&"root".into()));
            assert!(!controller.collapse(
                "child".into(),
                WaterfallChangeOptions::default(),
                window,
                cx
            ));
            assert!(controller.set_value(
                Some("child".into()),
                WaterfallChangeOptions::default(),
                window,
                cx
            ));
            assert_eq!(controller.get_value(), Some("child".into()));
        });
    }

    #[test]
    fn controlled_waterfall_reads_the_owner_selection_and_expansion_updates() {
        let options = WaterfallOptions {
            items: vec![span("root", Some(vec![span("child", None)]))],
            value: Some(Some("root".into())),
            expanded: Some(Vec::new()),
            ..Default::default()
        };
        let api =
            crate::kernel::define_primitive::<WaterfallApi>().create("timeline", options.clone());
        assert_eq!(api.get_value().as_deref(), Some("root"));
        api.set_options(WaterfallOptions {
            value: Some(Some("child".into())),
            expanded: Some(vec!["root".into()]),
            ..options
        });
        assert_eq!(api.get_value().as_deref(), Some("child"));
        assert_eq!(api.get_expanded(), [SharedString::from("root")]);
    }

    struct Rows {
        items: WaterfallData,
        controller: WaterfallController,
    }

    impl gpui::Render for Rows {
        fn render(
            &mut self,
            _: &mut Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            use gpui::ParentElement as _;
            let open = self.controller.get_expanded();
            Waterfall::with_options(WaterfallOptions {
                controller: Some(self.controller.clone()),
                items: self.items.clone(),
                ..Default::default()
            })
            .aria_label("Request timeline")
            .children(
                visible_waterfall_rows(&self.items, &open)
                    .into_iter()
                    .map(|row| {
                        WaterfallRow::with_props(WaterfallRowProps {
                            value: row.item.value.clone(),
                        })
                        .child(WaterfallRowHeader::with_props(()).child(row.item.label.clone()))
                        .child(WaterfallCell::with_props(()).child("Data"))
                        .child(WaterfallBar::with_props(()).child("Duration"))
                    }),
            )
        }
    }

    #[gpui::test]
    fn waterfall_rtl_moves_between_branches_and_pages_with_the_active_column(
        cx: &mut gpui::TestAppContext,
    ) {
        use gpui::ParentElement as _;
        struct Rtl {
            controller: WaterfallController,
            items: WaterfallData,
        }
        impl gpui::Render for Rtl {
            fn render(
                &mut self,
                _: &mut Window,
                _: &mut gpui::Context<Self>,
            ) -> impl gpui::IntoElement {
                let open = self.controller.get_expanded();
                Waterfall::with_options(WaterfallOptions {
                    controller: Some(self.controller.clone()),
                    items: self.items.clone(),
                    rtl: true,
                    page_size: Some(2),
                    ..Default::default()
                })
                .children(
                    visible_waterfall_rows(&self.items, &open)
                        .into_iter()
                        .map(|row| {
                            WaterfallRow::with_props(WaterfallRowProps {
                                value: row.item.value.clone(),
                            })
                            .child(WaterfallRowHeader::with_props(()).child(row.item.label.clone()))
                            .child(WaterfallCell::with_props(()).child("Data"))
                        }),
                )
            }
        }

        let controller = create_waterfall_controller();
        let (_, cx) = cx.add_window_view(|_, _| Rtl {
            controller: controller.clone(),
            items: vec![
                span("branch", Some(vec![span("child", None)])),
                span("last", None),
            ],
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| controller.focus(None, window, cx));
        cx.simulate_keystrokes("left");
        crate::testing::settle(cx);
        assert!(controller.is_expanded(&"branch".into()));
        let api = controller.0.instance().unwrap();
        cx.simulate_keystrokes("left pagedown");
        crate::testing::settle(cx);
        cx.update(|window, _| {
            assert!(api.cells(&"last".into())[0].focus().is_focused(window));
        });
        cx.simulate_keystrokes("right");
        crate::testing::settle(cx);
        cx.update(|window, _| {
            assert!(
                api.context
                    .parts()
                    .get("row", "last")
                    .unwrap()
                    .focus()
                    .is_focused(window)
            );
        });
        cx.update(|window, cx| controller.focus(Some("branch"), window, cx));
        crate::testing::settle(cx);
        cx.simulate_keystrokes("right");
        crate::testing::settle(cx);
        assert!(!controller.is_expanded(&"branch".into()));
        cx.update(|window, _| {
            assert!(
                api.context
                    .parts()
                    .get("row", "branch")
                    .unwrap()
                    .focus()
                    .is_focused(window)
            );
        });
    }

    #[gpui::test]
    fn waterfall_native_rows_expose_hierarchy_placement_and_focus_changes(
        app: &mut gpui::TestAppContext,
    ) {
        use serde_json::Value;

        fn aria(view: &mut gpui::VisualTestContext, key: &str) -> Option<Value> {
            view.update(|window, _| {
                let tree: Value =
                    serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
                let id = format!("waterfall-row-{key}");
                tree["nodes"]
                    .as_object()
                    .unwrap()
                    .values()
                    .find_map(|node| {
                        (node["element_id"]
                            .as_str()
                            .is_some_and(|name| name.contains(&id)))
                        .then(|| node["aria"].clone())
                    })
            })
        }

        let controller = create_waterfall_controller();
        let (_, cx) = app.add_window_view(|_, _| Rows {
            controller: controller.clone(),
            items: vec![
                span(
                    "page",
                    Some(vec![
                        span("css", None),
                        span("js", Some(vec![span("api", None)])),
                    ]),
                ),
                span("font", None),
            ],
        });
        cx.simulate_accessibility_activation();
        crate::testing::settle(cx);
        let root = aria(cx, "page").unwrap();
        assert_eq!(root["level"], 1);
        assert_eq!(root["position_in_set"], 1);
        assert_eq!(root["size_of_set"], 2);
        assert_eq!(root["expanded"], false);
        assert!(root.get("selected").is_none());
        assert!(aria(cx, "css").is_none());
        cx.update(|window, app| {
            controller.focus(None, window, app);
            controller.expand(
                "page".into(),
                WaterfallChangeOptions::default(),
                window,
                app,
            );
        });
        crate::testing::settle(cx);
        let js = aria(cx, "js").unwrap();
        assert_eq!(js["level"], 2);
        assert_eq!(js["position_in_set"], 2);
        assert_eq!(js["size_of_set"], 2);
        assert_eq!(js["expanded"], false);
        assert!(aria(cx, "api").is_none());
        let instance = controller.0.instance().unwrap();
        let css = instance.row_state(&"css".into());
        let js = instance.row_state(&"js".into());
        assert_eq!(css.start, js.start);
        assert_eq!(css.size, js.size);
        cx.simulate_keystrokes("down enter down enter");
        crate::testing::settle(cx);
        assert_eq!(aria(cx, "css").unwrap()["selected"], false);
        assert_eq!(aria(cx, "js").unwrap()["selected"], true);
        cx.update(|window, _| {
            assert!(
                instance
                    .context
                    .element("row", Some("js"))
                    .unwrap()
                    .focus()
                    .is_focused(window)
            );
        });
        cx.update(|window, app| {
            controller.expand("js".into(), WaterfallChangeOptions::default(), window, app);
        });
        crate::testing::settle(cx);
        assert_eq!(aria(cx, "api").unwrap()["level"], 3);
        cx.update(|window, app| {
            controller.collapse(
                "page".into(),
                WaterfallChangeOptions::default(),
                window,
                app,
            );
            controller.set_value(None, WaterfallChangeOptions::default(), window, app);
        });
        crate::testing::settle(cx);
        assert!(aria(cx, "api").is_none());
        assert!(aria(cx, "js").is_none());
        assert!(aria(cx, "page").unwrap().get("selected").is_none());
        cx.update(|window, _| {
            assert!(
                instance
                    .context
                    .element("row", Some("page"))
                    .unwrap()
                    .focus()
                    .is_focused(window)
            );
        });
    }

    #[gpui::test]
    fn waterfall_focus_tracks_cells_and_selection(app: &mut gpui::TestAppContext) {
        let controller = create_waterfall_controller();
        let (_, cx) = app.add_window_view(|_, _| Rows {
            items: vec![span("build", Some(vec![span("test", None)]))],
            controller: controller.clone(),
        });
        cx.run_until_parked();
        cx.update(|window, app| controller.focus(None, window, app));
        crate::testing::settle(cx);
        cx.simulate_keystrokes("right");
        crate::testing::settle(cx);
        cx.simulate_keystrokes("right end down enter");
        cx.update(|window, _| {
            let api = controller.0.instance().unwrap();
            assert!(api.cells(&"test".into())[2].focus().is_focused(window));
            assert_eq!(api.get_value().as_deref(), Some("test"));
        });
        cx.simulate_keystrokes("home up left left");
        cx.update(|window, _| {
            let api = controller.0.instance().unwrap();
            assert!(
                api.context
                    .parts()
                    .get("row", "build")
                    .unwrap()
                    .focus()
                    .is_focused(window)
            );
            assert!(api.get_expanded().is_empty());
        });
    }

    #[test]
    fn waterfall_spans_are_clipped_to_the_visible_range() {
        for (start, duration, range, expected) in [
            (500.0, 500.0, [0.0, 2000.0], (25.0, 25.0)),
            (0.0, 1000.0, [500.0, 1500.0], (0.0, 50.0)),
            (3000.0, 10.0, [0.0, 2000.0], (100.0, 0.0)),
        ] {
            let api = crate::kernel::define_primitive::<WaterfallApi>().create(
                "trace",
                WaterfallOptions {
                    items: vec![WaterfallDataItem {
                        start,
                        duration,
                        ..span("span", None)
                    }],
                    range: Some(range),
                    ..Default::default()
                },
            );
            let row = api.row_state(&"span".into());
            assert_eq!((row.start, row.size), expected);
        }
    }

    #[test]
    fn waterfall_range_updates_axis_and_span_placement() {
        let items = vec![
            WaterfallDataItem {
                duration: 1000.0,
                children: Some(vec![WaterfallDataItem {
                    start: 600.0,
                    duration: 300.0,
                    ..span("api", None)
                }]),
                ..span("page", None)
            },
            WaterfallDataItem {
                start: 1000.0,
                duration: 1000.0,
                ..span("font", None)
            },
        ];
        let options = WaterfallOptions {
            items,
            ..Default::default()
        };
        let api =
            crate::kernel::define_primitive::<WaterfallApi>().create("trace", options.clone());
        assert_eq!(api.range(), [0.0, 2000.0]);
        api.set_options(WaterfallOptions {
            range: Some([500.0, 1000.0]),
            ..options.clone()
        });
        let row = api.row_state(&"api".into());
        assert_eq!((row.start, row.size), (20.0, 60.0));
        for (end, second_tick) in [(1000.0, 500.0), (100.0, 50.0)] {
            api.set_options(WaterfallOptions {
                range: Some([0.0, end]),
                ..options.clone()
            });
            assert_eq!(
                api.ticks(3)
                    .iter()
                    .map(|tick| tick.time)
                    .collect::<Vec<_>>(),
                [0.0, second_tick]
            );
        }
    }

    #[test]
    fn waterfall_axis_ticks_use_round_times_and_distinct_labels() {
        let options = WaterfallOptions::default();
        let api =
            crate::kernel::define_primitive::<WaterfallApi>().create("trace", options.clone());
        for (range, expected) in [
            (
                [5000.0, 5004.0],
                &["5 sec", "5.001 sec", "5.002 sec", "5.003 sec"][..],
            ),
            (
                [120000.0, 120050.0],
                &[
                    "2 min",
                    "2.0002 min",
                    "2.0003 min",
                    "2.0005 min",
                    "2.0007 min",
                ][..],
            ),
        ] {
            api.set_options(WaterfallOptions {
                range: Some(range),
                ..options.clone()
            });
            assert_eq!(
                api.ticks(6)
                    .iter()
                    .map(|tick| tick.label.as_str())
                    .collect::<Vec<_>>(),
                expected
            );
        }
    }

    #[gpui::test]
    fn native_waterfall_agent_resolves_hidden_spans_and_rejects_ambiguous_labels(
        cx: &mut gpui::TestAppContext,
    ) {
        use crate::agent::Control as _;
        use gpui::AppContext as _;
        use serde_json::{Value, json};

        let controller = create_waterfall_controller();
        let (view, cx) = cx.add_window_view(|_, _| Rows {
            items: vec![WaterfallDataItem {
                label: "Page".into(),
                ..span(
                    "page",
                    Some(vec![WaterfallDataItem {
                        label: "JavaScript".into(),
                        ..span(
                            "js",
                            Some(vec![WaterfallDataItem {
                                label: "API call".into(),
                                ..span("api", None)
                            }]),
                        )
                    }]),
                )
            }],
            controller: controller.clone(),
        });
        let binding =
            cx.update(|_, cx| cx.new(|_| WaterfallAgentBinding::new("Trace", controller)));
        crate::testing::settle(cx);
        let registry = cx.new(|_| crate::agent::Agent::new(10));
        registry.update(cx, |agent, cx| {
            let target = agent.track(&binding, crate::agent::Access::Interactive, cx);
            agent
                .confirm_item(&target, json!("js"), Some("Expand script?".into()), cx)
                .unwrap();
            for (action, args) in [
                ("setExpanded", vec![json!(["JavaScript"])]),
                ("expand", vec![json!("JavaScript")]),
                ("expandAll", vec![]),
            ] {
                let step = crate::page::AgentStep {
                    r#ref: target.clone(),
                    action: action.into(),
                    args,
                };
                let denied = agent.act(&[step], cx).unwrap_err();
                assert!(
                    denied.message.contains("Needs a person"),
                    "{}",
                    denied.message
                );
            }
        });
        cx.update(|window, cx| {
            binding.update(cx, |binding, cx| {
                assert_eq!(binding.inspect().items, ["Page", "JavaScript", "API call"]);
                binding.apply_in("expandAll", &[], window, cx).unwrap();
                assert_eq!(
                    binding.inspect().properties["expanded"],
                    json!(["page", "js"])
                );
                binding
                    .apply_in("collapse", &[json!("JavaScript")], window, cx)
                    .unwrap();
                assert_eq!(binding.inspect().properties["expanded"], json!(["page"]));
                assert!(
                    binding
                        .apply_in("collapse", &[json!("api")], window, cx)
                        .is_err()
                );
                binding
                    .apply_in("setValue", &[json!("API call")], window, cx)
                    .unwrap();
                assert_eq!(binding.inspect().value, "api");
                binding
                    .apply_in("setValue", &[Value::Null], window, cx)
                    .unwrap();
                binding
                    .apply_in("setValue", &[json!("api")], window, cx)
                    .unwrap();
                assert_eq!(binding.inspect().value, "api");
                binding
                    .apply_in("setExpanded", &[json!(["JavaScript"])], window, cx)
                    .unwrap();
                assert_eq!(binding.inspect().properties["expanded"], json!(["js"]));
                binding.apply_in("collapseAll", &[], window, cx).unwrap();
                binding
                    .apply_in("setExpanded", &[json!("JavaScript")], window, cx)
                    .unwrap();
                assert_eq!(binding.inspect().properties["expanded"], json!(["js"]));
                for invalid in [json!(["nope"]), json!(["page", "api"])] {
                    assert!(
                        binding
                            .apply_in("setExpanded", &[invalid], window, cx)
                            .is_err()
                    );
                    assert_eq!(binding.inspect().properties["expanded"], json!(["js"]));
                }
                binding.apply_in("collapseAll", &[], window, cx).unwrap();
            })
        });
        view.update(cx, |view, cx| {
            view.items.push(WaterfallDataItem {
                label: "API call".into(),
                ..span("api2", None)
            });
            cx.notify();
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| {
            binding.update(cx, |binding, cx| {
                assert!(
                    binding
                        .apply_in("setValue", &[json!("API call")], window, cx)
                        .is_err()
                );
                binding
                    .apply_in("setValue", &[json!("api2")], window, cx)
                    .unwrap();
                assert_eq!(binding.inspect().value, "api2");
                assert_eq!(binding.inspect().properties["expanded"], json!([]));
            })
        });
    }

    #[gpui::test]
    fn native_waterfall_repairs_focus_and_selection_across_collapsed_and_replaced_rows(
        app: &mut gpui::TestAppContext,
    ) {
        let controller = create_waterfall_controller();
        let (view, cx) = app.add_window_view(|_, _| Rows {
            items: vec![
                span(
                    "parent",
                    Some(vec![span("child", Some(vec![span("leaf", None)]))]),
                ),
                span("other", None),
            ],
            controller: controller.clone(),
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| {
            controller.focus(None, window, cx);
            controller.expand_all(WaterfallChangeOptions::default(), window, cx);
        });
        crate::testing::settle(cx);
        cx.simulate_keystrokes("end up enter");
        assert_eq!(controller.get_value().as_deref(), Some("leaf"));
        cx.update(|window, cx| {
            controller.collapse(
                "parent".into(),
                WaterfallChangeOptions::default(),
                window,
                cx,
            );
            let api = controller.0.instance().unwrap();
            assert!(
                api.context
                    .parts()
                    .get("row", "parent")
                    .unwrap()
                    .focus()
                    .is_focused(window)
            );
        });
        assert_eq!(controller.get_value().as_deref(), Some("leaf"));
        cx.update(|window, cx| controller.reveal(&"leaf".into(), window, cx));
        crate::testing::settle(cx);
        cx.update(|window, _| {
            let api = controller.0.instance().unwrap();
            assert!(
                api.context
                    .parts()
                    .get("row", "leaf")
                    .unwrap()
                    .focus()
                    .is_focused(window)
            );
        });
        view.update(cx, |view, cx| {
            view.items[0].children.as_mut().unwrap()[0].children = None;
            cx.notify();
        });
        crate::testing::settle(cx);
        assert_eq!(controller.get_value(), None);
        cx.update(|window, _| {
            let api = controller.0.instance().unwrap();
            assert!(
                api.context
                    .parts()
                    .get("row", "child")
                    .unwrap()
                    .focus()
                    .is_focused(window)
            );
        });
    }

    #[gpui::test]
    fn entering_waterfall_prefers_a_visible_selection(app: &mut gpui::TestAppContext) {
        let controller = create_waterfall_controller();
        let (_, cx) = app.add_window_view(|_, _| Rows {
            items: vec![span("a", None), span("b", None)],
            controller: controller.clone(),
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| {
            controller.set_value(
                Some("b".into()),
                WaterfallChangeOptions::default(),
                window,
                cx,
            );
            controller.focus(None, window, cx);
        });
        cx.simulate_keystrokes("enter");
        assert_eq!(controller.get_value().as_deref(), Some("b"));
    }

    #[gpui::test]
    fn waterfall_expands_and_selects_a_nested_interval(app: &mut gpui::TestAppContext) {
        let controller = create_waterfall_controller();
        let (_, cx) = app.add_window_view(|_, _| Rows {
            items: vec![span(
                "request",
                Some(vec![WaterfallDataItem {
                    label: "Database".into(),
                    ..span("db", None)
                }]),
            )],
            controller: controller.clone(),
        });
        cx.simulate_accessibility_activation();
        crate::testing::settle(cx);
        cx.update(|window, cx| controller.focus(None, window, cx));
        cx.simulate_keystrokes("right");
        crate::testing::settle(cx);
        cx.simulate_keystrokes("down enter");
        assert_eq!(controller.get_value().as_deref(), Some("db"));
        let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
        assert!(tree.contains("Database"));
        cx.simulate_keystrokes("left left");
        crate::testing::settle(cx);
        let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
        assert!(!tree.contains("Database"));
    }

    struct BarLabel(WaterfallOptions);

    impl gpui::Render for BarLabel {
        fn render(
            &mut self,
            _: &mut Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            use gpui::ParentElement as _;
            Waterfall::with_options(self.0.clone()).child(
                WaterfallRow::with_props(WaterfallRowProps {
                    value: "api".into(),
                })
                .child(WaterfallBar::with_props(()).child("Duration")),
            )
        }
    }

    #[gpui::test]
    fn waterfall_renders_default_and_custom_bar_labels(app: &mut gpui::TestAppContext) {
        let (view, cx) = app.add_window_view(|_, _| {
            BarLabel(WaterfallOptions {
                items: vec![WaterfallDataItem {
                    label: "GET /api/user".into(),
                    start: 600.,
                    duration: 300.,
                    ..span("api", None)
                }],
                ..Default::default()
            })
        });
        cx.simulate_accessibility_activation();
        let tree = |cx: &mut gpui::VisualTestContext| {
            crate::testing::settle(cx);
            cx.update(|window, app| {
                window.debug_a11y_tree_json().unwrap_or_else(|| {
                    window.draw(app).clear(app);
                    window.debug_a11y_tree_json().unwrap()
                })
            })
        };
        assert!(tree(cx).contains("Starts at 600 ms, lasts 300 ms"));
        view.update(cx, |view, cx| {
            view.0.get_bar_label = Some(Rc::new(|item, details| {
                format!("{} {} {}", item.label, details.start, details.duration).into()
            }));
            cx.notify();
        });
        assert!(tree(cx).contains("GET /api/user 600 ms 300 ms"));
        view.update(cx, |view, cx| {
            view.0.format = Some(Rc::new(|time| format!("{time}ms")));
            cx.notify();
        });
        assert!(tree(cx).contains("GET /api/user 600ms 300ms"));
    }
}
