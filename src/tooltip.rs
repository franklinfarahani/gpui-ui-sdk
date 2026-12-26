//! Upstream `components/tooltip/tooltip.ts`.
//! Use [`Tooltip::new`] with a trigger, content and optional arrow.
//! GPUI placement takes a native anchor and draws in the window's deferred
//! layer. There is no DOM portal container.

use crate::{
    kernel::{
        ChangeDetails, ChangeReason, EventDetails, InputEvent, PropKind, PropSchema, dispatch,
    },
    platform::{Align, Anchor, Side},
    popups::{
        PopupContentProps, PopupController, PopupOptions, PopupTriggerProps, TOOLTIP_PRESET,
        TriggerInteraction, create_popup, popup_arrow, popup_content, popup_trigger_with_options,
    },
};
use gpui::{
    AnyElement, App, Div, Element, FocusHandle, InteractiveElement, ParentElement, Pixels,
    SharedString, Styled, Window,
};
use std::{rc::Rc, time::Duration};

/// Imperative access to a tooltip.
pub type TooltipController<P = ()> = PopupController<P>;

/// The operations shared by mounted parts and detached controllers.
pub type TooltipApi<P = ()> = TooltipController<P>;

/// Creates a controller for one tooltip and its triggers.
#[must_use]
#[doc(alias = "createTooltipController")]
pub fn create_tooltip_controller<P>() -> TooltipController<P> {
    create_popup(TOOLTIP_PRESET, None, None)
}

/// Why the tooltip's open state changed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TooltipOpenChangeReason {
    /// The `anchor-hidden` reason.
    #[doc(alias = "anchor-hidden")]
    AnchorHidden,
    /// The `back` reason.
    #[doc(alias = "back")]
    Back,
    /// The `close-press` reason.
    #[doc(alias = "close-press")]
    ClosePress,
    /// The `escape-key` reason.
    #[doc(alias = "escape-key")]
    EscapeKey,
    /// The `focus-out` reason.
    #[doc(alias = "focus-out")]
    FocusOut,
    /// The `imperative` reason.
    #[doc(alias = "imperative")]
    Imperative,
    /// The `outside-press` reason.
    #[doc(alias = "outside-press")]
    OutsidePress,
    /// The `trigger-focus` reason.
    #[doc(alias = "trigger-focus")]
    TriggerFocus,
    /// The `trigger-hover` reason.
    #[doc(alias = "trigger-hover")]
    TriggerHover,
    /// The `trigger-press` reason.
    #[doc(alias = "trigger-press")]
    TriggerPress,
    /// The `window-blur` reason.
    #[doc(alias = "window-blur")]
    WindowBlur,
}

impl From<ChangeReason> for TooltipOpenChangeReason {
    fn from(reason: ChangeReason) -> Self {
        match reason {
            ChangeReason::AnchorHidden => Self::AnchorHidden,
            ChangeReason::Back => Self::Back,
            ChangeReason::ClosePress => Self::ClosePress,
            ChangeReason::EscapeKey => Self::EscapeKey,
            ChangeReason::FocusOut => Self::FocusOut,
            ChangeReason::OutsidePress => Self::OutsidePress,
            ChangeReason::TriggerFocus => Self::TriggerFocus,
            ChangeReason::TriggerHover => Self::TriggerHover,
            ChangeReason::TriggerPress => Self::TriggerPress,
            ChangeReason::WindowBlur => Self::WindowBlur,
            _ => Self::Imperative,
        }
    }
}

/// Why the tooltip's payload state changed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TooltipPayloadChangeReason {
    /// The `imperative` reason.
    #[doc(alias = "imperative")]
    Imperative,
    /// The `trigger-focus` reason.
    #[doc(alias = "trigger-focus")]
    TriggerFocus,
    /// The `trigger-hover` reason.
    #[doc(alias = "trigger-hover")]
    TriggerHover,
    /// The `trigger-press` reason.
    #[doc(alias = "trigger-press")]
    TriggerPress,
}

impl From<ChangeReason> for TooltipPayloadChangeReason {
    fn from(reason: ChangeReason) -> Self {
        match reason {
            ChangeReason::TriggerFocus => Self::TriggerFocus,
            ChangeReason::TriggerHover => Self::TriggerHover,
            ChangeReason::TriggerPress => Self::TriggerPress,
            _ => Self::Imperative,
        }
    }
}

type OpenChanged = Rc<dyn Fn(bool, &mut ChangeDetails<TooltipOpenChangeReason, InputEvent>)>;
type PayloadChanged<P> =
    Rc<dyn Fn(Option<&P>, &mut ChangeDetails<TooltipPayloadChangeReason, InputEvent>)>;

/// Whether the tooltip names or describes its trigger.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TooltipType {
    /// Use the tooltip text as the accessible name.
    Label,
    /// Use the tooltip text as the accessible description.
    Description,
}

/// Settings for a tooltip.
#[derive(Clone)]
pub struct TooltipOptions<P = ()> {
    /// The owner's open state for a controlled card.
    pub open: Option<bool>,
    /// Whether an uncontrolled card starts open.
    #[doc(alias = "defaultOpen")]
    pub default_open: bool,
    /// The delay before pointer hover or keyboard focus opens the tooltip.
    pub delay: Option<Duration>,
    /// The time before leaving the trigger and card closes it.
    #[doc(alias = "closeDelay")]
    pub close_delay: Option<Duration>,
    /// Duration of the app's native tooltip transition after the open state changes.
    /// The closing content remains mounted until this interval ends.
    pub transition_duration: Duration,
    /// Prevents preview opening while keeping the trigger usable.
    pub disabled: bool,
    /// Receives a cancelable open state proposal.
    #[doc(alias = "onOpenChange")]
    pub on_open_change: Option<OpenChanged>,
    /// Receives the state once opening or closing settles.
    #[doc(alias = "onOpenChangeComplete")]
    pub on_open_change_complete: Option<Rc<dyn Fn(bool)>>,
    /// Receives a cancelable payload proposal.
    #[doc(alias = "onPayloadChange")]
    pub on_payload_change: Option<PayloadChanged<P>>,
    /// Connects the root and its external triggers.
    pub controller: Option<TooltipController<P>>,
    /// Whether pressing can both open and close the tooltip.
    pub toggleable: bool,
    /// Whether a press closes a visible tooltip.
    #[doc(alias = "closeOnPress")]
    pub close_on_press: bool,
    /// Whether the text names or describes the trigger.
    pub r#type: Option<TooltipType>,
    /// Shortcut displayed alongside the text. This does not register a binding.
    pub shortcut: Option<SharedString>,
    /// Enables diagnostics.
    pub debug: bool,
}

impl<P> Default for TooltipOptions<P> {
    fn default() -> Self {
        Self {
            open: None,
            default_open: false,
            delay: None,
            close_delay: None,
            transition_duration: Duration::ZERO,
            disabled: false,
            on_open_change: None,
            on_open_change_complete: None,
            on_payload_change: None,
            controller: None,
            toggleable: false,
            close_on_press: true,
            shortcut: None,
            r#type: None,
            debug: false,
        }
    }
}

impl<P> std::fmt::Debug for TooltipOptions<P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TooltipOptions")
            .field("open", &self.open)
            .field("default_open", &self.default_open)
            .field("delay", &self.delay)
            .field("close_delay", &self.close_delay)
            .field("disabled", &self.disabled)
            .field("debug", &self.debug)
            .finish_non_exhaustive()
    }
}

/// The underlying tooltip primitive.
#[derive(Debug)]
pub struct TooltipPrimitive;

impl TooltipPrimitive {
    /// The root's option schema.
    #[must_use]
    pub fn options() -> PropSchema {
        PropSchema::default()
            .with("open", PropKind::Boolean)
            .with("defaultOpen", PropKind::Boolean)
            .with("delay", PropKind::Number)
            .with("closeDelay", PropKind::Number)
            .with("disabled", PropKind::Boolean)
            .with("toggleable", PropKind::Boolean)
            .with("closeOnPress", PropKind::Boolean)
            .with("type", PropKind::String)
            .with("shortcut", PropKind::String)
            .with("onOpenChange", PropKind::Callback)
            .with("onOpenChangeComplete", PropKind::Callback)
            .with("onPayloadChange", PropKind::Callback)
            .with("controller", PropKind::Value)
            .with("debug", PropKind::Boolean)
    }

    /// Slots in the primitive.
    #[must_use]
    pub const fn slots() -> [&'static str; 4] {
        ["trigger", "content", "arrow", "shortcut"]
    }
}

/// The behavior instance shared by a tooltip's slots.
#[derive(Debug)]
pub struct Tooltip<P = ()> {
    api: TooltipApi<P>,
    shortcut: std::cell::RefCell<Option<SharedString>>,
}

impl<P: Clone + PartialEq + 'static> Tooltip<P> {
    /// Creates a root, attaching the initial options and optional controller.
    #[must_use]
    pub fn new(options: TooltipOptions<P>, window: &mut Window, cx: &mut App) -> Self {
        let api = options.controller.clone().unwrap_or_else(|| {
            create_popup(TOOLTIP_PRESET, options.open, Some(options.default_open))
        });
        if options.open.is_none() && options.default_open && !api.is_open() {
            api.configure(
                PopupOptions {
                    open: Some(true),
                    ..PopupOptions::default()
                },
                window,
                cx,
            );
        }
        let card = Self {
            api,
            shortcut: Default::default(),
        };
        card.configure(options, window, cx);
        card
    }

    /// Reconciles the options and controlled open state on a subsequent render.
    pub fn configure(&self, options: TooltipOptions<P>, window: &mut Window, cx: &mut App) {
        self.api
            .reconcile_trigger_policy(options.disabled, false, window);
        if *self.shortcut.borrow() != options.shortcut {
            window.refresh();
        }
        self.api.set_tooltip_interaction(TriggerInteraction {
            toggleable: options.toggleable,
            close_on_press: options.close_on_press,
            hint_keys: options.shortcut.clone(),
            tooltip_labels_trigger: options.r#type.map(|mode| mode == TooltipType::Label),
            ..Default::default()
        });
        self.shortcut.replace(options.shortcut);
        let on_open_change = options.on_open_change.map(|callback| {
            Rc::new(
                move |open: bool, details: &mut crate::popups::PopupOpenChangeDetails<'_>| {
                    if dispatch(
                        &open,
                        EventDetails {
                            reason: details.reason.into(),
                            event: details.event.clone(),
                            source: details.source,
                        },
                        |open, typed| callback(*open, typed),
                    ) {
                        details.cancel();
                    }
                },
            ) as Rc<crate::popups::OnOpenChange>
        });
        let on_payload_change = options.on_payload_change.map(|callback| {
            Rc::new(
                move |payload: Option<&P>,
                      details: &mut ChangeDetails<ChangeReason, InputEvent>| {
                    if dispatch(
                        &payload,
                        EventDetails {
                            reason: details.reason.into(),
                            event: details.event.clone(),
                            source: details.source,
                        },
                        |payload, typed| callback(*payload, typed),
                    ) {
                        details.cancel();
                    }
                },
            ) as Rc<crate::popups::OnPayloadChange<P>>
        });
        self.api.rules(Rc::new(crate::popups::PopupRules {
            enter_duration: options.transition_duration,
            accept: None,
            changed: Rc::new(|_, _, _| {}),
            child_active: Rc::new(|| false),
        }));
        self.api.configure(
            PopupOptions {
                open: options.open,
                disabled: options.disabled,
                delay: options.delay,
                close_delay: options.close_delay,
                exit_duration: options.transition_duration,
                on_open_change,
                on_payload_change,
                on_open_change_complete: options.on_open_change_complete,
                ..PopupOptions::default()
            },
            window,
            cx,
        );
    }

    /// Returns the operations shared by the root, slots and external triggers.
    #[must_use]
    pub fn api(&self) -> &TooltipApi<P> {
        &self.api
    }
}

/// Options for a trigger.
#[derive(Clone, Debug)]
pub struct TooltipTriggerProps<P = ()> {
    /// The accessible name the trigger already has. If omitted, the
    /// trigger's authored accessibility label is used when available.
    pub label: Option<SharedString>,
    /// Text to expose as its name or description. GPUI elements cannot
    /// recover arbitrary descendant text from another render closure.
    pub text: Option<SharedString>,
    /// Data this trigger passes to the tooltip.
    pub payload: Option<P>,
    /// Connects an external trigger to its root.
    pub controller: Option<TooltipController<P>>,
}

impl<P> Default for TooltipTriggerProps<P> {
    fn default() -> Self {
        Self {
            label: None,
            text: None,
            payload: None,
            controller: None,
        }
    }
}

/// A trigger's render state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TooltipTriggerState {
    /// Whether this trigger owns the open card.
    pub open: bool,
}

/// The trigger slot. The app supplies its element, usually a link.
#[derive(Debug)]
pub struct TooltipTrigger;

impl TooltipTrigger {
    /// Binds the trigger to a root or the controller named in its props.
    #[allow(clippy::too_many_arguments)]
    pub fn bind<
        P: Clone + PartialEq + 'static,
        E: Element + InteractiveElement + ParentElement + Styled,
    >(
        card: Option<&Tooltip<P>>,
        id: SharedString,
        focus: FocusHandle,
        anchor: Option<Anchor>,
        props: TooltipTriggerProps<P>,
        window: &mut Window,
        cx: &mut App,
        render: impl FnOnce(TooltipTriggerState) -> E,
    ) -> AnyElement {
        let controller = props.controller.as_ref().or_else(|| card.map(Tooltip::api));
        let Some(controller) = controller else {
            return render(TooltipTriggerState { open: false }).into_any();
        };
        let mut interaction = controller.tooltip_interaction();
        let popup = controller.state();
        let active = popup.trigger.as_ref().is_none_or(|trigger| trigger == &id);
        let element = render(TooltipTriggerState {
            open: popup.open && active,
        });
        let mut authored = gpui::accesskit::Node::new(gpui::Role::Unknown);
        element.write_a11y_info(&mut authored);
        let mut label = props.label.filter(|label| !label.trim().is_empty());
        let has_name = label.is_some()
            || authored
                .label()
                .is_some_and(|label| !label.trim().is_empty());
        if interaction.tooltip_labels_trigger.unwrap_or(!has_name) {
            label = props.text.or(label);
        } else if active {
            interaction.description = props.text;
        }
        popup_trigger_with_options(
            controller,
            id,
            focus,
            anchor,
            PopupTriggerProps {
                payload: props.payload,
                disabled: false,
                focusable_when_disabled: true,
                label,
            },
            interaction,
            window,
            cx,
            move |_| element,
        )
    }
}

/// Position and lifetime options for the tooltip's content.
#[derive(Clone, Debug, Default)]
pub struct TooltipContentProps {
    /// Placement side. Defaults to top.
    pub side: Option<Side>,
    /// How the content aligns with the trigger. Defaults to center.
    pub align: Option<Align>,
    /// Gap between trigger and content. Defaults to four pixels.
    #[doc(alias = "sideOffset")]
    pub side_offset: Option<Pixels>,
    /// Shift along the trigger.
    #[doc(alias = "alignOffset")]
    pub align_offset: Option<Pixels>,
    /// Space to leave around the window's edges.
    #[doc(alias = "collisionPadding")]
    pub collision_padding: Option<Pixels>,
    /// Space to leave between the arrow and content corners.
    #[doc(alias = "arrowPadding")]
    pub arrow_padding: Option<Pixels>,
    /// Overrides the trigger's measured anchor.
    pub anchor: Option<Anchor>,
    /// Keeps content mounted and hidden while closed.
    #[doc(alias = "keepMounted")]
    pub keep_mounted: bool,
}

/// The state exposed to a content renderer.
#[derive(Clone, Debug)]
pub struct TooltipContentState<P = ()> {
    /// Whether the tooltip is open.
    pub open: bool,
    /// Whether a warm tooltip group skipped the hover delay.
    pub instant: bool,
    /// The last payload provided by a trigger or controller.
    pub payload: Option<P>,
}

/// The interactive content slot.
#[derive(Debug)]
pub struct TooltipContent;

impl TooltipContent {
    /// Binds app content to the shared preview behavior and positioning.
    pub fn bind<P: Clone + PartialEq + 'static>(
        card: &Tooltip<P>,
        focus: FocusHandle,
        props: TooltipContentProps,
        window: &mut Window,
        cx: &mut App,
        render: impl Fn(TooltipContentState<P>) -> Div + 'static,
    ) -> Option<AnyElement> {
        let instant = card.api().instant();
        popup_content(
            card.api(),
            focus,
            PopupContentProps {
                side: Some(props.side.unwrap_or(Side::Top)),
                align: Some(props.align.unwrap_or(Align::Center)),
                side_offset: Some(props.side_offset.unwrap_or(gpui::px(4.))),
                align_offset: props.align_offset,
                collision_padding: props.collision_padding,
                arrow_padding: props.arrow_padding,
                anchor: props.anchor,
                keep_mounted: props.keep_mounted,
                ..PopupContentProps::default()
            },
            window,
            cx,
            move |state| {
                render(TooltipContentState {
                    open: state.open,
                    instant,
                    payload: state.payload,
                })
            },
        )
    }
}

/// The state exposed to an arrow renderer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TooltipArrowState {
    /// Whether the tooltip is open.
    pub open: bool,
}

/// The arrow slot.
#[derive(Debug)]
pub struct TooltipArrow;

impl TooltipArrow {
    /// Renders the app's arrow with its current open state.
    pub fn bind<P: Clone + PartialEq + 'static>(
        card: &Tooltip<P>,
        render: impl FnOnce(TooltipArrowState) -> AnyElement,
    ) -> AnyElement {
        popup_arrow(card.api(), |state| {
            render(TooltipArrowState { open: state.open })
        })
    }
}

/// Overrides the displayed shortcut.
#[derive(Clone, Debug, Default)]
pub struct TooltipShortcutProps {
    /// Keys to show in place of the inherited shortcut.
    pub shortcut: Option<SharedString>,
}

/// Resolved shortcut display state.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TooltipShortcutState {
    /// Shortcut formatted for the current platform.
    pub text: String,
}

/// Renders a shortcut hint in an app-provided element.
#[derive(Debug)]
pub struct TooltipShortcut;

impl TooltipShortcut {
    /// Resolves an explicit shortcut before consulting the owning part.
    pub fn bind<P>(
        root: &Tooltip<P>,
        props: TooltipShortcutProps,
        cx: &App,
        render: impl FnOnce(TooltipShortcutState) -> AnyElement,
    ) -> Option<AnyElement> {
        let keys = props.shortcut.or_else(|| root.shortcut.borrow().clone())?;
        let platform = if crate::platform::is_apple(cx) {
            crate::platform::ShortcutPlatform::Apple
        } else {
            crate::platform::ShortcutPlatform::Other
        };
        Some(crate::popups::shortcut_hint(render(TooltipShortcutState {
            text: crate::platform::format_shortcut(&keys, platform),
        })))
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "tooltip")))]
mod tests;

/// The tooltip arrow slot.
#[doc(alias = "tooltipArrow")]
pub const TOOLTIP_ARROW: TooltipArrow = TooltipArrow;
/// The tooltip shortcut slot.
#[doc(alias = "tooltipShortcut")]
pub const TOOLTIP_SHORTCUT: TooltipShortcut = TooltipShortcut;
