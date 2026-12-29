use super::*;
use crate::{
    input::{Input, InputController, create_input_controller},
    platform::{Align, Anchor, Side, VirtualAnchor},
    popups::{
        PopupContentProps, PopupFocusTarget, PopupTriggerProps, TriggerInteraction,
        popup_content_with_focus, popup_trigger_with_options, popup_viewport,
    },
};
use gpui::{
    AnyElement, Div, Element, ElementId, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, div, px,
};

/// The picker calendar's heading slot.
pub type DatePickerHeading = crate::calendar::CalendarHeading;
/// The picker calendar's heading state.
pub type DatePickerHeadingState = crate::calendar::CalendarHeadingState;
/// The picker calendar's previous button.
pub type DatePickerPrevious = crate::calendar::CalendarPrevious;
/// The picker calendar's previous button state.
pub type DatePickerPreviousState = crate::calendar::CalendarPreviousState;
/// The picker calendar's next button.
pub type DatePickerNext = crate::calendar::CalendarNext;
/// The picker calendar's next button state.
pub type DatePickerNextState = crate::calendar::CalendarNextState;
/// The picker calendar's month select slot.
pub type DatePickerMonthSelect = crate::calendar::CalendarMonthSelect;
/// The picker calendar's month select state.
pub type DatePickerMonthSelectState = crate::calendar::CalendarMonthSelectState;
/// The picker calendar's year select slot.
pub type DatePickerYearSelect = crate::calendar::CalendarYearSelect;
/// The picker calendar's year select state.
pub type DatePickerYearSelectState = crate::calendar::CalendarYearSelectState;
/// The picker calendar's month grid slot.
pub type DatePickerGrid = crate::calendar::CalendarGrid;
/// The picker calendar's grid options.
pub type DatePickerGridProps = crate::calendar::CalendarGridProps;
/// The picker calendar's grid render state.
pub type DatePickerGridState = crate::calendar::CalendarGridState;
/// The picker calendar's weekday headings row.
pub type DatePickerWeekdays = crate::calendar::CalendarWeekdays;
/// One weekday heading in the picker calendar.
pub type DatePickerWeekday = crate::calendar::CalendarWeekday;
/// Identifies a weekday heading.
pub type DatePickerWeekdayProps = crate::calendar::CalendarWeekdayProps;
/// State supplied to a weekday heading.
pub type DatePickerWeekdayState = crate::calendar::CalendarWeekdayState;
/// One week in the picker calendar.
pub type DatePickerWeek = crate::calendar::CalendarWeek;
/// A day in the picker calendar.
pub type DatePickerDay = crate::calendar::CalendarDay;
/// Identifies a calendar day.
pub type DatePickerDayProps = crate::calendar::CalendarDayProps;
/// State supplied to a calendar day.
pub type DatePickerDayState = crate::calendar::CalendarDayState;

/// Selects which endpoint an input edits.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct DatePickerInputProps {
    /// Edits the end date instead of the start.
    pub end: bool,
}

/// State for an input.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DatePickerInputState {
    /// Whether the typed text or committed date is invalid.
    pub invalid: bool,
    /// Whether interaction is disabled.
    pub disabled: bool,
    /// Whether text changes are disabled.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
}

struct InputBinding {
    focus: FocusHandle,
    _blur: Subscription,
    input: InputController,
}

/// The native text input used to type dates.
#[derive(Debug)]
pub struct DatePickerInput;

impl DatePickerInput {
    /// Binds a text input with locale-aware date commits on Enter and blur.
    ///
    /// The app supplies a stable ID and can set label, style and other native
    /// text input properties with the renderer.
    pub fn bind(
        card: &DatePicker,
        id: impl Into<ElementId>,
        props: DatePickerInputProps,
        window: &mut Window,
        cx: &mut App,
        render: impl FnOnce(Input, DatePickerInputState) -> Input,
    ) -> AnyElement {
        let id = id.into();
        let end = props.end;
        let api = card.api.clone();
        let binding = window.use_keyed_state(format!("date-input-{id:?}"), cx, |window, cx| {
            let api = api.clone();
            let focus = cx.focus_handle();
            let blur = window.on_focus_out(&focus, cx, move |_, window, cx| {
                api.commit_input(end, None, window, cx);
            });
            InputBinding {
                focus,
                _blur: blur,
                input: create_input_controller(),
            }
        });
        let state = api.model.borrow().as_ref().map_or(
            DatePickerInputState {
                invalid: false,
                disabled: true,
                read_only: true,
            },
            |model| DatePickerInputState {
                invalid: model.invalid_at(end),
                disabled: model.disabled(),
                read_only: model.options.read_only,
            },
        );
        let input_control = binding.read(cx).input.clone();
        if let Some(model) = api.model.borrow_mut().as_mut() {
            model.inputs[usize::from(end)] = Some(input_control.clone());
        }
        let edit = api.clone();
        let input = Input::new()
            .controller(&input_control)
            .value(api.display(end))
            .disabled(state.disabled)
            .required(
                api.model
                    .borrow()
                    .as_ref()
                    .is_some_and(|model| model.options.required),
            )
            .read_only(state.read_only)
            .on_value_change(move |text, _, window, _| edit.input(end, text.to_string(), window));
        let bounds = api
            .model
            .borrow()
            .as_ref()
            .map(|model| model.input_bounds.clone());
        let focus = binding.read(cx).focus.clone();
        let input = render(input, state).embedded();
        if !end && let Some(label) = input.configured_label() {
            let _ = api.label.set(label);
        }
        div()
            .on_children_prepainted(move |children, _, _| {
                if !end && let Some(bounds) = &bounds {
                    bounds.set(children.first().copied());
                }
            })
            .id(id)
            .track_focus(&focus)
            .on_key_down(move |event, window, cx| {
                if window.default_prevented() || state.disabled {
                    return;
                }
                let key = &event.keystroke.key;
                let input = Some(InputEvent::Key(event.clone()));
                if key == "enter" {
                    api.commit_input(end, input, window, cx);
                    window.prevent_default();
                    cx.stop_propagation();
                } else if matches!(key.as_ref(), "down" | "arrowdown")
                    && event.keystroke.modifiers.alt
                    && !api.is_open()
                {
                    api.set_open(
                        true,
                        DatePickerChangeOptions {
                            event: input,
                            ..Default::default()
                        },
                        window,
                        cx,
                    );
                    window.prevent_default();
                    cx.stop_propagation();
                }
            })
            .relative()
            .child(input)
            .into_any_element()
    }
}

/// What a trigger renderer receives.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DatePickerTriggerState {
    /// Whether the calendar is open.
    pub open: bool,
    /// Whether the trigger is disabled.
    pub disabled: bool,
}

/// The trigger that opens the calendar.
#[derive(Debug)]
pub struct DatePickerTrigger;

impl DatePickerTrigger {
    /// Binds an app-supplied trigger element.
    pub fn bind<E: Element + InteractiveElement + ParentElement + Styled>(
        card: &DatePicker,
        id: SharedString,
        focus: FocusHandle,
        window: &mut Window,
        cx: &mut App,
        render: impl FnOnce(DatePickerTriggerState) -> E,
    ) -> AnyElement {
        let disabled = card
            .api
            .model
            .borrow()
            .as_ref()
            .is_none_or(|model| model.disabled());
        popup_trigger_with_options(
            &card.api.popup,
            id,
            focus,
            None,
            PopupTriggerProps {
                disabled,
                label: card.api.model.borrow().as_ref().map(|model| {
                    let format =
                        |day: &str| date::format_date(day, model.options.locale.as_deref(), None);
                    match &model.value {
                        DatePickerValue::Single(day) => {
                            format!("Choose date, {}", format(day)).into()
                        }
                        DatePickerValue::Range([start, end]) => {
                            format!("Choose dates, {} to {}", format(start), format(end)).into()
                        }
                        DatePickerValue::None if model.options.mode == DatePickerMode::Range => {
                            "Choose dates".into()
                        }
                        DatePickerValue::None => "Choose date".into(),
                    }
                }),
                ..Default::default()
            },
            TriggerInteraction {
                press: true,
                ..Default::default()
            },
            window,
            cx,
            |state| {
                render(DatePickerTriggerState {
                    open: state.open,
                    disabled: state.disabled,
                })
            },
        )
    }
}

/// Options for the popup that holds the calendar.
#[derive(Clone, Debug, Default)]
pub struct DatePickerContentProps {
    /// Placement side. Defaults to bottom.
    pub side: Option<Side>,
    /// Anchor alignment. Defaults to start.
    pub align: Option<Align>,
    /// Gap from the anchor in pixels.
    #[doc(alias = "sideOffset")]
    pub side_offset: Option<Pixels>,
    /// Shift along the anchor.
    #[doc(alias = "alignOffset")]
    pub align_offset: Option<Pixels>,
    /// Space to leave around the window.
    #[doc(alias = "collisionPadding")]
    pub collision_padding: Option<Pixels>,
    /// Space to leave around arrow corners.
    #[doc(alias = "arrowPadding")]
    pub arrow_padding: Option<Pixels>,
    /// Overrides the input or trigger used to anchor the popup.
    pub anchor: Option<Anchor>,
    /// Where focus goes on close.
    #[doc(alias = "finalFocus")]
    pub final_focus: Option<PopupFocusTarget>,
    /// Whether content stays mounted while closed.
    #[doc(alias = "keepMounted")]
    pub keep_mounted: bool,
}

/// State exposed to the popup renderer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DatePickerContentState {
    /// Whether the popup is open.
    pub open: bool,
    /// The actual popup presentation.
    pub presentation: Presentation,
}

/// The content slot that presents the calendar.
#[derive(Debug)]
pub struct DatePickerContent;

impl DatePickerContent {
    /// Binds the popup and scopes calendar slots under the provided calendar.
    pub fn bind(
        card: &DatePicker,
        focus: FocusHandle,
        props: DatePickerContentProps,
        window: &mut Window,
        cx: &mut App,
        render: impl Fn(DatePickerContentState, Calendar) -> Div + 'static,
    ) -> Option<AnyElement> {
        let card = DatePicker {
            api: card.api.clone(),
            window: card.window,
        };
        let popup = card.api.popup.clone();
        let anchor = props.anchor.or_else(|| {
            let bounds = card.api.model.borrow().as_ref()?.input_bounds.clone();
            bounds.get()?;
            Some(VirtualAnchor::Rect(Rc::new(move || bounds.get().unwrap_or_default())).into())
        });
        if popup.is_open() {
            let model = Rc::downgrade(&card.api.model);
            let calendar = card.api.calendar.clone();
            window.defer(cx, move |_, cx| {
                let Some(state) = model.upgrade() else { return };
                let anchor = state
                    .borrow()
                    .as_ref()
                    .and_then(|state| state.anchor.clone());
                calendar.sync_anchor(anchor, cx);
                calendar.set_pick_hook(Rc::new(move |event| {
                    if let Some(model) = model.upgrade()
                        && let Some(model) = model.borrow_mut().as_mut()
                    {
                        model.anchor = None;
                        model.drafts = Default::default();
                        model.invalid = Default::default();
                        model.close_after_pick = model.options.close_on_select;
                        model.picked = event;
                    }
                }));
            });
        }
        let calendar = card.api.calendar.clone();
        let panel = focus.clone();
        popup_content_with_focus(
            &popup,
            focus,
            PopupContentProps {
                side: Some(props.side.unwrap_or(Side::Bottom)),
                align: Some(props.align.unwrap_or(Align::Start)),
                side_offset: Some(props.side_offset.unwrap_or(px(4.))),
                align_offset: props.align_offset,
                collision_padding: props.collision_padding,
                arrow_padding: props.arrow_padding,
                anchor,
                final_focus: props.final_focus,
                keep_mounted: props.keep_mounted,
                ..Default::default()
            },
            move || calendar.preferred_day_focus().or(Some(panel)),
            window,
            cx,
            move |state| {
                render(
                    DatePickerContentState {
                        open: state.open,
                        presentation: state.presentation,
                    },
                    card.calendar(),
                )
            },
        )
    }
}

/// The optional sheet viewport.
#[derive(Debug)]
pub struct DatePickerViewport;

impl DatePickerViewport {
    /// Wraps standalone sheet content. The content slot already supplies this viewport.
    pub fn bind(presentation: Presentation, element: impl gpui::IntoElement) -> gpui::AnyElement {
        popup_viewport(presentation, element)
    }
}

/// Locale-specific hint text.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DatePickerHintState {
    /// The format pattern shown when no date is typed.
    pub placeholder: String,
    /// A localized example of a date.
    pub example: String,
}

/// The hint slot.
#[derive(Debug)]
pub struct DatePickerHint;

impl DatePickerHint {
    /// Passes the current locale's pattern and example to the renderer.
    pub fn bind(
        card: &DatePicker,
        render: impl FnOnce(DatePickerHintState) -> AnyElement,
    ) -> AnyElement {
        let pattern = date::date_pattern(
            card.api
                .model
                .borrow()
                .as_ref()
                .and_then(|model| model.options.locale.as_deref()),
        );
        render(DatePickerHintState {
            placeholder: pattern.placeholder,
            example: pattern.example,
        })
    }
}

/// State for the clear control.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DatePickerClearState {
    /// Whether there is no committed selection.
    pub empty: bool,
    /// Whether clearing is disabled.
    pub disabled: bool,
}

/// The clear button slot.
#[derive(Debug)]
pub struct DatePickerClear;

impl DatePickerClear {
    /// Binds the clear action to an app-supplied button.
    pub fn bind<E: Element + InteractiveElement + StatefulInteractiveElement>(
        card: &DatePicker,
        render: impl FnOnce(DatePickerClearState) -> E,
    ) -> AnyElement {
        let state = card.state();
        let empty = state.value == DatePickerValue::None
            && card
                .api
                .model
                .borrow()
                .as_ref()
                .is_none_or(|model| model.anchor.is_none());
        let state = DatePickerClearState {
            empty,
            disabled: state.disabled || state.read_only,
        };
        let api = card.api.clone();
        native_date_button(render(state), state.disabled, move |event, window, cx| {
            api.clear(
                DatePickerChangeOptions {
                    reason: Some(DatePickerValueChangeReason::ClearPress),
                    event: Some(event),
                },
                window,
                cx,
            );
            let input = api
                .model
                .borrow()
                .as_ref()
                .and_then(|model| model.inputs[0].clone());
            if let Some(input) = input {
                input.focus(window, cx);
            }
        })
    }
}

/// Value selected by a preset.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DatePickerPresetProps {
    /// The preset's date or range.
    pub value: DatePickerValue,
}

/// State for a preset button.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DatePickerPresetState {
    /// Whether its value is the current selection.
    pub selected: bool,
    /// Whether its value cannot be picked.
    pub disabled: bool,
}

/// The preset button slot.
#[derive(Debug)]
pub struct DatePickerPreset;

impl DatePickerPreset {
    /// Binds selection of a preset to an app-supplied button.
    pub fn bind<E: Element + InteractiveElement + StatefulInteractiveElement>(
        card: &DatePicker,
        props: DatePickerPresetProps,
        render: impl FnOnce(DatePickerPresetState) -> E,
    ) -> AnyElement {
        let state = DatePickerPresetState {
            selected: card.api.get_value() == props.value.clone().normalized(card.state().mode),
            disabled: card
                .api
                .model
                .borrow()
                .as_ref()
                .is_none_or(|model| !model.accepts(&props.value)),
        };
        let api = card.api.clone();
        let button = render(state).aria_toggled(state.selected.into());
        native_date_button(button, state.disabled, move |event, window, cx| {
            let (enabled, close) = api.model.borrow().as_ref().map_or((false, false), |model| {
                (model.accepts(&props.value), model.options.close_on_select)
            });
            if !enabled {
                return;
            }
            api.set_value(
                props.value.clone(),
                DatePickerChangeOptions {
                    reason: Some(DatePickerValueChangeReason::PresetPress),
                    event: Some(event.clone()),
                },
                window,
                cx,
            );
            if close {
                api.close(
                    DatePickerChangeOptions {
                        reason: Some(DatePickerOpenChangeReason::PresetPress),
                        event: Some(event),
                    },
                    window,
                    cx,
                );
            }
        })
    }
}

fn native_date_button<E: Element + InteractiveElement + StatefulInteractiveElement>(
    element: E,
    disabled: bool,
    activate: impl Fn(InputEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let element = element.role(Role::Button);
    if disabled {
        return element
            .tab_stop(false)
            .a11y_synthetic_children(|tree| tree.parent_node().set_disabled())
            .into_any();
    }
    let activate = Rc::new(activate);
    let enter = activate.clone();
    element.tab_stop(true).on_key_down(move |event, window, cx| {
        if !window.default_prevented() && event.keystroke.key == "enter"
            && !event.keystroke.modifiers.modified() && !event.is_held
        {
            enter(InputEvent::Key(event.clone()), window, cx);
            window.prevent_default();
            cx.stop_propagation();
        }
    }).on_click(move |event, window, cx| {
        if !window.default_prevented()
            && !matches!(event, gpui::ClickEvent::Keyboard(click) if click.button == gpui::KeyboardButton::Enter)
        {
            activate(InputEvent::Click(event.clone()), window, cx);
        }
    }).into_any()
}
