use super::*;

/// Direction of arrow-key navigation within a group.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToggleGroupOrientation {
    /// Left and right.
    #[default]
    #[doc(alias = "horizontal")]
    Horizontal,
    /// Up and down.
    #[doc(alias = "vertical")]
    Vertical,
}

/// Why the group selection was requested.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToggleGroupValueChangeReason {
    /// A member was pressed.
    #[doc(alias = "item-press")]
    ItemPress,
    /// A controller or API requested a change.
    #[doc(alias = "imperative")]
    Imperative,
}

/// Overrides for group writes.
pub type ToggleGroupChangeOptions = ChangeOptions<ToggleGroupValueChangeReason>;
type GroupEvent = EventDetails<ToggleGroupValueChangeReason, InputEvent>;
type GroupDetails = ChangeDetails<ToggleGroupValueChangeReason, InputEvent>;
type GroupChange = Rc<dyn Fn(&[SharedString], &mut GroupDetails, &mut Window, &mut App)>;

/// Options for a toggle group.
#[derive(Clone)]
pub struct ToggleGroupOptions {
    /// Controlled pressed values.
    pub value: Option<Vec<SharedString>>,
    /// Initial pressed values.
    #[doc(alias = "defaultValue")]
    pub default_value: Vec<SharedString>,
    /// Receives a proposed selection and can veto it.
    #[doc(alias = "onValueChange")]
    pub on_value_change: Option<GroupChange>,
    /// Allows several pressed values.
    pub multiple: bool,
    /// Allows a single pressed toggle to be unpressed.
    pub deselectable: bool,
    /// Disables activation of every member.
    pub disabled: bool,
    /// Direction of arrow-key navigation.
    pub orientation: ToggleGroupOrientation,
    /// Reverses horizontal arrow navigation for right-to-left layouts.
    pub rtl: bool,
    /// Wraps arrow-key navigation at the group edges.
    pub r#loop: bool,
    /// External controller.
    pub controller: Option<ToggleGroupController>,
    /// Enables diagnostics.
    pub debug: bool,
}

impl Default for ToggleGroupOptions {
    fn default() -> Self {
        Self {
            value: None,
            default_value: Vec::new(),
            on_value_change: None,
            multiple: false,
            deselectable: true,
            disabled: false,
            orientation: ToggleGroupOrientation::Horizontal,
            rtl: false,
            r#loop: true,
            controller: None,
            debug: false,
        }
    }
}

impl std::fmt::Debug for ToggleGroupOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToggleGroupOptions")
            .field("value", &self.value)
            .field("default_value", &self.default_value)
            .field("multiple", &self.multiple)
            .field("deselectable", &self.deselectable)
            .field("disabled", &self.disabled)
            .field("orientation", &self.orientation)
            .field("rtl", &self.rtl)
            .field("loop", &self.r#loop)
            .field("controller", &self.controller)
            .finish_non_exhaustive()
    }
}

/// Values available to the group renderer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToggleGroupState {
    /// Pressed member values.
    pub value: Vec<SharedString>,
    /// Whether more than one member can be pressed.
    pub multiple: bool,
    /// Whether activation is disabled.
    pub disabled: bool,
    /// Direction of arrow-key navigation.
    pub orientation: ToggleGroupOrientation,
}

/// The group primitive.
pub type ToggleGroupPrimitive = ToggleGroupApi;

/// The group API shared by its members and its controller.
#[derive(Debug)]
pub struct ToggleGroupApi {
    context: PrimitiveContext<Self>,
    value: Change<Vec<SharedString>, (), Vec<SharedString>>,
    inherited_disabled: Cell<bool>,
    pub(super) bindings: agent::AgentBindings<ToggleGroupAgentBinding>,
    members: RefCell<Vec<Member>>,
    stop: RefCell<Option<SharedString>>,
}

#[derive(Debug)]
struct Member {
    value: SharedString,
    part: Weak<crate::kernel::PartHandle>,
    disabled: bool,
}

impl Primitive for ToggleGroupApi {
    const NAME: &'static str = "toggle-group";
    type Options = ToggleGroupOptions;
    type State = Vec<SharedString>;
    type Key = ();

    fn controller(options: &ToggleGroupOptions) -> Option<Controller<Self>> {
        options
            .controller
            .as_ref()
            .map(|controller| controller.0.clone())
    }

    fn options() -> crate::kernel::PropSchema {
        Self::options()
    }

    fn controlled(o: &Self::Options, mut visit: impl FnMut(&'static str, bool, bool)) {
        visit("value", o.value.is_some(), !o.default_value.is_empty());
    }

    fn state(options: &ToggleGroupOptions) -> Vec<SharedString> {
        options
            .value
            .as_ref()
            .unwrap_or(&options.default_value)
            .clone()
    }

    fn setup(context: &PrimitiveContext<Self>) -> Self {
        let value = create_change(
            context.store().clone(),
            (),
            |state| state,
            |state, value| *state = value,
        );
        value.sync(context.options().value.clone());
        Self {
            context: context.clone(),
            value,
            inherited_disabled: Cell::new(false),
            bindings: Default::default(),
            members: RefCell::default(),
            stop: RefCell::default(),
        }
    }

    fn sync(&self, _: &ToggleGroupOptions, context: &PrimitiveContext<Self>) {
        self.value.sync(context.options().value.clone());
    }

    fn slots() -> crate::kernel::SlotFactory<Self> {
        Self::slots()
    }
}

impl ToggleGroupApi {
    /// The group's rendering slots.
    #[must_use]
    pub fn slots() -> crate::kernel::SlotFactory<Self> {
        crate::kernel::SlotFactory::default().slot(ToggleGroupPart::slot())
    }

    /// The group's option schema.
    #[must_use]
    pub fn options() -> crate::kernel::PropSchema {
        use crate::kernel::PropKind::{Boolean, Callback, String, Value};
        crate::kernel::PropSchema::default()
            .with("value", Value)
            .with("defaultValue", Value)
            .with("onValueChange", Callback)
            .with("multiple", Boolean)
            .with("deselectable", Boolean)
            .with("disabled", Boolean)
            .with("orientation", String)
            .with("rtl", Boolean)
            .with("loop", Boolean)
            .with("controller", Value)
            .with("debug", Boolean)
    }

    pub(super) fn deselectable(&self) -> bool {
        self.context.options().deselectable
    }

    pub(super) fn multiple(&self) -> bool {
        self.context.options().multiple
    }

    pub(super) fn disabled(&self) -> bool {
        self.inherited_disabled.get() || self.context.options().disabled
    }

    pub(super) fn register(
        &self,
        value: SharedString,
        disabled: bool,
        handle: &Rc<crate::kernel::PartHandle>,
    ) {
        let mut members = self.members.borrow_mut();
        members.retain(|member| member.part.strong_count() > 0);
        if let Some(member) = members
            .iter_mut()
            .find(|member| member.part.ptr_eq(&Rc::downgrade(handle)))
        {
            member.value = value;
            member.disabled = disabled;
        } else {
            members.push(Member {
                value,
                part: Rc::downgrade(handle),
                disabled,
            });
        }
    }

    fn members(&self) -> Vec<(SharedString, Rc<crate::kernel::PartHandle>)> {
        let members = self.members.borrow();
        let mut sorted: Vec<_> = members
            .iter()
            .filter_map(|member| member.part.upgrade())
            .filter(|part| part.is_connected())
            .collect();
        crate::kernel::in_document_order(&mut sorted);
        sorted
            .into_iter()
            .filter_map(|part| {
                let value = members
                    .iter()
                    .find(|member| member.part.ptr_eq(&Rc::downgrade(&part)))?
                    .value
                    .clone();
                Some((value, part))
            })
            .collect()
    }

    pub(super) fn is_stop(&self, key: &SharedString) -> bool {
        self.tab_stop().as_ref() == Some(key)
    }

    fn tab_stop(&self) -> Option<SharedString> {
        let members = self.members();
        let registered = self.members.borrow();
        let items: Vec<_> = members
            .iter()
            .map(|(_, handle)| crate::navigation::Item {
                disabled: self.disabled()
                    || registered.iter().any(|member| {
                        member.part.ptr_eq(&Rc::downgrade(handle)) && member.disabled
                    }),
                ..Default::default()
            })
            .collect();
        let stop = self.stop.borrow();
        let selected = self.value.get();
        let remembered = members
            .iter()
            .position(|(value, _)| stop.as_ref() == Some(value));
        let preferred = members
            .iter()
            .zip(&items)
            .position(|((value, _), item)| !item.disabled && selected.contains(value));
        crate::navigation::RovingNavigation::tab_stop(&items, remembered, preferred)
            .map(|index| members[index].0.clone())
            .or_else(|| registered.first().map(|member| member.value.clone()))
    }

    fn refresh_tab_stop(&self) {
        let tab_stop = self.tab_stop();
        for (value, part) in self.members() {
            part.focus()
                .clone()
                .tab_stop(tab_stop.as_ref() == Some(&value));
        }
    }

    /// Focuses a member or the group's current tab stop.
    pub fn focus(&self, key: Option<&SharedString>, window: &mut Window, cx: &mut App) {
        if let Some((value, part)) = self
            .members()
            .into_iter()
            .find(|(value, _)| key.map_or_else(|| self.is_stop(value), |key| value == key))
        {
            self.stop.replace(Some(value));
            part.focus().focus(window, cx);
            self.context.notify(cx);
        }
    }

    pub(super) fn navigate(
        &self,
        key: &SharedString,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut App,
    ) {
        if event.keystroke.modifiers.modified() {
            return;
        }
        let members = self.members();
        let Some(index) = members.iter().position(|(value, _)| value == key) else {
            return;
        };
        let options = self.context.options();
        let last = members.len() - 1;
        let key = match (event.keystroke.key.as_str(), options.rtl) {
            ("left", true) => "right",
            ("right", true) => "left",
            (key, _) => key,
        };
        let target = match (key, options.orientation) {
            ("home", _) => 0,
            ("end", _) => last,
            ("left", ToggleGroupOrientation::Horizontal)
            | ("up", ToggleGroupOrientation::Vertical) => index
                .checked_sub(1)
                .unwrap_or(if options.r#loop { last } else { 0 }),
            ("right", ToggleGroupOrientation::Horizontal)
            | ("down", ToggleGroupOrientation::Vertical) => {
                if index < last {
                    index + 1
                } else if options.r#loop {
                    0
                } else {
                    last
                }
            }
            _ => return,
        };
        let (value, part) = &members[target];
        self.stop.replace(Some(value.clone()));
        part.focus().focus(window, cx);
        window.prevent_default();
        cx.stop_propagation();
        self.context.notify(cx);
    }

    /// Returns all pressed values.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> Vec<SharedString> {
        let mut values = self.value.get();
        self.order_values(&mut values);
        values
    }

    fn order_values(&self, values: &mut [SharedString]) {
        let members = self.members();
        values.sort_by_key(|value| {
            members
                .iter()
                .position(|(key, _)| key == value)
                .unwrap_or(usize::MAX)
        });
    }

    /// Whether the value is pressed.
    #[must_use]
    #[doc(alias = "isPressed")]
    pub fn is_pressed(&self, value: &SharedString) -> bool {
        self.get_value().contains(value)
    }

    /// Proposes a replacement selection.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        mut value: Vec<SharedString>,
        how: GroupEvent,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let options = self.context.options();
        if self.disabled() {
            return false;
        }
        if options.multiple {
            self.order_values(&mut value);
        } else {
            value.truncate(1);
        }
        let callback = options.on_value_change.clone();
        let accepted = self.value.request(value, how, |value, details| {
            if let Some(callback) = callback {
                callback(value, details, window, cx);
            }
        });
        if accepted {
            self.context.notify(cx);
        }
        accepted
    }

    pub(super) fn set_member(
        &self,
        value: SharedString,
        pressed: bool,
        how: GroupEvent,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        if self.member_disabled(&value) {
            return false;
        }
        let options = self.context.options();
        let mut next = self.get_value();
        if !options.multiple {
            if pressed {
                next = vec![value];
            } else if options.deselectable && next.contains(&value) {
                next.clear();
            }
        } else if pressed {
            if !next.contains(&value) {
                next.push(value);
            }
        } else {
            next.retain(|candidate| *candidate != value);
        }
        self.set_value(next, how, window, cx)
    }

    pub(super) fn member_disabled(&self, value: &SharedString) -> bool {
        self.members.borrow().iter().any(|member| {
            member.value == *value && member.disabled && member.part.strong_count() > 0
        })
    }

    /// Proposes toggling a member by value.
    pub fn toggle(
        &self,
        value: SharedString,
        how: GroupEvent,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let pressed = !self.is_pressed(&value);
        self.set_member(value, pressed, how, window, cx)
    }
}

impl Control for PrimitiveInstance<ToggleGroupApi> {
    fn part(&self) -> Option<Rc<crate::kernel::PartHandle>> {
        self.context().parts().get("group", "")
    }

    fn is_field_fallback(&self) -> bool {
        true
    }

    fn disabled(&self) -> bool {
        self.api().disabled()
    }

    fn focus(&self, window: &mut Window, cx: &mut App) {
        self.api().focus(None, window, cx);
    }

    fn is_focused(&self, window: &Window, _: &App) -> bool {
        self.members()
            .iter()
            .any(|(_, part)| part.focus().is_focused(window))
    }

    fn bounds(&self) -> Option<gpui::Bounds<gpui::Pixels>> {
        self.part()?.bounds()
    }
}

/// Implements the group slot.
#[derive(Debug)]
pub struct ToggleGroupPart;

impl PartSpec for ToggleGroupPart {
    type Primitive = ToggleGroupApi;
    type Props = ();
    type State = ToggleGroupState;

    fn slot() -> SlotDefinition<ToggleGroupApi, (), ToggleGroupState> {
        SlotDefinition::new(
            "group",
            |value: &Vec<SharedString>, part: &PartContext<ToggleGroupApi, ()>| {
                let options = part.instance.context.options();
                ToggleGroupState {
                    value: value.clone(),
                    multiple: options.multiple,
                    orientation: options.orientation,
                    disabled: part.instance.disabled(),
                }
            },
        )
        .role(Role::Group)
        .attrs(|_, part| {
            let names = Around::find(&part.around, None, None).names(part.instance.clone());
            Attrs {
                label: names.label,
                description: names.description,
                ..Attrs::default()
            }
        })
    }
}

impl RootPart for ToggleGroupPart {
    fn rendered(
        group: &Rc<PrimitiveInstance<ToggleGroupApi>>,
        scope: &Scope,
        window: &mut Window,
        cx: &mut App,
    ) {
        let around = Around::find(scope, None, None);
        let toolbar = scope.find::<PrimitiveInstance<crate::toolbar::ToolbarApi>>();
        group.inherited_disabled.set(
            around.props().disabled
                || toolbar
                    .as_ref()
                    .is_some_and(|toolbar| crate::toolbar::segmented_disabled(toolbar, scope)),
        );
        around.join_field_only(group.clone());
        group.bindings.window.set(Some(window.window_handle()));
        let in_toolbar = toolbar.is_some();
        let group = Rc::downgrade(group);
        window.defer(cx, move |_, cx| {
            if let Some(group) = group.upgrade() {
                if !in_toolbar {
                    group.refresh_tab_stop();
                }
                group.bindings.notify(
                    || serde_json::json!([group.get_value(), group.disabled()]),
                    cx,
                );
            }
        });
    }
}

/// Unstyled group for toggles with shared selection.
pub type ToggleGroup = Root<ToggleGroupPart>;

impl ToggleGroup {
    /// Creates a group with the supplied options.
    #[track_caller]
    #[must_use]
    pub fn with_options(options: ToggleGroupOptions) -> Self {
        Self::make(options)
    }

    /// Creates an empty group.
    #[track_caller]
    #[expect(clippy::new_without_default, reason = "the caller's place is its ID")]
    #[must_use]
    pub fn new() -> Self {
        Self::make(ToggleGroupOptions::default())
    }
}

/// Reads and writes the mounted group.
#[derive(Clone, Debug, Default)]
pub struct ToggleGroupController(Controller<ToggleGroupApi>);

/// Makes a controller for a toggle group.
#[must_use]
#[doc(alias = "createToggleGroupController")]
pub fn create_toggle_group_controller() -> ToggleGroupController {
    ToggleGroupController(create_controller())
}

impl ToggleGroupController {
    pub(super) fn api(&self) -> Option<Rc<PrimitiveInstance<ToggleGroupApi>>> {
        self.0.instance()
    }

    /// Focuses a member or the group's current tab stop.
    pub fn focus(&self, key: Option<&SharedString>, window: &mut Window, cx: &mut App) {
        if let Some(api) = self.0.instance() {
            api.api().focus(key, window, cx);
        }
    }

    /// Returns the group's pressed values.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> Vec<SharedString> {
        self.0
            .instance()
            .map_or_else(Vec::new, |api| api.get_value())
    }

    /// Checks whether a value is pressed.
    #[must_use]
    #[doc(alias = "isPressed")]
    pub fn is_pressed(&self, value: &SharedString) -> bool {
        self.0.instance().is_some_and(|api| api.is_pressed(value))
    }

    /// Proposes an updated selection.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        value: Vec<SharedString>,
        options: ToggleGroupChangeOptions,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.0
            .instance()
            .is_some_and(|api| api.set_value(value, details(options), window, cx))
    }

    /// Proposes toggling a value.
    pub fn toggle(
        &self,
        value: SharedString,
        options: ToggleGroupChangeOptions,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.0
            .instance()
            .is_some_and(|api| api.toggle(value, details(options), window, cx))
    }
}

fn details(options: ToggleGroupChangeOptions) -> GroupEvent {
    let source = ChangeOptions {
        reason: None::<ChangeReason>,
        event: options.event.clone(),
    }
    .resolve(ChangeReason::Imperative)
    .source;
    GroupEvent {
        reason: options
            .reason
            .unwrap_or(ToggleGroupValueChangeReason::Imperative),
        event: options.event,
        source,
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "toggle")))]
mod tests {
    use super::*;
    use gpui::{
        Context, IntoElement, ParentElement as _, Render, TestAppContext, VisualTestContext,
    };

    struct View {
        options: ToggleGroupOptions,
        members: Vec<(&'static str, bool)>,
    }

    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            ToggleGroup::with_options(self.options.clone()).children(self.members.iter().map(
                |&(key, disabled)| {
                    Toggle::with_options(ToggleOptions {
                        value: Some(key.into()),
                        disabled,
                        ..Default::default()
                    })
                    .id(key)
                    .child(key)
                },
            ))
        }
    }

    fn key(cx: &mut VisualTestContext, name: &'static str) {
        crate::testing::settle(cx);
        cx.simulate_keystrokes(name);
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse(name).unwrap(),
        });
    }

    #[gpui::test]
    fn toggle_group_navigates_disabled_items_and_keeps_required_selection(cx: &mut TestAppContext) {
        let controller = create_toggle_group_controller();
        let (_, cx) = cx.add_window_view(|_, _| View {
            options: ToggleGroupOptions {
                controller: Some(controller.clone()),
                deselectable: false,
                ..Default::default()
            },
            members: vec![("a", false), ("b", true), ("c", false)],
        });
        cx.update(|window, cx| controller.focus(None, window, cx));
        for name in ["enter", "right", "space"] {
            key(cx, name);
        }
        assert_eq!(controller.api().unwrap().tab_stop().as_deref(), Some("b"));
        assert_eq!(controller.get_value(), [SharedString::from("a")]);
        for name in ["right", "enter", "enter"] {
            key(cx, name);
        }
        assert_eq!(controller.get_value(), [SharedString::from("c")]);
    }

    #[gpui::test]
    fn first_checked_member_takes_the_unvisited_native_group_tab_stop(cx: &mut TestAppContext) {
        for initially_pressed in [false, true] {
            let controller = create_toggle_group_controller();
            let (_, cx) = cx.add_window_view(|_, _| View {
                options: ToggleGroupOptions {
                    controller: Some(controller.clone()),
                    default_value: if initially_pressed {
                        vec!["c".into()]
                    } else {
                        Vec::new()
                    },
                    ..Default::default()
                },
                members: vec![("a", false), ("b", false), ("c", false)],
            });
            crate::testing::settle(cx);
            let api = controller.api().unwrap();
            if !initially_pressed {
                assert_eq!(api.tab_stop().as_deref(), Some("a"));
                cx.update(|window, cx| {
                    assert!(controller.set_value(vec!["c".into()], Default::default(), window, cx));
                });
                crate::testing::settle(cx);
            }
            assert_eq!(api.tab_stop().as_deref(), Some("c"));
            cx.update(|window, cx| window.focus_next(cx));
            cx.update(|window, _| {
                for (value, part) in api.members() {
                    assert_eq!(part.focus().is_focused(window), value.as_ref() == "c");
                }
            });
        }
    }

    #[gpui::test]
    fn toggle_group_prefers_pressed_enabled_and_orders_visible_values(cx: &mut TestAppContext) {
        let controller = create_toggle_group_controller();
        let (view, cx) = cx.add_window_view(|_, _| View {
            options: ToggleGroupOptions {
                controller: Some(controller.clone()),
                multiple: true,
                value: Some(vec![]),
                ..Default::default()
            },
            members: vec![("bold", true), ("italic", false), ("underline", false)],
        });
        let api = controller.api().unwrap();
        assert_eq!(api.tab_stop().as_deref(), Some("italic"));
        view.update(cx, |view, cx| {
            view.options.value = Some(vec!["gone".into(), "underline".into(), "bold".into()]);
            cx.notify();
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(
            controller.get_value(),
            ["bold", "underline", "gone"].map(SharedString::from)
        );
        assert_eq!(api.tab_stop().as_deref(), Some("underline"));
        view.update(cx, |view, cx| {
            view.options.disabled = true;
            cx.notify();
        });
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            assert!(!controller.toggle("underline".into(), Default::default(), window, cx));
        });
        assert_eq!(api.tab_stop().as_deref(), Some("bold"));
    }

    #[gpui::test]
    fn toggle_group_keeps_values_without_items_after_visible_values(cx: &mut TestAppContext) {
        let controller = create_toggle_group_controller();
        let (_, cx) = cx.add_window_view(|_, _| View {
            options: ToggleGroupOptions {
                controller: Some(controller.clone()),
                multiple: true,
                default_value: vec!["gone".into(), "underline".into(), "bold".into()],
                ..Default::default()
            },
            members: vec![("bold", false), ("italic", false), ("underline", false)],
        });
        assert_eq!(
            controller.get_value(),
            ["bold", "underline", "gone"].map(SharedString::from)
        );
        cx.update(|window, cx| {
            assert!(controller.toggle("italic".into(), Default::default(), window, cx));
        });
        assert_eq!(
            controller.get_value(),
            ["bold", "italic", "underline", "gone"].map(SharedString::from)
        );
    }
}
