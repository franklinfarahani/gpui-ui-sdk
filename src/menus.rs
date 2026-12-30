//! Native command menus, menubar members, and editor suggestions.

use crate::agent::{Control, State, item_index};
use crate::kernel::{ChangeReason, EventDetails, InputEvent, Scope, dispatch};
use crate::menu::{
    MenuActionDetails, MenuCheckedChangeDetails, MenuCheckedChangeReason, MenuContentState,
    MenuInitialFocus, MenuItemState, MenuOpenChangeReason, MenuParts, MenuPayloadChangeReason,
    MenuTriggerState, MenuValueChangeDetails, MenuValueChangeReason, OnMenuAction,
    OnMenuCheckedChange, OnMenuOpenChange, OnMenuValueChange,
};
use crate::menubar::{
    Aim, Member as BarMember, MenubarApi, MenubarInstance, MenubarMember, MenubarMemberClose,
    MenubarMemberFocus, MenubarMemberOpen, MenubarModal, MenubarOrientation, TriggerKey,
};
use crate::navigation::{Item, Orientation};
use crate::overlays::{DialogPanels, PanelOwner};
use crate::platform::ShortcutPlatform;
use crate::popups::{PopupOpenChangeDetails, PopupResult, PopupResultReason};
use crate::shortcuts::{ShortcutId, ShortcutOptions, Shortcuts, shortcut_of};
use crate::text::Typeahead;
use gpui::{
    AccessibleAction, Anchor, Animation, AnimationExt, AnyWindowHandle, App, Bounds, ClickEvent,
    Context, Entity, EventEmitter, FocusHandle, Focusable, KeyDownEvent, MouseButton, Pixels,
    Point, Role, ScrollHandle, SharedString, Task, Toggled, Window, anchored, deferred, div, point,
    prelude::*, px,
};
use serde_json::{Value, json};

type MenuResult = PopupResult<SharedString, PopupResultReason<MenuOpenChangeReason>>;
use std::{
    cell::{Cell, OnceCell, RefCell},
    collections::HashMap,
    future::Future,
    pin::Pin,
    rc::{Rc, Weak},
    time::Duration,
};
use web_time::Instant;

// A checkable item proposes its change locally before the root hears it.
// Each callback may veto, and an item veto should be silent at the root.
fn notify_checkbox(
    item: &MenuItem,
    root: Option<&Rc<OnMenuCheckedChange>>,
    checked: bool,
    details: EventDetails<MenuCheckedChangeReason, InputEvent>,
) -> bool {
    item.handlers
        .checked
        .as_ref()
        .into_iter()
        .chain(root)
        .any(|callback| {
            dispatch(&checked, details.clone(), |checked, change| {
                callback(
                    *checked,
                    MenuCheckedChangeDetails {
                        value: &item.value,
                        change,
                    },
                )
            })
        })
}

fn notify_radio(
    item: &MenuItem,
    root: Option<&Rc<OnMenuValueChange>>,
    group: &SharedString,
    value: &SharedString,
    details: EventDetails<MenuValueChangeReason, InputEvent>,
) -> bool {
    item.handlers
        .radio
        .as_ref()
        .into_iter()
        .chain(root)
        .any(|callback| {
            dispatch(value, details.clone(), |value, change| {
                callback(value, MenuValueChangeDetails { group, change })
            })
        })
}

fn below_trigger(trigger: Bounds<Pixels>) -> gpui::Anchored {
    anchored()
        .attach(trigger, Anchor::BottomLeft)
        .offset(point(px(0.), px(5.)))
}

fn suggestion_popup(trigger: Bounds<Pixels>, content: impl IntoElement) -> impl IntoElement {
    deferred(
        below_trigger(trigger)
            .snap_to_window_with_margin(px(6.))
            .child(
                div()
                    .on_children_prepainted(move |children, window, cx| {
                        if let Some(bounds) = children.first() {
                            crate::overlays::register_panel(
                                PanelOwner::Anchor(trigger),
                                *bounds,
                                None,
                                window,
                                cx,
                            )
                        }
                    })
                    .child(content),
            ),
    )
}

mod external_trigger;
mod neighbours;
mod outside_press;
mod pointer;
mod submenu;
mod trigger;
mod trigger_release;
mod trigger_shortcuts;
use submenu::{SheetCover, SheetRows};
pub use trigger::*;
use trigger_release::{Target as ReleaseTarget, TriggerPress};

/// A row or group in a menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuEntry {
    /// A selectable command or navigation destination.
    Item(MenuItem),
    /// A labelled or unlabelled visual group.
    Group(Option<SharedString>, Vec<MenuEntry>),
    /// A visual divider skipped by keyboard navigation.
    Separator,
}

/// A menu row's behavior.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuItemKind {
    /// Runs a command or selects a destination.
    Action,
    /// Toggles its own check state.
    Checkbox(bool),
    /// Selects one item in the named group within the current panel.
    Radio {
        /// Radio group identifier.
        group: SharedString,
        /// Whether this row starts selected.
        checked: bool,
    },
    /// Opens a child panel.
    Submenu(Vec<MenuEntry>),
}

#[derive(Clone, Default)]
pub(crate) struct MenuItemHandlers {
    pub(crate) controlled: bool,
    submenu_keep_mounted: bool,
    submenu_exit_duration: Duration,
    pub(crate) select: Option<Rc<crate::menu::OnMenuItemSelect>>,
    pub(crate) checked: Option<Rc<OnMenuCheckedChange>>,
    pub(crate) radio: Option<Rc<OnMenuValueChange>>,
    submenu_open: Option<Rc<OnMenuOpenChange>>,
    submenu_payload: Option<Rc<crate::menu::OnMenuPayloadChange>>,
}

impl std::fmt::Debug for MenuItemHandlers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MenuItemHandlers")
            .field("controlled", &self.controlled)
            .field("submenu_keep_mounted", &self.submenu_keep_mounted)
            .field("submenu_exit_duration", &self.submenu_exit_duration)
            .finish_non_exhaustive()
    }
}

impl PartialEq for MenuItemHandlers {
    fn eq(&self, other: &Self) -> bool {
        fn same<T: ?Sized>(a: &Option<Rc<T>>, b: &Option<Rc<T>>) -> bool {
            match (a, b) {
                (None, None) => true,
                (Some(a), Some(b)) => Rc::ptr_eq(a, b),
                _ => false,
            }
        }
        self.controlled == other.controlled
            && self.submenu_keep_mounted == other.submenu_keep_mounted
            && self.submenu_exit_duration == other.submenu_exit_duration
            && same(&self.select, &other.select)
            && same(&self.checked, &other.checked)
            && same(&self.radio, &other.radio)
            && same(&self.submenu_open, &other.submenu_open)
            && same(&self.submenu_payload, &other.submenu_payload)
    }
}

impl Eq for MenuItemHandlers {}

/// A menu row with an accessible label and a value reported to subscribers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuItem {
    /// Value reported when the row is chosen.
    pub value: SharedString,
    /// Visible and accessible label, also used by typeahead.
    pub label: SharedString,
    /// Whether the row is unavailable for activation.
    pub disabled: bool,
    /// Whether activation dismisses the popup.
    #[doc(alias = "closeOnSelect")]
    pub close_on_select: bool,
    /// Row behavior and initial state.
    pub kind: MenuItemKind,
    /// Whether this row represents a destructive command.
    pub destructive: bool,
    /// The shortcut assigned to this row.
    pub shortcut: Option<SharedString>,
    pub(crate) handlers: MenuItemHandlers,
}

impl MenuItem {
    /// Creates a command item using explicit options.
    #[must_use]
    pub fn from_props(props: crate::menu::MenuItemProps) -> Self {
        Self {
            value: props.value,
            label: props.label,
            disabled: props.disabled,
            close_on_select: props.close_on_select,
            kind: MenuItemKind::Action,
            destructive: props.destructive,
            shortcut: props.shortcut,
            handlers: MenuItemHandlers {
                select: props.on_select,
                ..Default::default()
            },
        }
    }

    /// Creates an enabled command that closes on selection.
    /// Supply a label even if the value is already a string.
    ///
    /// ```compile_fail,E0061
    /// use gpui_ui_sdk::menu::MenuItem;
    /// MenuItem::action("copy");
    /// ```
    pub fn action(value: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            disabled: false,
            close_on_select: true,
            kind: MenuItemKind::Action,
            destructive: false,
            shortcut: None,
            handlers: MenuItemHandlers::default(),
        }
    }

    /// Creates a checkbox that stays open on selection.
    pub fn checkbox(
        value: impl Into<SharedString>,
        label: impl Into<SharedString>,
        checked: bool,
    ) -> Self {
        Self {
            kind: MenuItemKind::Checkbox(checked),
            close_on_select: false,
            ..Self::action(value, label)
        }
    }

    /// Creates a radio item that stays open on selection.
    pub fn radio(
        group: impl Into<SharedString>,
        value: impl Into<SharedString>,
        label: impl Into<SharedString>,
        checked: bool,
    ) -> Self {
        Self {
            kind: MenuItemKind::Radio {
                group: group.into(),
                checked,
            },
            close_on_select: false,
            ..Self::action(value, label)
        }
    }

    /// Creates a submenu item with an explicit disabled setting.
    #[must_use]
    pub fn sub_trigger(
        value: impl Into<SharedString>,
        label: impl Into<SharedString>,
        items: Vec<MenuEntry>,
        props: crate::menu::MenuSubTriggerProps,
    ) -> Self {
        let mut item = Self::submenu(value, label, items);
        item.disabled = props.disabled;
        item
    }

    /// Creates a trigger for nested entries.
    pub fn submenu(
        value: impl Into<SharedString>,
        label: impl Into<SharedString>,
        items: Vec<MenuEntry>,
    ) -> Self {
        Self {
            kind: MenuItemKind::Submenu(items),
            ..Self::action(value, label)
        }
    }

    /// Keeps this submenu's content hidden while closed. Defaults to false.
    /// The trigger belongs to its parent, so unmounting the parent removes
    /// this content too. Applies to both [`Self::submenu`] and [`Self::sub_trigger`].
    #[must_use]
    #[doc(alias = "keepMounted")]
    pub fn submenu_keep_mounted(mut self, keep_mounted: bool) -> Self {
        self.handlers.submenu_keep_mounted = keep_mounted;
        self
    }

    /// Keeps this popover visible and inert during its own close animation.
    /// Defaults to zero. Sheet submenus share the root sheet's exit.
    #[must_use]
    pub fn submenu_exit_duration(mut self, duration: Duration) -> Self {
        self.handlers.submenu_exit_duration = duration;
        self
    }

    /// Receives cancelable open and close proposals for this row's submenu.
    #[must_use]
    #[doc(alias = "onOpenChange")]
    pub fn on_submenu_open_change(
        mut self,
        callback: impl Fn(bool, &mut crate::kernel::ChangeDetails<MenuOpenChangeReason, InputEvent>)
        + 'static,
    ) -> Self {
        self.handlers.submenu_open = Some(Rc::new(move |open, details| callback(open, details)));
        self
    }

    /// Receives cancelable changes to the submenu controller's own payload.
    /// Nested content and actions still use the root payload.
    #[must_use]
    #[doc(alias = "onPayloadChange")]
    pub fn on_submenu_payload_change(
        mut self,
        callback: impl Fn(
            Option<&crate::lists::Value>,
            &mut crate::kernel::ChangeDetails<MenuPayloadChangeReason, InputEvent>,
        ) + 'static,
    ) -> Self {
        self.handlers.submenu_payload = Some(Rc::new(callback));
        self
    }
}

impl From<MenuItem> for MenuEntry {
    fn from(item: MenuItem) -> Self {
        Self::Item(item)
    }
}

/// A top-level trigger in a menubar or navigation menu.
#[derive(Clone, Debug, PartialEq, Eq)]
struct MenuSection {
    /// Value identifying the trigger.
    pub value: SharedString,
    /// Visible and accessible trigger label.
    pub label: SharedString,
    /// Whether the trigger can be activated.
    pub disabled: bool,
    /// Popup content. A navigation section without entries is a direct link.
    pub items: Vec<MenuEntry>,
}

impl MenuSection {
    /// Creates an enabled top-level trigger.
    fn new(
        value: impl Into<SharedString>,
        label: impl Into<SharedString>,
        items: Vec<MenuEntry>,
    ) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            items,
            disabled: false,
        }
    }
}

/// The input that selected a menu item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuSource {
    /// Keyboard activation.
    Keyboard,
    /// Mouse activation.
    Pointer,
    /// An accessibility action.
    Accessibility,
    /// An in-process agent action.
    Agent,
}

/// A committed menu selection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuSelection {
    /// Value of the section and each ancestor submenu, then the selected item.
    pub path: Vec<SharedString>,
    /// New state for checkboxes and radios.
    pub checked: Option<bool>,
    /// How the item was chosen.
    pub source: MenuSource,
}

type MenuActionFuture = Pin<Box<dyn Future<Output = Result<(), SharedString>>>>;
type MenuActionHandler = Box<dyn Fn(&MenuSelection) -> MenuActionFuture>;
type MenuSelectHandler = Box<dyn Fn(&MenuSelection, &mut bool) -> MenuActionFuture>;

// Item slots have distinct identities. Automatic data chords belong to the
// root menu and share a key across all occurrences of the same value.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
enum ActionKey {
    Row(usize),
    Shortcut(SharedString),
    Named(Option<usize>, SharedString),
}

impl ActionKey {
    fn panel(&self, rows: &[Row]) -> Option<usize> {
        match self {
            Self::Row(id) => rows[*id].parent,
            Self::Shortcut(_) => None,
            Self::Named(panel, _) => *panel,
        }
    }
}

fn mark_disabled_item(node: &mut gpui::accesskit::Node, pending: bool) {
    node.set_disabled();
    if pending {
        node.set_busy();
    }
}

enum ActionDone {
    Callback(Box<dyn FnOnce(&mut App)>),
    Dismiss(Option<InputEvent>),
}

#[derive(Debug)]
struct PendingAction {
    id: u64,
    remaining: Cell<usize>,
    child: Option<Rc<Cell<u64>>>,
    session: u64,
    completion: RefCell<Option<futures_channel::oneshot::Sender<Result<(), String>>>>,
}

/// A change to the open root panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuOpenChanged(pub Option<SharedString>);

/// View configuration for a command menu.
#[derive(Clone, Copy, Debug)]
struct MenuOptions {
    /// Layout direction for a menu with multiple trigger sections.
    pub orientation: Orientation,
    /// Whether arrow navigation wraps.
    pub wrap: bool,
    /// Whether horizontal directions and submenu placement are mirrored.
    pub rtl: bool,
}

impl Default for MenuOptions {
    fn default() -> Self {
        Self {
            orientation: Orientation::Horizontal,
            wrap: true,
            rtl: false,
        }
    }
}

#[derive(Debug, Clone)]
struct Row {
    parent: Option<usize>,
    submenu: Option<Rc<submenu::Node>>,
    controlled_open: Option<bool>,
    item: MenuItem,
    children: Vec<PanelRow>,
}

#[derive(Debug, Clone)]
enum PanelRow {
    Item(usize),
    GroupStart(Option<SharedString>),
    GroupEnd,
    Separator,
}

#[derive(Debug)]
struct MeasuredPanel {
    owner: usize,
    bounds: Option<Bounds<Pixels>>,
    rows: SheetRows,
}

// A submenu's trigger row is unique across the tree. Several panels
// at the same depth can be mounted and accepting input at once.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum PanelId {
    Root,
    Child(usize),
}

use PanelId::{Child, Root};

#[derive(Debug)]
struct ChildExit {
    duration: Duration,
    _finish: Task<()>,
}

#[derive(Debug)]
struct MenuExit {
    // A sheet owns its inline snapshots. A popover owns its root panel.
    panels: Vec<PanelId>,
    _finish: Task<()>,
}

fn menu_trigger_accessibility(node: &mut gpui::accesskit::Node, disabled: bool, has_popup: bool) {
    if disabled {
        node.set_disabled();
    }
    if has_popup {
        node.set_has_popup(gpui::accesskit::HasPopup::Menu);
    }
}

fn visual_only(mut element: gpui::Div) -> gpui::Div {
    clear_input(element.interactivity());
    element
}

fn clear_input(interactivity: &mut gpui::Interactivity) {
    let style = std::mem::take(&mut interactivity.base_style);
    let id = interactivity.element_id.take();
    *interactivity = gpui::Interactivity::default();
    interactivity.base_style = style;
    interactivity.element_id = id;
}

// Arrow renderers can return a canvas or any other element. GPUI exposes
// interactivity on divs, but has no subtree-wide equivalent of DOM inert.
fn inert_arrow(
    arrow: &crate::menu::MenuArrow,
    open: bool,
    side: crate::platform::PhysicalSide,
) -> gpui::AnyElement {
    let mut graphic = arrow.render(open, side);
    if let Some(div) = graphic.downcast_mut::<gpui::Stateful<gpui::Div>>() {
        clear_input(div.interactivity());
    } else if let Some(div) = graphic.downcast_mut::<gpui::Div>() {
        clear_input(div.interactivity());
    }
    graphic
}

type Geometry = Rc<RefCell<HashMap<usize, Bounds<Pixels>>>>;

fn build_panel(
    entries: Vec<MenuEntry>,
    rows: &mut Vec<Row>,
    path: &mut Vec<SharedString>,
    submenus: &mut submenu::Nodes,
) -> Vec<PanelRow> {
    let mut result = Vec::new();
    for entry in entries {
        match entry {
            MenuEntry::Item(mut item) => {
                let (children, submenu) = if let MenuItemKind::Submenu(entries) = &mut item.kind {
                    path.push(item.value.clone());
                    let children = build_panel(std::mem::take(entries), rows, path, submenus);
                    let node = Rc::new(submenu::Node::new(rows.len()));
                    submenus.entry(path.clone()).or_insert_with(|| node.clone());
                    path.pop();
                    (children, Some(node))
                } else {
                    (Vec::new(), None)
                };
                let id = rows.len();
                for child in items(&children) {
                    rows[child].parent = Some(id);
                }
                result.push(PanelRow::Item(id));
                rows.push(Row {
                    parent: None,
                    submenu,
                    item,
                    children,
                    controlled_open: None,
                });
            }
            MenuEntry::Group(label, mut items) => {
                // Anonymous groups keep their identity on the retained data node,
                // independent of which panels have been painted this frame.
                let mut anonymous = None;
                for entry in &mut items {
                    if let MenuEntry::Item(MenuItem {
                        kind: MenuItemKind::Radio { group, .. },
                        ..
                    }) = entry
                        && group.is_empty()
                    {
                        let key = anonymous.get_or_insert_with(|| {
                            SharedString::from(format!("\0radio-{}", rows.len()))
                        });
                        group.clone_from(key);
                    }
                }
                result.push(PanelRow::GroupStart(label));
                result.extend(build_panel(items, rows, path, submenus));
                result.push(PanelRow::GroupEnd);
            }
            MenuEntry::Separator => result.push(PanelRow::Separator),
        }
    }
    result
}

fn items(panel: &[PanelRow]) -> impl DoubleEndedIterator<Item = usize> + '_ {
    panel.iter().filter_map(|entry| match entry {
        PanelRow::Item(id) => Some(*id),
        _ => None,
    })
}

fn step(indices: &[usize], current: Option<usize>, forward: bool, wrap: bool) -> Option<usize> {
    let next = current.and_then(|id| indices.iter().position(|&candidate| candidate == id));
    match (next, forward) {
        (Some(index), true) => indices.get(index + 1).or_else(|| {
            if wrap {
                indices.first()
            } else {
                indices.get(index)
            }
        }),
        (Some(index), false) => index
            .checked_sub(1)
            .and_then(|index| indices.get(index))
            .or_else(|| {
                if wrap {
                    indices.last()
                } else {
                    indices.get(index)
                }
            }),
        (None, true) => indices.first(),
        (None, false) => indices.last(),
    }
    .copied()
}

// Each open panel tracks moves in its own content. A keyboard-driven
// submenu can stay outlined while the pointer rests in its parent.
#[derive(Clone, Copy, Debug, Default)]
struct PanelInput {
    pointer: bool,
    last: Option<Point<Pixels>>,
}

impl PanelInput {
    fn pointer_opener(event: Option<&InputEvent>, reason: ChangeReason) -> bool {
        let source = event.map_or(
            crate::kernel::ChangeSource::Programmatic,
            InputEvent::source,
        );
        crate::kernel::pointer_modality(source, Some(reason))
    }

    fn new(pointer: bool) -> Self {
        Self {
            pointer,
            last: None,
        }
    }

    fn bind<V: 'static>(
        panel: gpui::Stateful<gpui::Div>,
        cx: &Context<V>,
        input: impl Fn(&mut V) -> Option<&mut Self> + Copy + 'static,
    ) -> gpui::Stateful<gpui::Div> {
        panel
            .capture_any_mouse_down(cx.listener(move |this, _, _, cx| {
                if input(this).is_some_and(Self::press) {
                    cx.notify();
                }
            }))
            .on_mouse_move(
                cx.listener(move |this, event: &gpui::MouseMoveEvent, _, cx| {
                    if input(this).is_some_and(|panel| panel.moved(event.position)) {
                        cx.notify();
                    }
                }),
            )
    }

    fn name(&self) -> &'static str {
        if self.pointer { "pointer" } else { "keyboard" }
    }

    fn press(&mut self) -> bool {
        !std::mem::replace(&mut self.pointer, true)
    }

    fn moved(&mut self, position: Point<Pixels>) -> bool {
        crate::kernel::pointer_moved(self.last.replace(position), position) && self.press()
    }

    fn key(&mut self, stroke: &gpui::Keystroke) -> bool {
        crate::kernel::modality_key(stroke) && std::mem::take(&mut self.pointer)
    }
}

const MENU_INPUT: &str = "menu-root-input";

// A controller may be read from a change callback while GPUI has leased the
// entity for update. Keep these values on the menu and lend controllers a Weak.
pub(crate) struct MenuState {
    panel_target: crate::platform::ControlTarget,
    origin: RefCell<ReturnOrigin>,
    released_path: Rc<OnceCell<ReturnPath>>,
    pub(crate) entity: gpui::WeakEntity<Menu>,
    pub(crate) open: Cell<bool>,
    submenus: submenu::Nodes,
    pub(crate) payload: RefCell<Option<crate::lists::Value>>,
    placement: RefCell<Placement>,
    external: Rc<external_trigger::Triggers>,
    item_keys: RefCell<trigger_shortcuts::ItemKeys>,
    press: RefCell<Option<Rc<TriggerPress>>>,
    outside_return: RefCell<Option<outside_press::OutsideReturn>>,
    geometry: Geometry,
    measured: RefCell<HashMap<PanelId, MeasuredPanel>>,
    arrows: RefCell<HashMap<PanelId, (crate::platform::PhysicalSide, Bounds<Pixels>)>>,
    trigger_id: Cell<usize>,
    inline_trigger: Rc<crate::platform::TriggerBox>,
}

#[derive(Default)]
enum Placement {
    #[default]
    Trigger,
    ContextArea,
    Context(Point<Pixels>),
    Anchor(crate::platform::Anchor),
}

#[derive(Debug, Default)]
struct ContextArea {
    payload: Option<crate::lists::Value>,
    focus: OnceCell<FocusHandle>,
}

#[derive(Default)]
struct ContextHold {
    origin: Cell<Option<Point<Pixels>>>,
    canceled: Cell<bool>,
}

impl ContextHold {
    fn cancel(&self) {
        if self.origin.take().is_some() {
            self.canceled.set(true);
        }
    }
}

impl ContextArea {
    // A caller can request focus before the first render. The context
    // builders have no App, so create the handle on the first use.
    fn focus(&self, cx: &App) -> FocusHandle {
        self.focus.get_or_init(|| cx.focus_handle()).clone()
    }
}

#[derive(Clone)]
struct ContextGesture {
    menu: gpui::WeakEntity<Menu>,
    opener: Option<gpui::ElementId>,
    payload: Option<crate::lists::Value>,
}

impl ContextGesture {
    fn open(
        &self,
        position: Option<Point<Pixels>>,
        event: InputEvent,
        window: &mut Window,
        cx: &mut App,
    ) {
        _ = self.menu.update(cx, |menu, cx| {
            menu.context_open(self, position, event, window, cx);
        });
    }

    fn bind(
        self,
        child: gpui::Stateful<gpui::Div>,
        focus: &FocusHandle,
        disabled: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> gpui::AnyElement {
        let child = child.track_focus(&focus.clone().tab_stop(!disabled));
        let key = self.clone();
        let mouse = self.clone();
        let child = child.when(!disabled, |child| {
            child
                .on_key_down(move |event: &KeyDownEvent, window, cx| {
                    let stroke = &event.keystroke;
                    let mods = stroke.modifiers;
                    // XKB calls the key Menu and the web host calls it ContextMenu.
                    if window.default_prevented()
                        || mods.control
                        || mods.alt
                        || mods.platform
                        || mods.function
                    {
                        return;
                    }
                    if matches!(stroke.key.as_str(), "menu" | "contextmenu")
                        || stroke.key == "f10" && mods.shift
                    {
                        key.open(None, InputEvent::Key(event.clone()), window, cx);
                    }
                })
                .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                    mouse.open(
                        Some(event.position),
                        InputEvent::MouseDown(event.clone()),
                        window,
                        cx,
                    );
                })
        });

        // Let GPUI arbitrate taps, scrolling and long presses without
        // introducing a second focusable element.
        let menu = self.menu.clone();
        let hold = window.use_keyed_state(("menu-context", menu.entity_id()), cx, |window, cx| {
            let hold = Rc::new(ContextHold::default());
            let blur = cx.on_focus_out(focus, window, {
                let hold = hold.clone();
                move |_, _, _, _| hold.cancel()
            });
            let activation = cx.observe_window_activation(window, {
                let hold = hold.clone();
                move |_, window, _| {
                    if !window.is_window_active() {
                        hold.cancel();
                    }
                }
            });
            let owner = window.window_handle();
            let escape = cx.intercept_keystrokes({
                let hold = hold.clone();
                move |event, window, _| {
                    if event.keystroke.key == "escape" && window.window_handle() == owner {
                        hold.cancel();
                    }
                }
            });
            (hold, [blur, activation, escape])
        });
        let hold = hold.read(cx).0.clone();
        if disabled {
            hold.origin.set(None);
        }
        crate::motion::Listen {
            child: child.into_any_element(),
            listener: Some(Box::new(move |hitbox, window, _| {
                let down = menu.clone();
                let start = hold.clone();
                window.on_mouse_event(move |event: &gpui::TouchDragEvent, phase, window, cx| {
                    if event.phase != gpui::TouchPhase::Started {
                        return;
                    }
                    if phase.capture() {
                        start.origin.set(None);
                        start.canceled.set(false);
                    } else if !disabled
                        && !window.default_prevented()
                        && hitbox.is_hovered_at(event.start_position, window)
                        && down
                            .upgrade()
                            .is_some_and(|menu| menu.read(cx).has_panel(0))
                    {
                        start.origin.set(Some(event.start_position));
                    }
                });
                // A release after Escape or blur is still a tap to GPUI. Keep
                // the synthetic mouse pair from clicking or focusing a child.
                let tap = hold.clone();
                window.on_mouse_event(move |_: &gpui::MouseDownEvent, phase, window, cx| {
                    if phase.capture() && window.last_input_was_touch() {
                        tap.origin.set(None);
                        if tap.canceled.get() {
                            window.prevent_default();
                            cx.stop_propagation();
                        }
                    }
                });
                let release = hold.clone();
                window.on_mouse_event(move |_: &gpui::MouseUpEvent, phase, window, cx| {
                    if phase.capture() && window.last_input_was_touch() && release.canceled.take() {
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                });
                window.on_mouse_event(move |event: &gpui::LongPressEvent, phase, window, cx| {
                    if phase.bubble()
                        && event.phase == gpui::TouchPhase::Started
                        && hold.origin.take() == Some(event.start_position)
                        && !window.default_prevented()
                    {
                        self.open(
                            Some(event.start_position),
                            InputEvent::LongPress(event.clone()),
                            window,
                            cx,
                        );
                    }
                });
            })),
        }
        .into_any()
    }
}

// GPUI only produces a mouse click for a matching down. That down already
// handled the press, even for a controlled menu or a veto. A completed tap
// generates a synthetic mouse pair with the window still in touch modality.
fn trigger_click(event: &ClickEvent, window: &Window) -> Option<InputEvent> {
    if matches!(event, ClickEvent::Mouse(_)) {
        return window
            .last_input_was_touch()
            .then(|| InputEvent::from_click(event, crate::kernel::ChangeSource::Touch));
    }
    // Enter already ran on key-down, including when a veto kept focus
    // on this button. Space uses GPUI's regular key-up click.
    if matches!(event, ClickEvent::Keyboard(key) if key.button == gpui::KeyboardButton::Enter) {
        return None;
    }
    (!window.default_prevented()).then(|| InputEvent::Click(event.clone()))
}

fn enter_click(bounds: Bounds<Pixels>) -> InputEvent {
    InputEvent::Click(ClickEvent::Keyboard(gpui::KeyboardClickEvent {
        button: gpui::KeyboardButton::Enter,
        bounds,
    }))
}

fn directional_key(key: &str, rtl: bool) -> &str {
    match (key, rtl) {
        ("left", true) => "right",
        ("right", true) => "left",
        _ => key,
    }
}

// Only initial opens run through the popup layer's touch focus policy.
fn initial_focus(options: &crate::menu::MenuOpenOptions) -> MenuInitialFocus {
    if options.event.as_ref().map(InputEvent::source) == Some(crate::kernel::ChangeSource::Touch) {
        MenuInitialFocus::Popup
    } else {
        options.focus
    }
}

fn trigger_focus(event: Option<&InputEvent>) -> MenuInitialFocus {
    match event {
        Some(InputEvent::MouseDown(_) | InputEvent::Click(ClickEvent::Touch(_))) => {
            MenuInitialFocus::Popup
        }
        Some(InputEvent::Key(event)) if event.keystroke.key == "up" => MenuInitialFocus::Last,
        _ => MenuInitialFocus::First,
    }
}

// A keyboard click and a context-menu invocation can both report Keyboard,
// but only a keydown away from the trigger prefers the previous field.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum OpenOrigin {
    #[default]
    Imperative,
    KeyDown,
    Trigger,
}

struct RootOpen {
    placement: Placement,
    opener: Option<gpui::ElementId>,
    reason: ChangeReason,
    payload_reason: ChangeReason,
    payload: Option<crate::lists::Value>,
    event: Option<InputEvent>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FocusReturn {
    Skip,
    Now,
    OutsidePress { return_on_release: bool },
}

// The return-focus request travels with the result until the owner closes.
// A controller can supply the same reason without requesting focus: false.
struct PendingClose {
    result: MenuResult,
    restore_focus: FocusReturn,
}

// Value compares text by content and opaque items by identity. A payload
// may also be a primitive, whose value matters even across fresh allocations.
fn same_payload(a: &Option<crate::lists::Value>, b: &Option<crate::lists::Value>) -> bool {
    if a == b {
        return true;
    }
    let (Some(a), Some(b)) = (a, b) else {
        return false;
    };
    macro_rules! primitive {
        ($($ty:ty),*) => { $(
            if let Some(value) = a.get::<$ty>() {
                return b.get::<$ty>().is_some_and(|other| crate::kernel::same_value(value, other));
            }
        )* };
    }
    primitive!(
        bool, char, i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize, f32, f64
    );
    false
}

impl MenuState {
    fn point(&self) -> Option<Point<Pixels>> {
        match *self.placement.borrow() {
            Placement::Context(point) => Some(point),
            _ => None,
        }
    }

    fn anchor(
        &self,
        content: Option<&crate::menu::MenuContentProps>,
    ) -> Option<crate::platform::Anchor> {
        match &*self.placement.borrow() {
            Placement::Context(point) => Some((*point).into()),
            Placement::ContextArea => None,
            Placement::Anchor(anchor) => Some(anchor.clone()),
            Placement::Trigger => content?.anchor.clone(),
        }
    }

    fn trigger_box(&self) -> Option<Rc<crate::platform::TriggerBox>> {
        self.external.trigger_box().or_else(|| {
            self.geometry
                .borrow()
                .contains_key(&self.trigger_id.get())
                .then(|| self.inline_trigger.clone())
        })
    }

    fn measure_panel(&self, key: PanelId, owner: usize, bounds: Bounds<Pixels>) {
        // A deferred surface can finish layout after its branch closed.
        if let Some(panel) = self.measured.borrow_mut().get_mut(&key)
            && panel.owner == owner
        {
            panel.bounds = Some(bounds);
        }
    }
}

/// The GPUI command menu view.
pub struct Menu {
    label: SharedString,
    sections: Vec<MenuSection>,
    panels: Vec<Vec<PanelRow>>,
    rows: Vec<Row>,
    options: MenuOptions,
    button_focus: FocusHandle,
    focus: FocusHandle,
    last_allowed: Option<gpui::WeakFocusHandle>,
    pending_origin: OpenOrigin,
    root: usize,
    state: Rc<MenuState>,
    // Mounted submenu triggers in opening order. Only sheets are a single path.
    trail: Vec<usize>,
    // A new group on open raises the root and all still-open descendants.
    // Keep the same group while exiting and while retained.
    layer_group: SharedString,
    // Open primitives in layer order, including covered and retained branches.
    child_layers: Vec<usize>,
    // A held popover follows its anchor even when it has no painted panel.
    positions: HashMap<PanelId, Rc<crate::menu::MenuPosition>>,
    sheet_covers: Vec<SheetCover>,
    input: Cell<PanelInput>,
    pending_pointer: bool,
    pointer: pointer::Pointer,
    active: Option<usize>,
    // With no active row, distinguish a focused panel from a hover
    // preview (None), which the forward arrow can still enter.
    focused_popup: Option<PanelId>,
    root_highlight: Option<usize>,
    scroll: HashMap<usize, ScrollHandle>,
    submenu_hover: Option<(usize, Task<()>)>,
    submenu_aim: Option<(usize, Aim)>,
    submenu_rest: Option<(usize, Task<()>)>,
    opened_by_hover: bool,
    search: Typeahead,
    epoch: Instant,
    context_area: Option<ContextArea>,
    shortcuts: HashMap<usize, (String, ShortcutPlatform)>,
    async_action: Option<MenuActionHandler>,
    async_select: HashMap<Vec<SharedString>, MenuSelectHandler>,
    pending_actions: HashMap<ActionKey, Rc<PendingAction>>,
    pending_announcements: HashMap<Option<usize>, Task<()>>,
    action_errors: HashMap<ActionKey, SharedString>,
    next_action: u64,
    // A session ends on actual close, including an owner-applied close.
    // Opening can adopt work that started while waiting for the owner.
    open_session: u64,
    // GPUI reuses one focus handle across remounts. Keep track of which
    // opening mounted the content that can still receive a pending release.
    content_session: u64,
    external_triggers: bool,
    results: HashMap<Option<usize>, submenu::Results>,
    pending_close: Option<PendingClose>,
    menubar: Weak<MenubarInstance>,
    menubar_panel: Rc<Cell<Option<Bounds<Pixels>>>>,
    menubar_modal: Option<MenubarModal>,
    parts: Option<MenuParts>,
    on_open_change: Option<Rc<OnMenuOpenChange>>,
    on_open_change_complete: Option<Rc<dyn Fn(bool)>>,
    exit_duration: Duration,
    exit: Option<MenuExit>,
    child_exits: HashMap<usize, ChildExit>,
    on_dismiss_attempt: Option<Rc<dyn Fn(crate::kernel::DismissAttemptDetails)>>,
    dismissible: bool,
    controlled_open: bool,
    pending_focus: MenuInitialFocus,
    reveal_row: Option<usize>,
    submenu_delay: Duration,
    item_shortcuts: bool,
    on_action: Option<Rc<OnMenuAction>>,
    on_checked_change: Option<Rc<OnMenuCheckedChange>>,
    on_value_change: Option<Rc<OnMenuValueChange>>,
    presentation: crate::popups::Presentation,
    resolved_sheet: bool,
    pending_presentation: Option<crate::popups::Presentation>,
    content_props: crate::menu::MenuContentProps,
    content_arrow: Option<crate::menu::MenuArrow>,
    viewport: Option<crate::menu::MenuViewport>,
    original_options: crate::menu::MenuOptions,
    radio_memory: HashMap<SharedString, SharedString>,
    trigger_props: crate::menu::MenuTriggerProps,
    on_payload_change: Option<Rc<crate::menu::OnMenuPayloadChange>>,
    window: AnyWindowHandle,
}

impl std::fmt::Debug for Menu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Menu")
            .field("label", &self.label)
            .field("sections", &self.sections)
            .field("panels", &self.panels)
            .field("rows", &self.rows)
            .field("options", &self.options)
            .field("focus", &self.focus)
            .field("root", &self.root)
            .field("open", &self.is_open())
            .field("trail", &self.trail)
            .field("active", &self.active)
            .field("pointer_origin", &self.state.point())
            .field("geometry", &self.state.geometry)
            .field("scroll", &self.scroll)
            .field("submenu_hover", &self.submenu_hover)
            .field("opened_by_hover", &self.opened_by_hover)
            .field("search", &self.search)
            .field("epoch", &self.epoch)
            .field("context_area", &self.context_area)
            .field("shortcuts", &self.shortcuts)
            .field("pending_actions", &self.pending_actions)
            .field("action_errors", &self.action_errors)
            .field("next_action", &self.next_action)
            .field("open_session", &self.open_session)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<MenuSelection> for Menu {}
impl EventEmitter<MenuOpenChanged> for Menu {}

// Capture the previous focus independently of its priority. A trigger can
// disappear or stop accepting focus between opening and pointer release.
#[derive(Clone, Default)]
struct ReturnOrigin {
    before: Option<gpui::WeakFocusHandle>,
    prefer_before: bool,
    inherited: Option<Inherited>,
    neighbours: Option<neighbours::Neighbours>,
}

#[derive(Clone)]
enum Inherited {
    Live(Rc<MenuReturn>),
    Closed(SavedTarget),
    Popup(Vec<gpui::WeakFocusHandle>),
}

pub(crate) struct MenuReturn {
    panel: FocusHandle,
    owner: Weak<MenuState>,
    inline: Option<(FocusHandle, bool)>,
    released_path: Rc<OnceCell<ReturnPath>>,
}

#[derive(Clone)]
struct ReturnTrigger {
    handle: FocusHandle,
    focusable: bool,
    visible: bool,
    binding: Option<Weak<external_trigger::Trigger>>,
}

// A controller can close without a Window. Freeze the order and identities
// now, then use the dispatch tree at the next open to pick a single element.
// Neither the marker nor the new Menu keeps the old callback chain alive.
pub(crate) struct ClosedMenu {
    path: ReturnPath,
    target: OnceCell<Option<SavedTarget>>,
}

impl ClosedMenu {
    fn target(&self, window: &mut Window, cx: &mut App) -> Option<SavedTarget> {
        self.target
            .get_or_init(|| self.path.first(window, cx, ReturnMode::Capture))
            .clone()
    }
}

#[derive(Clone)]
struct SavedTarget {
    handle: gpui::WeakFocusHandle,
    button: Option<Weak<external_trigger::Trigger>>,
}

#[derive(Default)]
struct ReturnPath {
    candidates: Vec<Destination>,
    buttons: Vec<ReturnTrigger>,
    excluded: Vec<FocusHandle>,
    visited: Vec<FocusHandle>,
}

#[derive(Clone)]
enum Destination {
    Handle(gpui::WeakFocusHandle),
    Nearby(neighbours::Neighbours),
}

#[derive(Clone, Copy, PartialEq)]
enum ReturnMode {
    Capture,
    Restore,
    Unmount,
}

impl ReturnPath {
    fn first(&self, window: &mut Window, cx: &mut App, mode: ReturnMode) -> Option<SavedTarget> {
        self.candidates.iter().find_map(|candidate| {
            let focus = match candidate {
                Destination::Handle(handle) => handle.upgrade()?,
                Destination::Nearby(path) => {
                    path.resolve(mode == ReturnMode::Unmount, window, cx)?
                }
            };
            if !focus.is_rendered(window)
                || crate::platform::blocking_dialog(window, cx).is_some_and(|dialog| {
                    crate::platform::dialog_order_for(&focus, window, cx)
                        .is_none_or(|order| order < dialog)
                })
                || self
                    .excluded
                    .iter()
                    .any(|panel| panel.contains(&focus, window))
            {
                return None;
            }
            let button = self.buttons.iter().find(|button| button.handle == focus);
            if mode != ReturnMode::Capture
                && button.is_some_and(|button| !button.visible || !button.focusable)
            {
                return None;
            }
            Some(SavedTarget {
                handle: focus.downgrade(),
                button: button.and_then(|button| button.binding.clone()),
            })
        })
    }

    fn push(&mut self, origin: &ReturnOrigin, trigger: Option<ReturnTrigger>) {
        let button = trigger
            .as_ref()
            .map(|button| Destination::Handle(button.handle.downgrade()));
        self.buttons.extend(trigger);
        if !origin.prefer_before {
            self.candidates.extend(button.clone());
        }
        self.candidates
            .extend(origin.before.clone().map(Destination::Handle));
        match &origin.inherited {
            Some(Inherited::Live(layer)) if !self.visited.contains(&layer.panel) => {
                self.visited.push(layer.panel.clone());
                // An owner can close this menu inside its own entity update.
                // Read the shared state without reborrowing that entity.
                if let Some(owner) = layer.owner.upgrade() {
                    if !owner.open.get() {
                        self.excluded.push(layer.panel.clone());
                    }
                    let trigger = match &layer.inline {
                        Some((handle, focusable)) => Some(ReturnTrigger {
                            handle: handle.clone(),
                            focusable: *focusable,
                            visible: owner.inline_trigger.bounds.get().is_some(),
                            binding: None,
                        }),
                        None => owner.external.return_trigger(),
                    };
                    self.push(&owner.origin.borrow(), trigger);
                } else {
                    self.excluded.push(layer.panel.clone());
                    if let Some(path) = layer.released_path.get() {
                        self.candidates.extend(path.candidates.iter().cloned());
                        self.buttons.extend(path.buttons.iter().cloned());
                        self.excluded.extend(path.excluded.iter().cloned());
                    }
                }
            }
            Some(Inherited::Popup(targets)) => self
                .candidates
                .extend(targets.iter().cloned().map(Destination::Handle)),
            Some(Inherited::Closed(saved)) => {
                if let Some(binding) = &saved.button {
                    if let Some(button) = binding.upgrade() {
                        self.buttons.push(button.return_trigger());
                        self.candidates
                            .push(Destination::Handle(saved.handle.clone()));
                    }
                } else {
                    self.candidates
                        .push(Destination::Handle(saved.handle.clone()));
                }
            }
            _ => {}
        }
        if origin.prefer_before {
            self.candidates.extend(button);
        }
        self.candidates
            .extend(origin.neighbours.clone().map(Destination::Nearby));
    }
}

impl ReturnOrigin {
    fn path(
        &self,
        panel: &FocusHandle,
        target: Option<FocusHandle>,
        trigger: Option<ReturnTrigger>,
    ) -> ReturnPath {
        let mut path = ReturnPath::default();
        // Only recursive returnTarget calls participate in cycle detection.
        // A reopened parent can encounter our own neighbour before its trigger.
        path.excluded.push(panel.clone());
        path.candidates
            .extend(target.map(|handle| Destination::Handle(handle.downgrade())));
        path.push(self, trigger);
        path
    }

    fn restore(
        &self,
        panel: &FocusHandle,
        target: Option<FocusHandle>,
        trigger: Option<ReturnTrigger>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let path = self.path(panel, target, trigger);
        if let Some(target) = path
            .first(window, cx, ReturnMode::Restore)
            .and_then(|target| target.handle.upgrade())
        {
            target.focus(window, cx);
        } else if panel.contains_focused(window, cx) {
            window.blur(cx);
        }
    }
}

impl Focusable for Menu {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        if self.is_open() {
            self.focus.clone()
        } else if self.external_triggers {
            self.state
                .external
                .focus()
                .unwrap_or_else(|| self.focus.clone())
        } else {
            self.inline_trigger(cx)
        }
    }
}

impl Menu {
    /// Creates a button-triggered menu. Use [`Self::context_trigger`] for a context area.
    pub fn new(
        label: impl Into<SharedString>,
        items: Vec<MenuEntry>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let label = label.into();
        let original = crate::menu::MenuOptions {
            items: items.clone(),
            ..Default::default()
        };
        let menu = Self::build(
            label.clone(),
            vec![MenuSection::new(label.clone(), label, items)],
            original,
            window,
            cx,
        )
        .parts(MenuParts::default());
        menu.refresh_item_shortcuts(cx);
        menu
    }

    /// Creates a menu with plain app-replaceable parts.
    pub fn from_options(
        label: impl Into<SharedString>,
        options: crate::menu::MenuOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let original = options.clone();
        let mut menu = Self::new(label, options.items, window, cx);
        if options.debug {
            for panel in menu
                .panels
                .iter()
                .chain(menu.rows.iter().map(|row| &row.children))
            {
                let mut seen = std::collections::HashSet::new();
                if items(panel).any(|id| !seen.insert(&menu.rows[id].item.value)) {
                    eprintln!("Menu: duplicate item values in one panel");
                }
            }
        }
        menu.original_options = original;
        menu.options.wrap = options.r#loop;
        menu.options.rtl = options.rtl;
        menu.submenu_delay = options.delay;
        menu.exit_duration = options.exit_duration;
        menu.item_shortcuts = options.item_shortcuts;
        menu.on_action = options.on_action;
        menu.on_checked_change = options.on_checked_change;
        menu.on_value_change = options.on_value_change;
        menu.presentation = options.presentation;
        menu.on_payload_change = options.on_payload_change;
        menu.dismissible = options.dismissible;
        menu.menubar_modal = options.modal;
        menu.controlled_open = options.open.is_some();
        menu.state
            .open
            .set(options.open.unwrap_or(options.default_open));
        if menu.is_open() {
            menu.attach_children(None);
        }
        // An initially open session starts before the first trigger binds.
        menu.prepare_presentation();
        menu.on_open_change = options.on_open_change;
        menu.on_open_change_complete = options.on_open_change_complete;
        menu.on_dismiss_attempt = options.on_dismiss_attempt;
        if let Some(controller) = options.controller {
            menu = menu.controller(controller, cx);
        }
        if !menu.item_shortcuts {
            menu.state.item_keys.take();
        }
        menu
    }

    /// Replaces the app's menu content and sets its placement options.
    #[must_use]
    pub fn content(mut self, content: crate::menu::MenuContent) -> Self {
        if !self.is_open() && self.content_props.keep_mounted != content.props.keep_mounted {
            if content.props.keep_mounted {
                self.attach_children(None);
            } else {
                self.detach_children(None);
            }
        }
        self.content_props = content.props;
        self.content_arrow = content.arrow;
        if let Some(parts) = &mut self.parts {
            parts.content = content.render;
        }
        self
    }

    /// Supplies the full-window viewport for a root sheet. Its renderer
    /// receives root state even while a submenu occupies the sheet.
    #[must_use]
    pub fn viewport(mut self, viewport: crate::menu::MenuViewport) -> Self {
        self.viewport = Some(viewport);
        self
    }

    pub(crate) fn is_submenu(&self, path: &[&str]) -> bool {
        self.action_row(path)
            .is_some_and(|row| matches!(self.rows[row].item.kind, MenuItemKind::Submenu(_)))
    }

    pub(crate) fn item_props(&self, path: &[&str]) -> Option<&MenuItem> {
        self.action_row(path).map(|row| &self.rows[row].item)
    }

    pub(crate) fn focus_trigger_item(
        &mut self,
        path: &[SharedString],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.is_open() || self.state.submenu_trigger(path).is_none() {
            return;
        }
        let row = self.state.submenus[path].id;
        let parent = self.parent_panel(row);
        let own = self.open_panel_child(parent) == Some(row);
        if !own && self.refuses_submenu_close(parent, ChangeReason::SubmenuSwitch, None, cx) {
            return;
        }
        if own && self.resolved_sheet {
            self.focus_opener(row);
        } else {
            self.set_active(row);
        }
        self.focus.focus(window, cx);
        cx.notify();
    }

    pub(crate) fn options_snapshot(&self) -> crate::menu::MenuOptions {
        self.original_options.clone()
    }

    fn inline_trigger(&self, cx: &App) -> FocusHandle {
        self.context_area
            .as_ref()
            .map_or_else(|| self.button_focus.clone(), |area| area.focus(cx))
    }

    fn trigger_focusable(&self) -> bool {
        self.has_panel(self.root)
            || self.context_area.is_none()
                && (self.menubar_scope().is_some() || self.trigger_props.focusable_when_disabled)
    }

    pub(crate) fn controller_focus(&self, path: &[SharedString], cx: &App) -> Option<FocusHandle> {
        if !path.is_empty() {
            (self.is_open() && self.state.submenu_trigger(path).is_some())
                .then(|| self.focus.clone())
        } else if self.external_triggers {
            self.state.external.focus()
        } else {
            self.trigger_focusable().then(|| self.inline_trigger(cx))
        }
    }

    pub(crate) fn native_trigger(
        &self,
        path: &[SharedString],
        cx: &App,
    ) -> Option<crate::menu::MenuNativePart> {
        if path.is_empty() {
            if self.external_triggers {
                return self.state.external.native_part();
            }
            return Some(crate::menu::MenuNativePart {
                focus: self.inline_trigger(cx),
                bounds: *self
                    .state
                    .geometry
                    .borrow()
                    .get(&self.state.trigger_id.get())?,
            });
        }
        Some(crate::menu::MenuNativePart {
            focus: self.focus.clone(),
            bounds: self.state.submenu_trigger(path)?,
        })
    }

    pub(crate) fn native_panel(
        &self,
        path: &[SharedString],
    ) -> Option<crate::menu::MenuNativePart> {
        let panel = self.state.measured_panel(path)?;
        Some(crate::menu::MenuNativePart {
            focus: self.focus.clone(),
            bounds: self.state.measured.borrow()[&panel].bounds?,
        })
    }

    pub(crate) fn menubar_scope(&self) -> Option<Rc<MenubarInstance>> {
        self.menubar
            .upgrade()
            .filter(|bar| !bar.is_destroyed() && bar.owns(self.state.entity.entity_id()))
    }

    pub(crate) fn forget_other_place(&mut self, group: &str, cx: &mut Context<Self>) {
        if let Some(value) = self.radio_memory.get(group)
            && !self.rows.iter().any(|row| matches!(&row.item.kind, MenuItemKind::Radio { group: current, .. } if current.as_ref() == group) && &row.item.value == value)
        {
            self.radio_memory.remove(group);
            cx.notify();
        }
    }

    pub(crate) fn run_action(
        &self,
        value: &SharedString,
        event: Option<InputEvent>,
    ) -> Option<Task<Result<(), SharedString>>> {
        let source = event.as_ref().map_or(
            crate::kernel::ChangeSource::Programmatic,
            InputEvent::source,
        );
        self.on_action.as_ref()?(value, MenuActionDetails { event, source })
    }

    pub(crate) fn run_and_close(
        &mut self,
        value: Option<SharedString>,
        event: Option<InputEvent>,
        cx: &mut Context<Self>,
    ) {
        if let Some(task) = value
            .as_ref()
            .and_then(|value| self.run_action(value, event.clone()))
        {
            task.detach();
        }
        self.close_with_reason(ChangeReason::ItemPress, event, cx);
    }

    pub(crate) fn wait_for_item(
        &mut self,
        scope: &[SharedString],
        key: crate::menu::MenuWaitKey<'_>,
        task: Task<Result<(), SharedString>>,
        done: impl FnOnce(&mut App) + 'static,
        cx: &mut Context<Self>,
    ) {
        let path = matches!(key, crate::menu::MenuWaitKey::Path(_));
        let Some(key) = self.wait_key(scope, key) else {
            return;
        };
        let done = Some(ActionDone::Callback(Box::new(done)));
        if path {
            self.wait_for_action(key, task, done, cx);
        } else {
            self.start_wait(key, task, done, cx);
        }
    }

    fn wait_for_action(
        &mut self,
        key: ActionKey,
        task: Task<Result<(), SharedString>>,
        done: Option<ActionDone>,
        cx: &mut Context<Self>,
    ) {
        if self.pending_actions.contains_key(&key) {
            return;
        }
        self.start_wait(key, task, done, cx);
    }

    fn start_wait(
        &mut self,
        key: ActionKey,
        task: Task<Result<(), SharedString>>,
        done: Option<ActionDone>,
        cx: &mut Context<Self>,
    ) {
        let pending = self.begin_action(key.clone(), 1, key.panel(&self.rows), cx);
        cx.spawn(async move |menu, cx| {
            let result = task.await;
            _ = menu.update(cx, |menu, cx| {
                menu.finish_action(key, pending, result, done, cx)
            });
        })
        .detach();
        cx.notify();
    }

    /// Connects an app trigger and its disabled state, shortcut or payload.
    #[must_use]
    pub fn trigger(
        mut self,
        trigger: crate::menu::MenuTrigger,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Self {
        self.trigger_props = trigger.props;
        self.sections[0].disabled = self.trigger_props.disabled;
        if let Some(parts) = &mut self.parts {
            parts.trigger = trigger.render;
        }
        self
    }

    /// Opens at the pointer on right-click or long press, or at the focused
    /// context area on Shift+F10 or the context-menu key.
    ///
    /// A secondary press moves an open menu. A primary press or tap on
    /// the area outside the panels requests an outside-press dismissal.
    ///
    /// A touch hold anchors at the original contact point. GPUI recognizes
    /// the gesture after 500 ms and starts scrolling beyond 8 px of movement,
    /// before the upstream hold tolerance of 10 px. The change callbacks
    /// receive [`InputEvent::LongPress`] with both positions.
    #[must_use]
    pub fn context_trigger(mut self, trigger: crate::menu::MenuContextTrigger) -> Self {
        self.sections[0].disabled = trigger.props.disabled;
        self.context_area.get_or_insert_default().payload = trigger.props.payload;
        if let Some(parts) = &mut self.parts {
            let render = trigger.render;
            parts.trigger = Rc::new(move |state| {
                render(crate::menu::MenuContextTriggerState {
                    open: state.open,
                    disabled: state.disabled,
                })
            });
        }
        self
    }

    /// Returns the payload accepted most recently by the menu.
    #[must_use]
    pub fn get_payload(&self) -> Option<crate::lists::Value> {
        self.state.payload.borrow().clone()
    }

    fn is_open(&self) -> bool {
        self.state.open.get()
    }

    pub(crate) fn wait_pending(
        &self,
        scope: &[SharedString],
        key: crate::menu::MenuWaitKey<'_>,
    ) -> bool {
        self.wait_key(scope, key)
            .is_some_and(|key| self.pending_actions.contains_key(&key))
    }

    pub(crate) fn clear_wait_error(
        &mut self,
        scope: &[SharedString],
        key: crate::menu::MenuWaitKey<'_>,
        cx: &mut Context<Self>,
    ) {
        if let Some(key) = self.wait_key(scope, key)
            && self.action_errors.remove(&key).is_some()
        {
            cx.notify();
        }
    }

    pub(crate) fn presentation(&self) -> crate::popups::Presentation {
        self.content_state(Root).presentation
    }

    pub(crate) fn default_modal(&self) -> MenubarModal {
        if self.resolved_sheet {
            MenubarModal::Full
        } else {
            MenubarModal::Pointer
        }
    }

    // Every popup in the tree uses the root's setting for dismissal and focus.
    pub(crate) fn effective_modal(&self) -> MenubarModal {
        self.menubar_modal
            .or_else(|| self.menubar_scope().map(|bar| bar.state().modal))
            .unwrap_or_else(|| self.default_modal())
    }

    pub(crate) fn checkbox_value(&self, path: &[&str]) -> Option<bool> {
        let row = self.action_row(path)?;
        match self.rows[row].item.kind {
            MenuItemKind::Checkbox(checked) => Some(checked),
            _ => None,
        }
    }

    pub(crate) fn set_checkbox(
        &mut self,
        path: &[&str],
        checked: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(row) = self.action_row(path) else {
            return false;
        };
        let item = &mut self.rows[row].item;
        let MenuItemKind::Checkbox(current) = item.kind else {
            return false;
        };
        if current == checked {
            return false;
        }
        if notify_checkbox(
            item,
            self.on_checked_change.as_ref(),
            checked,
            EventDetails {
                reason: MenuCheckedChangeReason::Imperative,
                event: None,
                source: crate::kernel::ChangeSource::Programmatic,
            },
        ) {
            return false;
        }
        if item.handlers.controlled {
            return true;
        }
        item.kind = MenuItemKind::Checkbox(checked);
        cx.notify();
        true
    }

    fn radio_members(&self, path: &[&str]) -> Option<(usize, Vec<usize>)> {
        let row = self.action_row(path)?;
        let MenuItemKind::Radio { group, .. } = &self.rows[row].item.kind else {
            return None;
        };
        let panel = if path.len() > 2 {
            &self.rows[self.action_row(&path[..path.len() - 1])?].children
        } else {
            &self.panels[0]
        };
        let members = items(panel).filter(|&id| matches!(&self.rows[id].item.kind, MenuItemKind::Radio { group: current, .. } if current == group)).collect();
        Some((row, members))
    }

    pub(crate) fn radio_value(&self, path: &[&str]) -> Option<SharedString> {
        let (_, members) = self.radio_members(path)?;
        let selected = members.into_iter().find(|&id| {
            matches!(
                self.rows[id].item.kind,
                MenuItemKind::Radio { checked: true, .. }
            )
        })?;
        Some(self.rows[selected].item.value.clone())
    }

    pub(crate) fn set_radio(
        &mut self,
        path: &[&str],
        selected: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((row, members)) = self.radio_members(path) else {
            return false;
        };
        let item = &self.rows[row].item;
        let MenuItemKind::Radio { group, .. } = &item.kind else {
            return false;
        };
        let proposed = selected.then(|| item.value.clone());
        if proposed == self.radio_value(path) {
            return false;
        }
        if let Some(value) = proposed.as_ref()
            && notify_radio(
                item,
                self.on_value_change.as_ref(),
                group,
                value,
                EventDetails {
                    reason: MenuValueChangeReason::Imperative,
                    event: None,
                    source: crate::kernel::ChangeSource::Programmatic,
                },
            )
        {
            return false;
        }
        if item.handlers.controlled {
            return true;
        }
        let group = group.clone();
        if let Some(value) = proposed {
            self.radio_memory.insert(group, value);
        } else {
            self.radio_memory.remove(&group);
        }
        for member in members {
            if let MenuItemKind::Radio { checked, .. } = &mut self.rows[member].item.kind {
                *checked = selected && member == row;
            }
        }
        cx.notify();
        true
    }

    /// Applies an owner-supplied open state without issuing another proposal.
    pub fn set_controlled_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if !open {
            self.state.cancel_press();
        }
        if open == self.is_open() {
            return;
        }
        if open {
            let focus = std::mem::replace(&mut self.pending_focus, MenuInitialFocus::None);
            self.show_root(0, focus, cx);
            let take_focus = focus == MenuInitialFocus::Popup || self.active.is_some();
            self.defer_panel_focus(None, take_focus, cx);
        } else {
            self.close_root(cx);
        }
    }

    // Owner setters have no Window. Only focus the session that requested
    // this transfer, even if the owner closes and reopens in one update.
    fn defer_panel_focus(
        &mut self,
        child: Option<usize>,
        take_focus: bool,
        cx: &mut Context<Self>,
    ) {
        let origin = child
            .is_none()
            .then(|| std::mem::take(&mut self.pending_origin));
        let window = self.window;
        let session = self.open_session;
        let menu = cx.weak_entity();
        let opening = child.map(|id| self.node(id).session());
        cx.defer(move |cx| {
            _ = window.update(cx, |_, window, cx| {
                _ = menu.update(cx, |menu, cx| {
                    if !menu.is_open()
                        || menu.open_session != session
                        || child.is_some_and(|id| {
                            !menu.trail.contains(&id) || Some(menu.node(id).session()) != opening
                        })
                    {
                        return;
                    }
                    if let Some(origin) = origin {
                        menu.remember_origin(origin, window, cx);
                    }
                    if take_focus {
                        menu.focus.focus(window, cx);
                    }
                });
            });
        });
    }

    /// Updates the mounted root trigger's disabled state.
    pub fn set_trigger_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.sections[0].disabled != disabled {
            self.trigger_props.disabled = disabled;
            self.sections[0].disabled = disabled;
            cx.notify();
        }
    }

    /// Updates a submenu trigger's disabled state. The path starts with the
    /// root value, followed by the submenu trigger values. Mounted triggers
    /// refresh their data shortcuts before this returns.
    pub fn set_submenu_disabled(
        &mut self,
        path: &[&str],
        disabled: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(id) = self.action_row(path) else {
            return false;
        };
        let item = &mut self.rows[id].item;
        if !matches!(item.kind, MenuItemKind::Submenu(_)) {
            return false;
        }
        if item.disabled != disabled {
            item.disabled = disabled;
            if disabled {
                if self
                    .submenu_hover
                    .as_ref()
                    .is_some_and(|(row, _)| *row == id)
                {
                    self.submenu_hover.take();
                }
                if self
                    .submenu_rest
                    .as_ref()
                    .is_some_and(|(row, _)| *row == id)
                {
                    self.submenu_rest.take();
                }
            }
            self.refresh_item_shortcuts(cx);
            cx.notify();
        }
        true
    }

    /// Applies a submenu owner's open state. The path starts with the root
    /// value, followed by each submenu trigger value. Returns false for an
    /// unknown, disabled or non-submenu row. While the parent content is
    /// absent the value takes effect on the next mount.
    pub fn set_controlled_submenu_open(
        &mut self,
        path: &[&str],
        open: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(id) = self.action_row(path) else {
            return false;
        };
        let row = &mut self.rows[id];
        if row.item.disabled || !matches!(row.item.kind, MenuItemKind::Submenu(_)) {
            return false;
        }
        row.controlled_open = Some(open);
        // A detached declaration has an owner value but no primitive to update.
        if !self.node(id).attached.get() || self.child_open(id) == open {
            return true;
        }
        let covered = self.covered_in_sheet(id);
        let parent = self.parent_panel(id);
        if !open {
            self.commit_child_close(id, cx);
        } else {
            // An owner can open and close a child before the hover delay
            // expires. The original move must not reopen it afterwards.
            if self
                .submenu_hover
                .as_ref()
                .is_some_and(|(row, _)| self.parent_panel(*row) == parent)
            {
                self.submenu_hover = None;
            }
            self.commit_child_open(id);
        }
        if (self.is_open() || self.sheet_attached())
            && self.on_trail(parent)
            && items(self.panel(parent)).any(|row| row == id)
            && (open || self.trail.contains(&id))
        {
            if open {
                // Focus can move between the proposal and this write.
                self.prepare_child(id);
                let focus = self.push_owner_submenu(id);
                self.show_open_children(Child(id));
                if !self.is_open() || !self.panel_visible(Child(id)) {
                    self.highlight_retained_child(id, focus, cx);
                } else if self.focus_panel(Child(id), focus, cx) {
                    self.defer_panel_focus(Some(id), true, cx);
                }
            } else {
                let leaving = self.in_branch(self.keyboard_panel(), Child(id));
                self.remove_branch(id);
                if self.resolved_sheet {
                    self.show_open_children(parent);
                }
                if leaving {
                    self.return_from_child(parent, id, cx);
                }
            }
            if self.resolved_sheet {
                self.reveal_row = self.active;
            }
            cx.notify();
        } else if open {
            let pending = self.node(id).pending_focus.take();
            self.highlight_retained_child(id, pending.unwrap_or(MenuInitialFocus::None), cx);
        } else if covered || self.content_attached(parent) {
            // If a direct owner write hid the focused row and no other
            // panel took focus, the covered child can still return it.
            if covered
                && self.active.is_none()
                && self.focused_popup.is_none()
                && let Some(previous) = self.node(id).previous.take()
            {
                self.restore_parent(previous, cx);
            }
            cx.notify();
        }
        true
    }

    fn push_owner_submenu(&mut self, id: usize) -> MenuInitialFocus {
        let pending = self.node(id).pending_focus.take();
        self.push_submenu(id);
        pending.unwrap_or(MenuInitialFocus::None)
    }

    fn show_open_children(&mut self, parent: PanelId) {
        if self.resolved_sheet {
            self.remount_sheet_children(parent);
            if let Some(id) = self.open_panel_child(parent) {
                self.push_owner_submenu(id);
                self.show_open_children(Child(id));
            }
        } else {
            let children = items(self.panel(parent))
                .filter(|&id| self.child_open(id))
                .collect::<Vec<_>>();
            for id in children {
                self.push_owner_submenu(id);
                self.show_open_children(Child(id));
            }
        }
    }

    /// Receives cancelable open and close requests.
    #[must_use]
    #[doc(alias = "onOpenChange")]
    pub fn on_open_change(
        mut self,
        callback: impl Fn(bool, &mut PopupOpenChangeDetails<'_, SharedString, MenuOpenChangeReason>)
        + 'static,
    ) -> Self {
        self.on_open_change = Some(Rc::new(callback));
        self
    }

    /// Attaches a detached controller to this menu.
    #[must_use]
    pub fn controller(
        self,
        controller: crate::menu::MenuController,
        _cx: &mut Context<Self>,
    ) -> Self {
        controller.0.replace(Rc::downgrade(&self.state));
        self
    }

    pub(crate) fn open_for_result(
        &mut self,
        path: &[SharedString],
        mut options: crate::menu::MenuOpenOptions,
        open_reason: Option<MenuOpenChangeReason>,
        send: futures_channel::oneshot::Sender<MenuResult>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let default_reason = if options.event.is_some() {
            MenuPayloadChangeReason::TriggerPress
        } else {
            MenuPayloadChangeReason::Imperative
        };
        let payload_reason = ChangeReason::from(*options.reason.get_or_insert(default_reason));
        let reason = open_reason.map_or(payload_reason, ChangeReason::from);
        let source = reason.source(
            options.event.as_ref().map(InputEvent::source),
            Default::default(),
        );
        if options
            .signal
            .as_mut()
            .is_some_and(|signal| matches!(signal.try_recv(), Ok(Some(()))))
        {
            _ = send.send(PopupResult {
                reason: PopupResultReason::Closed(MenuOpenChangeReason::Imperative),
                source: crate::kernel::ChangeSource::Programmatic,
                return_value: None,
            });
            return;
        }
        let signal = options.signal.take();
        let id = self.state.submenus.get(path).map(|node| node.id);
        let accepted = if let Some(id) = id {
            self.open_child(id, options, reason, window, cx)
        } else if !path.is_empty() {
            return;
        } else if self.is_open() {
            // An open menu keeps its trigger. Only an approved replacement
            // payload can move it, and the proposal has no input event.
            if let Some(payload) = options.payload
                && self.write_payload(payload, payload_reason, None, cx)
                && let Some(anchor) = options.anchor
            {
                self.state.placement.replace(Placement::Anchor(anchor));
            }
            self.refocus_root(options.focus, window, cx);
            true
        } else {
            self.request_controller_open(options, reason, window, cx)
        };
        if !accepted {
            _ = send.send(PopupResult {
                reason: PopupResultReason::Closed(reason.into()),
                source,
                return_value: None,
            });
            return;
        }
        let session = self.panel_session(id);
        let results = self.results.entry(id).or_default();
        results.waiters.retain(|waiter| !waiter.is_canceled());
        if !send.is_canceled() {
            results.waiters.push(send);
        }
        if let Some(signal) = signal {
            results.aborts.push(cx.spawn(async move |menu, cx| {
                if signal.await.is_ok() {
                    _ = menu.update(cx, |menu, cx| {
                        if let Some(id) = id {
                            if menu.node(id).session() == session {
                                menu.close_child(
                                    id,
                                    ChangeReason::Imperative,
                                    None,
                                    None,
                                    FocusReturn::Now,
                                    cx,
                                );
                            }
                        } else if menu.open_session == session {
                            menu.request_close(ChangeReason::Imperative, None, cx);
                        }
                    });
                }
            }));
        }
    }

    pub(crate) fn request_controller_open(
        &mut self,
        options: crate::menu::MenuOpenOptions,
        reason: ChangeReason,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.is_open() {
            return false;
        }
        let focus = initial_focus(&options);
        let request = RootOpen {
            placement: options.anchor.map_or(Placement::Trigger, Placement::Anchor),
            opener: None,
            reason,
            payload_reason: options
                .reason
                .unwrap_or(MenuPayloadChangeReason::Imperative)
                .into(),
            payload: options.payload.flatten(),
            event: options.event,
        };
        if !self.request_root_open(0, focus, request, Some(window), cx) {
            return false;
        }
        if !self.controlled_open && (focus == MenuInitialFocus::Popup || self.active.is_some()) {
            self.focus.focus(window, cx);
        }
        true
    }

    /// Uses the labelled area as a context trigger. Right-click, a long press, and Shift+F10 open it.
    #[must_use]
    pub fn context_only(mut self) -> Self {
        self.context_area.get_or_insert_default();
        self
    }

    /// Overrides the modality inherited from the enclosing menubar.
    #[must_use]
    pub fn modal(mut self, modal: MenubarModal) -> Self {
        self.menubar_modal = Some(modal);
        self
    }

    /// Opens at a window-coordinate pointer position.
    pub fn open_at(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_root(0, MenuInitialFocus::Popup, Some(position), cx);
        if self.is_open() {
            self.focus.focus(window, cx);
        }
    }
}

impl Menu {
    /// Supplies the app-owned trigger, content, heading and item elements.
    #[must_use]
    pub fn parts(mut self, parts: MenuParts) -> Self {
        self.parts = Some(parts);
        self
    }

    fn build(
        label: SharedString,
        mut sections: Vec<MenuSection>,
        original_options: crate::menu::MenuOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let button_focus = cx.focus_handle().tab_stop(true);
        let focus = cx.focus_handle();
        // Menu dismisses on Tab and window deactivation. Moving focus
        // programmatically, including to a different trigger, isn't a close.
        cx.on_blur(&button_focus, window, |this, _, cx| {
            if let Some(bar) = this.menubar_scope() {
                bar.release(cx.entity_id());
            }
        })
        .detach();
        for handle in [&button_focus, &focus] {
            cx.on_focus_in(handle, window, |this, _, cx| {
                if let Some(bar) = this.menubar_scope() {
                    bar.remember(cx.entity_id(), cx);
                }
            })
            .detach();
        }
        cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                this.state.cancel_press();
                this.state.outside_return.take();
                // GPUI reports activation without an input event. A real blur
                // inherits the window's modality and opts out of focus return.
                crate::kernel::with_source(crate::kernel::source_of(None, window), || {
                    this.propose_close(ChangeReason::WindowBlur, None, None, FocusReturn::Skip, cx)
                });
            }
        })
        .detach();
        let mut rows = Vec::new();
        let mut submenus = HashMap::new();
        let panels = sections
            .iter_mut()
            .map(|section| {
                build_panel(
                    std::mem::take(&mut section.items),
                    &mut rows,
                    &mut vec![section.value.clone()],
                    &mut submenus,
                )
            })
            .collect();
        let root = sections
            .iter()
            .position(|section| !section.disabled)
            .unwrap_or(0);
        cx.on_release_in(window, |menu, window, cx| {
            // Flatten the released route so a surviving child can still walk
            // past this menu without retaining a cycle of layer callbacks.
            let origin = menu.state.origin.take();
            _ = menu
                .state
                .released_path
                .set(origin.path(&menu.focus, None, None));
            if !menu.is_open()
                || (!menu.focus.contains_focused(window, cx)
                    && !crate::focus::focus_lost(window, cx))
            {
                return;
            }
            let target = match &menu.content_props.final_focus {
                Some(crate::popups::PopupFocusTarget::None) => return,
                Some(crate::popups::PopupFocusTarget::Handle(handle)) => Some(handle.clone()),
                _ => None,
            };
            let path = origin.path(&menu.focus, target, menu.return_trigger(cx));
            window.on_next_frame(move |window, cx| {
                if crate::focus::focus_lost(window, cx)
                    && let Some(target) = path.first(window, cx, ReturnMode::Unmount)
                    && let Some(focus) = target.handle.upgrade()
                {
                    focus.focus(window, cx);
                }
            });
        })
        .detach();
        Self {
            state: Rc::new(MenuState {
                panel_target: Default::default(),
                origin: RefCell::default(),
                released_path: Rc::default(),
                entity: cx.weak_entity(),
                open: Cell::new(false),
                submenus,
                payload: RefCell::default(),
                placement: RefCell::default(),
                external: Rc::default(),
                item_keys: RefCell::default(),
                press: RefCell::default(),
                outside_return: RefCell::default(),
                geometry: Rc::default(),
                measured: RefCell::default(),
                arrows: RefCell::default(),
                trigger_id: Cell::new(rows.len() + root),
                inline_trigger: Rc::default(),
            }),
            label,
            sections,
            panels,
            rows,
            options: MenuOptions {
                wrap: true,
                ..MenuOptions::default()
            },
            button_focus,
            focus,

            last_allowed: None,
            pending_origin: OpenOrigin::default(),
            root,

            trail: Vec::new(),
            layer_group: format!("menu-panels-{}", cx.entity_id()).into(),
            child_layers: Vec::new(),
            positions: HashMap::new(),
            sheet_covers: Vec::new(),
            pointer: pointer::Pointer::default(),
            input: Cell::default(),
            pending_pointer: false,
            active: None,
            focused_popup: Some(Root),
            root_highlight: None,
            scroll: HashMap::new(),
            submenu_hover: None,
            submenu_aim: None,
            submenu_rest: None,
            opened_by_hover: false,
            search: Typeahead::default(),
            epoch: Instant::now(),
            context_area: None,
            shortcuts: HashMap::new(),
            async_action: None,
            async_select: HashMap::new(),
            pending_actions: HashMap::new(),
            pending_announcements: HashMap::new(),
            action_errors: HashMap::new(),
            next_action: 0,
            open_session: 0,
            content_session: 0,
            external_triggers: false,
            results: HashMap::new(),
            pending_close: None,
            menubar: Weak::new(),
            menubar_panel: Rc::default(),
            menubar_modal: None,
            parts: None,
            on_open_change: None,
            on_open_change_complete: None,
            exit_duration: Duration::ZERO,
            exit: None,
            child_exits: HashMap::new(),
            on_dismiss_attempt: None,
            dismissible: true,
            controlled_open: false,
            pending_focus: MenuInitialFocus::None,
            reveal_row: None,
            submenu_delay: Duration::from_millis(100),
            item_shortcuts: true,
            on_action: None,
            on_checked_change: None,
            on_value_change: None,
            presentation: crate::popups::Presentation::Popover,
            resolved_sheet: false,
            pending_presentation: None,
            content_props: Default::default(),
            content_arrow: None,
            viewport: None,
            original_options,
            radio_memory: HashMap::new(),
            trigger_props: Default::default(),
            on_payload_change: None,
            window: window.window_handle(),
        }
    }

    /// Runs a future on committed item selections. A successful action dismisses
    /// the original popup if the selected item is configured to close it.
    #[must_use]
    pub fn with_async_action<F>(mut self, action: impl Fn(&MenuSelection) -> F + 'static) -> Self
    where
        F: Future<Output = Result<(), SharedString>> + 'static,
    {
        self.async_action = Some(Box::new(move |selection| Box::pin(action(selection))));
        self
    }

    /// Runs an item's selection future before dismissal. Set the prevention flag
    /// in the callback to keep the popup open and skip the menu-wide action.
    /// The path starts with the root section value.
    #[must_use]
    pub fn with_async_item_select<F>(
        mut self,
        path: &[&str],
        select: impl Fn(&MenuSelection, &mut bool) -> F + 'static,
    ) -> Self
    where
        F: Future<Output = Result<(), SharedString>> + 'static,
    {
        self.async_select.insert(
            path.iter()
                .map(|value| SharedString::from(value.to_string()))
                .collect(),
            Box::new(move |selection, prevented| Box::pin(select(selection, prevented))),
        );
        self
    }

    /// Reports whether an item path or a single `shortcut:<value>` key is pending.
    #[must_use]
    pub fn action_pending(&self, path: &[&str]) -> bool {
        self.action_key(path)
            .is_some_and(|key| self.pending_actions.contains_key(&key))
    }

    /// Returns the panel's latest failure if it belongs to this item path or
    /// single `shortcut:<value>` key. Retrying the failed action clears it.
    #[must_use]
    pub fn action_error(&self, path: &[&str]) -> Option<&SharedString> {
        self.action_errors.get(&self.action_key(path)?)
    }

    fn wait_key(
        &self,
        scope: &[SharedString],
        key: crate::menu::MenuWaitKey<'_>,
    ) -> Option<ActionKey> {
        use crate::menu::MenuWaitKey;
        match key {
            MenuWaitKey::Path(path) => self.action_key(path),
            MenuWaitKey::Key(key) if scope.is_empty() => match key.strip_prefix("shortcut:") {
                Some(value) => Some(ActionKey::Shortcut(value.to_owned().into())),
                None => Some(ActionKey::Named(None, key.to_owned().into())),
            },
            MenuWaitKey::Key(key) => {
                let scope: Vec<_> = scope.iter().map(AsRef::as_ref).collect();
                let panel = self.action_row(&scope)?;
                Some(ActionKey::Named(Some(panel), key.to_owned().into()))
            }
        }
    }

    fn action_key(&self, path: &[&str]) -> Option<ActionKey> {
        if let [key] = path {
            return key
                .strip_prefix("shortcut:")
                .map(|value| ActionKey::Shortcut(value.to_owned().into()));
        }
        self.action_row(path).map(ActionKey::Row)
    }

    fn action_row(&self, path: &[&str]) -> Option<usize> {
        let (root, path) = path.split_first()?;
        let root = self
            .sections
            .iter()
            .position(|section| section.value.as_ref() == *root)?;
        let mut panel = &self.panels[root];
        let mut target = None;
        for value in path {
            let id = items(panel).find(|&id| self.rows[id].item.value.as_ref() == *value)?;
            target = Some(id);
            panel = &self.rows[id].children;
        }
        target
    }

    /// Returns the value of the open root panel.
    #[must_use]
    pub fn value(&self) -> Option<&SharedString> {
        self.is_open().then(|| &self.sections[self.root].value)
    }

    /// Returns the current row for navigation. Each open panel also
    /// exposes its own highlight through [`crate::menu::MenuItemState`].
    #[must_use]
    pub fn highlighted(&self) -> Option<&MenuItem> {
        self.current_row().map(|id| &self.rows[id].item)
    }

    /// Opens the section identified by value and highlights its first row.
    pub fn open(&mut self, value: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(index) = self
            .sections
            .iter()
            .position(|section| section.value.as_ref() == value)
        else {
            return false;
        };
        if !self.has_panel(index) {
            return false;
        }
        self.open_root(index, MenuInitialFocus::First, None, cx);
        let opened = self.is_open() && self.root == index;
        if opened && self.active.is_some() {
            self.focus.focus(window, cx);
        }
        opened || self.menubar_scope().is_none()
    }

    /// Registers a shortcut to toggle a section or invoke an enabled item by its value path.
    /// The first path segment is the section value. Unregister the returned ID when rebinding.
    pub fn register_shortcut(
        &mut self,
        path: &[&str],
        keys: &str,
        platform: ShortcutPlatform,
        registry: &Entity<Shortcuts>,
        mut options: ShortcutOptions,
        cx: &mut Context<Self>,
    ) -> Option<ShortcutId> {
        let (section, rest) = path.split_first()?;
        let root = self
            .sections
            .iter()
            .position(|entry| entry.value.as_ref() == *section)?;
        if !self.has_panel(root) {
            return None;
        }
        let mut panel = &self.panels[root];
        let mut trail = Vec::new();
        for &value in rest {
            let row = items(panel).find(|&id| self.rows[id].item.value.as_ref() == value)?;
            if self.rows[row].item.disabled {
                return None;
            }
            trail.push(row);
            panel = &self.rows[row].children;
        }
        let target = trail.last().copied().unwrap_or(self.rows.len() + root);
        let label = trail
            .last()
            .map_or(&self.sections[root].label, |&id| &self.rows[id].item.label);
        options.description.get_or_insert_with(|| label.to_string());
        shortcut_of(Some(keys), platform)?;
        self.shortcuts.insert(target, (keys.to_owned(), platform));
        let view = cx.weak_entity();
        let lifetime = view.clone();
        let when = options.when.take();
        options.when = Some(Rc::new(move || {
            lifetime.upgrade().is_some() && when.as_ref().is_none_or(|when| when())
        }));
        cx.notify();
        let shortcut_id = registry.update(cx, |registry, _| {
            registry.register(
                keys,
                move |event, window, cx| {
                    _ = view.update(cx, |this, cx| {
                        if trail.is_empty() {
                            this.trigger_shortcut(root, None, event, window, cx);
                        } else if let Some(&id) = trail.last()
                            && !matches!(this.rows[id].item.kind, MenuItemKind::Submenu(_))
                        {
                            if this.item_shortcuts || this.is_open() {
                                let event = this.is_open().then(|| InputEvent::Key(event.clone()));
                                this.commit(root, id, MenuSource::Keyboard, event, cx);
                            }
                        } else {
                            let request = this.inline_request(
                                None,
                                ChangeReason::Shortcut,
                                Some(InputEvent::Key(event.clone())),
                            );
                            if !this.request_root_open(
                                root,
                                MenuInitialFocus::First,
                                request,
                                Some(window),
                                cx,
                            ) || !this.is_open()
                            {
                                return;
                            }
                            this.focus.focus(window, cx);
                            this.clear_children();
                            for &id in &trail {
                                if this.resolved_sheet {
                                    this.push_submenu(id);
                                } else {
                                    this.commit_child_open(id);
                                }
                            }
                            if !this.resolved_sheet {
                                this.show_open_children(Root);
                            }
                            this.enter_panel(Child(target));
                        }
                    });
                },
                options,
            )
        });
        let registry = registry.downgrade();
        cx.on_release(move |_, cx| {
            _ = registry.update(cx, |registry, _| registry.unregister(shortcut_id));
        })
        .detach();
        Some(shortcut_id)
    }

    fn shortcut(&self, target: usize, cx: &App) -> Option<crate::shortcuts::ShortcutInfo> {
        if let Some((keys, platform)) = self.shortcuts.get(&target) {
            return shortcut_of(Some(keys), *platform);
        }
        let keys = if let Some(row) = self.rows.get(target) {
            &row.item.shortcut
        } else {
            &self.trigger_props.shortcut
        };
        shortcut_of(Some(keys.as_deref()?), ShortcutPlatform::current(cx))
    }

    /// Dismisses all open panels.
    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.close_with_reason(ChangeReason::Imperative, None, cx);
    }

    fn close_with_reason(
        &mut self,
        reason: ChangeReason,
        event: Option<InputEvent>,
        cx: &mut Context<Self>,
    ) {
        self.request_close(reason, event, cx);
    }

    pub(crate) fn request_close(
        &mut self,
        reason: ChangeReason,
        event: Option<InputEvent>,
        cx: &mut Context<Self>,
    ) -> bool {
        self.request_close_with_result(reason, event, None, cx)
    }

    pub(crate) fn request_close_with_result(
        &mut self,
        reason: ChangeReason,
        event: Option<InputEvent>,
        return_value: Option<SharedString>,
        cx: &mut Context<Self>,
    ) -> bool {
        self.propose_close(reason, event, return_value, FocusReturn::Now, cx)
    }

    fn propose_close(
        &mut self,
        reason: ChangeReason,
        event: Option<InputEvent>,
        return_value: Option<SharedString>,
        restore_focus: FocusReturn,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.is_open() {
            return false;
        }
        if !crate::popups::dismissal::allows(reason, self.dismissible, None, |reason| {
            if let Some(callback) = &self.on_dismiss_attempt {
                callback(crate::kernel::DismissAttemptDetails {
                    reason,
                    event: event.clone(),
                });
            }
        }) {
            return false;
        }
        let source = reason.source(event.as_ref().map(InputEvent::source), Default::default());
        if !self.ask_child(None, source, cx) {
            self.prune_closed_panels(cx);
            return false;
        }
        let veto = Self::open_change_veto(
            self.on_open_change.as_deref(),
            false,
            reason,
            event,
            return_value.as_ref(),
        );
        if veto || self.controlled_open {
            self.prune_closed_panels(cx);
        }
        if veto {
            self.pending_close = None;
            return false;
        }
        self.pending_close = Some(PendingClose {
            result: PopupResult {
                reason: PopupResultReason::Closed(reason.into()),
                source,
                return_value,
            },
            restore_focus,
        });
        if !self.controlled_open {
            self.close_root(cx);
        }
        true
    }

    // A controller can name EscapeKey too. Only the Menu's own back
    // and Escape handlers remember an accepted request for the next key.
    fn request_back(
        &mut self,
        id: usize,
        reason: ChangeReason,
        event: Option<InputEvent>,
        cx: &mut Context<Self>,
    ) {
        if self.close_child(id, reason, event, None, FocusReturn::Skip, cx)
            && self.child_open(id)
            && reason == ChangeReason::EscapeKey
        {
            self.node(id).escape_requested.set(true);
        }
    }

    fn back_to_parent(
        &mut self,
        id: usize,
        reason: ChangeReason,
        event: Option<InputEvent>,
        cx: &mut Context<Self>,
    ) -> bool {
        let parent = self.parent_panel(id);
        self.request_back(id, reason, event, cx);
        // Core highlights the opener even when its owner declines or delays.
        let focused = self.focus_item(parent, id, cx)
            && self.is_open()
            && self.active == Some(id)
            && self.panel_rows(parent).shows(id);
        if focused {
            self.reveal_row = Some(id);
        }
        self.search.reset();
        cx.notify();
        focused
    }

    fn focus_opener(&mut self, id: usize) {
        self.set_active(id);
        self.reveal_row = Some(id);
    }

    // When the root closes synchronously, begin_exit needs the whole
    // trail. Otherwise only children that accepted their close disappear.
    fn prune_closed_panels(&mut self, cx: &mut Context<Self>) {
        while let Some(trigger) = self.trail.iter().copied().find(|&id| !self.child_open(id)) {
            let parent = self.parent_panel(trigger);
            let leaving = self.in_branch(self.keyboard_panel(), Child(trigger));
            self.remove_branch(trigger);
            if self.resolved_sheet {
                self.show_open_children(parent);
            }
            if leaving {
                if self.panel_rows(parent).shows(trigger) {
                    self.set_active(trigger);
                } else {
                    self.active = None;
                    self.focused_popup = Some(parent);
                }
                self.search.reset();
            }
            cx.notify();
        }
    }

    fn open_change_veto(
        callback: Option<&OnMenuOpenChange>,
        open: bool,
        reason: ChangeReason,
        event: Option<InputEvent>,
        return_value: Option<&SharedString>,
    ) -> bool {
        callback.is_some_and(|callback| {
            let source = reason.source(event.as_ref().map(InputEvent::source), Default::default());
            dispatch(
                &open,
                EventDetails {
                    reason: reason.into(),
                    event,
                    source,
                },
                |open, details| {
                    callback(
                        *open,
                        &mut PopupOpenChangeDetails::new(details, return_value),
                    )
                },
            )
        })
    }

    fn refuses_submenu_close(
        &mut self,
        parent: PanelId,
        reason: ChangeReason,
        event: Option<InputEvent>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(id) = self.open_panel_child(parent) else {
            return false;
        };
        !self.close_child(id, reason, event, None, FocusReturn::Skip, cx)
    }

    fn takes_escape(&self, panel: PanelId) -> bool {
        match panel {
            Root => self.is_open(),
            Child(id) => {
                self.child_open(id)
                    && !self.node(id).escape_requested.get()
                    && match self.parent_panel(id) {
                        Root => self.is_open(),
                        Child(parent) => self.child_open(parent),
                    }
            }
        }
    }

    // Core's focused content compares newer layers with its first open
    // child's order, even after that child has declined a second Escape.
    fn focused_parent(&self, id: usize, window: &Window) -> bool {
        let parent = self.parent_panel(id);
        self.is_open()
            && self.focus.is_focused(window)
            && self.keyboard_panel() == parent
            && items(self.panel(parent)).find(|&row| self.child_open(row)) == Some(id)
    }

    fn child_escape_target(&self, id: usize, window: &Window) -> Option<PanelId> {
        if self.takes_escape(Child(id)) {
            return Some(Child(id));
        }
        let parent = self.parent_panel(id);
        (self.focused_parent(id, window) && self.takes_escape(parent)).then_some(parent)
    }

    fn escape_panel(
        &mut self,
        panel: PanelId,
        event: Option<InputEvent>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let reason = ChangeReason::EscapeKey;
        let Child(id) = panel else {
            self.close_with_reason(reason, event, cx);
            if !self.is_open() {
                self.return_after_key(window, cx);
            }
            return;
        };
        if !self.resolved_sheet && self.focused_parent(id, window) {
            // A pointer preview left focus in the parent. Its key handler
            // asks the child to close without moving focus to the opener.
            self.request_back(id, reason, event, cx);
            if !self.child_open(id) {
                self.search.reset();
                cx.notify();
            }
            return;
        }
        if self.back_to_parent(id, reason, event, cx) {
            self.focus.focus(window, cx);
        }
    }

    fn close_root(&mut self, cx: &mut Context<Self>) {
        self.state.cancel_press();
        self.submenu_aim.take();
        self.submenu_rest.take();
        if self.is_open() {
            let mode = self
                .pending_close
                .as_ref()
                .map_or(FocusReturn::Now, |close| close.restore_focus);
            // Core records a connected trigger on close even when it cannot
            // take focus. Actual restoration also checks visibility and disabling.
            if self.state.measured.borrow().contains_key(&Root) {
                let closed = ClosedMenu {
                    path: self.state.origin.borrow().path(
                        &self.focus,
                        None,
                        self.return_trigger(cx),
                    ),
                    target: OnceCell::new(),
                };
                crate::platform::mark_layer_closed(
                    self.window.window_id(),
                    crate::platform::ClosedLayer::Menu(Rc::new(closed)),
                    cx,
                );
            }
            if mode != FocusReturn::Skip {
                self.restore_focus(mode, cx);
            }
            self.state.open.set(false);
            self.begin_exit(cx);
            self.parent_closed(None, cx);
            self.positions.remove(&Root);
            if self.exit.is_none() {
                self.end_child_exits();
                self.state.measured.borrow_mut().clear();
            }
            self.root_highlight = None;
            // A controlled child can decline the close. Its rows still
            // share the exiting sheet until the root actually unmounts.
            self.active = None;
            self.focused_popup = Some(Root);
            if self.sheet_attached() {
                self.prune_closed_panels(cx);
            } else {
                self.release_children();
                self.state
                    .measured
                    .borrow_mut()
                    .retain(|&key, _| self.exiting_panel(key));
            }
            self.opened_by_hover = false;
            self.pointer.reset();
            self.finish_controller_close();
            if let Some(bar) = self.menubar_scope() {
                bar.changed(cx.entity_id(), false, cx);
            }
            self.submenu_hover = None;
            self.reveal_row = None;
            self.search.reset();
            cx.emit(MenuOpenChanged(None));
            if self.exit.is_none()
                && let Some(complete) = &self.on_open_change_complete
            {
                complete(false);
            }
            cx.notify();
        }
    }

    fn remember_origin(&mut self, origin: OpenOrigin, window: &mut Window, cx: &mut App) {
        use crate::platform::{ClosedLayer, OpenerLayer};
        let before = window
            .focused(cx)
            .filter(|focus| !self.focus.contains(focus, window));
        let layer = before
            .as_ref()
            .and_then(|focus| crate::platform::opener_layer(focus, window, cx));
        let popup = || {
            before
                .as_ref()
                .and_then(|focus| crate::popups::popup_opener(focus, window, cx))
        };
        let (inherited, has_opener) = match layer {
            Some(OpenerLayer::Menu(layer)) => (Some(Inherited::Live(layer)), true),
            Some(OpenerLayer::Other) => (popup().map(Inherited::Popup), true),
            None if let Some(targets) = popup() => (Some(Inherited::Popup(targets)), true),
            None => match crate::platform::recently_closed(window, cx) {
                Some(ClosedLayer::Menu(closed)) => {
                    let target = closed.target(window, cx);
                    let has_target = target.is_some();
                    (target.map(Inherited::Closed), has_target)
                }
                Some(ClosedLayer::Target(target)) => (
                    target.clone().map(|handle| {
                        Inherited::Closed(SavedTarget {
                            handle,
                            button: None,
                        })
                    }),
                    target.is_some(),
                ),
                None => (None, false),
            },
        };
        let prefer_before = match origin {
            OpenOrigin::Imperative => true,
            OpenOrigin::Trigger => false,
            OpenOrigin::KeyDown => {
                !has_opener
                    && before.as_ref().is_some_and(|focus| {
                        !self
                            .controller_focus(&[], cx)
                            .is_some_and(|trigger| trigger.contains(focus, window))
                    })
            }
        };
        let trigger = self.return_trigger(cx);
        let neighbours = trigger
            .as_ref()
            .map(|button| &button.handle)
            .or(before.as_ref())
            .and_then(|opener| neighbours::Neighbours::capture(opener, window, cx));
        self.state.origin.replace(ReturnOrigin {
            neighbours,
            before: before.map(|focus| focus.downgrade()),
            prefer_before,
            inherited,
        });
    }

    fn return_trigger(&self, cx: &App) -> Option<ReturnTrigger> {
        if self.external_triggers {
            return self.state.external.return_trigger();
        }
        Some(ReturnTrigger {
            handle: self.inline_trigger(cx),
            focusable: self.trigger_focusable(),
            visible: self.state.inline_trigger.bounds.get().is_some(),
            binding: None,
        })
    }

    fn restore_focus(&self, mode: FocusReturn, cx: &mut Context<Self>) {
        let setting = self.content_props.final_focus.clone();
        if let FocusReturn::OutsidePress { return_on_release } = mode {
            self.defer_outside_return(return_on_release, setting, cx);
            return;
        }
        let trigger = self.return_trigger(cx);
        let panel = self.focus.clone();
        let origin = self.state.origin.borrow().clone();
        let window = self.window;
        let state = Rc::downgrade(&self.state);
        cx.defer(move |cx| {
            if state.upgrade().is_some_and(|state| state.open.get()) {
                return;
            }
            _ = window.update(cx, |_, window, cx| {
                // Like an active document body, an unfocused window can
                // still return to the opener after the page becomes usable.
                if window.focused(cx).is_some() && !panel.contains_focused(window, cx) {
                    return;
                }
                let target = match setting {
                    Some(crate::popups::PopupFocusTarget::None) => {
                        window.blur(cx);
                        return;
                    }
                    Some(crate::popups::PopupFocusTarget::Handle(handle)) => Some(handle),
                    _ => None,
                };
                origin.restore(&panel, target, trigger, window, cx);
            });
        });
    }

    // A key can close the menu through either the popup layer or the
    // panel. Return immediately so another key in the same dispatch
    // reaches the return target before the deferred owner-close callback runs.
    fn return_after_key(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.focus.is_focused(window)
            && matches!(
                self.content_props.final_focus.as_ref(),
                None | Some(crate::popups::PopupFocusTarget::Trigger)
            )
        {
            self.state.origin.borrow().restore(
                &self.focus,
                None,
                self.return_trigger(cx),
                window,
                cx,
            );
        }
    }

    fn finish_controller_close(&mut self) {
        self.open_session = self.open_session.wrapping_add(1);
        let result = self
            .pending_close
            .take()
            .map(|close| close.result)
            .unwrap_or(PopupResult {
                reason: PopupResultReason::Closed(MenuOpenChangeReason::Imperative),
                source: crate::kernel::ChangeSource::Programmatic,
                return_value: None,
            });
        if let Some(results) = self.results.remove(&None) {
            results.finish(result);
        }
    }

    fn exiting_sheet(&self) -> bool {
        self.resolved_sheet && self.exit.is_some()
    }

    fn sheet_attached(&self) -> bool {
        self.resolved_sheet && (self.exit.is_some() || self.content_props.keep_mounted)
    }

    fn release_children(&mut self) {
        if !self.content_attached(Root) {
            self.detach_children(None);
        } else {
            for index in 0..self.trail.len() {
                let id = self.trail[index];
                if !self.exiting_panel(Child(id)) {
                    self.release_child_content(id);
                }
            }
        }
        self.trail.clear();
        self.sheet_covers.clear();
    }

    fn exiting_panel(&self, key: PanelId) -> bool {
        if self.resolved_sheet || key == Root {
            return self
                .exit
                .as_ref()
                .is_some_and(|exit| exit.panels.contains(&key));
        }
        let Child(id) = key else { unreachable!() };
        if self.is_open() && self.on_trail(key) && self.child_open(id) {
            return false;
        }
        if !self.child_open(id) && !self.child_exits.contains_key(&id) {
            return false;
        }
        let parent = self.parent_panel(id);
        self.exiting_panel(parent)
            || (self.child_exits.contains_key(&id) && self.is_open() && self.on_trail(parent))
    }

    fn begin_child_exit(&mut self, id: usize, cx: &mut Context<Self>) {
        let duration = self.rows[id].item.handlers.submenu_exit_duration;
        if self.resolved_sheet
            || duration.is_zero()
            || !self
                .state
                .measured
                .borrow()
                .get(&Child(id))
                .is_some_and(|p| p.bounds.is_some())
        {
            return;
        }
        let timer = cx.background_executor().timer(duration);
        let finish = cx.spawn(async move |menu, cx| {
            timer.await;
            _ = menu.update(cx, |menu, cx| {
                menu.child_exits.remove(&id);
                menu.child_layers.retain(|&row| row != id);
                menu.follow_held_popovers(cx);
                menu.release_child_content(id);
                menu.forget_exit_geometry(id);
                cx.notify();
            });
        });
        self.child_exits.insert(
            id,
            ChildExit {
                duration,
                _finish: finish,
            },
        );
        cx.notify();
    }

    fn forget_exit_geometry(&self, id: usize) {
        self.state
            .measured
            .borrow_mut()
            .retain(|&key, _| !self.in_branch(key, Child(id)) || self.exiting_panel(key));
        self.state
            .arrows
            .borrow_mut()
            .retain(|&key, _| !self.in_branch(key, Child(id)) || self.exiting_panel(key));
    }

    fn end_child_exits(&mut self) {
        for (id, _) in std::mem::take(&mut self.child_exits) {
            self.child_layers.retain(|&row| row != id);
            self.release_child_content(id);
        }
    }

    fn end_exit(&mut self, completion: Option<&mut Context<Self>>) {
        if let Some(exit) = self.exit.take() {
            // At completion, even a nested closing host loses its opener
            // boxes before its children unbind. Reversal keeps those boxes.
            if let Some(cx) = completion {
                self.follow_held_popovers(cx);
                self.end_child_exits();
            }
            for panel in exit.panels {
                if let Child(id) = panel {
                    self.release_child_content(id);
                }
            }
        }
    }

    fn begin_exit(&mut self, cx: &mut Context<Self>) {
        if self.exit_duration.is_zero() {
            return;
        }
        let panels = {
            let measured = self.state.measured.borrow();
            self.surfaces()
                .filter(|&panel| self.resolved_sheet || panel == Root)
                .filter(|panel| measured.get(panel).is_some_and(|p| p.bounds.is_some()))
                .collect::<Vec<_>>()
        };
        if panels.is_empty() {
            return;
        }
        let timer = cx.background_executor().timer(self.exit_duration);
        let finish = cx.spawn(async move |menu, cx| {
            timer.await;
            _ = menu.update(cx, |menu, cx| {
                menu.end_exit(Some(cx));
                if !menu.content_props.keep_mounted {
                    menu.release_children();
                }
                menu.state.measured.borrow_mut().clear();
                if let Some(complete) = &menu.on_open_change_complete {
                    complete(false);
                }
                cx.notify();
            });
        });
        self.exit = Some(MenuExit {
            panels,
            _finish: finish,
        });
    }

    fn has_panel(&self, index: usize) -> bool {
        self.sections
            .get(index)
            .is_some_and(|section| !section.disabled)
    }

    fn open_root(
        &mut self,
        index: usize,
        focus: MenuInitialFocus,
        position: Option<Point<Pixels>>,
        cx: &mut Context<Self>,
    ) {
        let reason = if position.is_some() {
            ChangeReason::TriggerPress
        } else {
            ChangeReason::Imperative
        };
        let request = self.inline_request(position, reason, None);
        self.request_root_open(index, focus, request, None, cx);
    }

    fn request_root_open(
        &mut self,
        index: usize,
        focus: MenuInitialFocus,
        request: RootOpen,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> bool {
        let RootOpen {
            placement,
            opener,
            reason,
            payload_reason,
            payload,
            event,
        } = request;
        if !self.has_panel(index) {
            return false;
        }
        let origin = match (&placement, &event) {
            (Placement::Context(_) | Placement::ContextArea, _) => OpenOrigin::Trigger,
            (_, Some(InputEvent::Key(_))) => OpenOrigin::KeyDown,
            (_, Some(_)) => OpenOrigin::Trigger,
            (_, None) => OpenOrigin::Imperative,
        };
        let pointer = matches!(placement, Placement::Context(_))
            || PanelInput::pointer_opener(event.as_ref(), reason);
        if self.is_open() {
            if index == self.root
                && (opener.is_some()
                    || matches!(placement, Placement::Context(_) | Placement::ContextArea))
            {
                // A trigger takes over the existing session even if its
                // payload is unchanged or canceled. Keep open submenus.
                self.state.placement.replace(placement);
                self.state.external.selected.replace(opener);
                self.write_payload(payload, payload_reason, event, cx);
                cx.notify();
                return true;
            }
            if self.refuses_submenu_close(Root, ChangeReason::SubmenuSwitch, event.clone(), cx) {
                return false;
            }
        } else {
            if let Some(bar) = self.menubar_scope()
                && !bar.opening(cx.entity_id(), event.clone(), cx)
            {
                return false;
            }
            self.opened_by_hover = reason == ChangeReason::TriggerHover;
            // Core records the latest request after sibling arbitration
            // but before onOpenChange, even when the owner vetoes it.
            if self.controlled_open {
                self.pending_pointer = pointer;
                self.pending_focus = focus;
                self.pending_origin = origin;
            }
            self.state.placement.replace(placement);
            let previous_opener =
                opener.map(|opener| self.state.external.selected.replace(Some(opener)));
            let previous = self.get_payload();
            self.write_payload(payload, payload_reason, event.clone(), cx);
            if Self::open_change_veto(
                self.on_open_change.as_deref(),
                true,
                reason,
                event.clone(),
                None,
            ) {
                if let Some(previous) = previous_opener {
                    self.state.external.selected.replace(previous);
                }
                // Notify the app about rollback. A second veto cannot keep
                // a payload belonging to an opening that never happened.
                if !self.write_payload(previous.clone(), payload_reason, event, cx) {
                    self.state.payload.replace(previous);
                }
                return false;
            }
        }
        let was_open = self.is_open();
        if was_open || !self.controlled_open {
            self.pending_pointer = pointer;
            self.show_root(index, focus, cx);
            if !was_open && let Some(window) = window {
                self.remember_origin(origin, window, cx);
            }
        }
        true
    }

    fn inline_request(
        &self,
        position: Option<Point<Pixels>>,
        reason: ChangeReason,
        event: Option<InputEvent>,
    ) -> RootOpen {
        let payload = match &self.context_area {
            Some(area) => area.payload.clone(),
            None if position.is_some() => None,
            None => self.trigger_props.payload.clone(),
        };
        RootOpen {
            placement: position.map_or(Placement::Trigger, Placement::Context),
            opener: None,
            reason,
            payload_reason: reason,
            payload,
            event,
        }
    }

    fn context_open(
        &mut self,
        gesture: &ContextGesture,
        position: Option<Point<Pixels>>,
        event: InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.has_panel(0) {
            return;
        }
        window.prevent_default();
        cx.stop_propagation();
        let was_open = self.is_open();
        let focus = if position.is_some() {
            MenuInitialFocus::Popup
        } else {
            MenuInitialFocus::First
        };
        let request = RootOpen {
            placement: position.map_or(Placement::ContextArea, Placement::Context),
            opener: gesture.opener.clone(),
            reason: ChangeReason::TriggerPress,
            payload_reason: ChangeReason::TriggerPress,
            payload: gesture.payload.clone(),
            event: Some(event),
        };
        if !self.request_root_open(0, focus, request, Some(window), cx) || !self.is_open() {
            return;
        }
        if was_open && position.is_none() {
            self.refocus_root(focus, window, cx);
        } else if !was_open && (focus == MenuInitialFocus::Popup || self.active.is_some()) {
            self.focus.focus(window, cx);
        }
    }

    fn refocus_root(
        &mut self,
        focus: MenuInitialFocus,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.focus_panel(Root, focus, cx) {
            self.focus.focus(window, cx);
            cx.notify();
        }
    }

    // Snapshot the opener now. A takeover before the first paint changes
    // the anchor but keeps this session's presentation. Rendering supplies
    // the live Menubar scope and the viewport for automatic sheets.
    fn prepare_presentation(&mut self) {
        use crate::popups::Presentation;
        let setting = if self.is_context_menu() || self.state.point().is_some() {
            Presentation::Popover
        } else {
            self.presentation
        };
        self.resolved_sheet = setting == Presentation::Sheet && self.menubar_scope().is_none();
        self.pending_presentation = Some(setting);
    }

    fn show_root(&mut self, index: usize, focus: MenuInitialFocus, cx: &mut Context<Self>) {
        self.submenu_hover = None;
        let was_open = self.is_open();
        let changed = !was_open || self.root != index;
        let mut reverse_popover = false;
        if !was_open {
            reverse_popover = self.root == index && !self.resolved_sheet && self.exit.is_some();
            if !self.content_attached(Root) {
                self.content_session = self.open_session;
            }
            self.state.origin.take();
            self.last_allowed.take();
            self.prepare_presentation();
            reverse_popover &= !self.resolved_sheet;
            self.end_exit(None);
        }
        if changed {
            self.positions.remove(&Root);
            if reverse_popover {
                self.state.measured.borrow_mut().remove(&Root);
                self.state.arrows.borrow_mut().remove(&Root);
            } else {
                self.end_child_exits();
                self.state.measured.borrow_mut().clear();
                self.state.arrows.borrow_mut().clear();
            }
            self.root_highlight = None;
        }
        self.root = index;
        self.pointer.reset();
        self.input
            .set(PanelInput::new(std::mem::take(&mut self.pending_pointer)));
        self.state.open.set(true);
        if !was_open {
            self.layer_group =
                format!("menu-panels-{}-{}", cx.entity_id(), self.open_session).into();
            self.attach_children(None);
            self.reset_child_escape(None);
            for &id in &self.child_layers {
                if self.child_open(id) {
                    self.node(id).restart_input();
                }
            }
        }
        if let Some(bar) = self.menubar_scope() {
            bar.changed(cx.entity_id(), true, cx);
        }
        self.clear_children();
        self.show_open_children(Root);
        self.active = None;
        self.focused_popup = Some(Root);
        self.focus_panel(Root, focus, cx);
        self.state.trigger_id.set(self.panel_anchor(Root));
        self.search.reset();
        if changed {
            cx.emit(MenuOpenChanged(Some(self.sections[index].value.clone())));
        }
        if !was_open && let Some(complete) = &self.on_open_change_complete {
            complete(true);
        }
        cx.notify();
    }

    fn on_trail(&self, key: PanelId) -> bool {
        match key {
            Root => true,
            Child(id) => self.trail.contains(&id),
        }
    }

    fn clear_children(&mut self) {
        self.trail.clear();
        self.state
            .measured
            .borrow_mut()
            .retain(|&key, _| key == Root || self.exiting_panel(key));
    }

    fn parent_panel(&self, row: usize) -> PanelId {
        self.rows[row].parent.map_or(Root, Child)
    }

    fn ancestors(&self, key: PanelId) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(
            match key {
                Root => None,
                Child(id) => Some(id),
            },
            |&id| self.rows[id].parent,
        )
    }

    fn in_branch(&self, key: PanelId, parent: PanelId) -> bool {
        parent == Root || self.ancestors(key).any(|id| Child(id) == parent)
    }

    fn remove_branch(&mut self, id: usize) {
        let removed: Vec<_> = self
            .trail
            .iter()
            .copied()
            .filter(|&row| self.in_branch(Child(row), Child(id)))
            .collect();
        self.trail.retain(|row| !removed.contains(row));
        for &row in &removed {
            self.pointer.remove(Child(row));
            if !self.exiting_panel(Child(row)) {
                self.state.measured.borrow_mut().remove(&Child(row));
                self.release_child_content(row);
            }
            if self.focused_popup == Some(Child(row)) {
                self.focused_popup = Some(self.parent_panel(id));
            }
        }
    }

    fn enter_panel(&mut self, key: PanelId) {
        let first = items(self.panel(key)).next();
        if let Some(first) = first {
            self.set_active(first);
        } else {
            self.active = None;
            self.focused_popup = Some(key);
        }
    }

    fn prepare_child(&mut self, id: usize) {
        let parent = self.parent_panel(id);
        if let Some(covered) = self.cover_sheet_sibling(parent, id) {
            self.remove_branch(covered);
        } else {
            self.remember_parent_row(id);
        }
    }

    fn push_submenu(&mut self, id: usize) {
        self.commit_child_open(id);
        let parent = self.parent_panel(id);
        if let Some(panel) = self.state.measured.borrow_mut().get_mut(&parent) {
            panel.rows = self.inline_rows(id);
        }
        if self.resolved_sheet
            && self
                .active
                .is_some_and(|row| row != id && self.parent_panel(row) == parent)
        {
            self.active = None;
            self.focused_popup = Some(parent);
        }
        self.trail.push(id);
    }

    fn panel_input(&self, key: PanelId) -> &Cell<PanelInput> {
        match key {
            Root => &self.input,
            Child(id) => &self.node(id).input,
        }
    }

    fn content_state(&self, key: PanelId) -> MenuContentState {
        let open = match key {
            Child(id) => self.child_open(id),
            Root => self.is_open(),
        };
        MenuContentState {
            modality: (open || self.exiting_panel(key)).then(|| self.panel_input(key).get().name()),
            depth: self.ancestors(key).count(),
            open,
            nested: key != Root,
            presentation: if self.resolved_sheet {
                crate::popups::Presentation::Sheet
            } else {
                crate::popups::Presentation::Popover
            },
            payload: self.get_payload(),
        }
    }

    // GPUI has no inert subtree or cancelable focus event. Focus changes
    // refresh the window. Once the frame's layer order and focus tree are
    // known, undo a move to the inert page without forcing focus into a
    // menu that opened with no focus request.
    fn shield_page_focus(&mut self, window: &mut Window, cx: &mut App) {
        use crate::platform::MenuScope;
        let scope = self.input_scope(cx);
        if matches!(scope, MenuScope::Covered | MenuScope::Unrestricted) {
            return;
        }
        let allowed = |target: &FocusHandle| {
            self.focus.contains(target, window)
                || (matches!(scope, MenuScope::PanelAndTriggers)
                    && (self
                        .controller_focus(&[], cx)
                        .is_some_and(|trigger| trigger.contains(target, window))
                        || self
                            .menubar_scope()
                            .is_some_and(|bar| bar.contains_trigger(target, window))))
        };
        let Some(target) = window.focused(cx) else {
            self.last_allowed.take();
            return;
        };
        if allowed(&target) {
            self.last_allowed = Some(target.downgrade());
        } else if let Some(previous) = self
            .last_allowed
            .as_ref()
            .and_then(gpui::WeakFocusHandle::upgrade)
            .filter(allowed)
        {
            previous.focus(window, cx);
        } else {
            window.blur(cx);
        }
    }

    fn write_payload(
        &mut self,
        payload: Option<crate::lists::Value>,
        reason: ChangeReason,
        event: Option<InputEvent>,
        cx: &mut Context<Self>,
    ) -> bool {
        Self::change_payload(
            &self.state.payload,
            self.on_payload_change.as_deref(),
            payload,
            reason,
            event,
            cx,
        )
    }

    fn change_payload(
        current: &RefCell<Option<crate::lists::Value>>,
        callback: Option<&crate::menu::OnMenuPayloadChange>,
        payload: Option<crate::lists::Value>,
        reason: ChangeReason,
        event: Option<InputEvent>,
        cx: &mut Context<Self>,
    ) -> bool {
        if same_payload(&current.borrow(), &payload) {
            return false;
        }
        if let Some(callback) = callback {
            let source = reason.source(event.as_ref().map(InputEvent::source), Default::default());
            if dispatch(
                &payload,
                EventDetails {
                    reason: reason.into(),
                    event,
                    source,
                },
                |payload, change| callback(payload.as_ref(), change),
            ) {
                return false;
            }
        }
        current.replace(payload);
        cx.notify();
        true
    }

    fn panel(&self, key: PanelId) -> &[PanelRow] {
        match key {
            Root => &self.panels[self.root],
            Child(id) => &self.rows[id].children,
        }
    }

    // The first pointer press after hover keeps the menu open. Taking
    // over from another trigger also consumes that first press.
    fn consume_hover_press(&mut self, event: Option<&InputEvent>) -> bool {
        matches!(event, Some(InputEvent::MouseDown(_))) && std::mem::take(&mut self.opened_by_hover)
    }

    fn press_root(
        &mut self,
        index: usize,
        event: Option<InputEvent>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let bar = self.menubar_scope();
        if self.sections[index].disabled || bar.as_ref().is_some_and(|bar| bar.state().disabled) {
            return;
        }
        if let Some(bar) = &bar {
            bar.stop_aim();
        }
        if self.is_open() && self.root == index {
            if self.consume_hover_press(event.as_ref()) {
                self.focus.focus(window, cx);
            } else {
                self.close_with_reason(ChangeReason::TriggerPress, event, cx);
            }
        } else if self.has_panel(index) {
            let press = TriggerPress::new(event.as_ref(), None, cx);
            let focus = trigger_focus(event.as_ref());
            let request = self.inline_request(None, ChangeReason::TriggerPress, event);
            if self.request_root_open(index, focus, request, Some(window), cx) {
                self.state.press.replace(press);
            }
            if bar.is_none() && !self.is_open() && focus == MenuInitialFocus::Popup {
                // The press handler prevents GPUI's default focus on down.
                // A rejected or owner-delayed press still focuses the button.
                self.button_focus.focus(window, cx);
            }
            if self.is_open()
                && self.root == index
                && (focus == MenuInitialFocus::Popup || self.active.is_some())
            {
                self.focus.focus(window, cx);
            }
        }
    }

    fn hover_row(
        &mut self,
        id: usize,
        event: &gpui::MouseMoveEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let parent = self.parent_panel(id);
        if !self.is_open()
            || !self.on_trail(parent)
            || !self.visible_items(parent).any(|item| item == id)
        {
            return;
        }
        let child = self.open_panel_child(parent);
        if self.resolved_sheet && child == Some(id) {
            self.submenu_aim.take();
            self.submenu_rest.take();
            return;
        }
        let axis = if self.resolved_sheet {
            MenubarOrientation::Horizontal
        } else {
            MenubarOrientation::Vertical
        };
        if child.is_some_and(|child| child != id)
            && self
                .submenu_aim
                .as_ref()
                .is_some_and(|(trigger, _)| self.parent_panel(*trigger) == parent)
            && self
                .submenu_aim
                .as_mut()
                .is_some_and(|(_, aim)| aim.contains(event.position, axis))
        {
            let event = event.clone();
            let delay = cx.background_executor().timer(Duration::from_millis(100));
            self.submenu_rest = Some((
                id,
                cx.spawn_in(window, async move |menu, cx| {
                    delay.await;
                    _ =
                        menu.update_in(cx, |menu, window, cx| {
                            menu.submenu_aim.take();
                            let still_hovered =
                                menu.state.geometry.borrow().get(&id).is_some_and(|bounds| {
                                    bounds.contains(&window.mouse_position())
                                });
                            if still_hovered {
                                menu.hover_row(id, &event, window, cx);
                            }
                        });
                }),
            ));
            return;
        }
        self.submenu_aim.take();
        self.submenu_rest.take();
        if child != Some(id)
            && self.refuses_submenu_close(
                parent,
                ChangeReason::SubmenuSwitch,
                Some(InputEvent::MouseMove(event.clone())),
                cx,
            )
        {
            return;
        }
        // A controlled child can still be open when highlight checks it again.
        if self.active != Some(id) || self.panel_highlight(self.rows[id].parent) != Some(id) {
            self.focus_item(parent, id, cx);
        }
        self.submenu_hover = None;
        let item = &self.rows[id].item;
        // A sheet drills in only on an explicit press.
        if !self.resolved_sheet && matches!(item.kind, MenuItemKind::Submenu(_)) && !item.disabled {
            let event = event.clone();
            let delay = cx.background_executor().timer(self.submenu_delay);
            self.submenu_hover = Some((
                id,
                cx.spawn_in(window, async move |view, cx| {
                    delay.await;
                    _ = view.update_in(cx, |this, _, cx| {
                        if this.is_open()
                            && this.on_trail(parent)
                            && !this.child_open(id)
                            && this.pointer.on_row(id)
                            && !this.rows[id].item.disabled
                            && this.propose_child_open(
                                id,
                                ChangeReason::TriggerHover,
                                crate::menu::MenuOpenOptions {
                                    focus: MenuInitialFocus::None,
                                    reason: Some(MenuPayloadChangeReason::TriggerHover),
                                    event: Some(InputEvent::MouseMove(event)),
                                    ..Default::default()
                                },
                                true,
                                cx,
                            )
                        {
                            if this.rows[id].controlled_open == Some(false) {
                                return;
                            }
                            this.push_submenu(id);
                            this.show_open_children(Child(id));
                            this.active = None;
                            this.focused_popup = None;
                            cx.notify();
                        }
                    });
                }),
            ));
        }
        self.search.reset();
        cx.notify();
    }

    fn leave_submenu_trigger(&mut self, id: usize, position: Point<Pixels>) {
        if self.trail.contains(&id)
            && let Some(bounds) = self
                .state
                .measured
                .borrow()
                .get(&Child(id))
                .and_then(|panel| panel.bounds)
        {
            self.submenu_aim = Some((id, Aim::new(position, bounds)));
        }
    }

    fn activate(
        &mut self,
        id: usize,
        source: MenuSource,
        event: Option<InputEvent>,
        cx: &mut Context<Self>,
    ) {
        let parent = self.parent_panel(id);
        if !self.is_open()
            || !self.on_trail(parent)
            || !self.visible_items(parent).any(|item| item == id)
            || self.rows[id].item.disabled
            || self.pending_actions.contains_key(&ActionKey::Row(id))
        {
            return;
        }
        let submenu = matches!(self.rows[id].item.kind, MenuItemKind::Submenu(_));
        let already_open = self.trail.contains(&id);
        if self.resolved_sheet && already_open {
            self.back_to_parent(id, ChangeReason::TriggerPress, event, cx);
            return;
        }
        if submenu && !already_open {
            if !self.propose_child_open(
                id,
                ChangeReason::TriggerPress,
                crate::menu::MenuOpenOptions {
                    focus: if source == MenuSource::Pointer {
                        MenuInitialFocus::None
                    } else {
                        MenuInitialFocus::First
                    },
                    event: event.clone(),
                    reason: Some(MenuPayloadChangeReason::TriggerPress),
                    ..Default::default()
                },
                source == MenuSource::Pointer,
                cx,
            ) || self.rows[id].controlled_open == Some(false)
            {
                return;
            }
        } else if (source != MenuSource::Pointer || self.resolved_sheet)
            && self.refuses_submenu_close(
                if already_open { Child(id) } else { parent },
                ChangeReason::SubmenuSwitch,
                event.clone(),
                cx,
            )
        {
            return;
        }
        self.submenu_hover = None;
        self.set_active(id);
        if submenu {
            if !already_open {
                self.prepare_child(id);
                self.push_submenu(id);
                self.show_open_children(Child(id));
            }
            if !(self.resolved_sheet && source == MenuSource::Pointer) {
                self.enter_panel(Child(id));
            }
            if self.resolved_sheet || source != MenuSource::Pointer {
                self.reveal_row = self.active;
            }
            self.search.reset();
            cx.notify();
            return;
        }

        self.commit(self.root, id, source, event, cx);
    }

    fn item_path(&self, root: usize, id: usize) -> Vec<SharedString> {
        let mut path = vec![self.rows[id].item.value.clone()];
        path.extend(
            self.ancestors(self.parent_panel(id))
                .map(|row| self.rows[row].item.value.clone()),
        );
        path.push(self.sections[root].value.clone());
        path.reverse();
        path
    }

    fn commit(
        &mut self,
        root: usize,
        id: usize,
        source: MenuSource,
        event: Option<InputEvent>,
        cx: &mut Context<Self>,
    ) {
        if self.pending_actions.contains_key(&ActionKey::Row(id)) {
            return;
        }
        self.action_errors.remove(&ActionKey::Row(id));
        let change_source = event.as_ref().map_or(
            match source {
                MenuSource::Keyboard => crate::kernel::ChangeSource::Keyboard,
                MenuSource::Pointer => crate::kernel::ChangeSource::Mouse,
                MenuSource::Accessibility => crate::kernel::ChangeSource::Virtual,
                MenuSource::Agent => crate::kernel::ChangeSource::Agent,
            },
            InputEvent::source,
        );
        let item = &self.rows[id].item;
        match &item.kind {
            MenuItemKind::Checkbox(checked) => {
                if notify_checkbox(
                    item,
                    self.on_checked_change.as_ref(),
                    !*checked,
                    EventDetails {
                        reason: MenuCheckedChangeReason::ItemPress,
                        event: event.clone(),
                        source: change_source,
                    },
                ) {
                    return;
                }
            }
            MenuItemKind::Radio {
                group,
                checked: false,
            } if notify_radio(
                item,
                self.on_value_change.as_ref(),
                group,
                &item.value,
                EventDetails {
                    reason: MenuValueChangeReason::ItemPress,
                    event: event.clone(),
                    source: change_source,
                },
            ) =>
            {
                return;
            }
            _ => {}
        }
        if item.handlers.controlled && !matches!(item.kind, MenuItemKind::Action) {
            return;
        }
        let checked = match &mut self.rows[id].item.kind {
            MenuItemKind::Checkbox(checked) => {
                *checked = !*checked;
                Some(*checked)
            }
            MenuItemKind::Radio { group, .. } => {
                let group = group.clone();
                let panel = self.rows[id]
                    .parent
                    .map_or(&self.panels[root], |parent| &self.rows[parent].children);
                let siblings = items(panel).collect::<Vec<_>>();
                self.radio_memory
                    .insert(group.clone(), self.rows[id].item.value.clone());
                for sibling in siblings {
                    if let MenuItemKind::Radio {
                        group: name,
                        checked,
                    } = &mut self.rows[sibling].item.kind
                        && *name == group
                    {
                        *checked = sibling == id;
                    }
                }
                Some(true)
            }
            _ => None,
        };
        let path = self.item_path(root, id);
        let selection = MenuSelection {
            path,
            checked,
            source,
        };
        let mut prevented = false;
        let mut futures: Vec<MenuActionFuture> = Vec::new();
        if let Some(handler) = &self.rows[id].item.handlers.select
            && let Some(task) = handler(
                &selection,
                &mut prevented,
                MenuActionDetails {
                    event: event.clone(),
                    source: change_source,
                },
            )
        {
            futures.push(Box::pin(task));
        }
        if !prevented && let Some(select) = self.async_select.get(&selection.path) {
            futures.push(select(&selection, &mut prevented));
        }
        if !prevented && let Some(action) = &self.async_action {
            futures.push(action(&selection));
        }
        if !prevented
            && matches!(&self.rows[id].item.kind, MenuItemKind::Action)
            && let Some(action) = &self.on_action
            && let Some(task) = action(
                &self.rows[id].item.value,
                MenuActionDetails {
                    event: event.clone(),
                    source: change_source,
                },
            )
        {
            futures.push(Box::pin(task));
        }
        cx.emit(selection);
        let dismiss =
            !prevented && self.rows[id].item.close_on_select && self.is_open() && self.root == root;
        if futures.is_empty() {
            if dismiss {
                self.close_with_reason(ChangeReason::ItemPress, event, cx);
            }
        } else {
            // A manually registered shortcut can invoke a row without opening
            // its submenu. In that case only the root has a session to dismiss.
            let origin = self.rows[id].parent.filter(|&id| self.child_open(id));
            let action = self.begin_action(ActionKey::Row(id), futures.len(), origin, cx);
            for future in futures {
                let action = action.clone();
                let done = dismiss.then(|| ActionDone::Dismiss(event.clone()));
                cx.spawn(async move |view, cx| {
                    let result = future.await;
                    _ = view.update(cx, |this, cx| {
                        this.finish_action(ActionKey::Row(id), action, result, done, cx)
                    });
                })
                .detach();
            }
        }
        cx.notify();
    }

    fn panel_session(&self, panel: Option<usize>) -> u64 {
        panel.map_or(self.open_session, |id| self.node(id).session())
    }

    fn begin_action(
        &mut self,
        key: ActionKey,
        remaining: usize,
        origin: Option<usize>,
        cx: &mut Context<Self>,
    ) -> Rc<PendingAction> {
        // Each panel represents a separate core Menu. Keep even a completed
        // timer until the last action settles so overlap cannot restart it.
        let panel = key.panel(&self.rows);
        self.pending_announcements.entry(panel).or_insert_with(|| {
            let delay = cx
                .background_executor()
                .timer(crate::kernel::PENDING_ANNOUNCE_DELAY);
            cx.spawn(async move |menu, cx| {
                delay.await;
                _ = menu.update(cx, |menu, cx| {
                    crate::platform::announce(
                        menu.original_options.pending_announcement.clone(),
                        crate::platform::AnnounceOptions {
                            window: Some(menu.window),
                            ..Default::default()
                        },
                        cx,
                    );
                });
            })
        });
        let id = self.next_action;
        self.next_action += 1;
        let pending = Rc::new(PendingAction {
            id,
            remaining: Cell::new(remaining),
            child: origin.map(|id| self.node(id).session.borrow().clone()),
            session: self.panel_session(origin),
            completion: RefCell::default(),
        });
        self.pending_actions.insert(key, pending.clone());
        pending
    }

    fn finish_action(
        &mut self,
        key: ActionKey,
        pending: Rc<PendingAction>,
        result: Result<(), SharedString>,
        done: Option<ActionDone>,
        cx: &mut Context<Self>,
    ) {
        // The first rejection or last success settles the whole item action.
        let remaining = pending.remaining.get();
        if remaining == 0 {
            return;
        }
        if result.is_ok() && remaining > 1 {
            pending.remaining.set(remaining - 1);
            return;
        }
        pending.remaining.set(0);
        if let Some(send) = pending.completion.take() {
            let _ = send.send(result.clone().map_err(|err| err.to_string()));
        }

        // A remounted panel has a new store, even for an identical path.
        // Only the original store can receive the pending and error updates.
        let panel = key.panel(&self.rows);
        let current_store = match &key {
            ActionKey::Row(_) => self
                .pending_actions
                .get(&key)
                .is_some_and(|current| Rc::ptr_eq(current, &pending)),
            ActionKey::Named(Some(id), _) => pending
                .child
                .as_ref()
                .is_some_and(|original| Rc::ptr_eq(original, &self.node(*id).session.borrow())),
            ActionKey::Named(None, _) | ActionKey::Shortcut(_) => true,
        };
        if current_store {
            self.pending_actions.remove(&key);
            if !self
                .pending_actions
                .keys()
                .any(|other| other.panel(&self.rows) == panel)
            {
                self.pending_announcements.remove(&panel);
            }
            cx.notify();
            if let Err(error) = result {
                self.action_errors
                    .retain(|other, _| other.panel(&self.rows) != panel);
                self.action_errors.insert(key, error);
                return;
            }
        }

        // Pending observers run before done. An actual close suppresses
        // success, but destroying a held child leaves its close count intact.
        if result.is_ok()
            && let Some(done) = done
        {
            let menu = cx.weak_entity();
            cx.defer(move |cx| {
                let Some(menu) = menu.upgrade() else { return };
                let current = pending
                    .child
                    .as_ref()
                    .map_or_else(|| menu.read(cx).open_session, |s| s.get());
                if current != pending.session {
                    return;
                }
                match done {
                    ActionDone::Callback(done) => done(cx),
                    ActionDone::Dismiss(event) => menu.update(cx, |menu, cx| {
                        menu.close_with_reason(ChangeReason::ItemPress, event, cx);
                    }),
                }
            });
        }
    }

    fn enter_from_trigger(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = InputEvent::Key(event.clone());
        let focus = trigger_focus(Some(&input));
        if self.is_open() {
            self.refocus_root(focus, window, cx);
        } else {
            let request = self.inline_request(None, ChangeReason::TriggerPress, Some(input));
            if self.request_root_open(self.root, focus, request, Some(window), cx)
                && self.active.is_some()
            {
                self.focus.focus(window, cx);
            }
        }
    }

    fn visible_items(&self, panel: PanelId) -> impl DoubleEndedIterator<Item = usize> + '_ {
        let rows = self.panel_rows(panel);
        items(self.panel(panel)).filter(move |&id| rows.shows(id))
    }

    // Keys on the popup itself resume from that panel's last highlight.
    fn current_row(&self) -> Option<usize> {
        self.active.or_else(|| {
            let panel = self.focused_popup?;
            let highlight = match panel {
                Root => self.root_highlight,
                Child(id) => self.panel_highlight(Some(id)),
            };
            highlight.filter(|&id| self.panel_rows(panel).shows(id))
        })
    }

    fn keyboard_panel(&self) -> PanelId {
        self.active
            .map(|row| self.parent_panel(row))
            .or(self.focused_popup)
            .unwrap_or_else(|| self.trail.last().copied().map_or(Root, Child))
    }

    fn key_down(
        &mut self,
        event: &KeyDownEvent,
        button: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.sections.is_empty() || (!button && !self.is_open()) {
            return;
        }
        let stroke = &event.keystroke;
        // A sheet can hide the focused row without focusing another panel.
        // Only layer dismissal remains available until focus returns.
        if !button
            && self.resolved_sheet
            && self.active.is_none()
            && self.focused_popup.is_none()
            && stroke.key != "escape"
        {
            return;
        }
        let current = self.current_row();
        let panel = self.keyboard_panel();
        let menubar = self.menubar_scope();
        // A standalone trigger handles vertical arrows even with modifiers.
        // In a menubar the bar decides which keys open a member.
        if button
            && menubar.is_none()
            && self.has_panel(self.root)
            && matches!(stroke.key.as_str(), "up" | "down")
        {
            self.enter_from_trigger(event, window, cx);
            window.prevent_default();
            cx.stop_propagation();
            return;
        }
        let modifiers = stroke.modifiers;
        if modifiers.control || modifiers.alt || modifiers.platform || modifiers.function {
            return;
        }
        self.submenu_hover = None;
        let rtl = menubar.as_ref().is_some_and(|bar| bar.rtl()) || self.options.rtl;
        let key = directional_key(&stroke.key, rtl);
        if let Some(bar) = &menubar {
            let id = cx.entity_id();
            let vertical = bar.state().orientation == MenubarOrientation::Vertical;
            let disabled = bar.state().disabled || self.sections[self.root].disabled;
            if button {
                let action = MenubarApi::trigger_key(bar, id, key, event, window, cx);
                if matches!(action, TriggerKey::Moved)
                    || (!disabled && matches!(action, TriggerKey::Open))
                {
                    if matches!(action, TriggerKey::Open) {
                        self.enter_from_trigger(event, window, cx);
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                    return;
                }
                if !matches!(key, "enter" | "space" | "tab" | "escape") {
                    return;
                }
            } else if matches!(key, "left" | "right")
                && self.trail.is_empty()
                && !(key == "right"
                    && current.is_some_and(|id| {
                        matches!(self.rows[id].item.kind, MenuItemKind::Submenu(_))
                    }))
            {
                if vertical {
                    if key == "left" {
                        self.close(cx);
                    }
                } else {
                    MenubarApi::menu_arrow(bar, id, key, event, window, cx);
                }
                window.prevent_default();
                cx.stop_propagation();
                return;
            }
        }
        if key == "tab" {
            if !button {
                // Core focuses the root trigger before asking to close, even
                // when a child or the owner refuses. GPUI has no default Tab.
                if let Some(origin) = self.controller_focus(&[], cx) {
                    origin.focus(window, cx);
                }
                self.propose_close(
                    ChangeReason::FocusOut,
                    Some(InputEvent::Key(event.clone())),
                    None,
                    FocusReturn::Skip,
                    cx,
                );
                // If a full modal remains open, the page around its
                // trigger is still inert. A normal close lifts that lock.
                if self.is_open() && self.effective_modal() == MenubarModal::Full {
                    window.prevent_default();
                    cx.stop_propagation();
                } else {
                    DialogPanels::tab_from_trigger(&self.focus, event, window, cx);
                }
            }
            return;
        }
        let mut reveal = false;
        if button && !(key == "escape" && self.is_open()) {
            if key != "enter"
                || !self.has_panel(self.root)
                || window.default_prevented()
                || stroke.modifiers.modified()
            {
                return;
            }
            if !event.is_held {
                let bounds = self
                    .state
                    .geometry
                    .borrow()
                    .get(&self.panel_anchor(Root))
                    .copied()
                    .unwrap_or_default();
                self.press_root(self.root, Some(enter_click(bounds)), window, cx);
            }
        } else {
            let opener = current.filter(|id| self.trail.contains(id));
            match key {
                "left" if panel != Root => {
                    if let Child(id) = panel {
                        self.back_to_parent(
                            id,
                            ChangeReason::EscapeKey,
                            Some(InputEvent::Key(event.clone())),
                            cx,
                        );
                    }
                }
                "escape" => {
                    let target = self
                        .child_layers
                        .iter()
                        .rev()
                        .find_map(|&id| self.child_escape_target(id, window))
                        .unwrap_or(Root);
                    self.escape_panel(target, Some(InputEvent::Key(event.clone())), window, cx);
                }
                "right" | "enter" | "space"
                    if opener.is_some()
                        || (key == "right"
                            && panel != Root
                            && current.is_none()
                            && self.focused_popup.is_none()) =>
                {
                    let child = opener.map_or(panel, Child);
                    self.focus_panel(child, MenuInitialFocus::First, cx);
                    self.search.reset();
                }
                "right"
                    if current.is_some_and(|id| {
                        matches!(self.rows[id].item.kind, MenuItemKind::Submenu(_))
                    }) =>
                {
                    if let Some(id) = current {
                        self.activate(
                            id,
                            MenuSource::Keyboard,
                            Some(InputEvent::Key(event.clone())),
                            cx,
                        );
                    }
                }
                "up" | "down" | "home" | "end" => {
                    let indices = self.visible_items(panel).collect::<Vec<_>>();
                    let next = match key {
                        "home" => indices.first().copied(),
                        "end" => indices.last().copied(),
                        _ => step(&indices, current, key == "down", self.options.wrap),
                    };
                    if let Some(next) = next {
                        reveal = self.focus_item(panel, next, cx);
                    }
                    self.search.reset();
                }
                "enter" | "space"
                    if key == "enter" || !self.search.active(self.epoch.elapsed()) =>
                {
                    if let Some(id) = current {
                        self.activate(
                            id,
                            MenuSource::Keyboard,
                            Some(InputEvent::Key(event.clone())),
                            cx,
                        );
                    }
                }
                _ => {
                    let Some(ch) = crate::printable_key(stroke) else {
                        return;
                    };
                    let ids = self.visible_items(panel).collect::<Vec<_>>();
                    let labels = ids
                        .iter()
                        .map(|&id| {
                            let item = &self.rows[id].item;
                            if matches!(item.kind, MenuItemKind::Submenu(_)) {
                                crate::text::visible_label(&item.label)
                            } else {
                                item.label.to_string()
                            }
                        })
                        .collect::<Vec<_>>();
                    let current =
                        current.and_then(|active| ids.iter().position(|&id| id == active));
                    if let Some(index) =
                        self.search
                            .search(&labels, current, ch, self.epoch.elapsed())
                    {
                        reveal = self.focus_item(panel, ids[index], cx);
                    }
                }
            }
        }
        if !button && !self.is_open() {
            self.return_after_key(window, cx);
        }
        if reveal && let Some(active) = self.active {
            if self.resolved_sheet {
                self.reveal_row = Some(active);
            } else if let Some(scroll) = self.active_scroll()
                && let Some(bounds) = self.state.geometry.borrow().get(&active)
            {
                crate::lists::reveal_scroll_row(scroll, *bounds);
            }
        }
        cx.stop_propagation();
        window.prevent_default();
        cx.notify();
    }
}

impl Menu {
    fn render_rows(
        &self,
        rows: &[PanelRow],
        key: PanelId,
        inert: bool,
        mut inline: Option<gpui::AnyElement>,
        cx: &mut Context<Self>,
    ) -> Vec<gpui::AnyElement> {
        let opener = self
            .resolved_sheet
            .then(|| self.mounted_child(key))
            .flatten();
        let visible = opener.map_or(SheetRows::All, |id| self.inline_rows(id));
        let mut groups = vec![(0, None, Vec::new())];
        for (index, row) in rows.iter().enumerate() {
            match row {
                PanelRow::GroupStart(label) => {
                    groups.push((
                        index,
                        label.as_ref().filter(|label| !label.is_empty()),
                        Vec::new(),
                    ));
                }
                PanelRow::GroupEnd => {
                    let (index, label, children) = groups.pop().expect("matching menu group start");
                    if visible.isolated() && children.is_empty() {
                        continue;
                    }
                    let (name, heading) = match label {
                        Some(label) if !visible.isolated() => {
                            let (name, heading) = self.parts.as_ref().map_or_else(
                                || (label.clone(), div().child(label.clone())),
                                |parts| (parts.group_label)(label.clone()),
                            );
                            (Some(name), Some(heading))
                        }
                        _ => (label.cloned(), None),
                    };
                    let group = div()
                        .flex()
                        .flex_col()
                        .when_some(heading, |group, heading| {
                            group.child(if inert { visual_only(heading) } else { heading })
                        })
                        .children(children);
                    let group = if inert {
                        group.into_any_element()
                    } else {
                        group
                            .id(("menu-group", index))
                            .role(Role::Group)
                            .when_some(name, |group, name| group.aria_label(name))
                            .into_any_element()
                    };
                    groups.last_mut().expect("menu group parent").2.push(group);
                }
                row => {
                    let children = &mut groups.last_mut().expect("menu row parent").2;
                    let item = match row {
                        PanelRow::Item(id) => Some(*id),
                        _ => None,
                    };
                    if item.map_or(!visible.isolated(), |id| visible.shows(id)) {
                        children.push(self.render_row(row, index, inert, cx));
                    }
                    if item.is_some() && item == opener {
                        children.extend(inline.take());
                    }
                }
            }
        }
        groups.pop().expect("menu rows").2
    }

    fn render_row(
        &self,
        entry: &PanelRow,
        index: usize,
        inert: bool,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let id = match entry {
            PanelRow::GroupStart(_) | PanelRow::GroupEnd => {
                unreachable!("groups render in render_rows")
            }
            PanelRow::Separator => {
                let el = self
                    .parts
                    .as_ref()
                    .map_or_else(div, |parts| (parts.separator)());
                return (if inert { visual_only(el) } else { el })
                    .id(("separator", index))
                    .when(!inert, |d| d.role(Role::Splitter))
                    .into_any_element();
            }
            PanelRow::Item(id) => *id,
        };
        let item = &self.rows[id].item;
        let submenu = matches!(item.kind, MenuItemKind::Submenu(_));
        let expanded = self.child_open(id);
        let active = self.active == Some(id);
        let (role, checked) = match item.kind {
            MenuItemKind::Checkbox(checked) => (Role::MenuItemCheckBox, Some(checked)),
            MenuItemKind::Radio { checked, .. } => (Role::MenuItemRadio, Some(checked)),
            _ => (Role::MenuItem, None),
        };
        let disabled = item.disabled;
        let key = ActionKey::Row(id);
        let pending = self.pending_actions.contains_key(&key);
        let error = self.action_errors.get(&key);
        let state = self.state.clone();
        let entity = cx.entity_id();
        let mut element = self.parts.as_ref().map_or_else(
            || {
                div()
                    .flex()
                    .items_center()
                    .min_w(px(160.))
                    .h(px(30.))
                    .child(item.label.clone())
            },
            |parts| {
                (parts.item)(MenuItemState {
                    item: item.clone(),
                    highlighted: self.panel_highlight(self.rows[id].parent) == Some(id),
                    expanded,
                    disabled,
                    pending,
                    error: error.cloned(),
                    checked,
                })
            },
        );
        let hidden = element.style().display == Some(gpui::Display::None);
        let exiting = inert && !self.resolved_sheet && self.exiting_panel(self.parent_panel(id));
        let opener = self.rows[id]
            .submenu
            .as_ref()
            .map(|node| node.trigger.clone());
        div()
            .on_children_prepainted(move |children, window, cx| {
                if (!inert || exiting)
                    && let Some(&bounds) = children.first()
                {
                    if !inert {
                        state.measure_release(ReleaseTarget::Item(id), bounds, window);
                    }
                    let changed = state.geometry.borrow_mut().insert(id, bounds) != Some(bounds);
                    let rendered = (!hidden).then_some(bounds);
                    let box_changed = opener
                        .as_ref()
                        .is_some_and(|opener| opener.bounds.replace(rendered) != rendered);
                    if expanded && (changed || box_changed) {
                        cx.defer(move |cx| cx.notify(entity));
                    }
                }
            })
            .child(
                (if inert { visual_only(element) } else { element })
                    .id(("menu-item", id))
                    .when(!inert, |d| {
                        let state = self.state.clone();
                        d.capture_any_mouse_up(move |event, _, _| {
                            state.hit(event, ReleaseTarget::Item(id));
                        })
                        .debug_selector(move || format!("menu-item-{id}"))
                        .role(role)
                        .aria_label(item.label.clone())
                    })
                    .when_some(self.shortcut(id, cx), |d, shortcut| {
                        d.aria_keyshortcuts(shortcut.aria_keyshortcuts)
                    })
                    .when(active, |d| d.aria_active_descendant())
                    .when(submenu, |d| d.aria_expanded(expanded))
                    .when_some(checked, |d, checked| {
                        d.aria_toggled(if checked {
                            Toggled::True
                        } else {
                            Toggled::False
                        })
                    })
                    .when(!inert && (disabled || pending || submenu), |d| {
                        d.a11y_synthetic_children(move |tree| {
                            let node = tree.parent_node();
                            if disabled || pending {
                                mark_disabled_item(node, pending);
                            }
                            if submenu {
                                node.set_has_popup(gpui::accesskit::HasPopup::Menu);
                            }
                        })
                    })
                    .when(!inert, |d| {
                        d.on_mouse_move(cx.listener(
                            move |this, event: &gpui::MouseMoveEvent, window, cx| {
                                this.pointer_move(
                                    this.parent_panel(id),
                                    Some(id),
                                    event,
                                    window,
                                    cx,
                                );
                            },
                        ))
                    })
                    .when_some(error.cloned(), |d, error| d.aria_description(error))
                    .when(!inert && !disabled && !pending, |d| {
                        let view = cx.weak_entity();
                        d.cursor_pointer()
                            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                                if !window.default_prevented() {
                                    this.press_row(id, Some(event), window, cx);
                                }
                            }))
                            .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
                                _ = view.update(cx, |this, cx| {
                                    this.press_row(id, None, window, cx);
                                });
                            })
                    }),
            )
            .into_any_element()
    }

    fn press_row(
        &mut self,
        id: usize,
        click: Option<&ClickEvent>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(self.rows[id].item.kind, MenuItemKind::Submenu(_)) {
            if self.resolved_sheet {
                self.focus.focus(window, cx);
            } else {
                // A click focuses the trigger even if the opening is vetoed.
                if click.is_some() && self.active != Some(id) {
                    self.set_active(id);
                    cx.notify();
                }
                if self.child_open(id) {
                    return;
                }
            }
        }
        if let Some(click) = click {
            let event = if self.resolved_sheet && window.last_input_was_touch() {
                InputEvent::from_click(click, crate::kernel::ChangeSource::Touch)
            } else {
                InputEvent::Click(click.clone())
            };
            self.activate(id, MenuSource::Pointer, Some(event), cx);
        } else {
            self.activate(id, MenuSource::Accessibility, None, cx);
        }
    }

    fn outside_input(event: &gpui::MouseDownEvent, window: &Window) -> InputEvent {
        // GPUI dispatches a synthetic mouse pair only after recognizing a tap.
        if window.last_input_was_touch() {
            InputEvent::Click(ClickEvent::Touch(gpui::TouchClickEvent {
                position: event.position,
                tap_count: event.click_count,
                long_press: false,
            }))
        } else {
            InputEvent::MouseDown(event.clone())
        }
    }

    fn input_scope(&self, cx: &App) -> crate::platform::MenuScope {
        crate::platform::menu_scope(&self.focus, self.window.window_id(), cx)
    }

    fn outside_pointer(
        &mut self,
        event: &gpui::MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.contains_press(event.position, event.button, cx) {
            return;
        }
        let modal = self.effective_modal();
        let input = Self::outside_input(event, window);
        // Core checks the actual target of pointerdown. An inert control
        // under the pointer is absent from that path. The active context
        // area is still focusable even though a primary press is outside.
        use crate::platform::MenuScope;
        let focusable = match self.input_scope(cx) {
            MenuScope::Covered | MenuScope::PanelOnly => false,
            MenuScope::PanelAndTriggers => self.on_active_trigger(event.position, cx),
            MenuScope::Unrestricted => {
                self.on_inline_trigger(event.position)
                    || self.state.external.contains(event.position, None)
                    || crate::parts::hits_focusable_part(event.position, window, cx)
            }
        };
        let mode = if focusable {
            FocusReturn::OutsidePress {
                return_on_release: false,
            }
        } else if window.last_input_was_touch() {
            FocusReturn::Now
        } else {
            FocusReturn::OutsidePress {
                return_on_release: true,
            }
        };
        self.propose_close(ChangeReason::OutsidePress, Some(input), None, mode, cx);
        if modal != MenubarModal::None {
            self.consume_outside(event, window, cx);
            // Child layers dismiss first. Only the root knows whether the
            // owner has accepted in time to thaw the context area.
            if modal == MenubarModal::Full && self.is_open() {
                cx.stop_propagation();
            }
        }
    }

    fn consume_outside(
        &self,
        event: &gpui::MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.prevent_default();
        // Core delivers contextmenu after pointerdown. GPUI delivers
        // both on right-down, so let the new area handle the second step.
        if event.button != MouseButton::Right
            || !self.state.external.on_enabled_context(event.position)
        {
            cx.stop_propagation();
        }
    }

    pub(crate) fn contains_panel(&self, path: &[SharedString], position: Point<Pixels>) -> bool {
        let Some(key) = self.state.measured_panel(path) else {
            return false;
        };
        let measured = self.state.measured.borrow();
        if self.resolved_sheet {
            // The inline panel can extend past the root scroll clip.
            return [Root, key].into_iter().all(|i| {
                measured[&i]
                    .bounds
                    .is_some_and(|bounds| bounds.contains(&position))
            });
        }
        let arrows = self.state.arrows.borrow();
        measured.iter().any(|(&i, panel)| {
            self.in_branch(i, key)
                && (panel
                    .bounds
                    .is_some_and(|bounds| bounds.contains(&position))
                    || arrows
                        .get(&i)
                        .is_some_and(|(_, bounds)| bounds.contains(&position)))
        })
    }

    fn on_inline_trigger(&self, position: Point<Pixels>) -> bool {
        let first = self.rows.len();
        let geometry = self.state.geometry.borrow();
        (first..first + self.sections.len())
            .filter_map(|id| geometry.get(&id))
            .any(|bounds| bounds.contains(&position))
    }

    fn is_context_menu(&self) -> bool {
        self.context_area.is_some() || self.state.external.is_context()
    }

    fn on_active_trigger(&self, position: Point<Pixels>, cx: &App) -> bool {
        self.native_trigger(&[], cx)
            .is_some_and(|trigger| trigger.bounds.contains(&position))
    }

    fn contains_press(&self, position: Point<Pixels>, button: MouseButton, cx: &App) -> bool {
        use crate::platform::MenuScope;
        match self.input_scope(cx) {
            MenuScope::Unrestricted => self.contains_pointer(position, Some(button)),
            MenuScope::Covered => false,
            MenuScope::PanelOnly => self.contains_live_panels(position),
            MenuScope::PanelAndTriggers => {
                self.contains_live_panels(position)
                    || self
                        .menubar_scope()
                        .is_some_and(|bar| bar.contains_point(position))
                    || (self.on_active_trigger(position, cx)
                        && (!self.is_context_menu() || button == MouseButton::Right))
            }
        }
    }

    fn contains_live_panels(&self, position: Point<Pixels>) -> bool {
        if self.resolved_sheet {
            return self.contains_panel(&[], position);
        }
        let arrows = self.state.arrows.borrow();
        self.state.measured.borrow().iter().any(|(&key, panel)| {
            self.on_trail(key)
                && (panel
                    .bounds
                    .is_some_and(|bounds| bounds.contains(&position))
                    || arrows
                        .get(&key)
                        .is_some_and(|(_, bounds)| bounds.contains(&position)))
        })
    }

    fn contains_pointer(&self, position: Point<Pixels>, button: Option<MouseButton>) -> bool {
        (self.is_open() && self.contains_live_panels(position))
            || self.state.external.contains(position, button)
            || self
                .menubar_scope()
                .is_some_and(|bar| bar.on_trigger(position))
            || (self.context_area.is_none() || button.is_none_or(|b| b == MouseButton::Right))
                && self.on_inline_trigger(position)
    }

    fn panel_anchor(&self, panel: PanelId) -> usize {
        match panel {
            Root => self.rows.len() + self.root,
            Child(id) => id,
        }
    }

    fn sheet_viewport(&self) -> gpui::Div {
        self.viewport
            .as_ref()
            .map_or_else(div, |viewport| (viewport.0)(self.content_state(Root)))
    }

    // Closed retained content and covered sheets still supply part state.
    // Keep them outside the live scroll, measurement and input trees.
    fn hidden_panels(&self, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let mut hidden = Vec::new();
        let Some(parts) = &self.parts else {
            return hidden;
        };
        if !self.content_attached(Root) {
            return hidden;
        }
        let mut pending = vec![Root];
        while let Some(key) = pending.pop() {
            let rows = self.panel(key);
            pending.extend(
                items(rows)
                    .rev()
                    .filter(|&id| self.child_open(id) || self.keeps_child(id))
                    .map(Child),
            );
            let shown = if self.is_open() || self.exiting_sheet() {
                self.on_trail(key) && self.panel_visible(key) || self.exiting_panel(key)
            } else {
                self.exiting_panel(key)
            };
            if shown {
                continue;
            }
            let state = self.content_state(key);
            let open = state.open;
            let mut content = (parts.content)(state)
                .id(("menu-kept-content", self.panel_anchor(key)))
                .children(self.render_rows(rows, key, true, None, cx));
            if !self.resolved_sheet
                && let Some(arrow) = &self.content_arrow
            {
                let side = self
                    .state
                    .arrows
                    .borrow()
                    .get(&key)
                    .map(|&(side, _)| side)
                    .unwrap_or_else(|| {
                        let (vertical, rtl) = self.panel_axes(key);
                        self.content_props
                            .position_options(vertical, rtl)
                            .side
                            .physical(rtl)
                    });
                content = content.child(arrow.render(open, side));
            }
            let container = if key == Root && self.resolved_sheet && self.viewport.is_some() {
                self.sheet_viewport().child(content)
            } else {
                div().child(content)
            };
            // Visibility skips paint, but GPUI still prepaints hitboxes.
            let retained = div()
                .absolute()
                .size_0()
                .overflow_hidden()
                .hidden()
                .child(container);
            hidden.push(if key == Root {
                self.state
                    .panel_target
                    .wrap(crate::popups::hidden_surface(retained.id("menu-retained")))
            } else {
                retained.into_any_element()
            });
        }
        hidden
    }

    fn exit_content(&self, key: PanelId, cx: &mut Context<Self>) -> gpui::Div {
        let content = self
            .parts
            .as_ref()
            .map_or_else(div, |parts| (parts.content)(self.content_state(key)));
        let inline = self.inline_content(key, |child| {
            self.exit_content(child, cx)
                .id(("menu-exiting-child", self.panel_anchor(child)))
        });
        visual_only(content).children(self.render_rows(self.panel(key), key, true, inline, cx))
    }

    fn exit_snapshot(&self, key: PanelId, cx: &mut Context<Self>) -> gpui::AnyElement {
        let bounds = self.state.measured.borrow()[&key]
            .bounds
            .expect("measured exit");
        let depth = self.ancestors(key).count();
        let surface = self
            .exit_content(key, cx)
            .w(bounds.size.width)
            .h(bounds.size.height)
            .overflow_hidden()
            .debug_selector(move || format!("menu-exit-{depth}"));
        if self.resolved_sheet {
            // Keep the last measured position, even partway through a swipe.
            return visual_only(self.sheet_viewport())
                .size_full()
                .child(
                    self.state.panel_target.wrap(crate::popups::hidden_surface(
                        surface
                            .id("menu-exiting-sheet")
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll[&self.panel_anchor(Root)])
                            .absolute()
                            .top(bounds.origin.y)
                            .left(bounds.origin.x),
                    )),
                )
                .into_any_element();
        }
        let content = surface
            .id(("menu-exiting-content", self.panel_anchor(key)))
            .overflow_y_scroll()
            .track_scroll(&self.scroll[&self.panel_anchor(key)]);
        let content = if key == Root {
            self.state
                .panel_target
                .wrap(crate::popups::hidden_surface(content))
        } else {
            content.into_any_element()
        };
        let mut panel = div().child(content);
        if let Some(arrow) = &self.content_arrow
            && let Some(&(side, arrow_bounds)) = self.state.arrows.borrow().get(&key)
        {
            let origin = arrow_bounds.origin - bounds.origin;
            panel = panel.child(
                div()
                    .absolute()
                    .left(origin.x)
                    .top(origin.y)
                    .w(arrow_bounds.size.width)
                    .h(arrow_bounds.size.height)
                    .child(inert_arrow(arrow, false, side)),
            );
        }
        anchored()
            .position(bounds.origin)
            .child(panel)
            .into_any_element()
    }

    fn render_exit(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        if self.exit.is_none() && self.child_exits.is_empty() {
            return None;
        }
        let animate = |surface: gpui::Stateful<gpui::Div>, key, duration| {
            surface.with_animation(key, Animation::new(duration), |panel, progress| {
                panel.opacity(1. - progress)
            })
        };
        let mut surface = div().id(("menu-exiting", cx.entity_id()));
        let mut painted = false;
        if let Some(exit) = &self.exit {
            let root = div()
                .id("menu-root-exit")
                .when(self.resolved_sheet, |d| d.size_full())
                .children(exit.panels.iter().map(|&key| self.exit_snapshot(key, cx)));
            let key = SharedString::from(format!("menu-root-exit-{}", self.open_session));
            surface = surface.child(animate(root, key, self.exit_duration));
            painted = true;
        }

        if !self.resolved_sheet {
            for id in 0..self.rows.len() {
                let key = Child(id);
                if !self.exiting_panel(key) {
                    continue;
                }
                if self.child_open(id) {
                    self.positions.entry(key).or_default();
                    self.scroll.entry(id).or_default();
                    self.state
                        .measured
                        .borrow_mut()
                        .entry(key)
                        .or_insert(MeasuredPanel {
                            owner: id,
                            bounds: None,
                            rows: SheetRows::All,
                        });
                    surface = surface.child(self.render_panel(key, None, window, cx));
                    painted = true;
                } else if let Some(exit) = self.child_exits.get(&id) {
                    let duration = exit.duration;
                    let snapshot = div()
                        .id(("child-exit", id))
                        .child(self.exit_snapshot(key, cx));
                    let animation =
                        SharedString::from(format!("menu-child-exit-{}", self.node(id).session()));
                    surface = surface.child(animate(snapshot, animation, duration));
                    painted = true;
                }
            }
        }
        if !painted {
            return None;
        }
        let surface = surface
            .when(self.resolved_sheet, |s| s.size_full())
            .role(Role::Group)
            .a11y_synthetic_children(|tree| tree.parent_node().set_hidden());
        let exit = crate::popups::ExitingPanel(surface.into_any_element());
        Some(if self.resolved_sheet {
            crate::popups::window_surface(exit)
        } else {
            deferred(exit).into_any_element()
        })
    }

    // Popovers have independent surfaces. Inline submenus share the
    // root sheet's scroll handle, dismissal layer and swipe gesture.
    fn surfaces(&self) -> impl Iterator<Item = PanelId> + '_ {
        std::iter::once(Root).chain(
            self.trail
                .iter()
                .copied()
                .map(Child)
                .take_while(|_| !self.resolved_sheet),
        )
    }

    fn active_scroll(&self) -> Option<&ScrollHandle> {
        let panel = if self.resolved_sheet {
            Root
        } else {
            self.keyboard_panel()
        };
        self.scroll.get(&self.panel_anchor(panel))
    }

    fn render_content(
        &self,
        key: PanelId,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let full = key == Root && self.effective_modal() == MenubarModal::Full;
        let menu = cx.weak_entity();
        let release = self.state.clone();
        let content = self
            .parts
            .as_ref()
            .map_or_else(div, |parts| (parts.content)(self.content_state(key)))
            .id(("menu-panel", self.panel_anchor(key)))
            .map(|panel| Self::bind_panel_input(panel, key, cx))
            .role(Role::Menu)
            .aria_label(if key == Root {
                self.content_props
                    .label
                    .clone()
                    .unwrap_or_else(|| self.sections[self.root].label.clone())
            } else {
                self.rows[self.panel_anchor(key)].item.label.clone()
            })
            .occlude()
            .capture_any_mouse_up(move |event, _, _| release.hit(event, ReleaseTarget::Panel))
            .when(full, |d| {
                d.a11y_synthetic_children(|tree| tree.parent_node().set_modal())
            })
            .when(key == Root || !self.resolved_sheet, |panel| {
                panel
                    .max_h(window.viewport_size().height - px(12.))
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll[&self.panel_anchor(key)])
            })
            .when(self.menubar_scope().is_some(), |panel| {
                panel.on_hover(cx.listener(|this, hovered: &bool, _, _| {
                    if *hovered && let Some(bar) = this.menubar_scope() {
                        bar.stop_aim();
                    }
                }))
            })
            .on_mouse_down(MouseButton::Left, {
                let sheet = self.resolved_sheet;
                move |_, window, _| {
                    // GPUI delivers a tap's synthetic down and click together.
                    // Preventing that down would cancel the sheet row's click.
                    if !sheet || !window.last_input_was_touch() {
                        window.prevent_default();
                    }
                }
            })
            .when(key == Root && self.parts.is_none(), |panel| {
                panel.on_mouse_down_out(cx.listener(Self::outside_pointer))
            })
            .when(full, |panel| {
                panel.child(
                    gpui::canvas(
                        |_, _, _| (),
                        move |_, (), window, _| {
                            window.on_mouse_event(
                                move |event: &gpui::ScrollEvent, phase, window, cx| {
                                    if phase.capture()
                                        && menu.upgrade().is_some_and(|menu| {
                                            let menu = menu.read(cx);
                                            menu.is_open()
                                                && !menu.contains_pointer(event.position, None)
                                        })
                                    {
                                        window.prevent_default();
                                        cx.stop_propagation();
                                    }
                                },
                            );
                        },
                    )
                    .absolute()
                    .size_0(),
                )
            });
        let inline = self.inline_content(key, |child| self.render_content(child, window, cx));
        content.children(self.render_rows(self.panel(key), key, false, inline, cx))
    }

    fn inline_content(
        &self,
        key: PanelId,
        render: impl FnOnce(PanelId) -> gpui::Stateful<gpui::Div>,
    ) -> Option<gpui::AnyElement> {
        self.resolved_sheet
            .then(|| self.mounted_child(key))
            .flatten()
            .filter(|&trigger| self.panel_visible(Child(trigger)))
            .map(|trigger| {
                let state = self.state.clone();
                div()
                    .on_children_prepainted(move |children, _, _| {
                        if let Some(&bounds) = children.first() {
                            state.measure_panel(Child(trigger), trigger, bounds);
                        }
                    })
                    .child(render(Child(trigger)))
                    .into_any_element()
            })
    }

    fn panel_axes(&self, key: PanelId) -> (bool, bool) {
        let bar = self.menubar_scope();
        let vertical = key != Root
            || bar
                .as_ref()
                .is_some_and(|bar| bar.state().orientation == MenubarOrientation::Vertical);
        let rtl = bar.as_ref().is_some_and(|bar| bar.rtl()) || self.options.rtl;
        (vertical, rtl)
    }

    fn panel_arrow(
        &self,
        key: PanelId,
        owner: PanelOwner,
        cx: &Context<Self>,
    ) -> Option<crate::menu::RenderPanelArrow> {
        let arrow = self.content_arrow.clone()?;
        let state = self.state.clone();
        let shell = self.is_open().then(|| {
            let release = state.clone();
            crate::popups::hidden_surface(div().id(("menu-arrow", self.panel_anchor(key))))
                .map(|el| Self::bind_panel_input(el, key, cx))
                .occlude()
                .capture_any_mouse_up(move |event, _, _| release.hit(event, ReleaseTarget::Panel))
        });
        let inert = shell.is_none();
        Some(Box::new(move |side| {
            div()
                .on_children_prepainted(move |children, window, cx| {
                    if let Some(&bounds) = children.first() {
                        if !inert {
                            // The dialog's wheel guard also needs the overhang.
                            crate::overlays::register_panel(owner, bounds, None, window, cx);
                            state.measure_release(ReleaseTarget::Panel, bounds, window);
                        }
                        state.arrows.borrow_mut().insert(key, (side, bounds));
                    }
                })
                .child(if let Some(shell) = shell {
                    shell.child(arrow.render(true, side)).into_any_element()
                } else {
                    inert_arrow(&arrow, true, side)
                })
                .into_any_element()
        }))
    }

    fn anchor_hidden(
        &mut self,
        key: PanelId,
        position: &Rc<crate::menu::MenuPosition>,
        cx: &mut Context<Self>,
    ) {
        // A deferred close belongs to this panel lifetime, even when the
        // same trigger has opened a new session.
        if !self
            .positions
            .get(&key)
            .is_some_and(|current| Rc::ptr_eq(current, position))
        {
            return;
        }
        if key == Root {
            self.propose_close(
                ChangeReason::AnchorHidden,
                None,
                None,
                FocusReturn::Skip,
                cx,
            );
        } else {
            self.close_child(
                self.panel_anchor(key),
                ChangeReason::AnchorHidden,
                None,
                None,
                FocusReturn::Skip,
                cx,
            );
        }
    }

    fn position_anchor(&self, key: PanelId) -> Option<crate::platform::PositionAnchor> {
        use crate::platform::PositionAnchor;
        match key {
            Root => self
                .state
                .anchor(Some(&self.content_props))
                .map(PositionAnchor::Explicit)
                .or_else(|| self.state.trigger_box().map(PositionAnchor::Trigger)),
            Child(id) => {
                let node = self.node(id);
                Some(
                    node.anchor
                        .borrow()
                        .clone()
                        .or_else(|| self.content_props.anchor.clone())
                        .map_or_else(
                            || PositionAnchor::Trigger(node.trigger.clone()),
                            PositionAnchor::Explicit,
                        ),
                )
            }
        }
    }

    fn follow_held_popovers(&mut self, cx: &mut Context<Self>) {
        if self.resolved_sheet {
            return;
        }
        for id in self.child_layers.clone() {
            let key = Child(id);
            if !self.child_open(id)
                || self.exiting_panel(key)
                || (self.is_open() && self.on_trail(key))
            {
                continue;
            }
            // A retained row has no layout. An exiting row is inert but
            // continues to supply a box until the exit completes.
            if !self.exiting_panel(self.parent_panel(id)) {
                self.node(id).trigger.bounds.take();
            }
            let Some(anchor) = self.position_anchor(key) else {
                continue;
            };
            let position = self.positions.entry(key).or_default().clone();
            let (_, hidden) = position.placement.borrow_mut().observe(&anchor);
            if hidden {
                self.anchor_hidden(key, &position, cx);
            }
        }
    }

    fn root_input(&self, panel: Option<gpui::AnyElement>, cx: &Context<Self>) -> gpui::AnyElement {
        let hit = cx.weak_entity();
        let contains: crate::platform::PopupContains = Rc::new(move |position, button, cx| {
            hit.upgrade().is_some_and(|menu| {
                let menu = menu.read(cx);
                // An exiting modal stops dismissal below it, without consuming
                // the press or making its former rows interactive.
                !menu.is_open() || menu.contains_press(position, button, cx)
            })
        });
        let menu = cx.weak_entity();
        // The Menubar triggers are external to the panel and keep their own
        // hitboxes. The dismissal callback consumes outside presses for a
        // modal menu without blocking movement among those triggers.
        let root = Rc::downgrade(&self.state);
        crate::platform::bind_popup_input(
            MENU_INPUT,
            panel,
            self.is_open().then(|| {
                let bar = self.menubar.clone();
                let buttons = self.external_triggers.then(|| self.state.external.clone());
                let inline = self
                    .context_area
                    .is_none()
                    .then(|| self.button_focus.clone());
                crate::platform::MenuLayer {
                    return_target: Rc::new(MenuReturn {
                        panel: self.focus.clone(),
                        owner: Rc::downgrade(&self.state),
                        inline: (!self.external_triggers)
                            .then(|| (self.inline_trigger(cx), self.trigger_focusable())),
                        released_path: self.state.released_path.clone(),
                    }),
                    panel: self.focus.clone(),
                    full: self.effective_modal() == MenubarModal::Full,
                    on_trigger: Box::new(move |target, window| {
                        if bar
                            .upgrade()
                            .is_some_and(|bar| bar.contains_trigger(target, window))
                        {
                            return true;
                        }
                        // Layer lookup has no pointer event. Context areas only
                        // count as inside on a secondary press.
                        match &buttons {
                            Some(buttons) => {
                                !buttons.is_context()
                                    && buttons
                                        .focus()
                                        .is_some_and(|trigger| trigger.contains(target, window))
                            }
                            None => inline
                                .as_ref()
                                .is_some_and(|trigger| trigger.contains(target, window)),
                        }
                    }),
                }
            }),
            Some(contains),
            move |_, _| root.upgrade().is_some_and(|state| state.open.get()),
            move |reason, event, window, cx| {
                _ = menu.update(cx, |menu, cx| {
                    let reason = crate::popups::layer_reason(reason);
                    if !menu.is_open() {
                        return;
                    }
                    if let Some(InputEvent::MouseDown(event)) = &event {
                        menu.outside_pointer(event, window, cx);
                    } else if reason == ChangeReason::EscapeKey {
                        menu.escape_panel(Root, event, window, cx);
                    } else {
                        menu.close_with_reason(reason, event, cx);
                    }
                });
            },
        )
    }

    fn render_panel(
        &self,
        key: PanelId,
        dialog: Option<&DialogPanels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        use crate::platform::PositionAnchor;
        let bounds_id = self.panel_anchor(key);
        let position = self.positions[&key].clone();
        let anchor = self.position_anchor(key);
        let bounds = anchor
            .as_ref()
            .and_then(PositionAnchor::rendered_rect)
            .or_else(|| position.placement.borrow().last_anchor())
            .unwrap_or_default();
        let state = self.state.clone();
        let owner = dialog.map_or(PanelOwner::Anchor(bounds), |d| PanelOwner::Layer(d.owner));
        let bar_panel = (key == Root).then(|| self.menubar_panel.clone());
        let inert = !self.is_open() || self.exiting_panel(key);
        let mut content = if inert {
            let depth = self.ancestors(key).count();
            self.exit_content(key, cx)
                .id(("menu-panel", bounds_id))
                .debug_selector(move || format!("menu-exit-{depth}"))
                .max_h(window.viewport_size().height - px(12.))
                .overflow_y_scroll()
                .track_scroll(&self.scroll[&bounds_id])
        } else {
            self.render_content(key, window, cx)
        };
        if inert && key == Root {
            content = crate::popups::hidden_surface(content);
        }
        let submenu_inset = (key != Root && self.content_props.align_offset.is_none()).then(|| {
            let style = content.style();
            (
                style.padding.top.unwrap_or_default(),
                style.border_widths.top.unwrap_or_default(),
            )
        });
        let content = if self.resolved_sheet {
            let menu = cx.weak_entity();
            crate::popups::bind_sheet_surface(
                content,
                format!("menu-sheet-{:?}", cx.entity_id()).into(),
                self.dismissible,
                Vec::new(),
                window,
                cx,
                move |event, _, cx| {
                    _ = menu.update(cx, |menu, cx| {
                        menu.close_with_reason(
                            ChangeReason::Swipe,
                            Some(InputEvent::TouchDrag(event.clone())),
                            cx,
                        );
                    });
                },
            )
        } else {
            content
        };
        let content = if key == Root && self.resolved_sheet {
            self.state.panel_target.wrap(content)
        } else {
            content.into_any_element()
        };
        let panel = div()
            .on_children_prepainted(move |children, window, cx| {
                if let Some(&bounds) = children.first() {
                    if !inert {
                        crate::overlays::register_panel(owner, bounds, None, window, cx);
                        state.measure_release(ReleaseTarget::Panel, bounds, window);
                    }
                    state.measure_panel(key, bounds_id, bounds);
                    if let Some(panel) = &bar_panel {
                        panel.set(Some(bounds));
                    }
                }
            })
            .child(content);
        let panel = panel.into_any_element();
        let panel = if key == Root && self.parts.is_some() {
            self.root_input(Some(panel), cx)
        } else {
            panel
        };
        // Only the measured panel belongs to the dismissal layer. The
        // rest of the sheet viewport must still count as outside.
        if self.resolved_sheet {
            return crate::popups::sheet_viewport(self.sheet_viewport(), panel);
        }
        let (vertical, rtl) = self.panel_axes(key);
        let props = &self.content_props;
        let mut options = props.position_options(vertical, rtl);
        if key != Root && props.side_offset.is_none() {
            options.side_offset = px(0.);
        }
        let menu = cx.weak_entity();
        let placed = crate::menu::PlacedMenuPanel {
            element: panel,
            anchor,
            in_dialog: dialog.is_some(),
            position: position.clone(),
            on_anchor_hidden: Rc::new(move |_, cx| {
                _ = menu.update(cx, |menu, cx| menu.anchor_hidden(key, &position, cx));
            }),
            options,
            submenu_inset,
            arrow: self.panel_arrow(key, owner, cx),
        };
        if key == Root {
            // The positioner only lays out its child during prepaint. Publish
            // the same layer and panel path during ordinary layout.
            self.state.panel_target.wrap_at(
                self.parts.is_some().then(|| MENU_INPUT.into()),
                ("menu-panel", bounds_id).into(),
                placed,
            )
        } else {
            placed.into_any_element()
        }
    }
}

fn bar_pointer(
    trigger: gpui::Stateful<gpui::Div>,
    bar: &Rc<MenubarInstance>,
    id: gpui::EntityId,
) -> gpui::Stateful<gpui::Div> {
    let bar = Rc::downgrade(bar);
    let leave = bar.clone();
    trigger
        .on_hover(move |hovered, window, _| {
            if !hovered && let Some(bar) = leave.upgrade() {
                bar.leave_trigger(id, window.mouse_position());
            }
        })
        .on_mouse_move(move |event, window, cx| {
            if let Some(bar) = bar.upgrade() {
                MenubarApi::hover(&bar, id, event, window, cx);
            }
        })
}

#[derive(Debug)]
struct MenuBarMember {
    state: Weak<MenuState>,
    disabled: bool,
    button: Option<(gpui::ElementId, Option<crate::lists::Value>)>,
}

impl Menu {
    fn bar_member(
        &self,
        focus: FocusHandle,
        name: SharedString,
        disabled: bool,
        trigger: Bounds<Pixels>,
        button: Option<(gpui::ElementId, Option<crate::lists::Value>)>,
    ) -> BarMember {
        BarMember {
            id: self.state.entity.entity_id(),
            binding_order: self.state.external.binding_order(&focus),
            api: Rc::new(MenuBarMember {
                state: Rc::downgrade(&self.state),
                disabled,
                button,
            }),
            focus,
            name,
            disabled,
            trigger,
            panel: self.menubar_panel.clone(),
        }
    }
}

impl MenubarMember for MenuBarMember {
    fn is_open(&self, _: &App) -> bool {
        self.state.upgrade().is_some_and(|state| state.open.get())
    }

    fn disabled(&self, _: &App) -> bool {
        self.disabled || self.state.upgrade().is_none()
    }

    fn open(&self, options: MenubarMemberOpen, window: &mut Window, cx: &mut App) {
        let Some(state) = self.state.upgrade() else {
            return;
        };
        let _ = state.entity.update(cx, |menu, cx| {
            let focus = match options.focus {
                MenubarMemberFocus::First => MenuInitialFocus::First,
                MenubarMemberFocus::Last => MenuInitialFocus::Last,
                MenubarMemberFocus::Popup => MenuInitialFocus::Popup,
            };
            let reason = options.reason.into();
            let request = if let Some((key, payload)) = &self.button {
                RootOpen {
                    placement: Placement::Trigger,
                    opener: Some(key.clone()),
                    payload: payload.clone(),
                    reason,
                    payload_reason: reason,
                    event: options.event,
                }
            } else {
                menu.inline_request(None, reason, options.event)
            };
            menu.request_root_open(0, focus, request, Some(window), cx);
            if menu.is_open() {
                menu.focus.focus(window, cx);
            }
        });
    }

    fn close(&self, options: MenubarMemberClose, cx: &mut App) -> bool {
        let Some(state) = self.state.upgrade() else {
            return false;
        };
        state
            .entity
            .update(cx, |menu, cx| {
                menu.propose_close(
                    options.reason.into(),
                    options.event,
                    None,
                    if options.focus {
                        FocusReturn::Now
                    } else {
                        FocusReturn::Skip
                    },
                    cx,
                )
            })
            .unwrap_or(false)
    }
}

impl Render for Menu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity_id();
        let bar = if self.context_area.is_none() {
            Scope::current().find::<MenubarInstance>()
        } else {
            None
        };
        let previous = self.menubar.upgrade();
        if let Some(previous) = previous
            && bar.as_ref().is_none_or(|bar| !Rc::ptr_eq(&previous, bar))
        {
            previous.leave(entity, cx);
        }
        self.menubar = bar.as_ref().map_or_else(Weak::new, Rc::downgrade);
        let bar_disabled = bar.as_ref().is_some_and(|bar| bar.state().disabled);
        if let Some(bar) = &bar {
            bar.register_owner(entity);
        }
        let trigger_focus = self.button_focus.clone().tab_stop(
            !self.external_triggers
                && self.context_area.is_none()
                && bar.as_ref().map_or_else(
                    || self.trigger_focusable(),
                    |bar| bar.is_stop(entity, &self.button_focus),
                ),
        );
        // A kept, initially closed sheet already has a viewport unless
        // it belongs to a Menubar. Auto waits for an open session.
        if let Some(presentation) = self.pending_presentation.take() {
            // An already-open child mounts afresh with an unretained root.
            // The outer trigger may still have focus when both first appear.
            if self.is_open()
                && !self.content_props.keep_mounted
                && let Some(&id) = self.trail.first()
                && let Some(trigger) = self.controller_focus(&[], cx)
                && trigger.is_focused(window)
            {
                self.node(id)
                    .previous
                    .replace(Some(submenu::PreviousFocus::Trigger(trigger.downgrade())));
            }
            let sheet = bar.is_none()
                && (presentation == crate::popups::Presentation::Sheet
                    || (presentation == crate::popups::Presentation::Auto
                        && self.is_open()
                        && crate::popups::matches_sheet(
                            window.viewport_size().width,
                            window.last_input_was_touch(),
                        )));
            if sheet {
                self.positions.clear();
            }
            if self.resolved_sheet != sheet {
                self.end_child_exits();
                self.resolved_sheet = sheet;
                if self.is_open() && !self.trail.is_empty() {
                    self.clear_children();
                    self.show_open_children(Root);
                }
            }
        }
        if self.is_open() || self.exiting_sheet() {
            // Keep the last measurement readable by app renderers until
            // prepaint supplies a replacement for the same panel.
            let mut measured = self.state.measured.borrow_mut();
            measured.retain(|&key, _| {
                (self.on_trail(key) && self.panel_visible(key)) || self.exiting_panel(key)
            });
            for key in std::iter::once(Root).chain(self.trail.iter().copied().map(Child)) {
                if !self.panel_visible(key) {
                    continue;
                }
                let owner = self.panel_anchor(key);
                let rows = self.panel_rows(key);
                measured
                    .entry(key)
                    .or_insert(MeasuredPanel {
                        owner,
                        bounds: None,
                        rows,
                    })
                    .rows = rows;
            }
        }
        if !self.resolved_sheet && self.child_layers.len() > self.trail.len() {
            let menu = cx.weak_entity();
            window.defer(cx, move |_, cx| {
                _ = menu.update(cx, |menu, cx| menu.follow_held_popovers(cx));
            });
        }
        if self.is_open() || self.exit.is_some() {
            self.track_keys(window, cx);
        }
        if self.is_open() && self.effective_modal() == MenubarModal::Full {
            let menu = cx.weak_entity();
            let session = self.open_session;
            window.defer(cx, move |window, cx| {
                _ = menu.update(cx, |menu, cx| {
                    if menu.is_open()
                        && menu.open_session == session
                        && menu.focus.is_rendered(window)
                    {
                        menu.shield_page_focus(window, cx);
                    }
                });
            });
        }
        let exiting = self.render_exit(window, cx);
        let shield = !self.resolved_sheet
            && self.exit.is_some()
            && self.effective_modal() != MenubarModal::None;
        let group_input = self.is_open() || shield || !self.child_layers.is_empty();
        let dialog = group_input
            .then(|| DialogPanels::current(window, cx))
            .flatten();
        let panels = if self.is_open() {
            self.state
                .arrows
                .borrow_mut()
                .retain(|&key, _| self.exiting_panel(key));
            let surfaces = self.surfaces().collect::<Vec<_>>();
            for &key in &surfaces {
                self.positions.entry(key).or_default();
                let anchor = self.panel_anchor(key);
                self.scroll.entry(anchor).or_default();
            }
            // Grouped items are not direct scroll children. Reveal the
            // measured row once the opening frame has laid it out.
            if let Some(id) = self.reveal_row.take() {
                let session = self.open_session;
                let menu = cx.weak_entity();
                window.on_next_frame(move |_, cx| {
                    _ = menu.update(cx, |menu, cx| {
                        if menu.open_session == session
                            && menu.active == Some(id)
                            && let Some(scroll) = menu.active_scroll()
                            && let Some(bounds) = menu.state.geometry.borrow().get(&id)
                        {
                            let offset = scroll.offset();
                            crate::lists::reveal_scroll_row(scroll, *bounds);
                            if offset != scroll.offset() {
                                cx.notify();
                            }
                        }
                    });
                });
            }
            surfaces
                .into_iter()
                .map(|key| self.render_panel(key, dialog.as_deref(), window, cx))
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        // The panel group owns virtual row focus, even when a dialog
        // renders it elsewhere. Only the actual button is a tab stop.
        let mut trigger = div().id("menus").children(self.hidden_panels(cx));
        if group_input {
            let group = div()
                .id(self.layer_group.clone())
                .absolute()
                .size_0()
                .when(self.is_open(), |group| {
                    group
                        .role(Role::Group)
                        .aria_label(self.label.clone())
                        .track_focus(&self.focus)
                        .on_key_down(cx.listener(|this, event, window, cx| {
                            this.key_down(event, false, window, cx);
                        }))
                        .child(self.watch_pointer(cx))
                        .children(panels)
                })
                .when(shield, |group| group.child(self.root_input(None, cx)))
                .children(self.child_inputs(cx));
            if let Some(dialog) = dialog {
                dialog.push(group);
            } else {
                // Defer the focus owner with its rows so GPUI sees their
                // accessibility ancestry in the same paint pass.
                trigger = trigger.child(deferred(group));
            }
        }
        if !self.external_triggers && self.context_area.is_none() {
            self.state
                .bind_shortcuts(None, &self.trigger_props, &trigger_focus, window, cx);
        }
        trigger
            .child(self.state.watch_press(window, cx))
            .aria_label(self.label.clone())
            .role(Role::Group)
            .flex()
            .when(self.options.orientation == Orientation::Vertical, |d| {
                d.flex_col()
            })
            .children(
                self.sections
                    .iter()
                    .enumerate()
                    .filter(|_| !self.external_triggers)
                    .map(|(index, section)| {
                        let state = self.state.clone();
                        let trigger_id = self.rows.len() + index;
                        let expanded = self.is_open() && self.root == index;
                        let disabled = section.disabled || bar_disabled;
                        let bar_button = bar.as_ref().map(Rc::downgrade);
                        let view = cx.weak_entity();
                        let mut element = self.parts.as_ref().map_or_else(
                            || div().px_3().py_2().child(section.label.clone()),
                            |parts| {
                                (parts.trigger)(MenuTriggerState {
                                    label: section.label.clone(),
                                    open: expanded,
                                    focused: self.root == index && self.inline_trigger(cx).is_focused(window),
                                    disabled,
                                })
                            },
                        );
                        let hidden = element.style().display == Some(gpui::Display::None);
                        div()
                            .on_children_prepainted(move |children, window, cx| {
                                if let Some(&bounds) = children.first() {
                                    window.with_global_id(("menu-focus-hit", index).into(), |id, window| {
                                        crate::parts::track_focus_hit(id, bounds, window, cx);
                                    });
                                    if expanded {
                                        state.measure_button(None,bounds,window);
                                    }
                                    if let Some(bar) = bar_button.as_ref().and_then(Weak::upgrade)
                                        && let Some(menu) = state.entity.upgrade()
                                    {
                                        let menu = menu.read(cx);
                                        bar.join(menu.bar_member(
                                            menu.button_focus.clone(), menu.label.clone(),
                                            menu.sections[index].disabled, bounds, None,
                                        ));
                                    }
                                    let changed = state.geometry.borrow_mut().insert(trigger_id, bounds) != Some(bounds);
                                    let rendered = (!hidden).then_some(bounds);
                                    let box_changed = trigger_id == state.trigger_id.get()
                                        && state.inline_trigger.bounds.replace(rendered) != rendered;
                                    if expanded && (changed || box_changed) {
                                        cx.defer(move |cx| cx.notify(entity));
                                    }
                                }
                            })
                            .child(
                                element
                                    .id(("menu-trigger", index))
                                    .debug_selector(move || format!("menu-trigger-{index}"))
                                    .role(if self.context_area.is_some() {
                                        Role::Group
                                    } else if bar.is_some() {
                                        Role::MenuItem
                                    } else {
                                        Role::Button
                                    })
                                    .aria_label(section.label.clone())
                                    .a11y_synthetic_children({
                                        let has_popup = self.context_area.is_none();
                                        let controls = (has_popup && self.root == index).then(|| self.state.panel_target.clone());
                                        move |tree| {
                                            menu_trigger_accessibility(tree.parent_node(), disabled, has_popup);
                                            if let Some(controls) = &controls {
                                                controls.link(tree.parent_node());
                                            }
                                        }
                                    })
                                    .aria_expanded(expanded)
                                    .when(self.root == index, |trigger| {
                                        let state = self.state.clone();
                                        trigger.capture_any_mouse_up(move |event, _, _| state.hit_trigger(event, None))
                                    })
                                    .when(self.context_area.is_none() && self.root == index, |trigger| {
                                        trigger.track_focus(&trigger_focus).on_key_down(cx.listener(
                                            |this, event, window, cx| this.key_down(event, true, window, cx)
                                        ))
                                    })
                                    .when_some(self.shortcut(trigger_id, cx), |d, shortcut| {
                                        d.aria_keyshortcuts(shortcut.aria_keyshortcuts)
                                    })
                                    .when(disabled, |d| d.aria_description("Unavailable"))
                                    .when(disabled && bar.is_none() && !self.trigger_props.focusable_when_disabled, |d| {
                                        // A GPUI handle outside the tab order still takes mouse focus.
                                        d.on_any_mouse_down(|_, window, _| window.prevent_default())
                                    })
                                    .when(!disabled && self.context_area.is_none(), |d| {
                                        d.cursor_pointer()
                                            .on_mouse_down(MouseButton::Left, cx.listener(
                                                move |this, event: &gpui::MouseDownEvent, window, cx| {
                                                    if window.default_prevented() {
                                                        return;
                                                    }
                                                    // Keep GPUI's automatic focus transfer from
                                                    // blurring a sibling that vetoes the switch.
                                                    window.prevent_default();
                                                    if !window.last_input_was_touch() {
                                                        this.press_root(index, Some(InputEvent::MouseDown(event.clone())), window, cx);
                                                    }
                                                },
                                            ))
                                            .on_click(cx.listener(
                                                move |this, event: &ClickEvent, window, cx| {
                                                    if let Some(input) = trigger_click(event, window) {
                                                        this.press_root(index, Some(input), window, cx);
                                                    }
                                                },
                                            ))
                                            .on_a11y_action(
                                                AccessibleAction::Click,
                                                move |_, window, cx| {
                                                    _ = view.update(cx, |this, cx| {
                                                        this.press_root(
                                                            index,
                                                            None,
                                                            window,
                                                            cx,
                                                        )
                                                    });
                                                },
                                            )
                                    })
                                    .when_some(bar.as_ref(), |trigger, bar| bar_pointer(trigger, bar, entity))
                                    .map(|trigger| {
                                        if let Some(area) = &self.context_area {
                                            ContextGesture {
                                                menu: cx.weak_entity(),
                                                opener: None,
                                                payload: area.payload.clone(),
                                            }.bind(trigger, &area.focus(cx), disabled, window, cx)
                                        } else {
                                            trigger.into_any_element()
                                        }
                                    }),
                            )
                    }),
            )
            .children(exiting)
    }
}

impl Control for Menu {
    fn name(&self) -> (&str, &str) {
        ("menu", &self.label)
    }

    fn inspect(&self) -> State {
        let mut state = State::default();
        state
            .properties
            .insert("open".into(), json!(self.is_open()));
        state.value = json!(self.value().map(AsRef::as_ref));
        if self.sections.iter().any(|section| !section.disabled) {
            state.actions.push("setOpen");
        }
        if self.is_open() {
            let panel = self.agent_panel();
            state.items = self
                .visible_items(panel)
                .map(|id| self.rows[id].item.label.to_string())
                .collect();
            if self
                .visible_items(panel)
                .any(|id| !self.rows[id].item.disabled)
            {
                state.actions.push("select");
            }
        }
        state
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.agent_action(action, args, false, cx)
    }

    fn apply_in(
        &mut self,
        action: &str,
        args: &[Value],
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Option<gpui::Task<Result<(), String>>>, String> {
        let action_id = self.next_action;
        self.agent_action(action, args, true, cx)?;
        let Some(pending) = self
            .pending_actions
            .values()
            .find(|pending| pending.id == action_id)
        else {
            return Ok(None);
        };
        let (send, receive) = futures_channel::oneshot::channel();
        pending.completion.replace(Some(send));
        Ok(Some(cx.spawn(async move |_, _| {
            receive
                .await
                .unwrap_or_else(|_| Err("Menu was removed".into()))
        })))
    }
}

impl Menu {
    fn agent_panel(&self) -> PanelId {
        // Prefer the focused branch when multiple popovers are open.
        let last = self.trail.last().copied().map_or(Root, Child);
        let focused = self.keyboard_panel();
        if self.in_branch(last, focused) {
            last
        } else {
            focused
        }
    }

    fn agent_action(
        &mut self,
        action: &str,
        args: &[Value],
        window_available: bool,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        match (action, args) {
            ("setOpen", [Value::Bool(false)]) => self.close(cx),
            ("setOpen", [Value::Bool(true)]) => {
                let root = std::iter::once(self.root)
                    .chain(0..self.sections.len())
                    .find(|&index| self.has_panel(index))
                    .ok_or("No enabled menu section")?;
                if !self.is_open() {
                    self.open_root(root, MenuInitialFocus::First, None, cx);
                }
            }
            ("select", [arg]) if self.is_open() => {
                let panel = self.agent_panel();
                let rows: Vec<_> = self.visible_items(panel).collect();
                let choices: Vec<_> = rows
                    .iter()
                    .map(|&id| {
                        let item = &self.rows[id].item;
                        Item {
                            label: item.label.to_string(),
                            disabled: item.disabled
                                || self.pending_actions.contains_key(&ActionKey::Row(id)),
                        }
                    })
                    .collect();
                let id = rows[item_index(&choices, arg)?];
                if !window_available
                    && !matches!(self.rows[id].item.kind, MenuItemKind::Submenu(_))
                    && (self.async_action.is_some()
                        || self
                            .async_select
                            .contains_key(&self.item_path(self.root, id)))
                {
                    return Err("Asynchronous menu actions require a window".into());
                }
                self.activate(id, MenuSource::Agent, None, cx);
            }
            _ => {
                return Err(
                    "Expected setOpen with a boolean or select with an item in an open menu".into(),
                );
            }
        }
        Ok(())
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
mod modality_tests;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
mod pending_tests;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
mod payload_tests;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
mod viewport_tests;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
mod arrow_tests;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
mod lease_tests;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
mod open_focus_tests;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
mod dialog_focus_tests;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
mod trigger_press_tests;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
mod trigger_release_tests;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
mod trigger_shortcut_tests;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
mod context_owner_tests;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
mod context_trigger_tests;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
mod external_context_tests;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
mod mixed_trigger_tests;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
mod detached_bar_tests;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
mod focus_dismissal_tests;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
mod inherited_return_tests;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
mod controller_writes_tests;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
mod submenu_controller_tests;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
mod submenu_payload_tests;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
mod submenu_wait_tests;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
mod anchor_tests;
#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
mod submenu_geometry_tests;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
mod submenu_retention_tests;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
#[path = "menus/alignment_tests.rs"]
mod alignment_tests;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
mod tests {
    use super::*;
    use gpui::{Modifiers, TestAppContext, VisualContext};

    #[gpui::test]
    async fn menu_open_waiters_share_close_result_and_honor_aborts(cx: &mut TestAppContext) {
        let controller = crate::menu::create_menu_controller();
        let (_, cx) = cx.add_window_view(|window, cx| {
            Menu::from_options(
                "File",
                crate::menu::MenuOptions {
                    controller: Some(controller.clone()),
                    items: vec![MenuItem::action("copy", "Copy").into()],
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        let (send, receive) = futures_channel::oneshot::channel();
        send.send(()).unwrap();
        let skipped = cx.update(|window, cx| {
            controller.open(
                crate::menu::MenuOpenOptions {
                    signal: Some(receive),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        assert_eq!(
            skipped.await.reason,
            PopupResultReason::Closed(MenuOpenChangeReason::Imperative)
        );
        let detached = cx.update(|window, cx| {
            crate::menu::create_menu_controller().open(Default::default(), window, cx)
        });
        assert_eq!(
            detached.await.reason,
            PopupResultReason::<MenuOpenChangeReason>::Unmount
        );
        assert!(!controller.is_open());

        let (abort, signal) = futures_channel::oneshot::channel();
        let (first, second) = cx.update(|window, cx| {
            let first = controller.open(
                crate::menu::MenuOpenOptions {
                    signal: Some(signal),
                    ..Default::default()
                },
                window,
                cx,
            );
            let second = controller.open(Default::default(), window, cx);
            assert!(controller.close(
                crate::menu::MenuCloseOptions {
                    reason: Some(MenuOpenChangeReason::ClosePress),
                    return_value: Some("done".into()),
                    ..Default::default()
                },
                cx
            ));
            (first, second)
        });
        for result in [first.await, second.await] {
            assert_eq!(
                result.reason,
                PopupResultReason::Closed(MenuOpenChangeReason::ClosePress)
            );
            assert_eq!(result.return_value.as_deref(), Some("done"));
        }
        let (send, signal) = futures_channel::oneshot::channel();
        let fresh = cx.update(|window, cx| {
            controller.open(
                crate::menu::MenuOpenOptions {
                    signal: Some(signal),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        // Task cancellation can release the receiver on the next executor turn.
        // Either way, the old signal has no authority over the new session.
        let _ = abort.send(());
        cx.run_until_parked();
        assert!(controller.is_open());
        send.send(()).unwrap();
        assert_eq!(
            fresh.await.reason,
            PopupResultReason::Closed(MenuOpenChangeReason::Imperative)
        );
        assert!(!controller.is_open());
    }

    #[gpui::test]
    fn menu_checkable_writes_call_item_before_root_and_respect_both_vetoes(
        cx: &mut TestAppContext,
    ) {
        use crate::menu::{MenuCheckboxItem, MenuCheckboxItemProps, MenuOptions};
        let logs = Rc::new(RefCell::new(Vec::new()));
        let veto = Rc::new(Cell::new(None));
        let controller = crate::menu::create_menu_controller();
        let sharing = |name| {
            let logs = logs.clone();
            let veto = veto.clone();
            Rc::new(move |_: bool, details: MenuCheckedChangeDetails<'_>| {
                assert_eq!(details.value.as_ref(), "grid");
                logs.borrow_mut().push((name, details.change.reason));
                if veto.get() == Some(name) {
                    details.change.cancel();
                }
            }) as Rc<OnMenuCheckedChange>
        };
        let (_, cx) = cx.add_window_view(|window, cx| {
            Menu::from_options(
                "File",
                MenuOptions {
                    controller: Some(controller.clone()),
                    on_checked_change: Some(sharing("root")),
                    items: vec![MenuCheckboxItem::entry(MenuCheckboxItemProps {
                        value: "grid".into(),
                        label: "Grid".into(),
                        checked: None,
                        default_checked: false,
                        disabled: false,
                        close_on_select: false,
                        on_checked_change: Some(sharing("item")),
                    })],
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        cx.update(|window, cx| {
            drop(controller.show(Default::default(), None, window, cx));
            assert!(controller.is_open());
            let menu = controller.target().unwrap().upgrade().unwrap();
            let root = menu.read(cx).sections[0].value.clone();
            let path = &[root.as_ref(), "grid"];
            for blocked_by in [Some("item"), Some("root"), None] {
                veto.set(blocked_by);
                let before = logs.borrow().len();
                assert_eq!(
                    controller.set_checkbox(path, true, cx),
                    blocked_by.is_none()
                );
                assert_eq!(
                    controller.checkbox_value(path, cx),
                    Some(blocked_by.is_none())
                );
                let heard = logs.borrow();
                assert_eq!(heard[before], ("item", MenuCheckedChangeReason::Imperative));
                if blocked_by == Some("item") {
                    assert_eq!(heard.len(), before + 1);
                } else {
                    assert_eq!(
                        heard[before + 1],
                        ("root", MenuCheckedChangeReason::Imperative)
                    );
                }
            }
            let row = menu.read(cx).action_row(path).unwrap();
            menu.update(cx, |menu, cx| {
                menu.activate(row, MenuSource::Keyboard, None, cx)
            });
            assert_eq!(controller.checkbox_value(path, cx), Some(false));
            assert!(logs.borrow().ends_with(&[
                ("item", MenuCheckedChangeReason::ItemPress),
                ("root", MenuCheckedChangeReason::ItemPress),
            ]));
        });
    }

    #[gpui::test]
    fn menu_controller_opens_toggles_and_directs_actions_without_input(cx: &mut TestAppContext) {
        let controller = crate::menu::create_menu_controller();
        let actions = Rc::new(RefCell::new(Vec::new()));
        let changes = Rc::new(RefCell::new(Vec::new()));
        let (_, cx) = cx.add_window_view(|window, cx| {
            let actions = actions.clone();
            let changes = changes.clone();
            Menu::from_options(
                "File",
                crate::menu::MenuOptions {
                    controller: Some(controller.clone()),
                    on_open_change: Some(Rc::new(move |open, _| changes.borrow_mut().push(open))),
                    on_action: Some(Rc::new(move |value, details| {
                        assert!(details.event.is_none());
                        assert_eq!(details.source, crate::kernel::ChangeSource::Programmatic);
                        actions.borrow_mut().push(value.clone());
                        None
                    })),
                    items: vec![
                        MenuItem::action("copy", "Copy").into(),
                        MenuItem::submenu(
                            "share",
                            "Share",
                            vec![MenuItem::action("move", "Move").into()],
                        )
                        .into(),
                    ],
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        cx.update(|window, cx| {
            drop(controller.show(Default::default(), None, window, cx));
            assert!(controller.is_open());
            assert!(controller.close(Default::default(), cx));
            assert!(!controller.is_open());
            assert!(controller.toggle(Default::default(), window, cx));
            assert!(controller.is_open());
            assert!(controller.toggle(Default::default(), window, cx));
            assert!(!controller.is_open());
            drop(controller.show(Default::default(), None, window, cx));
            controller.action(Some("copy".into()), None, cx);
            assert!(!controller.is_open());
            controller.action(Some("closed".into()), None, cx);
            let sub = controller.submenu(&["File", "share"], cx).unwrap();
            drop(controller.open(Default::default(), window, cx));
            drop(sub.open(Default::default(), window, cx));
            assert!(sub.hide(cx));
            sub.action(Some("move".into()), None, cx);
            assert!(!controller.is_open());
        });
        assert_eq!(
            changes.take(),
            [true, false, true, false, true, false, true, false]
        );
        assert_eq!(
            actions.borrow().as_slice(),
            [
                SharedString::from("copy"),
                SharedString::from("closed"),
                SharedString::from("move")
            ]
        );
    }

    #[gpui::test]
    fn menu_controller_returns_cancelled_and_controlled_close_outcomes(cx: &mut TestAppContext) {
        let controller = crate::menu::create_menu_controller();
        let veto = Rc::new(Cell::new(true));
        let calls = Rc::new(Cell::new(0));
        let (_, cx) = cx.add_window_view(|window, cx| {
            Menu::from_options(
                "File",
                crate::menu::MenuOptions {
                    open: Some(true),
                    dismissible: false,
                    controller: Some(controller.clone()),
                    on_open_change: Some(Rc::new({
                        let veto = veto.clone();
                        let calls = calls.clone();
                        move |open, details| {
                            assert!(!open);
                            assert_eq!(details.reason, MenuOpenChangeReason::ClosePress);
                            assert!(matches!(details.event, Some(InputEvent::Key(_))));
                            calls.set(calls.get() + 1);
                            if veto.get() {
                                details.cancel();
                            }
                        }
                    })),
                    items: vec![MenuItem::action("copy", "Copy").into()],
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        cx.update(|window, cx| {
            assert!(controller.is_open());
            assert!(!controller.close(
                crate::menu::MenuCloseOptions {
                    reason: Some(MenuOpenChangeReason::FocusOut),
                    ..Default::default()
                },
                cx
            ));
            assert_eq!(calls.get(), 0);
            let close = crate::menu::MenuChangeOptions {
                reason: Some(MenuOpenChangeReason::ClosePress),
                event: Some(InputEvent::Key(KeyDownEvent {
                    keystroke: gpui::Keystroke::parse("enter").unwrap(),
                    is_held: false,
                    prefer_character_input: false,
                })),
            };
            assert!(!controller.close(close.clone().into(), cx));
            veto.set(false);
            assert!(controller.set_open(false, close, window, cx));
            assert!(controller.is_open());
            assert_eq!(calls.get(), 2);
        });
    }

    #[gpui::test]
    fn a_missed_menu_typeahead_preserves_manual_scroll(cx: &mut TestAppContext) {
        let (menu, cx) = cx.add_window_view(|window, cx| {
            Menu::new(
                "Files",
                (0..32)
                    .map(|index| {
                        MenuItem::action(format!("file-{index}"), format!("File {index}")).into()
                    })
                    .collect(),
                window,
                cx,
            )
        });
        cx.simulate_resize(gpui::size(px(480.), px(240.)));
        cx.focus(&menu);
        cx.simulate_keystrokes("down end");
        crate::testing::settle(cx);
        menu.update(cx, |menu, cx| {
            let scroll = menu.active_scroll().unwrap();
            assert!(scroll.offset().y < px(0.));
            scroll.set_offset(point(px(0.), px(0.)));
            cx.notify();
        });
        crate::testing::settle(cx);
        cx.simulate_keystrokes("z");
        crate::testing::settle(cx);
        cx.update(|_, cx| {
            assert_eq!(menu.read(cx).active_scroll().unwrap().offset().y, px(0.));
        });
        cx.simulate_keystrokes("up");
        crate::testing::settle(cx);
        cx.update(|_, cx| {
            assert!(menu.read(cx).active_scroll().unwrap().offset().y < px(0.));
        });
    }

    #[test]
    fn menu_trigger_accessibility_preserves_popup_kind_when_disabled() {
        let mut node = gpui::accesskit::Node::new(Role::Button);
        menu_trigger_accessibility(&mut node, true, true);
        assert!(node.is_disabled());
        assert_eq!(node.has_popup(), Some(gpui::accesskit::HasPopup::Menu));
        let mut context = gpui::accesskit::Node::new(Role::Group);
        menu_trigger_accessibility(&mut context, true, false);
        assert!(context.is_disabled());
        assert_eq!(context.has_popup(), None);
    }

    #[gpui::test]
    fn menu_exposes_labels_only_on_named_mounted_groups(cx: &mut TestAppContext) {
        let (menu, cx) = cx.add_window_view(|window, cx| {
            Menu::new(
                "Files",
                vec![
                    MenuEntry::Group(
                        Some("File actions".into()),
                        vec![MenuItem::action("copy", "Copy").into()],
                    ),
                    MenuEntry::Group(None, vec![MenuItem::action("paste", "Paste").into()]),
                    crate::menu::MenuRadioGroup::entry(
                        "sort order",
                        Some("Sort choices".into()),
                        crate::menu::MenuRadioGroupProps {
                            value: None,
                            default_value: None,
                            on_value_change: None,
                        },
                        [crate::menu::MenuRadioItemProps {
                            value: "newest".into(),
                            label: "Newest".into(),
                            disabled: false,
                            close_on_select: true,
                        }],
                    ),
                ],
                window,
                cx,
            )
        });
        cx.focus(&menu);
        cx.simulate_accessibility_activation();
        cx.simulate_keystrokes("down");
        crate::testing::settle(cx);
        cx.update(|window, _| {
            let tree: serde_json::Value =
                serde_json::from_str(&window.debug_a11y_tree_json().unwrap()).unwrap();
            let group_labels: Vec<_> = tree["nodes"]
                .as_object()
                .unwrap()
                .values()
                .filter_map(|node| {
                    (node["aria"]["role"] == "Group").then_some(&node["aria"]["label"])
                })
                .collect();
            assert!(group_labels.iter().any(|label| **label == "File actions"));
            assert_eq!(
                group_labels
                    .iter()
                    .filter(|label| ***label == "Sort choices")
                    .count(),
                1,
                "{tree}"
            );
            assert!(group_labels.iter().any(|label| label.is_null()), "{tree}");
            assert!(!group_labels.iter().any(|label| **label == "sort order"));
        });
        cx.simulate_keystrokes("escape");
        crate::testing::settle(cx);
        cx.update(|window, _| {
            let tree = window.debug_a11y_tree_json().unwrap();
            assert!(!tree.contains("File actions"), "{tree}");
        });
    }

    #[gpui::test]
    fn menu_data_rows_preserve_groups_and_behavior_in_native_parts(cx: &mut TestAppContext) {
        let (menu, cx) = cx.add_window_view(|window, cx| {
            let destructive = MenuItem::from_props(crate::menu::MenuItemProps {
                value: "delete".into(),
                label: "Delete".into(),
                disabled: false,
                close_on_select: true,
                destructive: true,
                shortcut: None,
                on_select: None,
            });
            Menu::new(
                "Files",
                vec![
                    MenuEntry::Group(Some("Actions".into()), vec![destructive.into()]),
                    MenuEntry::Separator,
                    MenuItem::checkbox("hidden", "Show hidden", true).into(),
                    MenuItem::radio("sort", "name", "By name", true).into(),
                    MenuItem::submenu(
                        "move",
                        "Move to",
                        vec![MenuItem::action("home", "Home").into()],
                    )
                    .into(),
                ],
                window,
                cx,
            )
            .parts(MenuParts {
                item: Rc::new(|state| {
                    assert_eq!(
                        state.item.destructive,
                        state.item.value.as_ref() == "delete"
                    );
                    div().child(state.item.label)
                }),
                ..Default::default()
            })
        });
        cx.focus(&menu);
        cx.simulate_keystrokes("down");
        menu.read_with(cx, |menu, _| {
            assert!(
                matches!(&menu.panel(Root)[0], PanelRow::GroupStart(Some(label)) if label.as_ref() == "Actions")
            );
            assert!(matches!(&menu.panel(Root)[3], PanelRow::Separator));
            assert_eq!(menu.highlighted().unwrap().value.as_ref(), "delete");
        });
        cx.simulate_keystrokes("down");
        menu.read_with(cx, |menu, _| {
            assert_eq!(
                menu.highlighted().unwrap().kind,
                MenuItemKind::Checkbox(true)
            );
        });
        cx.simulate_keystrokes("down");
        menu.read_with(cx, |menu, _| {
            assert_eq!(
                menu.highlighted().unwrap().kind,
                MenuItemKind::Radio {
                    group: "sort".into(),
                    checked: true
                }
            );
        });
        cx.simulate_keystrokes("down right");
        menu.read_with(cx, |menu, _| {
            assert_eq!(menu.highlighted().unwrap().value.as_ref(), "home");
        });
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn context_menu_reports_the_native_opening_input(cx: &mut TestAppContext) {
        let sources = Rc::new(RefCell::new(Vec::new()));
        let (menu, cx) = cx.add_window_view(|window, cx| {
            let sources = sources.clone();
            Menu::new(
                "Context",
                vec![MenuItem::action("copy", "Copy").into()],
                window,
                cx,
            )
            .context_only()
            .on_open_change(move |open, details| {
                if open {
                    assert_eq!(details.reason, MenuOpenChangeReason::TriggerPress);
                    let position = match details.event.as_ref().unwrap() {
                        InputEvent::Key(event) => {
                            assert_eq!(event.keystroke.key, "f10");
                            assert!(event.keystroke.modifiers.shift);
                            None
                        }
                        InputEvent::MouseDown(event) => {
                            assert_eq!(event.button, MouseButton::Right);
                            Some(event.position)
                        }
                        event => panic!("unexpected context input {event:?}"),
                    };
                    sources.borrow_mut().push((details.source, position));
                }
            })
        });
        cx.focus(&menu);
        cx.simulate_keystrokes("shift-f10");
        menu.update(cx, |menu, cx| {
            assert!(menu.is_open());
            menu.close(cx);
        });
        let trigger = cx.debug_bounds("menu-trigger-0").unwrap().center();
        cx.simulate_mouse_down(trigger, MouseButton::Right, Modifiers::default());
        menu.read_with(cx, |menu, _| {
            assert!(menu.is_open());
            assert_eq!(menu.state.point(), Some(trigger));
        });
        assert_eq!(
            *sources.borrow(),
            [
                (crate::kernel::ChangeSource::Keyboard, None),
                (crate::kernel::ChangeSource::Mouse, Some(trigger))
            ]
        );
    }

    #[gpui::test]
    fn anonymous_radio_choices_stay_with_their_group_across_panel_mounts(cx: &mut TestAppContext) {
        use crate::menu::{MenuRadioGroup, MenuRadioGroupProps, MenuRadioItemProps};
        let group = |first: &'static str, second: &'static str, controlled: bool| {
            MenuRadioGroup::entry(
                "",
                None,
                MenuRadioGroupProps {
                    value: controlled.then(|| Some(first.into())),
                    default_value: Some(first.into()),
                    on_value_change: None,
                },
                [first, second].map(|value| MenuRadioItemProps {
                    value: value.into(),
                    label: value.into(),
                    disabled: false,
                    close_on_select: false,
                }),
            )
        };
        let (menu, cx) = cx.add_window_view(|window, cx| {
            Menu::new(
                "View",
                vec![
                    group("name", "date", false),
                    group("compact", "large", true),
                    group("light", "dark", false),
                ],
                window,
                cx,
            )
        });
        cx.focus(&menu);
        cx.simulate_keystrokes("down");
        menu.update(cx, |menu, cx| {
            for key in ["date", "large", "dark"] {
                assert!(menu.set_radio(&["View", key], true, cx));
            }
        });
        cx.simulate_keystrokes("escape down");
        menu.read_with(cx, |menu, _| {
            for (key, expected) in [("name", "date"), ("large", "compact"), ("light", "dark")] {
                assert_eq!(menu.radio_value(&["View", key]).as_deref(), Some(expected));
            }
        });
    }

    #[gpui::test]
    fn menu_builds_rows_on_press_and_dismisses_as_a_popup_opens(cx: &mut TestAppContext) {
        use crate::popups::{DIALOG_PRESET, PopupController, create_popup};
        let popup: PopupController = create_popup(DIALOG_PRESET, None, None);
        let (menu, cx) = cx.add_window_view(|window, cx| {
            Menu::new(
                "File",
                vec![MenuItem::action("rename", "Rename").into()],
                window,
                cx,
            )
        });
        let _subscription = menu.update_in(cx, |_, window, cx| {
            let dialog = popup.clone();
            cx.subscribe_in(
                &menu,
                window,
                move |_, _, selection: &MenuSelection, window, cx| {
                    assert_eq!(selection.path.last().unwrap().as_ref(), "rename");
                    drop(dialog.open(Default::default(), window, cx));
                },
            )
        });
        assert!(cx.debug_bounds("menu-item-0").is_none());
        let trigger = cx.debug_bounds("menu-trigger-0").unwrap().center();
        cx.simulate_click(trigger, Modifiers::default());
        crate::testing::settle(cx);
        let item = cx.debug_bounds("menu-item-0").unwrap().center();
        cx.simulate_click(item, Modifiers::default());
        menu.read_with(cx, |menu, _| {
            assert!(!menu.is_open());
            assert!(!menu.action_pending(&["File", "rename"]));
        });
        assert!(popup.is_open());
    }

    #[gpui::test]
    fn menu_key_activation_runs_one_selection_before_the_action_or_stops_at_a_veto(
        cx: &mut TestAppContext,
    ) {
        use crate::menu::MenuOptions;
        for key in ["enter", "space"] {
            let log = Rc::new(RefCell::new(Vec::new()));
            let veto = Rc::new(Cell::new(true));
            let (menu, cx) = cx.add_window_view(|window, cx| {
                let selected = log.clone();
                let actions = log.clone();
                let cancel = veto.clone();
                let mut item = MenuItem::action("copy", "Copy");
                item.handlers.select = Some(Rc::new(move |_, prevented, details| {
                    assert_eq!(details.source, crate::kernel::ChangeSource::Keyboard);
                    selected.borrow_mut().push("select");
                    *prevented = cancel.get();
                    None
                }));
                Menu::from_options(
                    "Edit",
                    MenuOptions {
                        items: vec![item.into()],
                        on_action: Some(Rc::new(move |_, _| {
                            actions.borrow_mut().push("action");
                            None
                        })),
                        ..Default::default()
                    },
                    window,
                    cx,
                )
            });
            cx.focus(&menu);
            cx.simulate_keystrokes("down");
            cx.simulate_keystrokes(key);
            menu.read_with(cx, |menu, _| assert!(menu.is_open()));
            assert_eq!(*log.borrow(), ["select"]);
            veto.set(false);
            cx.simulate_keystrokes(key);
            assert_eq!(*log.borrow(), ["select", "select", "action"]);
            menu.read_with(cx, |menu, _| assert!(!menu.is_open()));
        }
    }

    #[gpui::test]
    fn a_disabled_native_trigger_rejects_mouse_and_keyboard_activation(cx: &mut TestAppContext) {
        use crate::menu::{MenuTrigger, MenuTriggerProps};
        let (menu, cx) = cx.add_window_view(|window, cx| {
            Menu::new(
                "Edit",
                vec![MenuItem::action("copy", "Copy").into()],
                window,
                cx,
            )
            .trigger(
                MenuTrigger::new(
                    MenuTriggerProps {
                        disabled: true,
                        focusable_when_disabled: true,
                        ..Default::default()
                    },
                    |state| {
                        assert!(state.disabled);
                        div().size(px(50.)).child(state.label)
                    },
                ),
                window,
                cx,
            )
        });
        cx.focus(&menu);
        cx.simulate_keystrokes("enter down space");
        let trigger = cx.debug_bounds("menu-trigger-0").unwrap().center();
        cx.simulate_click(trigger, Modifiers::default());
        menu.read_with(cx, |menu, _| assert!(!menu.is_open()));
    }

    #[gpui::test]
    fn radio_groups_keep_independent_choices_when_the_panel_reopens(cx: &mut TestAppContext) {
        let (menu, cx) = cx.add_window_view(|window, cx| {
            Menu::new(
                "View",
                vec![
                    MenuItem::radio("sort", "name", "Name", true).into(),
                    MenuItem::radio("sort", "date", "Date", false).into(),
                    MenuItem::radio("density", "compact", "Compact", true).into(),
                    MenuItem::radio("density", "comfortable", "Comfortable", false).into(),
                ],
                window,
                cx,
            )
        });
        cx.focus(&menu);
        cx.simulate_keystrokes("down down enter escape down");
        menu.read_with(cx, |menu, _| {
            assert!(menu.is_open());
            assert_eq!(menu.radio_value(&["View", "name"]).as_deref(), Some("date"));
            assert_eq!(
                menu.radio_value(&["View", "comfortable"]).as_deref(),
                Some("compact")
            );
        });
    }

    #[gpui::test]
    fn disabled_submenu_trigger_cannot_open_its_panel(cx: &mut TestAppContext) {
        let (menu, cx) = cx.add_window_view(|window, cx| {
            Menu::new(
                "File",
                vec![
                    MenuItem::sub_trigger(
                        "disabled",
                        "Disabled",
                        vec![MenuItem::action("copy", "Copy").into()],
                        crate::menu::MenuSubTriggerProps { disabled: true },
                    )
                    .into(),
                    MenuItem::submenu(
                        "enabled",
                        "Enabled",
                        vec![MenuItem::action("move", "Move").into()],
                    )
                    .into(),
                ],
                window,
                cx,
            )
        });
        cx.focus(&menu);
        cx.simulate_keystrokes("down right enter");
        menu.read_with(cx, |menu, _| {
            assert!(menu.is_open() && menu.trail.is_empty());
            assert!(menu.highlighted().unwrap().disabled);
        });
        cx.simulate_keystrokes("down right");
        menu.read_with(cx, |menu, _| {
            assert_eq!(menu.trail.len(), 1);
            assert_eq!(menu.highlighted().unwrap().value.as_ref(), "move");
        });
    }

    #[gpui::test]
    fn submenu_veto_keeps_the_panel_open_during_switch_and_parent_close(cx: &mut TestAppContext) {
        let changes = Rc::new(RefCell::new(Vec::new()));
        let (menu, cx) = cx.add_window_view(|window, cx| {
            let changes = changes.clone();
            let share = MenuItem::submenu(
                "share",
                "Share",
                vec![MenuItem::action("email", "Email").into()],
            )
            .on_submenu_open_change(move |open, details| {
                changes.borrow_mut().push((open, details.reason));
                if matches!(
                    details.reason,
                    MenuOpenChangeReason::SubmenuSwitch | MenuOpenChangeReason::ParentClose
                ) {
                    details.cancel();
                }
            });
            Menu::new(
                "File",
                vec![
                    share.into(),
                    MenuItem::submenu(
                        "export",
                        "Export",
                        vec![MenuItem::action("pdf", "PDF").into()],
                    )
                    .into(),
                    MenuItem::action("copy", "Copy").into(),
                ],
                window,
                cx,
            )
        });
        cx.focus(&menu);
        cx.simulate_keystrokes("down right");
        menu.update_in(cx, |menu, window, cx| {
            let share = menu.action_row(&["File", "share"]).unwrap();
            let export = menu.action_row(&["File", "export"]).unwrap();
            let copy = menu.action_row(&["File", "copy"]).unwrap();
            let active = menu.active;
            menu.hover_row(copy, &gpui::MouseMoveEvent::default(), window, cx);
            assert_eq!(menu.active, active);
            menu.activate(export, MenuSource::Pointer, None, cx);
            assert_eq!(menu.trail, [share]);
            assert_eq!(menu.active, active);
            menu.close(cx);
            assert!(menu.is_open());
            assert_eq!(menu.trail, [share]);
        });
        assert_eq!(
            *changes.borrow(),
            [
                (true, MenuOpenChangeReason::TriggerPress),
                (false, MenuOpenChangeReason::SubmenuSwitch),
                (false, MenuOpenChangeReason::SubmenuSwitch),
                (false, MenuOpenChangeReason::ParentClose),
            ]
        );
        cx.simulate_keystrokes("escape");
        menu.read_with(cx, |menu, _| {
            assert!(menu.is_open() && menu.trail.is_empty());
            assert_eq!(menu.highlighted().unwrap().value.as_ref(), "share");
        });
    }

    #[gpui::test]
    fn controlled_submenu_gets_one_escape_per_opening_before_its_parent(cx: &mut TestAppContext) {
        let requests = Rc::new(Cell::new(0));
        let (menu, cx) = cx.add_window_view(|window, cx| {
            let count = requests.clone();
            Menu::new(
                "More",
                vec![
                    MenuItem::submenu("open", "Open in", vec![MenuItem::action("a", "A").into()])
                        .on_submenu_open_change(move |open, details| {
                            if !open && details.reason == MenuOpenChangeReason::EscapeKey {
                                count.set(count.get() + 1);
                            }
                        })
                        .into(),
                ],
                window,
                cx,
            )
        });
        menu.update(cx, |menu, cx| {
            assert!(menu.set_controlled_submenu_open(&["More", "open"], true, cx))
        });
        cx.focus(&menu);
        for attempt in 1..=3 {
            cx.simulate_keystrokes("down");
            if attempt == 2 {
                cx.simulate_keystrokes("down");
            }
            cx.simulate_keystrokes("escape");
            assert_eq!(requests.get(), attempt);
            menu.read_with(cx, |menu, _| {
                assert!(menu.is_open() && menu.trail.len() == 1)
            });
            if attempt == 3 {
                cx.simulate_keystrokes("down");
            }
            cx.simulate_keystrokes("escape");
            menu.read_with(cx, |menu, _| assert!(!menu.is_open()));
        }
    }

    #[gpui::test]
    fn escape_retries_a_vetoed_submenu_before_dismissing_the_root(cx: &mut TestAppContext) {
        let veto = Rc::new(Cell::new(true));
        let attempts = Rc::new(Cell::new(0));
        let (menu, cx) = cx.add_window_view(|window, cx| {
            let veto = veto.clone();
            let attempts = attempts.clone();
            Menu::new(
                "More",
                vec![
                    MenuItem::submenu(
                        "open-in",
                        "Open in",
                        vec![MenuItem::action("editor", "Editor").into()],
                    )
                    .on_submenu_open_change(move |open, details| {
                        if !open && details.reason == MenuOpenChangeReason::EscapeKey {
                            attempts.set(attempts.get() + 1);
                            if veto.get() {
                                details.cancel();
                            }
                        }
                    })
                    .into(),
                ],
                window,
                cx,
            )
        });
        cx.focus(&menu);
        cx.simulate_keystrokes("down right escape escape");
        menu.read_with(cx, |menu, _| {
            assert!(menu.is_open() && menu.trail.len() == 1)
        });
        assert_eq!(attempts.get(), 2);
        veto.set(false);
        cx.simulate_keystrokes("escape");
        menu.read_with(cx, |menu, _| {
            assert!(menu.is_open() && menu.trail.is_empty())
        });
        cx.simulate_keystrokes("escape");
        menu.read_with(cx, |menu, _| assert!(!menu.is_open()));
        assert_eq!(attempts.get(), 3);
    }

    #[gpui::test]
    fn closing_a_nested_panel_keeps_focus_on_the_native_trigger(cx: &mut TestAppContext) {
        let (menu, cx) = cx.add_window_view(|window, cx| {
            Menu::new(
                "File",
                vec![
                    MenuItem::submenu(
                        "share",
                        "Share",
                        vec![MenuItem::action("copy", "Copy").into()],
                    )
                    .into(),
                ],
                window,
                cx,
            )
        });
        cx.focus(&menu);
        for activate in [false, true] {
            cx.simulate_keystrokes("down right");
            menu.read_with(cx, |menu, _| {
                assert_eq!(menu.trail.len(), 1);
                assert_eq!(menu.highlighted().unwrap().value.as_ref(), "copy");
            });
            if activate {
                cx.simulate_keystrokes("enter");
            } else {
                menu.update(cx, Menu::close);
            }
            cx.update(|window, cx| {
                let menu = menu.read(cx);
                assert!(menu.value().is_none());
                assert!(menu.trail.is_empty());
                assert!(menu.focus_handle(cx).is_focused(window));
            });
        }
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn menu_owner_close_unmounts_content_and_completes_once(cx: &mut TestAppContext) {
        let completed = Rc::new(RefCell::new(Vec::new()));
        let (menu, cx) = cx.add_window_view(|window, cx| {
            Menu::from_options(
                "Actions",
                crate::menu::MenuOptions {
                    open: Some(false),
                    items: vec![MenuItem::action("copy", "Copy").into()],
                    on_open_change_complete: Some({
                        let completed = completed.clone();
                        Rc::new(move |open| completed.borrow_mut().push(open))
                    }),
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        crate::testing::settle(cx);
        assert!(cx.debug_bounds("menu-item-0").is_none());
        assert!(completed.borrow().is_empty());

        for open in [true, false, false] {
            menu.update(cx, |menu, cx| {
                menu.set_controlled_open(open, cx);
                cx.notify();
            });
            crate::testing::settle(cx);
            assert_eq!(menu.read_with(cx, |menu, _| menu.value().is_some()), open);
            assert_eq!(cx.debug_bounds("menu-item-0").is_some(), open);
        }
        assert_eq!(*completed.borrow(), [true, false]);
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn menu_exit_retains_inert_panels_and_reopening_cancels_completion(cx: &mut TestAppContext) {
        let completed = Rc::new(RefCell::new(Vec::new()));
        let row_presses = Rc::new(Cell::new(0));
        let (menu, cx) = cx.add_window_view(|window, cx| {
            Menu::from_options(
                "Animated",
                crate::menu::MenuOptions {
                    items: vec![
                        MenuItem::action("back", "Back").into(),
                        MenuItem::submenu(
                            "tools",
                            "More tools",
                            vec![MenuItem::action("save", "Save page as…").into()],
                        )
                        .submenu_exit_duration(Duration::from_millis(150))
                        .into(),
                    ],
                    exit_duration: Duration::from_millis(150),
                    on_open_change_complete: Some({
                        let completed = completed.clone();
                        Rc::new(move |open| completed.borrow_mut().push(open))
                    }),
                    ..Default::default()
                },
                window,
                cx,
            )
            .parts(MenuParts {
                trigger: Rc::new(|state| div().w(px(100.)).h(px(32.)).child(state.label)),
                content: Rc::new(|_| div()),
                item: Rc::new({
                    let row_presses = row_presses.clone();
                    move |state| {
                        let row_presses = row_presses.clone();
                        div()
                            .w(px(140.))
                            .h(px(30.))
                            .child(state.item.label)
                            .on_mouse_down(MouseButton::Left, move |_, _, _| {
                                row_presses.set(row_presses.get() + 1);
                            })
                    }
                }),
                ..Default::default()
            })
            .viewport(crate::menu::MenuViewport::new(|_| {
                panic!("nested popover viewport")
            }))
        });
        cx.focus(&menu);
        cx.simulate_keystrokes("down down right");
        crate::testing::settle(cx);
        assert_eq!(*completed.borrow(), [true]);
        let active = cx.debug_bounds("menu-item-0").unwrap();
        assert!(cx.debug_bounds("menu-item-1").is_some());
        menu.update(cx, Menu::close);
        crate::testing::settle(cx);
        assert!(cx.debug_bounds("menu-exit-0").is_some());
        assert!(cx.debug_bounds("menu-exit-1").is_some());
        assert!(cx.debug_bounds("menu-item-0").is_none());
        assert_eq!(*completed.borrow(), [true]);
        cx.simulate_click(active.center(), Modifiers::default());
        assert_eq!(row_presses.get(), 0);

        cx.focus(&menu);
        cx.simulate_keystrokes("down");
        crate::testing::settle(cx);
        cx.executor().advance_clock(Duration::from_millis(150));
        crate::testing::settle(cx);
        assert!(cx.debug_bounds("menu-exit-0").is_none());
        assert!(cx.debug_bounds("menu-item-0").is_some());
        assert_eq!(*completed.borrow(), [true, true]);

        menu.update(cx, Menu::close);
        crate::testing::settle(cx);
        assert!(cx.debug_bounds("menu-exit-0").is_some());
        assert_eq!(*completed.borrow(), [true, true]);
        cx.executor().advance_clock(Duration::from_millis(150));
        crate::testing::settle(cx);
        assert!(cx.debug_bounds("menu-exit-0").is_none());
        assert_eq!(*completed.borrow(), [true, true, false]);
    }

    #[gpui::test]
    fn async_menu_waits_and_runs_only_once_while_pending(cx: &mut TestAppContext) {
        let clock = cx.executor();
        let calls = Rc::new(RefCell::new(Vec::new()));
        let (menu, cx) = cx.add_window_view(|window, cx| {
            let calls = calls.clone();
            let clock = clock.clone();
            Menu::new(
                "File",
                vec![MenuItem::action("save", "Save").into()],
                window,
                cx,
            )
            .with_async_action(move |selection| {
                calls.borrow_mut().push(selection.source);
                let timer = clock.timer(Duration::from_millis(20));
                async move {
                    timer.await;
                    Ok(())
                }
            })
        });
        cx.focus(&menu);
        cx.update(|window, cx| {
            for key in "enter enter enter".split_whitespace() {
                window.dispatch_keystroke(gpui::Keystroke::parse(key).unwrap(), cx);
            }
        });
        while clock.tick() {}
        menu.read_with(cx, |menu, _| {
            assert!(menu.value().is_some());
            assert!(menu.action_pending(&["File", "save"]));
        });
        assert_eq!(*calls.borrow(), [MenuSource::Keyboard]);
        clock.advance_clock(Duration::from_millis(20));
        while clock.tick() {}
        menu.read_with(cx, |menu, _| {
            assert!(!menu.action_pending(&["File", "save"]));
            assert!(menu.value().is_none());
        });
    }

    #[gpui::test]
    fn shortcut_deduplicates_closed_menu_actions_until_completion(cx: &mut TestAppContext) {
        use crate::shortcuts::ShortcutContext;

        let clock = cx.executor();
        let calls = Rc::new(RefCell::new(Vec::new()));
        let registry = cx.new(|_| Shortcuts::default());
        let (menu, cx) = cx.add_window_view(|window, cx| {
            let clock = clock.clone();
            let calls = calls.clone();
            Menu::new(
                "File",
                vec![MenuItem::action("save", "Save").into()],
                window,
                cx,
            )
            .with_async_action(move |selection| {
                calls.borrow_mut().push(selection.clone());
                let timer = clock.timer(Duration::from_millis(20));
                async move {
                    timer.await;
                    Ok(())
                }
            })
        });
        menu.update(cx, |menu, cx| {
            menu.register_shortcut(
                &["File", "save"],
                "mod+s",
                ShortcutPlatform::Other,
                &registry,
                ShortcutOptions::default(),
                cx,
            )
            .unwrap();
        });
        let press = |window: &mut Window, cx: &mut App| {
            assert!(Shortcuts::dispatch(
                &registry,
                &KeyDownEvent {
                    keystroke: gpui::Keystroke::parse("ctrl-s").unwrap(),
                    is_held: false,
                    prefer_character_input: false,
                },
                ShortcutContext::default(),
                window,
                cx,
            ));
        };
        cx.update(|window, cx| {
            press(window, cx);
            press(window, cx);
        });
        while clock.tick() {}
        assert_eq!(calls.borrow().len(), 1);
        assert_eq!(calls.borrow()[0].source, MenuSource::Keyboard);
        assert!(
            calls.borrow()[0]
                .path
                .iter()
                .map(AsRef::as_ref)
                .eq(["File", "save"])
        );
        menu.read_with(cx, |menu, _| {
            assert!(menu.value().is_none());
            assert!(menu.action_pending(&["File", "save"]));
        });
        clock.advance_clock(Duration::from_millis(20));
        while clock.tick() {}
        menu.read_with(cx, |menu, _| {
            assert!(menu.value().is_none());
            assert!(!menu.action_pending(&["File", "save"]));
        });
        cx.update(press);
        assert_eq!(calls.borrow().len(), 2);
    }

    #[gpui::test]
    fn async_menu_old_success_leaves_reopened_menu_open(cx: &mut TestAppContext) {
        let clock = cx.executor();
        let (menu, cx) = cx.add_window_view(|window, cx| {
            let clock = clock.clone();
            Menu::new(
                "File",
                vec![MenuItem::action("save", "Save").into()],
                window,
                cx,
            )
            .with_async_action(move |_| {
                let timer = clock.timer(Duration::from_millis(20));
                async move {
                    timer.await;
                    Ok(())
                }
            })
        });
        cx.focus(&menu);
        cx.update(|window, cx| {
            for key in "enter enter escape enter".split_whitespace() {
                window.dispatch_keystroke(gpui::Keystroke::parse(key).unwrap(), cx);
            }
        });
        while clock.tick() {}
        assert!(menu.read_with(cx, |menu, _| menu.action_pending(&["File", "save"])));
        clock.advance_clock(Duration::from_millis(20));
        while clock.tick() {}
        menu.read_with(cx, |menu, _| {
            assert!(!menu.action_pending(&["File", "save"]));
            assert!(menu.value().is_some());
        });
    }

    #[gpui::test]
    fn async_menu_waits_for_both_and_exposes_late_failure(cx: &mut TestAppContext) {
        let clock = cx.executor();
        let (menu, cx) = cx.add_window_view(|window, cx| {
            let select_clock = clock.clone();
            let action_clock = clock.clone();
            Menu::new(
                "File",
                vec![MenuItem::action("save", "Save").into()],
                window,
                cx,
            )
            .with_async_item_select(&["File", "save"], move |_, _| {
                let timer = select_clock.timer(Duration::from_millis(20));
                async move {
                    timer.await;
                    Ok(())
                }
            })
            .with_async_action(move |_| {
                let timer = action_clock.timer(Duration::from_millis(40));
                async move {
                    timer.await;
                    Err("offline".into())
                }
            })
        });
        cx.focus(&menu);
        cx.update(|window, cx| {
            for key in "enter enter".split_whitespace() {
                window.dispatch_keystroke(gpui::Keystroke::parse(key).unwrap(), cx);
            }
        });
        while clock.tick() {}
        clock.advance_clock(Duration::from_millis(20));
        while clock.tick() {}
        menu.read_with(cx, |menu, _| {
            assert!(menu.action_pending(&["File", "save"]));
            assert!(menu.value().is_some());
        });
        clock.advance_clock(Duration::from_millis(20));
        while clock.tick() {}
        menu.read_with(cx, |menu, _| {
            assert!(!menu.action_pending(&["File", "save"]));
            assert_eq!(
                menu.action_error(&["File", "save"]).map(AsRef::as_ref),
                Some("offline")
            );
            assert!(menu.value().is_some());
        });
    }

    #[gpui::test]
    fn async_menu_prevented_select_skips_action_and_keeps_open(cx: &mut TestAppContext) {
        let clock = cx.executor();
        let (menu, cx) = cx.add_window_view(|window, cx| {
            Menu::new(
                "File",
                vec![MenuItem::action("save", "Save").into()],
                window,
                cx,
            )
            .with_async_item_select(&["File", "save"], |_, prevented| {
                *prevented = true;
                async { Ok(()) }
            })
            .with_async_action(|_| -> std::future::Ready<Result<(), SharedString>> {
                panic!("prevented selection ran the menu action")
            })
        });
        cx.focus(&menu);
        cx.update(|window, cx| {
            for key in "enter enter".split_whitespace() {
                window.dispatch_keystroke(gpui::Keystroke::parse(key).unwrap(), cx);
            }
        });
        while clock.tick() {}
        while clock.tick() {}
        menu.read_with(cx, |menu, _| {
            assert!(!menu.action_pending(&["File", "save"]));
            assert!(menu.value().is_some());
        });
    }

    #[gpui::test]
    fn nested_keyboard_menu_cycles_and_selects(cx: &mut TestAppContext) {
        let (menu, cx) = cx.add_window_view(|window, cx| {
            let mut unavailable = MenuItem::action("disabled", "Disabled");
            unavailable.disabled = true;
            Menu::new(
                "File",
                vec![
                    unavailable.into(),
                    MenuEntry::Separator,
                    MenuItem::submenu(
                        "options",
                        "Options",
                        vec![
                            MenuItem::checkbox("bold", "Bold", false).into(),
                            MenuItem::radio("size", "small", "Small", true).into(),
                            MenuItem::radio("size", "large", "Large", false).into(),
                        ],
                    )
                    .into(),
                ],
                window,
                cx,
            )
        });
        cx.focus(&menu);
        cx.simulate_keystrokes("down enter");
        menu.read_with(cx, |menu, _| {
            assert_eq!(menu.value().unwrap().as_ref(), "File");
            assert_eq!(menu.highlighted().unwrap().value.as_ref(), "disabled");
        });
        cx.simulate_keystrokes("o right enter l enter");
        menu.read_with(cx, |menu, _| {
            assert_eq!(
                menu.highlighted().unwrap().kind,
                MenuItemKind::Radio {
                    group: "size".into(),
                    checked: true
                }
            );
        });
        cx.simulate_keystrokes("home");
        menu.read_with(cx, |menu, _| {
            assert_eq!(
                menu.highlighted().unwrap().kind,
                MenuItemKind::Checkbox(true)
            )
        });
        cx.simulate_keystrokes("down");
        menu.read_with(cx, |menu, _| {
            assert_eq!(
                menu.highlighted().unwrap().kind,
                MenuItemKind::Radio {
                    group: "size".into(),
                    checked: false
                }
            );
        });
        cx.simulate_keystrokes("escape");
        menu.read_with(cx, |menu, _| {
            assert_eq!(menu.highlighted().unwrap().value.as_ref(), "options")
        });
        cx.simulate_keystrokes("escape");
        menu.read_with(cx, |menu, _| assert!(menu.value().is_none()));
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn submenu_aim_protects_the_open_panel_until_a_hundred_ms_of_rest(cx: &mut TestAppContext) {
        let clock = cx.executor();
        let (menu, cx) = cx.add_window_view(|window, cx| {
            Menu::new(
                "Edit",
                vec![
                    MenuItem::submenu(
                        "find",
                        "Find",
                        vec![MenuItem::action("next", "Find next").into()],
                    )
                    .into(),
                    MenuItem::action("copy", "Copy").into(),
                ],
                window,
                cx,
            )
        });
        cx.focus(&menu);
        cx.simulate_keystrokes("down right");
        cx.run_until_parked();
        let point = |x, y| gpui::point(px(x), px(y));
        // Normalize the panel geometry to the pinned safe-area fixture.
        cx.simulate_mouse_move(point(195., 140.), None, Modifiers::default());
        cx.update(|window, cx| {
            menu.update(cx, |menu, cx| {
                assert_eq!(menu.trail, [1]);
                menu.state.geometry.borrow_mut().insert(
                    2,
                    Bounds::new(point(190., 130.), gpui::size(px(10.), px(20.))),
                );
                menu.submenu_aim = Some((
                    1,
                    Aim::new(
                        point(190., 120.),
                        Bounds::new(point(200., 100.), gpui::size(px(160.), px(200.))),
                    ),
                ));
                menu.hover_row(
                    2,
                    &gpui::MouseMoveEvent {
                        position: window.mouse_position(),
                        ..Default::default()
                    },
                    window,
                    cx,
                );
            })
        });
        cx.run_until_parked();
        clock.advance_clock(Duration::from_millis(99));
        cx.run_until_parked();
        menu.read_with(cx, |menu, _| assert_eq!(menu.trail, [1]));
        clock.advance_clock(Duration::from_millis(1));
        cx.run_until_parked();
        menu.read_with(cx, |menu, _| {
            assert!(menu.submenu_aim.is_none());
            assert!(menu.trail.is_empty());
            assert_eq!(menu.active, Some(2));
        });
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn canceled_submenu_mouse_move_preserves_highlight_and_never_opens(cx: &mut TestAppContext) {
        struct Host {
            menu: Entity<Menu>,
            cancel_at: Rc<Cell<Option<Bounds<Pixels>>>>,
            canceled: Rc<Cell<usize>>,
        }

        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let cancel_at = self.cancel_at.clone();
                let canceled = self.canceled.clone();
                div().child(self.menu.clone()).child(
                    gpui::canvas(
                        |_, _, _| (),
                        move |_, (), window, _| {
                            window.on_mouse_event(
                                move |event: &gpui::MouseMoveEvent, phase, window, _| {
                                    if phase.capture()
                                        && cancel_at
                                            .get()
                                            .is_some_and(|bounds| bounds.contains(&event.position))
                                    {
                                        canceled.set(canceled.get() + 1);
                                        window.prevent_default();
                                    }
                                },
                            );
                        },
                    )
                    .absolute()
                    .size(px(0.)),
                )
            }
        }

        let clock = cx.executor();
        let cancel_at = Rc::new(Cell::new(None));
        let canceled = Rc::new(Cell::new(0));
        let delay = Duration::from_millis(200);
        let (host, cx) = cx.add_window_view(|window, cx| Host {
            menu: cx.new(|cx| {
                Menu::from_options(
                    "Actions",
                    crate::menu::MenuOptions {
                        items: vec![
                            MenuItem::action("copy", "Copy").into(),
                            MenuItem::submenu(
                                "share",
                                "Share",
                                vec![MenuItem::action("mail", "Mail").into()],
                            )
                            .into(),
                        ],
                        delay,
                        ..Default::default()
                    },
                    window,
                    cx,
                )
            }),
            cancel_at: cancel_at.clone(),
            canceled: canceled.clone(),
        });
        let menu = host.read_with(cx, |host, _| host.menu.clone());
        let trigger = cx.debug_bounds("menu-trigger-0").unwrap().center();
        cx.simulate_click(trigger, Modifiers::default());
        let row = |cx: &mut gpui::VisualTestContext, value: &str| {
            menu.read_with(cx, |menu, _| {
                let id = menu
                    .rows
                    .iter()
                    .position(|row| row.item.value.as_ref() == value)
                    .unwrap();
                menu.state.geometry.borrow().get(&id).copied()
            })
        };
        let copy = row(cx, "copy").unwrap();
        let share = row(cx, "share").unwrap();
        cx.simulate_mouse_move(copy.center(), None, Modifiers::default());
        cx.run_until_parked();
        let highlighted = |cx: &mut gpui::VisualTestContext| {
            menu.read_with(cx, |menu, _| {
                menu.highlighted().map(|item| item.value.clone())
            })
        };
        assert_eq!(highlighted(cx).as_deref(), Some("copy"));

        cancel_at.set(Some(share));
        cx.simulate_mouse_move(share.center(), None, Modifiers::default());
        cx.run_until_parked();
        assert!(canceled.get() > 0);
        assert_eq!(highlighted(cx).as_deref(), Some("copy"));
        clock.advance_clock(delay);
        cx.run_until_parked();
        assert_eq!(highlighted(cx).as_deref(), Some("copy"));
        assert!(row(cx, "mail").is_none());

        cancel_at.set(None);
        cx.simulate_mouse_move(copy.center(), None, Modifiers::default());
        cx.simulate_mouse_move(share.center(), None, Modifiers::default());
        cx.run_until_parked();
        assert_eq!(highlighted(cx).as_deref(), Some("share"));
        clock.advance_clock(delay);
        cx.run_until_parked();
        assert!(row(cx, "mail").is_some());
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn submenu_hover_cancels_when_its_mounted_trigger_is_disabled(cx: &mut TestAppContext) {
        for initially_disabled in [false, true] {
            let clock = cx.executor();
            let proposals = Rc::new(Cell::new(0));
            let (menu, cx) = cx.add_window_view(|window, cx| {
                let proposals = proposals.clone();
                let mut share = MenuItem::submenu(
                    "share",
                    "Share",
                    vec![MenuItem::action("mail", "Mail").into()],
                )
                .on_submenu_open_change(move |open, _| {
                    if open {
                        proposals.set(proposals.get() + 1);
                    }
                });
                share.disabled = initially_disabled;
                Menu::from_options(
                    "Actions",
                    crate::menu::MenuOptions {
                        items: vec![share.into()],
                        delay: Duration::from_millis(200),
                        ..Default::default()
                    },
                    window,
                    cx,
                )
            });
            let root = cx.debug_bounds("menu-trigger-0").unwrap().center();
            cx.simulate_click(root, Modifiers::default());
            let share = cx.debug_bounds("menu-item-1").unwrap().center();
            cx.simulate_mouse_move(share, None, Modifiers::default());
            cx.run_until_parked();
            clock.advance_clock(Duration::from_millis(100));
            cx.run_until_parked();
            menu.update(cx, |menu, cx| {
                assert!(menu.set_submenu_disabled(&["Actions", "share"], true, cx));
            });
            assert_eq!(proposals.get(), 0);
            clock.advance_clock(Duration::from_millis(200));
            cx.run_until_parked();
            assert_eq!(proposals.get(), 0);
            assert!(cx.debug_bounds("menu-item-0").is_none());
            menu.update(cx, |menu, cx| {
                assert!(menu.set_submenu_disabled(&["Actions", "share"], false, cx));
            });
            cx.simulate_click(share, Modifiers::default());
            assert_eq!(proposals.get(), 1);
            assert!(cx.debug_bounds("menu-item-0").is_some());
        }
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn escape_cancels_pending_hover_after_submenu_click(cx: &mut TestAppContext) {
        let clock = cx.executor();
        let (menu, cx) = cx.add_window_view(|window, cx| {
            Menu::new(
                "Edit",
                vec![
                    MenuItem::submenu(
                        "find",
                        "Find",
                        vec![MenuItem::action("find-next", "Find next").into()],
                    )
                    .into(),
                ],
                window,
                cx,
            )
        });
        let trigger = cx.debug_bounds("menu-trigger-0").unwrap().center();
        let mods = Modifiers::default();
        cx.simulate_click(trigger, mods);
        let origin = cx.debug_bounds("menu-item-1").unwrap().center();
        cx.simulate_mouse_move(origin, None, mods);
        while clock.tick() {}
        assert!(cx.debug_bounds("menu-item-0").is_none());
        cx.simulate_click(origin, mods);
        assert!(cx.debug_bounds("menu-item-0").is_some());
        cx.simulate_keystrokes("escape");
        clock.advance_clock(Duration::from_millis(100));
        while clock.tick() {}
        assert!(cx.debug_bounds("menu-item-0").is_none());
        menu.read_with(cx, |menu, _| {
            assert_eq!(menu.value().unwrap().as_ref(), "Edit")
        });
    }

    #[gpui::test]
    fn selected_radio_uses_its_close_on_select_setting(cx: &mut TestAppContext) {
        for close in [false, true] {
            let (menu, cx) = cx.add_window_view(|window, cx| {
                let mut radio = MenuItem::radio("theme", "dark", "Dark", true);
                radio.close_on_select = close;
                Menu::new("Themes", vec![radio.into()], window, cx)
            });
            cx.focus(&menu);
            cx.simulate_keystrokes("down enter");
            menu.read_with(cx, |menu, _| {
                assert_eq!(menu.value().is_none(), close);
                assert!(matches!(
                    menu.rows[0].item.kind,
                    MenuItemKind::Radio { checked: true, .. }
                ));
            });
        }
    }

    #[gpui::test]
    fn disabled_item_and_typeahead_space_do_not_activate(cx: &mut TestAppContext) {
        let (menu, cx) = cx.add_window_view(|window, cx| {
            let mut disabled = MenuItem::action("copy", "Copy");
            disabled.disabled = true;
            Menu::new(
                "File",
                vec![
                    disabled.into(),
                    MenuItem::action("save-as", "Save as").into(),
                    MenuItem::action("save-all", "Save all").into(),
                ],
                window,
                cx,
            )
        });
        let selections = Rc::new(RefCell::new(0));
        cx.update(|_, cx| {
            let selections = selections.clone();
            cx.subscribe(&menu, move |_, _: &MenuSelection, _| {
                *selections.borrow_mut() += 1;
            })
            .detach();
        });
        cx.focus(&menu);
        cx.simulate_keystrokes("down enter");
        menu.read_with(cx, |menu, _| {
            assert!(menu.value().is_some());
            assert_eq!(menu.highlighted().unwrap().value.as_ref(), "copy");
        });
        cx.simulate_keystrokes("s a v e space");
        assert_eq!(*selections.borrow(), 0);
        menu.read_with(cx, |menu, _| assert!(menu.value().is_some()));
        cx.simulate_keystrokes("enter");
        assert_eq!(*selections.borrow(), 1);
        menu.read_with(cx, |menu, _| assert!(menu.value().is_none()));
    }

    #[gpui::test]
    fn typing_in_a_reopened_menu_starts_a_new_search(cx: &mut TestAppContext) {
        let (menu, cx) = cx.add_window_view(|window, cx| {
            Menu::new(
                "File",
                vec![
                    MenuItem::action("alpha", "Alpha").into(),
                    MenuItem::action("bravo", "Bravo").into(),
                ],
                window,
                cx,
            )
        });
        cx.focus(&menu);
        cx.simulate_keystrokes("down a escape down b");
        menu.read_with(cx, |menu, _| {
            assert_eq!(menu.highlighted().unwrap().value.as_ref(), "bravo");
        });
    }

    struct BarView {
        options: crate::menubar::MenubarOptions,
        menus: Vec<Entity<Menu>>,
        after: FocusHandle,
        downs: usize,
        wheels: usize,
    }

    impl Render for BarView {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .child(
                    crate::menubar::Menubar::from_options(self.options.clone())
                        .flex()
                        .when(
                            self.options.orientation == MenubarOrientation::Vertical,
                            Styled::flex_col,
                        )
                        .children(self.menus.iter().cloned()),
                )
                .child(
                    div()
                        .id("after-menubar")
                        .debug_selector(|| "after-menubar".into())
                        .mt(px(160.))
                        .h(px(24.))
                        .track_focus(&self.after)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, _| this.downs += 1),
                        )
                        .on_scroll(cx.listener(|this, _, _, _| this.wheels += 1))
                        .child("After"),
                )
        }
    }

    fn bar_fixture<'a>(
        options: crate::menubar::MenubarOptions,
        labels: &[(&str, &str)],
        cx: &'a mut TestAppContext,
    ) -> (Entity<BarView>, &'a mut gpui::VisualTestContext) {
        let (view, cx) = cx.add_window_view(|window, cx| BarView {
            options,
            menus: labels
                .iter()
                .map(|(name, item)| {
                    cx.new(|cx| {
                        Menu::new(
                            *name,
                            vec![MenuItem::action(*item, *item).into()],
                            window,
                            cx,
                        )
                    })
                })
                .collect(),
            after: cx.focus_handle().tab_stop(true),
            downs: 0,
            wheels: 0,
        });
        cx.run_until_parked();
        (view, cx)
    }

    #[gpui::test]
    fn menubar_close_reports_the_proposal_before_a_controlled_owner_applies_it(
        cx: &mut TestAppContext,
    ) {
        let controller = crate::menubar::create_menubar_controller();
        let calls = Rc::new(Cell::new(0));
        let (view, cx) = cx.add_window_view(|window, cx| {
            let calls = calls.clone();
            let file = cx.new(|cx| Menu::from_options("File", crate::menu::MenuOptions {
                open: Some(false),
                items: vec![MenuItem::action("new", "New").into()],
                on_open_change: Some(Rc::new(move |open, details| {
                    assert!(!open);
                    assert_eq!(details.reason, MenuOpenChangeReason::EscapeKey);
                    assert_eq!(details.source, crate::kernel::ChangeSource::Keyboard);
                    assert!(matches!(&details.event, Some(InputEvent::Key(key)) if key.keystroke.key == "escape"));
                    if calls.get() == 0 {
                        details.cancel();
                    }
                    calls.set(calls.get() + 1);
                })),
                ..Default::default()
            }, window, cx));
            BarView {
                options: crate::menubar::MenubarOptions {
                    controller: Some(controller.clone()),
                    ..Default::default()
                },
                menus: vec![file],
                after: cx.focus_handle().tab_stop(true),
                downs: 0,
                wheels: 0,
            }
        });
        crate::testing::settle(cx);
        let file = view.read_with(cx, |view, _| view.menus[0].clone());
        file.update(cx, |menu, cx| menu.set_controlled_open(true, cx));
        assert!(controller.is_open());
        let close = crate::kernel::ChangeOptions {
            reason: Some(MenuOpenChangeReason::EscapeKey),
            event: Some(InputEvent::Key(KeyDownEvent {
                keystroke: gpui::Keystroke::parse("escape").unwrap(),
                is_held: false,
                prefer_character_input: false,
            })),
        };
        cx.update(|_, cx| {
            assert!(!controller.close(close.clone(), cx));
            assert!(controller.is_open());
            assert!(controller.close(close, cx));
            assert!(controller.is_open());
        });
        file.update(cx, |menu, cx| menu.set_controlled_open(false, cx));
        assert!(!controller.is_open());
        cx.update(|_, cx| assert!(!controller.close(Default::default(), cx)));
        assert_eq!(calls.get(), 2);
    }

    #[gpui::test]
    fn menubar_trigger_delegates_before_opening_with_the_original_key(cx: &mut TestAppContext) {
        for (orientation, into, expected) in [
            (MenubarOrientation::Horizontal, "up", "last"),
            (MenubarOrientation::Horizontal, "down", "first"),
            (MenubarOrientation::Vertical, "right", "first"),
        ] {
            let controller = crate::menubar::create_menubar_controller();
            let calls = Rc::new(Cell::new(0));
            let mut view = crate::testing::mount(cx, |window, cx| {
                BarView {
                options: crate::menubar::MenubarOptions {
                    orientation,
                    controller: Some(controller.clone()),
                    ..Default::default()
                },
                menus: vec![cx.new(|cx| {
                    let calls = calls.clone();
                    Menu::new("File", vec![
                        MenuItem::action("first", "New").into(),
                        MenuItem::action("last", "Quit").into(),
                    ], window, cx).on_open_change(move |open, details| {
                        assert!(open);
                        assert_eq!(details.reason, MenuOpenChangeReason::TriggerPress);
                        assert_eq!(details.source, crate::kernel::ChangeSource::Keyboard);
                        assert!(matches!(&details.event, Some(InputEvent::Key(event)) if event.keystroke.key == into));
                        calls.set(calls.get() + 1);
                    })
                })],
                after: cx.focus_handle().tab_stop(true),
                downs: 0,
                wheels: 0,
            }
            });
            view.context().update(|window, cx| {
                window.activate_window();
                controller.focus(window, cx);
            });
            view.settle();
            view.keys(&format!("alt-{into}"));
            assert!(!controller.is_open());
            view.keys(into);
            view.settle();
            assert_eq!(calls.get(), 1);
            view.read(|host, window, cx| {
                let menu = host.menus[0].read(cx);
                assert!(menu.focus.is_focused(window));
                assert_eq!(menu.highlighted().unwrap().value, expected);
            });
        }
    }

    #[gpui::test]
    fn horizontal_menubar_switches_open_section(cx: &mut TestAppContext) {
        let controller = crate::menubar::create_menubar_controller();
        let (view, cx) = bar_fixture(
            crate::menubar::MenubarOptions {
                controller: Some(controller.clone()),
                ..Default::default()
            },
            &[("File", "New"), ("Edit", "Copy")],
            cx,
        );
        let menus = view.read_with(cx, |view, _| view.menus.clone());
        cx.update(|window, cx| controller.focus(window, cx));
        cx.simulate_keystrokes("down right");
        cx.run_until_parked();
        assert!(controller.is_open());
        assert!(menus[0].read_with(cx, |menu, _| menu.value().is_none()));
        menus[1].read_with(cx, |menu, _| {
            assert_eq!(menu.value().unwrap().as_ref(), "Edit");
            assert_eq!(menu.highlighted().unwrap().value.as_ref(), "Copy");
        });
        cx.simulate_keystrokes("enter");
        assert!(!controller.is_open());
    }

    #[gpui::test]
    fn refocused_menubar_button_moves_the_open_menu_with_it(cx: &mut TestAppContext) {
        for key in ["right", "end", "e"] {
            let controller = crate::menubar::create_menubar_controller();
            let (view, cx) = bar_fixture(
                crate::menubar::MenubarOptions {
                    controller: Some(controller.clone()),
                    ..Default::default()
                },
                &[("File", "New"), ("Edit", "Copy")],
                cx,
            );
            let menus = view.read_with(cx, |view, _| view.menus.clone());
            cx.update(|window, cx| controller.focus(window, cx));
            cx.simulate_keystrokes("down");
            cx.update(|window, cx| {
                assert!(menus[0].read(cx).focus.is_focused(window));
                controller.focus(window, cx);
                assert!(menus[0].read(cx).button_focus.is_focused(window));
            });
            cx.simulate_keystrokes(key);
            cx.run_until_parked();
            cx.update(|window, cx| {
                assert!(!menus[0].read(cx).is_open());
                let edit = menus[1].read(cx);
                assert!(edit.is_open(), "{key}");
                assert!(edit.focus.is_focused(window));
                assert_eq!(edit.highlighted().unwrap().value, "Copy");
            });
        }
    }

    #[gpui::test]
    fn composed_menu_positions_content_and_arrow_at_the_specified_side(cx: &mut TestAppContext) {
        use crate::menu::{
            MenuArrow, MenuContent, MenuContentProps, MenuOptions, MenuTrigger, MenuTriggerProps,
        };
        let (_, cx) = cx.add_window_view(|window, cx| {
            Menu::from_options(
                "Share",
                MenuOptions {
                    default_open: true,
                    items: vec![MenuItem::action("copy", "Copy link").into()],
                    ..Default::default()
                },
                window,
                cx,
            )
            .trigger(
                MenuTrigger::new(MenuTriggerProps::default(), |state| {
                    div().w(px(80.)).h(px(30.)).child(state.label)
                }),
                window,
                cx,
            )
            .content(
                MenuContent::new(
                    MenuContentProps {
                        label: Some("Row actions".into()),
                        side: Some(crate::platform::Side::Right),
                        side_offset: Some(px(16.)),
                        ..Default::default()
                    },
                    |_| div().w(px(95.)),
                )
                .arrow(MenuArrow::new(|state| {
                    assert_eq!(state.side, crate::platform::PhysicalSide::Right);
                    div()
                        .id("menu-arrow")
                        .debug_selector(|| "menu-arrow".into())
                        .size(px(8.))
                        .into_any_element()
                })),
            )
        });
        cx.update(|window, cx| window.simulate_next_frame(cx));
        let trigger = cx.debug_bounds("menu-trigger-0").unwrap();
        let row = cx.debug_bounds("menu-item-0").unwrap();
        let arrow = cx.debug_bounds("menu-arrow").unwrap();
        assert_eq!(row.left() - trigger.right(), px(16.));
        assert_eq!(arrow.center().x, row.left());
        cx.simulate_accessibility_activation();
        crate::testing::settle(cx);
        let tree = cx.update(|window, _| {
            serde_json::from_str::<serde_json::Value>(&window.debug_a11y_tree_json().unwrap())
                .unwrap()
        });
        let items: Vec<_> = tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .filter(|node| node["aria"]["role"] == "MenuItem")
            .collect();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["aria"]["label"], "Copy link");
        assert!(
            tree["nodes"].as_object().unwrap().values().any(
                |node| node["aria"]["role"] == "Menu" && node["aria"]["label"] == "Row actions"
            )
        );
    }

    #[gpui::test]
    fn context_and_menubar_override_a_forced_sheet_even_during_exit(cx: &mut TestAppContext) {
        let build = |keep_mounted, window: &mut Window, cx: &mut Context<Menu>| {
            Menu::from_options(
                "File",
                crate::menu::MenuOptions {
                    presentation: crate::popups::Presentation::Sheet,
                    items: vec![MenuItem::action("copy", "Copy").into()],
                    exit_duration: Duration::from_millis(150),
                    ..Default::default()
                },
                window,
                cx,
            )
            .content(crate::menu::MenuContent::new(
                crate::menu::MenuContentProps {
                    keep_mounted,
                    ..Default::default()
                },
                |state| {
                    assert_eq!(state.presentation, crate::popups::Presentation::Popover);
                    div()
                },
            ))
            .viewport(crate::menu::MenuViewport::new(|_| {
                panic!("popover viewport")
            }))
        };
        let check = |menu: Entity<Menu>, cx: &mut gpui::VisualTestContext| {
            crate::testing::settle(cx);
            assert!(cx.debug_bounds("menu-item-0").is_some());
            menu.update(cx, Menu::close);
            crate::testing::settle(cx);
            assert!(cx.debug_bounds("menu-exit-0").is_some());
        };
        let (menu, view) = cx.add_window_view(|window, cx| build(false, window, cx).context_only());
        view.focus(&menu);
        view.simulate_keystrokes("shift-f10");
        check(menu, view);

        let controller = crate::menubar::create_menubar_controller();
        let (bar, view) = cx.add_window_view(|window, cx| BarView {
            options: crate::menubar::MenubarOptions {
                controller: Some(controller.clone()),
                ..Default::default()
            },
            menus: vec![cx.new(|cx| build(true, window, cx))],
            after: cx.focus_handle().tab_stop(true),
            downs: 0,
            wheels: 0,
        });
        crate::testing::settle(view);
        view.update(|window, cx| controller.focus(window, cx));
        view.simulate_keystrokes("down");
        assert!(controller.is_open());
        check(bar.read_with(view, |bar, _| bar.menus[0].clone()), view);
    }

    #[gpui::test]
    fn sheet_menu_replaces_submenu_and_dismisses_by_swipe(cx: &mut TestAppContext) {
        use crate::menu::{MenuOptions, MenuParts};
        use gpui::{TouchDragEvent, TouchPhase};
        let result = Rc::new(Cell::new(None));
        let observed = result.clone();
        let executor = cx.executor();
        let (menu, cx) = cx.add_window_view(|window, cx| {
            Menu::from_options(
                "Options",
                MenuOptions {
                    presentation: crate::popups::Presentation::Sheet,
                    items: vec![
                        MenuItem::submenu(
                            "move",
                            "Move to",
                            vec![MenuItem::action("inbox", "Inbox").into()],
                        )
                        .into(),
                        MenuItem::action("share", "Share").into(),
                    ],
                    on_open_change: Some(Rc::new(move |open, details| {
                        if !open {
                            observed.set(Some(details.reason));
                        }
                    })),
                    ..Default::default()
                },
                window,
                cx,
            )
            .parts(MenuParts {
                content: Rc::new(|state| div().when(!state.nested, |d| d.h(px(128.)))),
                item: Rc::new(|state| div().h(px(30.)).child(state.item.label)),
                ..Default::default()
            })
            .viewport(crate::menu::MenuViewport::new(|_| div().overflow_hidden()))
        });
        cx.focus(&menu);
        cx.simulate_keystrokes("down right");
        menu.read_with(cx, |menu, _| {
            assert_eq!(menu.presentation(), crate::popups::Presentation::Sheet);
        });
        let opener = cx.debug_bounds("menu-item-1").expect("expanded Move to");
        let child = cx.debug_bounds("menu-item-0").expect("Inbox");
        assert!(opener.bottom() <= child.top());
        assert!(
            cx.debug_bounds("menu-item-2").is_none(),
            "Share is replaced"
        );
        let view = cx.update(|window, _| window.viewport_size());
        let start_position = point(px(35.), view.height - px(110.));
        for (phase, delta) in [
            (TouchPhase::Started, 0.),
            (TouchPhase::Moved, 105.),
            (TouchPhase::Ended, 135.),
        ] {
            cx.simulate_event(TouchDragEvent {
                phase,
                start_position,
                position: start_position + point(px(0.), px(delta)),
            });
            executor.advance_clock(Duration::from_millis(20));
        }
        menu.read_with(cx, |menu, _| assert!(!menu.is_open()));
        assert_eq!(result.get(), Some(MenuOpenChangeReason::Swipe));
    }

    #[gpui::test]
    fn menubar_keeps_its_open_member_when_the_menu_vetoes_switching(cx: &mut TestAppContext) {
        let controller = crate::menubar::create_menubar_controller();
        let (view, cx) = bar_fixture(
            crate::menubar::MenubarOptions {
                controller: Some(controller.clone()),
                ..Default::default()
            },
            &[("File", "New"), ("Edit", "Copy")],
            cx,
        );
        let menus = view.read_with(cx, |view, _| view.menus.clone());
        let reasons = Rc::new(RefCell::new(Vec::new()));
        menus[0].update(cx, |menu, _| {
            let reasons = reasons.clone();
            menu.on_open_change = Some(Rc::new(move |open, details| {
                if !open {
                    reasons.borrow_mut().push(details.reason);
                    details.cancel();
                }
            }));
        });
        menus[1].update(cx, |menu, _| {
            menu.trigger_props.payload = Some("Edit".into());
            menu.on_payload_change =
                Some(Rc::new(|_, _| panic!("blocked member proposed a payload")));
            menu.on_open_change = Some(Rc::new(|_, _| panic!("blocked member proposed opening")));
        });
        cx.update(|window, cx| controller.focus(window, cx));
        cx.simulate_keystrokes("down right");
        cx.run_until_parked();
        assert!(controller.is_open());
        menus[0].read_with(cx, |menu, _| assert!(menu.value().is_some()));
        menus[1].read_with(cx, |menu, _| assert!(menu.value().is_none()));
        assert_eq!(*reasons.borrow(), [MenuOpenChangeReason::SubmenuSwitch]);

        reasons.borrow_mut().clear();
        let edit = menus[1].read_with(cx, |menu, cx| {
            menu.native_trigger(&[], cx).unwrap().bounds.center()
        });
        cx.simulate_mouse_down(edit, MouseButton::Left, Modifiers::default());
        assert_eq!(*reasons.borrow(), [MenuOpenChangeReason::SubmenuSwitch]);
        cx.simulate_mouse_up(edit, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        assert_eq!(*reasons.borrow(), [MenuOpenChangeReason::SubmenuSwitch]);
        cx.update(|window, cx| {
            assert!(menus[0].read(cx).is_open());
            assert!(menus[0].read(cx).focus.is_focused(window));
            assert!(!menus[1].read(cx).is_open());
        });
    }

    #[gpui::test]
    fn menubar_replaces_the_active_registration_without_losing_the_retained_member(
        cx: &mut TestAppContext,
    ) {
        let controller = crate::menubar::create_menubar_controller();
        let (view, cx) = bar_fixture(
            crate::menubar::MenubarOptions {
                controller: Some(controller.clone()),
                ..Default::default()
            },
            &[("File", "New"), ("Edit", "Copy")],
            cx,
        );
        let (file, edit, after) = view.read_with(cx, |view, _| {
            (
                view.menus[0].clone(),
                view.menus[1].clone(),
                view.after.clone(),
            )
        });
        cx.update(|window, cx| controller.focus(window, cx));
        cx.simulate_keystrokes("down");
        assert!(controller.is_open());
        view.update_in(cx, |view, window, cx| {
            let replacement = cx.new(|cx| {
                Menu::new(
                    "Help",
                    vec![MenuItem::action("about", "About").into()],
                    window,
                    cx,
                )
            });
            view.menus.remove(0);
            view.menus.push(replacement);
            cx.notify();
        });
        crate::testing::settle(cx);
        assert!(!controller.is_open());
        cx.update(|window, cx| {
            after.focus(window, cx);
            window.focus_prev(cx);
            assert!(edit.read(cx).focus_handle(cx).is_focused(window));
            assert!(!file.read(cx).focus_handle(cx).is_focused(window));
        });
        cx.simulate_keystrokes("down right");
        assert!(controller.is_open());
        let help = view.read_with(cx, |view, _| view.menus[1].clone());
        assert_eq!(
            help.read_with(cx, |menu, _| menu.value().cloned()),
            Some("Help".into())
        );
    }

    #[gpui::test]
    fn menubar_ignores_stale_close_after_switch(cx: &mut TestAppContext) {
        let controller = crate::menubar::create_menubar_controller();
        let (view, cx) = bar_fixture(
            crate::menubar::MenubarOptions {
                controller: Some(controller.clone()),
                ..Default::default()
            },
            &[("File", "New"), ("Edit", "Copy")],
            cx,
        );
        let menus = view.read_with(cx, |view, _| view.menus.clone());
        menus[0].update_in(cx, |menu, window, cx| {
            assert!(menu.open("File", window, cx))
        });
        menus[1].update_in(cx, |menu, window, cx| {
            assert!(menu.open("Edit", window, cx))
        });
        menus[0].update(cx, |menu, cx| {
            assert!(menu.value().is_none());
            menu.close(cx);
        });
        assert!(controller.is_open());
        menus[1].update(cx, |menu, cx| {
            assert_eq!(menu.value().map(AsRef::as_ref), Some("Edit"));
            menu.close(cx);
            assert!(menu.value().is_none());
        });
        assert!(!controller.is_open());
    }

    #[gpui::test]
    fn disabled_menubar_keeps_only_the_first_trigger_in_tab_order(cx: &mut TestAppContext) {
        let controller = crate::menubar::create_menubar_controller();
        let (view, cx) = bar_fixture(
            crate::menubar::MenubarOptions {
                disabled: true,
                controller: Some(controller.clone()),
                ..Default::default()
            },
            &[("File", "New"), ("Edit", "Copy")],
            cx,
        );
        let (first, after) =
            view.read_with(cx, |view, _| (view.menus[0].clone(), view.after.clone()));
        cx.update(|window, cx| after.focus(window, cx));
        cx.update(|window, cx| window.focus_prev(cx));
        cx.update(|window, cx| assert!(first.read(cx).focus_handle(cx).is_focused(window)));
        cx.simulate_keystrokes("down enter");
        assert!(!controller.is_open());
        cx.update(|window, cx| window.focus_next(cx));
        cx.update(|window, _| assert!(after.is_focused(window)));
    }

    #[gpui::test]
    fn menubar_first_enabled_trigger_claims_the_initial_tab_stop(cx: &mut TestAppContext) {
        let controller = crate::menubar::create_menubar_controller();
        let (view, cx) = cx.add_window_view(|window, cx| {
            let file = cx.new(|cx| {
                let mut menu = Menu::new(
                    "File",
                    vec![MenuItem::action("save", "Save").into()],
                    window,
                    cx,
                );
                menu.sections[0].disabled = true;
                menu
            });
            let edit = cx.new(|cx| {
                Menu::new(
                    "Edit",
                    vec![MenuItem::action("copy", "Copy").into()],
                    window,
                    cx,
                )
            });
            BarView {
                options: crate::menubar::MenubarOptions {
                    controller: Some(controller.clone()),
                    ..Default::default()
                },
                menus: vec![file, edit],
                after: cx.focus_handle().tab_stop(true),
                downs: 0,
                wheels: 0,
            }
        });
        cx.run_until_parked();
        let (edit, after) =
            view.read_with(cx, |view, _| (view.menus[1].clone(), view.after.clone()));
        cx.update(|window, cx| {
            after.focus(window, cx);
            window.focus_prev(cx);
            assert!(edit.read(cx).focus_handle(cx).is_focused(window));
        });
        cx.simulate_keystrokes("down");
        assert!(controller.is_open());
    }

    #[gpui::test]
    fn menubar_typeahead_and_controller_restore_the_remembered_stop(cx: &mut TestAppContext) {
        let controller = crate::menubar::create_menubar_controller();
        let (view, cx) = bar_fixture(
            crate::menubar::MenubarOptions {
                controller: Some(controller.clone()),
                r#loop: false,
                ..Default::default()
            },
            &[("File", "Save"), ("Edit", "Copy"), ("View", "Zoom")],
            cx,
        );
        let (menus, after) = view.read_with(cx, |view, _| (view.menus.clone(), view.after.clone()));
        cx.update(|window, cx| controller.focus(window, cx));
        cx.simulate_keystrokes("v right");
        cx.run_until_parked();
        cx.update(|window, cx| assert!(menus[2].read(cx).focus_handle(cx).is_focused(window)));
        cx.simulate_keystrokes("down");
        assert!(controller.is_open());
        let registration = cx.update(|_, cx| controller.binding("Application", cx).unwrap());
        let agent = cx.new(|cx| {
            let mut agent = crate::agent::Agent::new(3);
            agent.track(&registration, crate::agent::Access::Interactive, cx);
            agent
        });
        for _ in 0..2 {
            agent.update(cx, |agent, cx| {
                agent
                    .act(
                        &[crate::page::AgentStep {
                            r#ref: "Application".into(),
                            action: "close".into(),
                            args: Vec::new(),
                        }],
                        cx,
                    )
                    .unwrap()
            });
        }
        assert!(!controller.is_open());
        cx.update(|window, cx| {
            after.focus(window, cx);
            controller.focus(window, cx);
            assert!(menus[2].read(cx).focus_handle(cx).is_focused(window));
        });
    }

    #[gpui::test]
    fn menubar_held_release_selects_only_in_the_pressed_menu(cx: &mut TestAppContext) {
        let (view, cx) = bar_fixture(
            Default::default(),
            &[("File", "Save"), ("Edit", "Copy")],
            cx,
        );
        let menus = view.read_with(cx, |view, _| view.menus.clone());
        let trigger = |index: usize, cx: &mut gpui::VisualTestContext| {
            menus[index].read_with(cx, |menu, cx| {
                menu.native_trigger(&[], cx).unwrap().bounds.center()
            })
        };
        let actions = Rc::new(RefCell::new(Vec::new()));
        for menu in &menus {
            let actions = actions.clone();
            menu.update(cx, |menu, _| {
                menu.on_action = Some(Rc::new(move |value, _| {
                    actions.borrow_mut().push(value.to_string());
                    None
                }));
            });
        }
        let file = trigger(0, cx);
        let edit = trigger(1, cx);
        cx.simulate_mouse_down(file, MouseButton::Left, Modifiers::default());
        cx.executor().advance_clock(Duration::from_millis(200));
        // A sibling trigger has a menuitem role but is not an entry of File.
        cx.simulate_mouse_up(edit, MouseButton::Left, Modifiers::default());
        assert!(menus[0].read_with(cx, |menu, _| menu.is_open()));
        assert!(actions.borrow().is_empty());
        cx.simulate_mouse_down(edit, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        let item = cx.debug_bounds("menu-item-0").unwrap().center();
        cx.executor().advance_clock(Duration::from_millis(200));
        cx.simulate_mouse_up(item, MouseButton::Left, Modifiers::default());
        assert_eq!(*actions.borrow(), ["Copy"]);
        assert!(
            menus
                .iter()
                .all(|menu| !menu.read_with(cx, |menu, _| menu.is_open()))
        );
    }

    #[gpui::test]
    fn menubar_pointer_crosses_a_disabled_trigger_and_continues_switching(cx: &mut TestAppContext) {
        let clock = cx.executor();
        let controller = crate::menubar::create_menubar_controller();
        let (view, cx) = bar_fixture(
            crate::menubar::MenubarOptions {
                controller: Some(controller.clone()),
                ..Default::default()
            },
            &[("File", "Save"), ("Edit", "Copy"), ("View", "Zoom")],
            cx,
        );
        let menus = view.read_with(cx, |view, _| view.menus.clone());
        menus[1].update(cx, |menu, cx| {
            menu.sections[0].disabled = true;
            cx.notify();
        });
        cx.run_until_parked();
        let points = menus
            .iter()
            .map(|menu| {
                menu.read_with(cx, |menu, cx| {
                    menu.native_trigger(&[], cx).unwrap().bounds.center()
                })
            })
            .collect::<Vec<_>>();
        cx.simulate_mouse_move(points[0], None, Modifiers::default());
        cx.simulate_mouse_down(points[0], MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(points[0], MouseButton::Left, Modifiers::default());
        assert!(controller.is_open());
        cx.simulate_mouse_move(points[1], None, Modifiers::default());
        cx.run_until_parked();
        clock.advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
        assert!(!controller.is_open());
        cx.update(|window, cx| assert!(menus[1].read(cx).focus_handle(cx).is_focused(window)));
        let changes = Rc::new(RefCell::new(Vec::new()));
        let target = points[2];
        menus[2].update(cx, |menu, _| {
            let changes = changes.clone();
            menu.on_open_change = Some(Rc::new(move |open, details| {
                if open {
                    assert!(matches!(&details.event, Some(InputEvent::MouseMove(event)) if event.position == target));
                } else {
                    assert!(matches!(details.event, Some(InputEvent::MouseDown(_))));
                }
                changes.borrow_mut().push(details.reason);
            }));
        });
        cx.simulate_mouse_move(points[2], None, Modifiers::default());
        cx.run_until_parked();
        assert!(controller.is_open());
        assert!(menus[2].read_with(cx, |menu, _| menu.value().is_some()));

        // The first press keeps a hover-opened menu. A second press closes it.
        cx.simulate_mouse_down(points[2], MouseButton::Left, Modifiers::default());
        assert!(controller.is_open());
        cx.simulate_mouse_up(points[2], MouseButton::Left, Modifiers::default());
        assert!(controller.is_open());
        cx.update(|window, cx| assert!(menus[2].read(cx).focus.is_focused(window)));
        cx.simulate_mouse_down(points[2], MouseButton::Left, Modifiers::default());
        assert!(!controller.is_open());
        cx.simulate_mouse_up(points[2], MouseButton::Left, Modifiers::default());
        assert!(!controller.is_open());
        assert_eq!(
            *changes.borrow(),
            [
                MenuOpenChangeReason::TriggerHover,
                MenuOpenChangeReason::TriggerPress
            ]
        );
    }

    #[gpui::test]
    fn menubar_hover_press_waits_for_the_controlled_owner(cx: &mut TestAppContext) {
        let (view, cx) = bar_fixture(
            Default::default(),
            &[("File", "Save"), ("Edit", "Copy")],
            cx,
        );
        let menus = view.read_with(cx, |view, _| view.menus.clone());
        let changes = Rc::new(RefCell::new(Vec::new()));
        let second = menus[1].update(cx, |menu, cx| {
            menu.controlled_open = true;
            let changes = changes.clone();
            menu.on_open_change = Some(Rc::new(move |open, details| {
                changes.borrow_mut().push((open, details.reason));
            }));
            menu.native_trigger(&[], cx).unwrap().bounds.center()
        });
        menus[0].update_in(cx, |menu, window, cx| {
            assert!(menu.open("File", window, cx))
        });
        cx.simulate_mouse_move(second, None, Modifiers::default());
        cx.run_until_parked();
        assert_eq!(
            *changes.borrow(),
            [(true, MenuOpenChangeReason::TriggerHover)]
        );
        menus[1].update(cx, |menu, cx| {
            assert!(!menu.is_open());
            menu.set_controlled_open(true, cx);
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("down");
        cx.simulate_click(second, Modifiers::default());
        assert_eq!(
            *changes.borrow(),
            [(true, MenuOpenChangeReason::TriggerHover)]
        );
        cx.update(|window, cx| {
            let edit = menus[1].read(cx);
            assert!(edit.focus.is_focused(window));
            assert_eq!(edit.highlighted().unwrap().value, "Copy");
        });
        cx.simulate_click(second, Modifiers::default());
        assert_eq!(
            *changes.borrow(),
            [
                (true, MenuOpenChangeReason::TriggerHover),
                (false, MenuOpenChangeReason::TriggerPress)
            ]
        );
    }

    #[gpui::test]
    fn menu_modal_setting_inherits_live_menubar_setting_unless_overridden(cx: &mut TestAppContext) {
        use crate::menu::{MenuOptions, create_menu_controller};
        use crate::popups::Presentation;

        let inherited = create_menu_controller();
        let overridden = create_menu_controller();
        let (view, cx) = cx.add_window_view(|window, cx| BarView {
            options: Default::default(),
            menus: [
                ("File", inherited.clone(), None),
                ("Edit", overridden.clone(), Some(MenubarModal::Pointer)),
            ]
            .into_iter()
            .map(|(label, controller, modal)| {
                cx.new(|cx| {
                    Menu::from_options(
                        label,
                        MenuOptions {
                            controller: Some(controller),
                            presentation: Presentation::Sheet,
                            modal,
                            items: vec![MenuItem::action("save", "Save").into()],
                            ..Default::default()
                        },
                        window,
                        cx,
                    )
                })
            })
            .collect(),
            after: cx.focus_handle(),
            downs: 0,
            wheels: 0,
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| {
            assert!(inherited.menubar(cx).is_some());
            assert!(overridden.menubar(cx).is_some());
            assert_eq!(inherited.modal_setting(cx), Some(MenubarModal::Pointer));
            drop(inherited.open(Default::default(), window, cx));
        });
        crate::testing::settle(cx);
        for modal in [MenubarModal::Full, MenubarModal::None] {
            view.update(cx, |bar, cx| {
                bar.options.modal = modal;
                cx.notify();
            });
            crate::testing::settle(cx);
            cx.update(|_, cx| {
                assert!(inherited.is_open());
                assert_eq!(inherited.presentation(cx), Some(Presentation::Popover));
                assert_eq!(inherited.modal_setting(cx), Some(modal));
                assert_eq!(overridden.modal_setting(cx), Some(MenubarModal::Pointer));
            });
        }
    }

    #[gpui::test]
    fn full_modal_menubar_keeps_peer_triggers_eligible(cx: &mut TestAppContext) {
        let controller = crate::menubar::create_menubar_controller();
        let (view, cx) = bar_fixture(
            crate::menubar::MenubarOptions {
                controller: Some(controller.clone()),
                modal: MenubarModal::Full,
                ..Default::default()
            },
            &[("File", "Save"), ("Edit", "Copy")],
            cx,
        );
        crate::testing::settle(cx);
        cx.update(|w, cx| controller.focus(w, cx));
        cx.simulate_keystrokes("down");
        crate::testing::settle(cx);
        let (peer, outside) = view.read_with(cx, |view, cx| {
            (
                view.menus[1].read(cx).button_focus.clone(),
                view.after.clone(),
            )
        });
        for target in [&peer, &outside] {
            cx.update(|w, cx| target.focus(w, cx));
            crate::testing::settle(cx);
            cx.update(|w, _| assert!(peer.is_focused(w)));
            assert!(controller.is_open());
        }
    }

    #[gpui::test]
    fn only_a_full_menu_keeps_the_whole_menubar_inside(cx: &mut TestAppContext) {
        for modal in [
            MenubarModal::None,
            MenubarModal::Pointer,
            MenubarModal::Full,
        ] {
            let controller = crate::menubar::create_menubar_controller();
            let (_, cx) = bar_fixture(
                crate::menubar::MenubarOptions {
                    controller: Some(controller.clone()),
                    modal,
                    ..Default::default()
                },
                &[("File", "Save")],
                cx,
            );
            cx.update(|window, cx| controller.focus(window, cx));
            cx.simulate_keystrokes("down");
            crate::testing::settle(cx);
            assert!(controller.is_open());
            let gap = point(px(400.), px(8.));
            cx.simulate_mouse_down(gap, MouseButton::Left, Modifiers::none());
            cx.simulate_mouse_up(gap, MouseButton::Left, Modifiers::none());
            assert_eq!(controller.is_open(), modal == MenubarModal::Full);
        }
    }

    #[gpui::test]
    fn full_modal_menubar_closes_before_tab_moves_on(cx: &mut TestAppContext) {
        let controller = crate::menubar::create_menubar_controller();
        let (view, cx) = bar_fixture(
            crate::menubar::MenubarOptions {
                controller: Some(controller.clone()),
                modal: MenubarModal::Full,
                ..Default::default()
            },
            &[("File", "Save")],
            cx,
        );
        let after = view.read_with(cx, |view, _| view.after.clone());
        for key in ["tab", "shift-tab"] {
            cx.update(|window, cx| controller.focus(window, cx));
            cx.simulate_keystrokes("down");
            assert!(controller.is_open());
            cx.simulate_keystrokes(key);
            assert!(!controller.is_open());
            cx.update(|window, _| assert!(after.is_focused(window)));
        }
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn menubar_inherits_pointer_and_scroll_modality(cx: &mut TestAppContext) {
        use gpui::{ScrollDelta, ScrollEvent, ScrollSource, TouchPhase};
        for (modal, expected_downs, expected_wheels) in [
            (MenubarModal::None, 1, 1),
            (MenubarModal::Pointer, 0, 1),
            (MenubarModal::Full, 0, 0),
        ] {
            let controller = crate::menubar::create_menubar_controller();
            let (view, cx) = bar_fixture(
                crate::menubar::MenubarOptions {
                    controller: Some(controller.clone()),
                    modal,
                    ..Default::default()
                },
                &[("File", "Save")],
                cx,
            );
            cx.update(|window, cx| controller.focus(window, cx));
            cx.simulate_keystrokes("down");
            assert!(controller.is_open());
            let position = cx.debug_bounds("after-menubar").unwrap().center();
            cx.simulate_mouse_move(position, None, Modifiers::default());
            cx.simulate_event(ScrollEvent {
                position,
                delta: ScrollDelta::Lines(point(0.0, 1.0)),
                modifiers: Modifiers::default(),
                touch_phase: TouchPhase::Moved,
                source: ScrollSource::Pointer,
            });
            cx.simulate_mouse_down(position, MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_up(position, MouseButton::Left, Modifiers::default());
            assert!(!controller.is_open());
            assert_eq!(
                view.read_with(cx, |view, _| (view.downs, view.wheels)),
                (expected_downs, expected_wheels)
            );
        }
    }

    #[gpui::test]
    fn menu_close_moves_focus_past_a_trigger_disabled_while_open(cx: &mut TestAppContext) {
        struct Host {
            before: FocusHandle,
            menu: Entity<Menu>,
            after: FocusHandle,
        }

        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div()
                    .child(div().track_focus(&self.before).child("Before"))
                    .child(self.menu.clone())
                    .child(div().track_focus(&self.after).child("After"))
            }
        }

        for controlled in [false, true] {
            let (host, cx) = cx.add_window_view(|window, cx| Host {
                before: cx.focus_handle().tab_stop(true),
                menu: cx.new(|cx| {
                    Menu::new(
                        "Actions",
                        vec![MenuItem::action("copy", "Copy").into()],
                        window,
                        cx,
                    )
                }),
                after: cx.focus_handle().tab_stop(true),
            });
            let (menu, after) =
                host.read_with(cx, |host, _| (host.menu.clone(), host.after.clone()));
            cx.focus(&menu);
            cx.simulate_keystrokes("enter");
            menu.read_with(cx, |menu, _| assert!(menu.value().is_some()));
            menu.update(cx, |menu, cx| menu.set_trigger_disabled(true, cx));
            crate::testing::settle(cx);
            if controlled {
                menu.update(cx, |menu, cx| menu.set_controlled_open(false, cx));
            } else {
                cx.simulate_keystrokes("escape");
            }
            crate::testing::settle(cx);
            cx.update(|window, cx| {
                assert!(menu.read(cx).value().is_none());
                assert!(after.is_focused(window));
            });
        }
    }

    #[gpui::test]
    fn menu_preset_tab_closes_the_panel(cx: &mut TestAppContext) {
        struct Host {
            before: FocusHandle,
            menu: Entity<Menu>,
            after: FocusHandle,
        }

        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div()
                    .child(div().track_focus(&self.before).child("Previous"))
                    .child(self.menu.clone())
                    .child(div().track_focus(&self.after).child("Next"))
            }
        }

        let changes = Rc::new(RefCell::new(Vec::new()));
        let (host, cx) = cx.add_window_view(|window, cx| Host {
            before: cx.focus_handle().tab_stop(true),
            menu: cx.new(|cx| {
                Menu::new(
                    "File",
                    vec![MenuItem::action("save", "Save").into()],
                    window,
                    cx,
                )
                .on_open_change({
                    let changes = changes.clone();
                    move |open, details| {
                        if !open {
                            changes.borrow_mut().push(details.reason);
                        }
                    }
                })
            }),
            after: cx.focus_handle().tab_stop(true),
        });
        let (menu, before, after) = host.read_with(cx, |host, _| {
            (host.menu.clone(), host.before.clone(), host.after.clone())
        });
        for (key, destination) in [("tab", after), ("shift-tab", before)] {
            cx.focus(&menu);
            cx.simulate_keystrokes("down");
            menu.read_with(cx, |menu, _| assert!(menu.highlighted().is_some()));
            cx.update(|window, cx| {
                window.dispatch_keystroke(gpui::Keystroke::parse(key).unwrap(), cx);
                assert!(destination.is_focused(window));
                assert!(menu.read(cx).value().is_none());
            });
        }
        assert_eq!(*changes.borrow(), [MenuOpenChangeReason::FocusOut; 2]);
    }

    #[gpui::test]
    fn vertical_menubar_closes_toward_its_trigger(cx: &mut TestAppContext) {
        for (rtl, into, back) in [(false, "right", "left"), (true, "left", "right")] {
            let controller = crate::menubar::create_menubar_controller();
            let (_, cx) = bar_fixture(
                crate::menubar::MenubarOptions {
                    orientation: MenubarOrientation::Vertical,
                    rtl,
                    controller: Some(controller.clone()),
                    ..Default::default()
                },
                &[("File", "New")],
                cx,
            );
            cx.update(|window, cx| controller.focus(window, cx));
            cx.simulate_keystrokes(into);
            assert!(controller.is_open());
            cx.simulate_keystrokes(into);
            assert!(controller.is_open());
            cx.simulate_keystrokes(back);
            assert!(!controller.is_open());
        }
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn right_click_then_pointer_choice_toggles_checkbox(cx: &mut TestAppContext) {
        let (menu, cx) = cx.add_window_view(|window, cx| {
            Menu::new(
                "Context",
                vec![MenuItem::checkbox("grid", "Show grid", false).into()],
                window,
                cx,
            )
            .context_only()
        });
        let origin = cx.debug_bounds("menu-trigger-0").unwrap().center();
        cx.simulate_mouse_down(origin, MouseButton::Right, Modifiers::default());
        cx.simulate_mouse_up(origin, MouseButton::Right, Modifiers::default());
        let row = cx.debug_bounds("menu-item-0").unwrap().center();
        cx.simulate_click(row, Modifiers::default());
        menu.read_with(cx, |menu, _| {
            assert_eq!(
                menu.highlighted().unwrap().kind,
                MenuItemKind::Checkbox(true)
            );
        });
        cx.simulate_click(point(px(500.), px(500.)), Modifiers::default());
        menu.read_with(cx, |menu, _| assert!(menu.value().is_none()));
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    fn context_hold_opens_at_press_origin_and_cancels_on_release_or_drag(cx: &mut TestAppContext) {
        use gpui::InputEvent;
        let clock = cx.executor();
        let (menu, cx) = cx.add_window_view(|window, cx| {
            Menu::new(
                "Context",
                vec![MenuItem::action("copy", "Copy").into()],
                window,
                cx,
            )
            .context_only()
        });
        let origin = cx.debug_bounds("menu-trigger-0").unwrap().center();
        let mods = Modifiers::default();
        cx.simulate_mouse_move(origin, None, mods);
        cx.simulate_click(origin, mods);
        clock.advance_clock(Duration::from_millis(500));
        menu.read_with(cx, |menu, _| assert!(!menu.is_open()));

        cx.simulate_mouse_down(origin, MouseButton::Left, mods);
        cx.simulate_mouse_move(origin + point(px(11.), px(0.)), MouseButton::Left, mods);
        clock.advance_clock(Duration::from_millis(500));
        menu.read_with(cx, |menu, _| assert!(!menu.is_open()));
        cx.simulate_mouse_up(origin, MouseButton::Left, mods);

        cx.simulate_mouse_down(origin, MouseButton::Left, mods);
        while clock.tick() {}
        clock.advance_clock(Duration::from_millis(499));
        menu.read_with(cx, |menu, _| assert!(!menu.is_open()));
        clock.advance_clock(Duration::from_millis(1));
        while clock.tick() {}
        cx.simulate_mouse_up(origin, MouseButton::Left, mods);
        menu.read_with(cx, |menu, _| {
            assert!(!menu.is_open());
        });

        let touch = |phase, position, window: &mut Window, cx: &mut App| {
            window.dispatch_event(
                gpui::TouchEvent {
                    id: gpui::TouchId(1),
                    phase,
                    position,
                    ..Default::default()
                }
                .to_platform_input(),
                cx,
            );
        };
        cx.update(|window, cx| touch(gpui::TouchPhase::Started, origin, window, cx));
        while clock.tick() {}
        clock.advance_clock(Duration::from_millis(501));
        while clock.tick() {}
        menu.read_with(cx, |menu, _| assert!(menu.is_open()));
        cx.update(|window, cx| touch(gpui::TouchPhase::Ended, origin, window, cx));
        menu.read_with(cx, |menu, _| {
            assert!(menu.is_open());
            assert_eq!(menu.state.point(), Some(origin));
        });
        cx.simulate_keystrokes("escape");
        menu.read_with(cx, |menu, _| assert!(!menu.is_open()));
        cx.update(|window, cx| {
            touch(gpui::TouchPhase::Started, origin, window, cx);
            touch(
                gpui::TouchPhase::Moved,
                origin + point(px(40.), px(0.)),
                window,
                cx,
            );
        });
        while clock.tick() {}
        clock.advance_clock(Duration::from_millis(501));
        while clock.tick() {}
        menu.read_with(cx, |menu, _| assert!(!menu.is_open()));
        cx.update(|window, cx| {
            touch(
                gpui::TouchPhase::Ended,
                origin + point(px(40.), px(0.)),
                window,
                cx,
            );
        });
    }

    #[gpui::test]
    fn shortcut_and_agent_invoke_the_same_nested_action(cx: &mut TestAppContext) {
        use crate::shortcuts::{ShortcutContext, create_shortcuts};
        use gpui::Keystroke;

        let registry = cx.update(create_shortcuts);
        let (menu, cx) = cx.add_window_view(|window, cx| {
            Menu::new(
                "File",
                vec![
                    MenuItem::submenu(
                        "options",
                        "Options",
                        vec![MenuItem::action("copy", "Copy").into()],
                    )
                    .into(),
                ],
                window,
                cx,
            )
        });
        let events = Rc::new(RefCell::new(Vec::new()));
        cx.update(|_, cx| {
            let events = events.clone();
            cx.subscribe(&menu, move |_, selection: &MenuSelection, _| {
                events.borrow_mut().push(selection.clone());
            })
            .detach();
        });
        menu.update(cx, |menu, cx| {
            menu.register_shortcut(
                &["File", "options", "copy"],
                "mod+c",
                ShortcutPlatform::Other,
                &registry,
                ShortcutOptions::default(),
                cx,
            )
            .unwrap();
        });
        cx.update(|window, cx| {
            assert!(Shortcuts::dispatch(
                &registry,
                &KeyDownEvent {
                    keystroke: Keystroke::parse("ctrl-c").unwrap(),
                    is_held: false,
                    prefer_character_input: false,
                },
                ShortcutContext::default(),
                window,
                cx
            ));
        });
        menu.update(cx, |menu, cx| {
            assert!(!menu.is_open());
            assert!(menu.apply("select", &[json!("Copy")], cx).is_err());
            menu.apply("setOpen", &[json!(true)], cx).unwrap();
            menu.apply("select", &[json!("Options")], cx).unwrap();
            assert_eq!(menu.inspect().items, ["Copy"]);
            menu.apply("select", &[json!("Copy")], cx).unwrap();
            assert!(!menu.is_open());
        });
        let events = events.borrow();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].path, events[1].path);
        assert_eq!(events[0].source, MenuSource::Keyboard);
        assert_eq!(events[1].source, MenuSource::Agent);
    }
}
