use crate::dates::utility::{
    DateFormat, civil_date, digit_character, number, parse_date_with_reference, parse_iso_date,
    today,
};
#[cfg(test)]
use crate::forms::{FormControl, FormValue, Violation};
use crate::{
    agent::{Control, State},
    kernel::{
        Cause, ChangeDetails, ChangeReason, ChangeSource, EventDetails, InputEvent, dispatch,
    },
};
use gpui::{
    App, Bounds, ClipboardItem, Context, EntityInputHandler, EventEmitter, FocusHandle, Focusable,
    KeyDownEvent, Pixels, Point, SharedString, UTF16Selection, Window,
};
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "date_input")))]
use gpui::{ElementInputHandler, MouseButton, Render, Role, canvas, div, prelude::*, px};
use serde_json::{Value, json};
use std::{ops::Range, rc::Rc};
use time::{Date, Month, PrimitiveDateTime, Time};

/// Smallest unit displayed by an input.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd)]
pub enum DateInputGranularity {
    /// Days only.
    #[default]
    #[doc(alias = "day")]
    Day,
    /// Whole hours.
    #[doc(alias = "hour")]
    Hour,
    /// Hours and minutes.
    #[doc(alias = "minute")]
    Minute,
    /// Hours, minutes and seconds.
    #[doc(alias = "second")]
    Second,
}

/// The displayed clock.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum HourCycle {
    /// Midnight through 23:00.
    #[default]
    H24,
    /// Hours 1 through 12 accompanied by AM or PM.
    H12,
}

/// A complete value held by a segmented input.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum DateInputValue {
    /// Calendar date.
    Date(Date),
    /// Local civil date and clock time.
    DateTime(PrimitiveDateTime),
    /// Clock time without a date.
    Time(Time),
}

impl DateInputValue {
    fn date(self) -> Option<Date> {
        match self {
            Self::Date(date) => Some(date),
            Self::DateTime(date) => Some(date.date()),
            Self::Time(_) => None,
        }
    }

    fn time(self) -> Option<Time> {
        match self {
            Self::Date(_) => None,
            Self::DateTime(date) => Some(date.time()),
            Self::Time(time) => Some(time),
        }
    }

    /// Formats a date, time or date-time in the input's canonical ISO representation.
    #[must_use]
    pub(super) fn iso(self, granularity: DateInputGranularity) -> String {
        let clock = |time: Time| {
            let minute = if granularity >= DateInputGranularity::Minute {
                time.minute()
            } else {
                0
            };
            let mut text = format!("{:02}:{minute:02}", time.hour());
            if granularity == DateInputGranularity::Second {
                text.push_str(&format!(":{:02}", time.second()));
            }
            text
        };
        match self {
            Self::Date(date) => date.to_string(),
            Self::DateTime(value) => format!("{}T{}", value.date(), clock(value.time())),
            Self::Time(time) => clock(time),
        }
    }
}

/// Why a segmented input changed its complete value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DateInputValueChangeReason {
    /// A digit, period or deletion changed a segment.
    #[doc(alias = "input-change")]
    InputChange,
    /// A step or endpoint key changed a segment.
    #[doc(alias = "step-key")]
    StepKey,
    /// A whole value was pasted.
    #[doc(alias = "paste")]
    Paste,
    /// The value was set by the caller.
    #[doc(alias = "imperative")]
    Imperative,
    /// A form requested its default value.
    #[doc(alias = "reset")]
    Reset,
    /// A saved value was restored.
    #[doc(alias = "restore")]
    Restore,
}

/// A change to the complete date or time value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct DateInputChanged {
    /// The new value, or no value while incomplete.
    pub(super) value: Option<DateInputValue>,
    /// The action that changed the value.
    pub(super) reason: DateInputValueChangeReason,
}

/// Validation state of the input.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum DateInputProblem {
    /// Some segments are missing or do not form a valid value.
    Partial,
    /// An empty required input.
    Required,
    /// A value below the minimum.
    Underflow,
    /// A value above the maximum.
    Overflow,
    /// A date excluded by the availability predicate.
    Unavailable,
}

impl DateInputProblem {
    // date-input-parts.ts uses these fallbacks when a detached browser input
    // cannot supply a localized range message.
    pub(super) fn message<const DATE: bool>(
        self,
        min: Option<&str>,
        max: Option<&str>,
    ) -> SharedString {
        match self {
            Self::Partial if DATE => "Enter a valid date.".into(),
            Self::Partial => "Enter a valid time.".into(),
            Self::Required => crate::foundation::forms::Missing::Text.message().into(),
            Self::Underflow => {
                format!("Value must be {} or later.", min.unwrap_or_default()).into()
            }
            Self::Overflow => {
                format!("Value must be {} or earlier.", max.unwrap_or_default()).into()
            }
            Self::Unavailable => "This date isn't available.".into(),
        }
    }
}

/// Predicate that identifies dates which cannot be selected.
pub(super) type UnavailableDate = Rc<dyn Fn(Date) -> bool>;

/// Formatting and validation options shared by the segmented date and time views.
#[derive(Clone, Default)]
pub(super) struct DateInputOptions {
    /// Smallest displayed unit. Defaults to day for dates and minute for times.
    pub(super) granularity: Option<DateInputGranularity>,
    /// Numeric order and separator for the date segments.
    pub(super) format: DateFormat,
    /// Clock used by the time segments.
    pub(super) hour_cycle: HourCycle,
    /// Lower bound. A date-only bound covers the entire day.
    pub(super) min: Option<DateInputValue>,
    /// Upper bound. A date-only bound covers the entire day.
    pub(super) max: Option<DateInputValue>,
    /// Optional predicate for dates which are unavailable.
    pub(super) unavailable: Option<UnavailableDate>,
    /// Prevents focus and edits.
    pub(super) disabled: bool,
    /// Allows focus but prevents edits.
    pub(super) read_only: bool,
    /// Marks an empty value as invalid.
    pub(super) required: bool,
    /// Reverses the Left and Right navigation keys.
    pub(super) rtl: bool,
    pub(super) locale_tag: Option<SharedString>,
}

impl std::fmt::Debug for DateInputOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DateInputOptions")
            .field("granularity", &self.granularity)
            .field("format", &self.format)
            .field("hour_cycle", &self.hour_cycle)
            .field("min", &self.min)
            .field("max", &self.max)
            .field("disabled", &self.disabled)
            .field("read_only", &self.read_only)
            .field("required", &self.required)
            .field("rtl", &self.rtl)
            .finish_non_exhaustive()
    }
}

impl DateInputOptions {
    pub(super) fn from_intl(tag: &str) -> Self {
        let locale = super::locale::lookup(tag);
        Self {
            hour_cycle: locale.cycle(tag),
            locale_tag: Some(tag.into()),
            ..Self::for_locale(tag)
        }
    }

    fn locale(&self) -> Option<&'static super::locale::Locale> {
        self.locale_tag.as_deref().map(super::locale::lookup)
    }

    fn year_offset(&self) -> i32 {
        if self.locale_tag.is_some() {
            0
        } else {
            self.format.year_offset()
        }
    }

    /// Selects a numeric date format and clock for a common BCP 47 language tag.
    #[must_use]
    pub(super) fn for_locale(locale: &str) -> Self {
        let tag = locale.to_ascii_lowercase();
        let format = DateFormat::for_locale(&tag);
        let uses_twelve = matches!(
            tag.as_str(),
            "en" | "en-us" | "en-ca" | "en-au" | "en-nz" | "en-ph" | "en-in" | "ko" | "ar"
        ) || [
            "en-us-", "en-ca-", "en-au-", "en-nz-", "en-ph-", "en-in-", "ko-", "ar-",
        ]
        .iter()
        .any(|prefix| tag.starts_with(prefix));
        let mut hour_cycle = if uses_twelve {
            HourCycle::H12
        } else {
            HourCycle::H24
        };
        if let Some((_, extension)) = tag.split_once("-u-") {
            if extension.contains("hc-h12") || extension.contains("hc-h11") {
                hour_cycle = HourCycle::H12;
            } else if extension.contains("hc-h23") || extension.contains("hc-h24") {
                hour_cycle = HourCycle::H24;
            }
        }
        Self {
            format,
            hour_cycle,
            rtl: matches!(tag.split('-').next(), Some("ar" | "fa" | "he" | "ur")),
            ..Self::default()
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Field {
    Year,
    Month,
    Day,
    Hour,
    Minute,
    Second,
    Period,
}

impl Field {
    const ALL: [Self; 7] = [
        Self::Year,
        Self::Month,
        Self::Day,
        Self::Hour,
        Self::Minute,
        Self::Second,
        Self::Period,
    ];

    pub(super) fn label(self) -> &'static str {
        [
            "Year",
            "Month",
            "Day",
            "Hour",
            "Minute",
            "Second",
            "Day period",
        ][self as usize]
    }

    fn width(self) -> usize {
        if self == Self::Year { 4 } else { 2 }
    }

    fn page(self) -> i32 {
        [5, 3, 7, 3, 15, 15, 1][self as usize]
    }
}

/// Segmented calendar date or local date-time input.
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "date_input")))]
pub(super) type DateInput = SegmentedInput<true>;

/// Segmented clock time input.
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "date_input")))]
pub(super) type TimeInput = SegmentedInput<false>;

#[derive(Debug)]
pub(super) struct Composition {
    pub(super) field: Field,
    pub(super) text: String,
    selection: Range<usize>,
}

type ValueChangeHandler =
    Box<dyn Fn(Option<DateInputValue>, &mut ChangeDetails<DateInputValueChangeReason, InputEvent>)>;

/// Native segmented editor backing [`DateInput`] and [`TimeInput`].
pub(super) struct SegmentedInput<const DATE: bool> {
    label: SharedString,
    pub(super) options: DateInputOptions,
    field_disabled: bool,
    pub(super) layout: Vec<Field>,
    pub(super) fields: [Option<i32>; 7],
    pub(super) buffer: Option<(Field, String)>,
    auto_advanced_to: Option<usize>,
    pub(super) composition: Option<Composition>,
    pub(super) value: Option<DateInputValue>,
    pub(super) initial: Option<DateInputValue>,
    pub(super) controlled: bool,
    pending_partial: Option<[Option<i32>; 7]>,
    on_value_change: Option<ValueChangeHandler>,
    pub(super) event: Option<InputEvent>,
    pub(super) focus: Vec<FocusHandle>,
    pub(super) segment_order: Option<Rc<dyn Fn() -> Vec<SharedString>>>,
}

impl<const DATE: bool> std::fmt::Debug for SegmentedInput<DATE> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SegmentedInput")
            .field("label", &self.label)
            .field("options", &self.options)
            .field("field_disabled", &self.field_disabled)
            .field("layout", &self.layout)
            .field("fields", &self.fields)
            .field("buffer", &self.buffer)
            .field("auto_advanced_to", &self.auto_advanced_to)
            .field("composition", &self.composition)
            .field("value", &self.value)
            .field("initial", &self.initial)
            .field("controlled", &self.controlled)
            .field("pending_partial", &self.pending_partial)
            .field("focus", &self.focus)
            .finish_non_exhaustive()
    }
}

impl<const DATE: bool> EventEmitter<DateInputChanged> for SegmentedInput<DATE> {}

impl<const DATE: bool> Focusable for SegmentedInput<DATE> {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus[0].clone()
    }
}

impl<const DATE: bool> SegmentedInput<DATE> {
    /// Creates a segmented editor. The initial value is normalized to its displayed precision.
    pub(super) fn new(
        label: impl Into<SharedString>,
        initial: Option<DateInputValue>,
        options: DateInputOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut view = Self::detached(options, initial);
        view.label = label.into();
        let disabled = view.options.disabled;
        view.focus = (0..view.layout.len())
            .map(|index| {
                let focus = cx.focus_handle().tab_stop(!disabled);
                Self::bind_segment_blur(index, &focus, window, cx);
                focus
            })
            .collect();
        view
    }

    pub(super) fn detached(options: DateInputOptions, initial: Option<DateInputValue>) -> Self {
        let mut layout = Vec::new();
        if DATE {
            layout.extend(options.format.order().map(|index| Field::ALL[index]));
        }
        let granularity = Self::precision(&options);
        if !DATE || granularity > DateInputGranularity::Day {
            let leading_period = options.format == DateFormat::Korean;
            if leading_period && options.hour_cycle == HourCycle::H12 {
                layout.push(Field::Period);
            }
            layout.push(Field::Hour);
            if granularity >= DateInputGranularity::Minute {
                layout.push(Field::Minute);
            }
            if granularity >= DateInputGranularity::Second {
                layout.push(Field::Second);
            }
            if !leading_period && options.hour_cycle == HourCycle::H12 {
                layout.push(Field::Period);
            }
        }
        if let Some(locale) = options.locale() {
            layout = locale
                .pattern(DATE, granularity, options.hour_cycle)
                .iter()
                .filter_map(|(field, _)| {
                    usize::try_from(*field).ok().map(|index| Field::ALL[index])
                })
                .collect();
        }
        let mut view = Self {
            label: SharedString::default(),
            options,
            field_disabled: false,
            layout,
            fields: [None; 7],
            buffer: None,
            auto_advanced_to: None,
            composition: None,
            value: None,
            initial: None,
            controlled: false,
            pending_partial: None,
            on_value_change: None,
            event: None,
            focus: Vec::new(),
            segment_order: None,
        };
        view.load(initial);
        view.value = view.complete();
        view.initial = view.value;
        view
    }

    pub(super) fn precision(options: &DateInputOptions) -> DateInputGranularity {
        match (DATE, options.granularity) {
            (false, None | Some(DateInputGranularity::Day)) => DateInputGranularity::Minute,
            (_, precision) => precision.unwrap_or_default(),
        }
    }

    /// Returns the last complete value, or no value if the committed fields are incomplete.
    #[must_use]
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "date_input")))]
    pub(super) fn value(&self) -> Option<DateInputValue> {
        self.value
    }

    /// Returns the value suitable for storage or submission.
    #[must_use]
    pub(super) fn iso_value(&self) -> Option<String> {
        self.value
            .map(|value| value.iso(Self::precision(&self.options)))
    }

    /// Validates the value and the current segment draft.
    #[must_use]
    pub(super) fn problem(&self) -> Option<DateInputProblem> {
        let Some(value) = self.complete() else {
            return if self
                .layout
                .iter()
                .any(|field| self.fields[*field as usize].is_some())
                || self.buffer.is_some()
            {
                Some(DateInputProblem::Partial)
            } else if self.options.required {
                Some(DateInputProblem::Required)
            } else {
                None
            };
        };
        self.value_problem(value)
    }

    fn value_problem(&self, value: DateInputValue) -> Option<DateInputProblem> {
        let compare = |bound: DateInputValue| match (value.date(), bound.date()) {
            (Some(a), Some(b)) if a != b => Some(a.cmp(&b)),
            (Some(_), Some(_)) | (None, None) => {
                value.time().zip(bound.time()).map(|(a, b)| a.cmp(&b))
            }
            _ => None,
        };
        if self
            .options
            .min
            .and_then(compare)
            .is_some_and(|order| order.is_lt())
        {
            Some(DateInputProblem::Underflow)
        } else if self
            .options
            .max
            .and_then(compare)
            .is_some_and(|order| order.is_gt())
        {
            Some(DateInputProblem::Overflow)
        } else if value
            .date()
            .zip(self.options.unavailable.as_ref())
            .is_some_and(|(date, unavailable)| unavailable(date))
        {
            Some(DateInputProblem::Unavailable)
        } else {
            None
        }
    }

    /// Installs a synchronous callback for value proposals.
    pub(super) fn on_value_change(
        &mut self,
        handler: impl Fn(
            Option<DateInputValue>,
            &mut ChangeDetails<DateInputValueChangeReason, InputEvent>,
        ) + 'static,
    ) {
        self.on_value_change = Some(Box::new(handler));
    }

    /// Installs the owner's value without proposing a change.
    pub(super) fn set_controlled_value(
        &mut self,
        value: Option<DateInputValue>,
        cx: &mut Context<Self>,
    ) {
        let mut fields = self.fields_for(value);
        let normalized = self.complete_with(&fields);
        if self.controlled && self.value == normalized {
            return;
        }
        if let Some(partial) = self.pending_partial.take()
            && value.is_none()
        {
            fields = partial;
        }
        self.controlled = true;
        self.load_fields(fields);
        self.value = normalized;
        cx.notify();
    }

    /// Releases ownership so that subsequent accepted proposals change the value.
    pub(super) fn release_controlled_value(&mut self) {
        self.controlled = false;
        self.pending_partial = None;
    }

    /// Replaces or clears the segmented value.
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "date_input")))]
    pub(super) fn set_value(&mut self, value: Option<DateInputValue>, cx: &mut Context<Self>) {
        self.try_set_value(value, cx);
    }

    /// Requests a value, returning false if it cannot be displayed or was vetoed.
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "date_input")))]
    pub(super) fn try_set_value(
        &mut self,
        value: Option<DateInputValue>,
        cx: &mut Context<Self>,
    ) -> bool {
        self.replace_value(value, DateInputValueChangeReason::Imperative, false, cx)
            .is_ok()
    }

    /// Parses and proposes a whole ISO or configured numeric date or clock.
    pub(super) fn paste(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        self.editable()
            && self.parse(text).is_some_and(|value| {
                self.replace_value(Some(value), DateInputValueChangeReason::Paste, false, cx)
                    .is_ok()
            })
    }

    pub(super) fn replace_value(
        &mut self,
        value: Option<DateInputValue>,
        reason: DateInputValueChangeReason,
        validate: bool,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let fields = self.fields;
        let buffer = self.buffer.take();
        let composition = self.composition.take();
        let advanced = self.auto_advanced_to;
        self.load(value);
        let next = self.complete();
        if value.is_some() && next.is_none()
            || validate && next.is_some_and(|value| self.value_problem(value).is_some())
        {
            self.fields = fields;
            self.buffer = buffer;
            self.composition = composition;
            self.auto_advanced_to = advanced;
            return Err("Value does not satisfy this input's constraints".into());
        }
        self.publish(reason, cx)
            .then_some(())
            .ok_or_else(|| "Date or time change was canceled".into())
    }

    pub(super) fn parse(&self, text: &str) -> Option<DateInputValue> {
        let text = text.trim();
        if let Some(locale) = self.options.locale_tag.as_deref() {
            return Self::parse_iso(text).or_else(|| {
                if !DATE {
                    return None;
                }
                crate::date::parse_date(text, Some(locale), Default::default())
                    .and_then(|date| Self::parse_iso(&date))
            });
        }
        if DATE {
            if let Some((date, clock)) = text.split_once('T').or_else(|| text.split_once(' ')) {
                parse_iso_date(date)
                    .zip(parse_clock(clock))
                    .map(|(date, clock)| DateInputValue::DateTime(date.with_time(clock)))
            } else {
                None
            }
            .or_else(|| {
                parse_date_with_reference(text, self.options.format, Some(today().year()))
                    .map(DateInputValue::Date)
            })
        } else {
            parse_clock(text).map(DateInputValue::Time)
        }
    }

    pub(super) fn disabled(&self) -> bool {
        self.field_disabled || self.options.disabled
    }

    pub(super) fn editable(&self) -> bool {
        !self.disabled() && !self.options.read_only
    }

    fn load(&mut self, value: Option<DateInputValue>) {
        self.load_fields(self.fields_for(value));
    }

    fn load_fields(&mut self, fields: [Option<i32>; 7]) {
        self.fields = fields;
        self.auto_advanced_to = None;
        self.buffer = None;
        self.composition = None;
    }

    fn fields_for(&self, value: Option<DateInputValue>) -> [Option<i32>; 7] {
        let mut fields = [None; 7];
        let Some(value) = value else { return fields };
        if DATE {
            let Some(date) = value
                .date()
                .filter(|date| (1..=9999).contains(&date.year()))
            else {
                return fields;
            };
            fields[..3].copy_from_slice(&[
                Some(date.year() + self.options.year_offset()),
                Some(i32::from(u8::from(date.month()))),
                Some(i32::from(date.day())),
            ]);
        } else if value.date().is_some() {
            return fields;
        }
        if self.layout.contains(&Field::Hour) {
            let time = value.time().unwrap_or(Time::MIDNIGHT);
            let hour = i32::from(time.hour());
            let hours = if self.options.hour_cycle == HourCycle::H12 {
                (hour + 11) % 12 + 1
            } else {
                hour
            };
            fields[3..].copy_from_slice(&[
                Some(hours),
                Some(i32::from(time.minute())),
                Some(i32::from(time.second())),
                Some(hour / 12),
            ]);
        }
        fields
    }

    fn complete(&self) -> Option<DateInputValue> {
        self.complete_with(&self.fields)
    }

    fn complete_with(&self, fields: &[Option<i32>; 7]) -> Option<DateInputValue> {
        let get = |field: Field| fields[field as usize];
        if self.layout.iter().any(|field| get(*field).is_none()) {
            return None;
        }
        let date = if DATE {
            Some(civil_date(
                get(Field::Year)? - self.options.year_offset(),
                get(Field::Month)? as u8,
                get(Field::Day)? as u8,
            )?)
        } else {
            None
        };
        if DATE && !self.layout.contains(&Field::Hour) {
            return date.map(DateInputValue::Date);
        }
        let hour = get(Field::Hour)?;
        let hour = if self.options.hour_cycle == HourCycle::H12 {
            hour % 12 + get(Field::Period)? * 12
        } else {
            hour
        };
        let granularity = Self::precision(&self.options);
        let minute = if granularity >= DateInputGranularity::Minute {
            get(Field::Minute)?
        } else {
            0
        };
        let second = if granularity == DateInputGranularity::Second {
            get(Field::Second)?
        } else {
            0
        };
        let time = Time::from_hms(hour as u8, minute as u8, second as u8).ok()?;
        Some(match date {
            Some(date) => DateInputValue::DateTime(date.with_time(time)),
            None => DateInputValue::Time(time),
        })
    }

    pub(super) fn limits(&self, field: Field) -> (i32, i32) {
        match field {
            Field::Year => (1, 9999),
            Field::Month => (1, 12),
            Field::Day => {
                let max = self.fields[Field::Month as usize]
                    .and_then(|month| Month::try_from(month as u8).ok())
                    .map_or(31, |month| {
                        crate::date::days_in_month(
                            self.fields[Field::Year as usize]
                                .map_or(2000, |year| year - self.options.year_offset()),
                            u8::from(month).into(),
                        )
                    });
                (1, max)
            }
            Field::Hour if self.options.hour_cycle == HourCycle::H12 => (1, 12),
            Field::Hour => (0, 23),
            Field::Period => (0, 1),
            _ => (0, 59),
        }
    }

    fn clamp_day(&mut self) {
        let (_, max) = self.limits(Field::Day);
        if let Some(day) = &mut self.fields[Field::Day as usize] {
            *day = (*day).min(max);
        }
    }

    fn publish(&mut self, reason: DateInputValueChangeReason, cx: &mut Context<Self>) -> bool {
        let value = self.complete();
        let mut canceled = false;
        self.pending_partial = None;
        if self.value != value {
            if let Some(handler) = &self.on_value_change {
                use DateInputValueChangeReason::*;
                let interaction = match reason {
                    InputChange => ChangeReason::InputChange,
                    StepKey => ChangeReason::StepKey,
                    Paste => ChangeReason::Paste,
                    Imperative => ChangeReason::Imperative,
                    Reset => ChangeReason::Reset,
                    Restore => ChangeReason::Restore,
                };
                let source = self
                    .event
                    .as_ref()
                    .map(InputEvent::source)
                    .or(match reason {
                        InputChange | StepKey => Some(ChangeSource::Keyboard),
                        Paste => Cause::current().source,
                        _ => None,
                    });
                canceled = dispatch(
                    &value,
                    EventDetails {
                        reason,
                        event: self.event.clone(),
                        source: interaction.source(source, Cause::current()),
                    },
                    |value, details| handler(*value, details),
                );
            }
            if canceled || self.controlled {
                if !canceled && value.is_none() && reason == DateInputValueChangeReason::InputChange
                {
                    self.pending_partial = Some(self.fields);
                }
                self.load(self.value);
            } else {
                self.value = value;
                if !matches!(
                    reason,
                    DateInputValueChangeReason::Reset | DateInputValueChangeReason::Restore
                ) {
                    cx.emit(DateInputChanged { value, reason });
                }
            }
        }
        cx.notify();
        !canceled
    }

    pub(super) fn flush(&mut self, cx: &mut Context<Self>) {
        if self.buffer.take().is_some() {
            self.clamp_day();
            self.publish(DateInputValueChangeReason::InputChange, cx);
        }
    }

    fn digit(&mut self, field: Field, digit: char, cx: &mut Context<Self>) -> bool {
        let (min, max) = self.limits(field);
        let mut text = self
            .buffer
            .take()
            .filter(|(key, _)| *key == field)
            .map_or_else(String::new, |(_, text)| text);
        text.push(digit);
        let mut value = text.parse::<i32>().unwrap_or(max + 1);
        if text.len() > field.width() || value > max {
            text = digit.to_string();
            value = digit.to_digit(10).unwrap_or_default() as i32;
        }
        let done = text.len() >= field.width() || value * 10 > max;
        self.fields[field as usize] = (min..=max).contains(&value).then_some(value);
        if done || field != Field::Year {
            self.clamp_day();
        }
        if done {
            self.publish(DateInputValueChangeReason::InputChange, cx);
        } else {
            self.buffer = Some((field, text));
            cx.notify();
        }
        done
    }

    fn move_focus(
        &self,
        index: usize,
        delta: isize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<usize> {
        let target = if let Some(order) = &self.segment_order {
            let mounted: Vec<_> = order()
                .iter()
                .filter_map(|key| {
                    self.layout
                        .iter()
                        .position(|field| super::field_key(*field) == key.as_str())
                })
                .collect();
            *mounted.get(
                mounted
                    .iter()
                    .position(|at| *at == index)?
                    .checked_add_signed(delta)?,
            )?
        } else {
            index.checked_add_signed(delta)?
        };
        self.focus.get(target)?.focus(window, cx);
        Some(target)
    }

    pub(super) fn key(
        &mut self,
        index: usize,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let stroke = &event.keystroke;
        let field = self.layout[index];
        let key = stroke.key.as_str();
        if self
            .composition
            .as_ref()
            .is_some_and(|mark| mark.field == field)
        {
            if key == "escape" {
                self.composition = None;
                cx.notify();
                window.prevent_default();
                cx.stop_propagation();
            }
            return;
        }
        if self.disabled() || stroke.modifiers.alt {
            return;
        }
        if stroke.modifiers.control || stroke.modifiers.platform {
            if key != "v" || !self.editable() {
                return;
            }
            if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                Cause {
                    source: Some(ChangeSource::Keyboard),
                    ..Cause::current()
                }
                .run(|| self.paste(&text, cx));
            }
        } else {
            if matches!(
                key,
                "left"
                    | "right"
                    | "enter"
                    | "up"
                    | "down"
                    | "pageup"
                    | "pagedown"
                    | "home"
                    | "end"
                    | "backspace"
                    | "delete"
            ) {
                self.auto_advanced_to = None;
            }
            match key {
                "left" | "right" => {
                    self.flush(cx);
                    let delta = if (key == "right") != self.options.rtl {
                        1
                    } else {
                        -1
                    };
                    self.move_focus(index, delta, window, cx);
                }
                "enter" => {
                    self.flush(cx);
                    return;
                }
                _ if !self.editable() => return,
                "up" | "down" | "pageup" | "pagedown" | "home" | "end" => {
                    let (min, max) = self.limits(field);
                    let delta = match key {
                        "pageup" => field.page(),
                        "pagedown" => -field.page(),
                        "up" => 1,
                        _ => -1,
                    };
                    let value = match key {
                        "home" => min,
                        "end" => max,
                        _ => match self.fields[field as usize] {
                            Some(value) => min + (value - min + delta).rem_euclid(max - min + 1),
                            None => match field {
                                Field::Year => today().year() + self.options.year_offset(),
                                Field::Month => i32::from(u8::from(today().month())),
                                Field::Day => i32::from(today().day()).min(max),
                                _ if delta > 0 => min,
                                _ => max,
                            },
                        },
                    };
                    self.fields[field as usize] = Some(value);
                    self.buffer = None;
                    self.clamp_day();
                    self.publish(DateInputValueChangeReason::StepKey, cx);
                }
                "backspace" | "delete" => {
                    self.remove_digit(index, key == "backspace", window, cx);
                }
                _ => {
                    let chars = stroke.key_char.as_deref().unwrap_or(if key == "space" {
                        " "
                    } else {
                        key
                    });
                    if chars.chars().count() != 1 || !self.insert_text(index, chars, window, cx) {
                        return;
                    }
                }
            }
        }
        window.notify_text_input_changed(&self.focus[index]);
        window.prevent_default();
        cx.stop_propagation();
    }

    fn remove_digit(
        &mut self,
        index: usize,
        backward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.auto_advanced_to = None;
        let field = self.layout[index];
        if let Some((_, text)) = self
            .buffer
            .as_mut()
            .filter(|(key, text)| *key == field && text.len() > 1 && backward)
        {
            text.pop();
            let value = number(text);
            let (min, max) = self.limits(field);
            self.fields[field as usize] = value.filter(|value| (min..=max).contains(value));
            cx.notify();
        } else if self.fields[field as usize].take().is_some() || self.buffer.is_some() {
            self.buffer = None;
            self.publish(DateInputValueChangeReason::InputChange, cx);
        } else if backward {
            self.move_focus(index, -1, window, cx);
        }
    }

    fn insert_text(
        &mut self,
        mut index: usize,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let mut handled = false;
        for character in text.chars() {
            let character = match character {
                'Ａ' | 'ａ' => 'a',
                'Ｐ' | 'ｐ' => 'p',
                other => other,
            };
            let field = self.layout[index];
            let advanced = self.auto_advanced_to.take() == Some(index);
            let move_next = if let Some(period) = self.period_key(character) {
                self.fields[Field::Period as usize] = Some(period);
                self.buffer = None;
                self.clamp_day();
                self.publish(DateInputValueChangeReason::InputChange, cx);
                field == Field::Period
            } else if field != Field::Period
                && let Some(digit) = digit_character(character)
            {
                self.digit(field, digit, cx)
            } else if (character.is_whitespace()
                || matches!(
                    character,
                    '/' | '.' | '-' | '–' | ':' | ',' | '年' | '月' | '日' | '년' | '월' | '일'
                ))
                && (advanced
                    || self.fields[field as usize].is_some()
                    || self.buffer.as_ref().is_some_and(|(key, _)| *key == field))
            {
                if !advanced {
                    self.flush(cx);
                }
                !advanced
            } else {
                continue;
            };
            handled = true;
            if move_next {
                let Some(target) = self.move_focus(index, 1, window, cx) else {
                    break;
                };
                index = target;
                self.auto_advanced_to = digit_character(character).map(|_| index);
            }
        }
        handled
    }

    fn focused_segment(&self, window: &Window) -> Option<usize> {
        self.focus.iter().position(|focus| focus.is_focused(window))
    }

    fn native_text(&self, field: Field) -> String {
        self.composition
            .as_ref()
            .filter(|mark| mark.field == field)
            .map(|mark| mark.text.clone())
            .or_else(|| self.segment_text(field))
            .unwrap_or_default()
    }

    fn period_key(&self, character: char) -> Option<i32> {
        if !self.layout.contains(&Field::Period) {
            return None;
        }
        if let Some(locale) = self.options.locale() {
            let prefix = character.to_lowercase().collect::<String>();
            let names = [
                locale.period(0).to_lowercase(),
                locale.period(1).to_lowercase(),
            ];
            let shared = names.iter().all(|name| name.starts_with(&prefix));
            return names
                .iter()
                .zip(["am", "pm"])
                .position(|(name, english)| {
                    (!shared && name.starts_with(&prefix)) || english.starts_with(&prefix)
                })
                .map(|index| i32::from(index == 1));
        }
        match character.to_ascii_lowercase() {
            'a' => Some(0),
            'p' => Some(1),
            // Both Korean labels start with 오, so the English initials disambiguate.
            _ => None,
        }
    }

    pub(super) fn segment_text(&self, field: Field) -> Option<String> {
        if let Some((key, text)) = &self.buffer
            && *key == field
        {
            return Some(text.clone());
        }
        self.fields[field as usize].map(|number| {
            if field == Field::Period {
                if let Some(locale) = self.options.locale() {
                    return locale.period(number as usize).into();
                }
                let labels = if self.options.format == DateFormat::Korean {
                    ["오전", "오후"]
                } else {
                    ["AM", "PM"]
                };
                labels[number as usize].into()
            } else {
                format!("{number:0width$}", width = field.width())
            }
        })
    }
}

fn utf16_slice(text: &str, range: Range<usize>) -> (Range<usize>, Range<usize>) {
    fn boundary(text: &str, target: usize, round_up: bool) -> (usize, usize) {
        let mut offset = 0;
        for (index, character) in text.char_indices() {
            let next = offset + character.len_utf16();
            if target <= offset || (!round_up && target < next) {
                return (index, offset);
            }
            offset = next;
        }
        (text.len(), offset)
    }

    let (start, start_utf16) = boundary(text, range.start, false);
    let (end, end_utf16) = boundary(text, range.end.max(range.start), !range.is_empty());
    (start..end, start_utf16..end_utf16)
}

impl<const DATE: bool> EntityInputHandler for SegmentedInput<DATE> {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        window: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let text = self.native_text(self.layout[self.focused_segment(window)?]);
        let (bytes, utf16) = utf16_slice(&text, range);
        *adjusted = Some(utf16);
        Some(text[bytes].into())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        window: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let field = self.layout[self.focused_segment(window)?];
        let range = if let Some(mark) = self.composition.as_ref().filter(|mark| mark.field == field)
        {
            mark.selection.clone()
        } else {
            let end = self.native_text(field).encode_utf16().count();
            let buffered = self.buffer.as_ref().is_some_and(|(key, _)| *key == field);
            if buffered { end..end } else { 0..end }
        };
        Some(UTF16Selection {
            range,
            reversed: false,
        })
    }

    fn marked_text_range(
        &self,
        window: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        let field = self.layout[self.focused_segment(window)?];
        let mark = self
            .composition
            .as_ref()
            .filter(|mark| mark.field == field)?;
        Some(0..mark.text.encode_utf16().count())
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(mark) = self.composition.take() {
            if let Some(index) = self.focused_segment(window)
                && self.layout[index] == mark.field
            {
                self.insert_text(index, &mark.text, window, cx);
            }
            cx.notify();
        }
    }

    fn paste(&mut self, item: ClipboardItem, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = item.text() {
            self.paste(&text, cx);
        }
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self.focused_segment(window).filter(|_| self.editable()) else {
            return;
        };
        let field = self.layout[index];
        if matches!(text, "\n" | "\r" | "\r\n") {
            self.unmark_text(window, cx);
            self.flush(cx);
        } else if let Some(mark) = self.composition.take().filter(|mark| mark.field == field) {
            let mut committed = mark.text;
            let bytes = range.map_or(0..committed.len(), |range| utf16_slice(&committed, range).0);
            committed.replace_range(bytes, text);
            self.insert_text(index, &committed, window, cx);
            cx.notify();
        } else if let Some(range) = range {
            let mut edited = self.native_text(field);
            let bytes = utf16_slice(&edited, range).0;
            let buffered = self.buffer.as_ref().is_some_and(|(key, _)| *key == field);
            if text.is_empty() && bytes == (0..edited.len()) {
                self.remove_digit(index, edited.is_empty(), window, cx);
            } else if text.is_empty() && buffered && bytes.end == edited.len() && bytes.len() == 1 {
                self.remove_digit(index, true, window, cx);
            } else if buffered && bytes == (edited.len()..edited.len()) {
                self.insert_text(index, text, window, cx);
            } else if !bytes.is_empty() || !text.is_empty() {
                edited.replace_range(bytes, text);
                self.buffer = None;
                self.insert_text(index, &edited, window, cx);
            }
        } else if text.is_empty() {
            self.remove_digit(index, true, window, cx);
        } else {
            self.insert_text(index, text, window, cx);
        }
        window.notify_text_input_changed(&self.focus[index]);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selection: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self.focused_segment(window).filter(|_| self.editable()) else {
            return;
        };
        let field = self.layout[index];
        let previous = self.composition.take().filter(|mark| mark.field == field);
        let (marked, offset) = if let (Some(mut mark), Some(range)) = (previous, range) {
            let (bytes, utf16) = utf16_slice(&mark.text, range);
            mark.text.replace_range(bytes, text);
            (mark.text, utf16.start)
        } else {
            (text.to_owned(), 0)
        };
        if !marked.is_empty() {
            let end = text.encode_utf16().count();
            let selection = utf16_slice(text, selection.unwrap_or(end..end)).1;
            self.composition = Some(Composition {
                field,
                text: marked,
                selection: offset + selection.start..offset + selection.end,
            });
        }
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(bounds)
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }

    fn text_length_utf16(&mut self, window: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        let field = self.layout[self.focused_segment(window)?];
        Some(self.native_text(field).encode_utf16().count())
    }
}

#[cfg(test)]
impl<const DATE: bool> FormControl for SegmentedInput<DATE> {
    fn set_field_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.field_disabled != disabled {
            if disabled {
                self.flush(cx);
            }
            self.field_disabled = disabled;
            let enabled = !self.disabled();
            for focus in &mut self.focus {
                *focus = focus.clone().tab_stop(enabled);
            }
            if disabled {
                self.composition = None;
            }
            cx.notify();
        }
    }

    fn on_label_press(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.disabled() {
            self.focus[0].focus(window, cx);
        }
    }

    fn form_values(&self) -> Vec<FormValue> {
        if self.disabled() {
            vec![]
        } else {
            vec![FormValue::Text(self.iso_value().unwrap_or_default().into())]
        }
    }

    fn violations(&self) -> Vec<Violation> {
        if !self.editable() {
            return vec![];
        }
        let Some(problem) = self.problem() else {
            return Vec::new();
        };
        let code = match problem {
            DateInputProblem::Partial => "badInput",
            DateInputProblem::Required => "valueMissing",
            DateInputProblem::Underflow => "rangeUnderflow",
            DateInputProblem::Overflow => "rangeOverflow",
            DateInputProblem::Unavailable => "customError",
        };
        let precision = Self::precision(&self.options);
        let min = self.options.min.map(|value| value.iso(precision));
        let max = self.options.max.map(|value| value.iso(precision));
        vec![Violation::new(
            code,
            problem.message::<DATE>(min.as_deref(), max.as_deref()),
        )]
    }

    fn on_submit(&mut self, cx: &mut Context<Self>) {
        self.flush(cx);
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        if !self.controlled || self.initial.is_some() {
            let _ = self.replace_value(self.initial, DateInputValueChangeReason::Reset, false, cx);
        }
    }
}

impl<const DATE: bool> Control for SegmentedInput<DATE> {
    fn name(&self) -> (&str, &str) {
        (if DATE { "date-input" } else { "time-input" }, &self.label)
    }

    fn inspect(&self) -> State {
        let mut state = State {
            value: json!(self.iso_value()),
            editing: self.buffer.is_some() || self.composition.is_some(),
            ..State::default()
        };
        if self.editable() {
            state.actions.extend(["setValue", "clear"]);
        }
        state
            .properties
            .insert("disabled".into(), json!(self.disabled()));
        state
            .properties
            .insert("readOnly".into(), json!(self.options.read_only));
        state
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if !self.editable() {
            return Err("This input is read-only or disabled".into());
        }
        let value = match (action, args) {
            ("clear", []) | ("setValue", [Value::Null]) => None,
            ("setValue", [Value::String(text)]) => Some(
                self.parse(text)
                    .ok_or("Expected a date or time matching this input")?,
            ),
            _ => return Err("Invalid date or time input action".into()),
        };
        Cause {
            source: Some(ChangeSource::Agent),
            ..Cause::current()
        }
        .run(|| self.replace_value(value, DateInputValueChangeReason::Imperative, true, cx))
    }

    fn restore(&mut self, value: &Value, cx: &mut Context<Self>) -> Result<(), String> {
        if !self.editable() || self.buffer.is_some() || self.composition.is_some() {
            return Err("Date or time input is not ready to restore a saved value".into());
        }
        let value = match value {
            Value::Null => None,
            Value::String(text) => Some(
                self.parse(text)
                    .ok_or("Expected a saved date or time matching this input")?,
            ),
            _ => return Err("Expected a saved date or time matching this input".into()),
        };
        self.replace_value(value, DateInputValueChangeReason::Restore, false, cx)
    }
}

fn parse_clock(text: &str) -> Option<Time> {
    let text: String = text
        .trim()
        .chars()
        .map(|character| digit_character(character).unwrap_or(character.to_ascii_lowercase()))
        .collect();
    let (clock, period) = if let Some(clock) = text.strip_suffix("am") {
        (clock.trim(), Some(0))
    } else if let Some(clock) = text.strip_suffix("pm") {
        (clock.trim(), Some(12))
    } else {
        (text.as_str(), None)
    };
    let mut parts = clock.split(':');
    let mut hour: u8 = number(parts.next()?)?;
    let minute = parts.next().map_or(Some(0), number)?;
    let second = parts.next().map_or(Some(0), |part| {
        if let Some((seconds, fraction)) = part.split_once('.') {
            if fraction.is_empty() || !fraction.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            number(seconds)
        } else {
            number(part)
        }
    })?;
    if parts.next().is_some() {
        return None;
    }
    if let Some(offset) = period {
        if !(1..=12).contains(&hour) {
            return None;
        }
        hour = hour % 12 + offset;
    }
    Time::from_hms(hour, minute, second).ok()
}

impl<const DATE: bool> SegmentedInput<DATE> {
    pub(super) fn parse_iso(text: &str) -> Option<DateInputValue> {
        fn iso_clock(text: &str) -> Option<Time> {
            fn component(text: &str) -> Option<u8> {
                (text.len() == 2 && text.bytes().all(|byte| byte.is_ascii_digit()))
                    .then(|| text.parse().ok())
                    .flatten()
            }
            let mut parts = text.split(':');
            let hour = component(parts.next()?)?;
            let minute = component(parts.next()?)?;
            let second = match parts.next() {
                None => 0,
                Some(seconds) => {
                    let (whole, fraction) = seconds.split_once('.').unwrap_or((seconds, ""));
                    if seconds.contains('.')
                        && (fraction.is_empty()
                            || !fraction.bytes().all(|byte| byte.is_ascii_digit()))
                    {
                        return None;
                    }
                    component(whole)?
                }
            };
            if parts.next().is_some() {
                return None;
            }
            Time::from_hms(hour, minute, second).ok()
        }

        fn iso_day(text: &str) -> Option<Date> {
            if text.len() != 10
                || text.as_bytes()[4] != b'-'
                || text.as_bytes()[7] != b'-'
                || !text
                    .bytes()
                    .enumerate()
                    .all(|(index, byte)| index == 4 || index == 7 || byte.is_ascii_digit())
            {
                return None;
            }
            parse_iso_date(text)
        }

        if !DATE {
            return iso_clock(text).map(DateInputValue::Time);
        }
        match text.split_once('T') {
            Some((date, clock)) => iso_day(date)
                .zip(iso_clock(clock))
                .map(|(date, time)| DateInputValue::DateTime(date.with_time(time))),
            None => iso_day(text).map(DateInputValue::Date),
        }
    }

    pub(super) fn projection(&self) -> super::DateInputState {
        use super::{DateInputSegmentData, DateInputSegmentType, DateInputState, field_key};
        let mut segments = Vec::new();
        let mut literals = 0;
        let field_data = |field: Field| {
            let (min, max) = self.limits(field);
            let visible = self
                .composition
                .as_ref()
                .filter(|mark| mark.field == field)
                .map(|mark| mark.text.clone())
                .or_else(|| self.segment_text(field));
            let value = self.fields[field as usize];
            DateInputSegmentData {
                key: field_key(field).into(),
                r#type: field.into(),
                empty: value.is_none() && visible.as_ref().is_none_or(String::is_empty),
                text: visible.unwrap_or_default().into(),
                label: self
                    .options
                    .locale()
                    .map_or_else(|| field.label(), |locale| locale.label(field as usize))
                    .into(),
                value,
                min: Some(min),
                max: Some(max),
                editable: true,
            }
        };
        if let Some(locale) = self.options.locale() {
            for (field, literal) in locale.pattern(
                DATE,
                Self::precision(&self.options),
                self.options.hour_cycle,
            ) {
                match literal {
                    Some(text) => {
                        segments.push(DateInputSegmentData {
                            key: format!("literal-{literals}").into(),
                            text: text.clone().into(),
                            r#type: DateInputSegmentType::Literal,
                            min: Some(0),
                            max: Some(0),
                            ..Default::default()
                        });
                        literals += 1;
                    }
                    None => segments.push(field_data(Field::ALL[*field as usize])),
                }
            }
        } else {
            segments.extend(self.layout.iter().map(|field| field_data(*field)));
        }
        DateInputState {
            value: self.iso_value().map(Into::into),
            segments,
            disabled: self.disabled(),
            read_only: self.options.read_only,
            invalid: self
                .value
                .is_some_and(|value| self.value_problem(value).is_some()),
        }
    }

    pub(super) fn focus_segment(
        &mut self,
        index: usize,
        focus: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.focus[index] == *focus {
            return;
        }
        self.focus[index] = focus.clone();
        Self::bind_segment_blur(index, focus, window, cx);
    }

    fn bind_segment_blur(
        index: usize,
        focus: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.on_blur(focus, window, move |this, _, cx| {
            if this.auto_advanced_to == Some(index) {
                this.auto_advanced_to = None;
            }
            let field = this.layout[index];
            if this
                .composition
                .as_ref()
                .is_some_and(|mark| mark.field == field)
            {
                this.composition = None;
                cx.notify();
            }
            if this.buffer.as_ref().is_some_and(|(key, _)| *key == field) {
                this.flush(cx);
            }
        })
        .detach();
    }
}

impl<const DATE: bool> SegmentedInput<DATE> {
    pub(super) fn carry_compatible_draft_from(&mut self, previous: &Self) {
        let precision = Self::precision(&self.options);
        if precision == Self::precision(&previous.options)
            && (precision == DateInputGranularity::Day
                || self.options.hour_cycle == previous.options.hour_cycle)
        {
            self.fields = previous.fields;
            self.buffer.clone_from(&previous.buffer);
            self.controlled = previous.controlled;
            self.pending_partial = previous.pending_partial;
        }
    }

    pub(super) fn initialize(
        &mut self,
        initial: Option<DateInputValue>,
        value: Option<DateInputValue>,
    ) {
        self.load(value);
        self.value = self.complete();
        self.initial = initial;
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "date_input")))]
impl<const DATE: bool> Render for SegmentedInput<DATE> {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("segmented-date-time")
            .role(Role::Group)
            .aria_label(self.label.clone())
            .aria_description(match self.problem() {
                Some(DateInputProblem::Partial) => "Incomplete date or time",
                Some(DateInputProblem::Required) => "Required",
                Some(DateInputProblem::Underflow) => "Before minimum",
                Some(DateInputProblem::Overflow) => "After maximum",
                Some(DateInputProblem::Unavailable) => "Unavailable date",
                None => "",
            })
            .flex()
            .items_center()
            .when(self.options.rtl, |row| row.flex_row_reverse())
            .gap(px(2.))
            .children(self.layout.iter().enumerate().map(|(index, &field)| {
                let previous = index.checked_sub(1).map(|index| self.layout[index]);
                let separator = match (previous, field) {
                    (None, _) => String::new(),
                    (_, Field::Year | Field::Month | Field::Day) => self.options.format.literal(),
                    (Some(Field::Year | Field::Month | Field::Day), _)
                        if self.options.format == DateFormat::MonthDayYear =>
                    {
                        ", ".into()
                    }
                    (_, Field::Hour | Field::Period) => " ".into(),
                    _ => ":".into(),
                };
                let mark = self.composition.as_ref().filter(|mark| mark.field == field);
                let text = mark
                    .map(|mark| mark.text.clone())
                    .or_else(|| self.segment_text(field));
                let (min, max) = self.limits(field);
                let mut segment = div()
                    .id(("date-segment", index))
                    .role(Role::SpinButton)
                    .aria_label(field.label())
                    .aria_value(text.clone().unwrap_or_default())
                    .aria_min_numeric_value(f64::from(min))
                    .aria_max_numeric_value(f64::from(max))
                    .aria_numeric_value_step(1.)
                    .relative()
                    .when(mark.is_some(), |segment| segment.underline())
                    .child(text.unwrap_or_else(|| {
                        match field {
                            Field::Year | Field::Month | Field::Day => {
                                self.options.format.date_field_hints()[field as usize]
                            }
                            Field::Hour => "hh",
                            Field::Minute => "mm",
                            Field::Second => "ss",
                            Field::Period => "––",
                        }
                        .into()
                    }));
                if let Some(value) = self.fields[field as usize] {
                    segment = segment.aria_numeric_value(f64::from(value));
                }
                if !self.disabled() {
                    let focus = self.focus[index].clone();
                    if self.editable() {
                        let entity = cx.entity();
                        let input_focus = focus.clone();
                        segment = segment.child(
                            canvas(
                                |_, _, _| (),
                                move |bounds, (), window, cx| {
                                    window.handle_input(
                                        &input_focus,
                                        ElementInputHandler::new(bounds, entity),
                                        cx,
                                    );
                                },
                            )
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full(),
                        );
                    }
                    segment = segment
                        .track_focus(&focus)
                        .tab_stop(true)
                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                            focus.focus(window, cx)
                        })
                        .on_key_down(cx.listener(move |this, event, window, cx| {
                            this.key(index, event, window, cx)
                        }));
                }
                let trailing_dot = self.options.format == DateFormat::Korean && field == Field::Day;
                div()
                    .flex()
                    .items_center()
                    .when(self.options.rtl, |row| row.flex_row_reverse())
                    .child(separator)
                    .child(segment_accessibility(
                        segment,
                        self.disabled(),
                        self.options.read_only,
                    ))
                    .when(trailing_dot, |row| row.child("."))
            }))
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "date_input")))]
fn segment_accessibility(
    segment: gpui::Stateful<gpui::Div>,
    disabled: bool,
    read_only: bool,
) -> gpui::Stateful<gpui::Div> {
    segment.a11y_synthetic_children(move |tree| {
        let node = tree.parent_node();
        if disabled {
            node.set_disabled();
        }
        if read_only {
            node.set_read_only();
        }
        if disabled || read_only {
            node.remove_action(gpui::accesskit::Action::Click);
        }
    })
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "date_input")))]
mod tests {
    use super::*;
    use gpui::{ClipboardItem, TestAppContext, VisualContext};

    fn check_field_disabling<const DATE: bool>(cx: &mut TestAppContext) {
        for owner_disabled in [false, true] {
            let (input, cx) = cx.add_window_view(|window, cx| {
                SegmentedInput::<DATE>::new(
                    "Date or time",
                    None,
                    DateInputOptions {
                        disabled: owner_disabled,
                        required: true,
                        ..DateInputOptions::default()
                    },
                    window,
                    cx,
                )
            });
            cx.update(|_, cx| {
                let field = cx
                    .new(|cx| crate::forms::Field::new("value", "Date or time", input.clone(), cx));
                field.update(cx, |field, cx| field.set_disabled(true, cx));
                let control = input.read(cx);
                assert!(control.form_values().is_empty());
                assert!(control.violations().is_empty());
                field.update(cx, |field, cx| field.set_disabled(false, cx));
                let control = input.read(cx);
                assert_eq!(control.form_values().is_empty(), owner_disabled);
                assert_eq!(control.violations().is_empty(), owner_disabled);
            });
        }
    }

    #[gpui::test]
    fn field_disables_both_date_and_time_segments(cx: &mut TestAppContext) {
        check_field_disabling::<true>(cx);
        check_field_disabling::<false>(cx);
    }

    #[gpui::test]
    fn disabling_before_blur_finishes_the_started_month(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|window, cx| {
            DateInput::new(
                "Start",
                Some(DateInputValue::Date(civil_date(2026, 11, 2).unwrap())),
                DateInputOptions::for_locale("en-US"),
                window,
                cx,
            )
        });
        let field = cx.new(|cx| crate::forms::Field::new("date", "Start", view.clone(), cx));
        cx.focus(&view);
        cx.simulate_keystrokes("1");
        assert!(view.read_with(cx, |v, _| v.buffer.is_some()));
        field.update(cx, |f, cx| f.set_disabled(true, cx));
        cx.update(|window, cx| window.blur(cx));
        field.update(cx, |f, cx| f.set_disabled(false, cx));
        view.read_with(cx, |v, _| {
            assert!(v.buffer.is_none());
            assert_eq!(
                v.value,
                Some(DateInputValue::Date(civil_date(2026, 1, 2).unwrap()))
            );
        });
    }

    #[gpui::test]
    fn german_date_input_orders_day_month_and_year(cx: &mut TestAppContext) {
        let (input, cx) = cx.add_window_view(|window, cx| {
            let initial = DateInputValue::Date(civil_date(2026, 11, 2).unwrap());
            DateInput::new(
                "Start",
                Some(initial),
                DateInputOptions::for_locale("de-DE"),
                window,
                cx,
            )
        });
        input.read_with(cx, |input, _| {
            let date: Vec<_> = input
                .layout
                .iter()
                .map(|field| input.segment_text(*field).unwrap())
                .collect();
            assert_eq!(date.join(&input.options.format.literal()), "02.11.2026");
        });
    }

    #[gpui::test]
    fn date_segments_expose_named_spinner_values_and_submit_iso(cx: &mut TestAppContext) {
        let (input, cx) = cx.add_window_view(|window, cx| {
            let initial = DateInputValue::Date(civil_date(2026, 11, 2).unwrap());
            DateInput::new(
                "Start",
                Some(initial),
                DateInputOptions::for_locale("en-US"),
                window,
                cx,
            )
        });
        cx.simulate_accessibility_activation();
        let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
        let tree: String = tree.chars().filter(|ch| !ch.is_whitespace()).collect();
        assert_eq!(tree.matches(r#""role":"SpinButton""#).count(), 3, "{tree}");
        for part in [
            r#""label":"Month""#,
            r#""label":"Day""#,
            r#""label":"Year""#,
            r#""numeric_value":11.0"#,
            r#""max_numeric_value":30.0"#,
        ] {
            assert!(tree.contains(part), "{tree}");
        }
        input.read_with(cx, |input, _| {
            assert_eq!(input.layout, [Field::Month, Field::Day, Field::Year]);
            for (field, text) in input.layout.iter().zip(["11", "02", "2026"]) {
                assert_eq!(input.segment_text(*field).as_deref(), Some(text));
            }
            assert_eq!(input.form_values(), [FormValue::Text("2026-11-02".into())]);
        });
    }

    #[gpui::test]
    fn digits_complete_when_no_following_digit_can_fit(cx: &mut TestAppContext) {
        let (date, cx) = cx.add_window_view(|window, cx| {
            DateInput::new("Date", None, Default::default(), window, cx)
        });
        cx.focus(&date);
        cx.simulate_keystrokes("1");
        date.update_in(cx, |date, window, _| {
            assert_eq!(date.focused_segment(window), Some(0));
            assert_eq!(date.segment_text(Field::Month).as_deref(), Some("1"));
        });
        cx.simulate_keystrokes("2");
        date.update_in(cx, |date, window, cx| {
            assert_eq!(date.focused_segment(window), Some(1));
            assert_eq!(date.segment_text(Field::Month).as_deref(), Some("12"));
            date.focus[0].focus(window, cx);
        });
        cx.simulate_keystrokes("4");
        date.update_in(cx, |date, window, _| {
            assert_eq!(date.focused_segment(window), Some(1));
            assert_eq!(date.segment_text(Field::Month).as_deref(), Some("04"));
        });

        for (hour_cycle, key, focus) in [
            (HourCycle::H24, "3", 1),
            (HourCycle::H24, "2", 0),
            (HourCycle::H12, "2", 1),
        ] {
            let (time, cx) = cx.add_window_view(|window, cx| {
                let options = DateInputOptions {
                    hour_cycle,
                    ..Default::default()
                };
                TimeInput::new("Time", None, options, window, cx)
            });
            cx.focus(&time);
            cx.simulate_keystrokes(key);
            time.update_in(cx, |time, window, _| {
                assert_eq!(time.focused_segment(window), Some(focus));
            });
        }
    }

    #[gpui::test]
    fn date_time_combines_calendar_and_clock_segments(cx: &mut TestAppContext) {
        let (input, cx) = cx.add_window_view(|window, cx| {
            let options = DateInputOptions {
                granularity: Some(DateInputGranularity::Minute),
                ..DateInputOptions::for_locale("en-US")
            };
            let date = civil_date(2026, 11, 2).unwrap();
            let initial =
                DateInputValue::DateTime(date.with_time(Time::from_hms(14, 5, 0).unwrap()));
            DateInput::new("Date", Some(initial), options, window, cx)
        });
        input.update_in(cx, |input, window, cx| {
            assert_eq!(
                input.layout,
                [
                    Field::Month,
                    Field::Day,
                    Field::Year,
                    Field::Hour,
                    Field::Minute,
                    Field::Period
                ]
            );
            for (field, text) in input
                .layout
                .iter()
                .zip(["11", "02", "2026", "02", "05", "PM"])
            {
                assert_eq!(input.segment_text(*field).as_deref(), Some(text));
            }
            input.focus[5].focus(window, cx);
        });
        cx.simulate_keystrokes("a");
        assert_eq!(
            input.read_with(cx, |input, _| input.iso_value()).as_deref(),
            Some("2026-11-02T02:05")
        );
    }

    #[gpui::test]
    fn clock_segments_follow_hour_cycle_and_precision(cx: &mut TestAppContext) {
        for (locale, precision, hour, fields) in [
            (
                "en-US",
                DateInputGranularity::Minute,
                14,
                &["02", "30", "PM"][..],
            ),
            ("en-GB", DateInputGranularity::Minute, 14, &["14", "30"][..]),
            (
                "en-GB",
                DateInputGranularity::Second,
                14,
                &["14", "30", "15"][..],
            ),
            (
                "en-US",
                DateInputGranularity::Minute,
                0,
                &["12", "30", "AM"][..],
            ),
            (
                "en-US",
                DateInputGranularity::Minute,
                12,
                &["12", "30", "PM"][..],
            ),
        ] {
            let (input, cx) = cx.add_window_view(|window, cx| {
                let options = DateInputOptions {
                    granularity: Some(precision),
                    ..DateInputOptions::for_locale(locale)
                };
                let initial = DateInputValue::Time(Time::from_hms(hour, 30, 15).unwrap());
                TimeInput::new("Time", Some(initial), options, window, cx)
            });
            input.read_with(cx, |input, _| {
                let text: Vec<_> = input
                    .layout
                    .iter()
                    .map(|field| input.segment_text(*field).unwrap())
                    .collect();
                assert_eq!(text, fields);
            });
        }
    }

    #[gpui::test]
    fn date_input_shape_and_date_only_bound_cover_the_full_day(cx: &mut TestAppContext) {
        let date = DateInputValue::Date(civil_date(2026, 12, 31).unwrap());
        for (granularity, expected) in [
            (DateInputGranularity::Day, "2026-12-31"),
            (DateInputGranularity::Minute, "2026-12-31T00:00"),
        ] {
            let (input, cx) = cx.add_window_view(|window, cx| {
                let options = DateInputOptions {
                    granularity: Some(granularity),
                    max: Some(date),
                    ..Default::default()
                };
                DateInput::new("Date", Some(date), options, window, cx)
            });
            input.update_in(cx, |input, _, cx| {
                assert_eq!(input.iso_value().as_deref(), Some(expected));
                assert!(input.paste("2026-12-31T23:59:15", cx));
                assert_eq!(
                    input.iso_value().as_deref(),
                    Some(if granularity == DateInputGranularity::Day {
                        "2026-12-31"
                    } else {
                        "2026-12-31T23:59"
                    })
                );
                assert_eq!(input.problem(), None);
                assert!(input.paste("2027-01-01T00:00", cx));
                assert_eq!(input.problem(), Some(DateInputProblem::Overflow));
                assert!(!input.paste("2026-02-30", cx));
            });
        }
        let (input, cx) = cx.add_window_view(|window, cx| {
            let options = DateInputOptions {
                granularity: Some(DateInputGranularity::Second),
                min: Some(DateInputValue::Time(Time::from_hms(9, 30, 0).unwrap())),
                ..DateInputOptions::for_locale("en-GB")
            };
            TimeInput::new("Time", None, options, window, cx)
        });
        input.update_in(cx, |input, _, cx| {
            assert!(input.paste("14:30:15", cx));
            assert_eq!(input.iso_value().as_deref(), Some("14:30:15"));
            assert!(!input.paste("25:00", cx));
            assert!(input.paste("09:00", cx));
            assert_eq!(input.problem(), Some(DateInputProblem::Underflow));
        });
    }

    #[gpui::test]
    fn date_input_validates_minimum_and_unavailable_days(cx: &mut TestAppContext) {
        let (input, cx) = cx.add_window_view(|window, cx| {
            let options = DateInputOptions {
                min: Some(DateInputValue::Date(civil_date(2026, 11, 5).unwrap())),
                unavailable: Some(Rc::new(|date| date == civil_date(2026, 11, 10).unwrap())),
                ..Default::default()
            };
            let initial = DateInputValue::Date(civil_date(2026, 11, 2).unwrap());
            DateInput::new("Date", Some(initial), options, window, cx)
        });
        input.update_in(cx, |input, _, cx| {
            assert_eq!(input.problem(), Some(DateInputProblem::Underflow));
            input.set_value(
                Some(DateInputValue::Date(civil_date(2026, 11, 6).unwrap())),
                cx,
            );
            assert_eq!(input.problem(), None);
            input.set_value(
                Some(DateInputValue::Date(civil_date(2026, 11, 10).unwrap())),
                cx,
            );
            assert_eq!(input.problem(), Some(DateInputProblem::Unavailable));
        });
    }

    #[gpui::test]
    fn segmented_digits_restart_and_keep_leading_zero(cx: &mut TestAppContext) {
        let (input, cx) = cx.add_window_view(|window, cx| {
            DateInput::new("Date", None, Default::default(), window, cx)
        });
        cx.focus(&input);
        cx.simulate_keystrokes("1");
        input.update_in(cx, |input, window, _| {
            assert_eq!(input.focused_segment(window), Some(0));
            assert_eq!(input.segment_text(Field::Month).as_deref(), Some("1"));
        });
        cx.simulate_keystrokes("5 0");
        input.update_in(cx, |input, window, _| {
            assert_eq!(input.focused_segment(window), Some(1));
            assert_eq!(input.segment_text(Field::Month).as_deref(), Some("05"));
            assert_eq!(input.segment_text(Field::Day).as_deref(), Some("0"));
            assert_eq!(input.fields[Field::Day as usize], None);
        });
        cx.simulate_keystrokes("7");
        input.update_in(cx, |input, window, _| {
            assert_eq!(input.focused_segment(window), Some(2));
            assert_eq!(input.segment_text(Field::Day).as_deref(), Some("07"));
            assert_eq!(
                input.violations(),
                [Violation::new("badInput", "Enter a valid date.")]
            );
        });
        cx.simulate_keystrokes("2 0 2 6");
        assert!(input.read_with(cx, |input, _| input.violations().is_empty()));
    }

    #[gpui::test]
    fn date_segment_navigation_respects_direction_and_bounds(cx: &mut TestAppContext) {
        let initial = DateInputValue::Date(civil_date(2026, 11, 2).unwrap());
        for rtl in [false, true] {
            let (input, cx) = cx.add_window_view(|window, cx| {
                let options = DateInputOptions {
                    rtl,
                    ..Default::default()
                };
                DateInput::new("Date", Some(initial), options, window, cx)
            });
            input.update_in(cx, |input, window, cx| input.focus[1].focus(window, cx));
            for (key, iso) in [
                ("up", "2026-11-03"),
                ("pagedown", "2026-11-26"),
                ("home", "2026-11-01"),
            ] {
                cx.simulate_keystrokes(key);
                assert_eq!(
                    input.read_with(cx, |input, _| input.iso_value()),
                    Some(iso.into())
                );
            }
            cx.simulate_keystrokes(if rtl { "left" } else { "right" });
            input.update_in(cx, |input, window, _| {
                assert_eq!(input.focused_segment(window), Some(2));
            });
            cx.simulate_keystrokes(if rtl { "right right" } else { "left left" });
            input.update_in(cx, |input, window, _| {
                assert_eq!(input.focused_segment(window), Some(0));
            });
            cx.simulate_keystrokes("backspace up");
            let today = today();
            input.read_with(cx, |input, _| {
                assert_eq!(
                    input.fields[Field::Month as usize],
                    Some(i32::from(u8::from(today.month())))
                );
            });
        }
    }

    #[gpui::test]
    fn date_step_clamps_february_and_wraps_without_carry(cx: &mut TestAppContext) {
        for (start, key, expected) in [
            ("2026-01-31T23:59", "up", "2026-02-28T23:59"),
            ("2028-01-31T23:59", "up", "2028-02-29T23:59"),
            ("2026-12-31T23:59", "up", "2026-01-31T23:59"),
            (
                "2026-12-31T23:59",
                "right right right right up",
                "2026-12-31T23:00",
            ),
        ] {
            let (input, cx) = cx.add_window_view(|window, cx| {
                let options = DateInputOptions {
                    granularity: Some(DateInputGranularity::Minute),
                    hour_cycle: HourCycle::H24,
                    ..Default::default()
                };
                DateInput::new("Date", None, options, window, cx)
            });
            input.update_in(cx, |input, _, cx| assert!(input.paste(start, cx)));
            cx.focus(&input);
            cx.simulate_keystrokes(key);
            assert_eq!(
                input.read_with(cx, |input, _| input.iso_value()),
                Some(expected.into())
            );
        }
    }

    #[gpui::test]
    fn date_separator_and_backspace_use_native_key_events(cx: &mut TestAppContext) {
        let (input, cx) = cx.add_window_view(|window, cx| {
            DateInput::new("Date", None, Default::default(), window, cx)
        });
        cx.focus(&input);
        cx.simulate_keystrokes("1 /");
        input.update_in(cx, |input, window, cx| {
            assert_eq!(input.focused_segment(window), Some(1));
            input.set_value(
                Some(DateInputValue::Date(civil_date(2026, 11, 2).unwrap())),
                cx,
            );
        });
        cx.simulate_keystrokes("backspace");
        assert_eq!(input.read_with(cx, |input, _| input.iso_value()), None);
        cx.simulate_keystrokes("backspace");
        input.update_in(cx, |input, window, _| {
            assert_eq!(input.focused_segment(window), Some(0));
        });
    }

    #[gpui::test]
    fn date_clipboard_respects_locale_and_ignores_invalid_text(cx: &mut TestAppContext) {
        for (locale, text) in [("en-US", "12/25/2026"), ("en-GB", "25/12/2026")] {
            let (input, cx) = cx.add_window_view(|window, cx| {
                DateInput::new(
                    "Date",
                    None,
                    DateInputOptions::for_locale(locale),
                    window,
                    cx,
                )
            });
            input.update_in(cx, |input, window, cx| {
                let day = input
                    .layout
                    .iter()
                    .position(|field| *field == Field::Day)
                    .unwrap();
                input.focus[day].focus(window, cx);
                cx.write_to_clipboard(ClipboardItem::new_string(text.into()));
            });
            cx.simulate_keystrokes("ctrl-v");
            input.read_with(cx, |input, _| {
                assert_eq!(input.iso_value().as_deref(), Some("2026-12-25"));
                assert_eq!(input.form_values(), [FormValue::Text("2026-12-25".into())]);
            });
            cx.write_to_clipboard(ClipboardItem::new_string("2026-02-30".into()));
            cx.simulate_keystrokes("ctrl-v");
            assert_eq!(
                input.read_with(cx, |input, _| input.iso_value()).as_deref(),
                Some("2026-12-25")
            );
        }
    }

    #[gpui::test]
    fn time_period_initials_and_empty_minute_steps(cx: &mut TestAppContext) {
        for locale in ["ms-MY", "lt-LT", "lv-LV"] {
            let (input, cx) = cx.add_window_view(|window, cx| {
                let options = DateInputOptions {
                    hour_cycle: HourCycle::H12,
                    ..DateInputOptions::for_locale(locale)
                };
                TimeInput::new(
                    "Time",
                    Some(DateInputValue::Time(Time::from_hms(9, 30, 0).unwrap())),
                    options,
                    window,
                    cx,
                )
            });
            input.update_in(cx, |input, window, cx| input.focus[2].focus(window, cx));
            cx.simulate_keystrokes("p");
            assert_eq!(
                input.read_with(cx, |input, _| input.iso_value()).as_deref(),
                Some("21:30")
            );
            cx.simulate_keystrokes("a");
            assert_eq!(
                input.read_with(cx, |input, _| input.iso_value()).as_deref(),
                Some("09:30")
            );
        }

        let (input, cx) = cx.add_window_view(|window, cx| {
            TimeInput::new(
                "Time",
                None,
                DateInputOptions::for_locale("en-GB"),
                window,
                cx,
            )
        });
        input.update_in(cx, |input, window, cx| input.focus[1].focus(window, cx));
        cx.simulate_keystrokes("down");
        assert_eq!(
            input
                .read_with(cx, |input, _| input.segment_text(Field::Minute))
                .as_deref(),
            Some("59")
        );
        cx.simulate_keystrokes("delete up");
        assert_eq!(
            input
                .read_with(cx, |input, _| input.segment_text(Field::Minute))
                .as_deref(),
            Some("00")
        );
    }

    #[gpui::test]
    fn ime_can_delete_part_of_a_marked_segment(cx: &mut TestAppContext) {
        let (input, cx) = cx.add_window_view(|window, cx| {
            TimeInput::new(
                "Time",
                None,
                DateInputOptions::for_locale("en-GB"),
                window,
                cx,
            )
        });
        cx.focus(&input);
        input.update_in(cx, |input, window, cx| {
            input.replace_and_mark_text_in_range(None, "😀９３😀０", None, window, cx);
            input.replace_and_mark_text_in_range(Some(0..2), "", Some(0..0), window, cx);
            assert_eq!(input.marked_text_range(window, cx), Some(0..5));
            assert_eq!(input.iso_value(), None);
            input.replace_text_in_range(Some(2..4), "", window, cx);
            assert_eq!(input.marked_text_range(window, cx), None);
            assert_eq!(input.iso_value().as_deref(), Some("09:30"));
        });
    }

    #[gpui::test]
    fn controlled_date_proposes_completed_segment_and_restores_display(cx: &mut TestAppContext) {
        let initial = DateInputValue::Date(civil_date(2026, 11, 2).unwrap());
        let next = DateInputValue::Date(civil_date(2026, 11, 5).unwrap());
        let proposals = Rc::new(std::cell::RefCell::new(Vec::new()));
        let seen = proposals.clone();
        let (input, cx) = cx.add_window_view(|window, cx| {
            let mut input = DateInput::new("Date", None, Default::default(), window, cx);
            input.set_controlled_value(Some(initial), cx);
            input.on_value_change(move |value, details| {
                seen.borrow_mut().push((value, details.interaction.reason));
            });
            input
        });
        input.update_in(cx, |input, window, cx| input.focus[1].focus(window, cx));
        cx.simulate_keystrokes("0");
        assert!(proposals.borrow().is_empty());
        input.update_in(cx, |input, _, cx| {
            input.set_controlled_value(Some(initial), cx);
            assert_eq!(input.native_text(Field::Day), "0");
        });
        cx.simulate_keystrokes("5");
        input.read_with(cx, |input, _| {
            assert_eq!(input.value(), Some(initial));
            assert_eq!(input.segment_text(Field::Day).as_deref(), Some("02"));
            assert_eq!(
                input.form_values(),
                vec![FormValue::Text("2026-11-02".into())]
            );
        });
        assert_eq!(
            *proposals.borrow(),
            [(Some(next), DateInputValueChangeReason::InputChange)]
        );

        input.update_in(cx, |input, _, cx| {
            input.set_controlled_value(Some(next), cx)
        });
        input.read_with(cx, |input, _| {
            assert_eq!(input.segment_text(Field::Day).as_deref(), Some("05"));
            assert_eq!(input.value(), Some(next));
        });
        assert_eq!(proposals.borrow().len(), 1);
    }

    #[gpui::test]
    fn acknowledged_day_deletion_keeps_the_other_segments(cx: &mut TestAppContext) {
        let (input, cx) = cx.add_window_view(|window, cx| {
            let mut input = DateInput::new("Date", None, Default::default(), window, cx);
            input.set_controlled_value(
                Some(DateInputValue::Date(civil_date(2026, 11, 2).unwrap())),
                cx,
            );
            input
        });
        input.update_in(cx, |input, window, cx| input.focus[1].focus(window, cx));
        cx.simulate_keystrokes("delete");
        input.update_in(cx, |input, _, cx| {
            input.set_controlled_value(None, cx);
            assert_eq!(input.value(), None);
            assert_eq!(input.segment_text(Field::Day), None);
            assert_eq!(input.segment_text(Field::Month).as_deref(), Some("11"));
            assert_eq!(input.segment_text(Field::Year).as_deref(), Some("2026"));
        });
    }

    #[gpui::test]
    fn repeated_owner_time_preserves_input_and_reports_sources(cx: &mut TestAppContext) {
        let owner = Some(DateInputValue::Time(Time::from_hms(9, 30, 45).unwrap()));
        let calls = Rc::new(std::cell::RefCell::new(Vec::new()));
        let capture = calls.clone();
        let (input, cx) = cx.add_window_view(|window, cx| {
            let mut input = TimeInput::new("Time", None, Default::default(), window, cx);
            input.set_controlled_value(owner, cx);
            input.on_value_change(move |_, d| capture.borrow_mut().push(d.interaction.source));
            input
        });
        input.update_in(cx, |v, w, cx| v.focus[1].focus(w, cx));
        cx.simulate_keystrokes("1");
        input.update_in(cx, |v, _, cx| {
            v.set_controlled_value(owner, cx);
            assert_eq!(v.native_text(Field::Minute), "1");
            cx.write_to_clipboard(ClipboardItem::new_string("08:02".into()));
        });
        cx.simulate_keystrokes("ctrl-v");
        input.update_in(cx, |v, _, cx| {
            v.apply("setValue", &[json!("07:00")], cx).unwrap()
        });
        assert_eq!(
            *calls.borrow(),
            [ChangeSource::Keyboard, ChangeSource::Agent]
        );
    }

    #[gpui::test]
    fn canceled_date_step_keeps_committed_and_displayed_value(cx: &mut TestAppContext) {
        let initial = DateInputValue::Date(civil_date(2026, 11, 2).unwrap());
        let (input, cx) = cx.add_window_view(|window, cx| {
            let mut input = DateInput::new("Date", Some(initial), Default::default(), window, cx);
            input.on_value_change(|value, details| {
                assert_eq!(
                    value,
                    Some(DateInputValue::Date(civil_date(2026, 11, 3).unwrap()))
                );
                assert_eq!(
                    details.interaction.reason,
                    DateInputValueChangeReason::StepKey
                );
                details.cancel();
            });
            input
        });
        input.update_in(cx, |input, window, cx| {
            input.focus[1].focus(window, cx);
            let entity = cx.entity();
            cx.subscribe(&entity, |_, _, _: &DateInputChanged, _| {
                panic!("A vetoed step must not emit a committed change");
            })
            .detach();
        });
        cx.simulate_keystrokes("up");
        input.read_with(cx, |input, _| {
            assert_eq!(input.value(), Some(initial));
            assert_eq!(input.segment_text(Field::Day).as_deref(), Some("02"));
        });
    }

    #[gpui::test]
    fn time_proposals_cover_ime_paste_set_reset_and_restore(cx: &mut TestAppContext) {
        use DateInputValueChangeReason::*;
        fn time(minute: u8) -> DateInputValue {
            DateInputValue::Time(Time::from_hms(9, minute, 0).unwrap())
        }
        let proposals = Rc::new(std::cell::RefCell::new(Vec::new()));
        let seen = proposals.clone();
        let (input, cx) = cx.add_window_view(|window, cx| {
            let mut input = TimeInput::new("Time", Some(time(30)), Default::default(), window, cx);
            input.on_value_change(move |value, details| {
                seen.borrow_mut().push((value, details.interaction.reason));
                if value == Some(time(45)) {
                    details.cancel();
                }
            });
            input
        });
        input.update_in(cx, |input, window, cx| input.focus[1].focus(window, cx));
        input.update_in(cx, |input, window, cx| {
            input.replace_and_mark_text_in_range(None, "４５", None, window, cx);
            assert!(proposals.borrow().is_empty());
            input.unmark_text(window, cx);
            assert_eq!(input.segment_text(Field::Minute).as_deref(), Some("30"));
            assert!(!input.paste("09:45", cx));
            assert!(!input.try_set_value(Some(time(45)), cx));
            assert!(input.restore(&json!("09:45"), cx).is_err());
            assert_eq!(input.value(), Some(time(30)));
            assert!(input.paste("09:10", cx));
            assert_eq!(input.value(), Some(time(10)));
            input.reset(cx);
            assert_eq!(input.value(), Some(time(30)));
            input.restore(&json!("09:20"), cx).unwrap();
            assert_eq!(input.form_values(), vec![FormValue::Text("09:20".into())]);
        });
        assert_eq!(
            *proposals.borrow(),
            [
                (Some(time(45)), InputChange),
                (Some(time(45)), Paste),
                (Some(time(45)), Imperative),
                (Some(time(45)), Restore),
                (Some(time(10)), Paste),
                (Some(time(30)), Reset),
                (Some(time(20)), Restore),
            ]
        );
    }

    #[gpui::test]
    fn native_date_digits_advance_and_publish_once(cx: &mut TestAppContext) {
        let (input, cx) = cx.add_window_view(|window, cx| {
            DateInput::new("Date", None, DateInputOptions::default(), window, cx)
        });
        let events = Rc::new(std::cell::RefCell::new(Vec::new()));
        let recorded = events.clone();
        input.update_in(cx, |_, _, cx| {
            let entity = cx.entity();
            cx.subscribe(&entity, move |_, _, event: &DateInputChanged, _| {
                recorded.borrow_mut().push((event.value, event.reason));
            })
            .detach();
        });
        cx.focus(&input);
        cx.run_until_parked();
        input.update_in(cx, |input, window, cx| {
            input.replace_text_in_range(None, "1", window, cx);
            assert_eq!(input.focused_segment(window), Some(0));
            assert_eq!(input.iso_value(), None);
            input.replace_text_in_range(None, "1", window, cx);
            assert_eq!(input.focused_segment(window), Some(1));
            input.replace_text_in_range(None, "4", window, cx);
            assert_eq!(input.focused_segment(window), Some(2));
            assert_eq!(input.iso_value(), None);
        });
        assert!(events.borrow().is_empty());
        // A multi-character IME result reaches the registered platform handler.
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            assert!(window.dispatch_keystroke(
                gpui::Keystroke {
                    modifiers: Default::default(),
                    key: "ime".into(),
                    key_char: Some("2026".into()),
                },
                cx
            ));
        });
        input.read_with(cx, |input, _| {
            assert_eq!(input.iso_value().as_deref(), Some("2026-11-04"));
            assert_eq!(input.segment_text(Field::Day).as_deref(), Some("04"));
        });
        assert_eq!(
            *events.borrow(),
            [(
                Some(DateInputValue::Date(civil_date(2026, 11, 4).unwrap())),
                DateInputValueChangeReason::InputChange
            )]
        );
    }

    #[gpui::test]
    fn native_date_backspace_clears_then_moves_to_previous_segment(cx: &mut TestAppContext) {
        let (input, cx) = cx.add_window_view(|window, cx| {
            DateInput::new(
                "Date",
                Some(DateInputValue::Date(civil_date(2026, 11, 2).unwrap())),
                DateInputOptions::default(),
                window,
                cx,
            )
        });
        let events = Rc::new(std::cell::RefCell::new(Vec::new()));
        let recorded = events.clone();
        input.update_in(cx, |input, window, cx| {
            let entity = cx.entity();
            cx.subscribe(&entity, move |_, _, event: &DateInputChanged, _| {
                recorded.borrow_mut().push(event.value);
            })
            .detach();
            input.focus[1].focus(window, cx);
            input.replace_text_in_range(Some(0..2), "", window, cx);
            assert_eq!(input.iso_value(), None);
            assert_eq!(input.segment_text(Field::Day), None);
            assert_eq!(input.focused_segment(window), Some(1));
            input.replace_text_in_range(Some(0..0), "", window, cx);
            assert_eq!(input.focused_segment(window), Some(0));
            input.focus[2].focus(window, cx);
            for digit in ["2", "0", "2"] {
                input.replace_text_in_range(None, digit, window, cx);
            }
            assert_eq!(input.native_text(Field::Year), "202");
            input.replace_text_in_range(Some(0..3), "", window, cx);
            input.flush(cx);
            assert_eq!(input.segment_text(Field::Year), None);
        });
        assert_eq!(*events.borrow(), [None]);
    }

    #[gpui::test]
    fn time_composition_commits_fullwidth_digits_once(cx: &mut TestAppContext) {
        let (input, cx) = cx.add_window_view(|window, cx| {
            TimeInput::new(
                "Time",
                None,
                DateInputOptions::for_locale("en-GB"),
                window,
                cx,
            )
        });
        cx.focus(&input);
        input.update_in(cx, |input, window, cx| {
            input.replace_and_mark_text_in_range(None, "😀９", Some(2..3), window, cx);
            assert_eq!(input.marked_text_range(window, cx), Some(0..3));
            assert_eq!(
                input.selected_text_range(false, window, cx).unwrap().range,
                2..3
            );
            assert_eq!(
                input.text_for_range(1..2, &mut None, window, cx).as_deref(),
                Some("😀")
            );
            assert_eq!(input.iso_value(), None);
            assert_eq!(input.focused_segment(window), Some(0));

            input.replace_and_mark_text_in_range(None, "９３０", None, window, cx);
            input.unmark_text(window, cx);
            assert_eq!(input.marked_text_range(window, cx), None);
            assert_eq!(input.iso_value().as_deref(), Some("09:30"));
            assert_eq!(input.focused_segment(window), Some(1));
        });
    }

    #[gpui::test]
    fn canceled_composition_preserves_the_committed_time(cx: &mut TestAppContext) {
        let (input, cx) = cx.add_window_view(|window, cx| {
            TimeInput::new(
                "Time",
                Some(DateInputValue::Time(Time::from_hms(9, 30, 0).unwrap())),
                DateInputOptions::for_locale("en-GB"),
                window,
                cx,
            )
        });
        cx.focus(&input);
        input.update_in(cx, |input, window, cx| {
            input.replace_and_mark_text_in_range(None, "０８", None, window, cx);
            input.replace_text_in_range(Some(0..2), "", window, cx);
            assert_eq!(input.marked_text_range(window, cx), None);
            assert_eq!(input.iso_value().as_deref(), Some("09:30"));
            input.replace_and_mark_text_in_range(None, "０８", None, window, cx);
        });
        cx.simulate_keystrokes("escape");
        input.update_in(cx, |input, window, cx| {
            assert_eq!(input.marked_text_range(window, cx), None);
            assert_eq!(input.iso_value().as_deref(), Some("09:30"));
            input.replace_and_mark_text_in_range(None, "０８", None, window, cx);
            input.replace_text_in_range(Some(0..2), "０７", window, cx);
            assert_eq!(input.marked_text_range(window, cx), None);
            assert_eq!(input.iso_value().as_deref(), Some("07:30"));
        });
    }

    #[gpui::test]
    fn time_form_defaults_and_agent_constraints(cx: &mut TestAppContext) {
        let initial = Time::from_hms(9, 30, 45).unwrap();
        let (input, cx) = cx.add_window_view(|window, cx| {
            TimeInput::new(
                "Start time",
                Some(DateInputValue::Time(initial)),
                DateInputOptions {
                    min: Some(DateInputValue::Time(Time::from_hms(9, 0, 0).unwrap())),
                    required: true,
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        cx.update(|_, cx| {
            input.update(cx, |input, cx| {
                assert_eq!(input.form_values(), vec![FormValue::Text("09:30".into())]);
                assert!(input.apply("setValue", &[json!("08:45")], cx).is_err());
                assert_eq!(input.inspect().value, json!("09:30"));
                input.apply("clear", &[], cx).unwrap();
                assert_eq!(input.violations()[0].code, "valueMissing");
                assert!(input.paste("08:45", cx));
                assert_eq!(input.violations()[0].code, "rangeUnderflow");
                input.reset(cx);
                assert_eq!(input.inspect().value, json!("09:30"));
                assert!(input.violations().is_empty());
            })
        });
    }

    #[gpui::test]
    fn separators_after_auto_advance_do_not_skip_populated_fields(cx: &mut TestAppContext) {
        let (input, cx) = cx.add_window_view(|window, cx| {
            DateInput::new(
                "Date",
                Some(DateInputValue::Date(civil_date(2024, 2, 8).unwrap())),
                DateInputOptions::for_locale("ja"),
                window,
                cx,
            )
        });
        cx.focus(&input);
        cx.simulate_keystrokes("2 0 2 6 年 1 0 月 1 6 日");
        input.read_with(cx, |input, _| {
            assert_eq!(input.iso_value().as_deref(), Some("2026-10-16"))
        });
    }

    #[gpui::test]
    fn separator_advances_after_leaving_and_refocusing_the_segment(cx: &mut TestAppContext) {
        let (input, cx) = cx.add_window_view(|window, cx| {
            DateInput::new(
                "Date",
                Some(DateInputValue::Date(civil_date(2024, 2, 8).unwrap())),
                DateInputOptions::for_locale("en-US"),
                window,
                cx,
            )
        });
        cx.update(|window, _| window.activate_window());
        cx.focus(&input);
        cx.simulate_keystrokes("3");
        crate::testing::settle(cx);
        cx.update(|window, cx| {
            assert_eq!(input.read(cx).focused_segment(window), Some(1));
            window.blur(cx);
        });
        crate::testing::settle(cx);
        assert_eq!(input.read_with(cx, |input, _| input.auto_advanced_to), None);
        cx.update(|window, cx| input.read(cx).focus[1].clone().focus(window, cx));
        cx.simulate_keystrokes("–");
        cx.update(|window, cx| {
            assert_eq!(input.read(cx).focused_segment(window), Some(2));
            assert_eq!(input.read(cx).iso_value().as_deref(), Some("2024-03-08"));
        });
    }

    #[gpui::test]
    fn digits_advance_and_year_edit_preserves_leap_day(cx: &mut TestAppContext) {
        let (input, cx) = cx.add_window_view(|window, cx| {
            DateInput::new("Date", None, DateInputOptions::default(), window, cx)
        });
        cx.focus(&input);
        cx.simulate_keystrokes("2 2 9 2 0 2 4");
        assert_eq!(
            input.read_with(cx, |input, _| input.iso_value()),
            Some("2024-02-29".into())
        );
        cx.simulate_keystrokes("2 0 2 8");
        assert_eq!(
            input.read_with(cx, |input, _| input.iso_value()),
            Some("2028-02-29".into())
        );
        cx.simulate_keystrokes("backspace");
        assert_eq!(
            input.read_with(cx, |input, _| input.problem()),
            Some(DateInputProblem::Partial)
        );
    }

    #[gpui::test]
    fn entering_a_single_digit_commits_only_on_enter(cx: &mut TestAppContext) {
        let (input, cx) = cx.add_window_view(|window, cx| {
            TimeInput::new(
                "Time",
                Some(DateInputValue::Time(Time::from_hms(9, 30, 0).unwrap())),
                DateInputOptions::for_locale("en-GB"),
                window,
                cx,
            )
        });
        cx.focus(&input);
        cx.simulate_keystrokes("right 4");
        input.read_with(cx, |input, _| {
            assert_eq!(input.iso_value().as_deref(), Some("09:30"));
            assert_eq!(input.segment_text(Field::Minute).as_deref(), Some("4"));
        });
        cx.simulate_keystrokes("enter");
        input.read_with(cx, |input, _| {
            assert_eq!(input.iso_value().as_deref(), Some("09:04"));
            assert_eq!(input.form_values(), vec![FormValue::Text("09:04".into())]);
        });
    }

    #[gpui::test]
    fn korean_clock_places_the_local_day_period_first(cx: &mut TestAppContext) {
        let (input, cx) = cx.add_window_view(|window, cx| {
            TimeInput::new(
                "Time",
                Some(DateInputValue::Time(Time::from_hms(14, 30, 0).unwrap())),
                DateInputOptions::for_locale("ko-KR"),
                window,
                cx,
            )
        });
        input.read_with(cx, |input, _| {
            assert_eq!(input.layout, [Field::Period, Field::Hour, Field::Minute]);
            assert_eq!(input.segment_text(Field::Period).as_deref(), Some("오후"));
        });
        cx.focus(&input);
        cx.simulate_keystrokes("a 9");
        input.read_with(cx, |input, _| {
            assert_eq!(input.iso_value().as_deref(), Some("09:30"))
        });
    }

    #[gpui::test]
    fn clock_steps_keep_the_hour_and_period_independent_at_noon_and_midnight(
        cx: &mut TestAppContext,
    ) {
        let (input, cx) = cx.add_window_view(|window, cx| {
            TimeInput::new(
                "Time",
                Some(DateInputValue::Time(Time::from_hms(11, 15, 0).unwrap())),
                DateInputOptions {
                    hour_cycle: HourCycle::H12,
                    ..DateInputOptions::default()
                },
                window,
                cx,
            )
        });
        cx.focus(&input);
        for (keys, value) in [
            ("up", "00:15"),
            ("right right up", "12:15"),
            ("up", "00:15"),
            ("left left down", "11:15"),
        ] {
            cx.simulate_keystrokes(keys);
            assert_eq!(
                input.read_with(cx, |input, _| input.iso_value()).as_deref(),
                Some(value),
            );
        }
    }

    #[gpui::test]
    fn time_paste_wrap_and_twelve_hour_period(cx: &mut TestAppContext) {
        let options = DateInputOptions {
            hour_cycle: HourCycle::H12,
            max: Some(DateInputValue::Time(Time::from_hms(22, 0, 0).unwrap())),
            ..DateInputOptions::default()
        };
        let (input, cx) =
            cx.add_window_view(|window, cx| TimeInput::new("Time", None, options, window, cx));
        cx.focus(&input);
        cx.write_to_clipboard(ClipboardItem::new_string("11:59 PM".into()));
        cx.simulate_keystrokes("ctrl-v");
        assert_eq!(
            input.read_with(cx, |input, _| input.problem()),
            Some(DateInputProblem::Overflow)
        );
        cx.simulate_keystrokes("right up right a");
        assert_eq!(
            input.read_with(cx, |input, _| input.iso_value()),
            Some("11:00".into())
        );
        assert_eq!(input.read_with(cx, |input, _| input.problem()), None);
    }
}
