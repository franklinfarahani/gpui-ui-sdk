//! Upstream `components/date-picker/date-picker.ts`.
//!
//! Compose a [`DatePicker`] with an input, trigger and content. Its calendar
//! slots use the same parts as Calendar. GPUI focus handles and deferred
//! elements replace browser focus and portal placement.

use crate::{
    calendar::{
        Calendar, CalendarAnchorChangeReason, CalendarController, CalendarMode,
        CalendarMonthChangeReason, CalendarOptions, CalendarPageBy, CalendarValue, DateBounds,
        DateMatchers, ISOMonth, RangeRules, allowed_range, create_calendar_controller,
        month_to_show,
    },
    date::{
        self, DateTimeFormatOptions, ISODate, MonthFormat, NameWidth, NumericFormat, WeekdayWidth,
    },
    dates::utility::parse_iso_date,
    kernel::{
        ChangeDetails, ChangeOptions, ChangeReason, DismissAttemptDetails, EventDetails,
        InputEvent, PropKind, PropSchema, dispatch,
    },
    popups::{
        Modal, POPOVER_PRESET, PopupChangeOptions, PopupController, PopupOpenOptions, PopupOptions,
        PopupResult, Presentation, create_popup,
    },
};
use gpui::{App, Bounds, Pixels, SharedString, Window};
use std::{
    cell::{Cell, OnceCell, RefCell},
    future::Future,
    rc::Rc,
};

mod agent;
mod form;
mod slots;
pub use slots::*;

/// The number of dates selected by the picker.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum DatePickerMode {
    /// One day.
    #[default]
    #[doc(alias = "single")]
    Single,
    /// A range with two endpoints.
    #[doc(alias = "range")]
    Range,
}

/// The date picker's selection.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum DatePickerValue {
    /// A single ISO date.
    Single(ISODate),
    /// Inclusive start and end.
    Range([ISODate; 2]),
    /// No selection.
    #[default]
    None,
}

/// Overrides the reason and native event for a controller action.
pub type DatePickerChangeOptions<R = ChangeReason> = ChangeOptions<R>;

/// Why the date picker's value state changes.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum DatePickerValueChangeReason {
    /// The `item-press` reason.
    #[doc(alias = "item-press")]
    ItemPress,
    /// The `input-commit` reason.
    #[doc(alias = "input-commit")]
    InputCommit,
    /// The `preset-press` reason.
    #[doc(alias = "preset-press")]
    PresetPress,
    /// The `clear-press` reason.
    #[doc(alias = "clear-press")]
    ClearPress,
    /// The `reset` reason.
    #[doc(alias = "reset")]
    Reset,
    /// The `restore` reason.
    #[doc(alias = "restore")]
    Restore,
    /// The `imperative` reason.
    #[doc(alias = "imperative")]
    #[default]
    Imperative,
}

impl From<DatePickerValueChangeReason> for ChangeReason {
    fn from(reason: DatePickerValueChangeReason) -> Self {
        match reason {
            DatePickerValueChangeReason::ItemPress => Self::ItemPress,
            DatePickerValueChangeReason::InputCommit => Self::InputCommit,
            DatePickerValueChangeReason::PresetPress => Self::PresetPress,
            DatePickerValueChangeReason::ClearPress => Self::ClearPress,
            DatePickerValueChangeReason::Reset => Self::Reset,
            DatePickerValueChangeReason::Restore => Self::Restore,
            DatePickerValueChangeReason::Imperative => Self::Imperative,
        }
    }
}

/// Why the date picker's month state changes.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum DatePickerMonthChangeReason {
    /// The `imperative` reason.
    #[doc(alias = "imperative")]
    #[default]
    Imperative,
    /// The `input-commit` reason.
    #[doc(alias = "input-commit")]
    InputCommit,
    /// The `item-press` reason.
    #[doc(alias = "item-press")]
    ItemPress,
    /// The `list-navigation` reason.
    #[doc(alias = "list-navigation")]
    ListNavigation,
    /// The `next-press` reason.
    #[doc(alias = "next-press")]
    NextPress,
    /// The `preset-press` reason.
    #[doc(alias = "preset-press")]
    PresetPress,
    /// The `previous-press` reason.
    #[doc(alias = "previous-press")]
    PreviousPress,
    /// The `select-change` reason.
    #[doc(alias = "select-change")]
    SelectChange,
}

impl From<DatePickerMonthChangeReason> for ChangeReason {
    fn from(reason: DatePickerMonthChangeReason) -> Self {
        match reason {
            DatePickerMonthChangeReason::Imperative => Self::Imperative,
            DatePickerMonthChangeReason::InputCommit => Self::InputCommit,
            DatePickerMonthChangeReason::ItemPress => Self::ItemPress,
            DatePickerMonthChangeReason::ListNavigation => Self::ListNavigation,
            DatePickerMonthChangeReason::NextPress => Self::NextPress,
            DatePickerMonthChangeReason::PresetPress => Self::PresetPress,
            DatePickerMonthChangeReason::PreviousPress => Self::PreviousPress,
            DatePickerMonthChangeReason::SelectChange => Self::Imperative,
        }
    }
}

/// Why the date picker's open state changes.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum DatePickerOpenChangeReason {
    /// The `trigger-press` reason.
    #[doc(alias = "trigger-press")]
    TriggerPress,
    /// The `item-press` reason.
    #[doc(alias = "item-press")]
    ItemPress,
    /// The `preset-press` reason.
    #[doc(alias = "preset-press")]
    PresetPress,
    /// The `outside-press` reason.
    #[doc(alias = "outside-press")]
    OutsidePress,
    /// The `escape-key` reason.
    #[doc(alias = "escape-key")]
    EscapeKey,
    /// The `focus-out` reason.
    #[doc(alias = "focus-out")]
    FocusOut,
    /// The `window-blur` reason.
    #[doc(alias = "window-blur")]
    WindowBlur,
    /// The `close-press` reason.
    #[doc(alias = "close-press")]
    ClosePress,
    /// The `back` reason.
    #[doc(alias = "back")]
    Back,
    /// The `swipe` reason.
    #[doc(alias = "swipe")]
    Swipe,
    /// The `anchor-hidden` reason.
    #[doc(alias = "anchor-hidden")]
    AnchorHidden,
    /// The `imperative` reason.
    #[doc(alias = "imperative")]
    #[default]
    Imperative,
}

impl From<DatePickerOpenChangeReason> for ChangeReason {
    fn from(reason: DatePickerOpenChangeReason) -> Self {
        match reason {
            DatePickerOpenChangeReason::TriggerPress => Self::TriggerPress,
            DatePickerOpenChangeReason::ItemPress => Self::ItemPress,
            DatePickerOpenChangeReason::PresetPress => Self::PresetPress,
            DatePickerOpenChangeReason::OutsidePress => Self::OutsidePress,
            DatePickerOpenChangeReason::EscapeKey => Self::EscapeKey,
            DatePickerOpenChangeReason::FocusOut => Self::FocusOut,
            DatePickerOpenChangeReason::WindowBlur => Self::WindowBlur,
            DatePickerOpenChangeReason::ClosePress => Self::ClosePress,
            DatePickerOpenChangeReason::Back => Self::Back,
            DatePickerOpenChangeReason::Swipe => Self::Swipe,
            DatePickerOpenChangeReason::AnchorHidden => Self::AnchorHidden,
            DatePickerOpenChangeReason::Imperative => Self::Imperative,
        }
    }
}

impl From<ChangeReason> for DatePickerOpenChangeReason {
    fn from(reason: ChangeReason) -> Self {
        match reason {
            ChangeReason::TriggerPress => Self::TriggerPress,
            ChangeReason::ItemPress => Self::ItemPress,
            ChangeReason::PresetPress => Self::PresetPress,
            ChangeReason::OutsidePress => Self::OutsidePress,
            ChangeReason::EscapeKey => Self::EscapeKey,
            ChangeReason::FocusOut => Self::FocusOut,
            ChangeReason::WindowBlur => Self::WindowBlur,
            ChangeReason::ClosePress => Self::ClosePress,
            ChangeReason::Back => Self::Back,
            ChangeReason::Swipe => Self::Swipe,
            ChangeReason::AnchorHidden => Self::AnchorHidden,
            _ => Self::Imperative,
        }
    }
}

/// A dismissal gesture the date picker can refuse.
pub type DatePickerDismissReason = crate::kernel::DismissAttemptReason;

type Listener<T, R> = Rc<dyn Fn(T, &mut ChangeDetails<R, InputEvent>)>;

/// The settings for a date picker.
#[derive(Clone)]
pub struct DatePickerOptions {
    /// Controlled first month.
    pub month: Option<ISOMonth>,
    /// Initial uncontrolled month.
    #[doc(alias = "defaultMonth")]
    pub default_month: Option<ISOMonth>,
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
    /// Enable diagnostics.
    pub debug: bool,
    /// Shape of the selected value.
    pub mode: DatePickerMode,
    /// The owner's controlled selection.
    pub value: Option<DatePickerValue>,
    /// The starting selection for an uncontrolled picker.
    #[doc(alias = "defaultValue")]
    pub default_value: DatePickerValue,
    /// Observes or cancels a value proposal.
    #[doc(alias = "onValueChange")]
    pub on_value_change: Option<Listener<DatePickerValue, DatePickerValueChangeReason>>,
    /// Observes or cancels a month proposal.
    #[doc(alias = "onMonthChange")]
    pub on_month_change: Option<Listener<ISOMonth, DatePickerMonthChangeReason>>,
    /// The owner's controlled open state.
    pub open: Option<bool>,
    /// Whether the popup starts open.
    #[doc(alias = "defaultOpen")]
    pub default_open: bool,
    /// Observes or cancels an open state proposal.
    #[doc(alias = "onOpenChange")]
    pub on_open_change: Option<Listener<bool, DatePickerOpenChangeReason>>,
    /// Reports when opening or closing settles.
    #[doc(alias = "onOpenChangeComplete")]
    pub on_open_change_complete: Option<Rc<dyn Fn(bool)>>,
    /// Closes the popup after a complete selection.
    #[doc(alias = "closeOnSelect")]
    pub close_on_select: bool,
    /// Selects popover, sheet or adaptive presentation.
    pub presentation: Option<Presentation>,
    /// Form name for the selection.
    pub name: Option<String>,
    /// Form name for the start of a range.
    #[doc(alias = "startName")]
    pub start_name: Option<String>,
    /// Form name for the end of a range.
    #[doc(alias = "endName")]
    pub end_name: Option<String>,
    /// Identifies the form owner outside the picker.
    pub form: Option<String>,
    /// Requires a value for form submission.
    pub required: bool,
    /// External handle to the picker.
    pub controller: Option<DatePickerController>,
    /// Permits dismissal by outside press or Escape.
    pub dismissible: Option<bool>,
    /// Reports a refused dismissal gesture.
    #[doc(alias = "onDismissAttempt")]
    pub on_dismiss_attempt: Option<Rc<dyn Fn(DismissAttemptDetails)>>,
}

impl std::fmt::Debug for DatePickerOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DatePickerOptions")
            .field("mode", &self.mode)
            .field("value", &self.value)
            .field("month", &self.month)
            .field("open", &self.open)
            .field("disabled", &self.disabled)
            .finish_non_exhaustive()
    }
}

impl Default for DatePickerOptions {
    fn default() -> Self {
        let calendar = CalendarOptions::default();
        Self {
            month: calendar.month,
            default_month: calendar.default_month,
            min: calendar.min,
            max: calendar.max,
            unavailable: calendar.unavailable,
            disabled: calendar.disabled,
            read_only: calendar.read_only,
            months: calendar.months,
            page_by: calendar.page_by,
            locale: calendar.locale,
            week_starts_on: calendar.week_starts_on,
            weekday_format: calendar.weekday_format,
            month_format: calendar.month_format,
            fixed_weeks: calendar.fixed_weeks,
            show_outside_days: calendar.show_outside_days,
            today: calendar.today,
            time_zone: calendar.time_zone,
            min_days: calendar.min_days,
            max_days: calendar.max_days,
            allow_unavailable: calendar.allow_unavailable,
            debug: calendar.debug,
            mode: Default::default(),
            value: Default::default(),
            default_value: Default::default(),
            on_value_change: Default::default(),
            on_month_change: Default::default(),
            open: Default::default(),
            default_open: Default::default(),
            on_open_change: Default::default(),
            on_open_change_complete: Default::default(),
            close_on_select: true,
            presentation: Default::default(),
            name: Default::default(),
            start_name: Default::default(),
            end_name: Default::default(),
            form: Default::default(),
            required: Default::default(),
            controller: Default::default(),
            dismissible: Default::default(),
            on_dismiss_attempt: Default::default(),
        }
    }
}

/// State used to render the date-picker root.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DatePickerState {
    /// The committed selection.
    pub value: DatePickerValue,
    /// Choice of single date or range.
    pub mode: DatePickerMode,
    /// Whether the popup is open.
    pub open: bool,
    /// Whether interaction is disabled.
    pub disabled: bool,
    /// Whether value changes are disabled.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// Whether either input contains invalid text.
    pub invalid: bool,
}

/// Metadata for the date picker's options and slots.
#[derive(Debug)]
pub struct DatePickerPrimitive;

impl DatePickerPrimitive {
    /// The root option types.
    #[must_use]
    pub fn options() -> PropSchema {
        let mut schema = PropSchema::default();
        schema = schema.with("month", PropKind::String);
        schema = schema.with("defaultMonth", PropKind::String);
        schema = schema.with("min", PropKind::String);
        schema = schema.with("max", PropKind::String);
        schema = schema.with("unavailable", PropKind::List);
        schema = schema.with("disabled", PropKind::Boolean);
        schema = schema.with("readOnly", PropKind::Boolean);
        schema = schema.with("months", PropKind::Number);
        schema = schema.with("pageBy", PropKind::String);
        schema = schema.with("locale", PropKind::String);
        schema = schema.with("weekStartsOn", PropKind::Number);
        schema = schema.with("weekdayFormat", PropKind::String);
        schema = schema.with("monthFormat", PropKind::String);
        schema = schema.with("fixedWeeks", PropKind::Boolean);
        schema = schema.with("showOutsideDays", PropKind::Boolean);
        schema = schema.with("today", PropKind::String);
        schema = schema.with("timeZone", PropKind::String);
        schema = schema.with("minDays", PropKind::Number);
        schema = schema.with("maxDays", PropKind::Number);
        schema = schema.with("allowUnavailable", PropKind::Boolean);
        schema = schema.with("mode", PropKind::String);
        schema = schema.with("value", PropKind::List);
        schema = schema.with("defaultValue", PropKind::List);
        schema = schema.with("onValueChange", PropKind::Callback);
        schema = schema.with("onMonthChange", PropKind::Callback);
        schema = schema.with("open", PropKind::Boolean);
        schema = schema.with("defaultOpen", PropKind::Boolean);
        schema = schema.with("onOpenChange", PropKind::Callback);
        schema = schema.with("onOpenChangeComplete", PropKind::Callback);
        schema = schema.with("closeOnSelect", PropKind::Boolean);
        schema = schema.with("presentation", PropKind::String);
        schema = schema.with("name", PropKind::String);
        schema = schema.with("startName", PropKind::String);
        schema = schema.with("endName", PropKind::String);
        schema = schema.with("form", PropKind::String);
        schema = schema.with("required", PropKind::Boolean);
        schema = schema.with("controller", PropKind::Value);
        schema = schema.with("dismissible", PropKind::Boolean);
        schema = schema.with("onDismissAttempt", PropKind::Callback);
        schema.with("debug", PropKind::Boolean)
    }

    /// Names of the root's slots.
    #[must_use]
    pub const fn slots() -> [&'static str; 19] {
        [
            "root",
            "input",
            "trigger",
            "content",
            "viewport",
            "hint",
            "clear",
            "preset",
            "hidden-input",
            "heading",
            "previous",
            "next",
            "month-select",
            "year-select",
            "grid",
            "weekdays",
            "weekday",
            "week",
            "day",
        ]
    }
}

const DATE_PICKER_PRESET: crate::popups::PopupPreset = crate::popups::PopupPreset {
    press: false,
    hover: false,
    payload: false,
    role: Some(gpui::Role::Dialog),
    ..POPOVER_PRESET
};

#[derive(Debug)]
struct Model {
    options: DatePickerOptions,
    value: DatePickerValue,
    month: ISOMonth,
    drafts: [Option<String>; 2],
    invalid: [bool; 2],
    pending: [Option<ISODate>; 2],
    accepted_for_reveal: bool,
    retain_on_owner_clear: bool,
    picked: Option<InputEvent>,
    close_after_pick: bool,
    input_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    field: crate::field::FieldProps,
    inputs: [Option<crate::input::InputController>; 2],
}

impl Model {
    fn reference(&self) -> ISODate {
        self.options
            .today
            .clone()
            .filter(|date| date::is_iso_date(date.as_str()))
            .unwrap_or_else(|| date::today_date(self.options.time_zone.as_deref()))
    }

    fn initial_month(&self) -> ISOMonth {
        self.options
            .month
            .clone()
            .or_else(|| self.value.first().map(month_of))
            .or_else(|| self.options.default_month.clone())
            .filter(|month| valid_month(month))
            .unwrap_or_else(|| {
                month_of(&date::clamp_date(
                    &self.reference(),
                    self.options
                        .min
                        .as_deref()
                        .filter(|date| date::is_iso_date(*date)),
                    self.options
                        .max
                        .as_deref()
                        .filter(|date| date::is_iso_date(*date)),
                ))
            })
    }

    fn disabled(&self) -> bool {
        self.options.disabled || self.field.disabled
    }

    fn accepts(&self, value: &DatePickerValue) -> bool {
        !self.disabled() && !self.options.read_only && self.valid_value(value)
    }

    fn invalid_at(&self, end: bool) -> bool {
        self.field.invalid
            || self.invalid[usize::from(end)]
            || self.value.at(end).is_some_and(|day| self.blocked_date(day))
    }

    fn bounds(&self) -> DateBounds {
        DateBounds {
            min: self.options.min.as_deref().and_then(parse_iso_date),
            max: self.options.max.as_deref().and_then(parse_iso_date),
        }
    }

    fn unavailable(&self, day: time::Date) -> bool {
        self.options
            .unavailable
            .iter()
            .any(|rule| rule.matches(day))
    }

    fn blocked_date(&self, day: &str) -> bool {
        parse_iso_date(day).is_none_or(|day| !self.bounds().contains(day) || self.unavailable(day))
    }

    fn valid_value(&self, value: &DatePickerValue) -> bool {
        match (self.options.mode, value) {
            (_, DatePickerValue::None) => true,
            (DatePickerMode::Single, DatePickerValue::Single(day)) => !self.blocked_date(day),
            (DatePickerMode::Range, DatePickerValue::Range([start, end])) => parse_iso_date(start)
                .zip(parse_iso_date(end))
                .is_some_and(|(start, end)| {
                    allowed_range(
                        start,
                        end,
                        self.bounds(),
                        RangeRules {
                            min_days: self.options.min_days,
                            max_days: self.options.max_days,
                            allow_unavailable: self.options.allow_unavailable,
                        },
                        |day| self.unavailable(day),
                    )
                    .is_some()
                }),
            _ => false,
        }
    }
}

impl DatePickerValue {
    fn first(&self) -> Option<&str> {
        match self {
            Self::None => None,
            Self::Single(day) => Some(day),
            Self::Range([start, _]) => Some(start),
        }
    }

    fn at(&self, end: bool) -> Option<&str> {
        match self {
            Self::None => None,
            Self::Single(day) => (!end).then_some(day),
            Self::Range(days) => Some(&days[usize::from(end)]),
        }
    }

    fn sorted(mut self) -> Self {
        if let Self::Range(days) = &mut self {
            days.sort_unstable();
        }
        self
    }

    fn calendar(&self, mode: DatePickerMode) -> CalendarValue {
        match (mode, self) {
            (DatePickerMode::Range, Self::Range(days)) => CalendarValue::Range(Some(days.clone())),
            (DatePickerMode::Range, _) => CalendarValue::Range(None),
            (DatePickerMode::Single, Self::Single(date)) => {
                CalendarValue::Single(Some(date.clone()))
            }
            (DatePickerMode::Single, _) => CalendarValue::Single(None),
        }
    }
}

fn month_of(date: &str) -> ISOMonth {
    date.rsplit_once('-')
        .map_or(date, |(month, _)| month)
        .to_owned()
}

fn valid_month(month: &str) -> bool {
    date::is_iso_date(format!("{month}-01").as_str())
}

fn proposal<R: Copy + Into<ChangeReason>>(
    reason: R,
    event: Option<InputEvent>,
) -> EventDetails<R, InputEvent> {
    let source = ChangeOptions {
        reason: Some(reason.into()),
        event: event.clone(),
    }
    .resolve(ChangeReason::Imperative)
    .source;
    EventDetails {
        reason,
        event,
        source,
    }
}

fn translate<R>(
    reason: R,
    details: &ChangeDetails<impl Copy, InputEvent>,
) -> EventDetails<R, InputEvent> {
    EventDetails {
        reason,
        event: details.event.clone(),
        source: details.source,
    }
}

/// External operations for a date picker.
#[derive(Clone, Debug)]
pub struct DatePickerController {
    label: Rc<OnceCell<SharedString>>,
    model: Rc<RefCell<Option<Model>>>,
    popup: PopupController,
    calendar: CalendarController,
}

/// The date picker operations used by its slots.
pub type DatePickerApi = DatePickerController;

/// Creates a handle to pass as the date picker's controller.
#[must_use]
#[doc(alias = "createDatePickerController")]
pub fn create_date_picker_controller() -> DatePickerController {
    DatePickerController {
        label: Rc::default(),
        model: Rc::default(),
        popup: create_popup(DATE_PICKER_PRESET, None, None),
        calendar: create_calendar_controller(),
    }
}

impl DatePickerController {
    /// The held selection, or no selection before a picker attaches.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> DatePickerValue {
        self.model
            .borrow()
            .as_ref()
            .map_or(DatePickerValue::None, |model| model.value.clone())
    }

    /// Offers a selection and reveals the held date in the calendar.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        value: DatePickerValue,
        options: DatePickerChangeOptions<DatePickerValueChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let reason = options.reason.unwrap_or_default();
        let value = value.sorted();
        let before = self.get_value();
        if !self
            .model
            .borrow()
            .as_ref()
            .is_some_and(|model| model.accepts(&value))
        {
            return false;
        }
        self.reset_anchor(cx);
        let preset = reason == DatePickerValueChangeReason::PresetPress;
        if preset && let Some(model) = self.model.borrow_mut().as_mut() {
            model.drafts = Default::default();
            model.invalid = Default::default();
        }
        let changed = self.request_value(
            value.clone(),
            proposal(reason, options.event.clone()),
            !preset,
        );
        let held = self.get_value();
        let first = if preset {
            value.first()
        } else if held != before || held == value {
            held.first()
        } else {
            None
        };
        if let Some(day) = first {
            self.reveal_date(
                day,
                DatePickerChangeOptions {
                    reason: Some(match reason {
                        DatePickerValueChangeReason::InputCommit => {
                            DatePickerMonthChangeReason::InputCommit
                        }
                        DatePickerValueChangeReason::PresetPress => {
                            DatePickerMonthChangeReason::PresetPress
                        }
                        _ => DatePickerMonthChangeReason::Imperative,
                    }),
                    event: options.event,
                },
                window,
                cx,
            );
        }
        window.refresh();
        changed
    }

    fn reset_anchor(&self, cx: &mut App) {
        if let Some(model) = self.model.borrow_mut().as_mut() {
            model.pending = Default::default();
        }
        self.calendar.sync_anchor(None, cx);
    }

    fn reveal_date(
        &self,
        day: &str,
        options: DatePickerChangeOptions<DatePickerMonthChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(month) = self.model.borrow().as_ref().and_then(|model| {
            month_to_show(
                day,
                &model.month,
                model.options.months.unwrap_or(1),
                model.options.page_by,
            )
        }) else {
            return;
        };
        self.set_month(month, options, window, cx);
    }

    fn request_value(
        &self,
        value: DatePickerValue,
        details: EventDetails<DatePickerValueChangeReason, InputEvent>,
        reveal: bool,
    ) -> bool {
        let value = value.sorted();
        let callback = self.model.borrow().as_ref().and_then(|model| {
            (model.accepts(&value) && value != model.value)
                .then(|| model.options.on_value_change.clone())
        });
        let Some(callback) = callback else {
            return false;
        };
        if callback.is_some_and(|callback| dispatch(&value, details, |v, d| callback(v.clone(), d)))
        {
            return false;
        }
        let mut model = self.model.borrow_mut();
        let Some(model) = model.as_mut() else {
            return false;
        };
        if model.options.value.is_none() {
            model.value = value;
        } else {
            model.accepted_for_reveal = reveal;
        }
        model.drafts = Default::default();
        model.pending = Default::default();
        model.invalid = Default::default();
        true
    }

    /// Clears the committed selection.
    pub fn clear(
        &self,
        options: DatePickerChangeOptions<DatePickerValueChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        {
            let mut lock = self.model.borrow_mut();
            let Some(model) = lock.as_mut() else {
                return false;
            };
            if model.disabled() || model.options.read_only {
                return false;
            }
            model.drafts = Default::default();
            model.invalid = Default::default();
        }
        self.set_value(DatePickerValue::None, options, window, cx)
    }

    /// The first displayed ISO month, if attached.
    #[must_use]
    #[doc(alias = "getMonth")]
    pub fn get_month(&self) -> Option<ISOMonth> {
        self.model
            .borrow()
            .as_ref()
            .map(|model| model.month.clone())
    }

    /// Requests a new first month.
    #[doc(alias = "setMonth")]
    pub fn set_month(
        &self,
        month: ISOMonth,
        options: DatePickerChangeOptions<DatePickerMonthChangeReason>,
        window: &mut Window,
        _: &mut App,
    ) -> bool {
        let accepted = self.request_month(
            month,
            proposal(options.reason.unwrap_or_default(), options.event),
        );
        if accepted {
            window.refresh();
        }
        accepted
    }

    fn request_month(
        &self,
        month: ISOMonth,
        details: EventDetails<DatePickerMonthChangeReason, InputEvent>,
    ) -> bool {
        if !valid_month(&month) {
            return false;
        }
        let callback = self.model.borrow().as_ref().and_then(|model| {
            (!model.options.disabled && month != model.month)
                .then(|| model.options.on_month_change.clone())
        });
        let Some(callback) = callback else {
            return false;
        };
        if callback.is_some_and(|callback| dispatch(&month, details, |m, d| callback(m.clone(), d)))
        {
            return false;
        }
        if let Some(model) = self.model.borrow_mut().as_mut()
            && model.options.month.is_none()
        {
            model.month = month;
        }
        true
    }

    /// Steps by one month or page in reverse.
    ///
    /// Month changes accept picker-specific reasons, including input commits and presets.
    ///
    /// ```compile_fail,E0308
    /// use gpui_ui_sdk::{date_picker::*, kernel::ChangeReason};
    /// # fn step(window: &mut gpui::Window, cx: &mut gpui::App) {
    /// create_date_picker_controller().previous(DatePickerChangeOptions {
    ///     reason: Some(ChangeReason::Scroll),
    ///     event: None,
    /// }, window, cx);
    /// # }
    /// ```
    pub fn previous(
        &self,
        options: DatePickerChangeOptions<DatePickerMonthChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.step(-1, options, window, cx)
    }

    /// Steps by one month or page forward.
    pub fn next(
        &self,
        options: DatePickerChangeOptions<DatePickerMonthChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.step(1, options, window, cx)
    }

    fn step(
        &self,
        direction: i64,
        mut options: DatePickerChangeOptions<DatePickerMonthChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let step = self.model.borrow().as_ref().and_then(|model| {
            let months = model.options.months.unwrap_or(1).max(1) as i64;
            let amount = if model.options.page_by == CalendarPageBy::Month {
                1
            } else {
                months
            };
            let bound = model.bounds();
            let blocked = if direction < 0 {
                bound
                    .min
                    .and_then(date::to_iso_date)
                    .is_some_and(|min| model.month <= month_of(&min))
            } else {
                let last = date::add_months(&format!("{}-01", model.month), months - 1);
                bound
                    .max
                    .and_then(date::to_iso_date)
                    .is_some_and(|max| month_of(&last) >= month_of(&max))
            };
            (!blocked && !model.disabled()).then(|| (model.month.clone(), amount))
        });
        let Some((month, amount)) = step else {
            return false;
        };
        let date = date::add_months(&format!("{month}-01"), direction * amount);
        options.reason.get_or_insert(if direction < 0 {
            DatePickerMonthChangeReason::PreviousPress
        } else {
            DatePickerMonthChangeReason::NextPress
        });
        self.set_month(month_of(&date), options, window, cx)
    }

    /// Focuses the open calendar's day or tab stop.
    pub fn focus(&self, date: Option<&str>, window: &mut Window, cx: &mut App) {
        self.calendar.focus(date, window, cx);
    }

    /// Whether the popup is open.
    #[must_use]
    #[doc(alias = "isOpen")]
    pub fn is_open(&self) -> bool {
        self.popup.is_open()
    }

    /// Proposes a new open state.
    #[doc(alias = "setOpen")]
    pub fn set_open(
        &self,
        open: bool,
        options: DatePickerChangeOptions<DatePickerOpenChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        if self
            .model
            .borrow()
            .as_ref()
            .is_none_or(|model| open && model.disabled())
        {
            return false;
        }
        self.popup.set_open(
            open,
            PopupChangeOptions {
                reason: options.reason.map(Into::into),
                event: options.event,
            },
            window,
            cx,
        )
    }

    /// Opens the date picker and resolves when its popup closes.
    pub fn open(
        &self,
        options: PopupOpenOptions,
        window: &mut Window,
        cx: &mut App,
    ) -> impl Future<Output = PopupResult> + use<> {
        self.popup.open(options, window, cx)
    }

    /// Closes the date picker.
    pub fn close(
        &self,
        options: DatePickerChangeOptions<DatePickerOpenChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.set_open(false, options, window, cx)
    }

    /// Opens a closed popup or closes an open popup.
    pub fn toggle(
        &self,
        options: DatePickerChangeOptions<DatePickerOpenChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.set_open(!self.is_open(), options, window, cx)
    }

    fn display(&self, end: bool) -> String {
        let model = self.model.borrow();
        let Some(model) = model.as_ref() else {
            return String::new();
        };
        model.drafts[usize::from(end)].clone().unwrap_or_else(|| {
            model.pending[usize::from(end)]
                .as_deref()
                .or_else(|| model.value.at(end))
                .filter(|day| date::is_iso_date(*day))
                .map_or_else(String::new, |day| {
                    date::format_date(
                        day,
                        model.options.locale.as_deref(),
                        Some(DateTimeFormatOptions {
                            year: Some(NumericFormat::Numeric),
                            month: Some(MonthFormat::TwoDigit),
                            day: Some(NumericFormat::TwoDigit),
                            ..Default::default()
                        }),
                    )
                    .replace(['\u{200e}', '\u{200f}'], "")
                })
        })
    }

    fn input(&self, end: bool, text: String, window: &mut Window) {
        if let Some(model) = self.model.borrow_mut().as_mut()
            && !model.disabled()
            && !model.options.read_only
        {
            model.drafts[usize::from(end)] = Some(text);
            model.invalid[usize::from(end)] = false;
            window.refresh();
        }
    }

    fn commit_input(
        &self,
        end: bool,
        event: Option<InputEvent>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let index = usize::from(end);
        let (parsed, other, mode) = {
            let lock = self.model.borrow();
            let Some(model) = lock.as_ref() else { return };
            if model.disabled() || model.options.read_only {
                return;
            }
            let Some(text) = model.drafts[index].as_deref() else {
                return;
            };
            let parse = |input: &str| {
                if input.trim().is_empty() {
                    return Ok(None);
                }
                let parsed = date::parse_date(
                    input,
                    model.options.locale.as_deref(),
                    date::ParseDateOptions {
                        reference_date: Some(model.reference()),
                    },
                )
                .ok_or(())?;
                let limits = DateBounds {
                    min: model.options.min.as_deref().and_then(parse_iso_date),
                    max: model.options.max.as_deref().and_then(parse_iso_date),
                };
                if parse_iso_date(&parsed).is_some_and(|day| {
                    limits.contains(day)
                        && !model
                            .options
                            .unavailable
                            .iter()
                            .any(|rule| rule.matches(day))
                }) {
                    Ok(Some(parsed))
                } else {
                    Err(())
                }
            };
            let other = model.drafts[1 - index].as_deref().map_or_else(
                || {
                    Ok(model.pending[1 - index]
                        .clone()
                        .or_else(|| model.value.at(!end).map(str::to_owned)))
                },
                parse,
            );
            (parse(text), other, model.options.mode)
        };
        let Ok(parsed) = parsed else {
            if let Some(model) = self.model.borrow_mut().as_mut() {
                model.invalid[index] = true;
            }
            window.refresh();
            return;
        };
        let options = DatePickerChangeOptions {
            reason: Some(DatePickerValueChangeReason::InputCommit),
            event: event.clone(),
        };
        if mode == DatePickerMode::Single {
            let value = parsed
                .clone()
                .map_or(DatePickerValue::None, DatePickerValue::Single);
            self.set_value(value, options, window, cx);
            if let Some(model) = self.model.borrow_mut().as_mut() {
                model.drafts[index] = None;
                model.invalid[index] = false;
            }
        } else if let Ok(Some(other)) = &other
            && let Some(day) = &parsed
        {
            let (start, end) = if end { (other, day) } else { (day, other) };
            let value = DatePickerValue::Range([start.clone(), end.clone()]);
            if start > end
                || !self
                    .model
                    .borrow()
                    .as_ref()
                    .is_some_and(|model| model.accepts(&value))
            {
                if let Some(model) = self.model.borrow_mut().as_mut() {
                    model.invalid[index] = true;
                }
                window.refresh();
                return;
            }
            self.set_value(value, options, window, cx);
        } else if other.is_ok() {
            let other = other.ok().flatten();
            let previous = self
                .model
                .borrow()
                .as_ref()
                .map(|model| (model.drafts.clone(), model.invalid));
            self.clear(options, window, cx);
            if let Some(model) = self.model.borrow_mut().as_mut() {
                if let Some((drafts, invalid)) = previous {
                    model.drafts = drafts;
                    model.invalid = invalid;
                }
                model.pending[index] = parsed.clone();
                model.pending[1 - index] = other;
                model.retain_on_owner_clear =
                    model.options.value.is_some() && model.pending.iter().any(Option::is_some);
                model.invalid[index] = false;
                if model.pending == [None, None] {
                    model.drafts = Default::default();
                }
            }
        } else if let Some(model) = self.model.borrow_mut().as_mut() {
            // An invalid other endpoint must stay visible and keep the held range.
            model.pending[index] = parsed.clone();
            model.invalid[index] = false;
        }
        if let Some(day) = parsed {
            self.set_month(
                month_of(&day),
                DatePickerChangeOptions {
                    reason: Some(DatePickerMonthChangeReason::InputCommit),
                    event,
                },
                window,
                cx,
            );
        }
        window.refresh();
    }
}

/// A date picker and its native popup and calendar controller.
#[derive(Debug)]
pub struct DatePicker {
    api: DatePickerApi,
    window: gpui::AnyWindowHandle,
}

impl DatePicker {
    /// Creates the initial picker state and attaches any supplied controller.
    #[must_use]
    pub fn new(mut options: DatePickerOptions, window: &mut Window, cx: &mut App) -> Self {
        let api = options
            .controller
            .take()
            .unwrap_or_else(create_date_picker_controller);
        let value = options
            .value
            .clone()
            .unwrap_or_else(|| options.default_value.clone())
            .sorted();
        let mut model = Model {
            value,
            month: String::new(),
            drafts: Default::default(),
            invalid: Default::default(),
            pending: Default::default(),
            accepted_for_reveal: false,
            retain_on_owner_clear: false,
            picked: None,
            close_after_pick: false,
            input_bounds: Rc::default(),
            field: Default::default(),
            inputs: Default::default(),
            options: options.clone(),
        };
        model.month = model.initial_month();
        api.model.replace(Some(model));
        if options.open.is_none() && options.default_open {
            api.set_open(true, Default::default(), window, cx);
        }
        let picker = Self {
            api,
            window: window.window_handle(),
        };
        picker.configure(options, window, cx);
        picker
    }

    /// The API shared by the slots and the controller.
    #[must_use]
    pub fn api(&self) -> &DatePickerApi {
        &self.api
    }

    /// Synchronizes the options and any owner-controlled values.
    pub fn configure(&self, mut options: DatePickerOptions, window: &mut Window, cx: &mut App) {
        options.controller = None;
        let opening_from_owner = options.open == Some(true) && !self.api.is_open();
        let (close, event, field_disabled, reveal) = {
            let mut lock = self.api.model.borrow_mut();
            let Some(model) = lock.as_mut() else { return };
            let mut reveal = None;
            if let Some(controlled) = &options.value
                && &model.value != controlled
            {
                model.value = controlled.clone().sorted();
                let retain = std::mem::take(&mut model.retain_on_owner_clear);
                if !retain || model.value != DatePickerValue::None {
                    model.drafts = Default::default();
                    model.invalid = Default::default();
                    model.pending = Default::default();
                }
                if std::mem::take(&mut model.accepted_for_reveal) {
                    reveal = model.value.first().map(str::to_owned);
                }
            }
            if let Some(month) = options.month.as_ref().filter(|month| valid_month(month)) {
                model.month.clone_from(month);
            }
            model.options = options.clone();
            if opening_from_owner && reveal.is_none() {
                model.month = model.initial_month();
            }
            (
                std::mem::take(&mut model.close_after_pick),
                model.picked.take(),
                model.field.disabled,
                reveal,
            )
        };
        if let Some(day) = reveal {
            self.api.reveal_date(&day, Default::default(), window, cx);
        }
        let changed = options.on_open_change.clone();
        let model = Rc::downgrade(&self.api.model);
        let open_change = move |open, details: &mut crate::popups::PopupOpenChangeDetails<'_>| {
            let reason = DatePickerOpenChangeReason::from(details.reason);
            if let Some(callback) = &changed
                && dispatch(&open, translate(reason, details), |open, details| {
                    callback(*open, details)
                })
            {
                details.cancel();
            } else if open
                && let Some(model) = model.upgrade()
                && let Some(model) = model.borrow_mut().as_mut()
            {
                model.month = model.initial_month();
            }
        };
        self.api.popup.configure(
            PopupOptions {
                open: options.open,
                modal: Some(Modal::None),
                disabled: options.disabled || field_disabled,
                presentation: options.presentation,
                dismissible: options.dismissible,
                on_open_change: Some(Rc::new(open_change)),
                on_open_change_complete: options.on_open_change_complete,
                on_dismiss_attempt: options.on_dismiss_attempt,
                ..Default::default()
            },
            window,
            cx,
        );
        if close {
            self.api.close(
                DatePickerChangeOptions {
                    reason: Some(DatePickerOpenChangeReason::ItemPress),
                    event,
                },
                window,
                cx,
            );
        }
    }

    /// Current render state.
    ///
    /// # Panics
    ///
    /// Only if the root's private model has been removed.
    #[must_use]
    pub fn state(&self) -> DatePickerState {
        let model = self.api.model.borrow();
        let model = model.as_ref().expect("picker has been initialized");
        DatePickerState {
            value: model.value.clone(),
            mode: model.options.mode,
            open: self.api.is_open(),
            disabled: model.disabled(),
            read_only: model.options.read_only,
            invalid: model.field.invalid
                || model.invalid.contains(&true)
                || !model.valid_value(&model.value),
        }
    }

    /// Registers the wrapped root with its native field and form.
    pub fn bind(
        &self,
        id: impl Into<gpui::ElementId>,
        element: impl gpui::IntoElement,
    ) -> gpui::AnyElement {
        form::bind_root(&self.api, id.into(), element.into_any_element())
    }

    fn calendar(&self) -> Calendar {
        let lock = self.api.model.borrow();
        let model = lock.as_ref().expect("picker has been initialized");
        let options = &model.options;
        let control = self.api.clone();
        let on_value_change = move |value, details: &mut ChangeDetails<_, _>| {
            let value = match value {
                CalendarValue::Single(Some(day)) => DatePickerValue::Single(day),
                CalendarValue::Range(Some(days)) => DatePickerValue::Range(days),
                _ => DatePickerValue::None,
            };
            if !control.request_value(
                value,
                translate(DatePickerValueChangeReason::ItemPress, details),
                false,
            ) {
                details.cancel();
            }
        };
        let control = self.api.clone();
        let on_month_change =
            move |month, details: &mut ChangeDetails<CalendarMonthChangeReason, _>| {
                let reason = match details.reason {
                    CalendarMonthChangeReason::Imperative => {
                        DatePickerMonthChangeReason::Imperative
                    }
                    CalendarMonthChangeReason::ItemPress => DatePickerMonthChangeReason::ItemPress,
                    CalendarMonthChangeReason::ListNavigation => {
                        DatePickerMonthChangeReason::ListNavigation
                    }
                    CalendarMonthChangeReason::NextPress => DatePickerMonthChangeReason::NextPress,
                    CalendarMonthChangeReason::PreviousPress => {
                        DatePickerMonthChangeReason::PreviousPress
                    }
                    CalendarMonthChangeReason::SelectChange => {
                        DatePickerMonthChangeReason::SelectChange
                    }
                };
                if !control.request_month(month, translate(reason, details)) {
                    details.cancel();
                }
            };
        let control = self.api.clone();
        let on_anchor_change =
            move |anchor: Option<ISODate>,
                  details: &mut ChangeDetails<CalendarAnchorChangeReason, InputEvent>| {
                if let Some(model) = control.model.borrow_mut().as_mut() {
                    if details.reason == CalendarAnchorChangeReason::EscapeKey {
                        model.pending = Default::default();
                        model.drafts = Default::default();
                        model.invalid = Default::default();
                    } else if anchor.is_some() {
                        model.pending[0] = anchor;
                    }
                }
            };
        Calendar::with_options(CalendarOptions {
            mode: if options.mode == DatePickerMode::Range {
                CalendarMode::Range
            } else {
                CalendarMode::Single
            },
            value: Some(model.value.calendar(options.mode)),
            on_value_change: Some(Rc::new(on_value_change)),
            month: Some(model.month.clone()),
            on_month_change: Some(Rc::new(on_month_change)),
            on_anchor_change: Some(Rc::new(on_anchor_change)),
            min: options.min.clone(),
            max: options.max.clone(),
            unavailable: options.unavailable.clone(),
            disabled: model.disabled(),
            read_only: options.read_only,
            months: options.months,
            page_by: options.page_by,
            locale: options.locale.clone(),
            week_starts_on: options.week_starts_on,
            weekday_format: options.weekday_format,
            month_format: options.month_format,
            fixed_weeks: options.fixed_weeks,
            show_outside_days: options.show_outside_days,
            today: options.today.clone(),
            time_zone: options.time_zone.clone(),
            min_days: options.min_days,
            max_days: options.max_days,
            allow_unavailable: options.allow_unavailable,
            controller: Some(self.api.calendar.clone()),
            debug: options.debug,
            ..CalendarOptions::default()
        })
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "date_picker")))]
mod tests;
