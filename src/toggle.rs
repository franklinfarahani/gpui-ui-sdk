//! Upstream `components/toggle/toggle.ts`. Compose `Toggle::new()` with app content.
//! The native root forwards GPUI button presses and exposes its pressed state to accessibility.

use crate::{
    field::Around,
    foundation::forms::Control,
    kernel::{
        Attrs, Change, ChangeDetails, ChangeOptions, ChangeReason, Controller, EventDetails,
        Focusable, InputEvent, PartContext, Primitive, PrimitiveContext, PrimitiveInstance, Scope,
        SlotDefinition, create_change, create_controller,
    },
    lists::{ItemIconProps, ItemIconState},
    parts::{PartElement, PartSpec, Root, RootPart},
};
use gpui::{App, SharedString, Toggled, Window, accesskit::Role};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

mod agent;
mod group;
pub use agent::{ToggleAgentBinding, ToggleGroupAgentBinding};
pub use group::{
    ToggleGroup, ToggleGroupApi, ToggleGroupChangeOptions, ToggleGroupController,
    ToggleGroupOptions, ToggleGroupOrientation, ToggleGroupPart, ToggleGroupPrimitive,
    ToggleGroupState, ToggleGroupValueChangeReason, create_toggle_group_controller,
};

/// The cause of a proposed pressed change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TogglePressedChangeReason {
    /// The user pressed the toggle.
    #[doc(alias = "press")]
    Press,
    /// The controller or API requested a change.
    #[doc(alias = "imperative")]
    Imperative,
}

/// Overrides the reason and input event for an imperative write.
pub type ToggleChangeOptions = ChangeOptions<TogglePressedChangeReason>;
type Interaction = EventDetails<TogglePressedChangeReason, InputEvent>;
type OnChange = Rc<
    dyn Fn(bool, &mut ChangeDetails<TogglePressedChangeReason, InputEvent>, &mut Window, &mut App),
>;

/// Whether the toggle is pressed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TogglePressedState {
    /// Unpressed.
    #[default]
    False,
    /// Pressed.
    True,
    /// Partially pressed. The next press requests true.
    Mixed,
}

impl From<bool> for TogglePressedState {
    fn from(value: bool) -> Self {
        if value { Self::True } else { Self::False }
    }
}

/// Root options for a toggle.
#[derive(Clone, Default)]
pub struct ToggleOptions {
    /// Controlled pressed state.
    pub pressed: Option<TogglePressedState>,
    /// Initial uncontrolled pressed state.
    #[doc(alias = "defaultPressed")]
    pub default_pressed: Option<TogglePressedState>,
    /// Receives a proposed pressed change and can cancel it.
    #[doc(alias = "onPressedChange")]
    pub on_pressed_change: Option<OnChange>,
    /// Identity within a group.
    pub value: Option<SharedString>,
    /// Disallows activation.
    pub disabled: bool,
    /// Keeps a disabled toggle in the tab order.
    #[doc(alias = "focusableWhenDisabled")]
    pub focusable_when_disabled: bool,
    /// Controller attached while the toggle is mounted.
    pub controller: Option<ToggleController>,
    /// Enables diagnostics.
    pub debug: bool,
}

impl std::fmt::Debug for ToggleOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToggleOptions")
            .field("pressed", &self.pressed)
            .field("default_pressed", &self.default_pressed)
            .field("value", &self.value)
            .field("disabled", &self.disabled)
            .field("focusable_when_disabled", &self.focusable_when_disabled)
            .field("controller", &self.controller)
            .field("debug", &self.debug)
            .finish_non_exhaustive()
    }
}

/// The native root's state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ToggleState {
    /// Whether the toggle is fully pressed.
    pub pressed: bool,
    /// Whether the toggle is partially pressed.
    pub mixed: bool,
    /// Whether the toggle refuses activation.
    pub disabled: bool,
}

/// The toggle primitive's API.
#[derive(Debug)]
pub struct ToggleApi {
    context: PrimitiveContext<Self>,
    pressed: Change<TogglePressedState, (), TogglePressedState>,
    inherited_disabled: Cell<bool>,
    bindings: agent::AgentBindings<ToggleAgentBinding>,
    group: RefCell<Weak<PrimitiveInstance<ToggleGroupApi>>>,
    toolbar: RefCell<Weak<PrimitiveInstance<crate::toolbar::ToolbarApi>>>,
}

/// The toggle primitive.
pub type TogglePrimitive = ToggleApi;

impl Primitive for ToggleApi {
    const NAME: &'static str = "toggle";
    type Options = ToggleOptions;
    type State = TogglePressedState;
    type Key = ();

    fn controller(options: &ToggleOptions) -> Option<Controller<Self>> {
        options
            .controller
            .as_ref()
            .map(|controller| controller.0.clone())
    }

    fn options() -> crate::kernel::PropSchema {
        Self::options()
    }

    fn controlled(o: &Self::Options, mut visit: impl FnMut(&'static str, bool, bool)) {
        visit("pressed", o.pressed.is_some(), o.default_pressed.is_some());
    }

    fn state(options: &ToggleOptions) -> TogglePressedState {
        options
            .pressed
            .or(options.default_pressed)
            .unwrap_or_default()
    }

    fn setup(context: &PrimitiveContext<Self>) -> Self {
        let pressed = create_change(
            context.store().clone(),
            (),
            |state| state,
            |state, pressed| *state = pressed,
        );
        pressed.sync(context.options().pressed);
        Self {
            context: context.clone(),
            pressed,
            inherited_disabled: Cell::new(false),
            bindings: Default::default(),
            group: RefCell::default(),
            toolbar: RefCell::default(),
        }
    }

    fn sync(&self, _: &ToggleOptions, context: &PrimitiveContext<Self>) {
        self.pressed.sync(context.options().pressed);
    }

    fn slots() -> crate::kernel::SlotFactory<Self> {
        Self::slots()
    }
}

impl ToggleApi {
    /// Option schema for the primitive.
    #[must_use]
    pub fn options() -> crate::kernel::PropSchema {
        use crate::kernel::PropKind::{Boolean, Callback, String, Value};
        crate::kernel::PropSchema::default()
            .with("pressed", Value)
            .with("defaultPressed", Value)
            .with("onPressedChange", Callback)
            .with("value", String)
            .with("disabled", Boolean)
            .with("focusableWhenDisabled", Boolean)
            .with("controller", Value)
            .with("debug", Boolean)
    }

    /// The root and icon slots.
    #[must_use]
    pub fn slots() -> crate::kernel::SlotFactory<Self> {
        crate::kernel::SlotFactory::default()
            .slot(TogglePart::slot())
            .slot(ToggleIconPart::slot())
    }

    fn group(&self) -> Option<Rc<PrimitiveInstance<ToggleGroupApi>>> {
        self.group.borrow().upgrade()
    }

    fn value(&self) -> SharedString {
        self.context
            .options()
            .value
            .clone()
            .unwrap_or_else(|| self.context.id().clone())
    }

    fn state(&self) -> ToggleState {
        let group = self.group();
        let pressed = group.as_ref().map_or_else(
            || self.pressed.get(),
            |group| group.is_pressed(&self.value()).into(),
        );
        ToggleState {
            pressed: pressed == TogglePressedState::True,
            mixed: pressed == TogglePressedState::Mixed,
            disabled: self.inherited_disabled.get()
                || self.context.options().disabled
                || group.is_some_and(|group| group.disabled()),
        }
    }

    /// Whether the toggle is fully pressed.
    #[must_use]
    #[doc(alias = "isPressed")]
    pub fn is_pressed(&self) -> bool {
        self.state().pressed
    }

    /// Proposes a binary pressed state.
    #[doc(alias = "setPressed")]
    pub fn set_pressed(
        &self,
        pressed: bool,
        how: Interaction,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        if self.state().disabled {
            return false;
        }
        let callback = self.context.options().on_pressed_change.clone();
        let group = self.group();
        if let Some(group) = &group {
            self.pressed
                .sync(Some(group.is_pressed(&self.value()).into()));
        }
        let group_event = EventDetails {
            reason: match how.reason {
                TogglePressedChangeReason::Press => ToggleGroupValueChangeReason::ItemPress,
                TogglePressedChangeReason::Imperative => ToggleGroupValueChangeReason::Imperative,
            },
            event: how.event.clone(),
            source: how.source,
        };
        let accepted = self.pressed.request(pressed.into(), how, |_, details| {
            if let Some(callback) = callback {
                callback(pressed, details, window, cx);
            }
            if !details.canceled()
                && let Some(group) = group
                && !group.set_member(self.value(), pressed, group_event, window, cx)
            {
                details.cancel();
            }
        });
        if accepted {
            self.context.notify(cx);
        }
        accepted
    }

    /// Proposes the opposite binary state.
    pub fn toggle(&self, how: Interaction, window: &mut Window, cx: &mut App) -> bool {
        self.set_pressed(!self.is_pressed(), how, window, cx)
    }

    /// Moves focus to the native root.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if let Some(root) = self.context.element("root", None) {
            self.remember_toolbar_focus(&root);
            root.focus().focus(window, cx);
        }
    }

    fn remember_toolbar_focus(&self, root: &Rc<crate::kernel::PartHandle>) {
        if let Some(toolbar) = self.toolbar.borrow().upgrade() {
            crate::toolbar::remember_segment(&toolbar, toolbar_key(self.context.id(), root));
        }
    }
}

impl Control for PrimitiveInstance<ToggleApi> {
    fn part(&self) -> Option<Rc<crate::kernel::PartHandle>> {
        self.context().parts().get("root", "")
    }

    fn is_field_fallback(&self) -> bool {
        true
    }

    fn disabled(&self) -> bool {
        self.state().disabled
    }

    fn focus(&self, window: &mut Window, cx: &mut App) {
        self.api().focus(window, cx);
    }

    fn is_focused(&self, window: &Window, _: &App) -> bool {
        self.part()
            .is_some_and(|part| part.focus().is_focused(window))
    }

    fn bounds(&self) -> Option<gpui::Bounds<gpui::Pixels>> {
        self.part()?.bounds()
    }

    fn activate(&self, window: &mut Window, cx: &mut App) {
        if !self.disabled() {
            self.api().focus(window, cx);
            self.toggle(
                EventDetails {
                    reason: TogglePressedChangeReason::Press,
                    event: None,
                    source: crate::kernel::ChangeSource::Mouse,
                },
                window,
                cx,
            );
        }
    }
}

/// Implementation of the toggle's root part.
#[derive(Debug)]
pub struct TogglePart;

fn toolbar_key(id: &SharedString, handle: &Rc<crate::kernel::PartHandle>) -> SharedString {
    format!("toggle:{id}:{:p}", Rc::as_ptr(handle)).into()
}

impl PartSpec for TogglePart {
    type Primitive = ToggleApi;
    type Props = ();
    type State = ToggleState;

    fn bind(part: &PartContext<ToggleApi, ()>, _: SharedString, _: &mut Window, _: &mut App) {
        if let Some(group) = part.instance.group() {
            group.register(
                part.instance.value(),
                part.instance.state().disabled,
                &part.handle,
            );
        }
        if let Some(toolbar) = part
            .around
            .find::<PrimitiveInstance<crate::toolbar::ToolbarApi>>()
        {
            let options = part.instance.context.options();
            crate::toolbar::update_segment(
                &toolbar,
                toolbar_key(part.instance.context.id(), &part.handle),
                part.instance.state().disabled,
                !options.disabled || options.focusable_when_disabled,
            );
        }
    }

    fn slot() -> SlotDefinition<ToggleApi, (), ToggleState> {
        SlotDefinition::new("root", |_, part: &PartContext<ToggleApi, ()>| {
            part.instance.state()
        })
        .role(Role::Button)
        .focusable(|_, part| {
            let state = part.instance.state();
            if let Some(toolbar) = part
                .around
                .find::<PrimitiveInstance<crate::toolbar::ToolbarApi>>()
            {
                if crate::toolbar::segment_tab_stop(
                    &toolbar,
                    toolbar_key(part.instance.context.id(), &part.handle),
                    part.handle.clone(),
                ) {
                    Focusable::Tab
                } else {
                    Focusable::Programmatic
                }
            } else if let Some(group) = part.instance.group() {
                if group.is_stop(&part.instance.value()) {
                    Focusable::Tab
                } else {
                    Focusable::Programmatic
                }
            } else if state.disabled && !part.instance.context.options().focusable_when_disabled {
                Focusable::No
            } else {
                Focusable::Tab
            }
        })
        .attrs(|_, part| {
            let state = part.instance.state();
            let names = Around::find(&part.around, None, None).names(part.instance.clone());
            Attrs {
                label: names.label,
                description: names.description,
                disabled: state.disabled,
                toggled: Some(if state.mixed {
                    Toggled::Mixed
                } else {
                    Toggled::from(state.pressed)
                }),
                ..Attrs::default()
            }
        })
        .bind_native(|part, window, cx| {
            part.around
                .find::<PrimitiveInstance<crate::toolbar::ToolbarApi>>()
                .map_or_else(
                    || crate::kernel::Subscription::new(|| {}),
                    |toolbar| {
                        let key = toolbar_key(part.instance.context.id(), &part.handle);
                        let member = crate::toolbar::bind_segment(
                            &toolbar,
                            key.clone(),
                            part.handle.clone(),
                            window,
                            cx,
                        );
                        let toggle = Rc::downgrade(&part.instance);
                        let follow =
                            crate::toolbar::follow_segment(&toolbar, key, window, cx, move |cx| {
                                if let Some(toggle) = toggle.upgrade() {
                                    toggle.context.notify(cx);
                                }
                            });
                        crate::kernel::Subscription::new(move || drop((member, follow)))
                    },
                )
        })
        .on_key_down(|part, event, window, cx| {
            if window.default_prevented() {
                return;
            }
            if event.keystroke.key == "enter" && !event.keystroke.modifiers.modified() {
                window.prevent_default();
                cx.stop_propagation();
                if !event.is_held {
                    part.instance.toggle(
                        EventDetails {
                            reason: TogglePressedChangeReason::Press,
                            event: Some(InputEvent::Key(event.clone())),
                            source: crate::kernel::ChangeSource::Keyboard,
                        },
                        window,
                        cx,
                    );
                }
                return;
            }
            if let Some(toolbar) = part
                .around
                .find::<PrimitiveInstance<crate::toolbar::ToolbarApi>>()
            {
                crate::toolbar::segment_keydown(&toolbar, &part.handle, event, window, cx);
            } else if let Some(group) = part.instance.group() {
                group.navigate(&part.instance.value(), event, window, cx);
            }
        })
        .press(|part, press, window, cx| {
            if let Some(gpui::ClickEvent::Keyboard(click)) = press.event
                && click.button == gpui::KeyboardButton::Enter
            {
                return;
            }
            if part.handle.focus().is_focused(window) {
                part.instance.remember_toolbar_focus(&part.handle);
            }
            part.instance.toggle(
                EventDetails {
                    reason: TogglePressedChangeReason::Press,
                    event: press.event.cloned().map(InputEvent::Click),
                    source: press.source,
                },
                window,
                cx,
            );
        })
    }
}

impl RootPart for TogglePart {
    fn rendered(
        toggle: &Rc<PrimitiveInstance<ToggleApi>>,
        scope: &Scope,
        window: &mut Window,
        cx: &mut App,
    ) {
        let group = scope.find::<PrimitiveInstance<ToggleGroupApi>>();
        toggle
            .group
            .replace(group.as_ref().map_or_else(Weak::new, Rc::downgrade));
        let around = Around::find(scope, None, None);
        let toolbar = scope.find::<PrimitiveInstance<crate::toolbar::ToolbarApi>>();
        toggle
            .toolbar
            .replace(toolbar.as_ref().map_or_else(Weak::new, Rc::downgrade));
        let toolbar_disabled =
            toolbar.is_some_and(|toolbar| crate::toolbar::segmented_disabled(&toolbar, scope));
        toggle
            .inherited_disabled
            .set(around.props().disabled || toolbar_disabled);
        if group.is_none() {
            around.join_field_only(toggle.clone());
        }
        toggle.bindings.window.set(Some(window.window_handle()));
        let toggle = Rc::downgrade(toggle);
        window.defer(cx, move |_, cx| {
            if let Some(toggle) = toggle.upgrade() {
                toggle.bindings.notify(
                    || {
                        let state = toggle.api().state();
                        serde_json::json!([state.pressed, state.mixed, state.disabled])
                    },
                    cx,
                );
            }
        });
    }
}

/// An unstyled pressable root with binary or mixed pressed state.
pub type Toggle = Root<TogglePart>;

impl Toggle {
    /// Creates a toggle from options.
    #[track_caller]
    #[must_use]
    pub fn with_options(options: ToggleOptions) -> Self {
        Self::make(options)
    }

    /// Creates an unpressed toggle.
    #[track_caller]
    #[expect(clippy::new_without_default, reason = "the caller's place is its ID")]
    #[must_use]
    pub fn new() -> Self {
        Self::make(ToggleOptions::default())
    }
}

/// Props shared by list item icons.
pub type ToggleIconProps = ItemIconProps;

/// The icon state passed to custom renderers.
pub type ToggleIconState = ItemIconState;

/// Implementation of the toggle's icon part.
#[derive(Debug)]
pub struct ToggleIconPart;

impl PartSpec for ToggleIconPart {
    type Primitive = ToggleApi;
    type Props = ToggleIconProps;
    type State = ToggleIconState;

    fn slot() -> SlotDefinition<ToggleApi, ToggleIconProps, ToggleIconState> {
        crate::lists::icons::item("icon")
    }
}

/// Icon slot for an app-supplied toggle icon.
pub type ToggleIcon = PartElement<ToggleIconPart>;

/// Reads and presses the attached toggle.
#[derive(Clone, Debug, Default)]
pub struct ToggleController(Controller<ToggleApi>);

/// Creates an external toggle controller.
#[must_use]
#[doc(alias = "createToggleController")]
pub fn create_toggle_controller() -> ToggleController {
    ToggleController(create_controller())
}

impl ToggleController {
    fn state(&self) -> Option<ToggleState> {
        self.0.instance().map(|api| api.state())
    }

    /// Whether the attached toggle is fully pressed.
    #[must_use]
    #[doc(alias = "isPressed")]
    pub fn is_pressed(&self) -> bool {
        self.0.instance().is_some_and(|api| api.is_pressed())
    }

    /// Proposes a pressed change.
    #[doc(alias = "setPressed")]
    pub fn set_pressed(
        &self,
        pressed: bool,
        options: ToggleChangeOptions,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let generic = ChangeOptions {
            reason: None::<ChangeReason>,
            event: options.event.clone(),
        };
        self.0.instance().is_some_and(|api| {
            api.set_pressed(
                pressed,
                EventDetails {
                    reason: options
                        .reason
                        .unwrap_or(TogglePressedChangeReason::Imperative),
                    event: options.event,
                    source: generic.resolve(ChangeReason::Imperative).source,
                },
                window,
                cx,
            )
        })
    }

    /// Proposes the opposite pressed state.
    pub fn toggle(&self, options: ToggleChangeOptions, window: &mut Window, cx: &mut App) -> bool {
        self.set_pressed(!self.is_pressed(), options, window, cx)
    }

    /// Focuses the attached toggle.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if let Some(api) = self.0.instance() {
            api.focus(window, cx);
        }
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "toggle")))]
mod tests {
    use super::*;
    use gpui::{ParentElement, TestAppContext};

    #[gpui::test]
    fn toggle_root_and_fieldset_disable_pointer_and_agent_actions(app: &mut TestAppContext) {
        use crate::{
            agent::{Access, Agent},
            field::FieldSet,
            page::AgentStep,
        };
        use gpui::{AppContext, Context, IntoElement, Modifiers, Render, Styled};
        use serde_json::json;

        struct Fixture {
            controller: ToggleController,
            root_disabled: bool,
            fieldset_disabled: bool,
        }

        impl Render for Fixture {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let disabled = self.root_disabled || self.fieldset_disabled;
                FieldSet::new().disabled(self.fieldset_disabled).child(
                    Toggle::with_options(ToggleOptions {
                        controller: Some(self.controller.clone()),
                        disabled: self.root_disabled,
                        ..Default::default()
                    })
                    .aria_label("Bold")
                    .render(move |mut props, state, _, _| {
                        assert_eq!(state.disabled, disabled);
                        assert_eq!(props.attrs_mut().disabled, disabled);
                        props.apply(gpui::div().size(gpui::px(32.)).child("B"))
                    }),
                )
            }
        }

        let controller = create_toggle_controller();
        let (view, cx) = app.add_window_view(|_, _| Fixture {
            controller: controller.clone(),
            root_disabled: false,
            fieldset_disabled: false,
        });
        cx.update(|window, _| window.activate_window());
        crate::testing::settle(cx);
        let binding = cx.new(|_| ToggleAgentBinding::new("Bold", controller.clone()));
        let agent = cx.new(|cx| {
            let mut agent = Agent::new(8);
            agent.track(&binding, Access::Interactive, cx);
            agent
        });

        for (root_disabled, fieldset_disabled) in [
            (false, false),
            (true, false),
            (false, false),
            (false, true),
            (false, false),
        ] {
            let disabled = root_disabled || fieldset_disabled;
            view.update(cx, |view, cx| {
                view.root_disabled = root_disabled;
                view.fieldset_disabled = fieldset_disabled;
                cx.notify();
            });
            crate::testing::settle(cx);
            let bounds = controller
                .0
                .instance()
                .unwrap()
                .context
                .element("root", None)
                .unwrap()
                .bounds()
                .unwrap();
            cx.simulate_click(bounds.center(), Modifiers::none());
            crate::testing::settle(cx);
            assert_eq!(controller.state().unwrap().pressed, !disabled);
            agent.update(cx, |agent, cx| {
                let snapshot = agent.snapshot(cx);
                assert_eq!(snapshot.len(), 1);
                let state = &snapshot[0].state;
                assert_eq!(state.properties["disabled"], disabled);
                assert_eq!(state.properties["pressed"], !disabled);
                let set_pressed = |pressed: bool| AgentStep {
                    r#ref: "Bold".into(),
                    action: "setPressed".into(),
                    args: vec![json!(pressed)],
                };
                if disabled {
                    assert!(state.actions.is_empty());
                    assert!(agent.act(&[set_pressed(true)], cx).is_err());
                } else {
                    assert!(state.actions.contains(&"setPressed"));
                    agent.act(&[set_pressed(false)], cx).unwrap();
                }
            });
            assert!(!controller.state().unwrap().pressed);
        }
    }

    #[gpui::test]
    fn toolbar_focus_moves_to_the_target_toggle_and_disabling_reaches_each_member(
        cx: &mut TestAppContext,
    ) {
        use crate::toolbar::{Toolbar, ToolbarController, create_toolbar_controller};
        use gpui::{Context, IntoElement, Render, Window};

        struct Fixture {
            members: [ToggleController; 4],
            toolbar: ToolbarController,
            disabled: bool,
        }
        impl Render for Fixture {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                Toolbar::new()
                    .controller(self.toolbar.clone())
                    .disabled(self.disabled)
                    .children(["A", "B", "C", "D"].into_iter().zip(&self.members).map(
                        |(name, controller)| {
                            Toggle::with_options(ToggleOptions {
                                controller: Some(controller.clone()),
                                ..Default::default()
                            })
                            .id(name)
                            .child(name)
                        },
                    ))
            }
        }
        let members = std::array::from_fn(|_| create_toggle_controller());
        let owner = create_toolbar_controller();
        let (toolbar, cx) = cx.add_window_view(|_, _| Fixture {
            members: members.clone(),
            toolbar: owner.clone(),
            disabled: false,
        });
        crate::testing::settle(cx);
        let focused = |index: usize, stage, cx: &mut gpui::VisualTestContext| {
            cx.update(|window, cx| {
                let toggle = members[index].0.instance().unwrap();
                assert!(
                    toggle
                        .context
                        .element("root", None)
                        .unwrap()
                        .focus()
                        .is_focused(window),
                    "{stage}: toolbar member {index} should own focus, actual {:?}",
                    members
                        .iter()
                        .position(|member| {
                            member
                                .0
                                .instance()
                                .unwrap()
                                .context
                                .element("root", None)
                                .unwrap()
                                .focus()
                                .is_focused(window)
                        })
                        .or_else(|| window.focused(cx).map(|_| usize::MAX))
                );
            });
        };
        cx.update(|window, cx| window.focus_next(cx));
        focused(0, "initial stop", cx);
        crate::testing::settle(cx);
        let heard = Rc::new(RefCell::new(Vec::new()));
        let _listeners = cx.update(|window, cx| {
            members
                .iter()
                .enumerate()
                .map(|(index, member)| {
                    let toggle = member.0.instance().unwrap();
                    let toolbar = toggle.toolbar.borrow().upgrade().unwrap();
                    let root = toggle.context.element("root", None).unwrap();
                    let key = toolbar_key(toggle.context.id(), &root);
                    let heard = heard.clone();
                    crate::toolbar::follow_segment(&toolbar, key, window, cx, move |_| {
                        heard.borrow_mut().push(index);
                    })
                })
                .collect::<Vec<_>>()
        });
        cx.update(|window, cx| members[2].focus(window, cx));
        focused(2, "direct focus", cx);
        // With no other focus group, wrapping Tab re-enters at the new stop.
        crate::testing::settle(cx);
        cx.update(|window, cx| owner.focus(window, cx));
        focused(2, "toolbar owner stop", cx);
        cx.update(|window, cx| window.focus_next(cx));
        focused(2, "tab wrap", cx);
        let mut moved = heard.take();
        moved.sort_unstable();
        assert_eq!(moved, [0, 2]);
        toolbar.update(cx, |toolbar, cx| {
            toolbar.disabled = true;
            cx.notify();
        });
        crate::testing::settle(cx);
        let mut disabled = heard.take();
        disabled.sort_unstable();
        assert_eq!(disabled, [0, 1, 2, 3]);
        for member in &members {
            assert!(member.state().unwrap().disabled);
            cx.update(|window, cx| {
                assert!(!member.set_pressed(true, Default::default(), window, cx));
            });
        }
    }

    #[gpui::test]
    fn a_toggle_joins_toolbar_roving_and_a_held_space_only_activates_once(cx: &mut TestAppContext) {
        use crate::toolbar::{Toolbar, ToolbarButton};
        use gpui::{Context, IntoElement, Render, Styled};

        struct ToolbarView(ToggleController);
        impl Render for ToolbarView {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                Toolbar::new()
                    .flex()
                    .child(ToolbarButton::new().key("first").child("First"))
                    .child(
                        Toggle::with_options(ToggleOptions {
                            controller: Some(self.0.clone()),
                            ..Default::default()
                        })
                        .id("toggle-tool")
                        .child("Toggle"),
                    )
                    .child(ToolbarButton::new().key("last").child("Last"))
            }
        }

        let controller = create_toggle_controller();
        let (_, cx) = cx.add_window_view(|_, _| ToolbarView(controller.clone()));
        crate::testing::settle(cx);
        cx.update(|window, cx| window.focus_next(cx));
        cx.simulate_keystrokes("right");
        cx.update(|window, _| {
            assert!(
                controller
                    .0
                    .instance()
                    .unwrap()
                    .context
                    .element("root", None)
                    .unwrap()
                    .focus()
                    .is_focused(window)
            );
        });
        cx.simulate_keystrokes("space");
        for _ in 0..2 {
            cx.simulate_event(gpui::KeyDownEvent {
                keystroke: gpui::Keystroke::parse("space").unwrap(),
                is_held: true,
                prefer_character_input: false,
            });
        }
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("space").unwrap(),
        });
        assert!(controller.is_pressed());
    }

    struct View(ToggleOptions);

    impl gpui::Render for View {
        fn render(
            &mut self,
            _: &mut Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            Toggle::with_options(self.0.clone())
                .aria_label("Bold")
                .child("Bold")
        }
    }

    struct CustomToggle(ToggleOptions);

    impl gpui::Render for CustomToggle {
        fn render(
            &mut self,
            _: &mut Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            Toggle::with_options(self.0.clone())
                .aria_label("Custom bold")
                .render(|props, _, _, _| props.apply(gpui::div().child("Bold")))
        }
    }

    #[gpui::test]
    fn a_custom_toggle_element_mounts_as_a_focusable_button(cx: &mut TestAppContext) {
        let controller = create_toggle_controller();
        let (view, cx) = cx.add_window_view(|_, _| {
            CustomToggle(ToggleOptions {
                controller: Some(controller.clone()),
                ..Default::default()
            })
        });
        cx.simulate_accessibility_activation();
        crate::testing::settle(cx);
        cx.update(|window, app| window.focus_next(app));
        key(cx, "enter");
        crate::testing::settle(cx);
        assert!(controller.is_pressed());
        cx.update(|window, _| {
            let tree: serde_json::Value =
                serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
            let id = tree["gpui_focus"].as_str().unwrap();
            assert_eq!(tree["nodes"][id]["aria"]["role"], "Button");
            assert_eq!(tree["nodes"][id]["aria"]["label"], "Custom bold");
        });
        view.update(cx, |view, cx| {
            view.0.disabled = true;
            cx.notify();
        });
        crate::testing::settle(cx);
        key(cx, "enter");
        assert!(controller.is_pressed());
    }

    struct FieldToggles {
        standalone: ToggleController,
        custom: ToggleController,
        first: ToggleController,
        second: ToggleController,
        adjacent: ToggleController,
        input: crate::input::InputController,
    }

    impl gpui::Render for FieldToggles {
        fn render(
            &mut self,
            _: &mut Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            use crate::{
                field::{Field, FieldDescription, FieldLabel},
                input::Input,
            };
            use gpui::{Styled as _, div, px};

            let toggle = |controller: &ToggleController| {
                Toggle::with_options(ToggleOptions {
                    controller: Some(controller.clone()),
                    ..Default::default()
                })
            };
            gpui::div()
                .flex()
                .flex_col()
                .child(
                    Field::new()
                        .id("native-toggle-field")
                        .h(px(80.))
                        .flex()
                        .flex_col()
                        .child(FieldLabel::new().h(px(20.)).child("Format"))
                        .child(FieldDescription::new().child("Changes its pressed state"))
                        .child(toggle(&self.standalone).id("format-toggle").child("Bold")),
                )
                .child(
                    Field::new()
                        .id("custom-toggle-field")
                        .h(px(80.))
                        .flex()
                        .flex_col()
                        .child(FieldLabel::new().h(px(20.)).child("Emphasis"))
                        .child(
                            toggle(&self.custom)
                                .id("emphasis-toggle")
                                .render(|props, _, _, _| props.apply(div().child("Italic"))),
                        ),
                )
                .child(
                    Field::new()
                        .id("group-toggle-field")
                        .h(px(80.))
                        .flex()
                        .flex_col()
                        .child(FieldLabel::new().h(px(20.)).child("Contact method"))
                        .child(ToggleGroup::new().id("contact-toggles").children([
                            toggle(&self.first).id("email-toggle").child("Email"),
                            toggle(&self.second).id("sms-toggle").child("SMS"),
                        ])),
                )
                .child(
                    Field::new()
                        .id("input-toggle-field")
                        .h(px(80.))
                        .flex()
                        .flex_col()
                        .child(FieldLabel::new().h(px(20.)).child("Search"))
                        .child(
                            toggle(&self.adjacent)
                                .id("search-toggle")
                                .aria_label("Match case")
                                .child("Match case"),
                        )
                        .child(Input::new().controller(&self.input).id("search-input")),
                )
        }
    }

    #[gpui::test]
    fn field_labels_name_and_activate_toggles_and_prefer_inputs(cx: &mut TestAppContext) {
        use gpui::{Modifiers, point, px};

        let standalone = create_toggle_controller();
        let custom = create_toggle_controller();
        let first = create_toggle_controller();
        let second = create_toggle_controller();
        let adjacent = create_toggle_controller();
        let input = crate::input::create_input_controller();
        let (_, cx) = cx.add_window_view(|_, _| FieldToggles {
            standalone: standalone.clone(),
            custom: custom.clone(),
            first: first.clone(),
            second: second.clone(),
            adjacent: adjacent.clone(),
            input: input.clone(),
        });
        cx.simulate_accessibility_activation();
        crate::testing::settle(cx);
        for y in [10., 90., 170.] {
            cx.simulate_click(point(px(5.), px(y)), Modifiers::default());
        }
        assert!(standalone.is_pressed());
        assert!(custom.is_pressed());
        assert!(!first.is_pressed());
        cx.update(|window, cx| {
            assert!(first.0.instance().unwrap().is_focused(window, cx));
            assert!(!second.0.instance().unwrap().is_focused(window, cx));
        });
        cx.simulate_click(point(px(5.), px(250.)), Modifiers::default());
        crate::testing::settle(cx);
        cx.update(|window, cx| {
            assert!(input.is_focused(window, cx));
            assert!(!adjacent.is_pressed());
            let tree: serde_json::Value =
                serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
            let nodes = tree["nodes"].as_object().unwrap();
            let has_name = |role: &str, label: &str| {
                nodes
                    .values()
                    .any(|node| node["aria"]["role"] == role && node["aria"]["label"] == label)
            };
            assert!(has_name("Button", "Format"));
            assert!(has_name("Button", "Emphasis"));
            assert!(has_name("Group", "Contact method"));
            assert!(has_name("Button", "Match case"));
            assert!(!has_name("Button", "Search"));
            assert!(!has_name("Button", "Contact method"));
            assert!(nodes.values().any(|node| {
                node["aria"]["label"] == "Format"
                    && node["aria"]["description"] == "Changes its pressed state"
            }));
        });
    }

    #[gpui::test]
    fn an_uncontrolled_mixed_toggle_becomes_pressed_on_a_press(cx: &mut TestAppContext) {
        let controller = create_toggle_controller();
        let requests = Rc::new(RefCell::new(Vec::new()));
        let recorded = requests.clone();
        let options = ToggleOptions {
            controller: Some(controller.clone()),
            default_pressed: Some(TogglePressedState::Mixed),
            on_pressed_change: Some(Rc::new(move |pressed, details, _, _| {
                recorded.borrow_mut().push(pressed);
                assert_eq!(details.reason, TogglePressedChangeReason::Press);
            })),
            ..Default::default()
        };
        let (_, cx) = cx.add_window_view(|_, _| View(options));
        cx.run_until_parked();
        cx.update(|window, cx| controller.focus(window, cx));
        key(cx, "space");
        assert!(controller.is_pressed());
        key(cx, "enter");
        assert!(!controller.is_pressed());
        assert_eq!(*requests.borrow(), [true, false]);
    }

    #[gpui::test]
    fn a_canceled_change_keeps_it_as_it_was(cx: &mut TestAppContext) {
        let controller = create_toggle_controller();
        let options = ToggleOptions {
            controller: Some(controller.clone()),
            on_pressed_change: Some(Rc::new(|_, details, _, _| details.cancel())),
            ..Default::default()
        };
        let (_, cx) = cx.add_window_view(|_, _| View(options));
        cx.run_until_parked();
        cx.update(|window, cx| {
            assert!(!controller.set_pressed(true, ToggleChangeOptions::default(), window, cx));
        });
        assert!(!controller.is_pressed());
    }

    fn key(cx: &mut gpui::VisualTestContext, name: &'static str) {
        crate::testing::settle(cx);
        cx.simulate_keystrokes(name);
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse(name).unwrap(),
        });
    }

    #[gpui::test]
    fn custom_toggle_reports_one_keyboard_proposal_per_enter_and_space(cx: &mut TestAppContext) {
        let controller = create_toggle_controller();
        let proposals = Rc::new(RefCell::new(Vec::new()));
        let seen = proposals.clone();
        let (_, cx) = cx.add_window_view(|_, _| {
            View(ToggleOptions {
                controller: Some(controller.clone()),
                on_pressed_change: Some(Rc::new(move |pressed, details, _, _| {
                    assert_eq!(details.source, crate::kernel::ChangeSource::Keyboard);
                    assert_eq!(details.reason, TogglePressedChangeReason::Press);
                    let input = match &details.event {
                        Some(InputEvent::Key(event)) => event.keystroke.key.as_str(),
                        Some(InputEvent::Click(gpui::ClickEvent::Keyboard(event)))
                            if event.button == gpui::KeyboardButton::Space =>
                        {
                            "space"
                        }
                        event => panic!("unexpected activation event {event:?}"),
                    };
                    seen.borrow_mut().push((pressed, input.to_owned()));
                })),
                ..Default::default()
            })
        });
        cx.update(|window, cx| controller.focus(window, cx));
        key(cx, "enter");
        assert!(controller.is_pressed());
        key(cx, "space");
        assert!(!controller.is_pressed());
        assert_eq!(
            *proposals.borrow(),
            [(true, "enter".into()), (false, "space".into())]
        );
    }

    #[gpui::test]
    fn toggle_distinguishes_an_omitted_default_from_explicit_false_and_true(
        cx: &mut TestAppContext,
    ) {
        for (default_pressed, initially_pressed) in [
            (None, false),
            (Some(TogglePressedState::False), false),
            (Some(TogglePressedState::True), true),
        ] {
            let controller = create_toggle_controller();
            let requests = Rc::new(RefCell::new(Vec::new()));
            let recorded = requests.clone();
            let (_, cx) = cx.add_window_view(|_, _| {
                View(ToggleOptions {
                    controller: Some(controller.clone()),
                    default_pressed,
                    on_pressed_change: Some(Rc::new(move |pressed, _, _, _| {
                        recorded.borrow_mut().push(pressed);
                    })),
                    ..Default::default()
                })
            });
            assert_eq!(controller.is_pressed(), initially_pressed);
            cx.update(|window, cx| {
                assert!(controller.toggle(Default::default(), window, cx));
            });
            assert_eq!(*requests.borrow(), [!initially_pressed]);
            assert_eq!(controller.is_pressed(), !initially_pressed);
        }
    }

    #[gpui::test]
    fn controlled_toggle_requests_a_change_and_waits_for_owner(cx: &mut TestAppContext) {
        let controller = create_toggle_controller();
        let requests = Rc::new(RefCell::new(Vec::new()));
        let recorded = requests.clone();
        let (view, cx) = cx.add_window_view(|_, _| {
            View(ToggleOptions {
                controller: Some(controller.clone()),
                pressed: Some(TogglePressedState::False),
                on_pressed_change: Some(Rc::new(move |pressed, _, _, _| {
                    recorded.borrow_mut().push(pressed);
                })),
                ..Default::default()
            })
        });
        cx.update(|window, cx| controller.focus(window, cx));
        key(cx, "enter");
        assert_eq!(*requests.borrow(), [true]);
        assert!(!controller.is_pressed());
        view.update(cx, |view, cx| {
            view.0.pressed = Some(TogglePressedState::True);
            cx.notify();
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        key(cx, "space");
        assert_eq!(*requests.borrow(), [true, false]);
        assert!(controller.is_pressed());
        view.update(cx, |view, cx| {
            view.0.pressed = None;
            cx.notify();
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(controller.is_pressed());
        key(cx, "enter");
        assert_eq!(*requests.borrow(), [true, false, false]);
        assert!(!controller.is_pressed());
    }

    #[gpui::test]
    fn toggle_click_reports_native_source_and_cancel_preserves_the_pressed_state(
        cx: &mut TestAppContext,
    ) {
        let controller = create_toggle_controller();
        let requests = Rc::new(RefCell::new(Vec::new()));
        let cancel = Rc::new(Cell::new(true));
        let recorded = requests.clone();
        let veto = cancel.clone();
        let (view, cx) = cx.add_window_view(|_, _| {
            View(ToggleOptions {
                controller: Some(controller.clone()),
                on_pressed_change: Some(Rc::new(move |pressed, details, _, _| {
                    recorded.borrow_mut().push((
                        pressed,
                        matches!(
                            details.event,
                            Some(InputEvent::Click(gpui::ClickEvent::Mouse(_)))
                        ),
                    ));
                    if veto.get() {
                        details.cancel();
                    }
                })),
                ..Default::default()
            })
        });
        cx.simulate_accessibility_activation();
        let point = gpui::point(gpui::px(10.), gpui::px(10.));
        cx.simulate_click(point, gpui::Modifiers::default());
        assert!(!controller.is_pressed());
        cancel.set(false);
        cx.simulate_click(point, gpui::Modifiers::default());
        assert!(controller.is_pressed());
        crate::testing::settle(cx);
        let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
        let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
        assert!(
            tree["nodes"].as_object().unwrap().values().any(|node| {
                node["aria"]["label"] == "Bold" && node["aria"]["toggled"] == "True"
            })
        );
        view.update(cx, |view, cx| {
            view.0.disabled = true;
            view.0.focusable_when_disabled = true;
            cx.notify();
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        key(cx, "enter");
        assert_eq!(*requests.borrow(), [(true, true), (true, true)]);
    }

    struct GroupView(
        ToggleGroupOptions,
        Rc<RefCell<Vec<&'static str>>>,
        Rc<Cell<u8>>,
    );

    impl gpui::Render for GroupView {
        fn render(
            &mut self,
            _: &mut Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            ToggleGroup::with_options(self.0.clone()).children(["first", "second"].map(|name| {
                let log = self.1.clone();
                let veto = self.2.clone();
                Toggle::with_options(ToggleOptions {
                    value: Some(name.into()),
                    on_pressed_change: Some(Rc::new(move |pressed, details, _, _| {
                        assert!(pressed);
                        log.borrow_mut().push(name);
                        if veto.get() == 1 {
                            details.cancel();
                        }
                    })),
                    ..Default::default()
                })
                .id(name)
                .child(name)
            }))
        }
    }

    #[gpui::test]
    fn a_controlled_group_reads_the_owner_acknowledgment(cx: &mut TestAppContext) {
        let controller = create_toggle_group_controller();
        let (view, cx) = cx.add_window_view(|_, _| {
            GroupView(
                ToggleGroupOptions {
                    value: Some(vec!["first".into()]),
                    controller: Some(controller.clone()),
                    ..Default::default()
                },
                Rc::default(),
                Rc::default(),
            )
        });
        crate::testing::settle(cx);
        assert_eq!(controller.get_value(), [SharedString::from("first")]);
        view.update(cx, |view, cx| {
            view.0.value = Some(vec!["second".into()]);
            cx.notify();
        });
        crate::testing::settle(cx);
        assert_eq!(controller.get_value(), [SharedString::from("second")]);
    }

    #[gpui::test]
    fn a_group_hears_its_member_first_and_can_veto(cx: &mut TestAppContext) {
        let controller = create_toggle_group_controller();
        let log = Rc::new(RefCell::new(Vec::new()));
        let veto = Rc::new(Cell::new(1));
        let listener = log.clone();
        let group_veto = veto.clone();
        let options = ToggleGroupOptions {
            default_value: vec!["first".into()],
            controller: Some(controller.clone()),
            on_value_change: Some(Rc::new(move |value, details, _, _| {
                assert_eq!(value, &vec![SharedString::from("second")]);
                listener.borrow_mut().push("group");
                if group_veto.get() == 2 {
                    details.cancel();
                }
            })),
            ..Default::default()
        };
        let (_, cx) = cx.add_window_view(|_, _| GroupView(options, log.clone(), veto.clone()));
        cx.update(|window, cx| controller.focus(None, window, cx));
        key(cx, "right");
        key(cx, "enter");
        assert_eq!(*log.borrow(), ["second"]);
        assert_eq!(controller.get_value(), [SharedString::from("first")]);
        veto.set(2);
        key(cx, "enter");
        assert_eq!(*log.borrow(), ["second", "second", "group"]);
        assert_eq!(controller.get_value(), [SharedString::from("first")]);
        veto.set(0);
        key(cx, "enter");
        assert_eq!(
            *log.borrow(),
            ["second", "second", "group", "second", "group"]
        );
        assert_eq!(controller.get_value(), [SharedString::from("second")]);
    }
}
