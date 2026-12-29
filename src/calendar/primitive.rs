use super::{CalendarKey, DateBounds, DateMatcher, RangeRules, allowed_range, move_date};
use crate::{
    date::{
        self, DateTimeFormatOptions, ISODate, MonthFormat, NameWidth, NumericFormat, WeekdayWidth,
    },
    dates::utility::parse_iso_date,
    kernel::{
        Attrs, Cause, Change, ChangeDetails, ChangeOptions, ChangeReason, Controller, EventDetails,
        Focusable, InputEvent, Press, Primitive, PrimitiveContext, PropKind, PropSchema,
        SlotDefinition, SlotFactory, StatePatch, create_change, create_controller,
    },
    parts::{PartElement, PartSpec, Root, RootPart},
};
use gpui::{App, FocusHandle, Role, Window};
use std::{cell::RefCell, rc::Rc};
use time::{Date, Month, Weekday};

mod parts;
pub use parts::*;

/// A month in `YYYY-MM` format.
pub type ISOMonth = String;

/// One or several unavailable-date rules.
pub type DateMatchers = Vec<DateMatcher>;

/// Which shape of value the calendar selects.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CalendarMode {
    /// One date or no date.
    #[default]
    #[doc(alias = "single")]
    Single,
    /// Sorted unique dates.
    #[doc(alias = "multiple")]
    Multiple,
    /// An inclusive pair of dates.
    #[doc(alias = "range")]
    Range,
}

/// Calendar selection in the shape of its mode.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CalendarValue {
    /// A single date, if selected.
    Single(Option<ISODate>),
    /// The dates in a multiple selection.
    Multiple(Vec<ISODate>),
    /// The endpoints of a selected range.
    Range(Option<[ISODate; 2]>),
}

impl CalendarValue {
    fn dates(&self) -> &[ISODate] {
        match self {
            Self::Single(day) => day.as_slice(),
            Self::Multiple(days) => days,
            Self::Range(range) => range.as_ref().map_or(&[], |r| r.as_slice()),
        }
    }

    fn normalize(&self, mode: CalendarMode) -> Self {
        let mut days: Vec<_> = self
            .dates()
            .iter()
            .filter(|d| date::is_iso_date(d.as_str()))
            .cloned()
            .collect();
        match mode {
            CalendarMode::Single => {
                days.sort_unstable();
                Self::Single(days.into_iter().next())
            }
            CalendarMode::Multiple => {
                days.sort_unstable();
                days.dedup();
                Self::Multiple(days)
            }
            CalendarMode::Range => {
                days.sort_unstable();
                Self::Range(days.try_into().ok())
            }
        }
    }

    fn empty(mode: CalendarMode) -> Self {
        Self::Single(None).normalize(mode)
    }
}

/// Number of months traversed by the previous and next steps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CalendarPageBy {
    /// One month.
    #[default]
    Month,
    /// The number of visible months.
    Page,
}

macro_rules! reasons {
    ($name:ident, $doc:literal, $($variant:ident => $alias:literal, $description:literal);+ $(;)?) => {
        #[doc = $doc]
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $name {$(
            #[doc = $description]
            #[doc(alias = $alias)]
            $variant,
        )+}
    };
}
reasons!(CalendarValueChangeReason, "Why the selected dates changed.",
    ItemPress => "item-press", "A day was picked.";
    Imperative => "imperative", "An API or controller request.");
reasons!(CalendarMonthChangeReason, "Why the visible month changed.",
    PreviousPress => "previous-press", "The previous part was pressed.";
    NextPress => "next-press", "The next part was pressed.";
    ListNavigation => "list-navigation", "Keyboard navigation crossed a month.";
    ItemPress => "item-press", "An outside date was pressed.";
    SelectChange => "select-change", "An item in the month or year selector was chosen.";
    Imperative => "imperative", "An API or controller request.");
reasons!(CalendarFocusedChangeReason, "Why a day takes focus.",
    ListNavigation => "list-navigation", "Keyboard navigation.";
    ItemPress => "item-press", "A day was pressed.";
    FocusIn => "focus-in", "A rendered day received native focus.";
    Imperative => "imperative", "An API or controller request.");
reasons!(CalendarAnchorChangeReason, "Why the range anchor changed.",
    ItemPress => "item-press", "A day was picked.";
    EscapeKey => "escape-key", "Escape canceled the pending range.");

/// Event and optional reason override for an API write.
///
/// Calendar month operations accept Calendar-specific reasons.
///
/// ```compile_fail,E0308
/// use gpui_ui_sdk::{calendar::*, date_picker::DatePickerMonthChangeReason};
/// # fn step(cx: &mut gpui::App) {
/// create_calendar_controller().previous(CalendarChangeOptions {
///     reason: Some(DatePickerMonthChangeReason::InputCommit),
///     event: None,
/// }, cx);
/// # }
/// ```
pub type CalendarChangeOptions<R = CalendarValueChangeReason> = ChangeOptions<R>;
type Listener<T, R> = Rc<dyn Fn(T, &mut ChangeDetails<R, InputEvent>)>;

/// Options for the calendar primitive.
#[derive(Clone)]
pub struct CalendarOptions {
    /// Shape of the selected value.
    pub mode: CalendarMode,
    /// Controlled selection.
    pub value: Option<CalendarValue>,
    /// Initial uncontrolled selection.
    #[doc(alias = "defaultValue")]
    pub default_value: Option<CalendarValue>,
    /// Observe or cancel value requests.
    #[doc(alias = "onValueChange")]
    pub on_value_change: Option<Listener<CalendarValue, CalendarValueChangeReason>>,
    /// Controlled first month.
    pub month: Option<ISOMonth>,
    /// Initial uncontrolled month.
    #[doc(alias = "defaultMonth")]
    pub default_month: Option<ISOMonth>,
    /// Observe or cancel month requests.
    #[doc(alias = "onMonthChange")]
    pub on_month_change: Option<Listener<ISOMonth, CalendarMonthChangeReason>>,
    /// Earliest selectable day.
    pub min: Option<ISODate>,
    /// Latest selectable day.
    pub max: Option<ISODate>,
    /// Rules for unavailable days.
    pub unavailable: Rc<DateMatchers>,
    /// Disables focus, steps, and selection.
    pub disabled: bool,
    /// Allows navigation while preventing value changes.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// A single selection may be cleared by pressing it again.
    pub deselectable: bool,
    /// Observe or cancel focus requests.
    #[doc(alias = "onFocusedChange")]
    pub on_focused_change: Option<Listener<ISODate, CalendarFocusedChangeReason>>,
    /// Observe or cancel range anchor changes.
    #[doc(alias = "onAnchorChange")]
    pub on_anchor_change: Option<Listener<Option<ISODate>, CalendarAnchorChangeReason>>,
    /// How many months to show. Defaults to one.
    pub months: Option<usize>,
    /// Number of months advanced by a step.
    #[doc(alias = "pageBy")]
    pub page_by: CalendarPageBy,
    /// Locale for labels and week starts.
    pub locale: Option<String>,
    /// First weekday, with Sunday at zero.
    #[doc(alias = "weekStartsOn")]
    pub week_starts_on: Option<u32>,
    /// Label format for weekday headings.
    #[doc(alias = "weekdayFormat")]
    pub weekday_format: Option<WeekdayWidth>,
    /// Label format for months.
    #[doc(alias = "monthFormat")]
    pub month_format: Option<NameWidth>,
    /// Fill all month grids to six weeks.
    #[doc(alias = "fixedWeeks")]
    pub fixed_weeks: bool,
    /// Show adjacent months only at the outer edges.
    #[doc(alias = "showOutsideDays")]
    pub show_outside_days: bool,
    /// Marks a date as today.
    pub today: Option<ISODate>,
    /// Time zone used to find today's date for the initial month.
    #[doc(alias = "timeZone")]
    pub time_zone: Option<String>,
    /// Minimum inclusive range length.
    #[doc(alias = "minDays")]
    pub min_days: Option<u32>,
    /// Maximum inclusive range length.
    #[doc(alias = "maxDays")]
    pub max_days: Option<u32>,
    /// Allow unavailable days between the endpoints of a range.
    #[doc(alias = "allowUnavailable")]
    pub allow_unavailable: bool,
    /// External API handle.
    pub controller: Option<CalendarController>,
    /// Enable diagnostics.
    pub debug: bool,
}

impl Default for CalendarOptions {
    fn default() -> Self {
        Self {
            mode: CalendarMode::Single,
            value: None,
            default_value: None,
            on_value_change: None,
            month: None,
            default_month: None,
            on_month_change: None,
            min: None,
            max: None,
            unavailable: Rc::default(),
            disabled: false,
            read_only: false,
            deselectable: false,
            on_focused_change: None,
            on_anchor_change: None,
            months: None,
            page_by: CalendarPageBy::Month,
            locale: None,
            week_starts_on: None,
            weekday_format: None,
            month_format: None,
            fixed_weeks: false,
            show_outside_days: true,
            today: None,
            time_zone: None,
            min_days: None,
            max_days: None,
            allow_unavailable: false,
            controller: None,
            debug: false,
        }
    }
}

impl std::fmt::Debug for CalendarOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CalendarOptions")
            .field("mode", &self.mode)
            .field("value", &self.value)
            .field("month", &self.month)
            .field("months", &self.months)
            .field("disabled", &self.disabled)
            .finish_non_exhaustive()
    }
}

/// State available to a calendar root's renderer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarState {
    /// Current selection.
    pub value: CalendarValue,
    /// First visible month.
    pub month: ISOMonth,
    /// Selection mode.
    pub mode: CalendarMode,
    /// Whether interaction is disabled.
    pub disabled: bool,
    /// Whether value changes are prevented.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// The day with native focus.
    pub focused: Option<ISODate>,
    /// Pending first endpoint of a range.
    pub anchor: Option<ISODate>,
}

// Only settings read by the store belong in its equality check. The owner
// can rebuild callbacks and the controller without changing a single day.
#[derive(Clone, Debug, PartialEq)]
struct CalendarSettings {
    bounds: DateBounds,
    unavailable: Unavailable,
    deselectable: bool,
    months: Option<usize>,
    page_by: CalendarPageBy,
    locale: Option<String>,
    week_starts_on: Option<u32>,
    weekday_format: Option<WeekdayWidth>,
    month_format: Option<NameWidth>,
    fixed_weeks: bool,
    show_outside_days: bool,
    min_days: Option<u32>,
    max_days: Option<u32>,
    allow_unavailable: bool,
}

#[derive(Clone, Debug)]
struct Unavailable(Rc<DateMatchers>);

impl PartialEq for Unavailable {
    fn eq(&self, other: &Self) -> bool {
        // A rule can hold an opaque predicate. Retain its owner's identity.
        Rc::ptr_eq(&self.0, &other.0) || (self.0.is_empty() && other.0.is_empty())
    }
}

impl From<&CalendarOptions> for CalendarSettings {
    fn from(o: &CalendarOptions) -> Self {
        Self {
            bounds: bounds(o),
            unavailable: Unavailable(o.unavailable.clone()),
            deselectable: o.deselectable,
            months: o.months,
            page_by: o.page_by,
            locale: o.locale.clone(),
            week_starts_on: o.week_starts_on,
            weekday_format: o.weekday_format,
            month_format: o.month_format,
            fixed_weeks: o.fixed_weeks,
            show_outside_days: o.show_outside_days,
            min_days: o.min_days,
            max_days: o.max_days,
            allow_unavailable: o.allow_unavailable,
        }
    }
}

/// State held by the Calendar primitive.
#[derive(Clone, Debug, PartialEq)]
pub struct CalendarStore {
    root: CalendarState,
    options: Rc<CalendarSettings>,
    hover: Option<ISODate>,
    today: Option<ISODate>,
}

fn month_of(date: &str) -> ISOMonth {
    date.get(..7).unwrap_or_default().to_owned()
}

fn is_month(month: &str) -> bool {
    month.len() == 7 && date::is_iso_date(format!("{month}-01").as_str())
}

const ISO_MONTH_COUNT: usize = 9999 * 12;

fn month_at_offset(month: &str, offset: usize) -> ISOMonth {
    month_add(month, offset.min(ISO_MONTH_COUNT) as i64)
}

fn month_add(month: &str, n: i64) -> ISOMonth {
    month_of(&date::add_months(&format!("{month}-01"), n))
}

/// The next visible month when the target date is outside the current page.
pub(crate) fn month_to_show(
    date: &str,
    first: &str,
    count: usize,
    page_by: CalendarPageBy,
) -> Option<ISOMonth> {
    let target = month_of(date);
    let coordinate = |month: &str| {
        parse_iso_date(&format!("{month}-01"))
            .map(|day| i64::from(day.year()) * 12 + i64::from(u8::from(day.month())))
    };
    let offset = coordinate(&target)? - coordinate(first)?;
    let count = count.clamp(1, ISO_MONTH_COUNT) as i64;
    if (0..count).contains(&offset) {
        return None;
    }
    Some(match page_by {
        CalendarPageBy::Page => month_add(first, offset.div_euclid(count) * count),
        CalendarPageBy::Month if offset < 0 => target,
        CalendarPageBy::Month => month_add(&target, 1 - count),
    })
}

fn civil_month(date: Date) -> ISOMonth {
    format!("{:04}-{:02}", date.year(), u8::from(date.month()))
}

pub(crate) fn calendar_step(
    first: &str,
    months: usize,
    page_by: CalendarPageBy,
    bounds: DateBounds,
    disabled: bool,
    direction: i64,
) -> CalendarStepState {
    let months = months.clamp(1, ISO_MONTH_COUNT) as i64;
    let amount = match page_by {
        CalendarPageBy::Month => 1,
        CalendarPageBy::Page => months,
    };
    let month = month_add(first, direction * amount);
    let disabled = disabled
        || month == first
        || (direction < 0
            && bounds
                .min
                .is_some_and(|min| first <= civil_month(min).as_str()))
        || (direction > 0
            && bounds
                .max
                .is_some_and(|max| month_add(first, months - 1) >= civil_month(max)));
    CalendarStepState { month, disabled }
}

fn bounds(o: &CalendarOptions) -> DateBounds {
    DateBounds {
        min: o.min.as_deref().and_then(parse_iso_date),
        max: o.max.as_deref().and_then(parse_iso_date),
    }
}

fn reason<R>(opts: CalendarChangeOptions<R>, default: R) -> EventDetails<R, InputEvent> {
    EventDetails {
        reason: opts.reason.unwrap_or(default),
        source: ChangeReason::Imperative.source(
            opts.event.as_ref().map(InputEvent::source),
            Cause::current(),
        ),
        event: opts.event,
    }
}

fn dispatch<T: Clone, R>(
    value: T,
    details: EventDetails<R, InputEvent>,
    f: Option<&Listener<T, R>>,
) -> bool {
    !crate::kernel::dispatch(&value, details, |v, d| {
        if let Some(f) = f {
            f(v.clone(), d);
        }
    })
}

impl CalendarStore {
    fn month_count(&self) -> usize {
        self.options.months.unwrap_or(1).clamp(1, ISO_MONTH_COUNT)
    }
    fn week_start(&self) -> u32 {
        self.options
            .week_starts_on
            .unwrap_or_else(|| date::first_day_of_week(self.options.locale.as_deref()))
            % 7
    }
    fn unavailable(&self, day: Date) -> bool {
        self.options
            .unavailable
            .0
            .iter()
            .any(|item| item.matches(day))
    }
    fn blocked(&self, day: Date) -> bool {
        !self.options.bounds.contains(day) || self.unavailable(day)
    }
    fn range_for(&self, from: &str, to: &str) -> Option<[ISODate; 2]> {
        let from = parse_iso_date(from)?;
        let to = parse_iso_date(to)?;
        let (a, b) = allowed_range(
            from,
            to,
            self.options.bounds,
            RangeRules {
                min_days: self.options.min_days,
                max_days: self.options.max_days,
                allow_unavailable: self.options.allow_unavailable,
            },
            |d| self.unavailable(d),
        )?;
        Some([date::to_iso_date(a)?, date::to_iso_date(b)?])
    }
    fn shown_range(&self) -> Option<[ISODate; 2]> {
        if let Some(anchor) = &self.root.anchor {
            return self
                .hover
                .as_deref()
                .and_then(|end| self.range_for(anchor, end))
                .or_else(|| Some([anchor.clone(), anchor.clone()]));
        }
        if let CalendarValue::Range(value) = &self.root.value {
            value.clone()
        } else {
            None
        }
    }
    fn step(&self, direction: i64) -> CalendarStepState {
        calendar_step(
            &self.root.month,
            self.month_count(),
            self.options.page_by,
            self.options.bounds,
            self.root.disabled,
            direction,
        )
    }
    fn visible(&self, day: &str) -> bool {
        let month = month_of(day);
        month >= self.root.month
            && month <= month_add(&self.root.month, self.month_count() as i64 - 1)
    }
    fn tab_stop(&self) -> ISODate {
        self.root
            .focused
            .as_ref()
            .filter(|day| {
                self.visible(day)
                    && parse_iso_date(day).is_some_and(|day| self.options.bounds.contains(day))
            })
            .cloned()
            .unwrap_or_else(|| self.preferred())
    }
    fn preferred(&self) -> ISODate {
        let first = format!("{}-01", self.root.month);
        let end = date::end_of_month(&format!(
            "{}-01",
            month_add(&self.root.month, self.month_count() as i64 - 1)
        ));
        let visible = |d: &str| {
            d >= first.as_str()
                && d <= end.as_str()
                && parse_iso_date(d).is_some_and(|d| !self.blocked(d))
        };
        if let Some(day) = self.root.value.dates().iter().find(|d| visible(d)) {
            return day.clone();
        }
        if let Some(day) = self.today.as_ref().filter(|d| visible(d)) {
            return day.clone();
        }
        let start = parse_iso_date(&first)
            .map(|d| self.options.bounds.clamp(d))
            .and_then(date::to_iso_date)
            .unwrap_or_else(|| first.clone());
        let mut day = start.clone();
        while day <= end {
            if visible(&day) {
                return day;
            }
            let next = date::add_days(&day, 1);
            if next == day {
                break;
            }
            day = next;
        }
        start
    }
}

type Picked = Rc<dyn Fn(Option<InputEvent>)>;

/// Shared calendar operations and state for its parts.
pub struct CalendarApi {
    context: PrimitiveContext<Self>,
    value: Change<CalendarStore, &'static str, CalendarValue>,
    month: Change<CalendarStore, &'static str, ISOMonth>,
    pending: RefCell<Option<PendingDayFocus>>,
    picked: RefCell<Option<Picked>>,
}

impl std::fmt::Debug for CalendarApi {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CalendarApi")
            .field("context", &self.context)
            .field("pending", &self.pending)
            .finish_non_exhaustive()
    }
}

#[derive(Debug)]
struct PendingDayFocus {
    date: ISODate,
    keyboard_origin: Option<FocusHandle>,
}

/// Core definition of the Calendar primitive.
pub type CalendarPrimitive = CalendarApi;

impl CalendarApi {
    /// Upstream Calendar option schema.
    #[must_use]
    pub fn options() -> PropSchema {
        use PropKind::{Boolean, Callback, List, Number, String as Text, Value};
        let mut schema = PropSchema::default();
        for (kind, names) in [
            (
                Text,
                &[
                    "mode",
                    "month",
                    "defaultMonth",
                    "min",
                    "max",
                    "pageBy",
                    "locale",
                    "weekdayFormat",
                    "monthFormat",
                    "today",
                    "timeZone",
                ][..],
            ),
            (
                Number,
                &["months", "weekStartsOn", "minDays", "maxDays"][..],
            ),
            (
                Boolean,
                &[
                    "disabled",
                    "readOnly",
                    "deselectable",
                    "fixedWeeks",
                    "showOutsideDays",
                    "allowUnavailable",
                    "debug",
                ][..],
            ),
            (List, &["value", "defaultValue", "unavailable"][..]),
            (
                Callback,
                &[
                    "onValueChange",
                    "onMonthChange",
                    "onFocusedChange",
                    "onAnchorChange",
                ][..],
            ),
            (Value, &["controller"][..]),
        ] {
            for name in names {
                schema = schema.with(name, kind);
            }
        }
        schema
    }

    /// Slots exposed to GPUI and other primitive integrations.
    #[must_use]
    pub fn slots() -> SlotFactory<Self> {
        SlotFactory::default()
            .slot(Self::slot())
            .slot(CalendarHeadingPart::slot())
            .slot(CalendarPreviousPart::slot())
            .slot(CalendarNextPart::slot())
            .slot(CalendarGridPart::slot())
            .slot(CalendarWeekdaysPart::slot())
            .slot(CalendarWeekdayPart::slot())
            .slot(CalendarWeekPart::slot())
            .slot(CalendarDayPart::slot())
            .slot(CalendarMonthSelectPart::slot())
            .slot(CalendarYearSelectPart::slot())
    }
}

impl Primitive for CalendarApi {
    const NAME: &'static str = "calendar";
    type Options = CalendarOptions;
    type State = CalendarStore;
    type Key = &'static str;

    fn options() -> PropSchema {
        Self::options()
    }
    fn slots() -> SlotFactory<Self> {
        Self::slots()
    }
    fn controller(o: &CalendarOptions) -> Option<Controller<Self>> {
        o.controller.as_ref().map(|c| c.0.clone())
    }
    fn controlled(o: &Self::Options, mut visit: impl FnMut(&'static str, bool, bool)) {
        visit("value", o.value.is_some(), o.default_value.is_some());
        visit("month", o.month.is_some(), o.default_month.is_some());
    }

    fn state(o: &CalendarOptions) -> CalendarStore {
        let value = o
            .value
            .as_ref()
            .or(o.default_value.as_ref())
            .map_or_else(|| CalendarValue::empty(o.mode), |v| v.normalize(o.mode));
        let month = configured_month(o.month.as_ref())
            .or_else(|| configured_month(o.default_month.as_ref()))
            .or_else(|| value.dates().first().map(|d| month_of(d)))
            .unwrap_or_else(|| {
                let today = o
                    .today
                    .as_deref()
                    .and_then(parse_iso_date)
                    .or_else(|| parse_iso_date(&date::today_date(o.time_zone.as_deref())))
                    .unwrap_or(
                        Date::from_calendar_date(1970, Month::January, 1).unwrap_or(Date::MIN),
                    );
                civil_month(bounds(o).clamp(today))
            });
        CalendarStore {
            root: CalendarState {
                value,
                month,
                mode: o.mode,
                disabled: o.disabled,
                read_only: o.read_only,
                focused: None,
                anchor: None,
            },
            options: Rc::new(CalendarSettings::from(o)),
            hover: None,
            today: o.today.clone().filter(|d| date::is_iso_date(d.as_str())),
        }
    }
    fn project(
        o: &CalendarOptions,
        current: &CalendarStore,
    ) -> StatePatch<CalendarStore, Self::Key> {
        let mut patch = StatePatch::default();
        let mode_changed = current.root.mode != o.mode;
        if let Some(value) = o
            .value
            .as_ref()
            .or(mode_changed.then_some(&current.root.value))
        {
            patch.set(
                "value",
                |s: &mut CalendarStore| &mut s.root.value,
                value.normalize(o.mode),
            );
        }
        if mode_changed {
            patch.set("anchor", |s| &mut s.root.anchor, None);
            patch.set("hover", |s| &mut s.hover, None);
        }
        if let Some(month) = configured_month(o.month.as_ref()) {
            patch.set("month", |s| &mut s.root.month, month);
        }
        patch.set("mode", |s| &mut s.root.mode, o.mode);
        patch.set("disabled", |s| &mut s.root.disabled, o.disabled);
        patch.set("readOnly", |s| &mut s.root.read_only, o.read_only);
        patch.set(
            "options",
            |s| &mut s.options,
            Rc::new(CalendarSettings::from(o)),
        );
        if let Some(today) = &o.today {
            patch.set(
                "today",
                |s| &mut s.today,
                date::is_iso_date(today.as_str()).then(|| today.clone()),
            );
        }
        patch
    }
    fn setup(c: &PrimitiveContext<Self>) -> Self {
        let value = create_change(
            c.store().clone(),
            "value",
            |s| &s.root.value,
            |s, v| s.root.value = v,
        );
        let month = create_change(
            c.store().clone(),
            "month",
            |s| &s.root.month,
            |s, m| s.root.month = m,
        );
        value.sync(
            c.options()
                .value
                .as_ref()
                .map(|v| v.normalize(c.options().mode)),
        );
        month.sync(configured_month(c.options().month.as_ref()));
        Self {
            context: c.clone(),
            value,
            month,
            pending: RefCell::new(None),
            picked: RefCell::default(),
        }
    }
    fn sync(&self, _: &CalendarOptions, c: &PrimitiveContext<Self>) {
        let o = c.options();
        self.value
            .sync(o.value.as_ref().map(|v| v.normalize(o.mode)));
        self.month.sync(configured_month(o.month.as_ref()));
    }
}
fn configured_month(month: Option<&ISOMonth>) -> Option<ISOMonth> {
    month.filter(|m| is_month(m)).cloned()
}

impl CalendarApi {
    /// Reads the current selection.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> CalendarValue {
        self.context.store().get().root.value
    }

    /// Requests a selectable value in the calendar's mode.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        value: CalendarValue,
        options: CalendarChangeOptions<CalendarValueChangeReason>,
        cx: &mut App,
    ) -> bool {
        let s = self.context.store().get();
        let normalized = value.normalize(s.root.mode);
        if s.root.disabled
            || s.root.read_only
            || value.dates().iter().any(|day| {
                !normalized.dates().contains(day)
                    || parse_iso_date(day).is_none_or(|d| s.blocked(d))
            })
            || matches!(&normalized, CalendarValue::Range(Some([a,b])) if s.range_for(a,b).is_none())
        {
            return false;
        }
        self.request_value(normalized, options, cx)
    }

    fn request_value(
        &self,
        value: CalendarValue,
        options: CalendarChangeOptions<CalendarValueChangeReason>,
        cx: &mut App,
    ) -> bool {
        let accepted = self.value.request(
            value,
            reason(options, CalendarValueChangeReason::Imperative),
            |v, d| {
                if let Some(cb) = &self.context.options().on_value_change {
                    cb(v.clone(), d);
                }
            },
        );
        if accepted {
            self.context.notify(cx);
        }
        accepted
    }

    /// Reads the first visible month.
    #[must_use]
    #[doc(alias = "getMonth")]
    pub fn get_month(&self) -> ISOMonth {
        self.context.store().get().root.month
    }

    /// Requests a valid ISO month as the first month.
    #[doc(alias = "setMonth")]
    pub fn set_month(
        &self,
        month: ISOMonth,
        options: CalendarChangeOptions<CalendarMonthChangeReason>,
        cx: &mut App,
    ) -> bool {
        if !is_month(&month) {
            return false;
        }
        let accepted = self.month.request(
            month,
            reason(options, CalendarMonthChangeReason::Imperative),
            |m, d| {
                if let Some(cb) = &self.context.options().on_month_change {
                    cb(m.clone(), d);
                }
            },
        );
        if accepted {
            self.context.notify(cx);
        }
        accepted
    }

    fn step_month(
        &self,
        direction: i64,
        options: CalendarChangeOptions<CalendarMonthChangeReason>,
        cx: &mut App,
    ) -> bool {
        let step = self.context.store().get().step(direction);
        !step.disabled && self.set_month(step.month, options, cx)
    }

    /// Requests the preceding month or page.
    pub fn previous(
        &self,
        options: CalendarChangeOptions<CalendarMonthChangeReason>,
        cx: &mut App,
    ) -> bool {
        self.step_month(-1, options, cx)
    }

    /// Requests the following month or page.
    pub fn next(
        &self,
        options: CalendarChangeOptions<CalendarMonthChangeReason>,
        cx: &mut App,
    ) -> bool {
        self.step_month(1, options, cx)
    }

    fn set_anchor(
        &self,
        anchor: Option<ISODate>,
        event: Option<InputEvent>,
        why: CalendarAnchorChangeReason,
        cx: &mut App,
    ) -> bool {
        if anchor != self.context.store().get().root.anchor
            && !dispatch(
                anchor.clone(),
                reason(
                    ChangeOptions {
                        reason: Some(why),
                        event,
                    },
                    why,
                ),
                self.context.options().on_anchor_change.as_ref(),
            )
        {
            return false;
        }
        self.context
            .store()
            .update(vec!["anchor", "hover"], false, |s| {
                s.hover.clone_from(&anchor);
                s.root.anchor = anchor;
            });
        self.context.notify(cx);
        true
    }

    fn hover(&self, day: Option<ISODate>, cx: &mut App) {
        if self.context.store().get().root.anchor.is_some()
            && self.context.store().update(vec!["hover"], false, |s| {
                s.hover = day.or_else(|| s.root.focused.clone())
            })
        {
            self.context.notify(cx);
        }
    }

    fn pick(&self, day: &str, event: Option<InputEvent>, cx: &mut App) {
        let s = self.context.store().get();
        if s.root.disabled || s.root.read_only || parse_iso_date(day).is_none_or(|d| s.blocked(d)) {
            return;
        }
        let value = match s.root.value {
            CalendarValue::Single(ref selected) => CalendarValue::Single(
                (!(s.options.deselectable && selected.as_deref() == Some(day)))
                    .then(|| day.to_owned()),
            ),
            CalendarValue::Multiple(mut days) => {
                if let Ok(index) = days.binary_search_by(|d| d.as_str().cmp(day)) {
                    days.remove(index);
                } else {
                    days.push(day.to_owned());
                    days.sort_unstable();
                }
                CalendarValue::Multiple(days)
            }
            CalendarValue::Range(_) => {
                let Some(ref anchor) = s.root.anchor else {
                    self.set_anchor(
                        Some(day.to_owned()),
                        event,
                        CalendarAnchorChangeReason::ItemPress,
                        cx,
                    );
                    return;
                };
                let endpoints = s.range_for(anchor, day);
                if endpoints.is_some() {
                    if !self.set_anchor(
                        None,
                        event.clone(),
                        CalendarAnchorChangeReason::ItemPress,
                        cx,
                    ) {
                        return;
                    }
                } else {
                    self.hover(Some(day.to_owned()), cx);
                    return;
                }
                CalendarValue::Range(endpoints)
            }
        };
        let accepted = self.request_value(
            value.clone(),
            ChangeOptions {
                reason: Some(CalendarValueChangeReason::ItemPress),
                event: event.clone(),
            },
            cx,
        );
        let picked = self.picked.borrow().clone();
        if matches!(
            value,
            CalendarValue::Single(Some(_)) | CalendarValue::Range(Some(_))
        ) && (accepted || self.get_value() == value)
            && let Some(picked) = picked
        {
            picked(event);
            self.context.notify(cx);
        }
    }

    fn reveal(
        &self,
        date: &str,
        why: CalendarMonthChangeReason,
        event: Option<InputEvent>,
        cx: &mut App,
    ) {
        let s = self.context.store().get();
        let Some(target) = month_to_show(date, &s.root.month, s.month_count(), s.options.page_by)
        else {
            return;
        };
        self.set_month(
            target,
            ChangeOptions {
                reason: Some(why),
                event,
            },
            cx,
        );
    }

    fn focus_day(
        &self,
        day: ISODate,
        why: CalendarFocusedChangeReason,
        event: Option<InputEvent>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let s = self.context.store().get();
        if s.root.disabled || parse_iso_date(&day).is_none_or(|day| !s.options.bounds.contains(day))
        {
            return false;
        }
        if s.root.focused.as_ref() != Some(&day) {
            if !dispatch(
                day.clone(),
                reason(
                    ChangeOptions {
                        reason: Some(why),
                        event: event.clone(),
                    },
                    why,
                ),
                self.context.options().on_focused_change.as_ref(),
            ) {
                return false;
            }
            self.context.store().update(vec!["focused"], false, |s| {
                s.root.focused = Some(day.clone())
            });
        }
        let month_reason = match why {
            CalendarFocusedChangeReason::ItemPress => CalendarMonthChangeReason::ItemPress,
            CalendarFocusedChangeReason::ListNavigation => {
                CalendarMonthChangeReason::ListNavigation
            }
            _ => CalendarMonthChangeReason::Imperative,
        };
        let keyboard_origin = (why == CalendarFocusedChangeReason::ListNavigation)
            .then(|| window.focused(cx))
            .flatten();
        self.reveal(&day, month_reason, event, cx);
        self.land(&day, keyboard_origin, window, cx);
        self.context.notify(cx);
        true
    }

    fn take_pending_day(&self, day: &str, window: &Window) -> Option<PendingDayFocus> {
        let mut pending = self.pending.borrow_mut();
        if pending.as_ref()?.date != day {
            return None;
        }
        pending.take().filter(|request| {
            request
                .keyboard_origin
                .as_ref()
                .is_none_or(|origin| origin.is_focused(window))
        })
    }

    fn land(
        &self,
        day: &str,
        keyboard_origin: Option<FocusHandle>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(part) = self.context.parts().get("day", day)
            && part.focus().is_rendered(window)
            && part
                .props::<CalendarDayProps>()
                .is_some_and(|p| month_of(day) == month_at_offset(&self.get_month(), p.offset))
        {
            self.pending.borrow_mut().take();
            part.focus().focus(window, cx);
        } else {
            *self.pending.borrow_mut() = Some(PendingDayFocus {
                date: day.to_owned(),
                keyboard_origin,
            });
        }
    }

    /// Focuses the supplied day (clamped to the limits), or the current tab stop.
    pub fn focus(&self, date: Option<&str>, window: &mut Window, cx: &mut App) {
        let s = self.context.store().get();
        if s.root.disabled {
            return;
        }
        if let Some(day) = date {
            if let Some(day) = parse_iso_date(day)
                .map(|d| s.options.bounds.clamp(d))
                .and_then(date::to_iso_date)
            {
                self.focus_day(
                    day,
                    CalendarFocusedChangeReason::Imperative,
                    None,
                    window,
                    cx,
                );
            }
        } else {
            let day = s.tab_stop();
            self.land(&day, None, window, cx);
        }
    }
}

/// A controller attached to a Calendar.
#[derive(Clone, Debug, Default)]
pub struct CalendarController(Controller<CalendarApi>);

/// Creates a handle to pass in the root's `controller` option.
#[must_use]
#[doc(alias = "createCalendarController")]
pub fn create_calendar_controller() -> CalendarController {
    CalendarController(create_controller())
}

impl CalendarController {
    /// Current selection, when a calendar is attached.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> Option<CalendarValue> {
        self.0.instance().map(|i| i.get_value())
    }
    /// First visible month, when a calendar is attached.
    #[must_use]
    #[doc(alias = "getMonth")]
    pub fn get_month(&self) -> Option<ISOMonth> {
        self.0.instance().map(|i| i.get_month())
    }
    /// Requests a new selectable value.
    ///
    /// Only Date Picker has a clear button.
    ///
    /// ```compile_fail,E0308
    /// use gpui_ui_sdk::{calendar::*, date_picker::DatePickerValueChangeReason};
    /// # fn clear(cx: &mut gpui::App) {
    /// create_calendar_controller().set_value(CalendarValue::Single(None), CalendarChangeOptions {
    ///     reason: Some(DatePickerValueChangeReason::ClearPress),
    ///     event: None,
    /// }, cx);
    /// # }
    /// ```
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        value: CalendarValue,
        options: CalendarChangeOptions<CalendarValueChangeReason>,
        cx: &mut App,
    ) -> bool {
        self.0
            .for_action("setValue")
            .is_some_and(|i| i.set_value(value, options, cx))
    }
    /// Requests a new month.
    ///
    /// Only Date Picker has presets.
    ///
    /// ```compile_fail,E0308
    /// use gpui_ui_sdk::{calendar::*, date_picker::DatePickerMonthChangeReason};
    /// # fn preset(cx: &mut gpui::App) {
    /// create_calendar_controller().set_month("2026-10".into(), CalendarChangeOptions {
    ///     reason: Some(DatePickerMonthChangeReason::PresetPress),
    ///     event: None,
    /// }, cx);
    /// # }
    /// ```
    #[doc(alias = "setMonth")]
    pub fn set_month(
        &self,
        month: ISOMonth,
        options: CalendarChangeOptions<CalendarMonthChangeReason>,
        cx: &mut App,
    ) -> bool {
        self.0
            .for_action("setMonth")
            .is_some_and(|i| i.set_month(month, options, cx))
    }
    /// Requests the preceding month or page.
    pub fn previous(
        &self,
        options: CalendarChangeOptions<CalendarMonthChangeReason>,
        cx: &mut App,
    ) -> bool {
        self.0
            .for_action("previous")
            .is_some_and(|i| i.previous(options, cx))
    }
    /// Requests the following month or page.
    pub fn next(
        &self,
        options: CalendarChangeOptions<CalendarMonthChangeReason>,
        cx: &mut App,
    ) -> bool {
        self.0
            .for_action("next")
            .is_some_and(|i| i.next(options, cx))
    }
    pub(crate) fn set_pick_hook(&self, picked: Picked) {
        if let Some(instance) = self.0.instance() {
            instance.picked.replace(Some(picked));
        }
    }

    /// Resolve after the popup has mounted its days. A new opening discards
    /// the previous session's focused day even when content stayed mounted.
    pub(crate) fn preferred_day_focus(&self) -> Option<FocusHandle> {
        let instance = self.0.instance()?;
        let day = instance.get().preferred();
        instance
            .context
            .parts()
            .get("day", &day)
            .map(|part| part.focus().clone())
    }

    pub(crate) fn sync_anchor(&self, anchor: Option<ISODate>, cx: &mut App) {
        if let Some(instance) = self.0.instance()
            && instance.get().root.anchor != anchor
        {
            instance.set_anchor(anchor, None, CalendarAnchorChangeReason::ItemPress, cx);
        }
    }

    /// Focuses a date or the current tab stop.
    pub fn focus(&self, date: Option<&str>, window: &mut Window, cx: &mut App) {
        if let Some(i) = self.0.for_action("focus") {
            i.focus(date, window, cx);
        }
    }
}

/// Calendar root containing app-rendered slots.
pub type Calendar = Root<CalendarApi>;
impl RootPart for CalendarApi {
    fn prepare(options: &mut CalendarOptions, scope: &crate::kernel::Scope) {
        options.disabled |= crate::field::Around::find(scope, None, None)
            .props()
            .disabled;
    }
}

impl PartSpec for CalendarApi {
    type Primitive = Self;
    type Props = ();
    type State = CalendarState;
    fn slot() -> SlotDefinition<Self, (), CalendarState> {
        SlotDefinition::<Self, (), _>::new("root", |s: &CalendarStore, _| s.root.clone())
            .attrs(|s, _| Attrs {
                disabled: s.root.disabled,
                ..Default::default()
            })
            .bind_native(|p, _, cx| {
                let instance = Rc::downgrade(&p.instance);
                cx.defer(move |cx| {
                    if let Some(instance) = instance.upgrade() {
                        let options = instance.context.options();
                        if options.today.is_none() {
                            let today = date::today_date(options.time_zone.as_deref());
                            if instance
                                .context
                                .store()
                                .update(vec!["today"], false, |s| s.today = Some(today))
                            {
                                instance.context.notify(cx);
                            }
                        }
                    }
                });
                crate::kernel::Subscription::new(|| {})
            })
    }
}

macro_rules! options {
    ($($(#[$attr:meta])* $name:ident : $ty:ty => $doc:literal),* $(,)?) => {$(
        $(#[$attr])*
        #[doc = $doc]
        #[must_use]
        pub fn $name(self, value: $ty) -> Self { self.set(|o| o.$name = value) }
    )*};
}
macro_rules! optional {
    ($($(#[$attr:meta])* $name:ident : $ty:ty => $doc:literal),* $(,)?) => {$(
        $(#[$attr])*
        #[doc = $doc]
        #[must_use]
        pub fn $name(self, value: $ty) -> Self { self.set(|o| o.$name = Some(value)) }
    )*};
}
macro_rules! text_options {
    ($($(#[$attr:meta])* $name:ident => $doc:literal),* $(,)?) => {$(
        $(#[$attr])*
        #[doc = $doc]
        #[must_use]
        pub fn $name(self, value: impl Into<String>) -> Self { self.set(|o| o.$name = Some(value.into())) }
    )*};
}
macro_rules! callbacks {
    ($($(#[$attr:meta])* $name:ident ($ty:ty,$reason:ty) => $doc:literal),* $(,)?) => {$(
        $(#[$attr])*
        #[doc = $doc]
        #[must_use]
        pub fn $name(self, callback: impl Fn($ty, &mut ChangeDetails<$reason, InputEvent>) + 'static) -> Self {
            self.set(|o| o.$name = Some(Rc::new(callback)))
        }
    )*};
}

impl Calendar {
    /// Creates a calendar with default settings.
    #[must_use]
    #[track_caller]
    #[expect(clippy::new_without_default, reason = "the caller identifies the part")]
    pub fn new() -> Self {
        Self::make(CalendarOptions::default())
    }

    /// Creates a calendar with the provided settings.
    #[must_use]
    #[track_caller]
    pub fn with_options(options: CalendarOptions) -> Self {
        Self::make(options)
    }

    options!(
        mode: CalendarMode => "Selects the value shape.",
        #[doc(alias = "pageBy")]
        page_by: CalendarPageBy => "Selects whether steps advance by a month or a page.",
        disabled: bool => "Blocks interaction.",
        #[doc(alias = "readOnly")]
        read_only: bool => "Allows navigation but prevents value writes.",
        #[doc(alias = "fixedWeeks")]
        fixed_weeks: bool => "Keeps six rows in every month.",
        #[doc(alias = "showOutsideDays")]
        show_outside_days: bool => "Shows dates from the months at the edges of the view.",
        deselectable: bool => "Allows a press to clear the selected single day.",
        #[doc(alias = "allowUnavailable")]
        allow_unavailable: bool => "Allows unavailable days inside a selected range.",
        debug: bool => "Enables diagnostics.",
    );
    optional!(
        value: CalendarValue => "Controls the selected value.",
        #[doc(alias = "defaultValue")]
        default_value: CalendarValue => "Sets the initial selected value.",
        months: usize => "Sets the number of displayed months.",
        #[doc(alias = "weekStartsOn")]
        week_starts_on: u32 => "Overrides the locale's first day of the week.",
        #[doc(alias = "weekdayFormat")]
        weekday_format: WeekdayWidth => "Formats the weekday headers.",
        #[doc(alias = "monthFormat")]
        month_format: NameWidth => "Formats the month names.",
        #[doc(alias = "minDays")]
        min_days: u32 => "Sets the minimum inclusive range length.",
        #[doc(alias = "maxDays")]
        max_days: u32 => "Sets the maximum inclusive range length.",
        controller: CalendarController => "Attaches an external controller.",
    );
    text_options!(
        month => "Controls the first visible ISO month.",
        #[doc(alias = "defaultMonth")]
        default_month => "Sets the initial visible ISO month.",
        min => "Sets the earliest selectable ISO day.",
        max => "Sets the latest selectable ISO day.",
        today => "Marks today's ISO date.",
        locale => "Sets the locale for labels and week starts.",
        #[doc(alias = "timeZone")]
        time_zone => "Sets the zone used to find today's date.",
    );
    callbacks!(
        #[doc(alias = "onValueChange")]
        on_value_change(CalendarValue,CalendarValueChangeReason) => "Observes or cancels a proposed value.",
        #[doc(alias = "onMonthChange")]
        on_month_change(ISOMonth,CalendarMonthChangeReason) => "Observes or cancels a proposed month.",
        #[doc(alias = "onFocusedChange")]
        on_focused_change(ISODate,CalendarFocusedChangeReason) => "Observes or cancels a proposed focus move.",
        #[doc(alias = "onAnchorChange")]
        on_anchor_change(Option<ISODate>,CalendarAnchorChangeReason) => "Observes or cancels a proposed anchor.",
    );
    /// Configures the unavailable date rules.
    #[must_use]
    pub fn unavailable(self, rules: impl IntoIterator<Item = DateMatcher>) -> Self {
        self.set(|o| o.unavailable = Rc::new(rules.into_iter().collect()))
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "calendar")))]
mod tests;

impl crate::agent::Control for Rc<crate::kernel::PrimitiveInstance<CalendarApi>> {
    fn name(&self) -> (&str, &str) {
        ("calendar", self.id())
    }

    fn inspect(&self) -> crate::agent::State {
        let state = self.get().root;
        let mut result = crate::agent::State {
            value: match state.value {
                CalendarValue::Single(v) => serde_json::json!(v),
                CalendarValue::Multiple(v) => serde_json::json!(v),
                CalendarValue::Range(v) => serde_json::json!(v),
            },
            ..Default::default()
        };
        if !state.disabled {
            if !state.read_only {
                result.actions.push("setValue");
            }
            result.actions.extend(["setMonth", "previous", "next"]);
        }
        result.properties.extend([
            ("month".into(), serde_json::json!(state.month)),
            ("disabled".into(), serde_json::json!(state.disabled)),
            ("readOnly".into(), serde_json::json!(state.read_only)),
            ("focused".into(), serde_json::json!(state.focused)),
            ("anchor".into(), serde_json::json!(state.anchor)),
        ]);
        result
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[serde_json::Value],
        cx: &mut gpui::Context<Self>,
    ) -> Result<(), String> {
        if self.get().root.disabled {
            return Err("Calendar is disabled".into());
        }
        let ok = match (action, args) {
            ("setValue", [arg]) => {
                let value = match arg {
                    serde_json::Value::Null => CalendarValue::empty(self.get().root.mode),
                    serde_json::Value::String(day) => CalendarValue::Single(Some(day.clone())),
                    serde_json::Value::Array(days) => CalendarValue::Multiple(
                        days.iter()
                            .map(|day| day.as_str().map(str::to_owned))
                            .collect::<Option<Vec<_>>>()
                            .ok_or("Expected ISO dates")?,
                    ),
                    _ => return Err("Expected an ISO date or an array of ISO dates".into()),
                };
                self.set_value(value, Default::default(), cx)
            }
            ("setMonth", [serde_json::Value::String(month)]) => {
                self.set_month(month.clone(), Default::default(), cx)
            }
            ("previous", []) => self.previous(Default::default(), cx),
            ("next", []) => self.next(Default::default(), cx),
            _ => return Err("Expected setValue, setMonth, previous, or next".into()),
        };
        ok.then_some(())
            .ok_or_else(|| "Calendar change was refused".into())
    }
}
