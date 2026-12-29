//! Upstream `components/menubar/menubar.ts`.
//! Compose `Menubar::new().child(menu)` with a menu trigger supplied by each child.
//! GPUI provides focus handles and measured trigger bounds for membership,
//! roving focus and pointer dismissal. Set the writing direction explicitly.
//!
//! When migrating from the shared `ChangeReason`, use [`MenuOpenChangeReason`]
//! for `close` and [`MenubarMemberClose`]. An opening member takes a
//! [`MenuPayloadChangeReason`] because it selects the menu payload.

use crate::{
    kernel::{
        Attrs, ChangeOptions, ChangeSource, Controller, InputEvent, Primitive, PrimitiveContext,
        PrimitiveInstance, PropKind, PropSchema, Scope, SlotDefinition, SlotFactory,
        create_controller,
    },
    menu::{MenuOpenChangeReason, MenuPayloadChangeReason},
    parts::{PartSpec, Root, RootPart},
    text::Typeahead,
};
use gpui::{
    App, AppContext, Bounds, Context, Entity, EntityId, FocusHandle, KeyDownEvent, Pixels, Point,
    SharedString, Task, Window, point, px,
};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
    time::Duration,
};
use web_time::Instant;

/// Axis of the menubar's triggers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MenubarOrientation {
    /// Left and right move between menu triggers.
    #[default]
    #[doc(alias = "horizontal")]
    Horizontal,
    /// Up and down move between menu triggers.
    #[doc(alias = "vertical")]
    Vertical,
}

/// Modality inherited by a menu in the bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MenubarModal {
    /// An outside press both dismisses and reaches its target.
    None,
    /// An outside press only dismisses the menu.
    #[default]
    Pointer,
    /// Blocks outside pointer interaction and traps focus while open.
    Full,
}

/// Menubar root options.
#[derive(Clone, Debug)]
pub struct MenubarOptions {
    /// Which arrows move between triggers.
    pub orientation: MenubarOrientation,
    /// Whether trigger and open-menu movement wraps.
    pub r#loop: bool,
    /// Disables opening while keeping a trigger available to Tab.
    pub disabled: bool,
    /// Default modality of child menus.
    pub modal: MenubarModal,
    /// Controller attached to this root.
    pub controller: Option<MenubarController>,
    /// Enables primitive diagnostics.
    pub debug: bool,
    /// Mirrors horizontal interaction for a right-to-left application.
    pub rtl: bool,
}

impl Default for MenubarOptions {
    fn default() -> Self {
        Self {
            orientation: MenubarOrientation::Horizontal,
            r#loop: true,
            disabled: false,
            modal: MenubarModal::Pointer,
            controller: None,
            debug: false,
            rtl: false,
        }
    }
}

/// State projected onto the menubar root.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MenubarState {
    /// Trigger axis.
    pub orientation: MenubarOrientation,
    /// Whether opening is prevented.
    pub disabled: bool,
    /// Whether a member menu is open.
    pub open: bool,
    /// The modality inherited by its menus.
    pub modal: MenubarModal,
}

/// Focus destination when opening a menu from its menubar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenubarMemberFocus {
    /// Highlight the first item.
    First,
    /// Highlight the last item.
    Last,
    /// Focus the menu without highlighting an item.
    Popup,
}

/// How the bar asks one member to open.
#[derive(Clone, Debug)]
pub struct MenubarMemberOpen {
    /// Focus destination for the newly opened menu.
    pub focus: MenubarMemberFocus,
    /// Why the bar opened the menu.
    pub reason: MenuPayloadChangeReason,
    /// Native input event.
    pub event: Option<InputEvent>,
    /// Explicit opening source when it cannot be read from the event.
    pub by: Option<ChangeSource>,
}

/// How the bar asks one member to close.
#[derive(Clone, Debug)]
pub struct MenubarMemberClose {
    /// Why the bar closed the menu.
    pub reason: MenuOpenChangeReason,
    /// Native input event.
    pub event: Option<InputEvent>,
    /// Returns keyboard focus to the trigger when true.
    pub focus: bool,
}

/// The menu operations used by a menubar.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot join a menubar",
    note = "implement the menu's open, close, disabled and is_open operations on `MenubarMember`"
)]
pub trait MenubarMember: std::fmt::Debug {
    /// Whether its menu is open.
    #[doc(alias = "isOpen")]
    fn is_open(&self, cx: &App) -> bool;
    /// Whether its menu is unavailable.
    fn disabled(&self, cx: &App) -> bool;
    /// Opens the menu and moves focus as requested.
    fn open(&self, options: MenubarMemberOpen, window: &mut Window, cx: &mut App);
    /// Closes the menu. Returns false if the menu refused to close.
    fn close(&self, options: MenubarMemberClose, cx: &mut App) -> bool;
}

#[derive(Debug)]
pub(crate) struct Member {
    pub id: EntityId,
    pub api: Rc<dyn MenubarMember>,
    pub focus: FocusHandle,
    pub name: SharedString,
    pub disabled: bool,
    pub trigger: Bounds<Pixels>,
    pub binding_order: usize,
    pub panel: Rc<Cell<Option<Bounds<Pixels>>>>,
}

pub(crate) enum TriggerKey {
    Moved,
    Open,
    Unhandled,
}

#[derive(Debug)]
pub(crate) struct Aim {
    apex: Point<Pixels>,
    last: Point<Pixels>,
    bounds: Bounds<Pixels>,
}

impl Aim {
    pub(crate) fn new(apex: Point<Pixels>, bounds: Bounds<Pixels>) -> Self {
        Self {
            apex,
            last: apex,
            bounds,
        }
    }

    pub(crate) fn contains(&mut self, p: Point<Pixels>, axis: MenubarOrientation) -> bool {
        let a = self.apex;
        let bounds = self.bounds;
        let (b, c, progressing) = match axis {
            MenubarOrientation::Vertical => {
                let x = if bounds.left() >= a.x {
                    bounds.left()
                } else {
                    bounds.right()
                };
                (
                    point(x, bounds.top() - px(8.)),
                    point(x, bounds.bottom() + px(8.)),
                    (x - p.x).abs() <= (x - self.last.x).abs() + px(1.),
                )
            }
            MenubarOrientation::Horizontal => {
                let y = if bounds.top() >= a.y {
                    bounds.top()
                } else {
                    bounds.bottom()
                };
                (
                    point(bounds.left() - px(8.), y),
                    point(bounds.right() + px(8.), y),
                    (y - p.y).abs() <= (y - self.last.y).abs() + px(1.),
                )
            }
        };
        self.last = p;
        let cross = |q: Point<Pixels>, r: Point<Pixels>| {
            f32::from(p.x - r.x) * f32::from(q.y - r.y)
                - f32::from(q.x - r.x) * f32::from(p.y - r.y)
        };
        let signs = [cross(a, b), cross(b, c), cross(c, a)];
        progressing && !(signs.iter().any(|&sign| sign < 0.) && signs.iter().any(|&sign| sign > 0.))
    }
}

/// Menubar primitive and imperative operations.
#[derive(Debug)]
pub struct MenubarApi {
    context: PrimitiveContext<Self>,
    // Menu scope survives without a button (e.g. a context area), but only
    // actual buttons participate in navigation and trigger hit testing.
    owners: RefCell<Vec<EntityId>>,
    members: RefCell<Vec<Member>>,
    painted: RefCell<Vec<Member>>,
    stop: Cell<Option<EntityId>>,
    open: Cell<Option<EntityId>>,
    held: Cell<Option<EntityId>>,
    search: RefCell<Typeahead>,
    epoch: Instant,
    generation: Cell<u64>,
    pointer_on: Cell<Option<EntityId>>,
    aim: RefCell<Option<Aim>>,
    hover_timer: RefCell<Option<Task<()>>>,
    bindings: RefCell<Vec<gpui::WeakEntity<MenubarBinding>>>,
}

pub(crate) type MenubarInstance = PrimitiveInstance<MenubarApi>;

/// Menubar primitive definition.
pub type MenubarPrimitive = MenubarApi;

impl Primitive for MenubarApi {
    const NAME: &'static str = "menubar";
    type Options = MenubarOptions;
    type State = MenubarState;
    type Key = ();

    fn state(options: &Self::Options) -> Self::State {
        MenubarState {
            orientation: options.orientation,
            disabled: options.disabled,
            modal: options.modal,
            open: false,
        }
    }
    fn setup(context: &PrimitiveContext<Self>) -> Self {
        Self {
            context: context.clone(),
            owners: RefCell::default(),
            members: RefCell::default(),
            painted: RefCell::default(),
            stop: Cell::default(),
            open: Cell::default(),
            held: Cell::default(),
            search: RefCell::default(),
            epoch: Instant::now(),
            generation: Cell::default(),
            pointer_on: Cell::default(),
            aim: RefCell::default(),
            hover_timer: RefCell::default(),
            bindings: RefCell::default(),
        }
    }
    fn sync(&self, _: &Self::Options, context: &PrimitiveContext<Self>) {
        let mut state = <Self as Primitive>::state(&context.options());
        state.open = self.is_open();
        context
            .store()
            .update(vec![()], false, |current| *current = state);
    }
    fn options() -> PropSchema {
        Self::options()
    }
    fn slots() -> SlotFactory<Self> {
        Self::slots()
    }
    fn controller(options: &MenubarOptions) -> Option<Controller<Self>> {
        options
            .controller
            .as_ref()
            .map(|controller| controller.0.clone())
    }
}

impl MenubarApi {
    /// Schema for the primitive's options.
    #[must_use]
    pub fn options() -> PropSchema {
        PropSchema::default()
            .with("orientation", PropKind::String)
            .with("loop", PropKind::Boolean)
            .with("disabled", PropKind::Boolean)
            .with("modal", PropKind::Value)
            .with("controller", PropKind::Value)
            .with("debug", PropKind::Boolean)
    }

    /// Slot definitions of the primitive.
    #[must_use]
    pub fn slots() -> SlotFactory<Self> {
        SlotFactory::default().slot(MenubarRootPart::slot())
    }

    fn tab_stop<'a>(&self, members: &'a [Member]) -> Option<&'a Member> {
        members
            .iter()
            .find(|member| Some(member.id) == self.stop.get())
            .or_else(|| {
                members
                    .iter()
                    .find(|member| self.state().disabled || !member.disabled)
            })
            // All buttons are focusable, even if none can open a menu.
            .or_else(|| members.first())
    }

    /// Focuses the last used trigger, or the first eligible one.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        let focus = self
            .tab_stop(&self.members.borrow())
            .map(|member| member.focus.clone());
        if let Some(focus) = focus {
            focus.focus(window, cx);
        }
    }

    /// Whether the bar has an open member.
    #[must_use]
    #[doc(alias = "isOpen")]
    pub fn is_open(&self) -> bool {
        self.open.get().is_some()
    }

    /// Closes the current member and returns focus to its trigger.
    pub fn close(&self, options: ChangeOptions<MenuOpenChangeReason>, cx: &mut App) -> bool {
        self.current_member().is_some_and(|member| {
            member.close(
                MenubarMemberClose {
                    reason: options.reason.unwrap_or(MenuOpenChangeReason::Imperative),
                    event: options.event,
                    focus: true,
                },
                cx,
            )
        })
    }

    pub(crate) fn rtl(&self) -> bool {
        self.context.options().rtl
    }

    pub(crate) fn state(&self) -> MenubarState {
        self.context.store().get()
    }

    fn current_member(&self) -> Option<Rc<dyn MenubarMember>> {
        let id = self.open.get()?;
        self.members
            .borrow()
            .iter()
            .find(|member| member.id == id)
            .map(|member| member.api.clone())
    }

    pub(crate) fn register_owner(&self, id: EntityId) {
        self.owners.borrow_mut().push(id);
    }

    pub(crate) fn owns(&self, id: EntityId) -> bool {
        self.owners.borrow().contains(&id)
    }

    pub(crate) fn contains_trigger(&self, target: &FocusHandle, window: &Window) -> bool {
        self.members
            .borrow()
            .iter()
            .any(|member| member.focus.contains(target, window))
    }

    pub(crate) fn is_stop(&self, id: EntityId, focus: &FocusHandle) -> bool {
        self.stop.get() == Some(id)
            && self
                .members
                .borrow()
                .iter()
                .any(|m| m.id == id && &m.focus == focus)
    }

    pub(crate) fn join(&self, member: Member) {
        // Core keys the roving list by Menu. The last binding represents
        // aliases of one Menu, even if it precedes them in element order.
        let mut painted = self.painted.borrow_mut();
        if let Some(index) = painted.iter().position(|other| other.id == member.id) {
            if painted[index].binding_order > member.binding_order {
                return;
            }
            painted.remove(index);
        }
        painted.push(member);
    }

    pub(crate) fn leave(&self, id: EntityId, cx: &mut App) {
        self.members.borrow_mut().retain(|current| current.id != id);
        self.owners.borrow_mut().retain(|owner| *owner != id);
        if self.stop.get() == Some(id) {
            self.stop.set(None);
        }
        self.changed(id, false, cx);
    }

    fn finish_frame(&self, window: &mut Window, cx: &mut App) {
        let changed = {
            let mut members = self.members.borrow_mut();
            let mut previous = self.painted.borrow_mut();
            std::mem::swap(&mut *members, &mut *previous);
            let stop = self.stop.get();
            let before = previous.iter().find(|member| Some(member.id) == stop);
            let next = self.tab_stop(&members);
            self.stop.set(next.map(|member| member.id));
            // A replacement of the same Menu can arrive with a new GPUI
            // handle. Follow only a removed button that still owns focus.
            if let (Some(before), Some(next)) = (before, next)
                && before.id == next.id
                && before.focus.is_focused(window)
                && !before.focus.is_rendered(window)
            {
                next.focus.focus(window, cx);
            }
            let changed = before.map(|member| (member.id, &member.focus))
                != next.map(|member| (member.id, &member.focus));
            previous.clear();
            changed
        };
        if let Some(open) = self.open.get()
            && !self.owns(open)
        {
            self.changed(open, false, cx);
        }
        if changed {
            self.context.notify(cx);
        }
    }

    pub(crate) fn remember(&self, id: EntityId, cx: &mut App) {
        if self.members.borrow().iter().any(|m| m.id == id)
            && self.stop.replace(Some(id)) != Some(id)
        {
            self.context.notify(cx);
        }
    }

    pub(crate) fn release(&self, id: EntityId) {
        if self.held.get() == Some(id) {
            self.held.set(None);
        }
    }

    pub(crate) fn contains_point(&self, position: Point<Pixels>) -> bool {
        self.context
            .parts()
            .get("root", "")
            .and_then(|root| root.bounds())
            .is_some_and(|bounds| bounds.contains(&position))
            || self.on_trigger(position)
    }

    pub(crate) fn on_trigger(&self, position: Point<Pixels>) -> bool {
        self.members
            .borrow()
            .iter()
            .any(|member| member.trigger.contains(&position))
    }

    pub(crate) fn opening(&self, id: EntityId, event: Option<InputEvent>, cx: &mut App) -> bool {
        if self.context.options().disabled {
            return false;
        }
        // An initially open menu has not emitted an open change. A controlled
        // one can still be open after accepting a previous close proposal.
        // Release the registry borrow before asking those owners to close.
        let others = self
            .members
            .borrow()
            .iter()
            .filter(|member| member.id != id && member.api.is_open(cx))
            .map(|member| member.api.clone())
            .collect::<Vec<_>>();
        others.into_iter().all(|member| {
            member.close(
                MenubarMemberClose {
                    reason: MenuOpenChangeReason::SubmenuSwitch,
                    event: event.clone(),
                    focus: false,
                },
                cx,
            )
        })
    }

    pub(crate) fn changed(&self, id: EntityId, open: bool, cx: &mut App) {
        self.stop_aim();
        if open {
            self.held.set(None);
            self.open.set(Some(id));
            self.remember(id, cx);
        } else if self.open.get() == Some(id) {
            self.open.set(None);
        }
        let open = self.open.get().is_some();
        if self
            .context
            .store()
            .update(vec![()], false, |state| state.open = open)
        {
            self.context.notify(cx);
            self.bindings.borrow_mut().retain(|binding| {
                if let Some(binding) = binding.upgrade() {
                    cx.notify(binding.entity_id());
                    true
                } else {
                    false
                }
            });
        }
    }

    fn next(&self, id: EntityId, key: &str) -> Option<EntityId> {
        let members = self.members.borrow();
        let index = members.iter().position(|member| member.id == id)?;
        let next = match key {
            "home" => Some(0),
            "end" => members.len().checked_sub(1),
            "left" | "up" if index > 0 => Some(index - 1),
            "right" | "down" if index + 1 < members.len() => Some(index + 1),
            "left" | "up" if self.context.options().r#loop => members.len().checked_sub(1),
            "right" | "down" if self.context.options().r#loop => Some(0),
            _ => None,
        }?;
        members
            .get(next)
            .map(|member| member.id)
            .filter(|next| *next != id)
    }

    pub(crate) fn trigger_key(
        instance: &Rc<MenubarInstance>,
        id: EntityId,
        key: &str,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut App,
    ) -> TriggerKey {
        if key == "escape" {
            instance.release(id);
        }
        let vertical = instance.state().orientation == MenubarOrientation::Vertical;
        let arrow = if vertical {
            matches!(key, "up" | "down")
        } else {
            matches!(key, "left" | "right")
        };
        let was_open = instance
            .members
            .borrow()
            .iter()
            .any(|member| member.id == id && member.api.is_open(cx));
        let movement = !event.keystroke.modifiers.shift && (arrow || matches!(key, "home" | "end"));
        if movement {
            if let Some(next) = instance.next(id, key) {
                Self::defer_move(instance, next, event.clone(), was_open, window, cx);
            }
            return TriggerKey::Moved;
        }
        let mut chars = key.chars();
        if let (Some(key), None) = (chars.next(), chars.next())
            && key != ' '
        {
            let members = instance.members.borrow();
            let labels = members
                .iter()
                .map(|member| crate::text::visible_label(&member.name))
                .collect::<Vec<_>>();
            let index = members.iter().position(|member| member.id == id);
            let found =
                instance
                    .search
                    .borrow_mut()
                    .search(&labels, index, key, instance.epoch.elapsed());
            if let Some(index) = found
                && let Some(member) = members.get(index)
            {
                Self::defer_move(instance, member.id, event.clone(), was_open, window, cx);
                return TriggerKey::Moved;
            }
        }
        if (vertical && key == "right") || (!vertical && matches!(key, "up" | "down")) {
            TriggerKey::Open
        } else {
            TriggerKey::Unhandled
        }
    }

    pub(crate) fn menu_arrow(
        instance: &Rc<MenubarInstance>,
        id: EntityId,
        key: &str,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(next) = instance.next(id, key) {
            Self::defer_move(instance, next, event.clone(), true, window, cx);
        }
    }

    fn defer_move(
        instance: &Rc<MenubarInstance>,
        id: EntityId,
        event: KeyDownEvent,
        open: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        let instance = Rc::downgrade(instance);
        window.defer(cx, move |window, cx| {
            if let Some(instance) = instance.upgrade() {
                let event = Some(InputEvent::Key(event));
                instance.move_to(id, open, event, window, cx);
            }
        });
    }

    fn move_to(
        &self,
        id: EntityId,
        open: bool,
        event: Option<InputEvent>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some((member, focus, disabled)) = self
            .members
            .borrow()
            .iter()
            .find(|member| member.id == id)
            .map(|member| (member.api.clone(), member.focus.clone(), member.disabled))
        else {
            return;
        };
        let disabled = disabled || member.disabled(cx) || self.state().disabled;
        if open && !disabled {
            member.open(
                MenubarMemberOpen {
                    focus: MenubarMemberFocus::First,
                    reason: MenuPayloadChangeReason::TriggerPress,
                    event,
                    by: None,
                },
                window,
                cx,
            );
        } else if self.current_member().is_none_or(|current| {
            current.close(
                MenubarMemberClose {
                    reason: MenuOpenChangeReason::SubmenuSwitch,
                    event,
                    focus: false,
                },
                cx,
            )
        }) {
            focus.focus(window, cx);
        }
        if self.open.get().is_none_or(|open| open == id) {
            self.remember(id, cx);
        }
    }

    pub(crate) fn hover(
        instance: &Rc<MenubarInstance>,
        id: EntityId,
        event: &gpui::MouseMoveEvent,
        window: &mut Window,
        cx: &mut App,
    ) {
        // GPUI can report hover on redraw after mouse-up. Only actual
        // movement enters a trigger or updates the safe area.
        if window.last_input_was_touch() {
            return;
        }
        let entered = instance.pointer_on.replace(Some(id)) != Some(id);
        if (!entered && instance.aim.borrow().is_none())
            || instance.state().disabled
            || (!instance.is_open() && instance.held.get().is_none())
            || instance.open.get() == Some(id)
        {
            return;
        }
        let position = event.position;
        let event = InputEvent::MouseMove(event.clone());
        let axis = instance.state().orientation;
        if instance
            .aim
            .borrow_mut()
            .as_mut()
            .is_some_and(|aim| aim.contains(position, axis))
        {
            let weak = Rc::downgrade(instance);
            let delay = cx.background_executor().timer(Duration::from_millis(100));
            let window_handle = window.window_handle();
            instance.hover_timer.replace(Some(cx.spawn(async move |cx| {
                delay.await;
                let _ = window_handle.update(cx, |_, window, cx| {
                    if let Some(instance) = weak.upgrade() {
                        instance.stop_aim();
                        let hovered = instance.members.borrow().iter().any(|member| {
                            member.id == id && member.trigger.contains(&window.mouse_position())
                        });
                        if hovered {
                            instance.hover_rest(id, event, window, cx);
                        }
                    }
                });
            })));
            return;
        }
        instance.stop_aim();
        let instance = Rc::downgrade(instance);
        window.defer(cx, move |window, cx| {
            if let Some(instance) = instance.upgrade() {
                instance.hover_rest(id, event, window, cx);
            }
        });
    }

    fn hover_rest(&self, id: EntityId, event: InputEvent, window: &mut Window, cx: &mut App) {
        if self.pointer_on.get() != Some(id) {
            return;
        }
        let member = self
            .members
            .borrow()
            .iter()
            .find(|member| member.id == id)
            .map(|member| member.api.clone());
        if let Some(member) = member {
            if member.disabled(cx) {
                self.move_to(id, false, Some(event), window, cx);
                if !self.is_open() {
                    self.held.set(Some(id));
                }
            } else {
                member.open(
                    MenubarMemberOpen {
                        focus: MenubarMemberFocus::Popup,
                        reason: MenuPayloadChangeReason::TriggerHover,
                        event: Some(event),
                        by: Some(ChangeSource::Mouse),
                    },
                    window,
                    cx,
                );
            }
        }
    }

    pub(crate) fn leave_trigger(&self, id: EntityId, position: Point<Pixels>) {
        if self.pointer_on.get() == Some(id) {
            self.pointer_on.set(None);
        }
        if self.open.get() == Some(id)
            && let Some(bounds) = self
                .members
                .borrow()
                .iter()
                .find(|member| member.id == id)
                .and_then(|member| member.panel.get())
        {
            self.aim.replace(Some(Aim::new(position, bounds)));
        }
    }

    pub(crate) fn stop_aim(&self) {
        self.aim.replace(None);
        self.hover_timer.replace(None);
    }
}

/// Imperative handle for a menubar.
#[derive(Clone, Debug)]
pub struct MenubarController(Controller<MenubarApi>);

/// Creates a menubar controller.
#[must_use]
#[doc(alias = "createMenubarController")]
pub fn create_menubar_controller() -> MenubarController {
    MenubarController(create_controller())
}

impl MenubarController {
    /// Focuses the active or first eligible trigger.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if let Some(instance) = self.0.for_action("focus") {
            instance.focus(window, cx);
        }
    }

    /// Whether the menubar has an open menu.
    #[must_use]
    #[doc(alias = "isOpen")]
    pub fn is_open(&self) -> bool {
        self.0.instance().is_some_and(|instance| instance.is_open())
    }

    /// Requests dismissal of the open menu. Returns true when the menu
    /// accepts, even if its owner has yet to apply the change.
    ///
    /// Use [`MenuOpenChangeReason`] for a close request. Text edits cannot dismiss a menu.
    ///
    /// ```compile_fail,E0308
    /// use gpui_ui_sdk::{kernel::{ChangeOptions, ChangeReason}, menubar::create_menubar_controller};
    /// # fn close(cx: &mut gpui::App) {
    /// create_menubar_controller().close(ChangeOptions {
    ///     reason: Some(ChangeReason::InputChange),
    ///     event: None,
    /// }, cx);
    /// # }
    /// ```
    pub fn close(&self, options: ChangeOptions<MenuOpenChangeReason>, cx: &mut App) -> bool {
        self.0
            .for_action("close")
            .is_some_and(|instance| instance.close(options, cx))
    }
}

/// Native agent registration for an attached menubar.
#[derive(Debug)]
pub struct MenubarBinding {
    root: Weak<MenubarInstance>,
    label: SharedString,
}

impl crate::agent::Control for MenubarBinding {
    fn name(&self) -> (&str, &str) {
        ("menubar", &self.label)
    }

    fn inspect(&self) -> crate::agent::State {
        let open = self.root.upgrade().is_some_and(|root| root.is_open());
        crate::agent::State {
            value: serde_json::json!(open),
            properties: [("open".into(), serde_json::json!(open))].into(),
            actions: if self.root.upgrade().is_some() {
                vec!["close"]
            } else {
                Vec::new()
            },
            ..Default::default()
        }
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[serde_json::Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if action != "close" || !args.is_empty() {
            return Err("Expected close with no arguments".into());
        }
        if self
            .root
            .upgrade()
            .is_some_and(|root| !root.is_open() || root.close(ChangeOptions::default(), cx))
        {
            Ok(())
        } else {
            Err("The menubar did not close".into())
        }
    }
}

impl MenubarController {
    /// Creates a stable registration to expose this mounted menubar to an agent.
    #[must_use]
    pub fn binding(
        &self,
        label: impl Into<SharedString>,
        cx: &mut App,
    ) -> Option<Entity<MenubarBinding>> {
        let root = self.0.instance()?;
        let binding = cx.new(|_| MenubarBinding {
            root: Rc::downgrade(&root),
            label: label.into(),
        });
        root.bindings.borrow_mut().push(binding.downgrade());
        Some(binding)
    }
}

/// Menubar root slot specification.
#[derive(Debug)]
pub struct MenubarRootPart;

impl PartSpec for MenubarRootPart {
    type Primitive = MenubarApi;
    type Props = ();
    type State = MenubarState;
    fn slot() -> SlotDefinition<MenubarApi, (), MenubarState> {
        SlotDefinition::new("root", |state: &MenubarState, _| *state).attrs(
            |state: &MenubarState, _| Attrs {
                role: Some(gpui::Role::MenuBar),
                orientation: Some(if state.orientation == MenubarOrientation::Vertical {
                    gpui::Orientation::Vertical
                } else {
                    gpui::Orientation::Horizontal
                }),
                disabled: state.disabled,
                ..Default::default()
            },
        )
    }
}

impl RootPart for MenubarRootPart {
    fn rendered(instance: &Rc<MenubarInstance>, _: &Scope, window: &mut Window, cx: &mut App) {
        // Owners register during layout. Buttons join during prepaint, in
        // element order, even when they render outside their owner's subtree.
        instance.owners.borrow_mut().clear();
        let generation = instance.generation.get().wrapping_add(1);
        instance.generation.set(generation);
        instance.painted.borrow_mut().clear();
        let weak = Rc::downgrade(instance);
        window.defer(cx, move |window, cx| {
            if let Some(instance) = weak.upgrade()
                && instance.generation.get() == generation
            {
                instance.finish_frame(window, cx);
                if instance.state().disabled {
                    instance.close(ChangeOptions::default(), cx);
                }
            }
        });
    }
}

/// An unstyled root for a set of menus.
pub type Menubar = Root<MenubarRootPart>;

impl Menubar {
    /// Creates a horizontal menubar.
    #[expect(clippy::new_without_default, reason = "the caller identifies the root")]
    #[track_caller]
    #[must_use]
    pub fn new() -> Self {
        Self::from_options(MenubarOptions::default())
    }

    /// Creates a menubar with explicit options.
    #[track_caller]
    #[must_use]
    pub fn from_options(options: MenubarOptions) -> Self {
        Self::make(options)
    }

    /// Chooses the direction of trigger navigation.
    #[must_use]
    pub fn orientation(self, value: MenubarOrientation) -> Self {
        self.set(|options| options.orientation = value)
    }

    /// Chooses whether navigation wraps.
    #[must_use]
    pub fn r#loop(self, value: bool) -> Self {
        self.set(|options| options.r#loop = value)
    }

    /// Keeps a focusable trigger and disables opening.
    #[must_use]
    pub fn disabled(self, value: bool) -> Self {
        self.set(|options| options.disabled = value)
    }

    /// Sets the modality inherited by its menus.
    #[must_use]
    pub fn modal(self, value: MenubarModal) -> Self {
        self.set(|options| options.modal = value)
    }

    /// Connects a controller.
    #[must_use]
    pub fn controller(self, value: MenubarController) -> Self {
        self.set(|options| options.controller = Some(value))
    }

    /// Enables primitive diagnostics.
    #[must_use]
    pub fn debug(self, value: bool) -> Self {
        self.set(|options| options.debug = value)
    }

    /// Mirrors horizontal navigation.
    #[must_use]
    pub fn rtl(self, value: bool) -> Self {
        self.set(|options| options.rtl = value)
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menubar")))]
mod tests {
    use super::*;
    use gpui::{Render, TestAppContext};

    #[test]
    fn menu_safe_area_tracks_progress_to_either_near_edge() {
        use MenubarOrientation::{Horizontal, Vertical};
        let at = |x, y| point(px(x), px(y));
        let bounds = |x, y, w, h| Bounds::new(at(x, y), gpui::size(px(w), px(h)));
        let right = bounds(200., 100., 160., 200.);
        let start = at(190., 120.);
        for (x, y, expected) in [(195., 140., true), (150., 140., false), (195., 400., false)] {
            assert_eq!(
                Aim::new(start, right).contains(at(x, y), Vertical),
                expected
            );
        }
        assert!(!Aim::new(at(195., 120.), right).contains(at(195., 130.), Vertical));
        let left = bounds(0., 100., 100., 200.);
        assert!(Aim::new(at(110., 120.), left).contains(at(105., 140.), Vertical));
        let lower = bounds(80., 60., 320., 100.);
        assert!(Aim::new(at(170., 40.), lower).contains(at(180., 50.), Horizontal));
        assert!(!Aim::new(at(170., 40.), lower).contains(at(200., 41.), Horizontal));
    }

    struct View(MenubarOptions);

    impl Render for View {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
            Menubar::from_options(self.0.clone()).aria_label("Application")
        }
    }

    #[gpui::test]
    fn menubar_root_reports_default_and_explicit_accessible_orientation(cx: &mut TestAppContext) {
        for (orientation, disabled) in [
            (MenubarOrientation::Horizontal, false),
            (MenubarOrientation::Vertical, true),
        ] {
            let controller = create_menubar_controller();
            let mut view = crate::testing::mount(cx, |_, _| {
                View(MenubarOptions {
                    orientation,
                    disabled,
                    controller: Some(controller.clone()),
                    ..Default::default()
                })
            });
            let tree = view.accessibility_tree().unwrap();
            let menu = tree["nodes"]
                .as_object()
                .unwrap()
                .values()
                .map(|node| &node["aria"])
                .find(|aria| aria["role"] == "MenuBar")
                .expect("menubar accessibility node");
            assert_eq!(menu["orientation"], format!("{orientation:?}"));
            let state = controller.0.instance().unwrap().state();
            assert_eq!(state.disabled, disabled);
            assert!(!state.open);
        }
    }

    #[gpui::test]
    fn menubar_syncs_updated_owner_options_in_the_same_render(cx: &mut TestAppContext) {
        let controller = create_menubar_controller();
        let mut view = crate::testing::mount(cx, |_, _| {
            View(MenubarOptions {
                controller: Some(controller.clone()),
                ..Default::default()
            })
        });
        let root = view.root().clone();
        root.update(view.context(), |view, cx| {
            view.0.orientation = MenubarOrientation::Vertical;
            view.0.disabled = true;
            view.0.modal = MenubarModal::Full;
            cx.notify();
        });
        view.settle();
        let state = controller.0.instance().unwrap().state();
        assert_eq!(state.orientation, MenubarOrientation::Vertical);
        assert_eq!(state.modal, MenubarModal::Full);
        assert!(state.disabled);
    }

    #[derive(Debug)]
    struct TestMenu {
        refused: bool,
        close_count: Cell<usize>,
    }

    impl MenubarMember for TestMenu {
        fn is_open(&self, _: &App) -> bool {
            true
        }
        fn disabled(&self, _: &App) -> bool {
            false
        }
        fn open(&self, _: MenubarMemberOpen, _: &mut Window, _: &mut App) {}
        fn close(&self, _: MenubarMemberClose, _: &mut App) -> bool {
            self.close_count.set(self.close_count.get() + 1);
            !self.refused
        }
    }

    #[gpui::test]
    fn menubar_keeps_a_refusing_member_open_and_ignores_stale_close(cx: &mut TestAppContext) {
        let controller = create_menubar_controller();
        let mut view = crate::testing::mount(cx, |_, _| {
            View(MenubarOptions {
                controller: Some(controller.clone()),
                ..Default::default()
            })
        });
        view.settle();
        view.context().update(|window, cx| {
            let instance = controller.0.instance().unwrap();
            let menu = Rc::new(TestMenu {
                refused: true,
                close_count: Cell::new(0),
            });
            let first = cx.new(|_| ()).entity_id();
            let second = cx.new(|_| ()).entity_id();
            instance.join(Member {
                id: first,
                api: menu.clone(),
                focus: cx.focus_handle(),
                name: "File".into(),
                disabled: false,
                trigger: Bounds::default(),
                binding_order: 0,
                panel: Rc::default(),
            });
            instance.finish_frame(window, cx);
            instance.changed(first, true, cx);
            assert!(!instance.opening(second, None, cx));
            assert_eq!(menu.close_count.get(), 1);
            assert!(instance.is_open());
            instance.changed(second, true, cx);
            instance.changed(first, false, cx);
            assert!(instance.is_open());
            instance.changed(second, false, cx);
            assert!(!instance.is_open());
        });
    }
}
