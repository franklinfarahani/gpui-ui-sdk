use super::utility::{
    DateFormat, civil_date, format_numeric_date, parse_date_with_reference, parse_iso_date,
};
use crate::{
    agent::{Control, State},
    calendar::{DateBounds, RangeRules, Selection, allowed_range},
    calendar_view::{
        Calendar, DateChanged, DatePickerCalendarOptions as CalendarOptions, month_value,
        page_calendar_month, parse_agent_selection, selection_entries, selection_value,
    },
    forms::{FormControl, FormValue, Violation},
    styled_select::popup,
};
use gpui::{
    AnyWindowHandle, App, Bounds, ClipboardItem, Context, Entity, EventEmitter, FocusHandle,
    Focusable, KeyDownEvent, MouseButton, Pixels, Render, Role, SharedString, Subscription, Window,
    div, prelude::*, px, rgb,
};
use serde_json::{Value, json};
use std::{cell::Cell, rc::Rc};
use time::Date;

/// Predicate that identifies unavailable dates in the date picker.
pub type UnavailableDate = Rc<dyn Fn(Date) -> bool>;

/// A date or complete date range.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DatePickerValue {
    /// One day.
    Single(Date),
    /// A chronological range, inclusive of both dates.
    Range(Date, Date),
}

/// Selection mode for a date picker.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum DatePickerMode {
    /// Select one date.
    #[default]
    Single,
    /// Select two endpoints.
    Range,
}

/// A named shortcut in the date picker popup.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DatePickerPreset {
    /// Accessible and visible label.
    pub label: SharedString,
    /// Value applied when this preset is activated.
    pub value: DatePickerValue,
}

/// Configuration for a native date picker.
#[derive(Clone)]
pub struct DatePickerOptions {
    /// One date or one inclusive range.
    pub mode: DatePickerMode,
    /// Numeric pattern for the text fields.
    pub format: DateFormat,
    /// Earliest and latest selectable dates.
    pub bounds: DateBounds,
    /// Minimum and maximum length and interior availability for ranges.
    pub range_rules: RangeRules,
    /// Optional predicate for unavailable dates.
    pub unavailable: Option<UnavailableDate>,
    /// Preset selections rendered below the calendar.
    pub presets: Vec<DatePickerPreset>,
    /// Dismisses the popup when a selection completes.
    pub close_on_select: bool,
    /// Prevents focus and interaction.
    pub disabled: bool,
    /// Allows focus while preventing changes.
    pub read_only: bool,
    /// Reports an empty picker as invalid.
    pub required: bool,
}

impl std::fmt::Debug for DatePickerOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DatePickerOptions")
            .field("mode", &self.mode)
            .field("format", &self.format)
            .field("bounds", &self.bounds)
            .field("range_rules", &self.range_rules)
            .field("presets", &self.presets)
            .field("close_on_select", &self.close_on_select)
            .field("disabled", &self.disabled)
            .field("read_only", &self.read_only)
            .field("required", &self.required)
            .finish_non_exhaustive()
    }
}

impl Default for DatePickerOptions {
    fn default() -> Self {
        Self {
            mode: DatePickerMode::Single,
            format: DateFormat::default(),
            bounds: DateBounds::default(),
            range_rules: RangeRules::default(),
            unavailable: None,
            presets: Vec::new(),
            close_on_select: true,
            disabled: false,
            read_only: false,
            required: false,
        }
    }
}

impl DatePickerOptions {
    /// Selects the numeric date pattern for a common BCP 47 language tag.
    #[must_use]
    pub fn for_locale(locale: &str) -> Self {
        Self {
            format: DateFormat::for_locale(locale),
            ..Self::default()
        }
    }
}

/// Why a date picker changed its value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DatePickerChangeReason {
    /// A text field was committed.
    Text,
    /// The calendar selected a day or completed a range.
    Calendar,
    /// A preset was selected.
    Preset,
    /// The clear control was activated.
    Clear,
    /// The value was set by the caller.
    Imperative,
}

/// Emitted when a date picker commits or proposes a new value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DatePickerChanged {
    /// The committed or proposed selection.
    pub value: Option<DatePickerValue>,
    /// The action that produced the selection.
    pub reason: DatePickerChangeReason,
}

/// The interaction that opened or closed the date picker's popup.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DatePickerOpenChangeReason {
    /// The calendar trigger was activated.
    TriggerPress,
    /// A calendar selection completed.
    ItemPress,
    /// A preset was activated.
    PresetPress,
    /// The user pressed outside the popup.
    OutsidePress,
    /// The user pressed Escape.
    EscapeKey,
    /// Focus left the date picker.
    FocusOut,
    /// The containing window became inactive.
    WindowBlur,
    /// The picker stopped accepting interaction.
    Disabled,
    /// The popup was requested through the controller or date field shortcut.
    Imperative,
}

/// Emitted once when the popup changes visibility.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DatePickerOpenChanged {
    /// The new popup visibility.
    pub open: bool,
    /// The interaction responsible for the change.
    pub reason: DatePickerOpenChangeReason,
}

#[derive(Debug, Default)]
struct Draft {
    text: String,
    cursor: usize,
    anchor: usize,
    dirty: bool,
    cleared: bool,
}

impl Draft {
    fn new(text: String) -> Self {
        let end = text.len();
        Self {
            text,
            cursor: end,
            anchor: end,
            dirty: false,
            cleared: false,
        }
    }

    fn selection(&self) -> std::ops::Range<usize> {
        self.cursor.min(self.anchor)..self.cursor.max(self.anchor)
    }

    fn replace(&mut self, text: &str) {
        let range = self.selection();
        self.cursor = range.start + text.len();
        self.anchor = self.cursor;
        if !range.is_empty() || !text.is_empty() {
            self.dirty = true;
            self.cleared = false;
        }
        self.text.replace_range(range, text);
    }

    fn previous(&self) -> usize {
        self.text[..self.cursor]
            .char_indices()
            .next_back()
            .map_or(0, |(index, _)| index)
    }

    fn next(&self) -> usize {
        self.text[self.cursor..]
            .chars()
            .next()
            .map_or(self.cursor, |c| self.cursor + c.len_utf8())
    }
}

/// Date or range fields combined with an anchored calendar popup.
#[derive(Debug)]
pub struct DatePicker {
    label: SharedString,
    options: DatePickerOptions,
    fallback_day: Date,
    window: AnyWindowHandle,
    calendar_options: Rc<CalendarOptions>,
    field_disabled: bool,
    locale: Option<String>,
    default_format: DateFormat,
    requested_month: Option<Date>,
    month: Date,
    initial: Option<DatePickerValue>,
    value: Option<DatePickerValue>,
    controlled: bool,
    proposal: Option<Option<DatePickerValue>>,
    drafts: [Option<Draft>; 2],
    pending: [Option<Date>; 2],
    invalid: [bool; 2],
    anchor: Option<Date>,
    group: FocusHandle,
    inputs: [FocusHandle; 2],
    trigger: FocusHandle,
    restore: Option<FocusHandle>,
    trigger_bounds: Rc<Cell<Bounds<Pixels>>>,
    calendar: Option<Entity<Calendar>>,
    calendar_subscriptions: Option<[Subscription; 2]>,
}

impl EventEmitter<DatePickerChanged> for DatePicker {}
impl EventEmitter<DatePickerOpenChanged> for DatePicker {}

impl Focusable for DatePicker {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.inputs[0].clone()
    }
}

impl DatePicker {
    /// Creates a picker. The fallback day determines which month opens without a selected date.
    pub fn new(
        label: impl Into<SharedString>,
        fallback_day: Date,
        initial: Option<DatePickerValue>,
        options: DatePickerOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let group = cx.focus_handle();
        let inputs = std::array::from_fn(|index| {
            let focus = cx.focus_handle().tab_stop(!options.disabled);
            cx.on_focus(&focus, window, move |this, _, cx| {
                if this.editable() && this.drafts[index].is_none() {
                    this.drafts[index] = this.text(index).map(Draft::new);
                    cx.notify();
                }
            })
            .detach();
            cx.on_blur(&focus, window, move |this, _, cx| {
                this.commit_draft(index, cx)
            })
            .detach();
            focus
        });
        cx.on_focus_out(&group, window, |this, _, _, cx| {
            this.close(DatePickerOpenChangeReason::FocusOut, None, cx);
        })
        .detach();
        cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                this.close(DatePickerOpenChangeReason::WindowBlur, None, cx);
            }
        })
        .detach();
        let mut picker = Self {
            label: label.into(),
            fallback_day,
            window: window.window_handle(),
            calendar_options: Rc::new(Self::merge_calendar_options(
                &options,
                CalendarOptions::default(),
            )),
            field_disabled: false,
            locale: None,
            default_format: options.format,
            requested_month: None,
            month: fallback_day,
            initial: None,
            value: initial,
            controlled: false,
            proposal: None,
            options,
            drafts: Default::default(),
            pending: Default::default(),
            invalid: Default::default(),
            anchor: None,
            group,
            inputs,
            trigger: cx.focus_handle().tab_stop(true),
            restore: None,
            trigger_bounds: Default::default(),
            calendar: None,
            calendar_subscriptions: None,
        };
        picker.value = initial.filter(|&value| picker.matches_mode(value));
        picker.initial = picker.value;
        picker.sync_focus_stops();
        picker.month = picker
            .bounds()
            .clamp(picker.date_at(0).unwrap_or(fallback_day));
        picker
    }

    /// Configures the popup calendar, including layout, labels, and additional unavailable dates.
    /// The picker's range rules and interaction restrictions also apply to the popup.
    pub fn set_calendar_options(&mut self, options: CalendarOptions, cx: &mut Context<Self>) {
        self.calendar_options = Rc::new(Self::merge_calendar_options(&self.options, options));
        self.sync_focus_stops();
        if !self.editable() {
            self.close(DatePickerOpenChangeReason::Disabled, None, cx);
        } else if let Some(calendar) = &self.calendar {
            let options = self.calendar_options.clone();
            calendar.update(cx, |calendar, cx| calendar.set_shared_options(options, cx));
        }
        cx.notify();
    }

    fn merge_calendar_options(
        picker: &DatePickerOptions,
        mut options: CalendarOptions,
    ) -> CalendarOptions {
        options.disabled |= picker.disabled;
        options.read_only |= picker.read_only;
        let rules = &mut options.range_rules;
        if *rules == RangeRules::default() {
            *rules = picker.range_rules;
        } else if picker.range_rules != RangeRules::default() {
            rules.min_days = rules.min_days.max(picker.range_rules.min_days);
            rules.max_days = match (rules.max_days, picker.range_rules.max_days) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };
            rules.allow_unavailable &= picker.range_rules.allow_unavailable;
        }
        if let Some(picker_unavailable) = picker.unavailable.clone() {
            let calendar_unavailable = options.unavailable.take();
            options.unavailable = Some(Box::new(move |date| {
                picker_unavailable(date)
                    || calendar_unavailable
                        .as_ref()
                        .is_some_and(|matches| matches(date))
            }));
        }
        options
    }

    /// Returns the last committed value. A partial range remains a draft.
    #[must_use]
    pub fn value(&self) -> Option<DatePickerValue> {
        self.value
    }

    /// Whether the calendar popup is open.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.calendar.is_some()
    }

    /// Text displayed in the chosen endpoint field.
    #[must_use]
    pub fn text(&self, index: usize) -> Option<String> {
        if index >= self.field_count() {
            return None;
        }
        Some(
            self.drafts[index]
                .as_ref()
                .map(|draft| draft.text.clone())
                .unwrap_or_else(|| {
                    self.date_at(index)
                        .map(|date| format_numeric_date(date, self.options.format))
                        .unwrap_or_default()
                }),
        )
    }

    /// Whether the given field has invalid text or an unavailable selected date.
    #[must_use]
    pub fn invalid(&self, index: usize) -> bool {
        if index >= self.field_count() {
            return false;
        }
        self.invalid[index]
            || self.held_at(index).is_some_and(|date| !self.pickable(date))
            || (self.options.required && self.date_at(index).is_none())
    }

    /// Sets or clears the value, rejecting unavailable dates and disallowed ranges.
    pub fn set_value(
        &mut self,
        value: Option<DatePickerValue>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.editable() || value.is_some_and(|value| !self.allowed(value)) {
            return false;
        }
        self.publish(value, DatePickerChangeReason::Imperative, cx);
        true
    }

    /// Makes the supplied value authoritative. Subsequent user and controller changes
    /// emit proposals via [`DatePickerChanged`]. Pass the retained value back here to
    /// accept, replace, or reject a proposal.
    pub fn set_controlled_value(
        &mut self,
        value: Option<DatePickerValue>,
        cx: &mut Context<Self>,
    ) -> bool {
        if value.is_some_and(|value| !self.matches_mode(value)) {
            return false;
        }
        let was_controlled = std::mem::replace(&mut self.controlled, true);
        let proposal = self.proposal.take();
        let partial_range = self.options.mode == DatePickerMode::Range
            && self.drafts.iter().flatten().any(|draft| draft.cleared);
        if proposal == Some(None) && value.is_none() && partial_range {
            self.value = None;
            self.sync_calendar(self.pending.into_iter().flatten().next(), cx);
            cx.notify();
        } else if proposal.is_some() || !was_controlled || self.value != value {
            self.restore_value(value, cx);
        }
        true
    }

    /// Restores a saved value even when interaction is disabled or read-only.
    /// Availability rules still apply when validating the restored value.
    pub fn restore_value(
        &mut self,
        value: Option<DatePickerValue>,
        cx: &mut Context<Self>,
    ) -> bool {
        if value.is_some_and(|value| !self.matches_mode(value)) {
            return false;
        }
        self.proposal = None;
        self.value = value;
        self.clear_drafts();
        let day = self.held_at(0).unwrap_or(self.fallback_day);
        self.sync_calendar(Some(day), cx);
        cx.notify();
        true
    }

    /// Updates the selectable bounds and revalidates any value the picker holds.
    pub fn set_bounds(&mut self, bounds: DateBounds, cx: &mut Context<Self>) {
        self.options.bounds = bounds;
        let bounds = self.bounds();
        if let Some(calendar) = &self.calendar {
            calendar.update(cx, |calendar, cx| calendar.set_bounds(bounds, cx));
        }
        let day = self.date_at(0).unwrap_or(self.fallback_day);
        self.sync_calendar(Some(day), cx);
        cx.notify();
    }

    /// Localizes the calendar and the numeric text format while preserving active edits.
    /// Pass `None` to restore the original locale defaults and text format.
    pub fn set_locale(&mut self, locale: Option<&str>, cx: &mut Context<Self>) {
        self.locale = locale.map(str::to_owned);
        self.apply_format(
            locale.map_or(self.default_format, DateFormat::for_locale),
            cx,
        );
        if let Some(calendar) = &self.calendar {
            calendar.update(cx, |calendar, cx| calendar.set_locale(locale, cx));
        }
    }

    /// Changes the text format while preserving committed dates and active edits.
    pub fn set_format(&mut self, format: DateFormat, cx: &mut Context<Self>) {
        self.default_format = format;
        self.apply_format(format, cx);
    }

    fn apply_format(&mut self, format: DateFormat, cx: &mut Context<Self>) {
        self.options.format = format;
        for draft in &mut self.drafts {
            if draft
                .as_ref()
                .is_some_and(|draft| !draft.dirty && !draft.cleared)
            {
                *draft = None;
            }
        }
        cx.notify();
    }

    /// Replaces one field's draft. Commit it with [`DatePicker::commit_text`].
    pub fn set_text(&mut self, index: usize, text: impl Into<String>, cx: &mut Context<Self>) {
        if self.editable() && index < self.field_count() {
            self.drafts[index] = Some(Draft {
                dirty: true,
                ..Draft::new(text.into())
            });
            cx.notify();
        }
    }

    /// Commits one field's draft, preserving invalid text so it can be corrected.
    pub fn commit_text(&mut self, index: usize, _window: &mut Window, cx: &mut Context<Self>) {
        if index < self.field_count() {
            self.commit_draft(index, cx);
        }
    }

    /// Opens the popup and moves keyboard focus to its calendar.
    pub fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_with_reason(DatePickerOpenChangeReason::Imperative, window, cx);
    }

    fn open_with_reason(
        &mut self,
        reason: DatePickerOpenChangeReason,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.editable() || self.is_open() {
            return;
        }
        self.restore = window.focused(cx);
        let selection = self.calendar_selection();
        let day = self.date_at(0).unwrap_or(self.fallback_day);
        self.mount_calendar(day, selection, window, cx);
        self.focus_calendar(window, cx);
        cx.emit(DatePickerOpenChanged { open: true, reason });
    }

    fn close(
        &mut self,
        reason: DatePickerOpenChangeReason,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if self.calendar.take().is_some() {
            self.calendar_subscriptions = None;
            if let Some(window) = window {
                self.restore
                    .as_ref()
                    .unwrap_or(&self.trigger)
                    .focus(window, cx);
            }
            self.restore = None;
            self.anchor = None;
            cx.emit(DatePickerOpenChanged {
                open: false,
                reason,
            });
            cx.notify();
        }
    }

    fn mount_calendar(
        &mut self,
        day: Date,
        selection: Selection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let bounds = self.bounds();
        let options = self.calendar_options.clone();
        let calendar = cx.new(|cx| {
            let mut calendar = Calendar::new(day, selection, bounds, cx);
            calendar.set_shared_options(options, cx);
            calendar.set_locale(self.locale.as_deref(), cx);
            if let Some(month) = self.requested_month
                && calendar.month() != month.replace_day(1).unwrap_or(month)
            {
                calendar.set_month(month, cx);
            }
            calendar
        });
        let selection_subscription = cx.subscribe_in(
            &calendar,
            window,
            |this, calendar, event: &DateChanged, window, cx| {
                this.calendar_selected(calendar, event.0.clone(), window, cx);
            },
        );
        let calendar_subscription =
            cx.observe_in(&calendar, window, |this, calendar, window, cx| {
                this.calendar_updated(calendar, window, cx);
            });
        self.calendar_subscriptions = Some([selection_subscription, calendar_subscription]);
        self.month = calendar.read(cx).month();
        self.calendar = Some(calendar);
        self.requested_month = None;
        cx.notify();
    }

    fn focus_calendar(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(calendar) = &self.calendar {
            calendar.read(cx).focus_handle(cx).focus(window, cx);
        }
    }

    fn calendar_selection(&self) -> Selection {
        match (self.options.mode, self.value) {
            (DatePickerMode::Range, value) => Selection::Range {
                value: match value {
                    Some(DatePickerValue::Range(start, end)) => Some((start, end)),
                    _ => None,
                },
                anchor: self.anchor.or(self.pending[0]),
            },
            (_, Some(DatePickerValue::Single(date))) => Selection::Single(Some(date)),
            _ => Selection::Single(None),
        }
    }

    fn calendar_updated(
        &mut self,
        calendar: Entity<Calendar>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.calendar.as_ref() != Some(&calendar) {
            return;
        }
        let current = calendar.read(cx);
        let month = current.month();
        let selection = current.selection();
        if month != self.month {
            self.month = month;
            cx.notify();
        }
        if let Selection::Range { anchor, .. } = selection {
            if self.anchor.or(self.pending[0]) == anchor {
                return;
            }
            if let Some(day) = anchor {
                if !self.pickable(day) {
                    self.mount_calendar(day, self.calendar_selection(), window, cx);
                    self.focus_calendar(window, cx);
                    return;
                }
                self.pending = [None; 2];
                self.drafts = Default::default();
                self.invalid = Default::default();
            }
            self.anchor = anchor;
            cx.notify();
        }
    }

    fn calendar_selected(
        &mut self,
        calendar: &Entity<Calendar>,
        selection: Selection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.calendar.as_ref() != Some(calendar) {
            return;
        }
        let value = match selection {
            Selection::Multiple(_) => return,
            Selection::Single(value) => value.map(DatePickerValue::Single),
            Selection::Range { value, .. } => {
                value.map(|(start, end)| DatePickerValue::Range(start, end))
            }
        };
        if let Some(unavailable) = value.filter(|value| !self.allowed(*value)) {
            let day = self.anchor.unwrap_or(match unavailable {
                DatePickerValue::Single(day) | DatePickerValue::Range(day, _) => day,
            });
            self.mount_calendar(day, self.calendar_selection(), window, cx);
            self.focus_calendar(window, cx);
            return;
        }
        self.publish(value, DatePickerChangeReason::Calendar, cx);
        if self.options.close_on_select {
            self.close(DatePickerOpenChangeReason::ItemPress, Some(window), cx);
        }
    }

    fn disabled(&self) -> bool {
        self.field_disabled || self.calendar_options.disabled
    }

    fn sync_focus_stops(&mut self) {
        let enabled = !self.disabled();
        for focus in &mut self.inputs {
            *focus = focus.clone().tab_stop(enabled);
        }
        self.trigger = self.trigger.clone().tab_stop(self.editable());
    }

    fn editable(&self) -> bool {
        !self.disabled() && !self.calendar_options.read_only
    }

    fn field_count(&self) -> usize {
        if self.options.mode == DatePickerMode::Range {
            2
        } else {
            1
        }
    }

    fn matches_mode(&self, value: DatePickerValue) -> bool {
        matches!(
            (self.options.mode, value),
            (DatePickerMode::Single, DatePickerValue::Single(_))
                | (DatePickerMode::Range, DatePickerValue::Range(..))
        )
    }

    fn bounds(&self) -> DateBounds {
        DateBounds {
            min: self.options.bounds.min.or_else(|| civil_date(1, 1, 1)),
            max: self.options.bounds.max.or_else(|| civil_date(9999, 12, 31)),
        }
    }

    fn pickable(&self, date: Date) -> bool {
        (1..=9999).contains(&date.year())
            && self.options.bounds.contains(date)
            && !self.is_unavailable(date)
    }

    fn is_unavailable(&self, date: Date) -> bool {
        self.calendar_options
            .unavailable
            .as_ref()
            .is_some_and(|unavailable| unavailable(date))
    }

    fn allowed(&self, value: DatePickerValue) -> bool {
        self.matches_mode(value)
            && match value {
                DatePickerValue::Single(date) => self.pickable(date),
                DatePickerValue::Range(start, end) => {
                    start <= end
                        && self.pickable(start)
                        && self.pickable(end)
                        && allowed_range(
                            start,
                            end,
                            self.options.bounds,
                            RangeRules {
                                allow_unavailable: self
                                    .calendar_options
                                    .range_rules
                                    .allow_unavailable
                                    || self.calendar_options.unavailable.is_none(),
                                ..self.calendar_options.range_rules
                            },
                            |date| self.is_unavailable(date),
                        )
                        .is_some()
                }
            }
    }

    fn date_at(&self, index: usize) -> Option<Date> {
        if let Some(anchor) = self.anchor {
            return (index == 0).then_some(anchor);
        }
        if self.drafts[index]
            .as_ref()
            .is_some_and(|draft| draft.cleared)
        {
            return None;
        }
        self.pending[index].or_else(|| self.held_at(index))
    }

    fn held_at(&self, index: usize) -> Option<Date> {
        match self.value {
            Some(DatePickerValue::Single(date)) if index == 0 => Some(date),
            Some(DatePickerValue::Range(start, end)) => Some([start, end][index]),
            _ => None,
        }
    }

    fn clear_drafts(&mut self) {
        self.anchor = None;
        self.pending = [None; 2];
        self.drafts = Default::default();
        self.invalid = Default::default();
    }

    fn publish(
        &mut self,
        value: Option<DatePickerValue>,
        reason: DatePickerChangeReason,
        cx: &mut Context<Self>,
    ) {
        self.clear_drafts();
        if self.value != value {
            if !self.controlled {
                self.value = value;
            }
            if self.proposal != Some(value) {
                if self.controlled {
                    self.proposal = Some(value);
                }
                cx.emit(DatePickerChanged { value, reason });
            }
        }
        let reveal = if self.controlled || reason == DatePickerChangeReason::Calendar {
            None
        } else {
            Some(self.held_at(0).unwrap_or(self.fallback_day))
        };
        self.sync_calendar(reveal, cx);
        cx.notify();
    }

    fn sync_calendar(&mut self, reveal: Option<Date>, cx: &mut Context<Self>) {
        if let Some(day) = reveal {
            self.requested_month = None;
            self.month = {
                let day = self.bounds().clamp(day);
                day.replace_day(1).unwrap_or(day)
            };
        }
        let selection = self.calendar_selection();
        if let Some(calendar) = &self.calendar {
            calendar.update(cx, |calendar, cx| {
                calendar.set_selection(selection, cx);
                if let Some(day) = reveal {
                    calendar.show_date(day, cx);
                }
            });
        }
    }

    fn parse_draft_date(&self, text: &str) -> Option<Date> {
        parse_date_with_reference(text, self.options.format, Some(self.fallback_day.year()))
    }

    fn commit_draft(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(draft) = self.drafts[index].as_ref().filter(|draft| draft.dirty) else {
            return;
        };
        if !self.editable() {
            return;
        }
        if draft.text.trim().is_empty() {
            let other = 1 - index;
            let partial = (self.options.mode == DatePickerMode::Range).then(|| {
                let draft = self.drafts[other].as_ref();
                let remaining = match draft.filter(|draft| draft.dirty) {
                    Some(draft) => self
                        .parse_draft_date(&draft.text)
                        .filter(|date| self.pickable(*date)),
                    None => self.date_at(other),
                };
                (self.drafts[other].take(), remaining, self.invalid[other])
            });
            self.publish(None, DatePickerChangeReason::Text, cx);
            if let Some((draft, remaining, invalid)) = partial {
                self.pending[other] = remaining;
                self.invalid[other] = invalid && remaining.is_none();
                self.drafts[other] = draft.filter(|draft| draft.dirty && remaining.is_none());
                if remaining.is_some() || self.drafts[other].is_some() {
                    self.drafts[index] = Some(Draft {
                        cleared: true,
                        ..Default::default()
                    });
                }
                self.sync_calendar(remaining, cx);
            }
            return;
        }
        let date = self.parse_draft_date(&draft.text);
        let Some(date) = date.filter(|date| self.pickable(*date)) else {
            self.invalid[index] = true;
            cx.notify();
            return;
        };
        if self.options.mode == DatePickerMode::Single {
            self.publish(
                Some(DatePickerValue::Single(date)),
                DatePickerChangeReason::Text,
                cx,
            );
            return;
        }
        let other = 1 - index;
        let mut endpoints = [None; 2];
        endpoints[index] = Some(date);
        endpoints[other] = match self.drafts[other].as_ref().filter(|draft| draft.dirty) {
            Some(draft) => self
                .parse_draft_date(&draft.text)
                .filter(|date| self.pickable(*date)),
            None => self.date_at(other),
        };
        if let [Some(start), Some(end)] = endpoints {
            let value = DatePickerValue::Range(start, end);
            if self.allowed(value) {
                self.publish(Some(value), DatePickerChangeReason::Text, cx);
            } else {
                self.invalid[index] = true;
                cx.notify();
            }
        } else {
            self.pending[index] = Some(date);
            self.invalid[index] = false;
            self.drafts[index] = None;
            self.sync_calendar(Some(date), cx);
            cx.notify();
        }
    }

    fn field_key(
        &mut self,
        index: usize,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let stroke = &event.keystroke;
        let key = stroke.key.as_str();
        if stroke.modifiers.alt && key == "down" {
            self.commit_draft(index, cx);
            self.open(window, cx);
        } else if !self.editable() {
            return;
        } else if key == "enter"
            && !stroke.modifiers.alt
            && !stroke.modifiers.control
            && !stroke.modifiers.platform
        {
            self.commit_draft(index, cx);
        } else if key == "escape" || key == "tab" || stroke.modifiers.alt {
            return;
        } else {
            let shortcut = stroke.modifiers.control || stroke.modifiers.platform;
            let inserted = stroke
                .key_char
                .as_deref()
                .or_else(|| (key.len() == 1).then_some(key))
                .or_else(|| (key == "space").then_some(" "));
            let text = self.text(index).unwrap_or_default();
            let draft = self.drafts[index].get_or_insert_with(|| Draft::new(text));
            if shortcut {
                match key {
                    "a" => {
                        draft.anchor = 0;
                        draft.cursor = draft.text.len();
                    }
                    "c" | "x" => {
                        let selected = &draft.text[draft.selection()];
                        if !selected.is_empty() {
                            cx.write_to_clipboard(ClipboardItem::new_string(selected.to_owned()));
                            if key == "x" {
                                draft.replace("");
                            }
                        }
                    }
                    "v" => {
                        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                            draft.replace(text.trim());
                        }
                    }
                    _ => return,
                }
            } else {
                match key {
                    "left" | "right" | "home" | "end" => {
                        draft.cursor = match key {
                            "home" => 0,
                            "end" => draft.text.len(),
                            "left" if !stroke.modifiers.shift && !draft.selection().is_empty() => {
                                draft.selection().start
                            }
                            "right" if !stroke.modifiers.shift && !draft.selection().is_empty() => {
                                draft.selection().end
                            }
                            "left" => draft.previous(),
                            _ => draft.next(),
                        };
                        if !stroke.modifiers.shift {
                            draft.anchor = draft.cursor;
                        }
                    }
                    "backspace" | "delete" => {
                        if draft.selection().is_empty() {
                            draft.anchor = if key == "backspace" {
                                draft.previous()
                            } else {
                                draft.next()
                            };
                        }
                        draft.replace("");
                    }
                    _ => {
                        let Some(text) =
                            inserted.filter(|text| !text.chars().any(char::is_control))
                        else {
                            return;
                        };
                        draft.replace(text);
                    }
                }
            }
            cx.notify();
        }
        window.prevent_default();
        cx.stop_propagation();
    }
}

impl DatePicker {
    fn selection_for_form(&self) -> Result<Option<DatePickerValue>, Violation> {
        let mut dates = [None; 2];
        for (index, endpoint) in dates.iter_mut().enumerate().take(self.field_count()) {
            *endpoint = match self.drafts[index].as_ref().filter(|draft| draft.dirty) {
                Some(draft) if draft.text.trim().is_empty() => None,
                Some(draft) => Some(
                    self.parse_draft_date(&draft.text)
                        .ok_or_else(|| Violation::new("badInput", "Enter a valid date."))?,
                ),
                None if self.anchor.is_some() => self.held_at(index),
                None => self.date_at(index),
            };
        }
        for date in dates.into_iter().flatten() {
            if self.bounds().min.is_some_and(|min| date < min) {
                return Err(Violation::new(
                    "rangeUnderflow",
                    "Enter a date on or after the minimum.",
                ));
            }
            if self.bounds().max.is_some_and(|max| date > max) {
                return Err(Violation::new(
                    "rangeOverflow",
                    "Enter a date on or before the maximum.",
                ));
            }
            if self.is_unavailable(date) {
                return Err(Violation::new("customError", "This date is unavailable."));
            }
        }
        match (self.options.mode, dates) {
            (_, [None, None]) if self.options.required => {
                Err(Violation::new("valueMissing", "Enter a date."))
            }
            (_, [None, None]) => Ok(None),
            (DatePickerMode::Single, [Some(date), _]) => Ok(Some(DatePickerValue::Single(date))),
            (DatePickerMode::Range, [Some(start), Some(end)])
                if self.allowed(DatePickerValue::Range(start, end)) =>
            {
                Ok(Some(DatePickerValue::Range(start, end)))
            }
            (DatePickerMode::Range, [Some(_), Some(_)]) => Err(Violation::new(
                "customError",
                "Enter an available date range in chronological order.",
            )),
            _ => Err(Violation::new("badInput", "Enter both dates in the range.")),
        }
    }

    fn set_popup_month(&mut self, date: Date, cx: &mut Context<Self>) {
        let date = self.bounds().clamp(date);
        if let Some(calendar) = &self.calendar {
            calendar.update(cx, |calendar, cx| calendar.set_month(date, cx));
        } else {
            self.requested_month = Some(date);
        }
        self.month = date.replace_day(1).unwrap_or(date);
        cx.notify();
    }

    fn change_open(&self, open: bool, cx: &mut Context<Self>) {
        let entity = cx.weak_entity();
        let handle = self.window;
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, cx| {
                let _ = entity.update(cx, |this, cx| {
                    if open {
                        this.open(window, cx);
                    } else {
                        this.close(DatePickerOpenChangeReason::Imperative, Some(window), cx);
                    }
                });
            });
        });
    }
}

impl FormControl for DatePicker {
    fn set_field_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.field_disabled != disabled {
            self.field_disabled = disabled;
            self.sync_focus_stops();
            if disabled {
                self.close(DatePickerOpenChangeReason::Disabled, None, cx);
            }
            cx.notify();
        }
    }

    fn on_label_press(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.disabled() {
            self.inputs[0].focus(window, cx);
        }
    }

    fn form_values(&self) -> Vec<FormValue> {
        if self.disabled() {
            vec![]
        } else {
            selection_entries(&self.calendar_selection())
        }
    }

    fn violations(&self) -> Vec<Violation> {
        if !self.editable() {
            return vec![];
        }
        self.selection_for_form().err().into_iter().collect()
    }

    fn on_submit(&mut self, cx: &mut Context<Self>) {
        if self.editable()
            && self.drafts.iter().flatten().any(|draft| draft.dirty)
            && let Ok(value) = self.selection_for_form()
        {
            self.publish(value, DatePickerChangeReason::Text, cx);
        }
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        self.publish(self.initial, DatePickerChangeReason::Imperative, cx);
    }
}

impl Control for DatePicker {
    fn name(&self) -> (&str, &str) {
        ("date-picker", &self.label)
    }

    fn inspect(&self) -> State {
        let mut state = State {
            value: selection_value(&self.calendar_selection()),
            ..State::default()
        };
        state
            .properties
            .insert("open".into(), json!(self.is_open()));
        state
            .properties
            .insert("month".into(), json!(month_value(self.month)));
        state
            .properties
            .insert("disabled".into(), json!(self.disabled()));
        state
            .properties
            .insert("readOnly".into(), json!(self.calendar_options.read_only));
        if self.editable() {
            state.actions.extend([
                "setOpen", "setValue", "clear", "setMonth", "previous", "next",
            ]);
        }
        state
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if !self.editable() {
            return Err("This picker is read-only or disabled".into());
        }
        match (action, args) {
            ("setOpen", [Value::Bool(open)]) => self.change_open(*open, cx),
            ("clear", []) => self.publish(None, DatePickerChangeReason::Clear, cx),
            ("setValue", [value]) => {
                let range = self.options.mode == DatePickerMode::Range;
                let selection =
                    parse_agent_selection(value, range).ok_or("Expected an ISO date or range")?;
                let value = match selection {
                    Selection::Multiple(_) => return Err("Expected an ISO date or range".into()),
                    Selection::Single(value) => value.map(DatePickerValue::Single),
                    Selection::Range { value, .. } => {
                        value.map(|(start, end)| DatePickerValue::Range(start, end))
                    }
                };
                if value.is_some_and(|value| !self.allowed(value)) {
                    return Err("This date or range is unavailable".into());
                }
                self.publish(value, DatePickerChangeReason::Imperative, cx);
            }
            ("setMonth", [Value::String(month)]) => {
                let date = parse_iso_date(&format!("{month}-01"))
                    .ok_or("Expected an ISO month (YYYY-MM)")?;
                self.set_popup_month(date, cx);
            }
            ("previous" | "next", []) => {
                let date = page_calendar_month(
                    self.month,
                    self.bounds(),
                    &self.calendar_options,
                    action == "previous",
                )
                .ok_or("There is no calendar month in that direction")?;
                self.set_popup_month(date, cx);
            }
            _ => return Err("Invalid date picker action".into()),
        }
        Ok(())
    }
}

impl Render for DatePicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::theme::Palette::get(cx);
        let trigger_bounds = self.trigger_bounds.clone();
        let open = self.is_open();
        let editable = self.editable();
        let trigger_label = if let Some(date) = self.held_at(0) {
            format!(
                "Choose date, {}",
                crate::calendar_view::calendar_date_label(
                    &self.calendar_options,
                    self.locale.as_deref(),
                    date,
                )
            )
        } else {
            "Choose date".into()
        };
        let fields = (0..self.field_count())
            .map(|index| {
                let text = self.text(index).unwrap_or_default();
                let label = match (self.options.mode, index) {
                    (DatePickerMode::Single, _) => self.label.clone(),
                    (_, 0) => format!("{} start", self.label).into(),
                    _ => format!("{} end", self.label).into(),
                };
                let invalid = self.invalid(index);
                let mut field = div()
                    .id(("date-picker-text", index))
                    .role(Role::TextInput)
                    .aria_label(label)
                    .aria_value(text.clone())
                    .aria_description(if invalid { "Invalid date" } else { "" })
                    .min_w(px(105.))
                    .px(px(5.))
                    .border_1()
                    .border_color(rgb(if invalid {
                        palette.danger
                    } else {
                        palette.muted
                    }))
                    .rounded_sm()
                    .focus(|style| style.border_color(rgb(palette.accent)));
                if let Some(draft) = &self.drafts[index]
                    && self.inputs[index].is_focused(window)
                {
                    let selection = draft.selection();
                    field = field
                        .flex()
                        .items_center()
                        .child(draft.text[..selection.start].to_owned())
                        .child(if selection.is_empty() {
                            div().w(px(1.)).h(px(15.)).bg(rgb(palette.accent))
                        } else {
                            div()
                                .bg(rgb(palette.highlight))
                                .child(draft.text[selection.clone()].to_owned())
                        })
                        .child(draft.text[selection.end..].to_owned());
                } else {
                    field = field.child(if text.is_empty() {
                        self.options.format.placeholder()
                    } else {
                        text
                    });
                }
                if !self.disabled() {
                    let focus = self.inputs[index].clone();
                    field = field
                        .track_focus(&focus)
                        .tab_stop(true)
                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                            focus.focus(window, cx)
                        })
                        .on_key_down(cx.listener(move |this, event, window, cx| {
                            this.field_key(index, event, window, cx)
                        }));
                }
                crate::calendar_view::CalendarPart::input(
                    field,
                    self.disabled(),
                    self.calendar_options.read_only,
                )
            })
            .collect::<Vec<_>>();
        let trigger = div()
            .id("date-picker-trigger")
            .debug_selector(|| "date-picker-trigger".into())
            .role(Role::Button)
            .aria_label(trigger_label)
            .aria_expanded(open)
            .px(px(6.))
            .child("Calendar");
        let controls = div()
            .flex()
            .gap(px(4.))
            .items_center()
            .children(fields)
            .child(crate::calendar_view::CalendarPart::input(
                if editable {
                    trigger
                        .track_focus(&self.trigger)
                        .tab_stop(true)
                        .focus(|style| style.bg(rgb(palette.highlight)))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.trigger.focus(window, cx);
                            if this.is_open() {
                                this.close(
                                    DatePickerOpenChangeReason::TriggerPress,
                                    Some(window),
                                    cx,
                                );
                            } else {
                                this.open_with_reason(
                                    DatePickerOpenChangeReason::TriggerPress,
                                    window,
                                    cx,
                                );
                            }
                        }))
                } else {
                    trigger
                },
                self.disabled(),
                false,
            ));
        let mut root = div()
            .id("date-picker")
            .role(Role::Group)
            .track_focus(&self.group)
            .aria_label(self.label.clone())
            .when(
                (0..self.field_count()).any(|index| self.invalid(index)),
                |root| root.aria_description("Invalid date"),
            )
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" && this.is_open() {
                    this.close(DatePickerOpenChangeReason::EscapeKey, Some(window), cx);
                    window.prevent_default();
                    cx.stop_propagation();
                }
            }))
            .child(
                div()
                    .on_children_prepainted(move |bounds, _, _| {
                        if let Some(bounds) = bounds.first() {
                            trigger_bounds.set(*bounds);
                        }
                    })
                    .child(controls),
            );
        if let Some(calendar) = &self.calendar {
            let trigger = self.trigger_bounds.clone();
            let presets = self
                .options
                .presets
                .iter()
                .enumerate()
                .map(|(index, preset)| {
                    let value = preset.value;
                    let button = div()
                        .id(("date-picker-preset", index))
                        .debug_selector(move || format!("date-picker-preset-{index}"))
                        .role(Role::Button)
                        .aria_toggled(if self.value == Some(value) {
                            gpui::Toggled::True
                        } else {
                            gpui::Toggled::False
                        })
                        .aria_label(preset.label.clone())
                        .child(preset.label.clone());
                    if self.allowed(value) {
                        button
                            .focusable()
                            .tab_stop(true)
                            .focus(|style| style.bg(rgb(palette.highlight)))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.publish(Some(value), DatePickerChangeReason::Preset, cx);
                                if this.options.close_on_select {
                                    this.close(
                                        DatePickerOpenChangeReason::PresetPress,
                                        Some(window),
                                        cx,
                                    );
                                }
                            }))
                    } else {
                        button.aria_description("Unavailable")
                    }
                });
            let content = div()
                .id("date-picker-popup")
                .role(Role::Dialog)
                .aria_label("Choose date")
                .on_mouse_down_out(
                    cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                        if !trigger.get().contains(&event.position) {
                            this.close(DatePickerOpenChangeReason::OutsidePress, None, cx);
                        }
                    }),
                )
                .bg(rgb(palette.surface))
                .border_1()
                .border_color(rgb(palette.muted))
                .rounded_md()
                .child(calendar.clone())
                .children(presets)
                .child(
                    div()
                        .id("date-picker-clear")
                        .debug_selector(|| "date-picker-clear".into())
                        .role(Role::Button)
                        .focusable()
                        .tab_stop(true)
                        .focus(|style| style.bg(rgb(palette.highlight)))
                        .child("Clear")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.publish(None, DatePickerChangeReason::Clear, cx);
                            this.inputs[0].focus(window, cx);
                        })),
                );
            root = root.child(popup(self.trigger_bounds.get(), content));
        }
        root
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "dates")))]
mod tests {
    use super::*;
    use crate::dates::utility::civil_date;
    use gpui::{TestAppContext, VisualContext};

    fn day(n: u8) -> Date {
        civil_date(2024, 2, n).unwrap()
    }

    #[gpui::test]
    fn picker_field_disable_closes_calendar_and_preserves_owner_disable(cx: &mut TestAppContext) {
        let (picker, cx) = cx.add_window_view(|window, cx| {
            DatePicker::new(
                "Day",
                day(16),
                Some(DatePickerValue::Single(day(16))),
                DatePickerOptions::default(),
                window,
                cx,
            )
        });
        cx.update(|window, cx| {
            let field = cx.new(|cx| crate::forms::Field::new("day", "Day", picker.clone(), cx));
            picker.update(cx, |picker, cx| picker.open(window, cx));
            assert!(picker.read(cx).is_open());
            for owner_disabled in [true, false] {
                field.update(cx, |field, cx| field.set_disabled(true, cx));
                picker.update(cx, |picker, cx| {
                    picker.set_calendar_options(
                        CalendarOptions {
                            disabled: owner_disabled,
                            ..CalendarOptions::default()
                        },
                        cx,
                    );
                    assert!(picker.form_values().is_empty());
                    assert!(picker.violations().is_empty());
                    picker.open(window, cx);
                    assert!(!picker.is_open());
                });
                field.update(cx, |field, cx| field.set_disabled(false, cx));
                assert_eq!(picker.read(cx).form_values().is_empty(), owner_disabled);
            }
        });
    }

    #[gpui::test]
    fn picker_locale_after_initial_render_preserves_the_date(cx: &mut TestAppContext) {
        let date = civil_date(2026, 10, 16).unwrap();
        let (picker, cx) = cx.add_window_view(|window, cx| {
            DatePicker::new(
                "Date",
                date,
                Some(DatePickerValue::Single(date)),
                DatePickerOptions::for_locale("en-US"),
                window,
                cx,
            )
        });
        assert_eq!(
            picker.read_with(cx, |picker, _| picker.text(0)).as_deref(),
            Some("10/16/2026")
        );
        picker.update(cx, |picker, cx| picker.set_locale(Some("de-DE"), cx));
        picker.read_with(cx, |picker, _| {
            assert_eq!(picker.text(0).as_deref(), Some("16.10.2026"));
            assert!(!picker.invalid(0));
            assert_eq!(picker.value(), Some(DatePickerValue::Single(date)));
        });
    }

    #[gpui::test]
    fn picker_set_locale_refreshes_text_and_mounted_calendar(cx: &mut TestAppContext) {
        let (picker, cx) = cx.add_window_view(|window, cx| {
            DatePicker::new(
                "Day",
                day(16),
                Some(DatePickerValue::Single(day(16))),
                DatePickerOptions::for_locale("en-US"),
                window,
                cx,
            )
        });
        cx.update(|window, cx| {
            picker.update(cx, |picker, cx| {
                picker.open(window, cx);
                picker.set_locale(Some("de-DE"), cx);
                assert_eq!(picker.text(0).as_deref(), Some("16.02.2024"));
                assert_eq!(picker.value(), Some(DatePickerValue::Single(day(16))));
            })
        });
        cx.simulate_keystrokes("home enter");
        assert_eq!(
            picker.read_with(cx, |picker, _| picker.value()),
            Some(DatePickerValue::Single(day(12))),
        );
        cx.update(|_, cx| {
            picker.update(cx, |picker, cx| {
                picker.set_locale(None, cx);
                assert_eq!(picker.text(0).as_deref(), Some("02/12/2024"));
            })
        });
    }

    #[gpui::test]
    fn picker_calendar_and_form_use_the_same_availability(cx: &mut TestAppContext) {
        let (picker, cx) = cx.add_window_view(|window, cx| {
            DatePicker::new(
                "Travel dates",
                day(1),
                Some(DatePickerValue::Range(day(1), day(2))),
                DatePickerOptions {
                    mode: DatePickerMode::Range,
                    unavailable: Some(Rc::new(|date| date == day(5))),
                    close_on_select: false,
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        cx.update(|_, cx| {
            picker.update(cx, |picker, cx| {
                picker.set_calendar_options(
                    CalendarOptions {
                        week_start: time::Weekday::Monday,
                        months: 2,
                        page_by_view: true,
                        unavailable: Some(Box::new(|date| date == day(8))),
                        ..Default::default()
                    },
                    cx,
                );
                picker.apply("setOpen", &[json!(true)], cx).unwrap();
            })
        });
        cx.simulate_accessibility_activation();
        cx.run_until_parked();
        let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
        for label in ["Monday, February 5, 2024", "Thursday, February 8, 2024"] {
            assert!(
                tree.split('}')
                    .any(|node| node.contains(label) && node.contains("Unavailable")),
                "{tree}"
            );
        }
        cx.update(|_, cx| {
            picker.update(cx, |picker, cx| {
                assert!(picker.is_open());
                let calendar = picker.calendar.clone().unwrap();
                calendar.update(cx, |calendar, cx| {
                    for date in [day(5), day(8)] {
                        assert!(!calendar.select(
                            Selection::Range {
                                value: Some((date, date)),
                                anchor: None
                            },
                            cx
                        ));
                    }
                });
                assert!(
                    picker
                        .apply("setValue", &[json!(["2024-02-04", "2024-02-06"])], cx)
                        .is_err()
                );
                picker.set_text(0, "2024-02-07", cx);
                picker.set_text(1, "2024-02-09", cx);
                picker.on_submit(cx);
                assert_eq!(picker.violations()[0].code, "customError");
                picker.set_text(0, "2024-02-09", cx);
                picker.set_text(1, "2024-02-11", cx);
                picker.on_submit(cx);
                assert_eq!(
                    picker.form_values(),
                    vec![
                        FormValue::Text("2024-02-09".into()),
                        FormValue::Text("2024-02-11".into())
                    ]
                );
                picker.set_text(0, "nonsense", cx);
                picker.reset(cx);
                assert!(picker.violations().is_empty());
                assert_eq!(picker.inspect().value, json!(["2024-02-01", "2024-02-02"]));
                assert_eq!(calendar.read(cx).selection(), picker.calendar_selection());
            })
        });
    }

    #[gpui::test]
    fn named_date_commits_on_blur_and_moves_calendar(cx: &mut TestAppContext) {
        let (picker, cx) = cx.add_window_view(|window, cx| {
            DatePicker::new(
                "Date",
                day(1),
                None,
                DatePickerOptions::for_locale("en-US"),
                window,
                cx,
            )
        });
        let changes = Rc::new(std::cell::RefCell::new(Vec::new()));
        let _subscription = cx.update(|_, cx| {
            let changes = changes.clone();
            cx.subscribe(&picker, move |_, event: &DatePickerChanged, _| {
                changes.borrow_mut().push(*event)
            })
        });
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        cx.focus(&picker);
        cx.simulate_keystrokes("d e c space 3");
        picker.read_with(cx, |picker, _| {
            assert_eq!(picker.value(), None);
            assert_eq!(picker.text(0).as_deref(), Some("dec 3"));
        });
        assert!(changes.borrow().is_empty());
        cx.update(|window, cx| {
            window.blur(cx);
            window.draw(cx).clear(cx);
        });
        cx.run_until_parked();
        let expected = civil_date(2024, 12, 3).unwrap();
        picker.read_with(cx, |picker, _| {
            assert_eq!(picker.value(), Some(DatePickerValue::Single(expected)));
            assert_eq!(picker.text(0).as_deref(), Some("12/03/2024"));
            assert_eq!(picker.month.month(), expected.month());
            assert_eq!(
                picker.form_values(),
                vec![FormValue::Text("2024-12-03".into())]
            );
        });
        assert_eq!(
            *changes.borrow(),
            [DatePickerChanged {
                value: Some(DatePickerValue::Single(expected)),
                reason: DatePickerChangeReason::Text,
            }]
        );
    }

    #[gpui::test]
    fn valid_range_end_does_not_discard_an_invalid_start(cx: &mut TestAppContext) {
        let (picker, cx) = cx.add_window_view(|window, cx| {
            DatePicker::new(
                "Range",
                day(1),
                Some(DatePickerValue::Range(day(4), day(12))),
                DatePickerOptions {
                    mode: DatePickerMode::Range,
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        cx.focus(&picker);
        cx.simulate_keystrokes("ctrl-a 2 / 3 0 enter");
        cx.update(|window, cx| window.focus_next(cx));
        cx.simulate_keystrokes("ctrl-a 2 / 1 5 enter");
        picker.read_with(cx, |picker, _| {
            assert_eq!(
                picker.value(),
                Some(DatePickerValue::Range(day(4), day(12)))
            );
            assert_eq!(picker.text(0).as_deref(), Some("2/30"));
            assert!(picker.invalid(0));
            assert!(!picker.violations().is_empty());
        });
    }

    #[gpui::test]
    fn controlled_empty_range_preserves_the_other_endpoint(cx: &mut TestAppContext) {
        let (picker, cx) = cx.add_window_view(|window, cx| {
            DatePicker::new(
                "Travel dates",
                day(1),
                None,
                DatePickerOptions {
                    mode: DatePickerMode::Range,
                    format: DateFormat::DayMonthYearDot,
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        picker.update(cx, |p, cx| {
            p.set_controlled_value(None, cx);
        });
        cx.focus(&picker);
        cx.simulate_keystrokes("1 4 . 2 enter");
        cx.update(|window, cx| picker.read(cx).inputs[1].clone().focus(window, cx));
        cx.simulate_keystrokes("8 backspace enter");
        picker.read_with(cx, |p, _| {
            assert_eq!(p.value(), None);
            assert_eq!(p.pending, [Some(day(14)), None]);
        });
    }

    #[gpui::test]
    fn range_waits_for_both_fields_and_keeps_invalid_text(cx: &mut TestAppContext) {
        let (picker, cx) = cx.add_window_view(|window, cx| {
            DatePicker::new(
                "Travel dates",
                day(1),
                None,
                DatePickerOptions {
                    mode: DatePickerMode::Range,
                    range_rules: RangeRules {
                        min_days: Some(3),
                        max_days: Some(5),
                        ..RangeRules::default()
                    },
                    format: DateFormat::DayMonthYearDot,
                    ..DatePickerOptions::default()
                },
                window,
                cx,
            )
        });
        cx.focus(&picker);
        cx.simulate_keystrokes("1 4 . 2 enter");
        cx.update(|window, cx| {
            picker.update(cx, |picker, cx| {
                assert_eq!(picker.value(), None);
                assert_eq!(picker.text(0).as_deref(), Some("14.02.2024"));
                picker.open(window, cx);
                assert!(matches!(
                    picker.calendar.as_ref().unwrap().read(cx).selection(),
                    Selection::Range { anchor: Some(date), .. } if date == day(14)
                ));
                picker.close(DatePickerOpenChangeReason::Imperative, Some(window), cx);
            })
        });
        cx.update(|window, cx| window.focus_next(cx));
        cx.simulate_keystrokes("1 5 . 2 enter");
        picker.read_with(cx, |picker, _| {
            assert_eq!(picker.value(), None);
            assert!(picker.invalid(1));
            assert_eq!(picker.text(1).as_deref(), Some("15.2"));
        });
        cx.simulate_keystrokes("ctrl-a 1 6 . 2 enter");
        picker.read_with(cx, |picker, _| {
            assert_eq!(
                picker.value(),
                Some(DatePickerValue::Range(day(14), day(16)))
            );
            assert_eq!(picker.text(1).as_deref(), Some("16.02.2024"));
            assert!(!picker.invalid(1));
        });
        for (keys, text) in [("1 0 . 2", "10.2"), ("2 5 . 2", "25.2")] {
            cx.simulate_keystrokes(&format!("ctrl-a {keys} enter"));
            picker.read_with(cx, |picker, _| {
                assert_eq!(
                    picker.value(),
                    Some(DatePickerValue::Range(day(14), day(16)))
                );
                assert!(picker.invalid(1));
                assert_eq!(picker.text(1).as_deref(), Some(text));
            });
        }
        cx.simulate_keystrokes("ctrl-a 1 7 . 2 enter");
        assert_eq!(
            picker.read_with(cx, |picker, _| picker.value()),
            Some(DatePickerValue::Range(day(14), day(17)))
        );
    }

    #[gpui::test]
    fn calendar_commits_range_and_restores_focus(cx: &mut TestAppContext) {
        let (picker, cx) = cx.add_window_view(|window, cx| {
            DatePicker::new(
                "Travel dates",
                day(14),
                None,
                DatePickerOptions {
                    mode: DatePickerMode::Range,
                    range_rules: RangeRules {
                        min_days: Some(3),
                        ..RangeRules::default()
                    },
                    ..DatePickerOptions::default()
                },
                window,
                cx,
            )
        });
        cx.focus(&picker);
        cx.simulate_keystrokes("alt-down enter");
        picker.read_with(cx, |picker, _| {
            assert!(picker.is_open());
            assert_eq!(picker.value(), None);
            assert_eq!(picker.text(0).as_deref(), Some("02/14/2024"));
        });
        cx.simulate_keystrokes("right enter");
        picker.read_with(cx, |picker, _| {
            assert!(picker.is_open());
            assert_eq!(picker.value(), None);
        });
        cx.simulate_keystrokes("right enter");
        picker.read_with(cx, |picker, _| {
            assert!(!picker.is_open());
            assert_eq!(
                picker.value(),
                Some(DatePickerValue::Range(day(14), day(16)))
            );
        });
        cx.simulate_keystrokes("alt-down escape");
        assert!(!picker.read_with(cx, |picker, _| picker.is_open()));
    }
    #[gpui::test]
    fn controlled_picker_follows_owner_value(cx: &mut TestAppContext) {
        let held = Some(DatePickerValue::Single(civil_date(2026, 11, 14).unwrap()));
        let proposed = Some(DatePickerValue::Single(civil_date(2026, 12, 25).unwrap()));
        let replacement = Some(DatePickerValue::Single(civil_date(2027, 3, 1).unwrap()));
        let (picker, cx) = cx.add_window_view(|window, cx| {
            DatePicker::new(
                "Date",
                day(1),
                held,
                DatePickerOptions::default(),
                window,
                cx,
            )
        });
        let changes = Rc::new(std::cell::RefCell::new(Vec::new()));
        let _subscription = cx.update(|_, cx| {
            let changes = changes.clone();
            cx.subscribe(&picker, move |_, change: &DatePickerChanged, _| {
                changes.borrow_mut().push(*change)
            })
        });
        for (retained, month) in [
            (proposed, "2026-12"),
            (held, "2026-11"),
            (replacement, "2027-03"),
        ] {
            changes.borrow_mut().clear();
            cx.update(|window, cx| {
                picker.update(cx, |picker, cx| {
                    assert!(picker.set_controlled_value(held, cx));
                    picker.open(window, cx);
                    assert!(picker.set_value(proposed, window, cx));
                    assert_eq!(picker.value(), held);
                    assert_eq!(picker.inspect().properties["month"], "2026-11");
                    assert!(picker.set_controlled_value(retained, cx));
                    assert_eq!(picker.value(), retained);
                    assert_eq!(picker.inspect().properties["month"], month);
                    assert_eq!(
                        month_value(picker.calendar.as_ref().unwrap().read(cx).month()),
                        month
                    );
                })
            });
            assert_eq!(
                *changes.borrow(),
                [DatePickerChanged {
                    value: proposed,
                    reason: DatePickerChangeReason::Imperative,
                }]
            );
        }
    }

    #[gpui::test]
    fn picker_observer_can_replace_revert_or_echo_a_value(cx: &mut TestAppContext) {
        for month in ["2027-01", "2026-11", "2026-12"] {
            let start = "2026-11-14";
            let proposed = "2026-12-25";
            let final_value = match month {
                "2027-01" => "2027-01-05",
                "2026-11" => start,
                _ => proposed,
            };
            let (picker, cx) = cx.add_window_view(|window, cx| {
                DatePicker::new(
                    "Date",
                    day(1),
                    parse_iso_date(start).map(DatePickerValue::Single),
                    DatePickerOptions::default(),
                    window,
                    cx,
                )
            });
            let _subscription = cx.update(|_, cx| {
                cx.subscribe(&picker, move |picker, change: &DatePickerChanged, cx| {
                    if change.value == parse_iso_date(proposed).map(DatePickerValue::Single) {
                        picker.update(cx, |picker, cx| {
                            picker.apply("setValue", &[json!(final_value)], cx).unwrap()
                        });
                    }
                })
            });
            cx.update(|_, cx| {
                picker.update(cx, |picker, cx| {
                    picker.apply("setValue", &[json!(proposed)], cx).unwrap()
                })
            });
            picker.read_with(cx, |picker, _| {
                assert_eq!(picker.inspect().value, final_value);
                assert_eq!(picker.inspect().properties["month"], month);
            });
        }
    }

    #[gpui::test]
    fn picker_typed_validation_external_value_and_clear(cx: &mut TestAppContext) {
        let (picker, cx) = cx.add_window_view(|window, cx| {
            DatePicker::new(
                "Date",
                day(1),
                Some(DatePickerValue::Single(day(16))),
                DatePickerOptions {
                    bounds: DateBounds {
                        max: Some(day(26)),
                        ..Default::default()
                    },
                    unavailable: Some(Rc::new(|date| date == day(24))),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        cx.update(|window, cx| {
            picker.update(cx, |picker, cx| {
                for text in ["32/45/2024", "03/02/2024", "02/24/2024"] {
                    picker.set_text(0, text, cx);
                    picker.commit_text(0, window, cx);
                    assert_eq!(picker.text(0).as_deref(), Some(text));
                    assert!(picker.invalid(0));
                    assert_eq!(picker.value(), Some(DatePickerValue::Single(day(16))));
                    assert!(!picker.violations().is_empty());
                }
                assert!(picker.set_value(Some(DatePickerValue::Single(day(25))), window, cx));
                assert_eq!(picker.text(0).as_deref(), Some("02/25/2024"));
                assert!(!picker.invalid(0));
                picker.set_text(0, "02/23/2024", cx);
                picker.commit_text(0, window, cx);
                assert_eq!(picker.value(), Some(DatePickerValue::Single(day(23))));
                assert!(!picker.invalid(0));
                picker.set_text(0, "", cx);
                picker.commit_text(0, window, cx);
                assert_eq!(picker.value(), None);
                assert_eq!(picker.form_values(), [FormValue::Text("".into())]);
                picker.reset(cx);
                assert_eq!(picker.text(0).as_deref(), Some("02/16/2024"));
            })
        });
    }

    #[gpui::test]
    fn picker_locale_updates_and_keyboard_commits_and_opens(cx: &mut TestAppContext) {
        let (picker, cx) = cx.add_window_view(|window, cx| {
            DatePicker::new(
                "Date",
                day(1),
                Some(DatePickerValue::Single(day(16))),
                DatePickerOptions::default(),
                window,
                cx,
            )
        });
        cx.focus(&picker);
        cx.update(|_, cx| {
            picker.update(cx, |picker, cx| {
                assert_eq!(picker.text(0).as_deref(), Some("02/16/2024"));
                picker.set_format(DateFormat::for_locale("de"), cx);
                assert_eq!(picker.text(0).as_deref(), Some("16.02.2024"));
            })
        });
        cx.simulate_keystrokes("ctrl-a 3 . 1 2 . 2 0 2 4 enter");
        picker.read_with(cx, |picker, _| {
            assert_eq!(picker.text(0).as_deref(), Some("03.12.2024"));
            assert_eq!(picker.options.format.placeholder(), "TT.MM.JJJJ");
            assert_eq!(picker.inspect().value, "2024-12-03");
        });
        cx.simulate_keystrokes("alt-down");
        assert!(picker.read_with(cx, |picker, _| picker.is_open()));
        cx.simulate_keystrokes("escape");
        assert!(!picker.read_with(cx, |picker, _| picker.is_open()));
    }
    #[gpui::test]
    fn picker_bounds_revalidate_held_values_during_range_drafts(cx: &mut TestAppContext) {
        let (picker, cx) = cx.add_window_view(|window, cx| {
            DatePicker::new(
                "Range",
                day(16),
                Some(DatePickerValue::Range(day(14), day(20))),
                DatePickerOptions {
                    mode: DatePickerMode::Range,
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        cx.update(|window, cx| {
            picker.update(cx, |picker, cx| {
                assert!(picker.violations().is_empty());
                picker.set_bounds(
                    DateBounds {
                        max: Some(day(18)),
                        ..Default::default()
                    },
                    cx,
                );
                assert!(!picker.invalid(0));
                assert!(picker.invalid(1));
                assert_eq!(picker.violations()[0].code, "rangeOverflow");
                picker.open(window, cx);
            })
        });
        cx.simulate_keystrokes("left left left left enter");
        picker.read_with(cx, |picker, _| {
            assert_eq!(picker.text(1).as_deref(), Some(""));
            assert!(picker.invalid(1));
            assert_eq!(picker.violations()[0].code, "rangeOverflow");
        });
    }

    #[gpui::test]
    fn picker_empty_popup_uses_today_clamped_to_current_bounds(cx: &mut TestAppContext) {
        let today = civil_date(2026, 10, 16).unwrap();
        let (picker, cx) = cx.add_window_view(|window, cx| {
            DatePicker::new(
                "Date",
                today,
                None,
                DatePickerOptions::default(),
                window,
                cx,
            )
        });
        for (bounds, month) in [
            (
                DateBounds {
                    min: civil_date(2027, 3, 15),
                    max: None,
                },
                "2027-03",
            ),
            (
                DateBounds {
                    min: None,
                    max: civil_date(2026, 7, 20),
                },
                "2026-07",
            ),
        ] {
            cx.update(|window, cx| {
                picker.update(cx, |picker, cx| {
                    picker.set_bounds(bounds, cx);
                    picker.open(window, cx);
                    assert_eq!(picker.inspect().properties["month"], month);
                    picker.close(DatePickerOpenChangeReason::Imperative, None, cx);
                    picker.set_bounds(DateBounds::default(), cx);
                    picker.open(window, cx);
                    assert_eq!(picker.inspect().properties["month"], "2026-10");
                    picker.close(DatePickerOpenChangeReason::Imperative, None, cx);
                })
            });
        }
    }

    #[gpui::test]
    fn picker_controller_rejects_malformed_values_and_restore_bypasses_locks(
        cx: &mut TestAppContext,
    ) {
        for (disabled, read_only) in [(false, false), (true, false), (false, true)] {
            let (picker, cx) = cx.add_window_view(|window, cx| {
                DatePicker::new(
                    "Date",
                    day(16),
                    Some(DatePickerValue::Single(day(16))),
                    DatePickerOptions {
                        disabled,
                        read_only,
                        ..Default::default()
                    },
                    window,
                    cx,
                )
            });
            cx.update(|window, cx| {
                picker.update(cx, |picker, cx| {
                    for invalid in ["25/12/2026", "2026-02-30", "tomorrow"] {
                        assert!(picker.apply("setValue", &[json!(invalid)], cx).is_err());
                    }
                    assert_eq!(picker.value(), Some(DatePickerValue::Single(day(16))));
                    if disabled || read_only {
                        assert!(!picker.set_value(
                            Some(DatePickerValue::Single(day(20))),
                            window,
                            cx
                        ));
                        assert_eq!(picker.value(), Some(DatePickerValue::Single(day(16))));
                        assert!(picker.restore_value(Some(DatePickerValue::Single(day(21))), cx));
                        assert_eq!(picker.value(), Some(DatePickerValue::Single(day(21))));
                    } else {
                        assert!(picker.apply("setValue", &[Value::Null], cx).is_ok());
                        assert_eq!(picker.value(), None);
                    }
                })
            });
        }
    }

    #[gpui::test]
    fn picker_trigger_toggles_and_calendar_selection_honors_close_on_select(
        cx: &mut TestAppContext,
    ) {
        use crate::testing::mount;
        use gpui::Modifiers;

        for close_on_select in [false, true] {
            let mut view = mount(cx, |window, cx| {
                DatePicker::new(
                    "Date",
                    day(16),
                    Some(DatePickerValue::Single(day(16))),
                    DatePickerOptions {
                        close_on_select,
                        ..Default::default()
                    },
                    window,
                    cx,
                )
            });
            let trigger = view.part("date-picker-trigger").unwrap();
            let tree = view.accessibility_tree().unwrap();
            assert!(
                tree.to_string()
                    .contains("Choose date, Friday, February 16, 2024"),
                "{tree}"
            );
            view.click(trigger, Modifiers::default());
            assert!(view.read(|picker, _, _| picker.is_open()));
            view.click(trigger, Modifiers::default());
            assert!(!view.read(|picker, _, _| picker.is_open()));
            view.click(trigger, Modifiers::default());
            view.keys("right enter");
            view.read(|picker, _, _| {
                assert_eq!(picker.is_open(), !close_on_select);
                assert_eq!(picker.text(0).as_deref(), Some("02/17/2024"));
                assert_eq!(picker.value(), Some(DatePickerValue::Single(day(17))));
            });
        }
    }

    #[gpui::test]
    fn picker_reports_popup_reasons_and_releases_old_calendar_subscriptions(
        cx: &mut TestAppContext,
    ) {
        use crate::testing::mount;
        use DatePickerOpenChangeReason::*;
        use gpui::Modifiers;

        let mut view = mount(cx, |window, cx| {
            DatePicker::new(
                "Date",
                day(16),
                None,
                DatePickerOptions::default(),
                window,
                cx,
            )
        });
        let events = view.record::<DatePickerOpenChanged>();
        let trigger = view.part("date-picker-trigger").unwrap();
        view.click(trigger, Modifiers::default());
        let old = view.read(|picker, _, _| picker.calendar.clone().unwrap());
        view.keys("escape");
        view.click(trigger, Modifiers::default());
        view.context().update(|_, cx| {
            old.update(cx, |calendar, cx| {
                calendar.select(Selection::Single(Some(day(23))), cx);
            });
        });
        assert_eq!(view.read(|picker, _, _| picker.value()), None);
        view.keys("enter");
        view.click(trigger, Modifiers::default());
        view.click(trigger, Modifiers::default());
        assert_eq!(
            events.take(),
            [
                DatePickerOpenChanged {
                    open: true,
                    reason: TriggerPress
                },
                DatePickerOpenChanged {
                    open: false,
                    reason: EscapeKey
                },
                DatePickerOpenChanged {
                    open: true,
                    reason: TriggerPress
                },
                DatePickerOpenChanged {
                    open: false,
                    reason: ItemPress
                },
                DatePickerOpenChanged {
                    open: true,
                    reason: TriggerPress
                },
                DatePickerOpenChanged {
                    open: false,
                    reason: TriggerPress
                },
            ]
        );
    }

    #[gpui::test]
    fn picker_controlled_range_keeps_a_cleared_input_and_the_other_draft_until_owner_updates(
        cx: &mut TestAppContext,
    ) {
        let initial = DatePickerValue::Range(day(14), day(16));
        let (picker, cx) = cx.add_window_view(|window, cx| {
            DatePicker::new(
                "Dates",
                day(14),
                Some(initial),
                DatePickerOptions {
                    mode: DatePickerMode::Range,
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        cx.update(|window, cx| {
            picker.update(cx, |picker, cx| {
                picker.set_controlled_value(Some(initial), cx);
                picker.set_text(1, "2/18/2024", cx);
                picker.set_text(0, "", cx);
                picker.commit_text(0, window, cx);
                assert_eq!(picker.value(), Some(initial));
                assert_eq!(picker.text(0).as_deref(), Some(""));
                assert_eq!(picker.text(1).as_deref(), Some("02/18/2024"));
                picker.set_format(DateFormat::DayMonthYearDot, cx);
                assert_eq!(picker.text(0).as_deref(), Some(""));
                assert_eq!(picker.text(1).as_deref(), Some("18.02.2024"));
                picker.set_format(DateFormat::default(), cx);
                picker.set_controlled_value(None, cx);
                assert_eq!(picker.text(0).as_deref(), Some(""));
                assert_eq!(picker.text(1).as_deref(), Some("02/18/2024"));
                picker.set_controlled_value(Some(initial), cx);
                assert_eq!(picker.text(0).as_deref(), Some("02/14/2024"));
                assert_eq!(picker.text(1).as_deref(), Some("02/16/2024"));
            });
        });
    }

    #[gpui::test]
    fn picker_preset_selects_clears_and_enforces_availability(cx: &mut TestAppContext) {
        use crate::testing::mount;
        use gpui::Modifiers;

        let christmas = civil_date(2026, 12, 25).unwrap();
        for (value, bounds, unavailable, range_mode) in [
            (
                DatePickerValue::Single(christmas),
                DateBounds::default(),
                None,
                false,
            ),
            (
                DatePickerValue::Single(christmas),
                DateBounds {
                    max: civil_date(2026, 11, 30),
                    min: None,
                },
                None,
                false,
            ),
            (
                DatePickerValue::Single(christmas),
                DateBounds::default(),
                Some(Rc::new(move |date| date == christmas) as UnavailableDate),
                false,
            ),
            (
                DatePickerValue::Range(day(1), day(12)),
                DateBounds::default(),
                None,
                true,
            ),
        ] {
            let blocked = range_mode || unavailable.is_some() || bounds.max.is_some();
            let mut view = mount(cx, |window, cx| {
                DatePicker::new(
                    "Date",
                    day(16),
                    None,
                    DatePickerOptions {
                        presets: vec![DatePickerPreset {
                            label: "Holiday".into(),
                            value,
                        }],
                        mode: if range_mode {
                            DatePickerMode::Range
                        } else {
                            DatePickerMode::Single
                        },
                        bounds,
                        unavailable,
                        range_rules: RangeRules {
                            max_days: Some(7),
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                    window,
                    cx,
                )
            });
            let changes = view.record::<DatePickerChanged>();
            let trigger = view.part("date-picker-trigger").unwrap();
            view.click(trigger, Modifiers::default());
            let preset = view.part("date-picker-preset-0").unwrap();
            view.click(preset, Modifiers::default());
            if blocked {
                assert!(view.read(|picker, _, _| picker.is_open()));
                assert_eq!(view.read(|picker, _, _| picker.value()), None);
                assert!(changes.take().is_empty());
            } else {
                assert!(!view.read(|picker, _, _| picker.is_open()));
                assert_eq!(
                    view.read(|picker, _, _| picker.inspect().properties["month"].clone()),
                    "2026-12"
                );
                assert_eq!(
                    changes.take(),
                    [DatePickerChanged {
                        value: Some(value),
                        reason: DatePickerChangeReason::Preset,
                    }]
                );
                view.click(trigger, Modifiers::default());
                let tree = view.accessibility_tree().unwrap();
                assert!(
                    tree["nodes"]
                        .as_object()
                        .unwrap()
                        .values()
                        .any(|node| node["aria"]["label"] == "Holiday"
                            && node["aria"]["toggled"] == "True")
                );
                let clear = view.part("date-picker-clear").unwrap();
                view.click(clear, Modifiers::default());
                assert!(view.read(|picker, _, _| picker.is_open()));
                assert_eq!(view.read(|picker, _, _| picker.value()), None);
                assert_eq!(
                    changes.take(),
                    [DatePickerChanged {
                        value: None,
                        reason: DatePickerChangeReason::Clear,
                    }]
                );
            }
        }
    }
    #[gpui::test]
    fn picker_controlled_binding_wins_over_observer_proposals(cx: &mut TestAppContext) {
        let initial = parse_iso_date("2026-11-14").map(DatePickerValue::Single);
        for alternate in ["2026-11-14", "2027-01-04"] {
            let (picker, cx) = cx.add_window_view(|window, cx| {
                DatePicker::new(
                    "Date",
                    day(1),
                    initial,
                    DatePickerOptions::default(),
                    window,
                    cx,
                )
            });
            let binding_value = parse_iso_date("2026-12-25").map(DatePickerValue::Single);
            let _subscription = cx.update(|_, cx| {
                cx.subscribe(&picker, move |picker, change: &DatePickerChanged, cx| {
                    if change.value == binding_value {
                        picker.update(cx, |picker, cx| {
                            picker.apply("setValue", &[json!(alternate)], cx).unwrap()
                        });
                    }
                })
            });
            cx.update(|window, cx| {
                picker.update(cx, |picker, cx| {
                    picker.set_controlled_value(initial, cx);
                    assert!(picker.set_value(binding_value, window, cx));
                })
            });
            cx.update(|_, cx| {
                picker.update(cx, |picker, cx| {
                    picker.set_controlled_value(binding_value, cx);
                    assert_eq!(picker.value(), binding_value);
                    assert_eq!(picker.inspect().properties["month"], "2026-12");
                })
            });
        }
    }

    #[gpui::test]
    fn picker_held_date_tracks_dynamic_validation(cx: &mut TestAppContext) {
        let invalid = Some(DatePickerValue::Single(day(16)));
        for (bounds, unavailable) in [
            (
                DateBounds {
                    min: Some(day(20)),
                    max: None,
                },
                None,
            ),
            (
                DateBounds {
                    min: None,
                    max: Some(day(10)),
                },
                None,
            ),
            (
                DateBounds::default(),
                Some(Rc::new(|date| date == day(16)) as UnavailableDate),
            ),
        ] {
            let (picker, cx) = cx.add_window_view(|window, cx| {
                DatePicker::new(
                    "Date",
                    day(16),
                    invalid,
                    DatePickerOptions {
                        bounds,
                        unavailable,
                        ..Default::default()
                    },
                    window,
                    cx,
                )
            });
            cx.update(|_, cx| {
                picker.update(cx, |picker, _| {
                    assert_eq!(picker.value(), invalid);
                    assert!(picker.invalid(0));
                    assert!(!picker.violations().is_empty());
                })
            });
        }
        let (picker, cx) = cx.add_window_view(|window, cx| {
            DatePicker::new(
                "Date",
                day(16),
                invalid,
                DatePickerOptions::default(),
                window,
                cx,
            )
        });
        cx.update(|window, cx| {
            picker.update(cx, |picker, cx| {
                assert!(picker.violations().is_empty());
                picker.set_bounds(
                    DateBounds {
                        min: Some(day(20)),
                        max: None,
                    },
                    cx,
                );
                assert!(picker.invalid(0));
                assert_eq!(picker.violations()[0].code, "rangeUnderflow");
                picker.set_text(0, "02/21/2024", cx);
                picker.commit_text(0, window, cx);
                assert!(!picker.invalid(0));
                assert!(picker.violations().is_empty());
            })
        });
    }
}
