use super::{
    Modal, PopupBehavior, PopupChangeOptions, PopupController, PopupLease, Presentation,
    layer_reason,
};
use crate::kernel::{ChangeReason, ChangeSource, InputEvent};
use crate::platform::{
    Align, Anchor, PopupContains, PositionOptions, PositionProps, Side, VirtualAnchor,
    bind_popup_layer, position_with_anchor,
};
use gpui::{
    Animation, AnimationExt as _, AnyElement, App, Bounds, Div, FocusHandle, Pixels, Role,
    SharedString, Window, anchored, canvas, deferred, div, prelude::*,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

// GPUI's debug tree omits hidden. Read that flag from the actual AccessKit
// node during a mounted shortcut test, before GPUI serializes its projection.
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "shortcuts")))]
thread_local! {
    pub(crate) static LAST_HINT_HIDDEN: Cell<Option<bool>> = const { Cell::new(None) };
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "popover")))]
thread_local! {
    pub(crate) static LAST_ARROW_HIDDEN: Cell<Option<bool>> = const { Cell::new(None) };
}

#[cfg(all(
    test,
    any(
        not(sdk_focus),
        sdk_focus = "popups",
        sdk_focus = "dialog",
        sdk_focus = "menus"
    )
))]
thread_local! {
    static HIDDEN_SURFACES: Cell<usize> = const { Cell::new(0) };
}

#[cfg(all(
    test,
    any(
        not(sdk_focus),
        sdk_focus = "popups",
        sdk_focus = "dialog",
        sdk_focus = "menus"
    )
))]
pub(crate) fn hidden_surface_count(cx: &mut gpui::VisualTestContext) -> usize {
    cx.update(|window, cx| {
        HIDDEN_SURFACES.set(0);
        window.draw(cx).clear(cx);
        HIDDEN_SURFACES.take()
    })
}

// GPUI runs synthetic children only for elements with an accessible role.
// A hidden group also excludes the decorative or exiting subtree.
pub(crate) fn hidden_surface(element: gpui::Stateful<Div>) -> gpui::Stateful<Div> {
    element.role(Role::Group).a11y_synthetic_children(|tree| {
        tree.parent_node().set_hidden();
        #[cfg(all(
            test,
            any(
                not(sdk_focus),
                sdk_focus = "popups",
                sdk_focus = "dialog",
                sdk_focus = "menus"
            )
        ))]
        if tree.parent_node().is_hidden() {
            HIDDEN_SURFACES.set(HIDDEN_SURFACES.get() + 1);
        }
    })
}

// The trigger already announces the keys. Suppress the visual hint and its children.
pub(super) fn shortcut_accessibility(node: &mut gpui::accesskit::Node) {
    node.set_hidden();
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "shortcuts")))]
    LAST_HINT_HIDDEN.set(Some(node.is_hidden()));
}

pub(crate) fn shortcut_hint(hint: AnyElement) -> AnyElement {
    div()
        .id("popup-shortcut")
        .role(Role::Label)
        .a11y_synthetic_children(|tree| shortcut_accessibility(tree.parent_node()))
        .child(hint)
        .into_any_element()
}

/// Which target receives focus at opening or closing.
#[derive(Clone, Debug, Default)]
pub enum PopupFocusTarget {
    /// Select the first focusable descendant on open.
    #[default]
    Auto,
    /// Focus the content.
    Content,
    /// Focus the active trigger.
    Trigger,
    /// Leave focus where it is.
    None,
    /// Focus a particular element.
    Handle(FocusHandle),
}

/// Options for a popup trigger.
#[derive(Clone, Debug)]
pub struct PopupTriggerProps<P = ()> {
    /// Prevents the trigger from opening the popup.
    pub disabled: bool,
    /// Keeps a disabled trigger in the tab order.
    #[doc(alias = "focusableWhenDisabled")]
    pub focusable_when_disabled: bool,
    /// Accessible label, also used to name a dialog with no title.
    pub label: Option<SharedString>,
    /// Data this trigger hands to the popup.
    pub payload: Option<P>,
}

impl<P> Default for PopupTriggerProps<P> {
    fn default() -> Self {
        Self {
            disabled: false,
            focusable_when_disabled: false,
            label: None,
            payload: None,
        }
    }
}

/// Options for popup content. GPUI has no DOM portal container.
#[derive(Clone, Debug, Default)]
pub struct PopupContentProps {
    /// Accessible label explicitly supplied by the app.
    pub label: Option<SharedString>,
    /// Placement side.
    pub side: Option<Side>,
    /// Alignment on that side. Defaults to center.
    pub align: Option<Align>,
    /// Space from the anchor. Defaults to four pixels.
    #[doc(alias = "sideOffset")]
    pub side_offset: Option<Pixels>,
    /// Shift along the anchor.
    #[doc(alias = "alignOffset")]
    pub align_offset: Option<Pixels>,
    /// Space to leave at the window boundaries.
    #[doc(alias = "collisionPadding")]
    pub collision_padding: Option<Pixels>,
    /// Space to leave between the arrow and the popup corners.
    #[doc(alias = "arrowPadding")]
    pub arrow_padding: Option<Pixels>,
    /// Alternate anchor.
    pub anchor: Option<Anchor>,
    /// Focus destination on open.
    #[doc(alias = "initialFocus")]
    pub initial_focus: PopupFocusTarget,
    /// Focus destination on close, or the trigger by default.
    #[doc(alias = "finalFocus")]
    pub final_focus: Option<PopupFocusTarget>,
    /// Keep children mounted and hidden while closed.
    #[doc(alias = "keepMounted")]
    pub keep_mounted: bool,
}

/// State of one trigger.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PopupTriggerState {
    /// Whether this trigger owns the open popup.
    pub open: bool,
    /// Whether pressing is disabled.
    pub disabled: bool,
}

/// Content's render state.
#[derive(Clone, Debug)]
pub struct PopupContentState<P = ()> {
    /// Whether the popup is open.
    pub open: bool,
    /// Effective modality.
    pub modal: Modal,
    /// Current presentation.
    pub presentation: Presentation,
    /// The preset's `data-modality` while open, either "keyboard" or "pointer".
    /// Absent when the preset does not track input.
    pub modality: Option<&'static str>,
    /// Data from the active trigger or controller.
    pub payload: Option<P>,
}

/// State for the arrow and backdrop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PopupPartState {
    /// Whether the popup is open.
    pub open: bool,
}

/// Slot names shared by popup components.
#[must_use]
#[doc(alias = "popupSlots")]
pub fn popup_slots() -> [&'static str; 8] {
    [
        "trigger",
        "content",
        "arrow",
        "backdrop",
        "close",
        "title",
        "description",
        "viewport",
    ]
}

// GPUI also calls on_hover after layout, before any input or following
// another event. Its default_prevented flag then belongs to no mouse move.
// Share one marker across the listeners installed by this paint.
#[derive(Clone, Default)]
pub(crate) struct HoverMove(Rc<Cell<bool>>);

impl HoverMove {
    pub(crate) fn watch(self, window: &mut Window) {
        window.on_mouse_event(move |_: &gpui::MouseMoveEvent, phase, _, _| {
            if phase.capture() {
                self.0.set(true);
            }
        });
    }

    pub(crate) fn canceled(&self, window: &Window) -> bool {
        self.0.get() && window.default_prevented()
    }
}

type FocusAction = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(Default)]
pub(super) struct TriggerTarget {
    id: SharedString,
    enabled: Cell<bool>,
    hover_enabled: Cell<bool>,
    hover_revision: Cell<u64>,
    pub(super) focus: RefCell<Option<FocusHandle>>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    unregister: RefCell<Option<UnregisterShortcut>>,
    // GPUI test windows can activate AccessKit but cannot dispatch its actions.
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "popups")))]
    pub(super) accessible_press: RefCell<Option<FocusAction>>,
}

impl TriggerTarget {
    fn invalidate_hover(&self) {
        self.hover_revision
            .set(self.hover_revision.get().wrapping_add(1));
    }
}

impl<P, R> PopupController<P, R> {
    pub(super) fn reconcile_trigger_policy(
        &self,
        disabled: bool,
        open_on_hover: bool,
        window: &mut Window,
    ) {
        let mut popup = self.0.borrow_mut();
        if popup.options.disabled == disabled && popup.options.open_on_hover == open_on_hover {
            return;
        }
        for target in popup.triggers.iter().filter_map(std::rc::Weak::upgrade) {
            target.invalidate_hover();
        }
        // An open surface can have a pending close. Only discard timers
        // here when they cannot represent an existing surface's dismissal.
        if !popup.state.open {
            popup.next_hover.take();
            popup.next_focus.take();
        }
        window.refresh();
    }
}

type UnregisterShortcut = Box<dyn FnOnce(&mut App)>;

struct TriggerBinding<P, R> {
    mount: PopupLease<P, R>,
    target: Rc<TriggerTarget>,
    focus: Rc<RefCell<Option<FocusAction>>>,
    watches: RefCell<Vec<gpui::Subscription>>,
    shortcut: RefCell<Option<(SharedString, ShortcutAction)>>,
}

impl<P, R> Drop for TriggerBinding<P, R> {
    fn drop(&mut self) {
        let Some(owner) = self.mount.owner.upgrade() else {
            return;
        };
        let mut popup = owner.borrow_mut();
        if !popup.state.open && popup.state.trigger.as_ref() == Some(&self.target.id) {
            popup.state.trigger = popup
                .triggers
                .iter()
                .filter_map(|t| t.upgrade())
                .find(|target| !Rc::ptr_eq(target, &self.target))
                .map(|target| target.id.clone());
            popup.trigger_focus = None;
            popup.trigger_label = None;
            popup.anchor = None;
        }
    }
}

// An inset child measures the padding box, excluding the trigger's border.
// Forward the original layout ID so placement sees the whole trigger.
struct MeasuredTrigger<P, R> {
    element: AnyElement,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    release: Option<PopupController<P, R>>,
    hover_move: Option<HoverMove>,
    watch_escape: bool,
}

impl<P: Clone + PartialEq + 'static, R: Clone + 'static> gpui::Element for MeasuredTrigger<P, R> {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<gpui::ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&gpui::GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (gpui::LayoutId, ()) {
        (self.element.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&gpui::GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.bounds.set(bounds);
        self.element.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&gpui::GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.element.paint(window, cx);
        if let Some(controller) = &self.release {
            controller.watch_release(window);
        }
        if let Some(watch) = self.hover_move.take() {
            watch.watch(window);
        }
        if self.watch_escape {
            window.on_mouse_event(|event: &gpui::MouseMoveEvent, phase, window, cx| {
                if phase.capture() {
                    super::warm::moved_after_escape(event.position, window, cx);
                }
            });
        }
    }
}

fn watch_trigger_focus<P: Clone + PartialEq + 'static, R: Clone + 'static>(
    controller: &PopupController<P, R>,
    action: std::rc::Weak<RefCell<Option<FocusAction>>>,
    focus: &FocusHandle,
    window: &mut Window,
    cx: &mut App,
) -> Vec<gpui::Subscription> {
    let owner = Rc::downgrade(&controller.0);
    let enter = window.on_focus_in(focus, cx, move |window, cx| {
        if owner
            .upgrade()
            .is_some_and(|popup| std::mem::take(&mut popup.borrow_mut().restore_preview_focus))
        {
            return;
        }
        if crate::kernel::is_focus_from_keyboard(window)
            && let Some(action) = action.upgrade().and_then(|a| a.borrow().clone())
        {
            action(window, cx);
        }
    });
    let weak = Rc::downgrade(&controller.0);
    let leave = window.on_focus_out(focus, cx, move |_, window, cx| {
        let weak = weak.clone();
        window.defer(cx, move |window, cx| {
            let Some(owner) = weak.upgrade() else { return };
            let mut popup = owner.borrow_mut();
            if popup
                .triggers
                .iter()
                .filter_map(|t| t.upgrade())
                .any(|target| {
                    target.enabled.get()
                        && target
                            .focus
                            .borrow()
                            .as_ref()
                            .is_some_and(|h| h.contains_focused(window, cx))
                })
                || popup
                    .content_focus
                    .as_ref()
                    .is_some_and(|h| h.contains_focused(window, cx))
            {
                return;
            }
            if popup.state.open && popup.opening_reason == ChangeReason::TriggerHover {
                return;
            }
            popup.next_focus.take();
            drop(popup);
            PopupController(owner).close(
                PopupChangeOptions {
                    reason: Some(ChangeReason::FocusOut),
                    event: None,
                },
                None,
                window,
                cx,
            );
        });
    });
    vec![enter, leave]
}

// GPUI dispatches a touch tap as a mouse press and release in a single
// dispatch. Focusing the element prevents the down event's default and
// that flag survives the release. Only the focused target owns this tap.
pub(crate) fn popup_click(
    event: &gpui::ClickEvent,
    focus: &FocusHandle,
    window: &Window,
) -> Option<InputEvent> {
    if matches!(event, gpui::ClickEvent::Mouse(_))
        && window.last_input_was_touch()
        && focus.is_focused(window)
    {
        return Some(InputEvent::from_click(
            event,
            crate::kernel::ChangeSource::Touch,
        ));
    }
    if window.default_prevented()
        || matches!(event,gpui::ClickEvent::Keyboard(click) if click.button==gpui::KeyboardButton::Enter)
    {
        return None;
    }
    Some(InputEvent::Click(event.clone()))
}

pub(super) fn trigger_expanded(
    preset: super::PopupPreset,
    modal: Modal,
    open: bool,
) -> Option<bool> {
    (preset.press && !(preset.behavior == PopupBehavior::Dialog && modal == Modal::Full))
        .then_some(open)
}

pub(super) fn trigger_accessibility(
    node: &mut gpui::accesskit::Node,
    preset: super::PopupPreset,
    disabled: bool,
) {
    if disabled {
        node.set_disabled();
    }
    if preset.press
        && let Some(role) = preset.role
    {
        node.set_has_popup(match role {
            Role::Menu => gpui::accesskit::HasPopup::Menu,
            Role::ListBox => gpui::accesskit::HasPopup::Listbox,
            _ => gpui::accesskit::HasPopup::Dialog,
        });
    }
}

/// Renders an app element as a popup trigger.
#[allow(clippy::too_many_arguments)]
#[doc(alias = "popupTrigger")]
pub fn popup_trigger<P: Clone + PartialEq + 'static, R: Clone + 'static, E>(
    controller: &PopupController<P, R>,
    id: SharedString,
    focus: FocusHandle,
    anchor: Option<Anchor>,
    props: PopupTriggerProps<P>,
    window: &mut Window,
    cx: &mut App,
    render: impl FnOnce(PopupTriggerState) -> E,
) -> AnyElement
where
    E: gpui::Element + InteractiveElement + ParentElement + Styled,
{
    popup_trigger_with_options(
        controller,
        id,
        focus,
        anchor,
        props,
        TriggerInteraction::default(),
        window,
        cx,
        render,
    )
}

type ShortcutAction = Rc<dyn Fn(&gpui::KeyDownEvent, &mut Window, &mut App)>;

#[derive(Clone, Debug, Default)]
pub(crate) struct TriggerInteraction {
    pub(crate) press: bool,
    pub(crate) shortcut: Option<SharedString>,
    pub(crate) shortcut_layer: Option<Rc<Cell<Option<u32>>>>,
    pub(crate) toggleable: bool,
    pub(crate) close_on_press: bool,
    pub(crate) hint_keys: Option<SharedString>,
    pub(crate) description: Option<SharedString>,
    pub(crate) tooltip_labels_trigger: Option<bool>,
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn popup_trigger_with_options<P: Clone + PartialEq + 'static, R: Clone + 'static, E>(
    controller: &PopupController<P, R>,
    id: SharedString,
    focus: FocusHandle,
    anchor: Option<Anchor>,
    props: PopupTriggerProps<P>,
    interaction: TriggerInteraction,
    window: &mut Window,
    cx: &mut App,
    render: impl FnOnce(PopupTriggerState) -> E,
) -> AnyElement
where
    E: gpui::Element + InteractiveElement + ParentElement + Styled,
{
    let mut popup = controller.0.borrow_mut();
    let mut preset = popup.preset;
    preset.press |= interaction.press;
    let hover_enabled = preset.hover && (!preset.press || popup.options.open_on_hover);
    let open_delay = popup.options.delay.or(preset.delay).unwrap_or_default();
    let close_delay = popup
        .options
        .close_delay
        .or(preset.close_delay)
        .unwrap_or_default();
    let disabled = props.disabled;
    let active = popup.state.trigger.get_or_insert_with(|| id.clone()) == &id;
    let open = popup.state.open && active;
    let controls = (preset.press && active).then(|| popup.panel_target.clone());
    let expanded = trigger_expanded(preset, popup.state.modal, open);
    popup.triggers.retain(|target| target.strong_count() != 0);
    drop(popup);
    let mut el = render(PopupTriggerState { open, disabled }).id(id.clone());
    if preset.modality {
        el = el.capture_key_down(modality_keys(controller, Some(id.clone())));
    }
    let authored_role = el.a11y_role();
    let button_keys = matches!(authored_role, None | Some(Role::Button));
    if preset.press {
        if authored_role.is_none() {
            el = el.role(Role::Button);
        }
        if let Some(expanded) = expanded {
            el = el.aria_expanded(expanded);
        }
    }
    if preset.press || (disabled && preset.behavior != PopupBehavior::HoverCard) {
        el = el.a11y_synthetic_children(move |tree| {
            trigger_accessibility(tree.parent_node(), preset, disabled);
            if let Some(controls) = &controls {
                controls.link(tree.parent_node());
            }
        });
    }
    if !disabled || props.focusable_when_disabled {
        el = el.track_focus(&focus);
    }
    if let Some(label) = props.label.clone() {
        el = el.aria_label(label);
    }
    if let Some(description) = &interaction.description {
        el = el.aria_description(description.clone());
    }
    if let Some(keys) = interaction
        .shortcut
        .as_ref()
        .or(interaction.hint_keys.as_ref())
    {
        let platform = if crate::platform::is_apple(cx) {
            crate::platform::ShortcutPlatform::Apple
        } else {
            crate::platform::ShortcutPlatform::Other
        };
        el = el.aria_keyshortcuts(crate::platform::aria_keyshortcuts(keys, platform));
    }
    let binding_id = SharedString::from(format!(
        "popup-trigger-{:p}-{id}",
        Rc::as_ptr(&controller.0)
    ));
    let binding = window.use_keyed_state(binding_id, cx, |_, cx| {
        cx.on_release(|binding: &mut TriggerBinding<P, R>, cx| {
            if let Some(unregister) = binding.target.unregister.take() {
                unregister(cx);
            }
        })
        .detach();
        let target = Rc::new(TriggerTarget {
            id: id.clone(),
            ..Default::default()
        });
        controller
            .0
            .borrow_mut()
            .triggers
            .push(Rc::downgrade(&target));
        TriggerBinding {
            target,
            focus: Rc::default(),
            watches: RefCell::default(),
            shortcut: RefCell::default(),
            mount: controller.mount(),
        }
    });
    let target = binding.read(cx).target.clone();
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "popups")))]
    target.accessible_press.take();
    let enabled = !disabled;
    let enabled_changed = target.enabled.replace(enabled) != enabled;
    let hover_changed = target.hover_enabled.replace(hover_enabled) != hover_enabled;
    if enabled_changed || hover_changed {
        target.invalidate_hover();
    }
    let keys_changed = binding
        .read(cx)
        .shortcut
        .borrow()
        .as_ref()
        .map(|(keys, _)| keys)
        != interaction.shortcut.as_ref();
    if disabled || keys_changed {
        binding.read(cx).shortcut.take();
        if let Some(unregister) = target.unregister.take() {
            unregister(cx);
        }
    }
    let previous = target
        .focus
        .replace((!disabled || props.focusable_when_disabled).then(|| focus.clone()));
    if preset.focus && previous.as_ref() != Some(&focus) {
        let action = Rc::downgrade(&binding.read(cx).focus);
        let watches = watch_trigger_focus(controller, action, &focus, window, cx);
        binding.read(cx).watches.replace(watches);
    }
    let bounds = target.bounds.clone();
    let hover_move = (hover_enabled && !disabled).then(HoverMove::default);
    let measure = {
        let bounds = bounds.clone();
        let release = active.then(|| controller.clone());
        let hover_move = hover_move.clone();
        let watch_escape = preset.group && super::warm::has_escape_guard(window, cx);
        move |element| {
            MeasuredTrigger {
                element,
                bounds,
                release,
                hover_move,
                watch_escape,
            }
            .into_any_element()
        }
    };
    let anchor = anchor.or_else(|| Some(VirtualAnchor::Rect(Rc::new(move || bounds.get())).into()));
    if active {
        let mut popup = controller.0.borrow_mut();
        popup.trigger_focus = Some(focus.clone());
        popup.trigger_label.clone_from(&props.label);
        popup.anchor = anchor.clone();
    }
    if disabled {
        binding.read(cx).focus.take();
        if hover_enabled && open {
            let controller = controller.clone();
            el = el.on_hover(move |hovered, window, cx| {
                if !*hovered {
                    schedule_hover_close(&controller, close_delay, window, cx);
                }
            });
        }
        return measure(el.into_any_element());
    }
    // Mouse-down focuses the next trigger before its click hands over
    // the open panel. An ordinary focus move to that trigger still leaves it.
    if preset.press && !active && controller.is_open() {
        let owner = Rc::downgrade(&controller.0);
        let pressed = focus.clone();
        el = el.capture_any_mouse_down(move |_, _, _| {
            if let Some(owner) = owner.upgrade() {
                owner.borrow_mut().pressed_trigger = Some(pressed.clone());
            }
        });
    }
    let lease = Rc::downgrade(&target);
    let hover_revision = target.hover_revision.get();
    let tooltip_toggle = interaction.toggleable;
    let trigger_focus = focus.clone();
    let activate = Rc::new({
        let weak = Rc::downgrade(&controller.0);
        move |toggle: bool, reason, event, window: &mut Window, cx: &mut App| {
            let (Some(inner), Some(trigger)) =
                (weak.upgrade(), lease.upgrade().filter(|t| t.enabled.get()))
            else {
                return;
            };
            let controller = PopupController(inner);
            if controller.detached() {
                return;
            }
            let mut popup = controller.0.borrow_mut();
            if (matches!(
                reason,
                ChangeReason::TriggerHover | ChangeReason::TriggerFocus
            ) && (popup.options.disabled || trigger.hover_revision.get() != hover_revision))
                || (reason == ChangeReason::TriggerHover
                    && (!preset.hover || (preset.press && !popup.options.open_on_hover)))
            {
                return;
            }
            let was_open = popup.state.open;
            // A toggleable tooltip has its own press policy. Disabling it
            // still permits a press to close a previously pinned tooltip.
            if tooltip_toggle
                && reason == ChangeReason::TriggerPress
                && popup.options.disabled
                && (!was_open || popup.opening_reason == ChangeReason::TriggerHover)
            {
                return;
            }
            let active = was_open && popup.state.trigger.as_ref() == Some(&id);
            let close_tooltip = reason == ChangeReason::TriggerPress
                && popup.preset.behavior == PopupBehavior::Tooltip
                && !tooltip_toggle;
            if close_tooltip {
                popup.next_hover.take();
                popup.next_focus.take();
                if !was_open {
                    return;
                }
            }
            let shortcut_close = was_open && reason == ChangeReason::Shortcut;
            let pin_hover = !shortcut_close
                && toggle
                && active
                && (popup.preset.behavior != PopupBehavior::Tooltip || tooltip_toggle)
                && popup.opening_reason == ChangeReason::TriggerHover;
            let closing = close_tooltip || (toggle && active && !pin_hover) || shortcut_close;
            if pin_hover {
                popup.opening_reason = ChangeReason::TriggerPress;
                popup.next_hover.take();
                let content = popup.content_focus.clone();
                drop(popup);
                if preset.press
                    && let Some(content) = content
                {
                    focus_content(&content, window, cx);
                }
                return;
            }
            let options = PopupChangeOptions {
                reason: Some(reason),
                event,
            };
            if closing {
                drop(popup);
                controller.close(options, None, window, cx);
                return;
            }
            if was_open && reason == ChangeReason::TriggerFocus {
                popup.opening_reason = reason;
                popup.next_hover.take();
            }
            if active {
                // Re-entering the same trigger preserves a controller-supplied payload and anchor.
                return;
            }
            let previous = (
                popup.state.trigger.clone(),
                popup.state.payload.clone(),
                popup.trigger_focus.clone(),
                popup.trigger_label.clone(),
                popup.anchor.clone(),
            );
            if was_open {
                popup.open_anchor = None;
            }
            popup.state.trigger = Some(id.clone());
            popup.trigger_focus = Some(focus.clone());
            popup.trigger_label.clone_from(&props.label);
            popup.anchor = anchor.clone();
            drop(popup);
            controller.write_payload(props.payload.clone(), &options);
            if !was_open && !controller.change(true, options.clone(), None, window, cx) {
                let (trigger, payload, focus, label, anchor) = previous;
                let mut popup = controller.0.borrow_mut();
                popup.state.trigger = trigger;
                popup.trigger_focus = focus;
                popup.trigger_label = label;
                popup.anchor = anchor;
                drop(popup);
                controller.restore_payload(payload, &options);
            }
            window.refresh();
        }
    });
    if let Some(keys) = interaction.shortcut {
        let activate_shortcut = activate.clone();
        binding.read(cx).shortcut.replace(Some((
            keys.clone(),
            Rc::new(move |event, window, cx| {
                activate_shortcut(
                    true,
                    ChangeReason::Shortcut,
                    Some(InputEvent::Key(event.clone())),
                    window,
                    cx,
                );
            }),
        )));
        if target.unregister.borrow().is_none() {
            let action_source = binding.downgrade();
            let unregister = crate::shortcuts::register_shortcut(
                keys.to_string(),
                move |event, window, cx| {
                    let action = action_source.upgrade().and_then(|entity| {
                        entity
                            .read(cx)
                            .shortcut
                            .borrow()
                            .as_ref()
                            .map(|(_, action)| action.clone())
                    });
                    if let Some(action) = action {
                        action(event, window, cx);
                    }
                },
                crate::shortcuts::ShortcutOptions {
                    layer: interaction.shortcut_layer.map(|order| {
                        Rc::new(move || crate::shortcuts::ShortcutLayer::Popup(order.get()))
                            as Rc<dyn Fn() -> _>
                    }),
                    ..Default::default()
                },
                window,
                cx,
            );
            target.unregister.replace(Some(Box::new(unregister)));
        }
    }
    let tooltip_press = preset.behavior == PopupBehavior::Tooltip
        && (interaction.toggleable || interaction.close_on_press);
    // Fields, links and preview-only triggers keep their own primary action.
    if preset.press && button_keys {
        // GPUI otherwise synthesizes a mouse press at the node center for
        // AccessKit Click. No pointer or physical key initiated this action.
        let activate_assistive = activate.clone();
        let assistive_press = move |window: &mut Window, cx: &mut App| {
            crate::kernel::with_source(ChangeSource::Keyboard, || {
                activate_assistive(true, ChangeReason::TriggerPress, None, window, cx);
            });
        };
        #[cfg(all(test, any(not(sdk_focus), sdk_focus = "popups")))]
        target
            .accessible_press
            .replace(Some(Rc::new(assistive_press.clone())));
        el = el.on_a11y_action(gpui::AccessibleAction::Click, move |_, window, cx| {
            assistive_press(window, cx);
        });
    }
    if preset.press || tooltip_press {
        let enter_focus = trigger_focus.clone();
        let activate_enter = activate.clone();
        let activate_click = activate.clone();
        let click_focus = trigger_focus.clone();
        el = el
            .on_key_down(move |event, window, cx| {
                let stroke = &event.keystroke;
                if button_keys
                    && enter_focus.is_focused(window)
                    && !window.default_prevented()
                    && stroke.key == "enter"
                    && !stroke.modifiers.modified()
                    && !event.is_held
                {
                    activate_enter(
                        true,
                        ChangeReason::TriggerPress,
                        Some(InputEvent::Key(event.clone())),
                        window,
                        cx,
                    );
                    if preset.press {
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                }
            })
            .on_click(move |event, window, cx| {
                if !button_keys && matches!(event, gpui::ClickEvent::Keyboard(_)) {
                    return;
                }
                if let Some(input) = popup_click(event, &click_focus, window) {
                    activate_click(true, ChangeReason::TriggerPress, Some(input), window, cx);
                }
            });
    }
    if preset.focus {
        let activate = activate.clone();
        let focus = trigger_focus.clone();
        let delay = preset.focus_delay.unwrap_or(open_delay);
        let weak = Rc::downgrade(&controller.0);
        binding
            .read(cx)
            .focus
            .replace(Some(Rc::new(move |window, cx| {
                if let Some(popup) = weak.upgrade() {
                    let focus = focus.clone();
                    let activate = activate.clone();
                    let open = move |window: &mut Window, cx: &mut App| {
                        if focus.contains_focused(window, cx) {
                            crate::kernel::with_source(ChangeSource::Keyboard, || {
                                activate(false, ChangeReason::TriggerFocus, None, window, cx);
                            });
                        }
                    };
                    if delay.is_zero() || popup.borrow().state.open {
                        // Focus listeners run during draw, when GPUI ignores
                        // refresh. Apply the new preview after that frame.
                        window.defer(cx, open);
                    } else {
                        let executor = cx.background_executor().clone();
                        popup.borrow_mut().next_focus = Some(window.spawn(cx, async move |cx| {
                            executor.timer(delay).await;
                            let _ = cx.update(open);
                        }));
                    }
                }
            })));
    }
    if let Some(hover_move) = hover_move {
        let controller = controller.clone();
        el = el.on_hover(move |hovered, window, cx| {
            let activate = activate.clone();
            if *hovered {
                if controller.0.borrow().options.disabled
                    || hover_move.canceled(window)
                    || window.last_input_was_touch()
                    || (preset.group && super::warm::hover_blocked(&controller, window, cx))
                {
                    return;
                }
                let delay = if controller.is_open() {
                    std::time::Duration::ZERO
                } else if preset.group {
                    super::warm::delay(open_delay, window, cx)
                } else {
                    open_delay
                };
                controller.schedule(delay, window, cx, move |_, window, cx| {
                    activate(false, ChangeReason::TriggerHover, None, window, cx);
                });
            } else if !over_popup(&controller, window) {
                schedule_hover_close(&controller, close_delay, window, cx);
            }
        });
    }
    if preset.behavior != PopupBehavior::Tooltip {
        let controller = controller.clone();
        el = el.on_key_down(move |event, window, cx| {
            if !window.default_prevented()
                && event.keystroke.key == "tab"
                && !event.keystroke.modifiers.shift
                && controller.is_open()
            {
                let focus = controller.0.borrow().content_focus.clone();
                if let Some(focus) = focus {
                    let origin = window.focused(cx);
                    focus_content(&focus, window, cx);
                    // GPUI has no tabbable query. If the preview has no
                    // focusable child, leave Tab to normal page traversal.
                    if preset.behavior == PopupBehavior::HoverCard && focus.is_focused(window) {
                        if let Some(origin) = origin {
                            origin.focus(window, cx);
                        }
                        return;
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                }
            }
        });
    }
    measure(el.into_any_element())
}

fn over_popup<P, R>(controller: &PopupController<P, R>, window: &Window) -> bool {
    let point = window.mouse_position();
    let popup = controller.0.borrow();
    popup
        .content_bounds
        .get()
        .is_some_and(|bounds| bounds.contains(&point))
        || popup
            .triggers
            .iter()
            .filter_map(|target| target.upgrade())
            .any(|target| target.bounds.get().contains(&point))
}

fn schedule_hover_close<P: Clone + PartialEq + 'static, R: Clone + 'static>(
    controller: &PopupController<P, R>,
    delay: std::time::Duration,
    window: &mut Window,
    cx: &mut App,
) {
    controller.schedule(delay, window, cx, |controller, window, cx| {
        if over_popup(&controller, window) {
            return;
        }
        let retain = {
            let popup = controller.0.borrow();
            popup
                .content_focus
                .as_ref()
                .is_some_and(|panel| panel.contains_focused(window, cx))
                || (popup.preset.press && popup.opening_reason != ChangeReason::TriggerHover)
                || (popup.opening_reason == ChangeReason::TriggerFocus
                    && popup
                        .trigger_focus
                        .as_ref()
                        .is_some_and(|h| h.contains_focused(window, cx)))
        };
        if retain {
            return;
        }
        controller.set_open(
            false,
            PopupChangeOptions {
                reason: Some(ChangeReason::TriggerHover),
                event: None,
            },
            window,
            cx,
        );
    });
}

fn focus_content(focus: &FocusHandle, window: &mut Window, cx: &mut App) {
    focus.focus(window, cx);
    window.focus_next(cx);
    if !focus.contains_focused(window, cx) {
        focus.focus(window, cx);
    }
}

fn schedule_initial_focus<P: 'static, R: 'static>(
    controller: &PopupController<P, R>,
    panel: &FocusHandle,
    source: ChangeSource,
    setting: PopupFocusTarget,
    preferred: impl FnOnce() -> Option<FocusHandle> + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let session = controller.0.borrow().session;
    let owner = Rc::downgrade(&controller.0);
    let panel = panel.clone();
    window.defer(cx, move |window, cx| {
        let Some(owner) = owner.upgrade() else {
            return;
        };
        let popup = owner.borrow();
        if !popup.state.open
            || popup.session != session
            || popup.content_focus.as_ref() != Some(&panel)
            || popup
                .rules
                .as_ref()
                .is_some_and(|rules| (rules.child_active)())
            || !panel.is_rendered(window)
        {
            return;
        }
        drop(popup);
        match setting {
            PopupFocusTarget::Auto if source == ChangeSource::Touch => panel.focus(window, cx),
            PopupFocusTarget::Auto => match preferred() {
                Some(handle) if handle.is_rendered(window) => handle.focus(window, cx),
                _ => focus_content(&panel, window, cx),
            },
            PopupFocusTarget::Handle(handle) if handle.is_rendered(window) => {
                handle.focus(window, cx)
            }
            PopupFocusTarget::Content | PopupFocusTarget::Handle(_) => panel.focus(window, cx),
            PopupFocusTarget::Trigger | PopupFocusTarget::None => return,
        }
        if panel.contains_focused(window, cx) {
            crate::text::select_initial_text(window, cx);
        }
    });
}

struct ContentBinding<P, R> {
    _mount: PopupLease<P, R>,
    _watch: gpui::Subscription,
}

fn watch_content_focus<P: Clone + PartialEq + 'static, R: Clone + 'static>(
    controller: &PopupController<P, R>,
    focus: &FocusHandle,
    window: &mut Window,
    cx: &mut App,
) {
    controller.bind_return_route(focus, cx);
    controller.content_bound(window, cx);
    let key = SharedString::from(format!(
        "popup-content-focus-{:p}-{focus:?}",
        Rc::as_ptr(&controller.0)
    ));
    let owner = Rc::downgrade(&controller.0);
    let focus_target = focus.clone();
    window.use_keyed_state(key, cx, |window, cx| ContentBinding {
        _mount: controller.mount(),
        _watch: window.on_focus_out(focus, cx, move |event, window, cx| {
            let Some(session) = owner.upgrade().map(|popup| popup.borrow().session) else {
                return;
            };
            let owner = owner.clone();
            let focus = focus_target.clone();
            window.defer(cx, move |window, cx| {
                let Some(popup) = owner.upgrade() else { return };
                let controller = PopupController(popup);
                let mut popup = controller.0.borrow_mut();
                if popup.session != session
                    || !popup.state.open
                    || (popup.content_blur_held && window.focused(cx).is_none())
                    || focus.contains_focused(window, cx)
                    || popup
                        .rules
                        .as_ref()
                        .is_some_and(|rules| (rules.child_active)())
                    || !window.is_window_active()
                {
                    return;
                }
                let modal = popup.state.modal;
                let behavior = popup.preset.behavior;
                let pressed = popup.pressed_trigger.take();
                let at_trigger = popup
                    .trigger_focus
                    .iter()
                    .chain(pressed.iter())
                    .any(|focus| focus.contains_focused(window, cx));
                drop(popup);
                // Removing the focused child is not a move to the page. Give
                // the child view a chance to pick a successor before recovering.
                let lost_child = behavior != PopupBehavior::Tooltip
                    && focus.is_rendered(window)
                    && event
                        .blurred
                        .upgrade()
                        .is_none_or(|old| !old.is_rendered(window))
                    && window
                        .focused(cx)
                        .is_none_or(|new| !new.is_rendered(window));
                if lost_child || matches!(modal, Modal::Full | Modal::TrapFocus) {
                    if crate::platform::covered_focus(&focus, window, cx) {
                        return;
                    }
                    focus_content(&focus, window, cx);
                } else if !at_trigger
                    && matches!(behavior, PopupBehavior::Popover | PopupBehavior::HoverCard)
                {
                    controller.close(
                        PopupChangeOptions {
                            reason: Some(ChangeReason::FocusOut),
                            event: None,
                        },
                        None,
                        window,
                        cx,
                    );
                }
            });
        }),
    });
}

pub(super) fn dialog_accessibility(node: &mut gpui::accesskit::Node, modal: Modal) {
    if modal == Modal::Full {
        node.set_modal();
    }
}

/// Composes the app's content with popup placement and layer dismissal.
/// After an outside press on a popup without a trigger, this slot can return
/// a zero-size release listener while the content itself is unmounted.
#[doc(alias = "popupContent")]
pub fn popup_content<P: Clone + PartialEq + 'static, R: Clone + 'static>(
    controller: &PopupController<P, R>,
    focus: FocusHandle,
    props: PopupContentProps,
    window: &mut Window,
    cx: &mut App,
    render: impl Fn(PopupContentState<P>) -> Div + 'static,
) -> Option<AnyElement> {
    popup_content_with_options(controller, focus, props, false, window, cx, render)
}

pub(crate) fn popup_content_with_options<P: Clone + PartialEq + 'static, R: Clone + 'static>(
    controller: &PopupController<P, R>,
    focus: FocusHandle,
    props: PopupContentProps,
    inline: bool,
    window: &mut Window,
    cx: &mut App,
    render: impl Fn(PopupContentState<P>) -> Div + 'static,
) -> Option<AnyElement> {
    render_popup_content(controller, focus, props, inline, None, window, cx, render)
}

pub(crate) fn popup_content_with_focus<P: Clone + PartialEq + 'static, R: Clone + 'static>(
    controller: &PopupController<P, R>,
    focus: FocusHandle,
    props: PopupContentProps,
    preferred: impl FnOnce() -> Option<FocusHandle> + 'static,
    window: &mut Window,
    cx: &mut App,
    render: impl Fn(PopupContentState<P>) -> Div + 'static,
) -> Option<AnyElement> {
    render_popup_content(
        controller,
        focus,
        props,
        false,
        Some(Box::new(preferred)),
        window,
        cx,
        render,
    )
}

// Keep the exit visible while presses fall through to the page. GPUI records
// the current content mask on each hitbox during prepaint. Paint runs later
// with the normal mask, including the panel's own overflow clipping.
pub(crate) struct ExitingPanel(pub(crate) AnyElement);

impl gpui::Element for ExitingPanel {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<gpui::ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&gpui::GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (gpui::LayoutId, ()) {
        (self.0.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&gpui::GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let empty = gpui::ContentMask {
            bounds: Bounds::default(),
        };
        window.with_content_mask(Some(empty), |window| self.0.prepaint(window, cx));
    }

    fn paint(
        &mut self,
        _: Option<&gpui::GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.0.paint(window, cx);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_popup_content<P: Clone + PartialEq + 'static, R: Clone + 'static>(
    controller: &PopupController<P, R>,
    focus: FocusHandle,
    props: PopupContentProps,
    inline: bool,
    preferred: Option<Box<dyn FnOnce() -> Option<FocusHandle>>>,
    window: &mut Window,
    cx: &mut App,
    render: impl Fn(PopupContentState<P>) -> Div + 'static,
) -> Option<AnyElement> {
    let mut popup = controller.0.borrow_mut();
    let state = PopupContentState {
        open: popup.state.open,
        modal: popup.state.modal,
        presentation: popup.state.presentation,
        modality: (popup.preset.modality && popup.state.open).then_some(
            if popup.pointer_modality {
                "pointer"
            } else {
                "keyboard"
            },
        ),
        payload: popup.state.payload.clone(),
    };
    const LAYER: &str = "popup-input";
    const PANEL: &str = "popup-content";
    let target = popup.panel_target.clone();
    let presentation = state.presentation;
    if !state.open {
        let duration = popup.options.exit_duration;
        let exiting = popup
            .state
            .mounted
            .then(|| popup.content_bounds.get())
            .flatten();
        let bind_panel = exiting.is_some() || props.keep_mounted;
        let listen = popup
            .outside_press
            .as_ref()
            .is_some_and(|press| press.restore.is_some())
            && !popup
                .triggers
                .iter()
                .any(|trigger| trigger.strong_count() != 0);
        if bind_panel {
            popup.title = None;
            popup.description = None;
        } else {
            popup.unbind_labels();
        }
        drop(popup);
        // With no trigger, the content slot is the only place to listen
        // between frames. Keep a zero-size listener, not a mounted panel.
        let listener = listen.then(|| {
            let key = SharedString::from(format!("popup-release-{}", controller.key()));
            window.use_keyed_state(key, cx, |_, _| controller.mount());
            let release = controller.clone();
            canvas(
                |_, _, _| {},
                move |_, (), window, _| release.watch_release(window),
            )
            .absolute()
            .size_0()
            .into_any_element()
        });
        if !bind_panel {
            return listener;
        }
        let with_listener = |panel: AnyElement| match listener {
            Some(listener) => div()
                .absolute()
                .size_0()
                .child(panel)
                .child(listener)
                .into_any_element(),
            None => panel,
        };
        let panel = render(state);
        // Retained and exiting panels still bind their authored children.
        // Read their labels together, after every child has had a chance to bind.
        {
            let mut popup = controller.0.borrow_mut();
            let named = props.label.is_some()
                || popup.title.is_some()
                || ((popup.preset.trigger_name || popup.preset.role == Some(Role::Dialog))
                    && popup.trigger_label.is_some());
            let described = popup.description.is_some();
            popup.bind_labels(named, described);
        }
        if let Some(bounds) = exiting {
            watch_content_focus(controller, &focus, window, cx);
            let id = SharedString::from(format!("popup-exit-{:p}", Rc::as_ptr(&controller.0)));
            let panel = panel
                .w(bounds.size.width)
                .h(bounds.size.height)
                .id(id.clone())
                .map(hidden_surface)
                .with_animation(id.clone(), Animation::new(duration), |panel, progress| {
                    panel.opacity(1. - progress)
                });
            let panel = ExitingPanel(target.wrap_at(Some(id.clone().into()), id.into(), panel));
            let exit = if presentation == Presentation::Sheet {
                // Anchored would flip a partially expanded sheet back into
                // the window. Keep its last position within the viewport.
                let fixed = div()
                    .absolute()
                    .top(bounds.origin.y)
                    .left(bounds.origin.x)
                    .child(panel);
                popup_viewport(presentation, fixed)
            } else {
                anchored()
                    .position(bounds.origin)
                    .child(panel)
                    .into_any_element()
            };
            return Some(with_listener(deferred(exit).into_any_element()));
        }
        let id = SharedString::from(format!("popup-kept-{:p}", Rc::as_ptr(&controller.0)));
        let hidden = target.wrap(hidden_surface(panel.hidden().id(id)));
        return Some(with_listener(if presentation == Presentation::Sheet {
            deferred(popup_viewport(presentation, hidden)).into_any_element()
        } else {
            hidden.into_any_element()
        }));
    }
    let preset = popup.preset;
    let trigger = popup.anchor.clone();
    let close_delay = popup
        .options
        .close_delay
        .or(preset.close_delay)
        .unwrap_or_default();
    let hover_enabled = preset.hover && (!preset.press || popup.options.open_on_hover);
    let anchor_closed = controller.clone();
    let is_sheet = state.presentation == Presentation::Sheet;
    let dismissible = popup.options.dismissible.unwrap_or(true);
    let snap_points = popup.options.sheet_snap_points.clone();
    let place_by_anchor = state.presentation == Presentation::Popover;
    // A controller can place the panel elsewhere without extending the trigger hit area.
    let anchor = popup
        .open_anchor
        .clone()
        .or(props.anchor)
        .or_else(|| trigger.clone());
    popup.content_focus = Some(focus.clone());
    popup.final_focus = props.final_focus.unwrap_or(PopupFocusTarget::Auto);
    let focus_pending = std::mem::take(&mut popup.initial_focus_pending);
    let content_bounds = popup.content_bounds.clone();
    let arrow = popup.arrow.clone();
    drop(popup);
    super::warm::change(
        controller,
        true,
        ChangeReason::Imperative,
        false,
        window,
        cx,
    );
    watch_content_focus(controller, &focus, window, cx);
    if let Some(source) = focus_pending
        && (preset.press || preferred.is_some())
    {
        schedule_initial_focus(
            controller,
            &focus,
            source,
            props.initial_focus,
            move || preferred.and_then(|resolve| resolve()),
            window,
            cx,
        );
    }
    let layer_id = SharedString::from(format!("popup-layer-{:p}", Rc::as_ptr(&controller.0)));
    let controller = controller.clone();
    let modal = state.modal;
    let mounted = target.clone();
    let build = move |geometry, arrow_anchor, window: &mut Window, cx: &mut App| {
        {
            let mut popup = controller.0.borrow_mut();
            popup.geometry = geometry;
            popup.arrow_anchor = arrow_anchor;
            popup.title = None;
            popup.description = None;
        }
        let measured = content_bounds.clone();
        let release = controller.clone();
        let mut el = render(state.clone())
            .relative()
            .child(
                canvas(
                    move |bounds, _, _| measured.set(Some(bounds)),
                    move |_, (), window, _| release.watch_release(window),
                )
                .absolute()
                .inset_0(),
            )
            .id(PANEL)
            .track_focus(&focus);
        {
            let mut popup = controller.0.borrow_mut();
            if popup.arrow_anchor.take().is_some() || geometry.is_none() {
                popup.arrow = None;
                if let Some(geometry) = popup.geometry.as_mut() {
                    geometry.arrow = None;
                }
            }
            let name = props
                .label
                .clone()
                .or_else(|| popup.title.clone())
                .or_else(|| {
                    if preset.trigger_name || preset.role == Some(Role::Dialog) {
                        popup.trigger_label.clone()
                    } else {
                        None
                    }
                });
            let described = popup.description.is_some();
            popup.bind_labels(name.is_some(), described);
            if let Some(name) = name {
                el = el.aria_label(name);
            }
            if let Some(description) = popup.description.clone() {
                el = el.aria_description(description);
            }
        }
        if let Some(role) = preset.role {
            el = el.role(role);
            if matches!(role, Role::Dialog | Role::AlertDialog) {
                el = el.a11y_synthetic_children(move |tree| {
                    dialog_accessibility(tree.parent_node(), modal)
                });
            }
        }
        let el = bind_panel_input(el, &focus, &controller, modal, preset);
        let el = if hover_enabled {
            let controller = controller.clone();
            el.on_hover(move |hovered, window, cx| {
                if *hovered {
                    controller.0.borrow_mut().next_hover.take();
                } else {
                    schedule_hover_close(&controller, close_delay, window, cx);
                }
            })
        } else {
            el
        };
        let el = if is_sheet {
            super::sheet::bind(
                el,
                &controller,
                dismissible,
                snap_points.clone(),
                window,
                cx,
            )
        } else {
            el
        };
        let controller = controller.clone();
        let owner = Rc::downgrade(&controller.0);
        let dialog = preset.behavior == PopupBehavior::Dialog;
        let mut contains: Option<PopupContains> = None;
        if !dialog {
            let anchor = trigger.clone();
            contains = Some(Rc::new(move |point, _, _| {
                anchor
                    .as_ref()
                    .and_then(|anchor| anchor.rect())
                    .is_some_and(|bounds| bounds.contains(&point))
                    || owner.upgrade().is_some_and(|owner| {
                        owner
                            .borrow()
                            .triggers
                            .iter()
                            .filter_map(|t| t.upgrade())
                            .any(|target| {
                                target.enabled.get() && target.bounds.get().contains(&point)
                            })
                    })
            }));
        }
        let layer = bind_popup_layer(
            LAYER,
            if preset.press && el.a11y_role().is_some() {
                mounted.wrap(el)
            } else {
                el.into_any_element()
            },
            contains,
            matches!(modal, Modal::Full | Modal::Pointer),
            matches!(
                preset.behavior,
                PopupBehavior::HoverCard | PopupBehavior::Tooltip
            ),
            dialog,
            move |reason, event, window, cx| {
                controller.close(
                    PopupChangeOptions {
                        reason: Some(layer_reason(reason)),
                        event,
                    },
                    None,
                    window,
                    cx,
                );
            },
        );
        popup_viewport(presentation, layer)
    };
    if inline && !is_sheet {
        return Some(build(None, None, window, cx));
    }
    if let Some(anchor) = anchor.filter(|_| preset.placement && place_by_anchor) {
        let options = PositionProps {
            side: props.side,
            align: props.align,
            side_offset: props.side_offset,
            align_offset: props.align_offset,
            collision_padding: props.collision_padding,
            arrow_padding: props.arrow_padding,
            ..Default::default()
        }
        .options(PositionOptions {
            arrow,
            side: preset.side.unwrap_or_default(),
            align: Align::Center,
            ..Default::default()
        });
        let padding = options.arrow_padding;
        return Some(
            div()
                .id(layer_id)
                .child(position_with_anchor(
                    anchor,
                    (preset.press && preset.role.is_some()).then_some((target, LAYER, PANEL)),
                    move |geometry, anchor, window, cx| {
                        build(Some(geometry), Some((anchor, padding)), window, cx)
                    },
                    options,
                    Some(Rc::new(move |window, cx| {
                        anchor_closed.close(
                            PopupChangeOptions {
                                reason: Some(ChangeReason::AnchorHidden),
                                event: None,
                            },
                            None,
                            window,
                            cx,
                        );
                    })),
                ))
                .into_any_element(),
        );
    }
    Some(
        div()
            .id(layer_id)
            .child(deferred(build(None, None, window, cx)))
            .into_any_element(),
    )
}

/// Renders the app's decorative graphic. The popup measures its dimensions
/// and centers it across the edge facing the anchor.
/// A sheet has no point on its edge that faces the trigger.
#[doc(alias = "popupArrow")]
pub fn popup_arrow<P: Clone + PartialEq + 'static, R: Clone + 'static>(
    controller: &PopupController<P, R>,
    render: impl FnOnce(PopupPartState) -> AnyElement,
) -> AnyElement {
    let mut popup = controller.0.borrow_mut();
    if popup.state.presentation == Presentation::Sheet {
        return gpui::Empty.into_any_element();
    }
    let open = popup.state.open;
    let placement = popup.arrow_anchor.take().zip(popup.geometry);
    let exiting = if !open && popup.state.mounted {
        popup
            .arrow
            .as_ref()
            .and_then(|arrow| arrow.bounds())
            .zip(popup.content_bounds.get())
    } else {
        None
    };
    drop(popup);
    let mut graphic = render(PopupPartState { open });
    let arrow = div()
        .id(("popup-arrow", controller.key()))
        .role(Role::Image)
        .a11y_synthetic_children(|tree| {
            tree.parent_node().set_hidden();
            #[cfg(all(test, any(not(sdk_focus), sdk_focus = "popover")))]
            LAST_ARROW_HIDDEN.set(Some(tree.parent_node().is_hidden()));
        });
    if let Some((last, panel)) = exiting {
        let origin = last.origin - panel.origin;
        return arrow
            .absolute()
            .left(origin.x)
            .top(origin.y)
            .w(last.size.width)
            .h(last.size.height)
            .child(graphic)
            .into_any_element();
    }
    let Some(((anchor, padding), geometry)) = placement else {
        return arrow.child(graphic).into_any_element();
    };
    let owner = Rc::downgrade(&controller.0);
    arrow
        .absolute()
        .inset_0()
        .child(
            canvas(
                move |panel, window, cx| {
                    let available = gpui::size(
                        gpui::AvailableSpace::MaxContent,
                        gpui::AvailableSpace::MaxContent,
                    );
                    let size = graphic.layout_as_root(available, window, cx);
                    let placed =
                        crate::platform::compute_arrow(anchor, panel, size, geometry.side, padding);
                    let origin = placed.origin(panel, size, geometry.side);
                    if let Some(owner) = owner.upgrade() {
                        let mut popup = owner.borrow_mut();
                        let handle = popup.arrow.get_or_insert_with(|| {
                            crate::kernel::Parts::default().ensure("arrow", &"".into(), cx)
                        });
                        if handle.bounds().map(|bounds| bounds.size) != Some(size) {
                            // The graphic is already in place. Publish its measured
                            // offset to the next application render as well.
                            window.on_next_frame(|w, _| w.refresh());
                        }
                        handle.measure(Bounds::new(origin, size));
                        if let Some(current) = popup.geometry.as_mut() {
                            current.arrow = Some(placed);
                        }
                    }
                    graphic.prepaint_at(origin, window, cx);
                    graphic
                },
                |_, mut graphic, window, cx| graphic.paint(window, cx),
            )
            .size_full(),
        )
        .into_any_element()
}

// A deferred element keeps its original layout. Anchor the viewport at the
// window origin even when the part is composed inside a small application view.
#[derive(IntoElement)]
struct WindowSurface(AnyElement);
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

pub(crate) fn window_surface(element: impl IntoElement) -> AnyElement {
    deferred(WindowSurface(element.into_any_element())).into_any_element()
}

// While a modal exits after an outside press, a second press on the
// backdrop must not activate the page. The old panel area stays transparent.
fn block_backdrop(window: &mut Window, panel: Bounds<Pixels>, persistent: Vec<Bounds<Pixels>>) {
    let view = Bounds::new(gpui::Point::default(), window.viewport_size());
    let mut blocks = crate::platform::outside(view, panel);
    for hole in persistent {
        blocks = blocks
            .into_iter()
            .flat_map(|area| crate::platform::outside(area, hole))
            .collect();
    }
    for block in blocks {
        window.insert_hitbox(block, gpui::HitboxBehavior::BlockMouse);
    }
}

/// Renders the window-sized backdrop before the popup content. Pass the same
/// content props to both parts so they stay mounted together in either bind order.
/// A press on the backdrop is an outside press for the content's layer.
#[doc(alias = "popupBackdrop")]
pub fn popup_backdrop<P: Clone + PartialEq + 'static, R: Clone + 'static>(
    controller: &PopupController<P, R>,
    content: &PopupContentProps,
    render: impl FnOnce(PopupPartState) -> AnyElement,
) -> AnyElement {
    let popup = controller.0.borrow();
    let open = popup.state.open;
    let mounted = popup.state.mounted;
    let shield = if matches!(popup.state.modal, Modal::Full | Modal::Pointer)
        && popup.closing_reason == Some(ChangeReason::OutsidePress)
    {
        popup.content_bounds.get()
    } else {
        None
    };
    drop(popup);
    if !mounted && !content.keep_mounted {
        return gpui::Empty.into_any_element();
    }
    let backdrop = div()
        .id(("popup-backdrop", controller.key()))
        .absolute()
        .inset_0()
        .map(hidden_surface)
        .when(!mounted, |element| element.hidden())
        .child(render(PopupPartState { open }));
    if mounted && !open {
        let exit = div()
            .absolute()
            .inset_0()
            .child(ExitingPanel(backdrop.into_any_element()))
            .children(shield.map(|panel| {
                canvas(
                    move |_, window, _| block_backdrop(window, panel, Vec::new()),
                    |_, (), _, _| {},
                )
                .absolute()
                .inset_0()
            }));
        window_surface(exit)
    } else {
        window_surface(backdrop)
    }
}

/// Applies the supplied ID and close behavior, preserving an authored accessible label.
#[doc(alias = "popupClose")]
pub fn popup_close<P: Clone + PartialEq + 'static, R: Clone + 'static>(
    controller: &PopupController<P, R>,
    id: impl Into<gpui::ElementId>,
    value: Option<R>,
    element: impl gpui::Element + InteractiveElement,
) -> AnyElement {
    let button = element.id(id).role(Role::Button);
    if !controller.is_open() {
        return button.into_any_element();
    }
    let controller = controller.clone();
    button
        .focusable()
        .tab_stop(true)
        .on_click(move |event, window, cx| {
            controller.close(
                PopupChangeOptions {
                    reason: Some(ChangeReason::ClosePress),
                    event: Some(InputEvent::Click(event.clone())),
                },
                value.clone(),
                window,
                cx,
            );
        })
        .into_any_element()
}

/// Marks a popup title as present and renders the app label.
#[doc(alias = "popupTitle")]
pub fn popup_title<P, R>(
    controller: &PopupController<P, R>,
    text: impl Into<SharedString>,
    element: Div,
) -> AnyElement {
    controller.0.borrow_mut().title = Some(text.into());
    element.into_any_element()
}

/// Marks a popup description as present and renders it.
#[doc(alias = "popupDescription")]
pub fn popup_description<P, R>(
    controller: &PopupController<P, R>,
    text: impl Into<SharedString>,
    element: Div,
) -> AnyElement {
    controller.0.borrow_mut().description = Some(text.into());
    element.into_any_element()
}

/// Places standalone sheet content at the bottom of the window. Popup content
/// already supplies this viewport. Other presentations pass through unchanged.
#[doc(alias = "popupViewport")]
pub fn popup_viewport(presentation: Presentation, element: impl IntoElement) -> AnyElement {
    if presentation != Presentation::Sheet {
        return element.into_any_element();
    }
    sheet_viewport(div().debug_selector(|| "popup-viewport".into()), element)
}

pub(crate) fn sheet_viewport(viewport: Div, element: impl IntoElement) -> AnyElement {
    WindowSurface(
        viewport
            .size_full()
            .flex()
            .flex_col()
            .items_start()
            .justify_end()
            .child(element)
            .into_any_element(),
    )
    .into_any_element()
}

fn modality_keys<P: 'static, R: 'static>(
    controller: &PopupController<P, R>,
    trigger: Option<SharedString>,
) -> impl Fn(&gpui::KeyDownEvent, &mut Window, &mut App) + 'static {
    let popup = controller.0.clone();
    move |event, window, _| {
        if !crate::kernel::modality_key(&event.keystroke) {
            return;
        }
        let mut popup = popup.borrow_mut();
        if popup.state.open
            && popup.pointer_modality
            && (trigger.is_none() || popup.state.trigger == trigger)
        {
            popup.pointer_modality = false;
            window.refresh();
        }
    }
}

fn bind_panel_input<P: Clone + PartialEq + 'static, R: Clone + 'static>(
    el: gpui::Stateful<Div>,
    focus: &FocusHandle,
    controller: &PopupController<P, R>,
    modal: Modal,
    preset: super::PopupPreset,
) -> gpui::Stateful<Div> {
    let el = if preset.modality {
        // A child can occlude its parent or consume a move. Observe capture
        // above the children without blocking their own pointer handlers.
        let popup = controller.0.clone();
        el.capture_key_down(modality_keys(controller, None)).child(
            canvas(
                |bounds, window, _| window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal),
                move |_, hitbox, window, _| {
                    let press = popup.clone();
                    let down = hitbox.clone();
                    window.on_mouse_event(move |_: &gpui::MouseDownEvent, phase, window, _| {
                        if phase.capture() && down.is_hovered(window) {
                            let mut popup = press.borrow_mut();
                            if popup.state.open && !popup.pointer_modality {
                                popup.pointer_modality = true;
                                window.refresh();
                            }
                        }
                    });
                    window.on_mouse_event(move |event: &gpui::MouseMoveEvent, phase, window, _| {
                        if !phase.capture() || !hitbox.is_hovered(window) {
                            return;
                        }
                        let mut popup = popup.borrow_mut();
                        if popup.state.open
                            && crate::kernel::pointer_moved(
                                popup.last_pointer.replace(event.position),
                                event.position,
                            )
                            && !popup.pointer_modality
                        {
                            popup.pointer_modality = true;
                            window.refresh();
                        }
                    });
                },
            )
            .absolute()
            .inset_0(),
        )
    } else {
        el
    };
    el.on_key_down({
        let focus = focus.clone();
        let controller = controller.clone();
        move |event, window, cx| {
            if event.keystroke.key != "tab"
                || window.default_prevented()
                || preset.behavior == PopupBehavior::Tooltip
            {
                return;
            }
            if event.keystroke.modifiers.shift {
                window.focus_prev(cx);
            } else {
                window.focus_next(cx);
            }
            if !focus.contains_focused(window, cx) {
                if matches!(modal, Modal::Full | Modal::TrapFocus) {
                    focus.focus(window, cx);
                    if event.keystroke.modifiers.shift {
                        // The last descendant precedes the first item outside the content.
                        let mut last = focus.clone();
                        let mut visited = vec![focus.clone()];
                        loop {
                            window.focus_next(cx);
                            if !focus.contains_focused(window, cx) {
                                break;
                            }
                            let Some(candidate) = window.focused(cx) else {
                                break;
                            };
                            if visited.contains(&candidate) {
                                break;
                            }
                            visited.push(candidate.clone());
                            last = candidate;
                        }
                        last.focus(window, cx);
                    } else {
                        focus_content(&focus, window, cx);
                    }
                } else if matches!(
                    preset.behavior,
                    PopupBehavior::Popover | PopupBehavior::HoverCard
                ) {
                    // GPUI draws deferred panels after page tab stops. In flow
                    // order the panel instead follows its active trigger.
                    let origin = {
                        let popup = controller.0.borrow();
                        super::first_return_target(
                            popup
                                .trigger_focus
                                .clone()
                                .into_iter()
                                .chain(popup.opener.clone()),
                            Some(&focus),
                            window,
                        )
                    };
                    if let Some(origin) = origin {
                        let outside = window.focused(cx);
                        origin.focus(window, cx);
                        if event.keystroke.modifiers.shift {
                            window.prevent_default();
                            cx.stop_propagation();
                            return;
                        }
                        window.focus_next(cx);
                        // If the trigger was the last page stop, GPUI wrapped
                        // into the panel. Keep its original outside successor.
                        if focus.contains_focused(window, cx)
                            && let Some(outside) = outside
                        {
                            outside.focus(window, cx);
                        }
                    }
                    controller.close(
                        PopupChangeOptions {
                            reason: Some(ChangeReason::FocusOut),
                            event: Some(InputEvent::Key(event.clone())),
                        },
                        None,
                        window,
                        cx,
                    );
                }
            }
            window.prevent_default();
            cx.stop_propagation();
        }
    })
}

impl<P, R> PopupController<P, R> {
    pub(crate) fn activate_trigger(&self, id: SharedString) {
        let mut popup = self.0.borrow_mut();
        popup.trigger_focus = popup
            .triggers
            .iter()
            .filter_map(std::rc::Weak::upgrade)
            .find(|t| t.id == id)
            .and_then(|t| t.focus.borrow().clone());
        popup.state.trigger = Some(id);
    }
    pub(crate) fn unbind_labels(&self) {
        self.0.borrow_mut().unbind_labels();
    }

    pub(crate) fn clear_labels(&self) {
        let mut popup = self.0.borrow_mut();
        popup.title = None;
        popup.description = None;
    }
}

// A dialog is laid out once at its authored size. Unlike an anchored popup,
// it can build its application children immediately with the current window.
#[allow(clippy::too_many_arguments)]
pub(crate) fn dialog_surface<P: Clone + PartialEq + 'static, R: Clone + 'static>(
    controller: &PopupController<P, R>,
    focus: FocusHandle,
    props: PopupContentProps,
    inline: bool,
    mut scope: crate::platform::DialogLayer,
    preferred_focus: Option<FocusHandle>,
    description: Option<SharedString>,
    panel: Div,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let mut popup = controller.0.borrow_mut();
    let modal = popup.state.modal;
    let preset = popup.preset;
    let sheet = popup.state.presentation == Presentation::Sheet;
    let drawer = popup.drawer.clone();
    let dismissible = popup.options.dismissible.unwrap_or(true);
    let bounds = popup.content_bounds.clone();
    let id = SharedString::from(format!("dialog-content-{:p}", Rc::as_ptr(&controller.0)));
    let target = popup.panel_target.clone();
    let mut panel = panel.id(id.clone());
    let name = props
        .label
        .or_else(|| popup.title.clone())
        .or_else(|| popup.trigger_label.clone());
    let description = description.or_else(|| popup.description.clone());
    popup.bind_labels(name.is_some(), description.is_some());
    if !popup.state.open {
        if !popup.state.mounted {
            panel = panel.hidden().absolute();
        }
        let guard = popup.state.mounted
            && modal == Modal::Full
            && popup.closing_reason == Some(ChangeReason::OutsidePress);
        let panel = panel.map(hidden_surface).when(guard, |panel| {
            panel.child(
                canvas(
                    move |panel, window, _| {
                        block_backdrop(window, panel, scope.persistent);
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .inset_0(),
            )
        });
        let panel = target.wrap(panel);
        if let Some(model) = drawer {
            return crate::drawer::surface::place(id, &model, panel, window);
        }
        return place_dialog_surface(id, inline, sheet, panel, window);
    }
    popup.content_focus = Some(focus.clone());
    popup.final_focus = props.final_focus.unwrap_or_default();
    let initial = popup.initial_focus_pending.take();
    let recover = initial.is_none()
        && matches!(modal, Modal::Full | Modal::TrapFocus)
        && !matches!(props.initial_focus, PopupFocusTarget::None)
        && !focus.contains_focused(window, cx);
    let session = popup.session;
    drop(popup);
    watch_content_focus(controller, &focus, window, cx);
    if recover {
        let owner = Rc::downgrade(&controller.0);
        let panel = focus.clone();
        window.defer(cx, move |window, cx| {
            let Some(owner) = owner.upgrade() else {
                return;
            };
            let popup = owner.borrow();
            if !popup.state.open
                || popup.session != session
                || popup.content_focus.as_ref() != Some(&panel)
                || popup
                    .rules
                    .as_ref()
                    .is_some_and(|rules| (rules.child_active)())
                || !panel.is_rendered(window)
                || panel.contains_focused(window, cx)
                || crate::platform::covered_focus(&panel, window, cx)
            {
                return;
            }
            drop(popup);
            focus_content(&panel, window, cx);
        });
    }
    if let Some(source) = initial {
        schedule_initial_focus(
            controller,
            &focus,
            source,
            props.initial_focus,
            move || preferred_focus,
            window,
            cx,
        );
    }
    let panel = panel
        .track_focus(&focus)
        .role(preset.role.unwrap_or(Role::Dialog))
        .when_some(name, |panel, name| panel.aria_label(name))
        .when_some(description, |panel, text| panel.aria_description(text))
        .a11y_synthetic_children(move |tree| dialog_accessibility(tree.parent_node(), modal))
        .child(
            canvas(move |area, _, _| bounds.set(Some(area)), |_, (), _, _| {})
                .absolute()
                .inset_0(),
        );
    let panel = bind_panel_input(panel, &focus, controller, modal, preset).on_key_down({
        let api = controller.clone();
        let panel = focus.clone();
        move |event, window, cx| {
            if event.keystroke.key == "escape"
                && !window.default_prevented()
                && !crate::platform::covered_focus(&panel, window, cx)
            {
                api.close(
                    PopupChangeOptions {
                        reason: Some(ChangeReason::EscapeKey),
                        event: Some(InputEvent::Key(event.clone())),
                    },
                    None,
                    window,
                    cx,
                );
                window.prevent_default();
                cx.stop_propagation();
            }
        }
    });
    let panel = if let Some(model) = &drawer {
        crate::drawer::surface::bind(model.clone(), panel, controller, window)
    } else if sheet {
        super::sheet::bind(panel, controller, dismissible, Vec::new(), window, cx)
    } else {
        panel
    };
    let back = controller.clone();
    scope.on_back = Some(Rc::new(move |window, cx| {
        crate::kernel::with_source(ChangeSource::Touch, || {
            back.close(
                PopupChangeOptions {
                    reason: Some(ChangeReason::Back),
                    event: None,
                },
                None,
                window,
                cx,
            );
        });
    }));
    scope.panel = Some(focus.clone());
    if modal == Modal::None {
        scope.escape_focus = Some(focus);
    }
    let persistent = scope.persistent.clone();
    let owner = Rc::downgrade(&controller.0);
    let contains = Rc::new(move |point| {
        persistent.iter().any(|area| area.contains(&point))
            || (modal != Modal::Full
                && owner.upgrade().is_some_and(|owner| {
                    owner
                        .borrow()
                        .triggers
                        .iter()
                        .filter_map(|trigger| trigger.upgrade())
                        .any(|trigger| {
                            trigger.enabled.get() && trigger.bounds.get().contains(&point)
                        })
                }))
    });
    let controller = controller.clone();
    let layer = crate::platform::bind_dialog_layer(
        target.wrap(panel),
        modal == Modal::Full,
        scope,
        contains,
        move |reason, event, window, cx| {
            controller.close(
                PopupChangeOptions {
                    reason: Some(layer_reason(reason)),
                    event,
                },
                None,
                window,
                cx,
            );
        },
    );
    if let Some(model) = drawer {
        return crate::drawer::surface::place(id, &model, layer, window);
    }
    place_dialog_surface(id, inline, sheet, layer, window)
}

fn place_dialog_surface(
    id: SharedString,
    inline: bool,
    sheet: bool,
    layer: impl IntoElement,
    window: &Window,
) -> AnyElement {
    if inline {
        return div().id(id).child(layer).into_any_element();
    }
    let surface = if sheet {
        anchored()
            .anchor(gpui::Anchor::BottomLeft)
            .position(gpui::point(gpui::px(0.), window.viewport_size().height))
            .child(layer)
            .into_any_element()
    } else {
        anchored()
            .position(gpui::Point::default())
            .child(
                div()
                    .w(window.viewport_size().width)
                    .h(window.viewport_size().height)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(layer),
            )
            .into_any_element()
    };
    div().id(id).child(deferred(surface)).into_any_element()
}
