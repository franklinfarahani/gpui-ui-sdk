use super::*;
use crate::{
    parts::Provide,
    platform::{ShortcutPlatform, format_shortcut},
};
use gpui::{
    AnyElement, Div, Element, InteractiveElement, IntoElement, ParentElement, Styled, deferred,
    prelude::*,
};

/// The options of a trigger inside or outside the dialog.
#[derive(Clone, Debug)]
pub struct DialogTriggerProps<P = ()> {
    /// Disable activation.
    pub disabled: bool,
    /// Keep a disabled trigger in the tab order.
    #[doc(alias = "focusableWhenDisabled")]
    pub focusable_when_disabled: bool,
    /// Data handed to the content on activation.
    pub payload: Option<P>,
    /// The keyboard shortcut that activates this trigger.
    pub shortcut: Option<SharedString>,
    /// Accessible name for native content.
    pub label: Option<SharedString>,
}
impl<P> Default for DialogTriggerProps<P> {
    fn default() -> Self {
        Self {
            disabled: false,
            focusable_when_disabled: false,
            payload: None,
            shortcut: None,
            label: None,
        }
    }
}
/// Whether this trigger opened the dialog, and whether it is disabled.
pub type DialogTriggerState = popups::PopupTriggerState;
/// Application trigger for a dialog.
#[derive(Debug)]
pub struct DialogTrigger;

struct Hint(Option<SharedString>, ShortcutPlatform);

impl DialogTrigger {
    /// Binds an app control to a root. A root reference also connects external triggers.
    pub fn bind<
        P: Clone + PartialEq + 'static,
        R: Clone + 'static,
        const A: bool,
        E: Element + InteractiveElement + ParentElement + Styled,
    >(
        root: &DialogRoot<P, R, A>,
        id: SharedString,
        focus: FocusHandle,
        props: DialogTriggerProps<P>,
        window: &mut Window,
        cx: &mut App,
        render: impl FnOnce(DialogTriggerState) -> E,
    ) -> AnyElement {
        let platform = if crate::platform::is_apple(cx) {
            ShortcutPlatform::Apple
        } else {
            ShortcutPlatform::Other
        };
        root.bindings
            .trigger(root.api.key(), &id, &props, window, cx);
        let scope = Scope::current();
        if let Some(parent) = scope.find::<Nesting>() {
            root.nesting.attach(parent);
        }
        let hint = scope.with(Rc::new(Hint(props.shortcut.clone(), platform)));
        popups::popup_trigger_with_options(
            &root.api,
            id,
            focus.tab_stop(true),
            None,
            popups::PopupTriggerProps {
                disabled: props.disabled,
                focusable_when_disabled: props.focusable_when_disabled,
                label: props.label,
                payload: props.payload,
            },
            popups::TriggerInteraction {
                shortcut: props.shortcut,
                shortcut_layer: root.nesting.parent().map(|p| p.order.clone()),
                ..Default::default()
            },
            window,
            cx,
            move |state| hint.enter(|| render(state)),
        )
    }
}

/// How the surface mounts and moves focus.
#[derive(Clone, Debug, Default)]
pub struct DialogContentProps {
    /// Destination on open.
    #[doc(alias = "initialFocus")]
    pub initial_focus: DialogInitialFocus,
    /// Destination on close.
    #[doc(alias = "finalFocus")]
    pub final_focus: DialogFinalFocus,
    /// Retain hidden children between opens.
    #[doc(alias = "keepMounted")]
    pub keep_mounted: bool,
    /// Paint where the surface was placed.
    pub inline: bool,
    /// Explicit name, before the title and trigger fallback.
    pub label: Option<SharedString>,
    /// Explicit description for an application-owned element.
    pub description: Option<SharedString>,
}
/// The content's render state.
#[derive(Clone, Debug)]
pub struct DialogContentState<P = ()> {
    /// False during exit.
    pub open: bool,
    /// Current focus and interaction policy.
    pub modal: Modal,
    /// Opened from another dialog.
    pub nested: bool,
    /// A nested dialog is open.
    #[doc(alias = "nestedOpen")]
    pub nested_open: bool,
    /// Whether the application placed a viewport around this content.
    pub viewport: bool,
    /// Maximum depth of open descendants.
    pub stack: usize,
    /// The last payload, including while exiting.
    pub payload: Option<P>,
    /// A Close action is running.
    pub pending: bool,
    /// Presentation chosen for this opening.
    pub presentation: Presentation,
}
/// The focus boundary and accessible dialog surface.
#[derive(Debug)]
pub struct DialogContent;
impl DialogContent {
    /// Bind the app's panel. The rendered panel's bounds delimit outside presses.
    pub fn bind<P: Clone + PartialEq + 'static, R: Clone + 'static, const A: bool>(
        root: &DialogRoot<P, R, A>,
        focus: FocusHandle,
        props: DialogContentProps,
        window: &mut Window,
        cx: &mut App,
        render: impl FnOnce(DialogContentState<P>, &mut Window, &mut App) -> Div,
    ) -> Option<AnyElement> {
        root.local.keep_content.set(props.keep_mounted);
        let viewport = Scope::current()
            .find::<PlacedViewport>()
            .filter(|placed| placed.owner == root.api.key())
            .map(|placed| placed.props)
            .unwrap_or_default();
        root.local.viewport.set(viewport);
        root.local.inline.set(props.inline);
        let state = root.api.state();
        if !state.mounted && !props.keep_mounted && !(viewport.placed && viewport.keep_mounted) {
            root.api.unbind_labels();
            return None;
        }
        let stack = root.nesting.stack();
        let nested = root.nesting.parent().is_some_and(|p| p.active.get());
        let content = DialogContentState {
            open: state.open,
            modal: state.modal,
            nested,
            nested_open: stack > 0,
            stack,
            viewport: viewport.placed,
            payload: state.payload,
            pending: root.local.pending.borrow().is_some(),
            presentation: state.presentation,
        };
        root.bindings.clear(
            root.local.session.get(),
            props.label.clone(),
            props.description.clone(),
        );
        root.api.clear_labels();
        root.local.first_close.take();
        let panels = crate::overlays::DialogPanels::scoped();
        let scope = Scope::current()
            .with(root.nesting.clone())
            .with(panels.clone());
        let panel = scope
            .enter(|| render(content, window, cx))
            .child(panels.layer());
        let preferred_focus = if A {
            root.local.first_close.borrow().clone()
        } else {
            None
        };
        let layer = crate::platform::DialogLayer {
            persistent: root
                .local
                .persistent
                .borrow()
                .as_ref()
                .map(|regions| regions())
                .unwrap_or_default(),
            order: root.nesting.order.clone(),
            ..Default::default()
        };
        let panel = popups::dialog_surface(
            &root.api,
            focus,
            popups::PopupContentProps {
                label: props.label,
                initial_focus: props.initial_focus,
                final_focus: Some(props.final_focus),
                keep_mounted: props.keep_mounted,
                ..Default::default()
            },
            props.inline || viewport.placed,
            layer,
            preferred_focus,
            props.description,
            panel,
            window,
            cx,
        );
        Some(scope.wrap(panel))
    }
}

/// State of the surface behind a dialog.
#[derive(Clone, Copy, Debug)]
pub struct DialogBackdropState {
    /// Whether the dialog is open.
    pub open: bool,
    /// Whether this dialog opened in another one.
    pub nested: bool,
    /// Whether a dialog above this one is open.
    #[doc(alias = "nestedOpen")]
    pub nested_open: bool,
}
// A deferred element keeps its original layout. Anchor the viewport at the
// window origin even when the part is composed inside a small application view.
#[derive(IntoElement)]
struct WindowSurface(Div);
impl gpui::RenderOnce for WindowSurface {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        gpui::anchored().position(gpui::Point::default()).child(
            gpui::div()
                .w(window.viewport_size().width)
                .h(window.viewport_size().height)
                .child(self.0),
        )
    }
}

/// Application-supplied backdrop.
#[derive(Debug)]
pub struct DialogBackdrop;
impl DialogBackdrop {
    /// Mount the backdrop together with the content.
    pub fn bind<P: Clone + PartialEq + 'static, R: Clone + 'static, const A: bool>(
        root: &DialogRoot<P, R, A>,
        render: impl FnOnce(DialogBackdropState) -> Div,
    ) -> Option<AnyElement> {
        let popup = root.api.state();
        let viewport = root.local.viewport.get();
        if !popup.mounted
            && !root.local.keep_content.get()
            && !(viewport.placed && viewport.keep_mounted)
        {
            return None;
        }
        let backdrop = render(DialogBackdropState {
            open: popup.open,
            nested: root.nesting.parent().is_some_and(|p| p.active.get()),
            nested_open: root.nesting.stack() > 0,
        })
        .absolute()
        .inset_0()
        .when(!popup.mounted, |el| el.hidden());
        Some(if root.local.inline.get() && !viewport.placed {
            backdrop.into_any_element()
        } else {
            deferred(WindowSurface(backdrop)).into_any_element()
        })
    }
}

/// Options for the explicit or implicit sheet viewport.
#[derive(Clone, Copy, Debug, Default)]
pub struct DialogViewportProps {
    /// Application-placed viewports render for every presentation.
    pub placed: bool,
    /// Retain viewport, content and backdrop together.
    #[doc(alias = "keepMounted")]
    pub keep_mounted: bool,
}
/// The viewport follows the open state and presentation.
#[derive(Clone, Copy, Debug)]
pub struct DialogViewportState {
    /// False during exit.
    pub open: bool,
    /// Presentation for this opening.
    pub presentation: Presentation,
}
struct PlacedViewport {
    owner: usize,
    props: DialogViewportProps,
}

/// The application can scroll the whole viewport around the content.
#[derive(Debug)]
pub struct DialogViewport;
impl DialogViewport {
    /// Lift the placed viewport instead of lifting its content.
    pub fn bind<P: Clone + PartialEq + 'static, R: Clone + 'static>(
        root: &Dialog<P, R>,
        props: DialogViewportProps,
        render: impl FnOnce(DialogViewportState) -> Div,
    ) -> Option<AnyElement> {
        root.local.viewport.set(props);
        let state = root.api.state();
        if !(if props.placed {
            state.mounted || props.keep_mounted
        } else {
            state.presentation == Presentation::Sheet
        }) {
            return None;
        }
        let scope = Scope::current().with(Rc::new(PlacedViewport {
            owner: root.api.key(),
            props,
        }));
        let viewport = scope
            .enter(|| {
                render(DialogViewportState {
                    open: state.open,
                    presentation: state.presentation,
                })
            })
            .when(!state.mounted, |el| el.hidden());
        Some(if props.placed {
            deferred(WindowSurface(viewport.absolute().inset_0())).into_any_element()
        } else {
            viewport.into_any_element()
        })
    }
}

/// Title part supplying the accessible dialog name.
#[derive(Debug)]
pub struct DialogTitle;
impl DialogTitle {
    /// Name the dialog with the same text the application presents.
    pub fn bind<P, R, const A: bool>(
        root: &DialogRoot<P, R, A>,
        text: SharedString,
        element: Div,
    ) -> AnyElement {
        root.bindings
            .title
            .borrow_mut()
            .get_or_insert_with(|| text.clone());
        popups::popup_title(&root.api, text, element)
    }
}
/// Description part supplying the accessible dialog description.
#[derive(Debug)]
pub struct DialogDescription;
impl DialogDescription {
    /// Describe the dialog with the text the application presents.
    pub fn bind<P, R, const A: bool>(
        root: &DialogRoot<P, R, A>,
        text: SharedString,
        element: Div,
    ) -> AnyElement {
        root.bindings
            .description
            .borrow_mut()
            .get_or_insert_with(|| text.clone());
        popups::popup_description(&root.api, text, element)
    }
}

/// Optional override for the trigger shortcut.
#[derive(Clone, Debug, Default)]
pub struct DialogShortcutProps {
    /// Keys to display.
    pub shortcut: Option<SharedString>,
}
/// Platform-specific keyboard hint.
#[derive(Clone, Debug)]
pub struct DialogShortcutState {
    /// Formatted keys or empty text.
    pub text: String,
}
/// Visible keyboard hint. The trigger announces the shortcut separately.
#[derive(Debug)]
pub struct DialogShortcut;
impl DialogShortcut {
    /// Format explicit keys or the enclosing trigger's shortcut.
    pub fn bind<E: IntoElement>(
        props: DialogShortcutProps,
        render: impl FnOnce(DialogShortcutState) -> E,
    ) -> AnyElement {
        let hint = Scope::current().find::<Hint>();
        let platform = hint.as_ref().map_or(
            if cfg!(target_os = "macos") {
                ShortcutPlatform::Apple
            } else {
                ShortcutPlatform::Other
            },
            |hint| hint.1,
        );
        let keys = props
            .shortcut
            .or_else(|| hint.and_then(|hint| hint.0.clone()));
        let text = keys.map_or_else(String::new, |keys| format_shortcut(&keys, platform));
        popups::shortcut_hint(render(DialogShortcutState { text }).into_any_element())
    }
}

type Action = Rc<
    dyn Fn(
        Option<InputEvent>,
        ActionDetails,
        &mut Window,
        &mut App,
    ) -> Result<Option<crate::kernel::Pending>, crate::kernel::CanceledAction>,
>;

/// Activation behavior of a Close control.
#[derive(Clone)]
pub struct DialogCloseProps<R = String> {
    /// Value returned to open callers and change handlers.
    pub value: Option<R>,
    /// Role of a custom native element, such as a link. Defaults to button.
    pub role: Option<Role>,
    /// Public label for assistive technology and an opt-in page registration.
    pub label: Option<SharedString>,
    /// Optional action before closing. Use [`Self::action`] for typed results.
    pub action: Option<Action>,
}
impl<R> Default for DialogCloseProps<R> {
    fn default() -> Self {
        Self {
            value: None,
            role: None,
            label: None,
            action: None,
        }
    }
}
impl<R> std::fmt::Debug for DialogCloseProps<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DialogCloseProps")
            .field("action", &self.action.is_some())
            .finish_non_exhaustive()
    }
}
impl<R> DialogCloseProps<R> {
    /// Run a synchronous, cancelable or asynchronous action before closing.
    #[must_use]
    pub fn action<T: ActionResult>(
        mut self,
        action: impl Fn(Option<InputEvent>, ActionDetails, &mut Window, &mut App) -> T + 'static,
    ) -> Self {
        self.action = Some(Rc::new(move |event, details, window, cx| {
            action(event, details, window, cx).into_pending()
        }));
        self
    }
}
/// A Close part's independent action state.
#[derive(Clone, Debug)]
pub struct DialogCloseState {
    /// Whether this part owns the running action.
    pub pending: bool,
    /// This part's last failure until retry or reopening.
    pub error: Option<SharedString>,
}
/// A Close control that optionally runs an action and reports a result.
#[derive(Debug)]
pub struct DialogClose;

impl DialogClose {
    /// Press the part from code, retaining the caller's input source.
    pub fn press<P: Clone + PartialEq + 'static, R: Clone + 'static, const A: bool>(
        root: &DialogRoot<P, R, A>,
        id: &SharedString,
        props: &DialogCloseProps<R>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if root.api.is_open() && root.local.pending.borrow().is_none() {
            press(&root.api, &root.local, id, props, None, window, cx);
        }
    }

    /// Bind an app button. A pending control stays focusable.
    pub fn bind<
        P: Clone + PartialEq + 'static,
        R: Clone + 'static,
        const A: bool,
        E: Element + InteractiveElement + ParentElement + Styled,
    >(
        root: &DialogRoot<P, R, A>,
        id: SharedString,
        focus: FocusHandle,
        props: DialogCloseProps<R>,
        render: impl FnOnce(DialogCloseState) -> E,
    ) -> AnyElement {
        if props.label.is_some() {
            root.bindings
                .buttons
                .borrow_mut()
                .push((id.clone(), focus.clone(), props.clone()));
        }
        let local = root.local.clone();
        let focus = focus.tab_stop(root.api.is_open());
        local
            .first_close
            .borrow_mut()
            .get_or_insert_with(|| focus.clone());
        let pending = local.pending.borrow().as_ref() == Some(&id);
        let disabled = local.pending.borrow().is_some();
        let error = local.errors.borrow().get(&id).cloned();
        let message = (pending && local.announce.get())
            .then(|| local.message.borrow().clone())
            .filter(|s| !s.is_empty());
        let api = root.api.clone();
        let el = render(DialogCloseState { pending, error })
            .id(id.clone())
            .role(props.role.unwrap_or(Role::Button))
            .track_focus(&focus)
            .when_some(props.label.clone(), |el, label| el.aria_label(label))
            .a11y_synthetic_children(move |tree| {
                if disabled {
                    tree.parent_node().set_disabled();
                }
                if pending {
                    tree.parent_node().set_busy();
                }
                if let Some(message) = message {
                    let mut status = gpui::accesskit::Node::new(Role::Status);
                    status.set_label(message.as_str());
                    status.set_live(gpui::accesskit::Live::Polite);
                    status.set_live_atomic();
                    tree.push_child(tree.synthetic_node_id("pending-status"), status);
                }
            });
        let activate = Rc::new(
            move |event: InputEvent, window: &mut Window, cx: &mut App| {
                if !api.is_open() || local.pending.borrow().is_some() {
                    return;
                }
                press(&api, &local, &id, &props, Some(event), window, cx);
            },
        );
        let key = activate.clone();
        el.on_click(move |event, window, cx| {
            if let Some(input) = popups::popup_click(event, &focus, window) {
                activate(input, window, cx);
            }
        })
        .on_key_down(move |event, window, cx| {
            let stroke = &event.keystroke;
            if !window.default_prevented()
                && !event.is_held
                && stroke.key == "enter"
                && !stroke.modifiers.modified()
            {
                key(InputEvent::Key(event.clone()), window, cx);
                window.prevent_default();
                cx.stop_propagation();
            }
        })
        .into_any_element()
    }
}

fn press<P: Clone + PartialEq + 'static, R: Clone + 'static>(
    api: &PopupController<P, R>,
    local: &Rc<Local>,
    id: &SharedString,
    props: &DialogCloseProps<R>,
    event: Option<InputEvent>,
    window: &mut Window,
    cx: &mut App,
) {
    let value = props.value.clone();
    let Some(action) = &props.action else {
        api.close(
            PopupChangeOptions {
                reason: Some(ChangeReason::ClosePress),
                event,
            },
            value,
            window,
            cx,
        );
        return;
    };
    local.errors.borrow_mut().remove(id);
    let session = local.session.get();
    let source =
        ChangeReason::Action.source(event.as_ref().map(InputEvent::source), Cause::default());
    let Ok(task) = action(event.clone(), ActionDetails { source }, window, cx) else {
        window.refresh();
        return;
    };
    if session != local.session.get() {
        return;
    }
    let Some(task) = task else {
        api.close(
            PopupChangeOptions {
                reason: Some(ChangeReason::Action),
                event,
            },
            value,
            window,
            cx,
        );
        return;
    };
    local.pending.replace(Some(id.clone()));
    if cfg!(debug_assertions) && local.debug.get() {
        eprintln!("dialog pending true action {source:?}");
    }
    window.refresh();
    let weak = Rc::downgrade(local);
    let timer = cx.background_executor().timer(Duration::from_secs(1));
    let announce = window.spawn(cx, async move |cx| {
        timer.await;
        if let Some(local) = weak.upgrade()
            && local.session.get() == session
            && local.pending.borrow().is_some()
        {
            local.announce.set(true);
            _ = cx.update(|window, _| window.refresh());
        }
    });
    let api = api.clone();
    let id = id.clone();
    let local = local.clone();
    window
        .spawn(cx, async move |cx| {
            let result = task.await;
            drop(announce);
            _ = cx.update(|window, cx| {
                if session != local.session.get() || !api.is_open() {
                    return;
                }
                local.pending.take();
                local.announce.set(false);
                if cfg!(debug_assertions) && local.debug.get() {
                    eprintln!("dialog pending false action {source:?}");
                }
                // Closing runs the session change hook synchronously. Keep the
                // callers for this action separate from interrupted actions.
                let waiters = local.wait.take();
                let outcome = match result {
                    Ok(()) => crate::kernel::with_source(source, || {
                        api.close(
                            PopupChangeOptions {
                                reason: Some(ChangeReason::Action),
                                event: None,
                            },
                            value,
                            window,
                            cx,
                        );
                        if api.is_open() {
                            Err("Popup closing was refused".to_owned())
                        } else {
                            Ok(())
                        }
                    }),
                    Err(error) => {
                        if cfg!(debug_assertions) && local.debug.get() {
                            eprintln!("dialog error {error} action {source:?}");
                        }
                        local.errors.borrow_mut().insert(id, error.clone());
                        Err(error.to_string())
                    }
                };
                for waiter in waiters {
                    let _ = waiter.send(outcome.clone());
                }
                window.refresh();
            });
        })
        .detach();
}

/// Alert dialog counterpart of [`DialogBackdrop`].
pub use self::DialogBackdrop as AlertDialogBackdrop;

/// Alert dialog counterpart of [`DialogBackdropState`].
pub use self::DialogBackdropState as AlertDialogBackdropState;

/// Alert dialog counterpart of [`DialogTrigger`].
pub use self::DialogTrigger as AlertDialogTrigger;

/// Alert dialog counterpart of [`DialogTriggerProps`].
pub use self::DialogTriggerProps as AlertDialogTriggerProps;

/// Alert dialog counterpart of [`DialogTriggerState`].
pub use self::DialogTriggerState as AlertDialogTriggerState;

/// Alert dialog counterpart of [`DialogClose`].
pub use self::DialogClose as AlertDialogClose;

/// Alert dialog counterpart of [`DialogCloseProps`].
pub use self::DialogCloseProps as AlertDialogCloseProps;

/// Alert dialog counterpart of [`DialogCloseState`].
pub use self::DialogCloseState as AlertDialogCloseState;

/// Alert dialog counterpart of [`DialogContent`].
pub use self::DialogContent as AlertDialogContent;

/// Alert dialog counterpart of [`DialogContentProps`].
pub use self::DialogContentProps as AlertDialogContentProps;

/// Alert dialog counterpart of [`DialogContentState`].
pub use self::DialogContentState as AlertDialogContentState;

/// Alert dialog counterpart of [`DialogTitle`].
pub use self::DialogTitle as AlertDialogTitle;

/// Alert dialog counterpart of [`DialogDescription`].
pub use self::DialogDescription as AlertDialogDescription;

/// Alert dialog counterpart of [`DialogShortcut`].
pub use self::DialogShortcut as AlertDialogShortcut;

/// Alert dialog counterpart of [`DialogShortcutProps`].
pub use self::DialogShortcutProps as AlertDialogShortcutProps;

/// Alert dialog counterpart of [`DialogShortcutState`].
pub use self::DialogShortcutState as AlertDialogShortcutState;
