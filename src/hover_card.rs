//! Upstream `components/hover-card/hover-card.ts`.
//! Use [`HoverCard::new`] with a trigger, content and optional arrow.
//! GPUI placement takes a native anchor and draws in the window's deferred
//! layer. There is no DOM portal container.

use crate::{
    kernel::{
        ChangeDetails, ChangeReason, EventDetails, InputEvent, PropKind, PropSchema, dispatch,
    },
    platform::{Align, Anchor, Side},
    popups::{
        HOVER_CARD_PRESET, PopupContentProps, PopupController, PopupOptions, PopupTriggerProps,
        create_popup, popup_arrow, popup_content, popup_trigger,
    },
};
use gpui::{
    AnyElement, App, Div, Element, FocusHandle, InteractiveElement, ParentElement, Pixels,
    SharedString, Styled, Window,
};
use std::{rc::Rc, time::Duration};

/// Imperative access to a hover card.
pub type HoverCardController<P = ()> = PopupController<P>;

/// The operations shared by mounted parts and detached controllers.
pub type HoverCardApi<P = ()> = HoverCardController<P>;

/// Creates a controller for one hover card and its triggers.
#[must_use]
#[doc(alias = "createHoverCardController")]
pub fn create_hover_card_controller<P>() -> HoverCardController<P> {
    create_popup(HOVER_CARD_PRESET, None, None)
}

/// Why the card's open state changed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HoverCardOpenChangeReason {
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

impl From<ChangeReason> for HoverCardOpenChangeReason {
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

/// Why the card's payload state changed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HoverCardPayloadChangeReason {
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

impl From<ChangeReason> for HoverCardPayloadChangeReason {
    fn from(reason: ChangeReason) -> Self {
        match reason {
            ChangeReason::TriggerFocus => Self::TriggerFocus,
            ChangeReason::TriggerHover => Self::TriggerHover,
            ChangeReason::TriggerPress => Self::TriggerPress,
            _ => Self::Imperative,
        }
    }
}

type OpenChanged = Rc<dyn Fn(bool, &mut ChangeDetails<HoverCardOpenChangeReason, InputEvent>)>;
type PayloadChanged<P> =
    Rc<dyn Fn(Option<&P>, &mut ChangeDetails<HoverCardPayloadChangeReason, InputEvent>)>;

/// Settings for a hover card.
#[derive(Clone)]
pub struct HoverCardOptions<P = ()> {
    /// The owner's open state for a controlled card.
    pub open: Option<bool>,
    /// Whether an uncontrolled card starts open.
    #[doc(alias = "defaultOpen")]
    pub default_open: bool,
    /// The delay before pointer hover or keyboard focus opens the card.
    pub delay: Option<Duration>,
    /// The time before leaving the trigger and card closes it.
    #[doc(alias = "closeDelay")]
    pub close_delay: Option<Duration>,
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
    pub controller: Option<HoverCardController<P>>,
    /// Enables diagnostics.
    pub debug: bool,
}

impl<P> Default for HoverCardOptions<P> {
    fn default() -> Self {
        Self {
            open: None,
            default_open: false,
            delay: None,
            close_delay: None,
            disabled: false,
            on_open_change: None,
            on_open_change_complete: None,
            on_payload_change: None,
            controller: None,
            debug: false,
        }
    }
}

impl<P> std::fmt::Debug for HoverCardOptions<P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HoverCardOptions")
            .field("open", &self.open)
            .field("default_open", &self.default_open)
            .field("delay", &self.delay)
            .field("close_delay", &self.close_delay)
            .field("disabled", &self.disabled)
            .field("debug", &self.debug)
            .finish_non_exhaustive()
    }
}

/// The underlying hover-card primitive.
#[derive(Debug)]
pub struct HoverCardPrimitive;

impl HoverCardPrimitive {
    /// The root's option schema.
    #[must_use]
    pub fn options() -> PropSchema {
        PropSchema::default()
            .with("open", PropKind::Boolean)
            .with("defaultOpen", PropKind::Boolean)
            .with("delay", PropKind::Number)
            .with("closeDelay", PropKind::Number)
            .with("disabled", PropKind::Boolean)
            .with("onOpenChange", PropKind::Callback)
            .with("onOpenChangeComplete", PropKind::Callback)
            .with("onPayloadChange", PropKind::Callback)
            .with("controller", PropKind::Value)
            .with("debug", PropKind::Boolean)
    }

    /// Slots in the primitive.
    #[must_use]
    pub const fn slots() -> [&'static str; 3] {
        ["trigger", "content", "arrow"]
    }
}

/// The behavior instance shared by a hover card's slots.
#[derive(Debug)]
pub struct HoverCard<P = ()> {
    api: HoverCardApi<P>,
}

impl<P: Clone + PartialEq + 'static> HoverCard<P> {
    /// Creates a root, attaching the initial options and optional controller.
    #[must_use]
    pub fn new(options: HoverCardOptions<P>, window: &mut Window, cx: &mut App) -> Self {
        let api = options.controller.clone().unwrap_or_else(|| {
            create_popup(
                HOVER_CARD_PRESET,
                options.open,
                options.default_open.then_some(true),
            )
        });
        api.initialize_open(
            PopupOptions {
                open: options.open,
                ..Default::default()
            },
            options.default_open,
            window,
            cx,
        );
        let card = Self { api };
        card.configure(options, window, cx);
        card
    }

    /// Reconciles the options and controlled open state on a subsequent render.
    pub fn configure(&self, options: HoverCardOptions<P>, window: &mut Window, cx: &mut App) {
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
        #[cfg(debug_assertions)]
        self.api.set_owner_debug(options.debug);
        self.api.configure(
            PopupOptions {
                open: options.open,
                disabled: options.disabled,
                delay: options.delay,
                close_delay: options.close_delay,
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
    pub fn api(&self) -> &HoverCardApi<P> {
        &self.api
    }
}

/// Options for a trigger.
#[derive(Clone, Debug)]
pub struct HoverCardTriggerProps<P = ()> {
    /// Data this trigger passes to the card.
    pub payload: Option<P>,
    /// Connects an external trigger to its root.
    pub controller: Option<HoverCardController<P>>,
}

impl<P> Default for HoverCardTriggerProps<P> {
    fn default() -> Self {
        Self {
            payload: None,
            controller: None,
        }
    }
}

/// A trigger's render state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HoverCardTriggerState {
    /// Whether this trigger owns the open card.
    pub open: bool,
}

/// The trigger slot. The app supplies its element, usually a link.
#[derive(Debug)]
pub struct HoverCardTrigger;

impl HoverCardTrigger {
    /// Binds the trigger to a root or the controller named in its props.
    #[allow(clippy::too_many_arguments)]
    pub fn bind<
        P: Clone + PartialEq + 'static,
        E: Element + InteractiveElement + ParentElement + Styled,
    >(
        card: Option<&HoverCard<P>>,
        id: SharedString,
        focus: FocusHandle,
        anchor: Option<Anchor>,
        props: HoverCardTriggerProps<P>,
        window: &mut Window,
        cx: &mut App,
        render: impl FnOnce(HoverCardTriggerState) -> E,
    ) -> AnyElement {
        let controller = props
            .controller
            .as_ref()
            .or_else(|| card.map(HoverCard::api));
        let Some(controller) = controller else {
            return render(HoverCardTriggerState { open: false }).into_any();
        };
        popup_trigger(
            controller,
            id,
            focus,
            anchor,
            PopupTriggerProps {
                payload: props.payload,
                disabled: false,
                focusable_when_disabled: true,
                label: None,
            },
            window,
            cx,
            move |state| render(HoverCardTriggerState { open: state.open }),
        )
    }
}

/// Position and lifetime options for the card's content.
#[derive(Clone, Debug, Default)]
pub struct HoverCardContentProps {
    /// Placement side. Defaults to bottom.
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
pub struct HoverCardContentState<P = ()> {
    /// Whether the card is open.
    pub open: bool,
    /// The last payload provided by a trigger or controller.
    pub payload: Option<P>,
}

/// The interactive content slot.
#[derive(Debug)]
pub struct HoverCardContent;

impl HoverCardContent {
    /// Binds app content to the shared preview behavior and positioning.
    pub fn bind<P: Clone + PartialEq + 'static>(
        card: &HoverCard<P>,
        focus: FocusHandle,
        props: HoverCardContentProps,
        window: &mut Window,
        cx: &mut App,
        render: impl Fn(HoverCardContentState<P>) -> Div + 'static,
    ) -> Option<AnyElement> {
        popup_content(
            card.api(),
            focus,
            PopupContentProps {
                side: Some(props.side.unwrap_or(Side::Bottom)),
                align: props.align,
                side_offset: props.side_offset,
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
                render(HoverCardContentState {
                    open: state.open,
                    payload: state.payload,
                })
            },
        )
    }
}

/// The state exposed to an arrow renderer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HoverCardArrowState {
    /// Whether the card is open.
    pub open: bool,
}

/// The arrow slot.
#[derive(Debug)]
pub struct HoverCardArrow;

impl HoverCardArrow {
    /// Renders the app's arrow with its current open state.
    pub fn bind<P: Clone + PartialEq + 'static>(
        card: &HoverCard<P>,
        render: impl FnOnce(HoverCardArrowState) -> AnyElement,
    ) -> AnyElement {
        popup_arrow(card.api(), |state| {
            render(HoverCardArrowState { open: state.open })
        })
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "hover_card")))]
mod tests;
