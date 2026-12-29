use super::*;
use crate::{
    calendar::{GridOptions, grid_weeks},
    kernel::{PartContext, Subscription},
};

/// Heading state for the visible month or range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarHeadingState {
    /// The first month shown.
    pub month: ISOMonth,
    /// Localized heading.
    pub label: String,
}

/// An option in the month or year selector.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarSelectOption {
    /// Month number or year.
    pub value: i32,
    /// Localized label.
    pub label: String,
    /// Whether the option is disabled.
    pub disabled: bool,
}

/// Shared state for the month and year selectors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarSelectState {
    /// Current month number or year.
    pub value: i32,
    /// Choices for the selector.
    pub options: Vec<CalendarSelectOption>,
    /// Whether interaction is disabled.
    pub disabled: bool,
}

/// The month selector's state.
pub type CalendarMonthSelectState = CalendarSelectState;
/// The year selector's state.
pub type CalendarYearSelectState = CalendarSelectState;

/// The month and eligibility of a navigation step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarStepState {
    /// The month the step requests.
    pub month: ISOMonth,
    /// Whether the step is disabled.
    pub disabled: bool,
}

/// Previous-month state.
pub type CalendarPreviousState = CalendarStepState;
/// Next-month state.
pub type CalendarNextState = CalendarStepState;

/// A calendar grid's position among the visible months.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CalendarGridProps {
    /// Zero-based month offset.
    pub offset: usize,
}

/// A date within a rendered week.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarGridCell {
    /// The date in ISO format.
    pub date: ISODate,
    /// Whether the date lies in an adjacent month.
    pub outside: bool,
    /// Whether a placeholder replaces the day part.
    pub hidden: bool,
}

/// A complete unstyled month grid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarGridState {
    /// The month in ISO format.
    pub month: ISOMonth,
    /// Localized month and year label.
    pub label: String,
    /// Ordered weekday indices, with Sunday at zero.
    pub weekdays: Vec<u32>,
    /// Rows of seven days.
    pub weeks: Vec<[CalendarGridCell; 7]>,
}

/// The weekday heading's position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CalendarWeekdayProps {
    /// Zero-based column index, following the first day of the week.
    pub index: usize,
}

/// Localized weekday heading.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarWeekdayState {
    /// Day number, with Sunday at zero.
    pub weekday: u32,
    /// Label in the requested width.
    pub label: String,
    /// Long accessible weekday name.
    pub name: String,
}

/// The day part's date and grid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarDayProps {
    /// The date in ISO format.
    pub value: ISODate,
    /// Zero-based month offset of the surrounding grid.
    pub offset: usize,
}

/// Selection and presentation state for a day.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarDayState {
    /// The date in ISO format.
    pub date: ISODate,
    /// Localized day number.
    pub label: String,
    /// Whether this day is selected.
    pub selected: bool,
    /// Whether this is today.
    pub today: bool,
    /// Whether this day is outside its grid's month.
    pub outside: bool,
    /// Whether pressing the day is disabled.
    pub disabled: bool,
    /// Whether the date matches an unavailable rule.
    pub unavailable: bool,
    /// Whether this is the first day in the displayed range.
    #[doc(alias = "rangeStart")]
    pub range_start: bool,
    /// Whether this is the last day in the displayed range.
    #[doc(alias = "rangeEnd")]
    pub range_end: bool,
    /// Whether this day is in the displayed range.
    #[doc(alias = "inRange")]
    pub in_range: bool,
}

fn month_format(s: &CalendarStore) -> DateTimeFormatOptions {
    DateTimeFormatOptions {
        month: Some(match s.options.month_format.unwrap_or(NameWidth::Long) {
            NameWidth::Long => MonthFormat::Long,
            NameWidth::Short => MonthFormat::Short,
            NameWidth::Narrow => MonthFormat::Narrow,
        }),
        year: Some(NumericFormat::Numeric),
        ..Default::default()
    }
}
fn month_label(s: &CalendarStore, month: &str) -> String {
    date::format_date(
        &format!("{month}-01"),
        s.options.locale.as_deref(),
        Some(month_format(s)),
    )
}
fn heading(s: &CalendarStore) -> CalendarHeadingState {
    CalendarHeadingState {
        month: s.root.month.clone(),
        label: if s.month_count() == 1 {
            month_label(s, &s.root.month)
        } else {
            date::format_date_range(
                &format!("{}-01", s.root.month),
                &format!(
                    "{}-01",
                    month_add(&s.root.month, s.month_count() as i64 - 1)
                ),
                s.options.locale.as_deref(),
                Some(month_format(s)),
            )
        },
    }
}
fn weekday(day: u32) -> Weekday {
    [
        Weekday::Sunday,
        Weekday::Monday,
        Weekday::Tuesday,
        Weekday::Wednesday,
        Weekday::Thursday,
        Weekday::Friday,
        Weekday::Saturday,
    ][day as usize % 7]
}
fn grid_state(s: &CalendarStore, offset: usize) -> CalendarGridState {
    let month = month_at_offset(&s.root.month, offset);
    let start = s.week_start();
    let weeks = parse_iso_date(&format!("{month}-01")).map_or_else(Vec::new, |d| {
        grid_weeks(
            d,
            GridOptions {
                week_start: weekday(start),
                fixed_weeks: s.options.fixed_weeks,
                show_outside_days: s.options.show_outside_days,
                first: offset == 0,
                last: offset == s.month_count() - 1,
            },
        )
        .into_iter()
        .map(|row| {
            row.map(|cell| CalendarGridCell {
                date: cell.date.and_then(date::to_iso_date).unwrap_or_default(),
                outside: cell.outside,
                hidden: cell.hidden || cell.date.and_then(date::to_iso_date).is_none(),
            })
        })
        .collect()
    });
    CalendarGridState {
        label: month_label(s, &month),
        month,
        weekdays: (0..7).map(|i| (i + start) % 7).collect(),
        weeks,
    }
}
pub(super) fn day_state(s: &CalendarStore, p: &CalendarDayProps) -> CalendarDayState {
    let d = parse_iso_date(&p.value);
    let range = s.shown_range();
    let in_range = range
        .as_ref()
        .is_some_and(|[a, b]| p.value >= *a && p.value <= *b);
    CalendarDayState {
        date: p.value.clone(),
        label: d.map_or_else(String::new, |day| {
            // The grid day number stays Gregorian even when the full label
            // uses the locale's historical calendar fields.
            date::format_date(
                &format!("2000-01-{:02}", day.day()),
                s.options.locale.as_deref(),
                Some(DateTimeFormatOptions {
                    day: Some(NumericFormat::Numeric),
                    ..Default::default()
                }),
            )
        }),
        selected: in_range || (range.is_none() && s.root.value.dates().contains(&p.value)),
        today: s.today.as_ref() == Some(&p.value),
        outside: month_of(&p.value) != month_at_offset(&s.root.month, p.offset),
        disabled: s.root.disabled
            || d.is_none_or(|d| s.blocked(d))
            || s.root
                .anchor
                .as_ref()
                .is_some_and(|a| a != &p.value && s.range_for(a, &p.value).is_none()),
        unavailable: d.is_some_and(|d| s.unavailable(d)),
        range_start: range.as_ref().is_some_and(|[a, _]| *a == p.value),
        range_end: range.as_ref().is_some_and(|[_, b]| *b == p.value),
        in_range,
    }
}
fn select_state(s: &CalendarStore, months: bool) -> CalendarSelectState {
    let current = parse_iso_date(&format!("{}-01", s.root.month)).unwrap_or(Date::MIN);
    let year = current.year();
    let DateBounds { min, max } = s.options.bounds;
    let (first, last) = if months {
        (1, 12)
    } else {
        (
            min.map_or(year - 10, Date::year).min(year).max(0),
            max.map_or(year + 10, Date::year).max(year).min(9999),
        )
    };
    let names = date::month_names(
        s.options.locale.as_deref(),
        s.options.month_format.unwrap_or(NameWidth::Long),
    );
    CalendarSelectState {
        value: if months {
            i32::from(u8::from(current.month()))
        } else {
            year
        },
        disabled: s.root.disabled,
        options: (first..=last)
            .map(|value| {
                let month = format!("{year:04}-{value:02}");
                CalendarSelectOption {
                    value,
                    label: if months {
                        names[(value - 1) as usize].clone()
                    } else {
                        date::format_date(
                            &format!("{value:04}-01-01"),
                            s.options.locale.as_deref(),
                            Some(DateTimeFormatOptions {
                                year: Some(NumericFormat::Numeric),
                                ..Default::default()
                            }),
                        )
                    },
                    disabled: months
                        && (min.is_some_and(|min| month < civil_month(min))
                            || max.is_some_and(|max| month > civil_month(max))),
                }
            })
            .collect(),
    }
}

macro_rules! slot {
    ($spec:ident, $part:ident, $state:ty, $name:literal, $build:expr) => {
        #[doc = concat!("Slot definition for `", $name, "`.")]
        #[derive(Debug)]
        pub struct $spec;
        impl PartSpec for $spec {
            type Primitive = CalendarApi;
            type Props = ();
            type State = $state;
            fn slot() -> SlotDefinition<CalendarApi, (), Self::State> {
                $build
            }
        }
        #[doc = concat!("Unstyled `", $name, "` part.")]
        pub type $part = PartElement<$spec>;
        impl $part {
            /// Creates the part.
            #[must_use]
            #[expect(clippy::new_without_default, reason = "a part is always a child")]
            pub fn new() -> Self {
                Self::with_props(())
            }
        }
    };
}
slot!(
    CalendarHeadingPart,
    CalendarHeading,
    CalendarHeadingState,
    "heading",
    SlotDefinition::<CalendarApi, (), _>::new("heading", |s, _| heading(s)).attrs(|s, _| Attrs {
        label: Some(heading(s).label.into()),
        ..Default::default()
    })
);
slot!(
    CalendarWeekdaysPart,
    CalendarWeekdays,
    (),
    "weekdays",
    SlotDefinition::<CalendarApi, (), _>::new("weekdays", |_, _| ()).role(Role::Row)
);
slot!(
    CalendarWeekPart,
    CalendarWeek,
    (),
    "week",
    SlotDefinition::<CalendarApi, (), _>::new("week", |_, _| ()).role(Role::Row)
);
slot!(
    CalendarPreviousPart,
    CalendarPrevious,
    CalendarPreviousState,
    "previous",
    SlotDefinition::<CalendarApi, (), _>::new("previous", |s: &CalendarStore, _| s.step(-1))
        .role(Role::Button)
        .attrs(|s, _| Attrs {
            label: Some("Previous month".into()),
            disabled: s.step(-1).disabled,
            ..Default::default()
        })
        .focusable(|_, _| Focusable::Tab)
        .press(|p, e, _, cx| {
            p.instance.previous(
                press_options(e, CalendarMonthChangeReason::PreviousPress),
                cx,
            );
        })
);
slot!(
    CalendarNextPart,
    CalendarNext,
    CalendarNextState,
    "next",
    SlotDefinition::<CalendarApi, (), _>::new("next", |s: &CalendarStore, _| s.step(1))
        .role(Role::Button)
        .attrs(|s, _| Attrs {
            label: Some("Next month".into()),
            disabled: s.step(1).disabled,
            ..Default::default()
        })
        .focusable(|_, _| Focusable::Tab)
        .press(|p, e, _, cx| {
            p.instance
                .next(press_options(e, CalendarMonthChangeReason::NextPress), cx);
        })
);

fn press_options<R>(e: Press<'_>, why: R) -> CalendarChangeOptions<R> {
    ChangeOptions {
        reason: Some(why),
        event: e.event.cloned().map(InputEvent::Click),
    }
}

macro_rules! selector {
    ($spec:ident, $part:ident, $kind:literal, $name:literal) => {
        slot!(
            $spec,
            $part,
            CalendarSelectState,
            $name,
            SlotDefinition::<CalendarApi, (), _>::new($name, |s, _| select_state(s, $kind))
                // The supplied selector owns the combobox role, focus and keys.
                .attrs(|s, _| Attrs {
                    disabled: s.root.disabled,
                    ..Default::default()
                })
        );
        impl $part {
            /// Requests the month or year chosen by the app's selector.
            pub fn select(
                controller: &CalendarController,
                value: i32,
                event: Option<InputEvent>,
                cx: &mut App,
            ) -> bool {
                let Some(instance) = controller.0.for_action("select") else {
                    return false;
                };
                let state = instance.get();
                if state.root.disabled
                    || !$kind && !(0..=9999).contains(&value)
                    || $kind && !(1..=12).contains(&value)
                {
                    return false;
                }
                let Some(first) = parse_iso_date(&format!("{}-01", state.root.month)) else {
                    return false;
                };
                let (year, month) = if $kind {
                    (first.year(), value)
                } else {
                    (value, i32::from(u8::from(first.month())))
                };
                let month = format!("{year:04}-{month:02}");
                let Some(date) = parse_iso_date(&format!("{month}-01")) else {
                    return false;
                };
                instance.set_month(
                    civil_month(state.options.bounds.clamp(date)),
                    ChangeOptions {
                        reason: Some(CalendarMonthChangeReason::SelectChange),
                        event,
                    },
                    cx,
                )
            }
        }
    };
}
selector!(
    CalendarMonthSelectPart,
    CalendarMonthSelect,
    true,
    "month-select"
);
selector!(
    CalendarYearSelectPart,
    CalendarYearSelect,
    false,
    "year-select"
);

/// Slot definition of one visible month.
#[derive(Debug)]
pub struct CalendarGridPart;
impl PartSpec for CalendarGridPart {
    type Primitive = CalendarApi;
    type Props = CalendarGridProps;
    type State = CalendarGridState;
    fn place(
        mount: crate::parts::Mount<Self>,
        window: &mut Window,
        cx: &mut App,
    ) -> gpui::AnyElement {
        use gpui::StatefulInteractiveElement;
        let instance = Rc::downgrade(&mount.context().instance);
        mount
            .style(|part| {
                part.on_hover(move |hovered, window, cx| {
                    // GPUI also drops hover when keyboard input hides the pointer.
                    if !hovered
                        && !window.last_input_was_keyboard()
                        && let Some(instance) = instance.upgrade()
                    {
                        instance.hover(None, cx);
                    }
                })
            })
            .build(window, cx)
    }

    fn slot() -> SlotDefinition<CalendarApi, CalendarGridProps, CalendarGridState> {
        SlotDefinition::<CalendarApi, CalendarGridProps, _>::new("grid", |s, p| {
            grid_state(s, p.props.offset)
        })
        .role(Role::Grid)
        // Navigation and activation go through key_down on the focused CalendarDay.
        .keys(&[])
        .key(|p| p.offset.to_string().into())
        .props(PropSchema::default().with("offset", PropKind::Number))
        .attrs(|s, p| Attrs {
            label: Some(
                date::format_date(
                    &format!("{}-01", month_at_offset(&s.root.month, p.props.offset)),
                    s.options.locale.as_deref(),
                    Some(DateTimeFormatOptions {
                        month: Some(MonthFormat::Long),
                        year: Some(NumericFormat::Numeric),
                        ..Default::default()
                    }),
                )
                .into(),
            ),
            disabled: s.root.disabled,
            ..Default::default()
        })
    }
}
/// A grid of weeks and days in one month.
pub type CalendarGrid = PartElement<CalendarGridPart>;
impl CalendarGrid {
    /// Creates a grid at a zero-based month offset.
    #[must_use]
    pub fn new(offset: usize) -> Self {
        Self::with_props(CalendarGridProps { offset })
    }
}

/// Slot definition of a weekday header.
#[derive(Debug)]
pub struct CalendarWeekdayPart;
impl PartSpec for CalendarWeekdayPart {
    type Primitive = CalendarApi;
    type Props = CalendarWeekdayProps;
    type State = CalendarWeekdayState;
    fn slot() -> SlotDefinition<CalendarApi, CalendarWeekdayProps, CalendarWeekdayState> {
        SlotDefinition::<CalendarApi, CalendarWeekdayProps, _>::new("weekday", |s, p| {
            let start = s.week_start();
            let index = p.props.index % 7;
            CalendarWeekdayState {
                weekday: (start + index as u32) % 7,
                label: date::weekday_names(
                    s.options.locale.as_deref(),
                    s.options.weekday_format.unwrap_or(WeekdayWidth::Short),
                    start,
                )[index]
                    .clone(),
                name: date::weekday_names(s.options.locale.as_deref(), WeekdayWidth::Long, start)
                    [index]
                    .clone(),
            }
        })
        // Column indices repeat in each visible month.
        .props(PropSchema::default().with("index", PropKind::Number))
        .role(Role::ColumnHeader)
        .attrs(|s, p| Attrs {
            label: Some(
                date::weekday_names(
                    s.options.locale.as_deref(),
                    WeekdayWidth::Long,
                    s.week_start(),
                )[p.props.index % 7]
                    .clone()
                    .into(),
            ),
            ..Default::default()
        })
    }
}
/// A localized weekday column heading.
pub type CalendarWeekday = PartElement<CalendarWeekdayPart>;
impl CalendarWeekday {
    /// Creates the heading at a zero-based column index.
    #[must_use]
    pub fn new(index: usize) -> Self {
        Self::with_props(CalendarWeekdayProps { index })
    }
}

/// Slot definition of an individual date.
#[derive(Debug)]
pub struct CalendarDayPart;
impl PartSpec for CalendarDayPart {
    type Primitive = CalendarApi;
    type Props = CalendarDayProps;
    type State = CalendarDayState;
    // A previously outside day can become the focused day without remounting.
    fn bind(
        p: &PartContext<CalendarApi, CalendarDayProps>,
        _: gpui::SharedString,
        window: &mut Window,
        cx: &mut App,
    ) {
        let handle = p.handle.focus().clone();
        if p.instance
            .pending
            .borrow()
            .as_ref()
            .map(|request| &request.date)
            == Some(&p.props.value)
            && month_of(&p.props.value)
                == month_at_offset(&p.instance.get().root.month, p.props.offset)
        {
            let instance = Rc::downgrade(&p.instance);
            let date = p.props.value.clone();
            window.defer(cx, move |window, cx| {
                if let Some(instance) = instance.upgrade() {
                    let Some(request) = instance.take_pending_day(&date, window) else {
                        return;
                    };
                    if handle.is_rendered(window) {
                        handle.focus(window, cx);
                    } else {
                        *instance.pending.borrow_mut() = Some(request);
                        let instance = Rc::downgrade(&instance);
                        window.on_next_frame(move |window, cx| {
                            if let Some(instance) = instance.upgrade()
                                && let Some(request) = instance.take_pending_day(&date, window)
                            {
                                instance.land(&date, request.keyboard_origin, window, cx);
                            }
                        });
                    }
                }
            });
        }
    }

    fn slot() -> SlotDefinition<CalendarApi, CalendarDayProps, CalendarDayState> {
        SlotDefinition::<CalendarApi, CalendarDayProps, _>::new("day", |s, p| {
            day_state(s, &p.props)
        })
        .props(
            PropSchema::default()
                .with("value", PropKind::String)
                .with("offset", PropKind::Number),
        )
        .key(|p| p.value.clone().into())
        .role(Role::GridCell)
        .attrs(|s, p| {
            let day = day_state(s, &p.props);
            Attrs {
                label: date::is_iso_date(day.date.as_str()).then(|| {
                    date::format_date(&day.date, s.options.locale.as_deref(), None).into()
                }),
                selected: (!day.outside).then_some(day.selected),
                disabled: day.disabled,
                current: day.today.then_some(gpui::accesskit::AriaCurrent::Date),
                ..Default::default()
            }
        })
        .focusable(|s, p| {
            if s.root.disabled
                || month_of(&p.props.value) != month_at_offset(&s.root.month, p.props.offset)
                || parse_iso_date(&p.props.value).is_none_or(|d| !s.options.bounds.contains(d))
            {
                return Focusable::No;
            }
            if s.tab_stop() == p.props.value {
                Focusable::Tab
            } else {
                Focusable::Programmatic
            }
        })
        .press(|p, e, window, cx| {
            let state = p.instance.get();
            let event = e.event.cloned().map(InputEvent::Click);
            if state.root.disabled {
                return;
            }
            let outside =
                month_of(&p.props.value) != month_at_offset(&state.root.month, p.props.offset);
            if !outside {
                p.instance.focus_day(
                    p.props.value.clone(),
                    CalendarFocusedChangeReason::ItemPress,
                    event.clone(),
                    window,
                    cx,
                );
            }
            p.instance.pick(&p.props.value, event.clone(), cx);
            if outside
                && parse_iso_date(&p.props.value).is_some_and(|d| state.options.bounds.contains(d))
            {
                p.instance.focus_day(
                    p.props.value.clone(),
                    CalendarFocusedChangeReason::ItemPress,
                    event,
                    window,
                    cx,
                );
            }
        })
        .on(crate::kernel::On::MouseDown(|p, _, window, _| {
            if parse_iso_date(&p.props.value)
                .is_none_or(|day| !p.instance.get().options.bounds.contains(day))
            {
                window.prevent_default();
            }
        }))
        .on(crate::kernel::On::MouseMove(|p, _, _, cx| {
            p.instance.hover(Some(p.props.value.clone()), cx)
        }))
        .selects(crate::kernel::selects::<CalendarApi, CalendarDayProps>(
            "focused",
            "focused",
            |p| vec![p.props.value.clone().into(), "null".into()],
            |s| {
                s.root
                    .focused
                    .as_ref()
                    .map_or(serde_json::Value::Null, |d| d.as_str().into())
            },
        ))
        .on(crate::kernel::On::CaptureKeyDown(key_down))
        .bind_native(bind_day)
    }
}
/// A date that an app places in a week.
pub type CalendarDay = PartElement<CalendarDayPart>;
impl CalendarDay {
    /// Creates a date in the grid at the given month offset.
    #[must_use]
    pub fn new(date: impl Into<ISODate>, offset: usize) -> Self {
        Self::with_props(CalendarDayProps {
            value: date.into(),
            offset,
        })
    }
}
fn bind_day(
    p: &PartContext<CalendarApi, CalendarDayProps>,
    window: &mut Window,
    cx: &mut App,
) -> Subscription {
    let instance = Rc::downgrade(&p.instance);
    let handle = p.handle.focus().clone();
    let focus = handle.clone();
    let date = p.props.value.clone();
    let subscription = window.on_focus_in(&handle, cx, move |window, cx| {
        let Some(instance) = instance.upgrade() else {
            return;
        };
        if !focus.is_focused(window) {
            return;
        }
        let s = instance.get();
        if s.root.focused.as_ref() == Some(&date) || s.root.disabled {
            return;
        }
        if let Some(previous) = &s.root.focused {
            if !instance.focus_day(
                date.clone(),
                CalendarFocusedChangeReason::FocusIn,
                None,
                window,
                cx,
            ) {
                instance.land(previous, None, window, cx);
            }
        } else {
            instance
                .context
                .store()
                .update(vec!["focused"], false, |s| {
                    s.root.focused = Some(date.clone())
                });
            instance.context.notify(cx);
        }
    });
    let instance = Rc::downgrade(&p.instance);
    let origin = handle.clone();
    let blur = window.on_focus_out(&handle, cx, move |_, _, _| {
        if let Some(instance) = instance.upgrade() {
            let mut pending = instance.pending.borrow_mut();
            if pending
                .as_ref()
                .and_then(|request| request.keyboard_origin.as_ref())
                == Some(&origin)
            {
                pending.take();
            }
        }
    });
    Subscription::new(move || drop((subscription, blur)))
}

fn key_down(
    p: &PartContext<CalendarApi, CalendarDayProps>,
    event: &gpui::KeyDownEvent,
    window: &mut Window,
    cx: &mut App,
) {
    let s = p.instance.get();
    let key = &event.keystroke;
    if s.root.disabled || window.default_prevented() {
        return;
    }
    let input = Some(InputEvent::Key(event.clone()));
    if key.key == "escape" && s.root.anchor.is_some() {
        if p.instance
            .set_anchor(None, input, CalendarAnchorChangeReason::EscapeKey, cx)
        {
            window.prevent_default();
            cx.stop_propagation();
        }
        return;
    }
    if key.modifiers.control || key.modifiers.platform || key.modifiers.alt {
        return;
    }
    let navigation = match key.key.as_str() {
        "enter" | "space" | " " => {
            p.instance.pick(&p.props.value, input, cx);
            window.prevent_default();
            cx.stop_propagation();
            return;
        }
        "left" => CalendarKey::Left,
        "right" => CalendarKey::Right,
        "up" => CalendarKey::Up,
        "down" => CalendarKey::Down,
        "home" => CalendarKey::Home,
        "end" => CalendarKey::End,
        "pageup" => CalendarKey::PageUp,
        "pagedown" => CalendarKey::PageDown,
        _ => return,
    };
    let Some(from) = parse_iso_date(&p.props.value) else {
        return;
    };
    let rtl = s.options.locale.as_deref().is_some_and(|locale| {
        matches!(
            locale.split('-').next(),
            Some("ar" | "he" | "fa" | "ur" | "ps" | "dv" | "yi")
        )
    });
    let to = move_date(
        from,
        navigation,
        key.modifiers.shift,
        rtl,
        weekday(s.week_start()),
        s.options.bounds,
    );
    if to != from
        && let Some(day) = date::to_iso_date(to)
        && p.instance.focus_day(
            day.clone(),
            CalendarFocusedChangeReason::ListNavigation,
            input,
            window,
            cx,
        )
    {
        p.instance.hover(Some(day), cx);
    }
    window.prevent_default();
    cx.stop_propagation();
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "calendar")))]
mod tests {
    use super::*;

    #[test]
    fn calendar_localizes_the_gregorian_day_number_before_the_cutover() {
        let state = CalendarApi::state(&CalendarOptions {
            default_month: Some("1582-10".into()),
            locale: Some("th-TH".into()),
            ..Default::default()
        });
        let day = day_state(
            &state,
            &CalendarDayProps {
                value: "1582-10-14".into(),
                offset: 0,
            },
        );
        assert_eq!(day.label, "14");
    }

    #[test]
    fn calendar_parts_localize_heading_and_grid_and_hide_inner_outside_days() {
        let s = CalendarApi::state(&CalendarOptions {
            default_month: Some("2026-10".into()),
            locale: Some("en-US".into()),
            month_format: Some(NameWidth::Short),
            week_starts_on: Some(1),
            today: Some("2026-10-16".into()),
            fixed_weeks: true,
            show_outside_days: true,
            months: Some(2),
            ..Default::default()
        });
        let view = heading(&s);
        assert_eq!(view.month, "2026-10");
        assert!(view.label.contains("Oct"));
        assert!(view.label.contains("Nov"));
        assert_eq!(view.label.matches("2026").count(), 1);
        let left = grid_state(&s, 0);
        let right = grid_state(&s, 1);
        assert_eq!(left.label, "Oct 2026");
        assert_eq!(left.weekdays, [1, 2, 3, 4, 5, 6, 0]);
        assert_eq!(left.weeks.len(), 6);
        assert_eq!(right.weeks.len(), 6);
        assert!(left.weeks[0][0].outside && !left.weeks[0][0].hidden);
        assert!(left.weeks[5][6].outside && left.weeks[5][6].hidden);
        assert!(right.weeks[0][0].outside && right.weeks[0][0].hidden);
        assert!(right.weeks[5][6].outside && !right.weeks[5][6].hidden);
        let state = day_state(
            &s,
            &CalendarDayProps {
                value: "2026-10-16".into(),
                offset: 0,
            },
        );
        assert_eq!(state.label, "16");
        assert!(state.today && !state.outside);
    }

    #[test]
    fn calendar_parts_name_selectable_months_and_early_years() {
        let s = CalendarApi::state(&CalendarOptions {
            default_month: Some("0007-04".into()),
            locale: Some("en-US".into()),
            min: Some("0007-03-15".into()),
            max: Some("0009-09-01".into()),
            ..Default::default()
        });
        let months = select_state(&s, true);
        assert_eq!(months.value, 4);
        assert_eq!(months.options[0].label, "January");
        assert!(months.options[0].disabled);
        assert!(!months.options[2].disabled);
        let years = select_state(&s, false);
        assert_eq!(
            years
                .options
                .iter()
                .map(|opt| opt.label.as_str())
                .collect::<Vec<_>>(),
            ["7", "8", "9"]
        );
    }

    #[test]
    fn calendar_parts_expose_range_preview_and_unavailable_endpoints() {
        let mut s = CalendarApi::state(&CalendarOptions {
            mode: CalendarMode::Range,
            default_month: Some("2026-10".into()),
            min_days: Some(3),
            max_days: Some(5),
            unavailable: Rc::new(vec![DateMatcher::Date(
                parse_iso_date("2026-10-19").unwrap(),
            )]),
            ..Default::default()
        });
        s.root.anchor = Some("2026-10-16".into());
        s.hover = Some("2026-10-14".into());
        let state = |date: &str| {
            day_state(
                &s,
                &CalendarDayProps {
                    value: date.into(),
                    offset: 0,
                },
            )
        };
        let start = state("2026-10-14");
        assert!(start.selected && start.range_start);
        assert!(state("2026-10-16").range_end);
        assert!(state("2026-10-15").in_range && state("2026-10-15").disabled);
        assert!(state("2026-10-19").unavailable && state("2026-10-19").disabled);
    }
}
