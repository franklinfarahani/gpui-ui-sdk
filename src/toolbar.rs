//! Upstream `components/toolbar/toolbar.ts` and `toolbar-fields.ts`.
//! Compose `Toolbar::new()` with button, link, input, group and separator parts.
//! Native text fields are attached by entity so their own caret behavior stays in use.

use std::{
    cell::RefCell,
    collections::HashMap,
    rc::{Rc, Weak},
};

mod agent;
pub use agent::ToolbarAgent;

use gpui::{
    App, ClickEvent, Entity, EntityInputHandler, Focusable as _, KeyDownEvent, SharedString,
    Window, accesskit::Role,
};

use crate::{
    focus::{
        RovingFocus, RovingFocusItem, RovingFocusKey, RovingFocusOptions, create_roving_focus,
    },
    kernel::{
        Attrs, Controller, Focusable, PartContext, Primitive, PrimitiveContext, PrimitiveInstance,
        PropKind, PropSchema, Scope, SlotDefinition, SlotFactory, StatePatch, create_controller,
    },
    navigation::Orientation,
    parts::{PartElement, PartSpec, Root, RootPart},
};

/// The keyboard navigation axis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToolbarOrientation {
    /// Left and right.
    #[default]
    #[doc(alias = "horizontal")]
    Horizontal,
    /// Up and down.
    #[doc(alias = "vertical")]
    Vertical,
}

impl ToolbarOrientation {
    fn across(self) -> Self {
        match self {
            Self::Horizontal => Self::Vertical,
            Self::Vertical => Self::Horizontal,
        }
    }

    fn native(self) -> gpui::Orientation {
        match self {
            Self::Horizontal => gpui::Orientation::Horizontal,
            Self::Vertical => gpui::Orientation::Vertical,
        }
    }
}

/// Toolbar root options.
#[derive(Clone, Debug)]
pub struct ToolbarOptions {
    /// Navigation axis.
    pub orientation: ToolbarOrientation,
    /// Whether navigation wraps.
    pub r#loop: bool,
    /// Whether the toolbar's controls are unavailable.
    pub disabled: bool,
    /// Focus handle for the toolbar.
    pub controller: Option<ToolbarController>,
    /// Enable diagnostics.
    pub debug: bool,
    /// Whether horizontal navigation reads right to left.
    pub rtl: bool,
}

impl Default for ToolbarOptions {
    fn default() -> Self {
        Self {
            orientation: ToolbarOrientation::Horizontal,
            r#loop: true,
            disabled: false,
            controller: None,
            debug: false,
            rtl: false,
        }
    }
}

/// State of the toolbar root.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToolbarState {
    /// Axis of the toolbar.
    pub orientation: ToolbarOrientation,
    /// Whether the toolbar is disabled.
    pub disabled: bool,
}

/// State of an individual button.
pub type ToolbarButtonState = ToolbarState;
/// State of a link.
pub type ToolbarLinkState = ToolbarState;
/// State of a field.
pub type ToolbarInputState = ToolbarState;
/// State of a group.
pub type ToolbarGroupState = ToolbarState;

/// State of a separator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToolbarSeparatorState {
    /// Perpendicular to the toolbar's axis.
    pub orientation: ToolbarOrientation,
}

type Activate = Rc<dyn Fn(Option<&ClickEvent>, &mut Window, &mut App)>;

/// Options for a toolbar button.
#[derive(Clone, Default)]
pub struct ToolbarButtonProps {
    /// Whether the button is unavailable.
    pub disabled: bool,
    /// Whether a disabled button keeps its place in navigation. Defaults to true.
    #[doc(alias = "focusableWhenDisabled")]
    pub focusable_when_disabled: Option<bool>,
    input: Option<Entity<crate::text::TextInput>>,
    activate: Option<Activate>,
    key: SharedString,
}

impl std::fmt::Debug for ToolbarButtonProps {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToolbarButtonProps")
            .field("disabled", &self.disabled)
            .field("focusable_when_disabled", &self.focusable_when_disabled)
            .finish_non_exhaustive()
    }
}

/// Options for a toolbar field.
pub type ToolbarInputProps = ToolbarButtonProps;

/// Options for a group of toolbar controls.
#[derive(Clone, Copy, Debug, Default)]
pub struct ToolbarGroupProps {
    /// Whether the controls in the group are unavailable.
    pub disabled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rules {
    disabled: bool,
    focusable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Member {
    rules: Rules,
    button_label: Option<SharedString>,
}

/// Persistent toolbar state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolbarStore {
    root: ToolbarState,
    stop: Option<SharedString>,
    members: Rc<HashMap<SharedString, Member>>,
}

/// Toolbar focus API.
#[derive(Debug)]
pub struct ToolbarApi {
    roving: RovingFocus<ToolbarButtonProps>,
    member_owners: Rc<RefCell<HashMap<SharedString, Weak<crate::kernel::PartHandle>>>>,
}

/// Definition of the toolbar primitive.
pub type ToolbarPrimitive = ToolbarApi;

/// The controller for an attached toolbar.
#[derive(Clone, Debug, Default)]
pub struct ToolbarController(Controller<ToolbarApi>);

/// Creates a handle to pass to a toolbar.
#[must_use]
#[doc(alias = "createToolbarController")]
pub fn create_toolbar_controller() -> ToolbarController {
    ToolbarController(create_controller())
}

impl ToolbarController {
    /// Focuses the item holding the tab stop.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if let Some(instance) = self.0.for_action("focus") {
            instance.focus(window, cx);
        }
    }
}

impl ToolbarApi {
    /// Focuses the item holding the tab stop.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.roving.focus(None, window, cx);
    }

    /// The toolbar's option schema.
    #[must_use]
    pub fn options() -> PropSchema {
        PropSchema::default()
            .with("orientation", PropKind::String)
            .with("loop", PropKind::Boolean)
            .with("disabled", PropKind::Boolean)
            .with("controller", PropKind::Value)
    }

    /// The toolbar's slot definitions.
    #[must_use]
    pub fn slots() -> SlotFactory<Self> {
        SlotFactory::default()
            .slot(Self::slot())
            .slot(ToolbarButtonPart::slot())
            .slot(ToolbarLinkPart::slot())
            .slot(ToolbarInputPart::slot())
            .slot(ToolbarGroupPart::slot())
            .slot(ToolbarSeparatorPart::slot())
    }
}

pub(crate) fn segmented_disabled(toolbar: &PrimitiveInstance<ToolbarApi>, scope: &Scope) -> bool {
    toolbar.options().disabled || inherited(toolbar, scope)
}

pub(crate) fn bind_segment(
    toolbar: &Rc<PrimitiveInstance<ToolbarApi>>,
    key: SharedString,
    handle: Rc<crate::kernel::PartHandle>,
    window: &mut Window,
    cx: &mut App,
) -> crate::kernel::Subscription {
    let member = toolbar.roving.bind_as(
        handle.clone(),
        key.clone(),
        Rc::new(ToolbarButtonProps::default()),
        window,
        cx,
    );
    let cleanup = member_cleanup(toolbar, key, &handle, window, cx);
    crate::kernel::Subscription::new(move || drop((member, cleanup)))
}

pub(crate) fn follow_segment(
    toolbar: &Rc<PrimitiveInstance<ToolbarApi>>,
    key: SharedString,
    window: &Window,
    cx: &App,
    redraw: impl Fn(&mut App) + 'static,
) -> crate::kernel::Subscription {
    use futures_util::StreamExt as _;

    let (notify, mut changes) = futures_channel::mpsc::unbounded();
    let owner = Rc::downgrade(toolbar);
    let subscription = toolbar.store().subscribe(move |update| {
        let Some(owner) = owner.upgrade() else {
            return;
        };
        let current = owner.store().get();
        let held = update.previous.stop.as_ref() == Some(&key);
        let holds = current.stop.as_ref() == Some(&key);
        if held != holds || update.previous.root.disabled != current.root.disabled {
            let _ = notify.unbounded_send(());
        }
    });
    let delivery = window.spawn(cx, async move |cx| {
        while changes.next().await.is_some() {
            if cx.update(|_, cx| redraw(cx)).is_err() {
                return;
            }
        }
    });
    crate::kernel::Subscription::new(move || drop((subscription, delivery)))
}

pub(crate) fn update_segment(
    toolbar: &PrimitiveInstance<ToolbarApi>,
    key: SharedString,
    disabled: bool,
    focusable: bool,
) {
    set_member(
        toolbar,
        key,
        Rules {
            disabled,
            focusable,
        },
        None,
    );
}

fn set_member(
    toolbar: &PrimitiveInstance<ToolbarApi>,
    key: SharedString,
    rules: Rules,
    button_label: Option<SharedString>,
) {
    let member = Member {
        rules,
        button_label,
    };
    if toolbar.get().members.get(&key) == Some(&member) {
        return;
    }
    toolbar.store().update(vec!["members"], false, |state| {
        Rc::make_mut(&mut state.members).insert(key, member);
    });
    toolbar.roving.check();
}

fn moved_members(
    before: &ToolbarStore,
    after: &ToolbarStore,
    notify: &mut dyn FnMut(&str),
) -> bool {
    for (key, member) in before.members.iter() {
        if after.members.get(key) != Some(member) {
            notify(key);
        }
    }
    for key in after.members.keys() {
        if !before.members.contains_key(key) {
            notify(key);
        }
    }
    false
}

pub(crate) fn segment_tab_stop(
    toolbar: &PrimitiveInstance<ToolbarApi>,
    key: SharedString,
    handle: Rc<crate::kernel::PartHandle>,
) -> bool {
    toolbar.roving.tab_index(&RovingFocusItem {
        key,
        props: Rc::new(ToolbarButtonProps::default()),
        el: handle,
    }) == 0
}

pub(crate) fn remember_segment(toolbar: &PrimitiveInstance<ToolbarApi>, key: SharedString) {
    if toolbar
        .store()
        .get()
        .members
        .get(&key)
        .is_some_and(|member| member.rules.focusable)
    {
        toolbar.roving.remember(key);
    }
}

pub(crate) fn segment_keydown(
    toolbar: &PrimitiveInstance<ToolbarApi>,
    handle: &crate::kernel::PartHandle,
    event: &KeyDownEvent,
    window: &mut Window,
    cx: &mut App,
) {
    toolbar
        .roving
        .keydown(event, handle.focus(), toolbar.options().rtl, window, cx);
}

fn toolbar_state(o: &ToolbarOptions) -> ToolbarState {
    ToolbarState {
        orientation: o.orientation,
        disabled: o.disabled,
    }
}

impl Primitive for ToolbarApi {
    const NAME: &'static str = "toolbar";
    type Options = ToolbarOptions;
    type State = ToolbarStore;
    type Key = &'static str;

    fn options() -> PropSchema {
        Self::options()
    }
    fn slots() -> SlotFactory<Self> {
        Self::slots()
    }
    fn controller(o: &ToolbarOptions) -> Option<Controller<Self>> {
        o.controller.as_ref().map(|c| c.0.clone())
    }
    fn state(o: &ToolbarOptions) -> ToolbarStore {
        ToolbarStore {
            root: toolbar_state(o),
            stop: None,
            members: Rc::default(),
        }
    }
    fn project(o: &ToolbarOptions, _: &ToolbarStore) -> StatePatch<ToolbarStore, Self::Key> {
        let mut patch = StatePatch::default();
        patch.set("root", |s: &mut ToolbarStore| &mut s.root, toolbar_state(o));
        patch
    }
    fn setup(c: &PrimitiveContext<Self>) -> Self {
        let read = c.store().clone();
        let write = read.clone();
        let axis = read.clone();
        let disabled = read.clone();
        let focusable = read.clone();
        let options = c.clone();
        let mut roving = RovingFocusOptions::new(
            "button",
            RovingFocusKey {
                get: Rc::new(move || read.get().stop),
                set: Rc::new(move |stop| {
                    write.update(vec!["stop"], false, |s| s.stop = stop);
                }),
            },
        );
        roving.orientation = Some(Rc::new(move || match axis.get().root.orientation {
            ToolbarOrientation::Horizontal => Orientation::Horizontal,
            ToolbarOrientation::Vertical => Orientation::Vertical,
        }));
        roving.r#loop = Some(Rc::new(move || options.options().r#loop));
        roving.disabled = Some(Rc::new(move |m: &RovingFocusItem<ToolbarButtonProps>| {
            disabled
                .get()
                .members
                .get(&m.key)
                .is_some_and(|member| member.rules.disabled)
        }));
        roving.focusable = Some(Rc::new(move |m: &RovingFocusItem<ToolbarButtonProps>| {
            focusable
                .get()
                .members
                .get(&m.key)
                .is_none_or(|member| member.rules.focusable)
        }));
        Self {
            roving: create_roving_focus(roving),
            member_owners: Rc::default(),
        }
    }
}

impl PartSpec for ToolbarApi {
    type Primitive = Self;
    type Props = ();
    type State = ToolbarState;
    fn slot() -> SlotDefinition<Self, (), ToolbarState> {
        SlotDefinition::<Self, (), _>::new("root", |s: &ToolbarStore, _| s.root)
            .role(Role::Toolbar)
            // The member slots call move_focus from their keydown handlers.
            .keys(&[])
            .attrs(|s, _| Attrs {
                orientation: Some(s.root.orientation.native()),
                disabled: s.root.disabled,
                ..Attrs::default()
            })
    }
}

impl RootPart for ToolbarApi {
    fn prepare(options: &mut ToolbarOptions, scope: &Scope) {
        options.disabled |= crate::field::set_disables(scope);
    }
}

/// An oriented collection of navigation controls.
pub type Toolbar = Root<ToolbarApi>;

impl Toolbar {
    /// Creates a toolbar.
    #[must_use]
    #[track_caller]
    #[expect(
        clippy::new_without_default,
        reason = "the caller identifies the root or its part"
    )]
    pub fn new() -> Self {
        Self::make(ToolbarOptions::default())
    }

    /// Sets the keyboard navigation axis.
    #[must_use]
    pub fn orientation(self, orientation: ToolbarOrientation) -> Self {
        self.set(|o| o.orientation = orientation)
    }

    /// Sets whether arrow keys wrap.
    #[must_use]
    pub fn r#loop(self, enabled: bool) -> Self {
        self.set(|o| o.r#loop = enabled)
    }

    /// Sets whether all of the controls are unavailable.
    #[must_use]
    pub fn disabled(self, disabled: bool) -> Self {
        self.set(|o| o.disabled = disabled)
    }

    /// Connects an external focus handle.
    #[must_use]
    pub fn controller(self, controller: ToolbarController) -> Self {
        self.set(|o| o.controller = Some(controller))
    }

    /// Sets the toolbar's reading direction.
    #[must_use]
    pub fn rtl(self, rtl: bool) -> Self {
        self.set(|o| o.rtl = rtl)
    }
}

struct GroupScope {
    root: Rc<PrimitiveInstance<ToolbarApi>>,
    disabled: bool,
}

fn inherited(root: &PrimitiveInstance<ToolbarApi>, scope: &Scope) -> bool {
    scope
        .find_where(|group: &GroupScope| std::ptr::eq(root, group.root.as_ref()))
        .is_some_and(|group| group.disabled)
}

fn rules(s: &ToolbarStore, p: &PartContext<ToolbarApi, ToolbarButtonProps>) -> Rules {
    let disabled = s.root.disabled || p.props.disabled || inherited(&p.instance, &p.around);
    Rules {
        disabled,
        focusable: !disabled || p.props.focusable_when_disabled.unwrap_or(true),
    }
}

fn editor_keeps(event: &KeyDownEvent, input: &crate::text::TextInput, rtl: bool) -> bool {
    input.is_composing()
        || match event.keystroke.key.as_str() {
            "left" if !rtl => !input.caret_at_start(),
            "right" if rtl => !input.caret_at_start(),
            "left" | "right" => !input.caret_at_end(),
            "home" | "end" => true,
            _ => false,
        }
}

fn move_focus(
    p: &PartContext<ToolbarApi, ToolbarButtonProps>,
    e: &KeyDownEvent,
    window: &mut Window,
    cx: &mut App,
) {
    let rtl = p.instance.options().rtl;
    if e.keystroke.modifiers.shift
        || p.props
            .input
            .as_ref()
            .is_some_and(|input| editor_keeps(e, input.read(cx), rtl))
    {
        return;
    }
    let Some(moved) = p
        .instance
        .roving
        .keydown(e, p.handle.focus(), rtl, window, cx)
    else {
        return;
    };
    if moved.key == moved.from {
        return;
    }
    let target = p
        .instance
        .roving
        .items()
        .into_iter()
        .find(|item| item.key == moved.key);
    if let Some(input) = target.and_then(|item| item.props.input.clone()) {
        let forward = match e.keystroke.key.as_str() {
            "end" | "down" => true,
            "left" => rtl,
            "right" => !rtl,
            _ => false,
        };
        input.update(cx, |input, cx| {
            let caret = if forward {
                input.value().encode_utf16().count()
            } else {
                0
            };
            input.set_selected_text_range(caret..caret, window, cx);
            input.focus().focus(window, cx);
        });
    }
}

fn item_slot(
    name: &'static str,
    role: Option<Role>,
) -> SlotDefinition<ToolbarApi, ToolbarButtonProps, ToolbarState> {
    SlotDefinition::<ToolbarApi, ToolbarButtonProps, _>::new(name, |s, p| ToolbarState {
        disabled: rules(s, p).disabled,
        orientation: s.root.orientation,
    })
    .key(|props| props.key.clone())
    .props(
        PropSchema::default()
            .with("id", PropKind::Id)
            .with("disabled", PropKind::Boolean)
            .with("focusableWhenDisabled", PropKind::Boolean),
    )
    .selects(crate::kernel::Selects::reader(
        "members",
        "members",
        |p| vec![p.handle.key().clone()],
        moved_members,
    ))
    .selects(crate::kernel::selects(
        "stop",
        "stop",
        |p| vec![p.handle.key().clone(), "null".into()],
        |s| serde_json::json!(s.stop),
    ))
    .attrs(move_attrs(role))
    .focusable(|s, p| {
        if !rules(s, p).focusable {
            return Focusable::No;
        }
        let item = RovingFocusItem {
            key: p.handle.key().clone(),
            props: p.props.clone(),
            el: p.handle.clone(),
        };
        if p.instance.roving.tab_index(&item) == 0 {
            Focusable::Tab
        } else {
            Focusable::Programmatic
        }
    })
    .bind_native(if name == "input" {
        |p, window, cx| bind_toolbar_member(p, true, window, cx)
    } else {
        |p, window, cx| bind_toolbar_member(p, false, window, cx)
    })
    .on_key_down(move_focus)
    .capture_key_down(|p, e, window, cx| {
        if !rules(&p.instance.get(), p).disabled {
            // Text fields handle arrows even at the caret boundary. Let the
            // toolbar see only the arrows the editor can no longer use.
            if p.props.input.is_some() {
                move_focus(p, e, window, cx);
                if window.default_prevented() {
                    cx.stop_propagation();
                }
            }
            return;
        }
        match e.keystroke.key.as_str() {
            "left" | "right" | "up" | "down" => {
                if p.props
                    .input
                    .as_ref()
                    .is_some_and(|input| editor_keeps(e, input.read(cx), p.instance.options().rtl))
                {
                    return;
                }
                move_focus(p, e, window, cx);
            }
            "enter" | "space" | " " => {}
            _ => return,
        }
        window.prevent_default();
        cx.stop_propagation();
    })
    .press(|p, event, window, cx| {
        let availability = rules(&p.instance.get(), p);
        if availability.focusable {
            p.handle.focus().focus(window, cx);
        }
        if availability.disabled {
            window.prevent_default();
            cx.stop_propagation();
        } else if let Some(activate) = &p.props.activate {
            activate(event.event, window, cx);
        }
    })
}

fn bind_toolbar_member(
    p: &PartContext<ToolbarApi, ToolbarButtonProps>,
    is_input: bool,
    window: &mut Window,
    cx: &mut App,
) -> crate::kernel::Subscription {
    let group = p.instance.roving.clone();
    let member = group.bind(p.handle.clone(), window, cx);
    let cleanup = member_cleanup(&p.instance, p.handle.key().clone(), &p.handle, window, cx);
    let input = is_input.then(|| {
        let part = Rc::downgrade(&p.handle);
        let own = p.handle.focus().clone();
        window.on_focus_in(&own.clone(), cx, move |window, cx| {
            if own.is_focused(window)
                && let Some(input) = part
                    .upgrade()
                    .and_then(|part| part.props::<ToolbarInputProps>())
                    .and_then(|props| props.input.clone())
            {
                input.read(cx).focus_handle(cx).focus(window, cx);
            }
        })
    });
    crate::kernel::Subscription::new(move || drop((input, member, cleanup)))
}

fn member_cleanup(
    toolbar: &PrimitiveInstance<ToolbarApi>,
    key: SharedString,
    handle: &Rc<crate::kernel::PartHandle>,
    window: &mut Window,
    cx: &mut App,
) -> crate::kernel::Subscription {
    let owner = Rc::downgrade(handle);
    let previous = toolbar
        .member_owners
        .borrow_mut()
        .insert(key.clone(), owner.clone());
    if let Some(previous) = previous.and_then(|previous| previous.upgrade())
        && !Rc::ptr_eq(&previous, handle)
        && previous.focus().contains_focused(window, cx)
        && toolbar
            .store()
            .get()
            .members
            .get(&key)
            .is_none_or(|member| member.rules.focusable)
    {
        handle.focus().focus(window, cx);
    }
    let owners = Rc::downgrade(&toolbar.member_owners);
    let store = toolbar.store().clone();
    crate::kernel::Subscription::new(move || {
        let Some(owners) = owners.upgrade() else {
            return;
        };
        let mut owners = owners.borrow_mut();
        if owners
            .get(&key)
            .is_some_and(|current| current.ptr_eq(&owner))
        {
            owners.remove(&key);
            drop(owners);
            store.update(vec!["members"], false, |state| {
                Rc::make_mut(&mut state.members).remove(&key);
            });
        }
    })
}

fn bind_editor(
    part: &PartContext<ToolbarApi, ToolbarInputProps>,
    input: &Entity<crate::text::TextInput>,
    rules: Rules,
    window: &mut Window,
    cx: &mut App,
) {
    let key: SharedString = format!("toolbar-input:{:p}", Rc::as_ptr(&part.handle)).into();
    let current = input.downgrade();
    let attachment = window.use_keyed_state(key, cx, |_, _| current.clone());
    let previous = attachment.update(cx, |previous, _| std::mem::replace(previous, current));
    let restore_focus = previous.upgrade().is_some_and(|previous| {
        previous != *input && previous.read(cx).focus_handle(cx).is_focused(window)
    });
    input.update(cx, |input, cx| {
        input.set_disabled(rules.disabled && !rules.focusable, cx);
        input.set_read_only(rules.disabled && rules.focusable, cx);
        input.set_tab_stop(false, cx);
        if restore_focus && rules.focusable {
            input.focus_handle(cx).focus(window, cx);
        }
    });
}

type ItemAttrs = fn(&ToolbarStore, &PartContext<ToolbarApi, ToolbarButtonProps>) -> Attrs;

fn move_attrs(role: Option<Role>) -> ItemAttrs {
    match role {
        Some(Role::Button) => |s, p| Attrs {
            role: Some(Role::Button),
            disabled: rules(s, p).disabled,
            ..Attrs::default()
        },
        Some(Role::Link) => |s, p| Attrs {
            role: Some(Role::Link),
            disabled: rules(s, p).disabled,
            ..Attrs::default()
        },
        _ => |s, p| Attrs {
            disabled: rules(s, p).disabled,
            ..Attrs::default()
        },
    }
}

macro_rules! member_part {
    ($part:ident, $view:ident, $slot:literal, $role:expr) => {
        #[doc = concat!("Definition of the toolbar ", $slot, " slot.")]
        #[derive(Debug)]
        pub struct $part;
        impl PartSpec for $part {
            type Primitive = ToolbarApi;
            type Props = ToolbarButtonProps;
            type State = ToolbarState;
            fn slot() -> SlotDefinition<ToolbarApi, ToolbarButtonProps, ToolbarState> {
                item_slot($slot, $role)
            }
            fn bind(
                p: &PartContext<ToolbarApi, ToolbarButtonProps>,
                text: SharedString,
                window: &mut Window,
                cx: &mut App,
            ) {
                let key = p.handle.key().clone();
                let r = rules(&p.instance.get(), p);
                set_member(&p.instance, key, r, ($slot == "button").then_some(text));
                if let Some(input) = &p.props.input {
                    bind_editor(p, input, r, window, cx);
                }
            }
        }
        #[doc = concat!("A toolbar ", $slot, ".")]
        pub type $view = PartElement<$part>;
        impl $view {
            #[doc = concat!("Creates a toolbar ", $slot, ".")]
            #[must_use]
            #[track_caller]
            #[expect(
                clippy::new_without_default,
                reason = "the caller identifies the root or its part"
            )]
            pub fn new() -> Self {
                Self::with_props(ToolbarButtonProps::default())
            }

            /// Names the control for focus navigation.
            #[must_use]
            pub fn key(self, key: impl Into<SharedString>) -> Self {
                self.map_props(|p| p.key = key.into())
            }
        }
    };
}

member_part!(
    ToolbarButtonPart,
    ToolbarButton,
    "button",
    Some(Role::Button)
);
member_part!(ToolbarLinkPart, ToolbarLink, "link", Some(Role::Link));
member_part!(ToolbarInputPart, ToolbarInput, "input", None);

macro_rules! availability {
    ($view:ident) => {
        impl $view {
            /// Sets whether the control is unavailable.
            #[must_use]
            pub fn disabled(self, disabled: bool) -> Self {
                self.map_props(|p| p.disabled = disabled)
            }

            /// Sets whether an unavailable control can still take focus.
            #[must_use]
            #[doc(alias = "focusableWhenDisabled")]
            pub fn focusable_when_disabled(self, focusable: bool) -> Self {
                self.map_props(|p| p.focusable_when_disabled = Some(focusable))
            }
        }
    };
}
availability!(ToolbarButton);
availability!(ToolbarInput);

impl ToolbarButton {
    /// Handles activation if the button is enabled.
    #[must_use]
    pub fn on_press(
        self,
        run: impl Fn(Option<&ClickEvent>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.map_props(|p| p.activate = Some(Rc::new(run)))
    }
}

impl ToolbarLink {
    /// Opens the URL if the link is enabled.
    #[must_use]
    pub fn href(self, url: impl Into<SharedString>) -> Self {
        let url = url.into();
        self.map_props(|p| p.activate = Some(Rc::new(move |_, _, cx| cx.open_url(&url))))
    }
}

impl ToolbarInput {
    /// Renders a native editor in this toolbar slot.
    #[must_use]
    pub fn editor(self, input: Entity<crate::text::TextInput>) -> Self {
        use gpui::ParentElement as _;
        self.map_props(|p| p.input = Some(input.clone()))
            .child(input)
    }
}

/// Definition of the toolbar's group slot.
#[derive(Debug)]
pub struct ToolbarGroupPart;

impl PartSpec for ToolbarGroupPart {
    type Primitive = ToolbarApi;
    type Props = ToolbarGroupProps;
    type State = ToolbarGroupState;
    fn slot() -> SlotDefinition<ToolbarApi, Self::Props, Self::State> {
        SlotDefinition::<ToolbarApi, Self::Props, _>::new("group", |s, p| ToolbarState {
            disabled: s.root.disabled || p.props.disabled || inherited(&p.instance, &p.around),
            orientation: s.root.orientation,
        })
        .role(Role::Group)
        .props(
            PropSchema::default()
                .with("id", PropKind::Id)
                .with("disabled", PropKind::Boolean),
        )
    }
    fn provide(p: &PartContext<ToolbarApi, Self::Props>) -> Scope {
        p.around.clone().with(Rc::new(GroupScope {
            root: p.instance.clone(),
            disabled: p.props.disabled || inherited(&p.instance, &p.around),
        }))
    }
}

/// A group within a toolbar.
pub type ToolbarGroup = PartElement<ToolbarGroupPart>;

impl ToolbarGroup {
    /// Creates a group.
    #[must_use]
    #[expect(
        clippy::new_without_default,
        reason = "the caller identifies the root or its part"
    )]
    pub fn new() -> Self {
        Self::with_props(ToolbarGroupProps::default())
    }

    /// Disables controls in this group.
    #[must_use]
    pub fn disabled(self, disabled: bool) -> Self {
        self.map_props(|p| p.disabled = disabled)
    }
}

/// Definition of the separator slot.
#[derive(Debug)]
pub struct ToolbarSeparatorPart;

impl PartSpec for ToolbarSeparatorPart {
    type Primitive = ToolbarApi;
    type Props = ();
    type State = ToolbarSeparatorState;
    fn slot() -> SlotDefinition<ToolbarApi, (), ToolbarSeparatorState> {
        SlotDefinition::<ToolbarApi, (), _>::new("separator", |s, _| ToolbarSeparatorState {
            orientation: s.root.orientation.across(),
        })
        .role(Role::Splitter)
        .attrs(|s, _| Attrs {
            orientation: Some(s.root.orientation.across().native()),
            ..Attrs::default()
        })
    }
}

/// A separator perpendicular to the toolbar.
pub type ToolbarSeparator = PartElement<ToolbarSeparatorPart>;

impl ToolbarSeparator {
    /// Creates a separator.
    #[must_use]
    #[expect(
        clippy::new_without_default,
        reason = "the caller identifies the root or its part"
    )]
    pub fn new() -> Self {
        Self::with_props(())
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "toolbar")))]
mod tests;
