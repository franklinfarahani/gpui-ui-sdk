//! Upstream `components/popover/popover.ts`.
//! Use [`Popover::new`] with a trigger, content and optional arrow.
//! GPUI placement takes a native anchor and draws in the window's deferred
//! layer. There is no DOM portal container.

use crate::{
    kernel::{
        ChangeDetails, ChangeReason, EventDetails, InputEvent, PropKind, PropSchema, dispatch,
    },
    platform::{Align, Anchor, Side},
    popups::{
        DialogModal, Modal, POPOVER_PRESET, PopupChangeOptions, PopupContentProps, PopupController,
        PopupFocusTarget, PopupOpenOptions, PopupOptions, PopupResult, PopupResultReason,
        PopupTriggerProps, Presentation, TriggerInteraction, create_popup, popup_arrow,
        popup_close, popup_content_with_options, popup_description, popup_title,
        popup_trigger_with_options, popup_viewport,
    },
};
use gpui::{
    AnyElement, App, Div, Element, FocusHandle, InteractiveElement, ParentElement, Pixels,
    SharedString, Styled, Window,
};
use std::{rc::Rc, time::Duration};

/// Imperative access to a popover.
#[derive(Clone, Debug)]
pub struct PopoverController<P = (), R = String> {
    pub(crate) popup: PopupController<P, R>,
}

impl<P: Clone + PartialEq + 'static, R: Clone + 'static> PopoverController<P, R> {
    /// Whether the popover is open.
    #[must_use]
    #[doc(alias = "isOpen")]
    pub fn is_open(&self) -> bool {
        self.popup.is_open()
    }
    /// Payload of the opening trigger.
    #[must_use]
    #[doc(alias = "getPayload")]
    pub fn get_payload(&self) -> Option<P> {
        self.popup.get_payload()
    }
    /// Open and await the result of closing.
    pub fn open(
        &self,
        options: PopupOpenOptions<P, PopoverPayloadChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> impl Future<Output = PopupResult<R, PopupResultReason<PopoverOpenChangeReason>>> + use<P, R>
    {
        self.popup.open_typed(options, window, cx)
    }
    /// Propose an open or closed state.
    #[doc(alias = "setOpen")]
    pub fn set_open(
        &self,
        open: bool,
        options: PopupChangeOptions<PopoverOpenChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.popup.set_open(open, options.into_shared(), window, cx)
    }
    /// Close with an optional return value.
    pub fn close(
        &self,
        options: PopupChangeOptions<PopoverOpenChangeReason>,
        value: Option<R>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.popup.close(options.into_shared(), value, window, cx)
    }
    /// Toggle the popover.
    pub fn toggle(
        &self,
        options: PopupChangeOptions<PopoverOpenChangeReason>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.popup.toggle(options.into_shared(), window, cx)
    }
    /// Focus the trigger.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if !self.popup.detached() {
            self.popup.focus(window, cx);
        }
    }
}

/// The operations shared by mounted parts and detached controllers.
pub type PopoverApi<P = (), R = String> = PopoverController<P, R>;

/// Creates a controller for one popover and its triggers.
#[must_use]
#[doc(alias = "createPopoverController")]
pub fn create_popover_controller<P, R>() -> PopoverController<P, R> {
    PopoverController {
        popup: create_popup(POPOVER_PRESET, None, None).with_root_owner(),
    }
}

/// Why the popover's open state changed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PopoverOpenChangeReason {
    /// The `anchor-hidden` reason.
    #[doc(alias = "anchor-hidden")]
    AnchorHidden,
    /// A swipe dismissed a sheet.
    #[doc(alias = "swipe")]
    Swipe,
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
    /// The `shortcut` reason.
    #[doc(alias = "shortcut")]
    Shortcut,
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

crate::popups::popup_reasons!(
    PopoverOpenChangeReason,
    AnchorHidden,
    Swipe,
    Back,
    ClosePress,
    EscapeKey,
    FocusOut,
    Imperative,
    OutsidePress,
    Shortcut,
    TriggerHover,
    TriggerPress,
    WindowBlur
);

/// Dismissal gestures that can be refused.
pub type PopoverDismissReason = crate::kernel::DismissAttemptReason;

/// How a popover presents when it opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopoverPresentation {
    /// Anchor the panel to its trigger.
    Popover,
    /// Show a sheet at the bottom of the window.
    Sheet,
    /// Use a sheet on narrow touch screens.
    Auto,
}

impl From<PopoverPresentation> for Presentation {
    fn from(mode: PopoverPresentation) -> Self {
        match mode {
            PopoverPresentation::Popover => Self::Popover,
            PopoverPresentation::Sheet => Self::Sheet,
            PopoverPresentation::Auto => Self::Auto,
        }
    }
}

/// Why the popover's payload state changed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PopoverPayloadChangeReason {
    /// The `imperative` reason.
    #[doc(alias = "imperative")]
    Imperative,
    /// The `shortcut` reason.
    #[doc(alias = "shortcut")]
    Shortcut,
    /// The `trigger-hover` reason.
    #[doc(alias = "trigger-hover")]
    TriggerHover,
    /// The `trigger-press` reason.
    #[doc(alias = "trigger-press")]
    TriggerPress,
}

crate::popups::popup_reasons!(
    PopoverPayloadChangeReason,
    Imperative,
    Shortcut,
    TriggerHover,
    TriggerPress
);

type OpenChanged<R> =
    Rc<dyn Fn(bool, &mut crate::popups::PopupOpenChangeDetails<'_, R, PopoverOpenChangeReason>)>;
type PayloadChanged<P> =
    Rc<dyn Fn(Option<&P>, &mut ChangeDetails<PopoverPayloadChangeReason, InputEvent>)>;

/// Settings for a popover.
#[derive(Clone)]
pub struct PopoverOptions<P = (), R = String> {
    /// The owner's open state for a controlled card.
    pub open: Option<bool>,
    /// Whether an uncontrolled card starts open.
    #[doc(alias = "defaultOpen")]
    pub default_open: bool,
    /// The delay before pointer hover opens the popover.
    pub delay: Option<Duration>,
    /// The time before leaving the trigger and card closes it.
    #[doc(alias = "closeDelay")]
    pub close_delay: Option<Duration>,
    /// Keeps the closing card mounted for the native exit animation.
    pub exit_duration: Duration,
    /// Modality of the popover.
    pub modal: Option<DialogModal>,
    /// Whether pointer hover also opens the popover.
    #[doc(alias = "openOnHover")]
    pub open_on_hover: bool,
    /// How the popover presents.
    pub presentation: Option<PopoverPresentation>,
    /// Whether dismissal gestures can close the popover.
    pub dismissible: Option<bool>,
    /// Receives a refused dismissal.
    #[doc(alias = "onDismissAttempt")]
    pub on_dismiss_attempt: Option<Rc<dyn Fn(crate::kernel::DismissAttemptDetails)>>,
    /// Receives a cancelable open state proposal.
    #[doc(alias = "onOpenChange")]
    pub on_open_change: Option<OpenChanged<R>>,
    /// Receives the state once opening or closing settles.
    #[doc(alias = "onOpenChangeComplete")]
    pub on_open_change_complete: Option<Rc<dyn Fn(bool)>>,
    /// Receives a cancelable payload proposal.
    #[doc(alias = "onPayloadChange")]
    pub on_payload_change: Option<PayloadChanged<P>>,
    /// Connects the root and its external triggers.
    pub controller: Option<PopoverController<P, R>>,
    /// Enables diagnostics.
    pub debug: bool,
}

impl<P, R> Default for PopoverOptions<P, R> {
    fn default() -> Self {
        Self {
            open: None,
            default_open: false,
            delay: None,
            close_delay: None,
            exit_duration: Duration::ZERO,
            modal: None,
            open_on_hover: false,
            presentation: None,
            dismissible: None,
            on_dismiss_attempt: None,
            on_open_change: None,
            on_open_change_complete: None,
            on_payload_change: None,
            controller: None,
            debug: false,
        }
    }
}

impl<P, R> std::fmt::Debug for PopoverOptions<P, R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PopoverOptions")
            .field("open", &self.open)
            .field("default_open", &self.default_open)
            .field("delay", &self.delay)
            .field("close_delay", &self.close_delay)
            .field("exit_duration", &self.exit_duration)
            .field("modal", &self.modal)
            .field("presentation", &self.presentation)
            .field("debug", &self.debug)
            .finish_non_exhaustive()
    }
}

/// The underlying popover primitive.
#[derive(Debug)]
pub struct PopoverPrimitive;

impl PopoverPrimitive {
    /// The root's option schema.
    #[must_use]
    pub fn options() -> PropSchema {
        PropSchema::default()
            .with("open", PropKind::Boolean)
            .with("defaultOpen", PropKind::Boolean)
            .with("delay", PropKind::Number)
            .with("closeDelay", PropKind::Number)
            .with("modal", PropKind::Value)
            .with("openOnHover", PropKind::Boolean)
            .with("presentation", PropKind::String)
            .with("dismissible", PropKind::Boolean)
            .with("onDismissAttempt", PropKind::Callback)
            .with("onOpenChange", PropKind::Callback)
            .with("onOpenChangeComplete", PropKind::Callback)
            .with("onPayloadChange", PropKind::Callback)
            .with("controller", PropKind::Value)
            .with("debug", PropKind::Boolean)
    }

    /// Slots in the primitive.
    #[must_use]
    pub const fn slots() -> [&'static str; 8] {
        [
            "trigger",
            "content",
            "viewport",
            "title",
            "description",
            "close",
            "arrow",
            "shortcut",
        ]
    }
}

/// The behavior instance shared by a popover's slots.
#[derive(Debug)]
pub struct Popover<P = (), R = String> {
    api: PopoverApi<P, R>,
    _lease: crate::popups::PopupLease<P, R>,
}

impl<P: Clone + PartialEq + 'static, R: Clone + 'static> Popover<P, R> {
    /// Creates a root, attaching the initial options and optional controller.
    #[must_use]
    pub fn new(options: PopoverOptions<P, R>, window: &mut Window, cx: &mut App) -> Self {
        let api = options
            .controller
            .clone()
            .unwrap_or_else(|| PopoverController {
                popup: create_popup(
                    POPOVER_PRESET,
                    options.open,
                    options.default_open.then_some(true),
                )
                .with_root_owner(),
            });
        let lease = api.popup.mount_root();
        api.popup.initialize_open(
            PopupOptions {
                open: options.open,
                ..Default::default()
            },
            options.default_open,
            window,
            cx,
        );
        let card = Self { api, _lease: lease };
        card.configure(options, window, cx);
        card
    }

    /// Reconciles the options and controlled open state on a subsequent render.
    pub fn configure(&self, options: PopoverOptions<P, R>, window: &mut Window, cx: &mut App) {
        let on_open_change = options.on_open_change.map(|callback| {
            Rc::new(
                move |open: bool, details: &mut crate::popups::PopupOpenChangeDetails<'_, R>| {
                    if dispatch(
                        &open,
                        EventDetails {
                            reason: details.reason.into(),
                            event: details.event.clone(),
                            source: details.source,
                        },
                        |open, typed| {
                            callback(
                                *open,
                                &mut crate::popups::PopupOpenChangeDetails::new(
                                    typed,
                                    details.return_value,
                                ),
                            )
                        },
                    ) {
                        details.cancel();
                    }
                },
            ) as Rc<crate::popups::OnOpenChange<R>>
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
        self.api.popup.set_owner_debug(options.debug);
        self.api.popup.configure(
            PopupOptions {
                open: options.open,
                modal: options.modal.map(Into::into),
                presentation: options.presentation.map(Into::into),
                open_on_hover: options.open_on_hover,
                dismissible: options.dismissible,
                on_dismiss_attempt: options.on_dismiss_attempt,
                delay: Some(options.delay.unwrap_or(Duration::from_millis(300))),
                close_delay: options.close_delay,
                exit_duration: options.exit_duration,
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
    pub fn api(&self) -> &PopoverApi<P, R> {
        &self.api
    }
}

/// Options for a trigger.
#[derive(Clone, Debug)]
pub struct PopoverTriggerProps<P = (), R = String> {
    /// Prevents this trigger from opening the popover.
    pub disabled: bool,
    /// Keeps this disabled trigger in the focus order.
    #[doc(alias = "focusableWhenDisabled")]
    pub focusable_when_disabled: bool,
    /// Data this trigger passes to the popover.
    pub payload: Option<P>,
    /// Accessible name copied to untitled content. GPUI cannot read text from an arbitrary element.
    pub label: Option<SharedString>,
    /// The keys that press this trigger.
    pub shortcut: Option<SharedString>,
    /// Connects an external trigger to its root.
    pub controller: Option<PopoverController<P, R>>,
}

impl<P, R> Default for PopoverTriggerProps<P, R> {
    fn default() -> Self {
        Self {
            payload: None,
            label: None,
            disabled: false,
            focusable_when_disabled: false,
            shortcut: None,
            controller: None,
        }
    }
}

/// A trigger's render state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PopoverTriggerState {
    /// Whether the trigger is disabled.
    pub disabled: bool,
    /// Whether this trigger owns the open card.
    pub open: bool,
}

/// The trigger slot. The app supplies its element, usually a link.
#[derive(Debug)]
pub struct PopoverTrigger;

impl PopoverTrigger {
    /// Binds the trigger to a root or the controller named in its props.
    #[allow(clippy::too_many_arguments)]
    pub fn bind<
        P: Clone + PartialEq + 'static,
        R: Clone + 'static,
        E: Element + InteractiveElement + ParentElement + Styled,
    >(
        card: Option<&Popover<P, R>>,
        id: SharedString,
        focus: FocusHandle,
        anchor: Option<Anchor>,
        props: PopoverTriggerProps<P, R>,
        window: &mut Window,
        cx: &mut App,
        render: impl FnOnce(PopoverTriggerState) -> E,
    ) -> AnyElement {
        let controller = props.controller.as_ref().or_else(|| card.map(Popover::api));
        let Some(controller) = controller else {
            return render(PopoverTriggerState {
                open: false,
                disabled: props.disabled,
            })
            .into_any();
        };
        popup_trigger_with_options(
            &controller.popup,
            id,
            focus,
            anchor,
            PopupTriggerProps {
                payload: props.payload,
                disabled: props.disabled,
                focusable_when_disabled: props.focusable_when_disabled,
                label: props.label,
            },
            TriggerInteraction {
                shortcut: props.shortcut,
                ..Default::default()
            },
            window,
            cx,
            move |state| {
                render(PopoverTriggerState {
                    open: state.open,
                    disabled: state.disabled,
                })
            },
        )
    }
}

/// Position and lifetime options for the popover's content.
#[derive(Clone, Debug, Default)]
pub struct PopoverContentProps {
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
    /// Where focus moves on open.
    #[doc(alias = "initialFocus")]
    pub initial_focus: PopoverInitialFocus,
    /// Where focus moves on close.
    #[doc(alias = "finalFocus")]
    pub final_focus: Option<PopoverFinalFocus>,
    /// Overrides the trigger's measured anchor.
    pub anchor: Option<Anchor>,
    /// Keeps content mounted and hidden while closed.
    #[doc(alias = "keepMounted")]
    pub keep_mounted: bool,
    /// Leaves placement to the surrounding GPUI layout.
    pub inline: bool,
}

/// The state exposed to a content renderer.
#[derive(Clone, Debug)]
pub struct PopoverContentState<P = ()> {
    /// Whether the popover is open.
    pub open: bool,
    /// Effective modality.
    pub modal: Modal,
    /// Current presentation.
    pub presentation: Presentation,
    /// The last payload provided by a trigger or controller.
    pub payload: Option<P>,
}

/// The interactive content slot.
#[derive(Debug)]
pub struct PopoverContent;

impl PopoverContent {
    /// Binds app content to the shared preview behavior and positioning.
    pub fn bind<P: Clone + PartialEq + 'static, R: Clone + 'static>(
        card: &Popover<P, R>,
        focus: FocusHandle,
        props: PopoverContentProps,
        window: &mut Window,
        cx: &mut App,
        render: impl Fn(PopoverContentState<P>) -> Div + 'static,
    ) -> Option<AnyElement> {
        popup_content_with_options(
            &card.api().popup,
            focus,
            PopupContentProps {
                side: Some(props.side.unwrap_or(Side::Bottom)),
                align: props.align,
                side_offset: props.side_offset,
                align_offset: props.align_offset,
                collision_padding: props.collision_padding,
                arrow_padding: props.arrow_padding,
                anchor: props.anchor,
                initial_focus: props.initial_focus,
                final_focus: props.final_focus,
                keep_mounted: props.keep_mounted,
                ..PopupContentProps::default()
            },
            props.inline,
            window,
            cx,
            move |state| {
                render(PopoverContentState {
                    open: state.open,
                    modal: state.modal,
                    presentation: state.presentation,
                    payload: state.payload,
                })
            },
        )
    }
}

/// The state exposed to an arrow renderer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PopoverArrowState {
    /// Whether the popover is open.
    pub open: bool,
    /// Resolved side and arrow offset after collision handling. Inline content
    /// and sheets have no anchor-relative position in GPUI.
    pub geometry: Option<crate::platform::PopupGeometry>,
}

/// The arrow slot.
#[derive(Debug)]
pub struct PopoverArrow;

impl PopoverArrow {
    /// Renders the app's arrow with its current open state.
    pub fn bind<P: Clone + PartialEq + 'static, R: Clone + 'static>(
        card: &Popover<P, R>,
        render: impl FnOnce(PopoverArrowState) -> AnyElement,
    ) -> AnyElement {
        popup_arrow(&card.api().popup, |state| {
            render(PopoverArrowState {
                open: state.open,
                geometry: card.api().popup.geometry(),
            })
        })
    }
}

/// Native focus destination when opening.
pub type PopoverInitialFocus = PopupFocusTarget;
/// Native focus destination when closing.
pub type PopoverFinalFocus = PopupFocusTarget;
/// Renders the popover close button.
#[derive(Debug)]
pub struct PopoverClose;
impl PopoverClose {
    /// Binds the close action and its optional return value.
    pub fn bind<P: Clone + PartialEq + 'static, R: Clone + 'static>(
        root: &Popover<P, R>,
        id: impl Into<gpui::ElementId>,
        value: Option<R>,
        element: impl Element + InteractiveElement,
    ) -> AnyElement {
        popup_close(&root.api().popup, id, value, element)
    }
}
/// Renders a popover title and uses its text for accessible naming.
#[derive(Debug)]
pub struct PopoverTitle;
impl PopoverTitle {
    /// Binds the title to the popover.
    pub fn bind<P, R>(
        root: &Popover<P, R>,
        text: impl Into<SharedString>,
        element: Div,
    ) -> AnyElement {
        popup_title(&root.api.popup, text, element)
    }
}
/// Renders a popover description and uses its text for the accessible description.
#[derive(Debug)]
pub struct PopoverDescription;
impl PopoverDescription {
    /// Binds the description to the popover.
    pub fn bind<P, R>(
        root: &Popover<P, R>,
        text: impl Into<SharedString>,
        element: Div,
    ) -> AnyElement {
        popup_description(&root.api.popup, text, element)
    }
}
/// The optional sheet viewport.
#[derive(Debug)]
pub struct PopoverViewport;

impl PopoverViewport {
    /// Wraps standalone sheet content. The content slot already supplies this viewport.
    pub fn bind(presentation: Presentation, element: impl gpui::IntoElement) -> gpui::AnyElement {
        popup_viewport(presentation, element)
    }
}

/// Overrides the displayed shortcut.
#[derive(Clone, Debug, Default)]
pub struct PopoverShortcutProps {
    /// Keys to show in place of the inherited shortcut.
    pub shortcut: Option<SharedString>,
}

/// Resolved shortcut display state.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PopoverShortcutState {
    /// Shortcut formatted for the current platform.
    pub text: String,
}

/// Renders a shortcut hint in an app-provided element.
#[derive(Debug)]
pub struct PopoverShortcut;

impl PopoverShortcut {
    /// Resolves an explicit shortcut before consulting the owning part.
    pub fn bind<P, R>(
        trigger: Option<&PopoverTriggerProps<P, R>>,
        props: PopoverShortcutProps,
        cx: &App,
        render: impl FnOnce(PopoverShortcutState) -> AnyElement,
    ) -> Option<AnyElement> {
        let keys = props
            .shortcut
            .or_else(|| trigger.and_then(|props| props.shortcut.as_ref()).cloned())?;
        let platform = if crate::platform::is_apple(cx) {
            crate::platform::ShortcutPlatform::Apple
        } else {
            crate::platform::ShortcutPlatform::Other
        };
        Some(crate::popups::shortcut_hint(render(PopoverShortcutState {
            text: crate::platform::format_shortcut(&keys, platform),
        })))
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "popover")))]
mod tests;
