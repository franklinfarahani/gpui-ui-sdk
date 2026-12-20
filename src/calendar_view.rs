use crate::calendar::{
    CalendarKey, DateBounds, DateMatcher, GridOptions, RangeRules, Selection, allowed_range,
    grid_weeks, move_date,
};
use crate::kernel::{ChangeDetails, ChangeReason, ChangeSource, EventDetails, dispatch};
use crate::theme::Palette;
use crate::{Select, SelectionChanged, navigation::Item};
use crate::{
    agent::{Control, State},
    date::{
        DateTimeFormatOptions, MonthFormat, NameWidth, NumericFormat, WeekdayWidth,
        first_day_of_week, format_date, format_date_range, month_names, to_iso_date, weekday_names,
    },
    dates::utility::parse_iso_date,
    forms::{FormControl, FormValue, Violation},
};
use gpui::{
    App, Bounds, Context, Div, Element, ElementId, EventEmitter, FocusHandle, Focusable,
    GlobalElementId, InspectorElementId, IntoElement, KeyDownEvent, LayoutId, MouseButton, Pixels,
    Render, Role, SharedString, Stateful, Window,
    accesskit::{Action, AriaCurrent, Node},
    div,
    prelude::*,
    px, rgb,
};
use serde_json::{Value, json};

fn iso(date: Date) -> String {
    to_iso_date(date).unwrap_or_default()
}
use std::{collections::HashMap, rc::Rc};
use time::{Date, Month, Weekday};

const WEEKDAYS: [&str; 7] = ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"];

/// Display and interaction settings for a native calendar.
pub struct DatePickerCalendarOptions {
    /// First weekday shown in each week.
    pub week_start: Weekday,
    /// Keep six rows in each month.
    pub fixed_weeks: bool,
    /// Show neighboring dates around the outer months.
    pub show_outside_days: bool,
    /// Number of consecutive visible months. Zero is treated as one.
    pub months: u8,
    /// Advance by the visible month count when paging the calendar.
    pub page_by_view: bool,
    /// Reverse the month order and the horizontal direction within each grid.
    pub rtl: bool,
    /// Disable user focus, navigation, and selection.
    pub disabled: bool,
    /// Permit user navigation while keeping the selection unchanged.
    pub read_only: bool,
    /// Let pressing the currently selected single day clear the value.
    pub deselectable: bool,
    /// Rules for choosing a range end.
    pub range_rules: RangeRules,
    /// Return true for dates that cannot be selected.
    pub unavailable: Option<Box<dyn Fn(Date) -> bool>>,
    /// Format the visible weekday header.
    pub weekday_label: fn(Weekday) -> SharedString,
    /// Show month and year selectors in place of the heading.
    pub month_year_selects: bool,
    /// Format each month option in the selector.
    pub month_option: fn(Month) -> SharedString,
    /// Format the visible month and year heading.
    pub month_label: fn(Date) -> SharedString,
    /// Format the full accessible date label.
    pub date_label: fn(Date) -> SharedString,
    /// Format the full accessible weekday name.
    pub weekday_name: fn(Weekday) -> SharedString,
    /// Format the full accessible month and year name.
    pub month_name: fn(Date) -> SharedString,
    /// Accessible name for the previous-month button.
    pub previous_label: SharedString,
    /// Accessible name for the next-month button.
    pub next_label: SharedString,
    /// Date to mark as today.
    pub today: Option<Date>,
}

impl std::fmt::Debug for DatePickerCalendarOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DatePickerCalendarOptions")
            .field("week_start", &self.week_start)
            .field("fixed_weeks", &self.fixed_weeks)
            .field("show_outside_days", &self.show_outside_days)
            .field("months", &self.months)
            .field("page_by_view", &self.page_by_view)
            .field("rtl", &self.rtl)
            .field("disabled", &self.disabled)
            .field("read_only", &self.read_only)
            .field("deselectable", &self.deselectable)
            .field("range_rules", &self.range_rules)
            .field("weekday_label", &self.weekday_label)
            .field("month_year_selects", &self.month_year_selects)
            .field("month_option", &self.month_option)
            .field("month_label", &self.month_label)
            .field("date_label", &self.date_label)
            .field("weekday_name", &self.weekday_name)
            .field("month_name", &self.month_name)
            .field("previous_label", &self.previous_label)
            .field("next_label", &self.next_label)
            .field("today", &self.today)
            .finish_non_exhaustive()
    }
}

impl Default for DatePickerCalendarOptions {
    fn default() -> Self {
        Self {
            week_start: Weekday::Sunday,
            fixed_weeks: true,
            show_outside_days: false,
            months: 1,
            page_by_view: false,
            rtl: false,
            disabled: false,
            read_only: false,
            deselectable: false,
            range_rules: RangeRules::default(),
            unavailable: None,
            weekday_label: english_weekday_short,
            month_year_selects: false,
            month_option: english_month_option,
            month_label: english_month,
            date_label: english_date,
            weekday_name: english_weekday_long,
            month_name: english_month,
            previous_label: "Previous month".into(),
            next_label: "Next month".into(),
            today: None,
        }
    }
}

impl DatePickerCalendarOptions {
    /// Marks a day unavailable when it matches any of the supplied rules.
    #[must_use]
    pub fn with_unavailable_dates(mut self, rules: impl IntoIterator<Item = DateMatcher>) -> Self {
        let rules: Vec<_> = rules.into_iter().collect();
        self.unavailable = (!rules.is_empty())
            .then(|| Box::new(move |date| rules.iter().any(|rule| rule.matches(date))) as _);
        self
    }
}

fn english_weekday_short(day: Weekday) -> SharedString {
    WEEKDAYS[day.number_days_from_sunday() as usize].into()
}

fn english_weekday_long(day: Weekday) -> SharedString {
    day.to_string().into()
}

fn english_month_option(month: Month) -> SharedString {
    month.to_string().into()
}

fn english_date(date: Date) -> SharedString {
    format!(
        "{}, {} {}, {}",
        date.weekday(),
        date.month(),
        date.day(),
        date.year()
    )
    .into()
}

pub(crate) fn calendar_date_label(
    options: &DatePickerCalendarOptions,
    locale: Option<&str>,
    date: Date,
) -> SharedString {
    if let Some(locale) = locale
        && std::ptr::fn_addr_eq(options.date_label, english_date as fn(Date) -> SharedString)
    {
        return format_date(&iso(date), Some(locale), None).into();
    }
    (options.date_label)(date)
}

fn english_month(date: Date) -> SharedString {
    format!("{} {}", date.month(), date.year()).into()
}

fn month_range_label(first: Date, last: Date, format: fn(Date) -> SharedString) -> SharedString {
    let start = format(first);
    if first == last {
        return start;
    }
    let end = format(last);
    let year = format!(" {}", last.year());
    let start = if first.year() == last.year() && end.ends_with(&year) {
        start.strip_suffix(&year).unwrap_or(start.as_ref())
    } else {
        start.as_ref()
    };
    format!("{start} – {end}").into()
}

fn month_index(date: Date) -> i32 {
    date.year() * 12 + i32::from(u8::from(date.month())) - 1
}

fn date_in_month(index: i32, day: u8) -> Date {
    let index = index.clamp(month_index(Date::MIN), month_index(Date::MAX));
    let year = index.div_euclid(12);
    let month = Month::try_from((index.rem_euclid(12) + 1) as u8).unwrap();
    Date::from_calendar_date(year, month, day.min(month.length(year))).unwrap()
}

fn selected_date(selection: &Selection, visible: impl Fn(Date) -> bool) -> Option<Date> {
    match selection {
        Selection::Single(date) => date.filter(|&date| visible(date)),
        Selection::Multiple(dates) => dates.iter().copied().find(|&date| visible(date)),
        Selection::Range { value, anchor } => anchor.filter(|&date| visible(date)).or_else(|| {
            value.and_then(|(start, end)| [start, end].into_iter().find(|&date| visible(date)))
        }),
    }
}

/// A date, set of dates or completed range was committed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct DateChanged(pub Selection);

type CalendarChange<T> = Box<dyn Fn(&T, &mut ChangeDetails<ChangeReason>, &mut App)>;

fn accepts<T>(
    handler: &Option<CalendarChange<T>>,
    value: &T,
    reason: ChangeReason,
    source: ChangeSource,
    cx: &mut App,
) -> bool {
    !handler.as_ref().is_some_and(|handler| {
        dispatch(
            value,
            EventDetails {
                reason,
                source,
                event: None,
            },
            |value, details| handler(value, details, cx),
        )
    })
}

/// The date-specific state used by a rendered calendar day.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct CalendarDayState {
    /// Whether this date belongs to a displayed month.
    pub visible: bool,
    /// Whether the day is the calendar's current keyboard stop.
    pub active: bool,
    /// Whether the day is in the selection or range preview.
    pub selected: bool,
    /// Whether the day is a selected endpoint or single date.
    pub endpoint: bool,
    /// Whether the day can take focus.
    pub focusable: bool,
    /// Whether the day is unavailable for selection.
    pub unavailable: bool,
    /// Whether navigation is permitted without changing the value.
    pub read_only: bool,
    /// Whether the day is marked as today.
    pub today: bool,
    /// Whether the day starts the displayed range.
    pub range_start: bool,
    /// Whether the day ends a displayed range of more than one day.
    pub range_end: bool,
    /// The accessible label for the date.
    pub label: SharedString,
    /// The day number formatted for the calendar's locale.
    pub text: SharedString,
}

#[derive(Debug)]
struct MonthSelectors {
    month: gpui::Entity<Select>,
    year: gpui::Entity<Select>,
    displayed: Option<Date>,
    bounds: DateBounds,
}

/// A native calendar with one keyboard tab stop for the date grids.
pub(crate) struct Calendar {
    focused_date: Date,
    first_month: i32,
    selectors: Option<MonthSelectors>,
    hovered: Option<Date>,
    options: Rc<DatePickerCalendarOptions>,
    field_disabled: bool,
    locale: Option<String>,
    week_start_override: Option<Weekday>,
    label: SharedString,
    required: bool,
    initial: Selection,
    selection: Selection,
    bounds: DateBounds,
    focus: FocusHandle,
    day_focus: HashMap<Date, FocusHandle>,
    controlled_month: bool,
    controlled_value: bool,
    pending_focus: Option<(i32, Date)>,
    on_month_change: Option<CalendarChange<Date>>,
    on_value_change: Option<CalendarChange<Selection>>,
    on_focused_change: Option<CalendarChange<Date>>,
    on_anchor_change: Option<CalendarChange<Option<Date>>>,
}

impl std::fmt::Debug for Calendar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Calendar")
            .field("focused_date", &self.focused_date)
            .field("first_month", &self.first_month)
            .field("selectors", &self.selectors)
            .field("hovered", &self.hovered)
            .field("options", &self.options)
            .field("field_disabled", &self.field_disabled)
            .field("locale", &self.locale)
            .field("week_start_override", &self.week_start_override)
            .field("label", &self.label)
            .field("required", &self.required)
            .field("initial", &self.initial)
            .field("selection", &self.selection)
            .field("bounds", &self.bounds)
            .field("focus", &self.focus)
            .field("day_focus", &self.day_focus)
            .field("controlled_month", &self.controlled_month)
            .field("controlled_value", &self.controlled_value)
            .field("pending_focus", &self.pending_focus)
            .finish_non_exhaustive()
    }
}

impl Calendar {
    /// Opens the month containing the initial date, clamped to the supplied bounds.
    pub(crate) fn new(
        date: Date,
        selection: Selection,
        bounds: DateBounds,
        cx: &mut Context<Self>,
    ) -> Self {
        let date = bounds.clamp(date);
        let focused_date = selected_date(&selection, |selected| {
            month_index(selected) == month_index(date) && bounds.contains(selected)
        })
        .unwrap_or(date);
        Self {
            focused_date,
            first_month: month_index(focused_date),
            selectors: None,
            hovered: None,
            options: Rc::new(DatePickerCalendarOptions::default()),
            field_disabled: false,
            locale: None,
            week_start_override: None,
            label: "Calendar".into(),
            required: false,
            initial: selection.clone(),
            selection,
            bounds,
            focus: cx.focus_handle(),
            day_focus: HashMap::new(),
            controlled_month: false,
            controlled_value: false,
            pending_focus: None,
            on_month_change: None,
            on_value_change: None,
            on_focused_change: None,
            on_anchor_change: None,
        }
    }

    /// Intercepts month proposals. In controlled mode, apply the month with `set_month`.
    #[must_use]
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "calendar_view")))]
    pub(crate) fn with_month_change_handler(
        mut self,
        controlled: bool,
        handler: impl Fn(&Date, &mut ChangeDetails<ChangeReason>, &mut App) + 'static,
    ) -> Self {
        self.controlled_month = controlled;
        self.on_month_change = Some(Box::new(handler));
        self
    }

    /// Intercepts selection proposals. In controlled mode, apply the value with `set_selection`.
    #[must_use]
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "calendar_view")))]
    pub(crate) fn with_value_change_handler(
        mut self,
        controlled: bool,
        handler: impl Fn(&Selection, &mut ChangeDetails<ChangeReason>, &mut App) + 'static,
    ) -> Self {
        self.controlled_value = controlled;
        self.on_value_change = Some(Box::new(handler));
        self
    }

    /// Intercepts changes to the date targeted by keyboard navigation.
    #[must_use]
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "calendar_view")))]
    pub(crate) fn with_focused_change_handler(
        mut self,
        handler: impl Fn(&Date, &mut ChangeDetails<ChangeReason>, &mut App) + 'static,
    ) -> Self {
        self.on_focused_change = Some(Box::new(handler));
        self
    }

    /// Intercepts changes to the start of a pending range.
    #[must_use]
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "calendar_view")))]
    pub(crate) fn with_anchor_change_handler(
        mut self,
        handler: impl Fn(&Option<Date>, &mut ChangeDetails<ChangeReason>, &mut App) + 'static,
    ) -> Self {
        self.on_anchor_change = Some(Box::new(handler));
        self
    }

    /// Returns the current selection, including a pending range anchor.
    #[must_use]
    pub(crate) fn selection(&self) -> Selection {
        self.selection.clone()
    }

    /// Replaces calendar settings while keeping the focused date visible.
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "calendar_view")))]
    pub(crate) fn set_options(
        &mut self,
        options: DatePickerCalendarOptions,
        cx: &mut Context<Self>,
    ) {
        self.set_shared_options(Rc::new(options), cx);
    }

    pub(crate) fn set_shared_options(
        &mut self,
        options: Rc<DatePickerCalendarOptions>,
        cx: &mut Context<Self>,
    ) {
        self.selectors = None;
        self.options = options;
        self.hovered = None;
        if !self.is_visible(self.focused_date) {
            self.focused_date = self.preferred_date();
        }
        if self.unavailable(self.focused_date) {
            self.focused_date = self.preferred_date();
        }
        cx.notify();
    }

    fn disabled(&self) -> bool {
        self.field_disabled || self.options.disabled
    }

    /// Localizes built-in calendar labels and the default start of the week.
    /// A non-Sunday `DatePickerCalendarOptions::week_start` takes precedence.
    /// Pass `None` to restore the original defaults and keep any custom formatters.
    pub(crate) fn set_locale(&mut self, locale: Option<&str>, cx: &mut Context<Self>) {
        if self.locale.as_deref() != locale {
            self.locale = locale.map(str::to_owned);
            if let Some(selectors) = &mut self.selectors {
                selectors.displayed = None;
            }
            cx.notify();
        }
    }

    /// Overrides the first weekday, including Sunday in Monday-first locales.
    /// Passing None restores the configured calendar or locale default.
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "calendar_view")))]
    pub(crate) fn set_week_start(&mut self, day: Option<Weekday>, cx: &mut Context<Self>) {
        if self.week_start_override != day {
            self.week_start_override = day;
            cx.notify();
        }
    }

    fn week_start(&self) -> Weekday {
        if let Some(explicit) = self.week_start_override {
            return explicit;
        }
        let week_start = self.options.week_start;
        if week_start == Weekday::Sunday
            && let Some(locale) = &self.locale
        {
            return Weekday::Saturday.nth_next(first_day_of_week(Some(locale)) as u8 + 1);
        }
        week_start
    }

    fn month_heading(
        &self,
        first: Date,
        last: Date,
        formatter: fn(Date) -> SharedString,
    ) -> SharedString {
        if let Some(locale) = &self.locale
            && std::ptr::fn_addr_eq(formatter, english_month as fn(Date) -> SharedString)
        {
            let month_year = DateTimeFormatOptions {
                year: Some(NumericFormat::Numeric),
                month: Some(MonthFormat::Long),
                ..Default::default()
            };
            return format_date_range(&iso(first), &iso(last), Some(locale), Some(month_year))
                .into();
        }
        month_range_label(first, last, formatter)
    }

    /// Requires a completed selection for form submission.
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "calendar_view")))]
    pub(crate) fn set_required(&mut self, required: bool, cx: &mut Context<Self>) {
        self.required = required;
        cx.notify();
    }

    /// Replaces inclusive bounds and clamps the focused date and visible month.
    pub(crate) fn set_bounds(&mut self, bounds: DateBounds, cx: &mut Context<Self>) {
        self.bounds = bounds;
        self.first_month = self.clamp_month(self.first_month);
        self.focused_date = bounds.clamp(self.focused_date);
        self.pending_focus = None;
        if !self.is_visible(self.focused_date) {
            self.focused_date = self.preferred_date();
        }
        cx.notify();
    }

    /// Sets the selection silently, for controlled values and presets.
    pub(crate) fn set_selection(&mut self, selection: Selection, cx: &mut Context<Self>) {
        self.selection = selection;
        self.hovered = None;
        cx.notify();
    }

    /// Commits a preset that satisfies the calendar rules and emits a change when it differs.
    /// Returns true for accepted presets, including an already selected value.
    #[cfg(all(
        test,
        any(not(sdk_focus), sdk_focus = "calendar_view", sdk_focus = "dates")
    ))]
    pub(crate) fn select(&mut self, selection: Selection, cx: &mut Context<Self>) -> bool {
        self.select_from(selection, ChangeSource::Programmatic, cx)
    }

    fn select_from(
        &mut self,
        selection: Selection,
        source: ChangeSource,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.disabled()
            || self.options.read_only
            || std::mem::discriminant(&self.selection) != std::mem::discriminant(&selection)
        {
            return false;
        }
        let selection = match selection {
            Selection::Multiple(ref dates)
                if dates
                    .iter()
                    .any(|&date| !self.bounds.contains(date) || self.unavailable(date)) =>
            {
                return false;
            }
            Selection::Single(Some(date))
                if !self.bounds.contains(date) || self.unavailable(date) =>
            {
                return false;
            }
            Selection::Range {
                value: Some((start, end)),
                ..
            } => {
                let Some(range) = self.valid_range(start, end) else {
                    return false;
                };
                Selection::Range {
                    value: Some(range),
                    anchor: None,
                }
            }
            Selection::Range { value: None, .. } => Selection::Range {
                value: None,
                anchor: None,
            },
            selection => selection,
        };
        self.request_selection(selection, ChangeReason::Imperative, source, cx)
    }

    fn request_selection(
        &mut self,
        next: Selection,
        reason: ChangeReason,
        source: ChangeSource,
        cx: &mut Context<Self>,
    ) -> bool {
        let anchor = next.anchor();
        if anchor != self.selection.anchor()
            && !accepts(&self.on_anchor_change, &anchor, reason, source, cx)
        {
            return false;
        }
        let completed = reason == ChangeReason::ItemPress
            && self.selection.anchor().is_some()
            && anchor.is_none();
        if self.selection.anchor() != anchor {
            self.selection = self.selection.clone().with_anchor(anchor);
            self.hovered = None;
            cx.notify();
        }
        let value = next.clone().without_anchor();
        let changed = value != self.selection.clone().without_anchor();
        if changed && !accepts(&self.on_value_change, &value, reason, source, cx) {
            return false;
        }
        if changed && self.controlled_value {
            self.selection = self.selection.clone().with_anchor(anchor);
        } else {
            self.selection = next;
        }
        if (changed || completed) && !self.controlled_value {
            cx.emit(DateChanged(value));
        }
        self.hovered = None;
        cx.notify();
        true
    }

    /// Returns the date currently targeted by keyboard navigation.
    #[must_use]
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "calendar_view")))]
    pub(crate) fn focused_date(&self) -> Date {
        self.focused_date
    }

    /// Returns the first displayed month as its first day.
    #[must_use]
    pub(crate) fn month(&self) -> Date {
        date_in_month(self.first_month, 1)
    }

    /// Displays the requested month, clamped to the bounds.
    pub(crate) fn set_month(&mut self, date: Date, cx: &mut Context<Self>) {
        let month = self.clamp_month(month_index(date));
        if self.first_month != month {
            self.first_month = month;
            self.focused_date = self
                .pending_focus
                .take()
                .filter(|&(expected, date)| expected == month && self.is_visible(date))
                .map_or_else(|| self.preferred_date(), |(_, date)| date);
            self.hovered = None;
            cx.notify();
        }
    }

    pub(crate) fn show_date(&mut self, date: Date, cx: &mut Context<Self>) {
        let date = self.bounds.clamp(date);
        self.focused_date = date;
        self.go_to_month(month_index(date));
        cx.notify();
    }

    /// Displays and focuses the requested date, clamped to the bounds.
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "calendar_view")))]
    pub(crate) fn focus_date(&mut self, date: Date, window: &mut Window, cx: &mut Context<Self>) {
        if !self.disabled()
            && self.request_focus(
                self.bounds.clamp(date),
                ChangeReason::Imperative,
                ChangeSource::Programmatic,
                cx,
            )
        {
            self.focus_day(window, cx);
        }
    }

    fn focus_day(&self, window: &mut Window, cx: &mut App) {
        self.focus_handle(cx).focus(window, cx);
    }

    fn month_count(&self) -> i32 {
        i32::from(self.options.months.max(1))
    }

    fn clamp_month(&self, index: i32) -> i32 {
        month_index(self.bounds.clamp(date_in_month(index, 1)))
    }

    fn preferred_date(&self) -> Date {
        let first = self.bounds.clamp(self.month());
        let last = self
            .bounds
            .clamp(date_in_month(self.first_month + self.month_count() - 1, 31));
        let pickable = |date| (first..=last).contains(&date) && !self.unavailable(date);
        selected_date(&self.selection, pickable)
            .or_else(|| self.options.today.filter(|&date| pickable(date)))
            .or_else(|| {
                std::iter::successors(Some(first), |date| date.next_day())
                    .take_while(|&date| date <= last)
                    .find(|&date| !self.unavailable(date))
            })
            .unwrap_or(first)
    }

    fn go_to_month(&mut self, index: i32) {
        self.first_month = self.clamp_month(index);
        self.focused_date = self
            .bounds
            .clamp(date_in_month(self.first_month, self.focused_date.day()));
        self.hovered = None;
    }

    fn is_visible(&self, date: Date) -> bool {
        self.bounds.contains(date)
            && (0..self.month_count()).contains(&(month_index(date) - self.first_month))
    }

    /// Requests a month change through the same path as navigation.
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "calendar_view")))]
    pub(crate) fn navigate_to_month(&mut self, date: Date, cx: &mut Context<Self>) -> bool {
        self.request_month(
            date,
            ChangeReason::Imperative,
            ChangeSource::Programmatic,
            cx,
        )
    }

    fn request_month(
        &mut self,
        date: Date,
        reason: ChangeReason,
        source: ChangeSource,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.disabled() {
            return false;
        }
        let next = date_in_month(self.clamp_month(month_index(date)), 1);
        if next == self.month() {
            return true;
        }
        if !accepts(&self.on_month_change, &next, reason, source, cx) {
            return false;
        }
        if !self.controlled_month {
            self.set_month(next, cx);
        }
        true
    }

    fn request_focus(
        &mut self,
        date: Date,
        reason: ChangeReason,
        source: ChangeSource,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.disabled() || !self.bounds.contains(date) {
            return false;
        }
        if date == self.focused_date {
            return true;
        }
        if !accepts(&self.on_focused_change, &date, reason, source, cx) {
            return false;
        }
        self.pending_focus = None;
        let count = self.month_count();
        let target = month_index(date);
        let offset = target - self.first_month;
        if !(0..count).contains(&offset) {
            let first = if self.options.page_by_view {
                self.first_month + offset.div_euclid(count) * count
            } else if offset < 0 {
                target
            } else {
                target - count + 1
            };
            let first = self.clamp_month(first);
            self.pending_focus = Some((first, date));
            if !self.request_month(date_in_month(first, 1), reason, source, cx) {
                self.pending_focus = None;
                return false;
            }
            if !self.is_visible(date) {
                return true;
            }
        }
        self.focused_date = date;
        self.hovered = None;
        cx.notify();
        true
    }

    fn unavailable(&self, date: Date) -> bool {
        self.options
            .unavailable
            .as_ref()
            .is_some_and(|matches| matches(date))
    }

    fn range_to(&self, date: Date) -> Option<(Date, Date)> {
        let Selection::Range {
            anchor: Some(anchor),
            ..
        } = self.selection
        else {
            return None;
        };
        self.valid_range(anchor, date)
    }

    fn displayed_range(&self) -> Option<(Date, Date)> {
        let Selection::Range { value, anchor } = self.selection else {
            return None;
        };
        if let Some(anchor) = anchor {
            self.range_to(self.hovered.unwrap_or(self.focused_date))
                .or(Some((anchor, anchor)))
        } else {
            value
        }
    }

    fn valid_range(&self, start: Date, end: Date) -> Option<(Date, Date)> {
        let mut rules = self.options.range_rules;
        rules.allow_unavailable |= self.options.unavailable.is_none();
        allowed_range(start, end, self.bounds, rules, |date| {
            self.unavailable(date)
        })
    }

    fn moved_date(&self, key: CalendarKey, shift: bool) -> Date {
        move_date(
            self.focused_date,
            key,
            shift,
            self.options.rtl,
            self.week_start(),
            self.bounds,
        )
    }

    fn press(&mut self, date: Date, source: ChangeSource, cx: &mut Context<Self>) {
        let options = &self.options;
        if self.disabled() || options.read_only {
            return;
        }
        let mut next = self.selection.clone();
        if next.press(
            date,
            self.bounds,
            options.deselectable,
            RangeRules {
                allow_unavailable: options.range_rules.allow_unavailable
                    || options.unavailable.is_none(),
                ..options.range_rules
            },
            |date| {
                options
                    .unavailable
                    .as_ref()
                    .is_some_and(|matches| matches(date))
            },
        ) {
            self.request_selection(next, ChangeReason::ItemPress, source, cx);
        }
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let stroke = &event.keystroke;
        if self.disabled()
            || stroke.modifiers.control
            || stroke.modifiers.alt
            || stroke.modifiers.platform
        {
            return;
        }
        let key = match stroke.key.as_str() {
            "left" => Some(CalendarKey::Left),
            "right" => Some(CalendarKey::Right),
            "up" => Some(CalendarKey::Up),
            "down" => Some(CalendarKey::Down),
            "home" => Some(CalendarKey::Home),
            "end" => Some(CalendarKey::End),
            "pageup" => Some(CalendarKey::PageUp),
            "pagedown" => Some(CalendarKey::PageDown),
            "enter" | "space" if !stroke.modifiers.shift => {
                if !event.is_held {
                    self.press(self.focused_date, ChangeSource::Keyboard, cx);
                }
                None
            }
            "escape" if self.selection.anchor().is_some() => {
                let next = self.selection.clone().without_anchor();
                if !self.request_selection(
                    next,
                    ChangeReason::EscapeKey,
                    ChangeSource::Keyboard,
                    cx,
                ) {
                    return;
                }
                None
            }
            _ => return,
        };
        if let Some(key) = key
            && self.request_focus(
                self.moved_date(key, stroke.modifiers.shift),
                ChangeReason::ListNavigation,
                ChangeSource::Keyboard,
                cx,
            )
        {
            self.focus_day(window, cx);
        }
        window.prevent_default();
        cx.stop_propagation();
    }

    fn page_target(&self, previous: bool) -> Option<Date> {
        if self.disabled() {
            return None;
        }
        page_calendar_month(self.month(), self.bounds, &self.options, previous)
    }

    fn month_selectors(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let displayed = self.month();
        let bounds = self.bounds;
        let year = displayed.year();
        let month = month_index(displayed).rem_euclid(12) as usize;
        let first = bounds
            .min
            .map_or((year - 10).max(Date::MIN.year()), Date::year);
        let last = bounds
            .max
            .map_or((year + 10).min(Date::MAX.year()), Date::year)
            .max(year);
        let localized_months = self.locale.as_deref().and_then(|locale| {
            std::ptr::fn_addr_eq(
                self.options.month_option,
                english_month_option as fn(Month) -> SharedString,
            )
            .then(|| month_names(Some(locale), NameWidth::Long))
        });
        let months = || {
            (0..12)
                .map(|index| {
                    let index = year * 12 + index;
                    let date = date_in_month(index, 1);
                    Item {
                        label: localized_months.as_ref().map_or_else(
                            || (self.options.month_option)(date.month()).to_string(),
                            |names| names[index.rem_euclid(12) as usize].clone(),
                        ),
                        disabled: month_index(bounds.clamp(date)) != index,
                    }
                })
                .collect()
        };
        let years = || {
            (first..=last)
                .map(|year| Item::new(year.to_string()))
                .collect()
        };
        let year_index = (year - first) as usize;
        let selectors = self.selectors.get_or_insert_with(|| {
            let month = cx.new(|cx| Select::new("Month", months(), Some(month), window, cx));
            let year = cx.new(|cx| Select::new("Year", years(), Some(year_index), window, cx));
            cx.subscribe(&month, |this, _, event: &SelectionChanged, cx| {
                if let Some(index) = event.0 {
                    this.request_month(
                        date_in_month(this.month().year() * 12 + index as i32, 1),
                        ChangeReason::ItemPress,
                        ChangeSource::Programmatic,
                        cx,
                    );
                    if let Some(selectors) = this.selectors.as_mut() {
                        selectors.displayed = None;
                    }
                    cx.notify();
                }
            })
            .detach();
            cx.subscribe(&year, |this, picker, _: &SelectionChanged, cx| {
                if let Some(year) = picker
                    .read(cx)
                    .value()
                    .and_then(|item| item.label.parse::<i32>().ok())
                {
                    this.request_month(
                        date_in_month(year * 12 + this.first_month.rem_euclid(12), 1),
                        ChangeReason::ItemPress,
                        ChangeSource::Programmatic,
                        cx,
                    );
                    if let Some(selectors) = this.selectors.as_mut() {
                        selectors.displayed = None;
                    }
                    cx.notify();
                }
            })
            .detach();
            MonthSelectors {
                month,
                year,
                displayed: Some(displayed),
                bounds,
            }
        });
        if selectors.displayed != Some(displayed) || selectors.bounds != bounds {
            let changed_year =
                selectors.displayed.map(Date::year) != Some(year) || selectors.bounds != bounds;
            selectors
                .month
                .update(cx, |view, cx| view.sync_single_options(months(), month, cx));
            if changed_year {
                selectors.year.update(cx, |view, cx| {
                    view.sync_single_options(years(), year_index, cx)
                });
            }
            selectors.displayed = Some(displayed);
            selectors.bounds = bounds;
        }
        calendar_row(self.options.rtl)
            .gap_1()
            .child(div().w(px(122.)).child(selectors.month.clone()))
            .child(div().w(px(82.)).child(selectors.year.clone()))
    }

    fn month_button(&self, previous: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = Palette::get(cx);
        let (id, label) = if previous {
            ("previous-month", self.options.previous_label.clone())
        } else {
            ("next-month", self.options.next_label.clone())
        };
        let symbol = if previous != self.options.rtl {
            "‹"
        } else {
            "›"
        };
        let target = self.page_target(previous);
        let button = div()
            .id(id)
            .role(Role::Button)
            .aria_label(label)
            .size(px(32.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_md()
            .border_1()
            .border_color(gpui::transparent_black())
            .text_color(rgb(if target.is_some() {
                palette.accent
            } else {
                palette.muted
            }))
            .child(symbol);
        let button = if let Some(target) = target {
            let reason = if previous {
                ChangeReason::PreviousPress
            } else {
                ChangeReason::NextPress
            };
            let calendar = cx.entity().downgrade();
            button
                .focusable()
                .tab_stop(true)
                .focus(|style| style.border_color(rgb(palette.accent)))
                .hover(|style| style.bg(rgb(palette.highlight)))
                .cursor_pointer()
                .on_click(
                    cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                        let source = if event.is_keyboard() {
                            ChangeSource::Keyboard
                        } else {
                            ChangeSource::Mouse
                        };
                        if this.request_month(target, reason, source, cx) {
                            this.focus_day(window, cx);
                        }
                    }),
                )
                .on_a11y_action(Action::Click, move |_, window, cx| {
                    let _ = calendar.update(cx, |this, cx| {
                        if this.request_month(target, reason, ChangeSource::Virtual, cx) {
                            this.focus_day(window, cx);
                        }
                    });
                })
        } else {
            button
        };
        CalendarPart {
            element: button,
            disabled: target.is_none(),
            read_only: false,
            today: false,
        }
    }

    /// Observes changes to a particular day, including its visibility and roving tab stop.
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "calendar_view")))]
    pub(crate) fn observe_day(
        calendar: &gpui::Entity<Self>,
        date: Date,
        cx: &mut App,
        mut on_change: impl FnMut(&CalendarDayState, &mut App) + 'static,
    ) -> gpui::Subscription {
        let calendar_state = calendar.read(cx);
        let mut previous = calendar_state.day_state(date, calendar_state.displayed_range());
        cx.observe(calendar, move |calendar, cx| {
            let calendar = calendar.read(cx);
            let next = calendar.day_state(date, calendar.displayed_range());
            if next != previous {
                previous = next;
                on_change(&previous, cx);
            }
        })
    }

    fn day_state(&self, date: Date, range: Option<(Date, Date)>) -> CalendarDayState {
        let focusable = !self.disabled() && self.bounds.contains(date);
        let anchor = self.selection.anchor();
        let unavailable = !focusable
            || self.unavailable(date)
            || anchor.is_some_and(|anchor| anchor != date && self.range_to(date).is_none());
        let active = focusable && date == self.focused_date;
        let (selected, endpoint) = match self.selection {
            Selection::Multiple(ref dates) => (dates.contains(&date), dates.contains(&date)),
            Selection::Single(value) => (value == Some(date), value == Some(date)),
            Selection::Range { .. } => (
                range.is_some_and(|(start, end)| (start..=end).contains(&date)),
                range.is_some_and(|(start, end)| date == start || date == end),
            ),
        };
        CalendarDayState {
            visible: (0..self.month_count()).contains(&(month_index(date) - self.first_month)),
            active,
            selected,
            endpoint,
            focusable,
            unavailable,
            read_only: self.options.read_only,
            today: self.options.today == Some(date),
            range_start: range.is_some_and(|(start, _)| start == date),
            range_end: range.is_some_and(|(start, end)| start != end && end == date),
            label: calendar_date_label(&self.options, self.locale.as_deref(), date),
            text: self
                .locale
                .as_deref()
                .map_or_else(
                    || date.day().to_string(),
                    |locale| {
                        let day = DateTimeFormatOptions {
                            day: Some(NumericFormat::Numeric),
                            ..Default::default()
                        };
                        format_date(&iso(date), Some(locale), Some(day))
                    },
                )
                .into(),
        }
    }

    fn day(
        &self,
        date: Date,
        outside: bool,
        range: Option<(Date, Date)>,
        cx: &mut Context<Self>,
    ) -> CalendarPart {
        let palette = Palette::get(cx);
        let state = self.day_state(date, range);
        let CalendarDayState {
            focusable,
            unavailable,
            active,
            selected,
            endpoint,
            today,
            range_start,
            range_end,
            read_only,
            label,
            text,
            ..
        } = state;
        let mut day = day_slot()
            .id(("day", date.to_julian_day() as usize))
            .role(Role::Cell)
            .aria_label(label)
            .rounded_md()
            .border_1()
            .border_color(if active {
                rgb(palette.accent).into()
            } else {
                gpui::transparent_black()
            })
            .child(text)
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_mouse_down(MouseButton::Right, |_, window, _| window.prevent_default());
        if !outside {
            day = day.aria_selected(selected);
        }
        if let Some(focus) = self.day_focus.get(&date).filter(|_| focusable && !outside) {
            day = day.track_focus(focus);
        }
        let mut descriptions = Vec::new();
        if today {
            descriptions.push("Today");
            day = day.font_weight(gpui::FontWeight::BOLD);
        }
        if unavailable {
            descriptions.push("Unavailable");
        }
        if range_start {
            descriptions.push("Range start");
        }
        if range_end {
            descriptions.push("Range end");
        }
        if !descriptions.is_empty() {
            day = day.aria_description(descriptions.join(", "));
        }
        if unavailable {
            day = day.text_color(rgb(palette.muted));
        } else if endpoint {
            day = day
                .bg(rgb(palette.accent))
                .text_color(rgb(palette.on_accent));
        } else {
            if outside {
                day = day.text_color(rgb(palette.muted));
            }
            if selected {
                day = day.bg(rgb(palette.highlight));
            }
        }
        if self.selection.anchor().is_some() && focusable {
            day = day.on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                let next = if *hovered {
                    Some(date)
                } else {
                    this.hovered.filter(|&current| current != date)
                };
                if next != this.hovered {
                    this.hovered = next;
                    cx.notify();
                }
            }));
        }
        if !unavailable && !read_only {
            if !endpoint {
                day = day.hover(|style| style.bg(rgb(palette.highlight)));
            }
            day = day.cursor_pointer();
        }
        if focusable {
            day = day.on_click(cx.listener(move |this, event, window, cx| {
                if matches!(event, gpui::ClickEvent::Keyboard(_)) {
                    return;
                }
                if this.request_focus(date, ChangeReason::ItemPress, ChangeSource::Mouse, cx) {
                    this.focus_day(window, cx);
                }
                this.press(date, ChangeSource::Mouse, cx);
            }));
        }
        if focusable && !outside {
            let calendar = cx.entity().downgrade();
            day = day.on_a11y_action(Action::Focus, move |_, window, cx| {
                let _ = calendar.update(cx, |this, cx| {
                    if this.request_focus(date, ChangeReason::FocusIn, ChangeSource::Virtual, cx) {
                        this.focus_day(window, cx);
                    }
                });
            });
        }
        if !unavailable && !read_only {
            let calendar = cx.entity().downgrade();
            day = day.on_a11y_action(Action::Click, move |_, window, cx| {
                let _ = calendar.update(cx, |this, cx| {
                    if this.request_focus(date, ChangeReason::ItemPress, ChangeSource::Virtual, cx)
                    {
                        this.focus_day(window, cx);
                    }
                    this.press(date, ChangeSource::Virtual, cx);
                });
            });
        }
        CalendarPart {
            element: day,
            disabled: unavailable,
            read_only,
            today,
        }
    }
}

pub(crate) fn parse_agent_selection(value: &Value, range: bool) -> Option<Selection> {
    let date = |value: &Value| value.as_str().and_then(parse_iso_date);
    if range {
        let value = if value.is_null() {
            None
        } else if let [start, end] = value.as_array()?.as_slice() {
            Some((date(start)?, date(end)?))
        } else {
            return None;
        };
        Some(Selection::Range {
            value,
            anchor: None,
        })
    } else {
        Some(Selection::Single(if value.is_null() {
            None
        } else {
            Some(date(value)?)
        }))
    }
}

pub(crate) fn selection_value(selection: &Selection) -> Value {
    match selection {
        Selection::Multiple(dates) => json!(dates.iter().map(Date::to_string).collect::<Vec<_>>()),
        Selection::Single(value) => json!(value.map(|date| date.to_string())),
        Selection::Range { value, .. } => {
            json!(value.map(|(start, end)| [start.to_string(), end.to_string()]))
        }
    }
}

pub(crate) fn selection_entries(selection: &Selection) -> Vec<FormValue> {
    let values = match selection {
        Selection::Multiple(dates) => {
            return dates
                .iter()
                .map(|date| FormValue::Text(date.to_string().into()))
                .collect();
        }
        Selection::Single(date) => [*date, None],
        Selection::Range { value, .. } => {
            value.map_or([None; 2], |(start, end)| [Some(start), Some(end)])
        }
    };
    let count = if matches!(selection, Selection::Single(_)) {
        1
    } else {
        2
    };
    values
        .into_iter()
        .take(count)
        .map(|date| FormValue::Text(date.map(|date| date.to_string()).unwrap_or_default().into()))
        .collect()
}

impl FormControl for Calendar {
    fn set_field_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.field_disabled != disabled {
            self.field_disabled = disabled;
            self.hovered = None;
            cx.notify();
        }
    }

    fn on_label_press(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.disabled() {
            self.focus_day(window, cx);
        }
    }

    fn form_values(&self) -> Vec<FormValue> {
        if self.disabled() {
            vec![]
        } else {
            selection_entries(&self.selection)
        }
    }

    fn violations(&self) -> Vec<Violation> {
        if self.disabled() || self.options.read_only {
            return vec![];
        }
        let problem = match self.selection {
            Selection::Multiple(ref dates) if self.required && dates.is_empty() => {
                Some(("valueMissing", "Select a date."))
            }
            Selection::Multiple(ref dates)
                if dates
                    .iter()
                    .any(|&date| !self.bounds.contains(date) || self.unavailable(date)) =>
            {
                Some(("customError", "A selected date is unavailable."))
            }
            Selection::Range {
                anchor: Some(_), ..
            } => Some(("badInput", "Complete the date range.")),
            Selection::Single(None) | Selection::Range { value: None, .. } if self.required => {
                Some(("valueMissing", "Select a date."))
            }
            Selection::Single(Some(date)) if self.bounds.min.is_some_and(|min| date < min) => {
                Some(("rangeUnderflow", "Select a date on or after the minimum."))
            }
            Selection::Single(Some(date)) if self.bounds.max.is_some_and(|max| date > max) => {
                Some(("rangeOverflow", "Select a date on or before the maximum."))
            }
            Selection::Single(Some(date)) if self.unavailable(date) => {
                Some(("customError", "This date is unavailable."))
            }
            Selection::Range {
                value: Some((start, end)),
                ..
            } if start > end || self.valid_range(start, end).is_none() => {
                Some(("customError", "This date range is unavailable."))
            }
            _ => None,
        };
        problem
            .into_iter()
            .map(|(code, message)| Violation::new(code, message))
            .collect()
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        self.request_selection(
            self.initial.clone(),
            ChangeReason::Reset,
            ChangeSource::Programmatic,
            cx,
        );
    }
}

impl Control for Calendar {
    fn name(&self) -> (&str, &str) {
        ("calendar", &self.label)
    }

    fn inspect(&self) -> State {
        let mut state = State {
            value: selection_value(&self.selection),
            ..State::default()
        };
        if !self.disabled() {
            if !self.options.read_only {
                state.actions.push("setValue");
            }
            state.actions.extend(["setMonth", "previous", "next"]);
        }
        state
            .properties
            .insert("month".into(), json!(month_value(self.month())));
        state
            .properties
            .insert("disabled".into(), json!(self.disabled()));
        state
            .properties
            .insert("readOnly".into(), json!(self.options.read_only));
        state
            .properties
            .insert("focused".into(), json!(self.focused_date.to_string()));
        state.properties.insert(
            "anchor".into(),
            json!(self.selection.anchor().map(|date| date.to_string())),
        );
        state
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if !self.disabled() {
            match (action, args) {
                ("setValue", [value]) if !self.options.read_only => {
                    let requested = match self.selection {
                        Selection::Multiple(_) => match value {
                            Value::Null => Some(Selection::Multiple(Default::default())),
                            Value::String(date) => {
                                parse_iso_date(date).map(|date| Selection::Multiple([date].into()))
                            }
                            Value::Array(values) => values
                                .iter()
                                .map(|value| parse_iso_date(value.as_str()?))
                                .collect::<Option<_>>()
                                .map(Selection::Multiple),
                            _ => None,
                        },
                        Selection::Single(_) => parse_agent_selection(value, false),
                        Selection::Range { .. } => parse_agent_selection(value, true),
                    };
                    if requested.is_some_and(|selection| {
                        self.select_from(selection, ChangeSource::Agent, cx)
                    }) {
                        return Ok(());
                    }
                }
                ("setMonth", [Value::String(month)]) => {
                    if let Some(date) = parse_iso_date(&format!("{month}-01"))
                        && self.request_month(
                            date,
                            ChangeReason::Imperative,
                            ChangeSource::Agent,
                            cx,
                        )
                    {
                        return Ok(());
                    }
                }
                ("previous" | "next", []) => {
                    if let Some(target) = self.page_target(action == "previous")
                        && self.request_month(
                            target,
                            ChangeReason::Imperative,
                            ChangeSource::Agent,
                            cx,
                        )
                    {
                        return Ok(());
                    }
                }
                _ => {}
            }
        }
        Err("Invalid or unavailable calendar action".into())
    }
}

pub(crate) fn page_calendar_month(
    month: Date,
    bounds: DateBounds,
    options: &DatePickerCalendarOptions,
    previous: bool,
) -> Option<Date> {
    let first = month_index(month);
    let count = i32::from(options.months.max(1));
    let step = if options.page_by_view { count } else { 1 };
    let target = bounds.clamp(date_in_month(
        first + if previous { -step } else { step },
        1,
    ));
    let has_next = first + count - 1 < month_index(bounds.clamp(Date::MAX));
    (!options.disabled && month_index(target) != first && (previous || has_next)).then_some(target)
}

pub(crate) fn month_value(date: Date) -> String {
    format!("{:04}-{:02}", date.year(), u8::from(date.month()))
}

impl EventEmitter<DateChanged> for Calendar {}

impl Focusable for Calendar {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.day_focus
            .get(&self.focused_date)
            .filter(|_| !self.disabled())
            .unwrap_or(&self.focus)
            .clone()
    }
}

impl Render for Calendar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = Palette::get(cx);
        let count = self
            .month_count()
            .min(month_index(Date::MAX) - self.first_month + 1);
        let first = self.month();
        let last = date_in_month(self.first_month + count - 1, 1);
        let previous_focus = window.focused(cx);
        let restore_day = previous_focus.as_ref().is_some_and(|focused| {
            *focused == self.focus || self.day_focus.values().any(|day| day == focused)
        });
        let week_start = self.week_start();
        let grids = (0..count)
            .map(|offset| {
                let month = date_in_month(self.first_month + offset, 1);
                let weeks = grid_weeks(
                    month,
                    GridOptions {
                        week_start,
                        fixed_weeks: self.options.fixed_weeks,
                        show_outside_days: self.options.show_outside_days,
                        first: offset == 0,
                        last: offset == count - 1,
                    },
                );
                (month, weeks)
            })
            .collect::<Vec<_>>();
        let mut previous_days = std::mem::take(&mut self.day_focus);
        self.day_focus = grids
            .iter()
            .flat_map(|(_, weeks)| weeks.iter().flatten())
            .filter(|cell| !cell.hidden && !cell.outside)
            .filter_map(|cell| cell.date)
            .filter(|date| !self.disabled() && self.bounds.contains(*date))
            .map(|date| {
                let handle = previous_days
                    .remove(&date)
                    .unwrap_or_else(|| cx.focus_handle());
                (date, handle.tab_stop(date == self.focused_date))
            })
            .collect();
        self.focus = self
            .focus
            .clone()
            .tab_stop(!self.disabled() && !self.day_focus.contains_key(&self.focused_date));
        if restore_day && !self.disabled() {
            let target = self.focus_handle(cx);
            if previous_focus.as_ref() != Some(&target) {
                window.defer(cx, move |window, cx| {
                    if window.focused(cx) == previous_focus {
                        target.focus(window, cx);
                    }
                });
            }
        }
        let month_label = |formatter| self.month_heading(first, last, formatter);
        let month_name = month_label(self.options.month_name);
        let names = |formatter, default, width| {
            self.locale.as_deref().and_then(|locale| {
                std::ptr::fn_addr_eq(formatter, default).then(|| {
                    weekday_names(
                        Some(locale),
                        width,
                        week_start.number_days_from_sunday().into(),
                    )
                })
            })
        };
        let short = names(
            self.options.weekday_label,
            english_weekday_short as fn(Weekday) -> SharedString,
            WeekdayWidth::TwoLetter,
        );
        let long = names(
            self.options.weekday_name,
            english_weekday_long as fn(Weekday) -> SharedString,
            WeekdayWidth::Long,
        );
        let title = if self.options.month_year_selects && !self.disabled() {
            self.month_selectors(window, cx).into_any_element()
        } else {
            div()
                .id("month")
                .role(Role::Heading)
                .aria_level(2)
                .aria_label(month_name.clone())
                .child(month_label(self.options.month_label))
                .into_any_element()
        };
        let header = calendar_row(self.options.rtl)
            .items_center()
            .justify_between()
            .child(self.month_button(true, cx))
            .child(title)
            .child(self.month_button(false, cx));
        let range = self.displayed_range();
        let grid = calendar_row(self.options.rtl)
            .gap(px(8.))
            .id("calendar-grid")
            .role(Role::Grid)
            .aria_label(format!("{}, {}", self.label, month_name))
            .border_1()
            .border_color(gpui::transparent_black())
            .rounded_md()
            .children(
                grids
                    .into_iter()
                    .enumerate()
                    .map(|(offset, (month, weeks))| {
                        let mut weekday = week_start;
                        let weekdays = calendar_row(self.options.rtl)
                            .id("weekdays")
                            .role(Role::Row)
                            .children((0..7).map(|offset| {
                                let day = weekday;
                                weekday = weekday.next();
                                day_slot()
                                    .id(("weekday", offset as usize))
                                    .role(Role::ColumnHeader)
                                    .aria_label(long.as_ref().map_or_else(
                                        || (self.options.weekday_name)(day),
                                        |names| names[offset as usize].clone().into(),
                                    ))
                                    .text_color(rgb(palette.muted))
                                    .child(short.as_ref().map_or_else(
                                        || (self.options.weekday_label)(day),
                                        |names| names[offset as usize].clone().into(),
                                    ))
                            }));
                        div()
                            .id(("month-grid", offset))
                            .role(Role::RowGroup)
                            .aria_label(self.month_heading(month, month, self.options.month_name))
                            .w(px(278.))
                            .child(weekdays)
                            .children(weeks.into_iter().enumerate().map(|(index, week)| {
                                calendar_row(self.options.rtl)
                                    .id(("week", index))
                                    .role(Role::Row)
                                    .children(week.map(|cell| {
                                        match cell.date.filter(|_| !cell.hidden) {
                                            Some(date) => self
                                                .day(date, cell.outside, range, cx)
                                                .into_any_element(),
                                            None => day_slot().into_any_element(),
                                        }
                                    }))
                            }))
                    }),
            );
        let grid = if self.disabled() {
            grid.aria_description("Unavailable")
        } else {
            grid.track_focus(&self.focus)
                .focus(|style| style.border_color(rgb(palette.accent)))
                .on_key_down(cx.listener(Self::key_down))
        };
        div()
            .w(px(300. + 286. * (count - 1) as f32))
            .p(px(10.))
            .bg(rgb(palette.surface))
            .text_color(rgb(palette.text))
            .text_sm()
            .child(header)
            .child(CalendarPart {
                element: grid,
                disabled: self.disabled(),
                read_only: self.options.read_only,
                today: false,
            })
    }
}

pub(crate) struct CalendarPart {
    element: Stateful<Div>,
    disabled: bool,
    read_only: bool,
    today: bool,
}

impl CalendarPart {
    pub(crate) fn input(element: Stateful<Div>, disabled: bool, read_only: bool) -> Self {
        Self {
            element,
            disabled,
            read_only,
            today: false,
        }
    }
}

impl Element for CalendarPart {
    type RequestLayoutState = <Stateful<Div> as Element>::RequestLayoutState;
    type PrepaintState = <Stateful<Div> as Element>::PrepaintState;

    fn id(&self) -> Option<ElementId> {
        Element::id(&self.element)
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        self.element.source_location()
    }

    fn a11y_role(&self) -> Option<Role> {
        self.element.a11y_role()
    }

    fn write_a11y_info(&self, node: &mut Node) {
        self.element.write_a11y_info(node);
        if self.disabled {
            node.set_disabled();
        }
        if self.read_only {
            node.set_read_only();
        }
        if self.disabled || self.read_only {
            node.remove_action(Action::Click);
        }
        if self.today {
            node.set_aria_current(AriaCurrent::Date);
        }
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        self.element.request_layout(id, inspector_id, window, cx)
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        self.element
            .prepaint(id, inspector_id, bounds, state, window, cx)
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.element
            .paint(id, inspector_id, bounds, state, prepaint, window, cx);
    }
}

fn calendar_row(rtl: bool) -> Div {
    let row = div().flex();
    if rtl { row.flex_row_reverse() } else { row }
}

fn day_slot() -> Div {
    div()
        .flex_1()
        .h(px(32.))
        .flex()
        .items_center()
        .justify_center()
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "calendar_view")))]
mod tests {
    use super::*;
    use gpui::{Modifiers, TestAppContext, VisualContext, point};
    use std::{cell::RefCell, collections::BTreeSet};
    use time::Month;

    fn date(year: i32, month: Month, day: u8) -> Date {
        Date::from_calendar_date(year, month, day).unwrap()
    }

    #[gpui::test]
    fn calendar_field_disabling_retains_latest_owner_setting(cx: &mut TestAppContext) {
        let day = date(2026, Month::October, 16);
        let (calendar, cx) = cx.add_window_view(|_, cx| {
            Calendar::new(day, Selection::Single(Some(day)), DateBounds::default(), cx)
        });
        cx.update(|_, cx| {
            let field = cx.new(|cx| crate::forms::Field::new("day", "Day", calendar.clone(), cx));
            for owner_disabled in [true, false] {
                field.update(cx, |field, cx| field.set_disabled(true, cx));
                calendar.update(cx, |calendar, cx| {
                    calendar.set_options(
                        DatePickerCalendarOptions {
                            disabled: owner_disabled,
                            ..DatePickerCalendarOptions::default()
                        },
                        cx,
                    );
                    assert!(calendar.form_values().is_empty());
                    assert!(calendar.violations().is_empty());
                    assert!(!calendar.select(Selection::Single(None), cx));
                    assert!(calendar.page_target(false).is_none());
                });
                field.update(cx, |field, cx| field.set_disabled(false, cx));
                assert_eq!(calendar.read(cx).form_values().is_empty(), owner_disabled);
            }
        });
    }

    #[gpui::test]
    fn calendar_renders_its_month_weekday_and_day_labels(cx: &mut TestAppContext) {
        let date = date(2026, Month::October, 16);
        let (calendar, cx) = cx.add_window_view(|_, cx| {
            let mut calendar =
                Calendar::new(date, Selection::Single(None), DateBounds::default(), cx);
            calendar.set_options(
                DatePickerCalendarOptions {
                    today: Some(date),
                    ..Default::default()
                },
                cx,
            );
            calendar
        });
        cx.simulate_accessibility_activation();
        cx.update(|window, cx| {
            let value: Value =
                serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
            let labels = value["nodes"]
                .as_object()
                .unwrap()
                .values()
                .filter_map(|node| node["aria"]["label"].as_str())
                .collect::<Vec<_>>();
            for label in [
                "October 2026",
                "Sunday",
                "Monday",
                "Tuesday",
                "Wednesday",
                "Thursday",
                "Friday",
                "Saturday",
                "Friday, October 16, 2026",
            ] {
                assert!(labels.contains(&label), "{label} missing from {labels:?}");
            }
            let calendar = calendar.read(cx);
            let state = calendar.day_state(date, None);
            assert_eq!(state.text, "16");
            assert!(state.today);
        });
    }

    #[gpui::test]
    fn calendar_locale_updates_heading_and_home_navigation(cx: &mut TestAppContext) {
        let oct = |day| date(2026, Month::October, day);
        let (calendar, cx) = cx.add_window_view(|_, cx| {
            Calendar::new(oct(16), Selection::Single(None), DateBounds::default(), cx)
        });
        cx.update(|_, cx| {
            calendar.update(cx, |calendar, cx| {
                calendar.set_locale(Some("de-DE"), cx);
                calendar.set_week_start(Some(Weekday::Sunday), cx);
                assert_eq!(calendar.week_start(), Weekday::Sunday);
                calendar.set_week_start(None, cx);
                let start = calendar.week_start();
                assert_eq!(start, Weekday::Monday);
                assert_eq!(
                    weekday_names(
                        Some("de-DE"),
                        WeekdayWidth::TwoLetter,
                        start.number_days_from_sunday().into()
                    )[0],
                    "Mo"
                );
                let weeks = grid_weeks(
                    oct(1),
                    GridOptions {
                        week_start: start,
                        show_outside_days: true,
                        ..GridOptions::default()
                    },
                );
                assert_eq!(weeks[0][0].date, Some(date(2026, Month::September, 28)));
                assert_eq!(
                    calendar.month_heading(oct(1), oct(1), calendar.options.month_name),
                    "Oktober 2026"
                );
                assert_eq!(
                    calendar_date_label(&calendar.options, calendar.locale.as_deref(), oct(16)),
                    "Freitag, 16. Oktober 2026"
                );
                calendar.set_options(
                    DatePickerCalendarOptions {
                        date_label: |_| "Custom day".into(),
                        month_label: |_| "Custom month".into(),
                        ..DatePickerCalendarOptions::default()
                    },
                    cx,
                );
                assert_eq!(
                    calendar_date_label(&calendar.options, calendar.locale.as_deref(), oct(16)),
                    "Custom day"
                );
                assert_eq!(
                    calendar.month_heading(oct(1), oct(1), calendar.options.month_label),
                    "Custom month"
                );
            })
        });
        cx.focus(&calendar);
        cx.simulate_keystrokes("home");
        assert_eq!(
            calendar.read_with(cx, |calendar, _| calendar.focused_date()),
            oct(12)
        );
        cx.update(|_, cx| calendar.update(cx, |calendar, cx| calendar.set_locale(None, cx)));
        cx.simulate_keystrokes("home");
        assert_eq!(
            calendar.read_with(cx, |calendar, _| calendar.focused_date()),
            oct(11)
        );
    }

    #[gpui::test]
    fn calendar_reselecting_the_same_range_emits_completion(cx: &mut TestAppContext) {
        let oct = |day| date(2026, Month::October, day);
        let committed = Selection::Range {
            value: Some((oct(16), oct(17))),
            anchor: None,
        };
        let (calendar, cx) = cx.add_window_view(|_, cx| {
            Calendar::new(oct(16), committed.clone(), DateBounds::default(), cx)
                .with_value_change_handler(false, |_, _, _| panic!("same value proposed again"))
        });
        let changes = Rc::new(RefCell::new(Vec::new()));
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&calendar, {
                let changes = changes.clone();
                move |_, event: &DateChanged, _| changes.borrow_mut().push(event.0.clone())
            })
        });
        cx.focus(&calendar);
        cx.simulate_keystrokes("space right space");
        assert_eq!(changes.borrow().as_slice(), &[committed]);
    }

    #[gpui::test]
    fn calendar_canceling_final_range_value_keeps_accepted_anchor_removal(cx: &mut TestAppContext) {
        let oct = |day| date(2026, Month::October, day);
        let committed = Selection::Range {
            value: Some((oct(16), oct(17))),
            anchor: None,
        };
        let anchors = Rc::new(RefCell::new(Vec::new()));
        let (calendar, cx) = cx.add_window_view(|_, cx| {
            Calendar::new(oct(16), committed.clone(), DateBounds::default(), cx)
                .with_anchor_change_handler({
                    let anchors = anchors.clone();
                    move |anchor, _, _| anchors.borrow_mut().push(*anchor)
                })
                .with_value_change_handler(false, |_, details, _| details.cancel())
        });
        cx.focus(&calendar);
        cx.simulate_keystrokes("space right right space");
        assert_eq!(anchors.borrow().as_slice(), &[Some(oct(16)), None]);
        assert_eq!(
            calendar.read_with(cx, |calendar, _| calendar.selection()),
            committed
        );
    }

    #[test]
    fn calendar_month_heading_shares_the_year_only_within_a_year() {
        let first = date(2026, Month::October, 1);
        let last = date(2026, Month::November, 1);
        let short = |date: Date| format!("{:.3} {}", date.month().to_string(), date.year()).into();
        assert_eq!(month_range_label(first, first, short), "Oct 2026");
        assert_eq!(month_range_label(first, last, short), "Oct – Nov 2026");
        assert_eq!(
            month_range_label(first, last, english_month),
            "October – November 2026"
        );
        assert_eq!(
            month_range_label(last, date(2027, Month::January, 1), english_month),
            "November 2026 – January 2027",
        );
    }

    #[gpui::test]
    fn calendar_unavailable_day_takes_focus_without_committing(cx: &mut TestAppContext) {
        let oct = |day| date(2026, Month::October, day);
        let (calendar, cx) = cx.add_window_view(|_, cx| {
            let mut calendar = Calendar::new(
                oct(16),
                Selection::Single(Some(oct(16))),
                DateBounds::default(),
                cx,
            )
            .with_value_change_handler(false, |_, _, _| panic!("unavailable date was proposed"));
            calendar.set_options(
                DatePickerCalendarOptions::default().with_unavailable_dates([
                    DateMatcher::Weekdays(vec![Weekday::Saturday, Weekday::Sunday]),
                    DateMatcher::Date(oct(5)),
                ]),
                cx,
            );
            calendar
        });
        cx.focus(&calendar);
        cx.simulate_keystrokes("right enter");
        assert_eq!(calendar.read_with(cx, |c, _| c.focused_date()), oct(17));
        cx.simulate_click(point(px(274.), px(155.)), Modifiers::none());
        assert_eq!(calendar.read_with(cx, |c, _| c.focused_date()), oct(17));
        cx.simulate_click(point(px(70.), px(123.)), Modifiers::none());
        calendar.read_with(cx, |c, _| {
            assert_eq!(c.focused_date(), oct(5));
            assert_eq!(c.selection(), Selection::Single(Some(oct(16))));
        });
    }

    #[gpui::test]
    fn calendar_click_and_enter_select_with_native_focus(cx: &mut TestAppContext) {
        let oct = |day| date(2026, Month::October, day);
        let values = Rc::new(RefCell::new(Vec::new()));
        let (calendar, cx) = cx.add_window_view(|_, cx| {
            let values = values.clone();
            Calendar::new(oct(16), Selection::Single(None), DateBounds::default(), cx)
                .with_value_change_handler(false, move |selection, details, _| {
                    values
                        .borrow_mut()
                        .push((selection.clone(), details.interaction.reason));
                })
        });
        cx.simulate_accessibility_activation();
        cx.simulate_click(point(px(110.), px(187.)), Modifiers::none());
        let tree = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        let tree: Value = serde_json::from_str(&tree).unwrap();
        let active = tree["gpui_focus"].as_str().unwrap();
        let day = &tree["nodes"][active]["aria"];
        assert_eq!(day["label"], "Tuesday, October 20, 2026");
        assert_eq!(day["selected"], true);
        cx.simulate_keystrokes("right enter");
        assert_eq!(
            calendar.read_with(cx, |c, _| c.selection()),
            Selection::Single(Some(oct(21)))
        );
        assert_eq!(
            &*values.borrow(),
            &[
                (Selection::Single(Some(oct(20))), ChangeReason::ItemPress),
                (Selection::Single(Some(oct(21))), ChangeReason::ItemPress),
            ]
        );
    }

    #[gpui::test]
    fn calendar_day_observers_follow_only_their_own_state(cx: &mut TestAppContext) {
        let oct = |day| date(2026, Month::October, day);
        let (calendar, cx) = cx.add_window_view(|_, cx| {
            Calendar::new(
                oct(15),
                Selection::Range {
                    value: None,
                    anchor: None,
                },
                DateBounds::default(),
                cx,
            )
        });
        let heard = Rc::new(RefCell::new(Vec::new()));
        let _subscriptions = cx.update(|_, cx| {
            [15, 16, 17, 30].map(|day| {
                let heard = heard.clone();
                Calendar::observe_day(&calendar, oct(day), cx, move |state, _| {
                    heard
                        .borrow_mut()
                        .push((day, state.active, state.selected, state.visible));
                })
            })
        });
        let received = || {
            let mut states = std::mem::take(&mut *heard.borrow_mut());
            states.sort_unstable();
            states
        };
        cx.focus(&calendar);
        cx.simulate_keystrokes("right");
        assert_eq!(
            received(),
            [(15, false, false, true), (16, true, false, true)]
        );
        cx.simulate_keystrokes("right");
        assert_eq!(
            received(),
            [(16, false, false, true), (17, true, false, true)]
        );
        calendar.update(cx, |calendar, cx| {
            calendar.set_selection(
                Selection::Range {
                    value: Some((oct(15), oct(17))),
                    anchor: None,
                },
                cx,
            );
        });
        assert_eq!(
            received(),
            [
                (15, false, true, true),
                (16, false, true, true),
                (17, true, true, true)
            ]
        );
        calendar.update(cx, |calendar, cx| {
            calendar.set_month(date(2026, Month::November, 1), cx)
        });
        assert_eq!(
            received(),
            [
                (15, false, true, false),
                (16, false, true, false),
                (17, false, true, false),
                (30, false, false, false)
            ]
        );
    }

    #[gpui::test]
    fn calendar_refused_press_does_not_block_a_later_native_day_focus(cx: &mut TestAppContext) {
        use std::cell::Cell;

        let oct = |day| date(2026, Month::October, day);
        let refuse = Rc::new(Cell::new(true));
        let changes = Rc::new(RefCell::new(Vec::new()));
        let (calendar, cx) = cx.add_window_view(|_, cx| {
            let refuse = refuse.clone();
            let changes = changes.clone();
            Calendar::new(oct(16), Selection::Single(None), DateBounds::default(), cx)
                .with_focused_change_handler(move |day, details, _| {
                    changes
                        .borrow_mut()
                        .push((*day, details.interaction.reason));
                    if refuse.get() {
                        details.cancel();
                    }
                })
        });
        let target = point(px(110.), px(187.));
        let other = point(px(222.), px(155.));
        for (button, release) in [
            (MouseButton::Left, target),
            (MouseButton::Left, other),
            (MouseButton::Right, target),
        ] {
            refuse.set(true);
            cx.update(|_, cx| calendar.update(cx, |calendar, cx| calendar.show_date(oct(16), cx)));
            cx.focus(&calendar);
            cx.simulate_mouse_down(target, button, Modifiers::none());
            cx.simulate_mouse_up(release, button, Modifiers::none());
            cx.update(|window, cx| {
                assert!(calendar.read(cx).day_focus[&oct(16)].is_focused(window));
            });
            refuse.set(false);
            cx.simulate_click(target, Modifiers::none());
            cx.update(|window, cx| {
                assert!(calendar.read(cx).day_focus[&oct(20)].is_focused(window));
            });
            assert_eq!(
                changes.borrow().last(),
                Some(&(oct(20), ChangeReason::ItemPress))
            );
        }
    }

    #[gpui::test]
    fn calendar_pressing_days_outside_bounds_keeps_native_focus(cx: &mut TestAppContext) {
        let oct = |day| date(2026, Month::October, day);
        let (calendar, cx) = cx.add_window_view(|_, cx| {
            Calendar::new(
                oct(16),
                Selection::Single(None),
                DateBounds {
                    min: Some(oct(10)),
                    max: Some(oct(25)),
                },
                cx,
            )
        });
        cx.focus(&calendar);
        for position in [point(px(70.), px(123.)), point(px(150.), px(219.))] {
            cx.simulate_click(position, Modifiers::none());
            cx.update(|window, cx| {
                let calendar = calendar.read(cx);
                assert!(!calendar.day_focus.contains_key(&oct(5)));
                assert!(!calendar.day_focus.contains_key(&oct(28)));
                assert!(calendar.day_focus[&oct(16)].is_focused(window));
                assert_eq!(calendar.focused_date(), oct(16));
            });
        }
    }

    #[gpui::test]
    fn calendar_arrows_reveal_the_next_month_and_return_by_week(cx: &mut TestAppContext) {
        let oct = |day| date(2026, Month::October, day);
        let november = date(2026, Month::November, 1);
        let changes = Rc::new(RefCell::new(Vec::new()));
        let (calendar, cx) = cx.add_window_view(|_, cx| {
            let changes = changes.clone();
            Calendar::new(
                oct(30),
                Selection::Single(Some(oct(30))),
                DateBounds::default(),
                cx,
            )
            .with_month_change_handler(false, move |month, details, _| {
                changes
                    .borrow_mut()
                    .push((*month, details.interaction.reason));
            })
        });
        cx.focus(&calendar);
        cx.simulate_keystrokes("right");
        assert_eq!(calendar.read_with(cx, |c, _| c.focused_date()), oct(31));
        cx.simulate_keystrokes("right");
        assert_eq!(
            calendar.read_with(cx, |c, _| (c.month(), c.focused_date())),
            (november, november)
        );
        assert_eq!(
            &*changes.borrow(),
            &[(november, ChangeReason::ListNavigation)]
        );
        cx.simulate_keystrokes("up");
        assert_eq!(
            calendar.read_with(cx, |c, _| (c.month(), c.focused_date())),
            (oct(1), oct(25))
        );
    }

    #[gpui::test]
    fn calendar_controller_rejects_blocked_dates_and_wrong_shapes(cx: &mut TestAppContext) {
        let oct = |day| date(2026, Month::October, day);
        let (calendar, cx) = cx.add_window_view(|_, cx| {
            let mut calendar = Calendar::new(
                oct(16),
                Selection::Single(None),
                DateBounds {
                    min: Some(oct(5)),
                    max: None,
                },
                cx,
            );
            calendar.set_options(
                DatePickerCalendarOptions::default()
                    .with_unavailable_dates([DateMatcher::Date(oct(24))]),
                cx,
            );
            calendar
        });
        cx.update(|window, cx| {
            calendar.update(cx, |c, cx| {
                for invalid in [
                    json!("2026-10-01"),
                    json!("2026-10-24"),
                    json!(["2026-10-23"]),
                ] {
                    assert!(c.apply("setValue", &[invalid], cx).is_err());
                }
                assert_eq!(c.selection(), Selection::Single(None));
                assert!(c.apply("setValue", &[json!("2026-10-23")], cx).is_ok());
                assert_eq!(c.selection(), Selection::Single(Some(oct(23))));
                assert!(c.apply("next", &[], cx).is_ok());
                assert_eq!(c.month(), date(2026, Month::November, 1));
                let january = date(2027, Month::January, 5);
                c.focus_date(january, window, cx);
                assert_eq!(
                    (c.month(), c.focused_date()),
                    (date(2027, Month::January, 1), january)
                );
            });
        });
    }

    #[gpui::test]
    fn calendar_controlled_month_and_value_wait_for_owner(cx: &mut TestAppContext) {
        let last = date(2026, Month::October, 31);
        let first = date(2026, Month::November, 1);
        let months = Rc::new(RefCell::new(Vec::new()));
        let values = Rc::new(RefCell::new(Vec::new()));
        let (calendar, cx) = cx.add_window_view(|_, cx| {
            let months = months.clone();
            let values = values.clone();
            Calendar::new(
                last,
                Selection::Single(Some(last)),
                DateBounds::default(),
                cx,
            )
            .with_month_change_handler(true, move |month, details, _| {
                months
                    .borrow_mut()
                    .push((*month, details.interaction.reason));
            })
            .with_value_change_handler(true, move |value, _, _| {
                values.borrow_mut().push(value.clone());
            })
        });
        cx.focus(&calendar);
        cx.simulate_keystrokes("right");
        assert_eq!(&*months.borrow(), &[(first, ChangeReason::ListNavigation)]);
        calendar.read_with(cx, |c, _| {
            assert_eq!(c.month(), date(2026, Month::October, 1));
            assert_eq!(c.focused_date(), last);
        });
        cx.simulate_keystrokes("right");
        calendar.update(cx, |c, cx| {
            c.set_month(first, cx);
            c.set_options(
                DatePickerCalendarOptions {
                    today: Some(date(2026, Month::October, 16)),
                    ..Default::default()
                },
                cx,
            );
        });
        cx.simulate_keystrokes("enter");
        let proposed = Selection::Single(Some(first));
        assert_eq!(&*values.borrow(), std::slice::from_ref(&proposed));
        calendar.read_with(cx, |c, _| {
            assert_eq!((c.month(), c.focused_date()), (first, first));
            assert_eq!(c.selection(), Selection::Single(Some(last)));
            assert_eq!(
                c.form_values(),
                selection_entries(&Selection::Single(Some(last)))
            );
        });
        calendar.update(cx, |c, cx| c.set_selection(proposed.clone(), cx));
        assert_eq!(calendar.read_with(cx, |c, _| c.selection()), proposed);
    }

    #[gpui::test]
    fn calendar_refused_focus_and_anchor_proposals_keep_the_current_state(cx: &mut TestAppContext) {
        let oct = |day| date(2026, Month::October, day);
        let requests = Rc::new(RefCell::new(Vec::new()));
        let (calendar, cx) = cx.add_window_view(|_, cx| {
            let requests = requests.clone();
            Calendar::new(
                oct(16),
                Selection::Range {
                    value: None,
                    anchor: None,
                },
                DateBounds::default(),
                cx,
            )
            .with_focused_change_handler(move |day, details, _| {
                requests
                    .borrow_mut()
                    .push((*day, details.interaction.reason));
                details.cancel();
            })
            .with_anchor_change_handler(|anchor, details, _| {
                if anchor.is_none() {
                    details.cancel();
                }
            })
        });
        cx.focus(&calendar);
        cx.simulate_keystrokes("enter right");
        cx.update(|window, cx| {
            calendar.update(cx, |c, cx| {
                c.focus_date(date(2026, Month::November, 20), window, cx)
            });
        });
        cx.simulate_click(point(px(110.), px(187.)), Modifiers::none());
        cx.simulate_keystrokes("escape");
        calendar.read_with(cx, |c, _| {
            assert_eq!((c.month(), c.focused_date()), (oct(1), oct(16)));
            assert_eq!(c.inspect().properties["focused"], "2026-10-16");
            assert_eq!(c.inspect().properties["anchor"], "2026-10-16");
            assert_eq!(
                c.selection(),
                Selection::Range {
                    value: None,
                    anchor: Some(oct(16))
                }
            );
        });
        assert_eq!(
            &*requests.borrow(),
            &[
                (oct(17), ChangeReason::ListNavigation),
                (date(2026, Month::November, 20), ChangeReason::Imperative),
                (oct(20), ChangeReason::ItemPress),
            ],
        );
    }

    #[gpui::test]
    fn calendar_accessible_range_dates_are_disabled_only_while_they_cannot_end_the_range(
        cx: &mut TestAppContext,
    ) {
        let oct = |day| date(2026, Month::October, day);
        let (calendar, cx) = cx.add_window_view(|_, cx| {
            let mut calendar = Calendar::new(
                oct(16),
                Selection::Range {
                    value: None,
                    anchor: None,
                },
                DateBounds::default(),
                cx,
            );
            calendar.set_options(
                DatePickerCalendarOptions {
                    range_rules: RangeRules {
                        min_days: Some(3),
                        max_days: Some(5),
                        ..Default::default()
                    },
                    unavailable: Some(Box::new(move |date| date == oct(21))),
                    ..Default::default()
                },
                cx,
            );
            calendar
        });
        cx.focus(&calendar);
        cx.simulate_keystrokes("enter");
        let disabled = |c: &Calendar, day, cx: &mut Context<Calendar>| {
            let element = c.day(oct(day), false, c.displayed_range(), cx);
            let mut node = Node::new(Role::Cell);
            element.write_a11y_info(&mut node);
            node.is_disabled()
        };
        calendar.update(cx, |c, cx| {
            for day in [16, 18, 20] {
                assert!(!disabled(c, day, cx));
            }
            for day in [15, 17, 22] {
                assert!(disabled(c, day, cx));
            }
        });
        cx.simulate_keystrokes("right right enter");
        calendar.update(cx, |c, cx| {
            assert!(!disabled(c, 17, cx));
            assert_eq!(
                c.form_values(),
                selection_entries(&Selection::Range {
                    anchor: None,
                    value: Some((oct(16), oct(18)))
                })
            );
        });
    }

    #[gpui::test]
    fn calendar_locked_views_guard_user_and_controller_changes(cx: &mut TestAppContext) {
        let oct = |day| date(2026, Month::October, day);
        let (calendar, cx) = cx.add_window_view(|_, cx| {
            Calendar::new(oct(16), Selection::Single(None), DateBounds::default(), cx)
        });
        for disabled in [true, false] {
            calendar.update(cx, |c, cx| {
                c.set_options(
                    DatePickerCalendarOptions {
                        disabled,
                        read_only: !disabled,
                        ..Default::default()
                    },
                    cx,
                );
                c.set_required(true, cx);
                assert!(!c.select(Selection::Single(Some(oct(20))), cx));
                assert_eq!(c.navigate_to_month(oct(1), cx), !disabled);
                assert_eq!(c.page_target(false).is_none(), disabled);
                assert!(c.violations().is_empty());
            });
            cx.simulate_accessibility_activation();
            cx.simulate_click(point(px(110.), px(187.)), Modifiers::none());
            calendar.read_with(cx, |c, _| {
                assert_eq!(c.selection(), Selection::Single(None));
                assert_eq!(c.focused_date(), if disabled { oct(16) } else { oct(20) });
            });
            let tree = cx
                .update(|window, _| window.debug_a11y_tree_json())
                .unwrap();
            let tree: Value = serde_json::from_str(&tree).unwrap();
            assert_eq!(
                tree["frame"]["tab_stop_count"],
                if disabled { 0 } else { 3 }
            );
        }
    }

    #[gpui::test]
    fn calendar_canceled_month_and_value_proposals_preserve_focus_and_form_values(
        cx: &mut TestAppContext,
    ) {
        let oct = |day| date(2026, Month::October, day);
        let (calendar, cx) = cx.add_window_view(|_, cx| {
            Calendar::new(
                oct(31),
                Selection::Single(Some(oct(31))),
                DateBounds::default(),
                cx,
            )
            .with_month_change_handler(false, |_, details, _| details.cancel())
            .with_value_change_handler(false, |_, details, _| details.cancel())
        });
        cx.focus(&calendar);
        cx.simulate_keystrokes("right left enter");
        calendar.read_with(cx, |c, _| {
            assert_eq!((c.month(), c.focused_date()), (oct(1), oct(30)));
            assert_eq!(c.selection(), Selection::Single(Some(oct(31))));
            assert_eq!(c.form_values(), vec![FormValue::Text("2026-10-31".into())]);
        });
        calendar.update(cx, |c, cx| {
            assert!(c.apply("next", &[], cx).is_err());
            assert!(c.apply("setValue", &[json!("2026-10-30")], cx).is_err());
        });
    }

    #[gpui::test]
    fn month_buttons_restore_the_preferred_tab_stop(cx: &mut TestAppContext) {
        let oct = |day| date(2026, Month::October, day);
        let nov = |day| date(2026, Month::November, day);
        let (calendar, cx) = cx.add_window_view(|_, cx| {
            let mut calendar = Calendar::new(
                oct(1),
                Selection::Single(Some(oct(20))),
                DateBounds {
                    min: None,
                    max: Some(nov(30)),
                },
                cx,
            );
            calendar.set_options(
                DatePickerCalendarOptions {
                    today: Some(oct(16)),
                    unavailable: Some(Box::new(move |date| date == nov(1))),
                    ..Default::default()
                },
                cx,
            );
            calendar
        });
        assert_eq!(calendar.read_with(cx, |c, _| c.focused_date()), oct(20));
        cx.simulate_click(point(px(274.), px(26.)), Modifiers::none());
        calendar.read_with(cx, |c, _| {
            assert_eq!(c.month(), nov(1));
            assert_eq!(c.focused_date(), nov(2));
            assert!(c.page_target(false).is_none());
        });
        cx.simulate_click(point(px(26.), px(26.)), Modifiers::none());
        assert_eq!(calendar.read_with(cx, |c, _| c.focused_date()), oct(20));
    }

    #[gpui::test]
    fn outside_days_respect_bounds_but_can_focus_when_unavailable(cx: &mut TestAppContext) {
        let sep = |day| date(2026, Month::September, day);
        let oct = |day| date(2026, Month::October, day);
        let (calendar, cx) = cx.add_window_view(|_, cx| {
            let mut calendar = Calendar::new(
                oct(16),
                Selection::Single(None),
                DateBounds {
                    min: Some(sep(28)),
                    max: Some(oct(31)),
                },
                cx,
            );
            calendar.set_options(
                DatePickerCalendarOptions {
                    show_outside_days: true,
                    unavailable: Some(Box::new(move |date| date == sep(28))),
                    ..Default::default()
                },
                cx,
            );
            calendar
        });
        cx.focus(&calendar);
        cx.simulate_click(point(px(30.), px(91.)), Modifiers::none());
        calendar.read_with(cx, |c, _| {
            assert_eq!((c.month(), c.focused_date()), (oct(1), oct(16)));
            assert_eq!(c.selection(), Selection::Single(None));
        });
        cx.simulate_click(point(px(70.), px(91.)), Modifiers::none());
        calendar.read_with(cx, |c, _| {
            assert_eq!((c.month(), c.focused_date()), (sep(1), sep(28)));
            assert_eq!(c.selection(), Selection::Single(None));
        });
        cx.update(|_, cx| calendar.update(cx, |c, cx| c.set_month(oct(1), cx)));
        let next = point(px(30.), px(251.));
        cx.simulate_click(next, Modifiers::none());
        calendar.read_with(cx, |c, _| {
            assert_eq!(c.month(), oct(1));
            assert_eq!(c.selection(), Selection::Single(None));
        });
        cx.update(|_, cx| calendar.update(cx, |c, cx| c.set_bounds(DateBounds::default(), cx)));
        cx.simulate_click(next, Modifiers::none());
        let november = date(2026, Month::November, 1);
        calendar.read_with(cx, |c, _| {
            assert_eq!((c.month(), c.focused_date()), (november, november));
            assert_eq!(c.selection(), Selection::Single(Some(november)));
        });
    }

    #[gpui::test]
    fn range_hover_returns_to_keyboard_focus_when_pointer_leaves(cx: &mut TestAppContext) {
        let oct = |day| date(2026, Month::October, day);
        let (calendar, cx) = cx.add_window_view(|_, cx| {
            Calendar::new(
                oct(16),
                Selection::Range {
                    value: None,
                    anchor: None,
                },
                DateBounds::default(),
                cx,
            )
        });
        cx.focus(&calendar);
        cx.simulate_keystrokes("enter");
        let shown = |first, last| Some((oct(first), oct(last)));
        assert_eq!(
            calendar.read_with(cx, |c, _| c.displayed_range()),
            shown(16, 16)
        );
        cx.simulate_mouse_move(point(px(70.), px(187.)), None, Modifiers::none());
        cx.run_until_parked();
        assert_eq!(
            calendar.read_with(cx, |c, _| c.displayed_range()),
            shown(16, 19)
        );
        cx.simulate_mouse_move(point(px(305.), px(187.)), None, Modifiers::none());
        cx.run_until_parked();
        assert_eq!(
            calendar.read_with(cx, |c, _| c.displayed_range()),
            shown(16, 16)
        );
    }

    #[gpui::test]
    fn multiple_keyboard_toggles_emit_sorted_values(cx: &mut TestAppContext) {
        let oct = |day| date(2026, Month::October, day);
        let (calendar, cx) = cx.add_window_view(|_, cx| {
            Calendar::new(
                oct(20),
                Selection::Multiple(BTreeSet::new()),
                DateBounds::default(),
                cx,
            )
        });
        let changes = Rc::new(RefCell::new(Vec::new()));
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&calendar, {
                let changes = changes.clone();
                move |_, event: &DateChanged, _| changes.borrow_mut().push(event.0.clone())
            })
        });
        cx.focus(&calendar);
        for key in ["enter", "left", "space", "right", "enter"] {
            cx.simulate_keystrokes(key);
            cx.simulate_event(gpui::KeyUpEvent {
                keystroke: gpui::Keystroke::parse(key).unwrap(),
            });
        }
        let multiple = |dates: &[Date]| Selection::Multiple(dates.iter().copied().collect());
        assert_eq!(
            *changes.borrow(),
            [
                multiple(&[oct(20)]),
                multiple(&[oct(19), oct(20)]),
                multiple(&[oct(19)])
            ]
        );
        cx.update(|_, cx| {
            calendar.update(cx, |calendar, cx| {
                assert!(!calendar.select(Selection::Single(Some(oct(20))), cx));
                assert!(
                    calendar
                        .apply("setValue", &[json!(["2026-10-21", "soon"])], cx)
                        .is_err()
                );
                assert_eq!(calendar.selection(), multiple(&[oct(19)]));
            });
        });
        assert_eq!(changes.borrow().len(), 3);
    }

    #[gpui::test]
    fn calendar_form_and_agent_restore_the_initial_selection(cx: &mut TestAppContext) {
        let feb = |day| date(2024, Month::February, day);
        let (calendar, cx) = cx.add_window_view(|_, cx| {
            Calendar::new(
                feb(1),
                Selection::Single(Some(feb(1))),
                DateBounds::default(),
                cx,
            )
        });
        cx.update(|_, cx| {
            calendar.update(cx, |calendar, cx| {
                calendar.set_required(true, cx);
                calendar.set_options(
                    DatePickerCalendarOptions {
                        months: 2,
                        page_by_view: true,
                        unavailable: Some(Box::new(move |day| day == feb(3))),
                        ..Default::default()
                    },
                    cx,
                );
                assert!(
                    calendar
                        .apply("setValue", &[json!("2024-02-03")], cx)
                        .is_err()
                );
                calendar.apply("setValue", &[Value::Null], cx).unwrap();
                assert_eq!(calendar.violations()[0].code, "valueMissing");
                calendar.apply("next", &[], cx).unwrap();
                assert_eq!(calendar.inspect().properties["month"], json!("2024-04"));
                calendar.reset(cx);
                assert_eq!(
                    calendar.form_values(),
                    vec![FormValue::Text("2024-02-01".into())]
                );
                assert!(calendar.violations().is_empty());
            })
        });
    }

    #[gpui::test]
    fn calendar_month_and_year_options_expose_labels_and_bounds(cx: &mut TestAppContext) {
        let (calendar, cx) = cx.add_window_view(|_, cx| {
            let mut calendar = Calendar::new(
                date(2026, Month::October, 16),
                Selection::Single(None),
                DateBounds {
                    min: Some(date(2024, Month::March, 10)),
                    max: Some(date(2026, Month::November, 2)),
                },
                cx,
            );
            calendar.set_options(
                DatePickerCalendarOptions {
                    month_year_selects: true,
                    ..Default::default()
                },
                cx,
            );
            calendar
        });
        cx.update(|_, cx| {
            let selectors = calendar.read(cx).selectors.as_ref().unwrap();
            let month = selectors.month.read(cx).inspect();
            assert_eq!(month.value, json!(9));
            assert_eq!(month.items[..2], ["January", "February"]);
            assert_eq!(month.properties["disabledItems"], json!([11]));
            let year = selectors.year.read(cx).inspect();
            assert_eq!(year.items, ["2024", "2025", "2026"]);
            assert_eq!(year.value, json!(2));
        });
        calendar.update(cx, |calendar, cx| {
            calendar.set_bounds(DateBounds::default(), cx);
            calendar.set_month(date(1990, Month::June, 1), cx);
        });
        cx.update(|_, cx| {
            let years = &calendar
                .read(cx)
                .selectors
                .as_ref()
                .unwrap()
                .year
                .read(cx)
                .inspect()
                .items;
            assert_eq!(
                (
                    years.first().unwrap().as_str(),
                    years.last().unwrap().as_str()
                ),
                ("1980", "2000")
            );
        });
        calendar.update(cx, |calendar, cx| {
            calendar.set_locale(Some("en-US"), cx);
            calendar.set_month(date(50, Month::June, 1), cx);
        });
        cx.update(|_, cx| {
            let year = calendar
                .read(cx)
                .selectors
                .as_ref()
                .unwrap()
                .year
                .read(cx)
                .inspect();
            assert_eq!(year.items[year.value.as_u64().unwrap() as usize], "50");
        });
    }

    #[gpui::test]
    fn month_selectors_jump_and_respect_partial_years(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut calendar = Calendar::new(
                date(2025, Month::June, 1),
                Selection::Single(None),
                DateBounds {
                    min: Some(date(2024, Month::November, 12)),
                    max: Some(date(2026, Month::March, 6)),
                },
                cx,
            );
            calendar.set_options(
                DatePickerCalendarOptions {
                    month_year_selects: true,
                    ..Default::default()
                },
                cx,
            );
            calendar
        });
        let (month, year) = view.read_with(cx, |v, _| {
            let selectors = v.selectors.as_ref().unwrap();
            (selectors.month.clone(), selectors.year.clone())
        });
        cx.focus(&year);
        cx.simulate_keystrokes("home enter");
        view.read_with(cx, |v, _| {
            assert_eq!(v.month(), date(2024, Month::November, 1))
        });
        cx.focus(&month);
        cx.simulate_keystrokes("end enter");
        view.read_with(cx, |v, _| {
            assert_eq!(v.month(), date(2024, Month::December, 1));
            assert_eq!(v.selection(), Selection::Single(None));
        });
    }

    #[gpui::test]
    fn rtl_navigation_crosses_visible_months_before_turning_the_page(cx: &mut TestAppContext) {
        let january = date(2024, Month::January, 1);
        let february = date(2024, Month::February, 1);
        let march = date(2024, Month::March, 1);
        let (calendar, cx) = cx.add_window_view(|_, cx| {
            let mut calendar = Calendar::new(
                date(2024, Month::January, 31),
                Selection::Single(None),
                DateBounds::default(),
                cx,
            );
            calendar.set_options(
                DatePickerCalendarOptions {
                    months: 2,
                    page_by_view: true,
                    rtl: true,
                    ..DatePickerCalendarOptions::default()
                },
                cx,
            );
            calendar
        });
        cx.focus(&calendar);
        cx.simulate_keystrokes("left enter");
        calendar.read_with(cx, |calendar, _| {
            assert_eq!(calendar.month(), january);
            assert_eq!(calendar.selection(), Selection::Single(Some(february)));
        });
        cx.simulate_keystrokes("pagedown enter");
        calendar.read_with(cx, |calendar, _| {
            assert_eq!(calendar.month(), march);
            assert_eq!(calendar.selection(), Selection::Single(Some(march)));
        });
    }

    #[gpui::test]
    fn invalid_range_ends_keep_the_anchor(cx: &mut TestAppContext) {
        let friday = date(2024, Month::October, 4);
        let monday = date(2024, Month::October, 7);
        let (calendar, cx) = cx.add_window_view(|_, cx| {
            let mut calendar = Calendar::new(
                friday,
                Selection::Range {
                    value: None,
                    anchor: None,
                },
                DateBounds::default(),
                cx,
            );
            calendar.set_options(
                DatePickerCalendarOptions {
                    unavailable: Some(Box::new(|date| {
                        matches!(date.weekday(), Weekday::Saturday | Weekday::Sunday)
                    })),
                    range_rules: RangeRules {
                        min_days: Some(4),
                        max_days: Some(4),
                        allow_unavailable: true,
                    },
                    ..DatePickerCalendarOptions::default()
                },
                cx,
            );
            assert!(!calendar.select(
                Selection::Range {
                    value: Some((friday, friday)),
                    anchor: None
                },
                cx,
            ));
            calendar
        });
        cx.focus(&calendar);
        cx.simulate_keystrokes("space right enter right space");
        calendar.read_with(cx, |calendar, _| {
            assert_eq!(
                calendar.selection(),
                Selection::Range {
                    value: None,
                    anchor: Some(friday)
                }
            );
        });
        cx.simulate_keystrokes("right enter");
        calendar.read_with(cx, |calendar, _| {
            assert_eq!(
                calendar.selection(),
                Selection::Range {
                    value: Some((friday, monday)),
                    anchor: None
                }
            );
        });
    }

    #[gpui::test]
    fn keyboard_pages_and_clamps_single_selection(cx: &mut TestAppContext) {
        let max = date(2025, Month::February, 26);
        let (calendar, cx) = cx.add_window_view(|_, cx| {
            Calendar::new(
                date(2024, Month::January, 31),
                Selection::Single(None),
                DateBounds {
                    min: None,
                    max: Some(max),
                },
                cx,
            )
        });
        cx.focus(&calendar);
        cx.simulate_keystrokes("pagedown enter");
        calendar.read_with(cx, |calendar, _| {
            assert_eq!(
                calendar.selection(),
                Selection::Single(Some(date(2024, Month::February, 29)))
            );
        });
        cx.simulate_keystrokes("shift-pagedown right space");
        calendar.read_with(cx, |calendar, _| {
            assert_eq!(calendar.selection(), Selection::Single(Some(max)));
        });
    }

    #[gpui::test]
    fn keyboard_commits_and_cancels_ranges(cx: &mut TestAppContext) {
        let start = date(2024, Month::March, 1);
        let end = date(2024, Month::February, 29);
        let (calendar, cx) = cx.add_window_view(|_, cx| {
            Calendar::new(
                start,
                Selection::Range {
                    value: None,
                    anchor: None,
                },
                DateBounds::default(),
                cx,
            )
        });
        let changes = Rc::new(RefCell::new(Vec::new()));
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&calendar, {
                let changes = changes.clone();
                move |_, event: &DateChanged, _| changes.borrow_mut().push(event.0.clone())
            })
        });
        cx.focus(&calendar);
        cx.simulate_keystrokes("space");
        calendar.read_with(cx, |calendar, _| {
            assert_eq!(
                calendar.selection(),
                Selection::Range {
                    value: None,
                    anchor: Some(start)
                }
            );
        });
        assert!(changes.borrow().is_empty());
        cx.simulate_keystrokes("left");
        assert_eq!(
            calendar.read_with(cx, |c, _| c.displayed_range()),
            Some((end, start))
        );
        assert!(changes.borrow().is_empty());
        cx.simulate_keystrokes("enter");
        assert_eq!(
            *changes.borrow(),
            [Selection::Range {
                value: Some((end, start)),
                anchor: None
            }]
        );
        cx.simulate_keystrokes("right space right");
        assert_eq!(
            calendar.read_with(cx, |c, _| c.displayed_range()),
            Some((start, start.next_day().unwrap()))
        );
        cx.simulate_keystrokes("escape");
        assert_eq!(changes.borrow().len(), 1);
        calendar.read_with(cx, |calendar, _| {
            assert_eq!(
                calendar.selection(),
                Selection::Range {
                    value: Some((end, start)),
                    anchor: None
                }
            );
        });
    }
}
