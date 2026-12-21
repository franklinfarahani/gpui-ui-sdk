//! Native popup menus, application menubars, navigation menus and editor suggestions.

use crate::agent::{Control, State, item_index};
use crate::direct_manipulation::{BindHoldOptions, PressBinding, PressEvent, bind_hold};
use crate::kernel::{ChangeReason, InputEvent, Scope};
use crate::menubar::{
    Member as BarMember, MenubarApi, MenubarInstance, MenubarMember, MenubarMemberClose,
    MenubarMemberFocus, MenubarMemberOpen, MenubarModal, MenubarOrientation,
};
use crate::navigation::{Item, Orientation};
use crate::overlays::{DialogPanels, PanelOwner};
use crate::platform::ShortcutPlatform;
use crate::shortcuts::{ShortcutId, ShortcutOptions, Shortcuts, shortcut_of};
use crate::text::Typeahead;
use gpui::{
    AccessibleAction, Anchor, Animation, AnimationExt, AnyWindowHandle, App, Bounds, ClickEvent,
    Context, Entity, EventEmitter, FocusHandle, Focusable, KeyDownEvent, MouseButton, Pixels,
    Point, Role, ScrollHandle, SharedString, Task, Toggled, Window, anchored, deferred, div, point,
    prelude::*, px, rgb,
};
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    future::Future,
    pin::Pin,
    rc::{Rc, Weak},
    time::Duration,
};
use web_time::Instant;

mod trigger;
pub use trigger::*;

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
    pub close_on_select: bool,
    /// Row behavior and initial state.
    pub kind: MenuItemKind,
}

impl MenuItem {
    /// Creates an enabled command that closes on selection.
    pub fn action(value: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            disabled: false,
            close_on_select: true,
            kind: MenuItemKind::Action,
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
}

impl From<MenuItem> for MenuEntry {
    fn from(item: MenuItem) -> Self {
        Self::Item(item)
    }
}

/// A top-level trigger in a menubar or navigation menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuSection {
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
    pub fn new(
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

#[derive(Debug)]
struct PendingAction {
    id: u64,
    remaining: usize,
    dismiss_session: Option<u64>,
    completion: Option<futures_channel::oneshot::Sender<Result<(), String>>>,
}

/// A change to the open root panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuOpenChanged(pub Option<SharedString>);

/// An input request for a controlled navigation menu's owner to accept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavigationValueRequested(pub Option<SharedString>);

/// View configuration shared by the menu variants.
#[derive(Clone, Copy, Debug)]
pub struct MenuOptions {
    /// Root trigger orientation for menubars and navigation menus.
    pub orientation: Orientation,
    /// Whether arrow navigation wraps.
    pub wrap: bool,
    /// Whether horizontal directions and submenu placement are mirrored.
    pub rtl: bool,
    /// Whether hovering a navigation trigger opens its panel.
    pub open_on_hover: bool,
}

impl Default for MenuOptions {
    fn default() -> Self {
        Self {
            orientation: Orientation::Horizontal,
            wrap: true,
            rtl: false,
            open_on_hover: true,
        }
    }
}

#[derive(Debug, Clone)]
struct Row {
    item: MenuItem,
    children: Vec<PanelRow>,
}

#[derive(Debug, Clone)]
enum PanelRow {
    Item(usize),
    Heading(SharedString),
    Separator,
}

const NAVIGATION_TRANSITION: Duration = Duration::from_millis(150);

fn navigation_link_opens_elsewhere(event: &ClickEvent) -> bool {
    let modifiers = event.modifiers();
    modifiers.platform
        || modifiers.control
        || modifiers.shift
        || modifiers.alt
        || matches!(event, ClickEvent::Mouse(event) if event.up.button == MouseButton::Middle)
}

#[derive(Debug)]
struct NavigationExit {
    bounds: Bounds<Pixels>,
    forward: Option<bool>,
    _finish: Task<()>,
}

type NavigationBounds = Rc<Cell<Option<(usize, Bounds<Pixels>)>>>;
type Geometry = Rc<RefCell<HashMap<usize, Bounds<Pixels>>>>;

fn build_panel(entries: Vec<MenuEntry>, rows: &mut Vec<Row>) -> Vec<PanelRow> {
    let mut result = Vec::new();
    for entry in entries {
        match entry {
            MenuEntry::Item(mut item) => {
                let children = match &mut item.kind {
                    MenuItemKind::Submenu(entries) => build_panel(std::mem::take(entries), rows),
                    _ => Vec::new(),
                };
                result.push(PanelRow::Item(rows.len()));
                rows.push(Row { item, children });
            }
            MenuEntry::Group(label, items) => {
                result.extend(label.map(PanelRow::Heading));
                result.extend(build_panel(items, rows));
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

/// A button- or context-triggered command menu.
pub type Menu = MenuView<0>;
/// A navigation landmark containing links and expandable sections.
pub type NavigationMenu = MenuView<2>;

/// The shared GPUI view behind [Menu] and [`NavigationMenu`].
pub struct MenuView<const MODE: u8> {
    label: SharedString,
    sections: Vec<MenuSection>,
    panels: Vec<Vec<PanelRow>>,
    rows: Vec<Row>,
    options: MenuOptions,
    focus: FocusHandle,
    root: usize,
    open: bool,
    trail: Vec<usize>,
    active: Option<usize>,
    pointer_origin: Option<Point<Pixels>>,
    geometry: Geometry,
    scroll: HashMap<usize, ScrollHandle>,
    hover_close: Option<Task<()>>,
    submenu_hover: Option<(usize, Task<()>)>,
    opened_by_hover: bool,
    search: Typeahead,
    epoch: Instant,
    context_only: bool,
    context_hold: Option<Entity<PressBinding>>,
    shortcuts: HashMap<usize, (String, ShortcutPlatform)>,
    current_page: Option<SharedString>,
    async_action: Option<MenuActionHandler>,
    async_select: HashMap<Vec<SharedString>, MenuSelectHandler>,
    pending_actions: HashMap<usize, PendingAction>,
    action_errors: HashMap<usize, SharedString>,
    next_action: u64,
    open_session: u64,
    controlled_value: bool,
    pending_navigation_entry: Option<usize>,
    pending_link: Option<usize>,
    pending_navigation_hover: Option<usize>,
    navigation_forward: Option<bool>,
    navigation_panel_focus: Option<(FocusHandle, AnyWindowHandle)>,
    navigation_layout: NavigationBounds,
    navigation_exits: HashMap<usize, NavigationExit>,
    navigation_hover_open: Option<(usize, Task<()>)>,
    menubar: Weak<MenubarInstance>,
    menubar_trigger: Rc<Cell<Option<Bounds<Pixels>>>>,
    menubar_panel: Rc<Cell<Option<Bounds<Pixels>>>>,
    menubar_modal: Option<MenubarModal>,
    window: AnyWindowHandle,
}

impl<const MODE: u8> std::fmt::Debug for MenuView<MODE> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MenuView")
            .field("label", &self.label)
            .field("sections", &self.sections)
            .field("panels", &self.panels)
            .field("rows", &self.rows)
            .field("options", &self.options)
            .field("focus", &self.focus)
            .field("root", &self.root)
            .field("open", &self.open)
            .field("trail", &self.trail)
            .field("active", &self.active)
            .field("pointer_origin", &self.pointer_origin)
            .field("geometry", &self.geometry)
            .field("scroll", &self.scroll)
            .field("hover_close", &self.hover_close)
            .field("submenu_hover", &self.submenu_hover)
            .field("opened_by_hover", &self.opened_by_hover)
            .field("search", &self.search)
            .field("epoch", &self.epoch)
            .field("context_only", &self.context_only)
            .field("context_hold", &self.context_hold)
            .field("shortcuts", &self.shortcuts)
            .field("current_page", &self.current_page)
            .field("pending_actions", &self.pending_actions)
            .field("action_errors", &self.action_errors)
            .field("next_action", &self.next_action)
            .field("open_session", &self.open_session)
            .field("controlled_value", &self.controlled_value)
            .field("pending_navigation_entry", &self.pending_navigation_entry)
            .field("pending_link", &self.pending_link)
            .field("pending_navigation_hover", &self.pending_navigation_hover)
            .field("navigation_forward", &self.navigation_forward)
            .field("navigation_panel_focus", &self.navigation_panel_focus)
            .field("navigation_layout", &self.navigation_layout)
            .field("navigation_exits", &self.navigation_exits)
            .field("navigation_hover_open", &self.navigation_hover_open)
            .finish_non_exhaustive()
    }
}

impl<const MODE: u8> EventEmitter<MenuSelection> for MenuView<MODE> {}
impl<const MODE: u8> EventEmitter<MenuOpenChanged> for MenuView<MODE> {}
impl<const MODE: u8> EventEmitter<NavigationValueRequested> for MenuView<MODE> {}

impl<const MODE: u8> Focusable for MenuView<MODE> {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Menu {
    /// Creates a button-triggered menu. The same area accepts context invocation.
    pub fn new(
        label: impl Into<SharedString>,
        items: Vec<MenuEntry>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let label = label.into();
        Self::build(
            label.clone(),
            vec![MenuSection::new(label.clone(), label, items)],
            window,
            cx,
        )
    }

    /// Uses the labelled area as a context trigger. Right-click, a long press, and Shift+F10 open it.
    #[must_use]
    pub fn context_only(mut self) -> Self {
        self.context_only = true;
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
        self.focus.focus(window, cx);
        self.open_root(0, None, Some(position), cx);
    }
}

impl NavigationMenu {
    /// Creates navigation sections and direct links.
    pub fn new(
        label: impl Into<SharedString>,
        sections: Vec<MenuSection>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::build(label.into(), sections, window, cx)
    }

    /// Starts with the named section open if it has an enabled panel.
    #[must_use]
    pub fn with_default_value(mut self, value: &str) -> Self {
        if let Some(index) = self
            .sections
            .iter()
            .position(|section| section.value.as_ref() == value)
            && self.has_panel(index)
        {
            self.root = index;
            self.open = true;
        }
        self
    }

    /// Leaves value changes to the owner, which receives [`NavigationValueRequested`].
    /// Use [`Self::with_default_value`] to supply an initial value.
    #[must_use]
    pub fn with_controlled_value(mut self) -> Self {
        self.controlled_value = true;
        self
    }

    /// Applies the owner's value. Invalid values leave the open panel unchanged.
    pub fn set_value(
        &mut self,
        value: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(value) = value else {
            self.pending_navigation_entry = None;
            self.pending_navigation_hover = None;
            self.close_root(cx);
            if let Some(index) = self.pending_link.take() {
                self.root = index;
                cx.notify();
            }
            return true;
        };
        let Some(index) = self
            .sections
            .iter()
            .enumerate()
            .find_map(|(index, section)| {
                (section.value.as_ref() == value && self.has_panel(index)).then_some(index)
            })
        else {
            return false;
        };
        self.pending_link = None;
        let enter = self.pending_navigation_entry.take() == Some(index)
            && self.root == index
            && self.focus.is_focused(window);
        let hover = self.pending_navigation_hover.take() == Some(index);
        if enter || !self.open || self.root != index {
            self.show_root(index, enter.then_some(true), None, cx);
            self.opened_by_hover = hover && !enter;
        }
        if enter
            && self.active.is_some()
            && let Some((panel_focus, _)) = &self.navigation_panel_focus
        {
            panel_focus.focus(window, cx);
        }
        true
    }

    /// Identifies the current destination for styling and accessibility.
    pub fn set_current_page(&mut self, value: Option<SharedString>, cx: &mut Context<Self>) {
        self.current_page = value;
        cx.notify();
    }
}

impl<const MODE: u8> MenuView<MODE> {
    fn build(
        label: SharedString,
        mut sections: Vec<MenuSection>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle().tab_stop(true);
        if MODE == 2 {
            cx.on_focus_out(&focus, window, |this, _, _, cx| this.close(cx))
                .detach();
        } else {
            cx.on_blur(&focus, window, |this, _, cx| {
                if let Some(bar) = this.menubar.upgrade() {
                    bar.release(cx.entity_id());
                    if this.open
                        && this.menubar_modal.or(Some(bar.state().modal))
                            == Some(MenubarModal::Full)
                    {
                        let focus = this.focus.clone();
                        let window = this.window;
                        cx.defer(move |cx| {
                            let _ = window.update(cx, |_, window, cx| focus.focus(window, cx));
                        });
                        return;
                    }
                }
                this.close(cx);
            })
            .detach();
            cx.on_focus_in(&focus, window, |this, _, cx| {
                if let Some(bar) = this.menubar.upgrade() {
                    bar.remember(cx.entity_id(), cx);
                }
            })
            .detach();
        }
        cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                this.close(cx);
            }
        })
        .detach();
        let mut rows = Vec::new();
        let panels = sections
            .iter_mut()
            .map(|section| build_panel(std::mem::take(&mut section.items), &mut rows))
            .collect();
        let root = sections
            .iter()
            .position(|section| !section.disabled)
            .unwrap_or(0);
        Self {
            label,
            sections,
            panels,
            rows,
            options: MenuOptions {
                wrap: MODE != 2,
                ..MenuOptions::default()
            },
            focus,
            root,
            open: false,
            trail: Vec::new(),
            active: None,
            pointer_origin: None,
            geometry: Rc::default(),
            scroll: HashMap::new(),
            hover_close: None,
            submenu_hover: None,
            opened_by_hover: false,
            search: Typeahead::default(),
            epoch: Instant::now(),
            context_only: false,
            context_hold: None,
            shortcuts: HashMap::new(),
            current_page: None,
            async_action: None,
            async_select: HashMap::new(),
            pending_actions: HashMap::new(),
            action_errors: HashMap::new(),
            next_action: 0,
            open_session: 0,
            controlled_value: false,
            pending_navigation_entry: None,
            pending_link: None,
            pending_navigation_hover: None,
            navigation_forward: None,
            navigation_panel_focus: (MODE == 2)
                .then(|| (cx.focus_handle(), window.window_handle())),
            navigation_layout: Rc::default(),
            navigation_exits: HashMap::new(),
            navigation_hover_open: None,
            menubar: Weak::new(),
            menubar_trigger: Rc::default(),
            menubar_panel: Rc::default(),
            menubar_modal: None,
            window: window.window_handle(),
        }
    }

    /// Configures direction, orientation, wrapping and hover at construction.
    #[must_use]
    pub fn with_options(mut self, options: MenuOptions) -> Self {
        self.options = options;
        self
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

    /// Reports whether an item action is still running.
    #[must_use]
    pub fn action_pending(&self, path: &[&str]) -> bool {
        self.action_row(path)
            .is_some_and(|id| self.pending_actions.contains_key(&id))
    }

    /// Returns the latest failure for the item, until its next activation.
    #[must_use]
    pub fn action_error(&self, path: &[&str]) -> Option<&SharedString> {
        self.action_errors.get(&self.action_row(path)?)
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
        self.open.then(|| &self.sections[self.root].value)
    }

    /// Returns the current keyboard or pointer highlight.
    #[must_use]
    pub fn highlighted(&self) -> Option<&MenuItem> {
        self.active.map(|id| &self.rows[id].item)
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
        if self.menubar.upgrade().is_some() {
            self.open_root(index, Some(true), None, cx);
            if self.open && self.root == index {
                self.focus.focus(window, cx);
                true
            } else {
                false
            }
        } else {
            self.focus.focus(window, cx);
            self.open_root(index, Some(true), None, cx);
            true
        }
    }

    /// Registers a shortcut to open a section or invoke an enabled item by its value path.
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
        Some(registry.update(cx, |registry, _| {
            registry.register(
                keys,
                move |_, window, cx| {
                    _ = view.update(cx, |this, cx| {
                        if let Some((&id, ancestors)) = trail.split_last()
                            && !matches!(this.rows[id].item.kind, MenuItemKind::Submenu(_))
                        {
                            this.commit(root, ancestors, id, MenuSource::Keyboard, cx);
                        } else {
                            this.focus.focus(window, cx);
                            this.open_root(root, Some(true), None, cx);
                            this.trail.clone_from(&trail);
                            let first = items(this.panel(this.trail.len())).next();
                            this.active = first;
                        }
                    });
                },
                options,
            )
        }))
    }

    fn shortcut(&self, target: usize) -> Option<crate::shortcuts::ShortcutInfo> {
        let (keys, platform) = self.shortcuts.get(&target)?;
        shortcut_of(Some(keys), *platform)
    }

    /// Dismisses all open panels.
    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.pending_link = None;
        self.pending_navigation_entry = None;
        self.pending_navigation_hover = None;
        self.navigation_hover_open = None;
        if self.controlled_value && self.open {
            cx.emit(NavigationValueRequested(None));
        } else {
            self.close_root(cx);
        }
    }

    fn close_root(&mut self, cx: &mut Context<Self>) {
        self.navigation_hover_open = None;
        if self.open {
            self.exit_navigation_panel(None, cx);
            if let Some((panel_focus, window)) = self.navigation_panel_focus.clone() {
                let trigger_focus = self.focus.clone();
                cx.defer(move |cx| {
                    _ = window.update(cx, |_, window, cx| {
                        if panel_focus.is_focused(window) {
                            trigger_focus.focus(window, cx);
                        }
                    });
                });
            }
            self.open = false;
            if let Some(bar) = self.menubar.upgrade() {
                bar.changed(cx.entity_id(), false, cx);
            }
            self.navigation_forward = None;
            self.hover_close = None;
            self.submenu_hover = None;
            self.trail.clear();
            self.active = None;
            self.pointer_origin = None;
            self.search.reset();
            cx.emit(MenuOpenChanged(None));
            cx.notify();
        }
    }

    /// Closes this section if it is still open. Returns whether it closed.
    pub fn close_section(&mut self, value: &str, cx: &mut Context<Self>) -> bool {
        if self.value().is_some_and(|open| open.as_ref() == value) {
            self.close(cx);
            true
        } else {
            false
        }
    }

    fn has_panel(&self, index: usize) -> bool {
        self.sections
            .get(index)
            .is_some_and(|section| !section.disabled)
            && (MODE != 2 || !self.panels[index].is_empty())
    }

    fn open_root(
        &mut self,
        index: usize,
        first: Option<bool>,
        position: Option<Point<Pixels>>,
        cx: &mut Context<Self>,
    ) {
        self.open_root_with_event(index, first, position, None, cx);
    }

    fn open_root_with_event(
        &mut self,
        index: usize,
        first: Option<bool>,
        position: Option<Point<Pixels>>,
        event: Option<InputEvent>,
        cx: &mut Context<Self>,
    ) {
        if !self.has_panel(index) {
            return;
        }
        if let Some(bar) = self.menubar.upgrade()
            && !bar.opening(cx.entity_id(), event, cx)
        {
            return;
        }
        if self.controlled_value && (!self.open || self.root != index) {
            cx.emit(NavigationValueRequested(Some(
                self.sections[index].value.clone(),
            )));
        } else {
            self.show_root(index, first, position, cx);
        }
    }

    fn show_root(
        &mut self,
        index: usize,
        first: Option<bool>,
        position: Option<Point<Pixels>>,
        cx: &mut Context<Self>,
    ) {
        self.navigation_hover_open = None;
        self.hover_close = None;
        self.submenu_hover = None;
        self.opened_by_hover = false;
        let changed = !self.open || self.root != index;
        if changed {
            self.navigation_forward = (MODE == 2 && self.open).then_some(index > self.root);
            if self.open {
                self.exit_navigation_panel(self.navigation_forward, cx);
            }
            self.navigation_exits.remove(&index);
            self.open_session += 1;
        }
        self.root = index;
        self.open = true;
        if let Some(bar) = self.menubar.upgrade() {
            bar.changed(cx.entity_id(), true, cx);
        }
        self.trail.clear();
        self.active = first.and_then(|first| {
            let mut rows = items(&self.panels[index]);
            if first { rows.next() } else { rows.next_back() }
        });
        self.pointer_origin = position;
        self.search.reset();
        if changed {
            cx.emit(MenuOpenChanged(Some(self.sections[index].value.clone())));
        }
        cx.notify();
    }

    fn panel(&self, depth: usize) -> &[PanelRow] {
        match depth {
            0 => &self.panels[self.root],
            _ => &self.rows[self.trail[depth - 1]].children,
        }
    }

    fn press_root(
        &mut self,
        index: usize,
        source: MenuSource,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.sections[index].disabled
            || self
                .menubar
                .upgrade()
                .is_some_and(|bar| bar.state().disabled)
        {
            return;
        }
        self.navigation_hover_open = None;
        self.pending_navigation_entry = None;
        self.pending_navigation_hover = None;
        let in_menubar = self.menubar.upgrade().is_some();
        if !in_menubar || self.open && self.root == index {
            self.focus.focus(window, cx);
        }
        if self.open && self.root == index {
            if self.opened_by_hover && source == MenuSource::Pointer {
                self.opened_by_hover = false;
                self.hover_close = None;
            } else {
                self.close(cx);
            }
        } else if self.has_panel(index) {
            self.open_root(
                index,
                (source != MenuSource::Pointer).then_some(true),
                None,
                cx,
            );
            if in_menubar && self.open && self.root == index {
                self.focus.focus(window, cx);
            }
            if source != MenuSource::Pointer
                && self.open
                && self.root == index
                && self.active.is_some()
                && let Some((panel_focus, _)) = &self.navigation_panel_focus
            {
                panel_focus.focus(window, cx);
            }
        } else if MODE == 2 {
            cx.emit(MenuSelection {
                path: vec![self.sections[index].value.clone()],
                checked: None,
                source,
            });
            if self.open {
                self.dismiss_link_after_selection(Some(index), cx);
            } else {
                self.root = index;
            }
            cx.notify();
        }
    }

    fn dismiss_link_after_selection(&self, trigger: Option<usize>, cx: &mut Context<Self>) {
        let session = self.open_session;
        let view = cx.weak_entity();
        cx.defer(move |cx| {
            _ = view.update(cx, |this, cx| {
                if this.open && this.open_session == session {
                    this.close(cx);
                    if !this.open
                        && let Some(index) = trigger
                    {
                        this.root = index;
                        cx.notify();
                    }
                }
            });
        });
    }

    fn hover_row(&mut self, depth: usize, id: usize, window: &Window, cx: &mut Context<Self>) {
        if !self.open
            || depth > self.trail.len()
            || !items(self.panel(depth)).any(|item| item == id)
        {
            return;
        }
        if self.trail.get(depth) == Some(&id) {
            return;
        }
        self.submenu_hover = None;
        self.trail.truncate(depth);
        self.active = Some(id);
        let item = &self.rows[id].item;
        if matches!(item.kind, MenuItemKind::Submenu(_)) && !item.disabled {
            let delay = cx.background_executor().timer(Duration::from_millis(100));
            self.submenu_hover = Some((
                id,
                cx.spawn_in(window, async move |view, cx| {
                    delay.await;
                    _ = view.update_in(cx, |this, _, cx| {
                        if this.open && this.trail.len() == depth && this.active == Some(id) {
                            this.trail.push(id);
                            this.active = None;
                            cx.notify();
                        }
                    });
                }),
            ));
        }
        self.search.reset();
        cx.notify();
    }

    fn activate(&mut self, depth: usize, id: usize, source: MenuSource, cx: &mut Context<Self>) {
        if !self.open
            || depth > self.trail.len()
            || !items(self.panel(depth)).any(|item| item == id)
            || self.rows[id].item.disabled
            || self.pending_actions.contains_key(&id)
        {
            return;
        }
        self.submenu_hover = None;
        self.trail.truncate(depth);
        self.active = Some(id);
        if matches!(self.rows[id].item.kind, MenuItemKind::Submenu(_)) {
            self.trail.push(id);
            let first = items(self.panel(depth + 1)).next();
            self.active = first;
            self.search.reset();
            cx.notify();
            return;
        }

        let trail = self.trail.clone();
        self.commit(self.root, &trail, id, source, cx);
    }

    fn item_path(&self, root: usize, trail: &[usize], id: usize) -> Vec<SharedString> {
        let mut path = vec![self.sections[root].value.clone()];
        path.extend(
            trail
                .iter()
                .chain(std::iter::once(&id))
                .map(|&row| self.rows[row].item.value.clone()),
        );
        path
    }

    fn commit(
        &mut self,
        root: usize,
        trail: &[usize],
        id: usize,
        source: MenuSource,
        cx: &mut Context<Self>,
    ) {
        if self.pending_actions.contains_key(&id) {
            return;
        }
        self.action_errors.remove(&id);
        let checked = match &mut self.rows[id].item.kind {
            MenuItemKind::Checkbox(checked) => {
                *checked = !*checked;
                Some(*checked)
            }
            MenuItemKind::Radio { group, .. } => {
                let group = group.clone();
                let panel = trail
                    .last()
                    .map_or(&self.panels[root], |&parent| &self.rows[parent].children);
                let siblings = items(panel).collect::<Vec<_>>();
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
        let path = self.item_path(root, trail, id);
        let selection = MenuSelection {
            path,
            checked,
            source,
        };
        let mut prevented = false;
        let mut futures = Vec::new();
        if let Some(select) = self.async_select.get(&selection.path) {
            futures.push(select(&selection, &mut prevented));
        }
        if !prevented && let Some(action) = &self.async_action {
            futures.push(action(&selection));
        }
        cx.emit(selection);
        let dismiss_session =
            (!prevented && self.rows[id].item.close_on_select && self.open && self.root == root)
                .then_some(self.open_session);
        if futures.is_empty() {
            if dismiss_session.is_some() {
                if MODE == 2 && matches!(self.rows[id].item.kind, MenuItemKind::Action) {
                    self.dismiss_link_after_selection(None, cx);
                } else {
                    self.close(cx);
                }
            }
        } else {
            let action = self.next_action;
            self.next_action += 1;
            self.pending_actions.insert(
                id,
                PendingAction {
                    id: action,
                    remaining: futures.len(),
                    completion: None,
                    dismiss_session,
                },
            );
            for future in futures {
                cx.spawn(async move |view, cx| {
                    let result = future.await;
                    _ = view.update(cx, |this, cx| this.finish_action(id, action, result, cx));
                })
                .detach();
            }
        }
        cx.notify();
    }

    fn finish_action(
        &mut self,
        row: usize,
        action: u64,
        result: Result<(), SharedString>,
        cx: &mut Context<Self>,
    ) {
        let Some(pending) = self
            .pending_actions
            .get_mut(&row)
            .filter(|pending| pending.id == action)
        else {
            return;
        };
        pending.remaining -= 1;
        if result.is_ok() && pending.remaining != 0 {
            return;
        }
        if let Some(send) = pending.completion.take() {
            let _ = send.send(result.clone().map_err(|err| err.to_string()));
        }
        let dismiss_session = pending.dismiss_session;
        self.pending_actions.remove(&row);
        match result {
            Err(error) => {
                self.action_errors.insert(row, error);
            }
            Ok(()) if dismiss_session == Some(self.open_session) => self.close(cx),
            Ok(()) => {}
        }
        cx.notify();
    }

    fn move_root(&mut self, key: &str, cx: &mut Context<Self>) {
        let indices = self
            .sections
            .iter()
            .enumerate()
            .filter_map(|(id, section)| (!section.disabled).then_some(id))
            .collect::<Vec<_>>();
        let target = match key {
            "home" => indices.first().copied(),
            "end" => indices.last().copied(),
            _ => step(
                &indices,
                Some(self.root),
                matches!(key, "right" | "down"),
                self.options.wrap,
            ),
        };
        if let Some(index) = target.filter(|&index| index != self.root) {
            self.pending_navigation_entry = None;
            if self.open && self.has_panel(index) {
                self.open_root(index, (MODE != 2).then_some(true), None, cx);
            } else {
                self.close(cx);
                if self.open {
                    self.pending_link = Some(index);
                } else {
                    self.root = index;
                    cx.notify();
                }
            }
        }
    }

    fn enter_from_trigger(&mut self, first: bool, cx: &mut Context<Self>) {
        if self.controlled_value && !self.open {
            self.pending_navigation_entry = Some(self.root);
        }
        self.open_root(self.root, Some(first), None, cx);
    }

    fn key_down(
        &mut self,
        event: &KeyDownEvent,
        tab_origin: Option<&FocusHandle>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.sections.is_empty() {
            return;
        }
        let stroke = &event.keystroke;
        let modifiers = stroke.modifiers;
        if modifiers.control
            || modifiers.alt
            || modifiers.platform
            || modifiers.function
            || (MODE == 2 && modifiers.shift && stroke.key != "tab")
        {
            return;
        }
        self.navigation_hover_open = None;
        self.pending_navigation_hover = None;
        self.hover_close = None;
        self.submenu_hover = None;
        self.opened_by_hover = false;
        let menubar = self.menubar.upgrade();
        let rtl = menubar.as_ref().is_some_and(|bar| bar.rtl()) || self.options.rtl;
        let key = match (stroke.key.as_str(), rtl) {
            ("left", true) => "right",
            ("right", true) => "left",
            (key, _) => key,
        };
        if let Some(bar) = &menubar {
            let id = cx.entity_id();
            let vertical = bar.state().orientation == MenubarOrientation::Vertical;
            let disabled = bar.state().disabled || self.sections[self.root].disabled;
            if !self.open {
                if MenubarApi::trigger_key(bar, id, key, event, window, cx) {
                    window.prevent_default();
                    cx.stop_propagation();
                    return;
                }
                let first = if vertical {
                    key == "right"
                } else {
                    key == "down"
                };
                let last = !vertical && key == "up";
                if !disabled && (first || last) {
                    self.enter_from_trigger(!last, cx);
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
                    && self.active.is_some_and(|id| {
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
            } else if key == "tab"
                && self.menubar_modal.unwrap_or(bar.state().modal) == MenubarModal::Full
            {
                window.prevent_default();
                cx.stop_propagation();
                return;
            }
        }
        let root_arrow = match self.options.orientation {
            Orientation::Vertical => matches!(key, "up" | "down"),
            Orientation::Horizontal => matches!(key, "left" | "right"),
            Orientation::Both => matches!(key, "left" | "right" | "up" | "down"),
        };
        if key == "tab" {
            if let Some(origin) = tab_origin {
                origin.focus(window, cx);
                self.close(cx);
                DialogPanels::tab_from_trigger(&self.focus, event, window, cx);
                return;
            }
            if MODE == 0 && self.open {
                self.close(cx);
                if modifiers.shift {
                    window.focus_prev(cx);
                } else {
                    window.focus_next(cx);
                }
                window.prevent_default();
                cx.stop_propagation();
                return;
            }
            if MODE == 2 && self.open {
                let panel = items(self.panel(self.trail.len())).collect::<Vec<_>>();
                if let Some(id) = step(&panel, self.active, !modifiers.shift, false)
                    && Some(id) != self.active
                {
                    self.active = Some(id);
                    if let Some((panel_focus, _)) = &self.navigation_panel_focus {
                        panel_focus.focus(window, cx);
                    }
                    cx.notify();
                    window.prevent_default();
                    cx.stop_propagation();
                    return;
                }
            }
            if let Some((panel_focus, _)) = &self.navigation_panel_focus
                && panel_focus.is_focused(window)
            {
                self.focus.focus(window, cx);
            }
            self.close(cx);
            return;
        }
        if !self.open {
            match key {
                "space" if MODE == 2 && !self.has_panel(self.root) => return,
                "enter" | "space" if !self.context_only => {
                    self.press_root(self.root, MenuSource::Keyboard, window, cx)
                }
                "f10" if MODE == 0 && modifiers.shift => self.open_root(0, Some(true), None, cx),
                "menu" if MODE == 0 => self.open_root(0, Some(true), None, cx),
                "down" | "up"
                    if MODE == 0
                        || (self.options.orientation != Orientation::Vertical
                            && (MODE != 2 || key == "down")) =>
                {
                    if self.context_only || !self.has_panel(self.root) {
                        return;
                    }
                    self.enter_from_trigger(key == "down", cx);
                }
                "right"
                    if MODE != 0
                        && self.options.orientation == Orientation::Vertical
                        && self.has_panel(self.root) =>
                {
                    self.enter_from_trigger(true, cx);
                }
                _ if MODE != 0 && (root_arrow || matches!(key, "home" | "end")) => {
                    self.move_root(key, cx)
                }
                _ => return,
            }
        } else {
            let depth = self.trail.len();
            match key {
                "escape" | "left" if depth > 0 => {
                    self.active = self.trail.pop();
                    self.search.reset();
                }
                "escape" => self.close(cx),
                "right"
                    if self.active.is_some_and(|id| {
                        matches!(self.rows[id].item.kind, MenuItemKind::Submenu(_))
                    }) =>
                {
                    if let Some(id) = self.active {
                        self.activate(depth, id, MenuSource::Keyboard, cx);
                    }
                }
                _ if MODE == 2
                    && depth == 0
                    && self.active.is_none()
                    && (root_arrow || matches!(key, "home" | "end")) =>
                {
                    self.move_root(key, cx);
                }
                "enter" | "space" | "down" | "right"
                    if MODE == 2 && depth == 0 && self.active.is_none() =>
                {
                    let first = items(self.panel(0)).next();
                    self.active = first;
                }
                "left" | "up" if MODE == 2 && depth == 0 && self.active.is_none() => return,
                "left" | "right" if MODE == 2 => {
                    let panel = items(self.panel(depth)).collect::<Vec<_>>();
                    if let Some(id) = step(&panel, self.active, key == "right", self.options.wrap) {
                        self.active = Some(id);
                    }
                }
                "left" | "right" if MODE != 0 && root_arrow => self.move_root(key, cx),
                "up" | "down" | "home" | "end" => {
                    let indices = items(self.panel(depth)).collect::<Vec<_>>();
                    self.active = match key {
                        "home" => indices.first().copied(),
                        "end" => indices.last().copied(),
                        _ => step(&indices, self.active, key == "down", self.options.wrap),
                    };
                    self.search.reset();
                }
                "space"
                    if MODE == 2
                        && self.active.is_some_and(|id| {
                            matches!(self.rows[id].item.kind, MenuItemKind::Action)
                        }) =>
                {
                    return;
                }
                "enter" | "space"
                    if key == "enter" || !self.search.active(self.epoch.elapsed()) =>
                {
                    if let Some(id) = self.active {
                        self.activate(depth, id, MenuSource::Keyboard, cx);
                    }
                }
                _ => {
                    let Some(ch) = crate::printable_key(stroke) else {
                        return;
                    };
                    let ids = items(self.panel(depth)).collect::<Vec<_>>();
                    let labels = ids
                        .iter()
                        .map(|&id| Item::new(self.rows[id].item.label.to_string()))
                        .collect::<Vec<_>>();
                    let current = self
                        .active
                        .and_then(|active| ids.iter().position(|&id| id == active));
                    if let Some(index) =
                        self.search
                            .search(&labels, current, ch, self.epoch.elapsed())
                    {
                        self.active = Some(ids[index]);
                    }
                }
            }
        }
        if let Some(active) = self.active {
            if let Some((panel_focus, _)) = &self.navigation_panel_focus {
                panel_focus.focus(window, cx);
            }
            let depth = self.trail.len();
            let panel = self.panel(depth);
            if let Some(index) = panel
                .iter()
                .position(|row| matches!(row, PanelRow::Item(id) if *id == active))
                && let Some(scroll) = self.scroll.get(&self.panel_anchor(depth))
            {
                scroll.scroll_to_item(index);
            }
        }
        cx.stop_propagation();
        window.prevent_default();
        cx.notify();
    }
}

impl<const MODE: u8> MenuView<MODE> {
    fn render_row(
        &self,
        entry: &PanelRow,
        index: usize,
        depth: usize,
        inert: bool,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let palette = crate::theme::Palette::get(cx);
        let id = match entry {
            PanelRow::Heading(label) => {
                return div()
                    .px_2()
                    .py_1()
                    .text_xs()
                    .child(label.clone())
                    .into_any_element();
            }
            PanelRow::Separator => {
                return div()
                    .id(("separator", index))
                    .when(!inert, |d| d.role(Role::Splitter))
                    .h(px(1.))
                    .my_1()
                    .bg(rgb(palette.border))
                    .into_any_element();
            }
            PanelRow::Item(id) => *id,
        };
        let item = &self.rows[id].item;
        let submenu = matches!(item.kind, MenuItemKind::Submenu(_));
        let expanded = self.trail.get(depth) == Some(&id);
        let active = self.active == Some(id);
        let (role, checked) = match item.kind {
            MenuItemKind::Checkbox(checked) => (Role::MenuItemCheckBox, Some(checked)),
            MenuItemKind::Radio { checked, .. } => (Role::MenuItemRadio, Some(checked)),
            MenuItemKind::Action if MODE == 2 => (Role::Link, None),
            _ => (Role::MenuItem, None),
        };
        let current_page =
            MODE == 2 && role == Role::Link && self.current_page.as_ref() == Some(&item.value);
        let disabled = item.disabled;
        let geometry = self.geometry.clone();
        let entity = cx.entity_id();
        div()
            .on_children_prepainted(move |children, _, cx| {
                if !inert
                    && let Some(&bounds) = children.first()
                    && geometry.borrow_mut().insert(id, bounds) != Some(bounds)
                    && expanded
                {
                    cx.defer(move |cx| cx.notify(entity));
                }
            })
            .child(
                div()
                    .id(("menu-item", id))
                    .when(!inert, |d| {
                        d.debug_selector(move || format!("menu-item-{id}"))
                            .role(role)
                            .aria_label(item.label.clone())
                            .when(MODE == 2 && (current_page || disabled), |d| {
                                d.a11y_synthetic_children(move |tree| {
                                    let node = tree.parent_node();
                                    if current_page {
                                        node.set_aria_current(gpui::accesskit::AriaCurrent::Page);
                                    }
                                    if disabled {
                                        node.set_disabled();
                                    }
                                })
                            })
                    })
                    .flex()
                    .items_center()
                    .justify_between()
                    .min_w(px(160.))
                    .gap_2()
                    .h(px(30.))
                    .px_2()
                    .rounded_sm()
                    .child(item.label.clone())
                    .when_some(self.shortcut(id), |d, shortcut| {
                        d.aria_keyshortcuts(shortcut.aria_keyshortcuts)
                            .child(shortcut.hint)
                    })
                    .when(active, |d| d.aria_active_descendant())
                    .when(active || expanded, |d| d.bg(rgb(palette.highlight)))
                    .when(submenu, |d| {
                        d.aria_expanded(expanded).child(if self.options.rtl {
                            "‹"
                        } else {
                            "›"
                        })
                    })
                    .when_some(checked, |d, checked| {
                        d.aria_toggled(if checked {
                            Toggled::True
                        } else {
                            Toggled::False
                        })
                        .when(checked, |d| d.child("✓"))
                    })
                    .when(self.current_page.as_ref() == Some(&item.value), |d| {
                        d.aria_description("Current page")
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                    })
                    .when(item.disabled, |d| {
                        d.opacity(0.45).aria_description("Unavailable")
                    })
                    .when(!inert, |d| {
                        d.on_hover(cx.listener(move |this, hovered: &bool, window, cx| {
                            if *hovered {
                                this.hover_row(depth, id, window, cx);
                            } else if this
                                .submenu_hover
                                .as_ref()
                                .is_some_and(|(row, _)| *row == id)
                            {
                                this.submenu_hover = None;
                            }
                        }))
                    })
                    .when(self.pending_actions.contains_key(&id), |d| {
                        d.aria_description("In progress").opacity(0.45)
                    })
                    .when_some(self.action_errors.get(&id).cloned(), |d, error| {
                        d.aria_description(error.clone()).child(error)
                    })
                    .when(
                        !inert && !item.disabled && !self.pending_actions.contains_key(&id),
                        |d| {
                            let view = cx.weak_entity();
                            d.cursor_pointer()
                                .on_click(cx.listener(move |this, event, _, cx| {
                                    if MODE != 2
                                        || role != Role::Link
                                        || !navigation_link_opens_elsewhere(event)
                                    {
                                        this.activate(depth, id, MenuSource::Pointer, cx);
                                    }
                                }))
                                .on_a11y_action(AccessibleAction::Click, move |_, _, cx| {
                                    _ = view.update(cx, |this, cx| {
                                        this.activate(depth, id, MenuSource::Accessibility, cx)
                                    });
                                })
                        },
                    ),
            )
            .into_any_element()
    }

    fn outside_pointer(
        &mut self,
        event: &gpui::MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.contains_pointer(event.position) {
            let modal = self
                .menubar_modal
                .or_else(|| self.menubar.upgrade().map(|bar| bar.state().modal));
            self.close(cx);
            if MODE != 2 && modal != Some(MenubarModal::None) {
                window.prevent_default();
                cx.stop_propagation();
            }
        }
    }

    fn contains_pointer(&self, position: Point<Pixels>) -> bool {
        let first_trigger = self.rows.len();
        let last_panel = first_trigger + self.sections.len() + self.trail.len();
        let geometry = self.geometry.borrow();
        (first_trigger..=last_panel)
            .filter_map(|id| geometry.get(&id))
            .any(|bounds| bounds.contains(&position))
            || self
                .menubar
                .upgrade()
                .is_some_and(|bar| bar.on_trigger(position))
    }

    fn panel_anchor(&self, depth: usize) -> usize {
        if depth == 0 {
            self.rows.len() + self.root
        } else {
            self.trail[depth - 1]
        }
    }

    fn hover_navigation_trigger(
        &mut self,
        index: usize,
        hovered: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if index == self.root {
            self.navigation_hover(hovered, window, cx);
        }
        if !hovered {
            if self
                .navigation_hover_open
                .as_ref()
                .is_some_and(|(pending, _)| *pending == index)
            {
                self.navigation_hover_open = None;
            }
            return;
        }
        if !self.options.open_on_hover
            || !self.has_panel(index)
            || (self.open && self.root == index)
        {
            return;
        }
        if self.open || !self.navigation_exits.is_empty() {
            self.open_from_hover(index, cx);
            return;
        }
        let delay = cx.background_executor().timer(Duration::from_millis(50));
        self.navigation_hover_open = Some((
            index,
            cx.spawn_in(window, async move |view, cx| {
                delay.await;
                _ = view.update_in(cx, |this, window, cx| {
                    let inside = this
                        .geometry
                        .borrow()
                        .get(&(this.rows.len() + index))
                        .is_some_and(|bounds| bounds.contains(&window.mouse_position()));
                    if inside && this.options.open_on_hover && this.has_panel(index) {
                        this.open_from_hover(index, cx);
                    }
                });
            }),
        ));
    }

    fn open_from_hover(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.controlled_value {
            self.pending_navigation_hover = Some(index);
        }
        self.open_root(index, None, None, cx);
        if !self.controlled_value {
            self.opened_by_hover = true;
        }
    }

    fn navigation_hover(&mut self, hovered: bool, window: &Window, cx: &mut Context<Self>) {
        if hovered {
            self.hover_close = None;
        } else if self.open && self.opened_by_hover {
            let delay = cx.background_executor().timer(Duration::from_millis(180));
            self.hover_close = Some(cx.spawn_in(window, async move |view, cx| {
                delay.await;
                _ = view.update_in(cx, |this, window, cx| {
                    let position = window.mouse_position();
                    let first_panel = this.rows.len() + this.sections.len();
                    let inside = {
                        let geometry = this.geometry.borrow();
                        std::iter::once(this.rows.len() + this.root)
                            .chain(first_panel..=first_panel + this.trail.len())
                            .filter_map(|id| geometry.get(&id))
                            .any(|bounds| bounds.contains(&position))
                    };
                    if !inside {
                        this.close(cx);
                    }
                });
            }));
        }
    }

    fn exit_navigation_panel(&mut self, forward: Option<bool>, cx: &mut Context<Self>) {
        if MODE != 2 {
            return;
        }
        let root = self.root;
        let Some((_, bounds)) = self
            .navigation_layout
            .take()
            .filter(|(measured, _)| *measured == root)
        else {
            return;
        };
        let delay = cx.background_executor().timer(NAVIGATION_TRANSITION);
        let finish = cx.spawn(async move |view, cx| {
            delay.await;
            _ = view.update(cx, |this, cx| {
                this.navigation_exits.remove(&root);
                cx.notify();
            });
        });
        self.navigation_exits.insert(
            root,
            NavigationExit {
                bounds,
                forward,
                _finish: finish,
            },
        );
    }

    fn render_navigation_exit(
        &self,
        root: usize,
        exit: &NavigationExit,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let palette = crate::theme::Palette::get(cx);
        let vertical = self.options.orientation == Orientation::Vertical;
        let distance = exit.forward.map_or(0., |forward| {
            if forward != (!vertical && self.options.rtl) {
                -12.
            } else {
                12.
            }
        });
        let panel = div()
            .debug_selector(move || format!("navigation-exit-{root}"))
            .p_1()
            .bg(rgb(palette.surface))
            .border_1()
            .border_color(rgb(palette.border))
            .rounded_md()
            .shadow_lg()
            .w(exit.bounds.size.width)
            .h(exit.bounds.size.height)
            .overflow_hidden()
            .children(
                self.panels[root]
                    .iter()
                    .enumerate()
                    .map(|(index, entry)| self.render_row(entry, index, 0, true, cx)),
            )
            .with_animation(
                ("navigation-exit", root),
                Animation::new(NAVIGATION_TRANSITION),
                move |panel, progress| {
                    let panel = panel.opacity(1. - progress);
                    let offset = px(distance * progress);
                    if vertical {
                        panel.top(offset)
                    } else {
                        panel.left(offset)
                    }
                },
            );
        deferred(anchored().position(exit.bounds.origin).child(panel)).into_any_element()
    }

    fn render_panel(
        &self,
        depth: usize,
        dialog: Option<&DialogPanels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let palette = crate::theme::Palette::get(cx);
        let bounds_id = self.panel_anchor(depth);
        let bounds = self
            .geometry
            .borrow()
            .get(&bounds_id)
            .copied()
            .unwrap_or_default();
        let geometry = self.geometry.clone();
        let panel_id = self.rows.len() + self.sections.len() + depth;
        let navigation_layout =
            (MODE == 2 && depth == 0).then(|| (self.root, self.navigation_layout.clone()));
        let pointer = self.pointer_origin.filter(|_| depth == 0);
        let anchor = pointer.map_or(bounds, |p| gpui::Bounds::new(p, gpui::size(px(0.), px(0.))));
        let owner = dialog.map_or(PanelOwner::Anchor(anchor), |d| PanelOwner::Layer(d.owner));
        let bar_panel = (depth == 0).then(|| self.menubar_panel.clone());
        let full = depth == 0
            && self
                .menubar_modal
                .or_else(|| self.menubar.upgrade().map(|bar| bar.state().modal))
                == Some(MenubarModal::Full);
        let menu = cx.weak_entity();
        let panel = div()
            .on_children_prepainted(move |children, window, cx| {
                if let Some(&bounds) = children.first() {
                    crate::overlays::register_panel(owner, bounds, None, window, cx);
                    geometry.borrow_mut().insert(panel_id, bounds);
                    if let Some(panel) = &bar_panel {
                        panel.set(Some(bounds));
                    }
                    if let Some((root, layout)) = &navigation_layout {
                        layout.set(Some((*root, bounds)));
                    }
                }
            })
            .child(
                div()
                    .id(("menu-panel", depth))
                    .when(MODE == 2 && depth == 0, |panel| {
                        panel.debug_selector(|| "navigation-viewport".to_string())
                    })
                    .role(if MODE == 2 { Role::Group } else { Role::Menu })
                    .when_some(
                        self.navigation_panel_focus
                            .as_ref()
                            .filter(|_| depth == self.trail.len()),
                        |panel, (focus, _)| panel.track_focus(focus),
                    )
                    .aria_label(if depth == 0 {
                        self.sections[self.root].label.clone()
                    } else {
                        self.rows[self.trail[depth - 1]].item.label.clone()
                    })
                    .occlude()
                    .p_1()
                    .bg(rgb(palette.surface))
                    .border_1()
                    .border_color(rgb(palette.border))
                    .rounded_md()
                    .shadow_lg()
                    .max_h(window.viewport_size().height - px(12.))
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll[&bounds_id])
                    .when(MODE == 2, |panel| {
                        panel.on_hover(cx.listener(|this, hovered: &bool, window, cx| {
                            this.navigation_hover(*hovered, window, cx)
                        }))
                    })
                    .when(self.menubar.upgrade().is_some(), |panel| {
                        panel.on_hover(cx.listener(|this, hovered: &bool, _, _| {
                            if *hovered && let Some(bar) = this.menubar.upgrade() {
                                bar.stop_aim();
                            }
                        }))
                    })
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                    .when(depth == 0, |panel| {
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
                                                    menu.open
                                                        && !menu.contains_pointer(event.position)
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
                    })
                    .children(
                        self.panel(depth)
                            .iter()
                            .enumerate()
                            .map(|(index, entry)| self.render_row(entry, index, depth, false, cx)),
                    ),
            );
        let panel = if let Some(forward) = self.navigation_forward.filter(|_| depth == 0) {
            let vertical = self.options.orientation == Orientation::Vertical;
            let toward_end = forward != (!vertical && self.options.rtl);
            let distance = if toward_end { 12.0 } else { -12.0 };
            panel
                .with_animation(
                    ("navigation-panel", self.open_session as usize),
                    Animation::new(NAVIGATION_TRANSITION),
                    move |panel, progress| {
                        let offset = px(distance * (1.0 - progress));
                        if vertical {
                            panel.top(offset)
                        } else {
                            panel.left(offset)
                        }
                    },
                )
                .into_any_element()
        } else {
            panel.into_any_element()
        };
        let bar = self.menubar.upgrade();
        let vertical_bar = bar
            .as_ref()
            .is_some_and(|bar| bar.state().orientation == MenubarOrientation::Vertical);
        let rtl = bar.as_ref().is_some_and(|bar| bar.rtl()) || self.options.rtl;
        let placement = if let Some(position) = pointer {
            anchored().position(position)
        } else if depth == 0
            && !vertical_bar
            && (MODE == 0 || self.options.orientation != Orientation::Vertical)
        {
            crate::styled_select::below_trigger(bounds)
        } else if rtl {
            anchored()
                .anchor(Anchor::TopRight)
                .attach(bounds, Anchor::TopLeft)
                .offset(point(px(-3.), px(0.)))
        } else {
            anchored()
                .attach(bounds, Anchor::TopRight)
                .offset(point(px(3.), px(0.)))
        };
        placement
            .snap_to_window_with_margin(px(6.))
            .child(panel)
            .into_any_element()
    }
}

#[derive(Debug)]
struct MenuBarMember<const MODE: u8>(gpui::WeakEntity<MenuView<MODE>>, bool);

impl<const MODE: u8> MenubarMember for MenuBarMember<MODE> {
    fn is_open(&self, cx: &App) -> bool {
        self.0.upgrade().is_some_and(|entity| entity.read(cx).open)
    }

    fn disabled(&self, _: &App) -> bool {
        self.1 || self.0.upgrade().is_none()
    }

    fn open(&self, options: MenubarMemberOpen, window: &mut Window, cx: &mut App) {
        let _ = self.0.update(cx, |menu, cx| {
            let first = match options.focus {
                MenubarMemberFocus::First => Some(true),
                MenubarMemberFocus::Last => Some(false),
                MenubarMemberFocus::Popup => None,
            };
            menu.open_root_with_event(0, first, None, options.event, cx);
            if menu.open {
                menu.opened_by_hover = options.reason == ChangeReason::TriggerHover;
                menu.focus.focus(window, cx);
            }
        });
    }

    fn close(&self, options: MenubarMemberClose, cx: &mut App) -> bool {
        self.0
            .update(cx, |menu, cx| {
                if !menu.open {
                    return false;
                }
                menu.close(cx);
                if options.focus && !menu.open {
                    let focus = menu.focus.clone();
                    let window = menu.window;
                    cx.defer(move |cx| {
                        let _ = window.update(cx, |_, window, cx| focus.focus(window, cx));
                    });
                }
                !menu.open
            })
            .unwrap_or(false)
    }
}

impl<const MODE: u8> Render for MenuView<MODE> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::theme::Palette::get(cx);
        let entity = cx.entity_id();
        let bar = if MODE == 0 && !self.context_only {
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
        let focus = if let Some(bar) = &bar {
            let disabled = self.sections.first().is_none_or(|section| section.disabled);
            let tab = bar.join(BarMember {
                id: entity,
                api: Rc::new(MenuBarMember(cx.weak_entity(), disabled)),
                focus: self.focus.clone(),
                name: self.label.clone(),
                disabled,
                trigger: self.menubar_trigger.clone(),
                panel: self.menubar_panel.clone(),
            });
            self.focus.clone().tab_stop(tab)
        } else {
            self.focus.clone()
        };
        if self.context_only && self.context_hold.is_none() {
            let view = cx.weak_entity();
            self.context_hold = Some(bind_hold(
                BindHoldOptions {
                    keys: Vec::new(),
                    on_press: Some(Rc::new(|input, _, _| {
                        matches!(input.event, PressEvent::Mouse(_) | PressEvent::Touch(_))
                    })),
                    on_hold: Some(Rc::new(move |input, _, window, cx| {
                        let position = match input.event {
                            PressEvent::Mouse(event) => event.position,
                            PressEvent::Touch(event) => event.position,
                            _ => return false,
                        };
                        _ = view.update(cx, |menu, cx| {
                            menu.focus.focus(window, cx);
                            menu.open_root(0, None, Some(position), cx);
                        });
                        false
                    })),
                    ..BindHoldOptions::default()
                },
                window,
                cx,
            ));
        }
        let outgoing = self
            .navigation_exits
            .iter()
            .map(|(&root, exit)| self.render_navigation_exit(root, exit, cx))
            .collect::<Vec<_>>();
        let dialog = if self.open && MODE != 2 {
            DialogPanels::current(window, cx)
        } else {
            None
        };
        let mut panels = if self.open {
            for depth in 0..=self.trail.len() {
                let anchor = self.panel_anchor(depth);
                self.scroll.entry(anchor).or_default();
            }
            (0..=self.trail.len())
                .map(|depth| self.render_panel(depth, dialog.as_deref(), window, cx))
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        let menu_style = |d: gpui::Div| d.text_sm().text_color(rgb(palette.text));
        let mut trigger = menu_style(div()).id("menus");
        if let Some(dialog) = dialog {
            // GPUI only reports active descendants of the focused container.
            // Move the focus handle with the panels. The marker preserves
            // the trigger’s position for Tab and Shift+Tab without adding a stop.
            let marker = cx.focus_handle();
            trigger = trigger.child(div().absolute().size_0().track_focus(&marker));
            dialog.push(
                menu_style(div())
                    .id(("menu-panels", entity))
                    .absolute()
                    .size_0()
                    .role(Role::Group)
                    .aria_label(self.label.clone())
                    .track_focus(&self.focus)
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                        this.key_down(event, Some(&marker), window, cx);
                    }))
                    .children(std::mem::take(&mut panels)),
            );
        } else {
            trigger = trigger.track_focus(&focus).on_key_down(
                cx.listener(|this, event, window, cx| this.key_down(event, None, window, cx)),
            );
        }
        trigger
            .aria_label(self.label.clone())
            .role(match MODE {
                2 => Role::Navigation,
                _ => Role::Group,
            })
            .flex()
            .when(self.options.orientation == Orientation::Vertical, |d| {
                d.flex_col()
            })
            .children(self.sections.iter().enumerate().map(|(index, section)| {
                let geometry = self.geometry.clone();
                let trigger_id = self.rows.len() + index;
                let expanded = self.open && self.root == index;
                let has_panel = MODE != 2 || !self.panels[index].is_empty();
                let current_page =
                    MODE == 2 && !has_panel && self.current_page.as_ref() == Some(&section.value);
                let disabled = section.disabled || bar_disabled;
                let bar_trigger = bar.as_ref().map(|_| self.menubar_trigger.clone());
                let view = cx.weak_entity();
                let trigger = div()
                    .on_children_prepainted(move |children, _, cx| {
                        if let Some(&bounds) = children.first() {
                            if let Some(trigger) = &bar_trigger {
                                trigger.set(Some(bounds));
                            }
                            if geometry.borrow_mut().insert(trigger_id, bounds) != Some(bounds)
                                && expanded
                            {
                                cx.defer(move |cx| cx.notify(entity));
                            }
                        }
                    })
                    .child(
                        div()
                            .id(("menu-trigger", index))
                            .debug_selector(move || format!("menu-trigger-{index}"))
                            .role(if self.context_only {
                                Role::Group
                            } else if !has_panel {
                                Role::Link
                            } else if bar.is_some() {
                                Role::MenuItem
                            } else {
                                Role::Button
                            })
                            .aria_label(section.label.clone())
                            .when(
                                (MODE == 2 || bar.is_some()) && (current_page || disabled),
                                |d| {
                                    d.a11y_synthetic_children(move |tree| {
                                        let node = tree.parent_node();
                                        if current_page {
                                            node.set_aria_current(
                                                gpui::accesskit::AriaCurrent::Page,
                                            );
                                        }
                                        if disabled {
                                            node.set_disabled();
                                        }
                                    })
                                },
                            )
                            .when(has_panel, |d| d.aria_expanded(expanded))
                            .when(
                                self.root == index
                                    && (!self.open
                                        || (MODE == 2
                                            && self.active.is_none()
                                            && self.trail.is_empty())),
                                |d| d.aria_active_descendant(),
                            )
                            .when(self.current_page.as_ref() == Some(&section.value), |d| {
                                d.aria_description("Current page")
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                            })
                            .px_3()
                            .py_2()
                            .rounded_md()
                            .child(section.label.clone())
                            .when_some(self.shortcut(trigger_id), |d, shortcut| {
                                d.aria_keyshortcuts(shortcut.aria_keyshortcuts)
                            })
                            .when(
                                expanded || (self.root == index && self.focus.is_focused(window)),
                                |d| d.bg(rgb(palette.highlight)),
                            )
                            .when(disabled, |d| {
                                d.opacity(0.45).aria_description("Unavailable")
                            })
                            .when(!disabled && MODE == 0 && bar.is_none(), |d| {
                                d.on_mouse_down(
                                    MouseButton::Right,
                                    cx.listener(
                                        |this, event: &gpui::MouseDownEvent, window, cx| {
                                            this.focus.focus(window, cx);
                                            this.open_root(0, None, Some(event.position), cx);
                                            cx.stop_propagation();
                                        },
                                    ),
                                )
                            })
                            .when(!disabled && !self.context_only, |d| {
                                d.cursor_pointer()
                                    .on_click(cx.listener(move |this, event, window, cx| {
                                        if has_panel || !navigation_link_opens_elsewhere(event) {
                                            this.press_root(index, MenuSource::Pointer, window, cx);
                                        }
                                    }))
                                    .on_a11y_action(
                                        AccessibleAction::Click,
                                        move |_, window, cx| {
                                            _ = view.update(cx, |this, cx| {
                                                this.press_root(
                                                    index,
                                                    MenuSource::Accessibility,
                                                    window,
                                                    cx,
                                                )
                                            });
                                        },
                                    )
                                    .when(MODE == 2, |trigger| {
                                        trigger.on_hover(cx.listener(
                                            move |this, hovered: &bool, window, cx| {
                                                this.hover_navigation_trigger(
                                                    index, *hovered, window, cx,
                                                );
                                            },
                                        ))
                                    })
                            })
                            .when(bar.is_some(), |trigger| {
                                trigger
                                    .on_hover(cx.listener(
                                        move |this, hovered: &bool, window, cx| {
                                            if let Some(bar) = this.menubar.upgrade() {
                                                if *hovered {
                                                    MenubarApi::hover(
                                                        &bar,
                                                        cx.entity_id(),
                                                        window,
                                                        cx,
                                                    );
                                                } else {
                                                    bar.leave_trigger(
                                                        cx.entity_id(),
                                                        window.mouse_position(),
                                                    );
                                                }
                                            }
                                        },
                                    ))
                                    .on_mouse_move(cx.listener(
                                        |this, _: &gpui::MouseMoveEvent, window, cx| {
                                            if let Some(bar) = this.menubar.upgrade()
                                                && bar.aim_active()
                                            {
                                                MenubarApi::hover(&bar, cx.entity_id(), window, cx);
                                            }
                                        },
                                    ))
                            }),
                    );
                if let Some(binding) = &self.context_hold
                    && !section.disabled
                {
                    PressBinding::element(binding, "context-menu-hold", trigger, cx)
                } else {
                    trigger.into_any_element()
                }
            }))
            .children(outgoing)
            .children(panels.into_iter().map(deferred))
    }
}

impl<const MODE: u8> Control for MenuView<MODE> {
    fn name(&self) -> (&str, &str) {
        (
            match MODE {
                2 => "navigation-menu",
                _ => "menu",
            },
            &self.label,
        )
    }

    fn inspect(&self) -> State {
        let mut state = State::default();
        state.properties.insert("open".into(), json!(self.open));
        state.value = json!(self.value().map(AsRef::as_ref));
        let sections = || {
            self.sections
                .iter()
                .enumerate()
                .filter_map(|(index, section)| self.has_panel(index).then_some(section))
        };
        if sections().next().is_some() {
            state.actions.push("setOpen");
            if MODE == 2 {
                state.actions.push("setValue");
                state.choice_labels = Some(
                    sections()
                        .map(|section| (json!(section.value), section.label.to_string()))
                        .collect(),
                );
                if !self.open {
                    state.items = sections()
                        .map(|section| section.label.to_string())
                        .collect();
                }
            }
        }
        if self.open {
            let panel = self.panel(self.trail.len());
            state.items = items(panel)
                .map(|id| self.rows[id].item.label.to_string())
                .collect();
            if items(panel).any(|id| !self.rows[id].item.disabled) {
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
            .values_mut()
            .find(|pending| pending.id == action_id)
        else {
            return Ok(None);
        };
        let (send, receive) = futures_channel::oneshot::channel();
        pending.completion = Some(send);
        Ok(Some(cx.spawn(async move |_, _| {
            receive
                .await
                .unwrap_or_else(|_| Err("Menu was removed".into()))
        })))
    }
}

impl<const MODE: u8> MenuView<MODE> {
    fn agent_action(
        &mut self,
        action: &str,
        args: &[Value],
        window_available: bool,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        match (action, args) {
            ("setValue", [Value::Null]) if MODE == 2 => self.close(cx),
            ("setValue", [Value::String(value)]) if MODE == 2 => {
                let index = self
                    .sections
                    .iter()
                    .enumerate()
                    .find_map(|(index, section)| {
                        (section.value.as_ref() == value && self.has_panel(index)).then_some(index)
                    })
                    .ok_or("No enabled panel with that value")?;
                if self.value().is_none_or(|open| open.as_ref() != value) {
                    self.open_root(index, Some(true), None, cx);
                }
            }
            ("setOpen", [Value::Bool(false)]) => self.close(cx),
            ("setOpen", [Value::Bool(true)]) => {
                let root = std::iter::once(self.root)
                    .chain(0..self.sections.len())
                    .find(|&index| self.has_panel(index))
                    .ok_or("No enabled menu section")?;
                if !self.open {
                    self.open_root(root, Some(true), None, cx);
                }
            }
            ("select", [arg]) if self.open => {
                let depth = self.trail.len();
                let rows: Vec<_> = items(self.panel(depth)).collect();
                let choices: Vec<_> = rows
                    .iter()
                    .map(|&id| {
                        let item = &self.rows[id].item;
                        Item {
                            label: item.label.to_string(),
                            disabled: item.disabled || self.pending_actions.contains_key(&id),
                        }
                    })
                    .collect();
                let id = rows[item_index(&choices, arg)?];
                if !window_available
                    && !matches!(self.rows[id].item.kind, MenuItemKind::Submenu(_))
                    && (self.async_action.is_some()
                        || self.async_select.contains_key(&self.item_path(
                            self.root,
                            &self.trail,
                            id,
                        )))
                {
                    return Err("Asynchronous menu actions require a window".into());
                }
                self.activate(depth, id, MenuSource::Agent, cx);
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
mod tests {
    use super::*;
    use gpui::{Modifiers, TestAppContext, VisualContext};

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
        menus[0].update(cx, |menu, cx| assert!(!menu.close_section("File", cx)));
        assert!(controller.is_open());
        menus[1].update(cx, |menu, cx| assert!(menu.close_section("Edit", cx)));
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
                        &[crate::agent::Step {
                            target: "Application".into(),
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
            .map(|menu| menu.read_with(cx, |menu, _| menu.menubar_trigger.get().unwrap().center()))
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
        cx.simulate_mouse_move(points[2], None, Modifiers::default());
        cx.run_until_parked();
        assert!(controller.is_open());
        assert!(menus[2].read_with(cx, |menu, _| menu.value().is_some()));
    }

    #[gpui::test]
    fn full_modal_menubar_keeps_focus_when_tabbing(cx: &mut TestAppContext) {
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
        let menu = view.read_with(cx, |view, _| view.menus[0].clone());
        cx.update(|window, cx| controller.focus(window, cx));
        cx.simulate_keystrokes("down tab shift-tab");
        assert!(controller.is_open());
        cx.update(|window, cx| assert!(menu.read(cx).focus_handle(cx).is_focused(window)));
        cx.simulate_keystrokes("escape");
        assert!(!controller.is_open());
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

    fn navigation_view(window: &mut Window, cx: &mut Context<NavigationMenu>) -> NavigationMenu {
        NavigationMenu::new(
            "Site",
            vec![
                MenuSection::new(
                    "learn",
                    "Learn",
                    vec![MenuItem::action("guide", "Guide").into()],
                ),
                MenuSection::new(
                    "about",
                    "About",
                    vec![
                        MenuItem::action("team", "Team").into(),
                        MenuItem::action("jobs", "Jobs").into(),
                    ],
                ),
            ],
            window,
            cx,
        )
    }

    fn request_keyboard_navigation(nav: &Entity<NavigationMenu>, cx: &mut gpui::VisualTestContext) {
        let requests = Rc::new(RefCell::new(Vec::new()));
        cx.update(|_, cx| {
            let requests = requests.clone();
            cx.subscribe(nav, move |_, event: &NavigationValueRequested, _| {
                requests.borrow_mut().push(event.0.clone());
            })
            .detach();
        });
        cx.focus(nav);
        cx.simulate_keystrokes("down");
        assert_eq!(*requests.borrow(), [Some("learn".into())]);
        nav.read_with(cx, |nav, _| assert!(nav.value().is_none()));
    }

    #[gpui::test]
    fn navigation_delayed_value_moves_focus_into_requested_panel(cx: &mut TestAppContext) {
        let (nav, cx) =
            cx.add_window_view(|window, cx| navigation_view(window, cx).with_controlled_value());
        request_keyboard_navigation(&nav, cx);
        nav.update_in(cx, |nav, window, cx| {
            assert!(nav.set_value(Some("learn"), window, cx));
            assert_eq!(nav.highlighted().unwrap().value.as_ref(), "guide");
            assert!(
                nav.navigation_panel_focus
                    .as_ref()
                    .unwrap()
                    .0
                    .is_focused(window)
            );
        });
    }

    #[gpui::test]
    fn navigation_delayed_value_does_not_steal_focus(cx: &mut TestAppContext) {
        let (nav, cx) =
            cx.add_window_view(|window, cx| navigation_view(window, cx).with_controlled_value());
        request_keyboard_navigation(&nav, cx);
        nav.update_in(cx, |nav, window, cx| {
            let outside = cx.focus_handle();
            outside.focus(window, cx);
            assert!(nav.set_value(Some("learn"), window, cx));
            assert_eq!(nav.value().unwrap().as_ref(), "learn");
            assert!(nav.highlighted().is_none());
            assert!(outside.is_focused(window));
        });
    }

    #[gpui::test]
    fn navigation_link_selection_runs_before_dismissal(cx: &mut TestAppContext) {
        let (nav, cx) = cx
            .add_window_view(|window, cx| navigation_view(window, cx).with_default_value("learn"));
        let open_during_selection = Rc::new(RefCell::new(None));
        cx.update(|_, cx| {
            let open_during_selection = open_during_selection.clone();
            cx.subscribe(&nav, move |nav, event: &MenuSelection, cx| {
                assert_eq!(event.path, ["learn", "guide"].map(SharedString::from));
                *open_during_selection.borrow_mut() = Some(nav.read(cx).value().is_some());
            })
            .detach();
        });
        cx.focus(&nav);
        cx.simulate_keystrokes("down space");
        assert_eq!(*open_during_selection.borrow(), None);
        let link = cx.debug_bounds("menu-item-0").unwrap().center();
        cx.simulate_click(link, Modifiers::default());
        assert_eq!(*open_during_selection.borrow(), Some(true));
        nav.read_with(cx, |nav, _| assert!(nav.value().is_none()));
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

        let (host, cx) = cx.add_window_view(|window, cx| Host {
            before: cx.focus_handle().tab_stop(true),
            menu: cx.new(|cx| {
                Menu::new(
                    "File",
                    vec![MenuItem::action("save", "Save").into()],
                    window,
                    cx,
                )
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
    }

    #[gpui::test]
    fn navigation_accessibility_reports_initial_expansion_current_page_and_focus(
        cx: &mut TestAppContext,
    ) {
        let (nav, cx) = cx.add_window_view(|window, cx| {
            let mut nav = navigation_view(window, cx)
                .with_options(MenuOptions {
                    open_on_hover: false,
                    ..MenuOptions::default()
                })
                .with_default_value("about");
            nav.set_current_page(Some("team".into()), cx);
            nav
        });
        cx.focus(&nav);
        cx.simulate_accessibility_activation();
        let read_tree = |window: &mut Window, _: &mut App| {
            serde_json::from_str::<Value>(&window.debug_a11y_tree_json().unwrap()).unwrap()
        };
        let tree = cx.update(read_tree);
        let node = |label: &str, role: &str| {
            tree["nodes"]
                .as_object()
                .unwrap()
                .values()
                .find_map(|node| {
                    let aria = &node["aria"];
                    (aria["label"] == label && aria["role"] == role).then_some(aria)
                })
                .unwrap()
        };
        assert_eq!(node("Learn", "Button")["expanded"], false);
        assert_eq!(node("About", "Button")["expanded"], true);
        assert_eq!(node("Team", "Link")["description"], "Current page");
        assert!(node("Jobs", "Link")["description"].is_null());
        assert!(cx.debug_bounds("menu-item-0").is_none());
        assert!(cx.debug_bounds("menu-item-1").is_some());

        cx.simulate_keystrokes("down");
        let tree = cx.update(read_tree);
        let focused = tree["active_descendant_focus"].as_str().unwrap();
        assert_eq!(tree["nodes"][focused]["aria"]["label"], "Team");

        cx.simulate_keystrokes("escape");
        cx.update(|window, cx| assert!(nav.read(cx).focus.is_focused(window)));
        let tree = cx.update(read_tree);
        let focused = tree["active_descendant_focus"].as_str().unwrap();
        assert_eq!(tree["nodes"][focused]["aria"]["label"], "About");
        nav.read_with(cx, |nav, _| {
            assert_eq!(nav.root, 1);
            assert!(nav.highlighted().is_none());
        });
    }

    #[gpui::test]
    fn navigation_viewport_lays_out_the_last_panel_opened_in_one_update(cx: &mut TestAppContext) {
        let (nav, cx) = cx.add_window_view(navigation_view);
        nav.update(cx, |nav, cx| {
            nav.open_root(0, None, None, cx);
            nav.open_root(1, None, None, cx);
        });
        let height = cx.debug_bounds("navigation-viewport").unwrap().size.height;
        assert!(height >= px(60.));
        assert!(cx.debug_bounds("menu-item-0").is_none());
        assert!(cx.debug_bounds("menu-item-2").is_some());

        nav.update(cx, |nav, cx| nav.open_root(0, None, None, cx));
        assert_eq!(
            cx.debug_bounds("navigation-viewport").unwrap().size.height,
            height - px(30.)
        );
    }

    #[gpui::test]
    fn navigation_viewport_shows_previous_panel_during_switch_and_close(cx: &mut TestAppContext) {
        let clock = cx.background_executor.clone();
        let (nav, cx) = cx.add_window_view(navigation_view);
        cx.focus(&nav);
        cx.simulate_keystrokes("down");
        assert!(cx.debug_bounds("menu-item-0").is_some());

        nav.update(cx, |nav, cx| nav.open_root(1, Some(true), None, cx));
        assert!(cx.debug_bounds("navigation-exit-0").is_some());
        assert!(cx.debug_bounds("menu-item-0").is_none());
        assert!(cx.debug_bounds("menu-item-1").is_some());
        nav.read_with(cx, |nav, _| {
            assert_eq!(nav.navigation_exits[&0].forward, Some(true))
        });

        cx.simulate_keystrokes("escape");
        assert!(cx.debug_bounds("navigation-exit-1").is_some());
        assert!(cx.debug_bounds("menu-item-1").is_none());
        cx.update(|window, cx| assert!(nav.read(cx).focus.is_focused(window)));
        while clock.tick() {}
        clock.advance_clock(NAVIGATION_TRANSITION);
        while clock.tick() {}
        assert!(cx.debug_bounds("navigation-exit-0").is_none());
        assert!(cx.debug_bounds("navigation-exit-1").is_none());
    }

    #[gpui::test]
    fn navigation_modified_and_middle_link_presses_keep_panel_open(cx: &mut TestAppContext) {
        let (nav, cx) = cx.add_window_view(navigation_view);
        cx.focus(&nav);
        cx.simulate_keystrokes("down");
        let link = cx.debug_bounds("menu-item-0").unwrap().center();
        for mods in [
            Modifiers {
                control: true,
                ..Modifiers::default()
            },
            Modifiers {
                platform: true,
                ..Modifiers::default()
            },
        ] {
            cx.simulate_click(link, mods);
            nav.read_with(cx, |nav, _| assert!(nav.value().is_some()));
        }
        cx.simulate_mouse_down(link, MouseButton::Middle, Modifiers::default());
        cx.simulate_mouse_up(link, MouseButton::Middle, Modifiers::default());
        nav.read_with(cx, |nav, _| assert!(nav.value().is_some()));
        cx.simulate_click(link, Modifiers::default());
        nav.read_with(cx, |nav, _| assert!(nav.value().is_none()));
    }

    #[gpui::test]
    fn navigation_pointer_entry_waits_for_intent_and_click_keeps_panel_open(
        cx: &mut TestAppContext,
    ) {
        let clock = cx.background_executor.clone();
        let (nav, cx) = cx.add_window_view(navigation_view);
        let trigger = cx.debug_bounds("menu-trigger-0").unwrap().center();
        let outside = point(px(400.), px(400.));
        let mods = Modifiers::default();
        cx.simulate_mouse_move(trigger, None, mods);
        cx.simulate_mouse_move(outside, None, mods);
        while clock.tick() {}
        clock.advance_clock(Duration::from_millis(50));
        while clock.tick() {}
        nav.read_with(cx, |nav, _| assert!(nav.value().is_none()));

        cx.simulate_mouse_move(trigger, None, mods);
        while clock.tick() {}
        clock.advance_clock(Duration::from_millis(49));
        while clock.tick() {}
        nav.read_with(cx, |nav, _| assert!(nav.value().is_none()));
        clock.advance_clock(Duration::from_millis(1));
        while clock.tick() {}
        nav.read_with(cx, |nav, _| {
            assert_eq!(nav.value().unwrap().as_ref(), "learn")
        });
        cx.update(|window, cx| assert!(!nav.read(cx).focus.is_focused(window)));

        cx.simulate_click(trigger, mods);
        nav.read_with(cx, |nav, _| {
            assert_eq!(nav.value().unwrap().as_ref(), "learn");
            assert!(nav.highlighted().is_none());
        });
        cx.simulate_keystrokes("down escape");
        nav.read_with(cx, |nav, _| assert!(nav.value().is_none()));
        cx.update(|window, cx| assert!(nav.read(cx).focus.is_focused(window)));
    }

    #[gpui::test]
    fn navigation_switch_motion_and_keyboard_entry(cx: &mut TestAppContext) {
        let (nav, cx) = cx.add_window_view(|window, cx| {
            NavigationMenu::new(
                "Site",
                ["home", "docs", "about"]
                    .into_iter()
                    .map(|value| {
                        MenuSection::new(
                            value,
                            value,
                            vec![
                                MenuItem::action("first", "First").into(),
                                MenuItem::action("last", "Last").into(),
                            ],
                        )
                    })
                    .collect(),
                window,
                cx,
            )
            .with_options(MenuOptions {
                open_on_hover: false,
                wrap: false,
                rtl: true,
                ..MenuOptions::default()
            })
        });
        cx.focus(&nav);
        nav.update(cx, |nav, cx| nav.open_root(0, None, None, cx));
        nav.read_with(cx, |nav, _| assert_eq!(nav.navigation_forward, None));
        cx.simulate_keystrokes("up");
        nav.read_with(cx, |nav, _| assert!(nav.highlighted().is_none()));
        cx.simulate_keystrokes("left end");
        nav.read_with(cx, |nav, _| {
            assert_eq!(nav.value().unwrap().as_ref(), "about");
            assert_eq!(nav.navigation_forward, Some(true));
            assert!(nav.highlighted().is_none());
        });
        cx.simulate_keystrokes("right");
        nav.read_with(cx, |nav, _| {
            assert_eq!(nav.value().unwrap().as_ref(), "docs");
            assert_eq!(nav.navigation_forward, Some(false));
            assert!(nav.highlighted().is_none());
        });
        let highlighted =
            |nav: &NavigationMenu, _: &App| nav.highlighted().unwrap().value.to_string();
        cx.simulate_keystrokes("down");
        assert_eq!(nav.read_with(cx, highlighted), "first");
        cx.simulate_keystrokes("down");
        assert_eq!(nav.read_with(cx, highlighted), "last");
        cx.simulate_keystrokes("home");
        assert_eq!(nav.read_with(cx, highlighted), "first");
        cx.simulate_keystrokes("left");
        assert_eq!(nav.read_with(cx, highlighted), "last");
        cx.simulate_keystrokes("up");
        assert_eq!(nav.read_with(cx, highlighted), "first");
        cx.simulate_keystrokes("end");
        assert_eq!(nav.read_with(cx, highlighted), "last");
        cx.simulate_keystrokes("escape");
        nav.read_with(cx, |nav, _| {
            assert!(nav.value().is_none());
            assert_eq!(nav.navigation_forward, None);
        });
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

    #[gpui::test]
    fn navigation_arrows_stop_at_trigger_and_panel_edges(cx: &mut TestAppContext) {
        let (nav, cx) = cx.add_window_view(|window, cx| {
            NavigationMenu::new(
                "Site",
                vec![
                    MenuSection::new(
                        "home",
                        "Home",
                        vec![MenuItem::action("start", "Start").into()],
                    ),
                    MenuSection::new(
                        "docs",
                        "Docs",
                        vec![
                            MenuItem::action("guide", "Guide").into(),
                            MenuItem::action("api", "API").into(),
                        ],
                    ),
                ],
                window,
                cx,
            )
            .with_options(MenuOptions {
                wrap: false,
                open_on_hover: false,
                ..MenuOptions::default()
            })
        });
        cx.focus(&nav);
        cx.simulate_keystrokes("left up");
        nav.read_with(cx, |nav, _| assert!(nav.value().is_none()));
        cx.simulate_keystrokes("down");
        nav.read_with(cx, |nav, _| {
            assert_eq!(nav.value().unwrap().as_ref(), "home")
        });
        cx.simulate_keystrokes("escape right right down");
        nav.read_with(cx, |nav, _| {
            assert_eq!(nav.value().unwrap().as_ref(), "docs");
            assert_eq!(nav.highlighted().unwrap().value.as_ref(), "guide");
        });
        cx.simulate_keystrokes("up alt-right shift-right");
        nav.read_with(cx, |nav, _| {
            assert_eq!(nav.highlighted().unwrap().value.as_ref(), "guide")
        });
        cx.simulate_keystrokes("right down");
        nav.read_with(cx, |nav, _| {
            assert_eq!(nav.highlighted().unwrap().value.as_ref(), "api")
        });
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
        menu.read_with(cx, |menu, _| assert!(!menu.open));

        cx.simulate_mouse_down(origin, MouseButton::Left, mods);
        cx.simulate_mouse_move(origin + point(px(11.), px(0.)), MouseButton::Left, mods);
        clock.advance_clock(Duration::from_millis(500));
        menu.read_with(cx, |menu, _| assert!(!menu.open));
        cx.simulate_mouse_up(origin, MouseButton::Left, mods);

        cx.simulate_mouse_down(origin, MouseButton::Left, mods);
        while clock.tick() {}
        clock.advance_clock(Duration::from_millis(499));
        menu.read_with(cx, |menu, _| assert!(!menu.open));
        clock.advance_clock(Duration::from_millis(1));
        while clock.tick() {}
        cx.simulate_mouse_up(origin, MouseButton::Left, mods);
        menu.read_with(cx, |menu, _| {
            assert!(menu.open);
            assert_eq!(menu.pointer_origin, Some(origin));
        });

        menu.update(cx, Menu::close);
        let touch = |phase, window: &mut Window, cx: &mut App| {
            window.dispatch_event(
                gpui::TouchEvent {
                    id: gpui::TouchId(1),
                    phase,
                    position: origin,
                    ..Default::default()
                }
                .to_platform_input(),
                cx,
            );
        };
        cx.update(|window, cx| touch(gpui::TouchPhase::Started, window, cx));
        while clock.tick() {}
        clock.advance_clock(Duration::from_millis(500));
        while clock.tick() {}
        cx.update(|window, cx| touch(gpui::TouchPhase::Ended, window, cx));
        menu.read_with(cx, |menu, _| {
            assert!(menu.open);
            assert_eq!(menu.pointer_origin, Some(origin));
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
            assert!(!menu.open);
            assert!(menu.apply("select", &[json!("Copy")], cx).is_err());
            menu.apply("setOpen", &[json!(true)], cx).unwrap();
            menu.apply("select", &[json!("Options")], cx).unwrap();
            assert_eq!(menu.inspect().items, ["Copy"]);
            menu.apply("select", &[json!("Copy")], cx).unwrap();
            assert!(!menu.open);
        });
        let events = events.borrow();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].path, events[1].path);
        assert_eq!(events[0].source, MenuSource::Keyboard);
        assert_eq!(events[1].source, MenuSource::Agent);
    }

    #[gpui::test]
    fn navigation_control_exposes_and_opens_only_panels(cx: &mut TestAppContext) {
        let (nav, cx) = cx.add_window_view(|window, cx| {
            NavigationMenu::new(
                "Site",
                vec![
                    MenuSection::new("pricing", "Pricing", vec![]),
                    MenuSection::new("careers", "Careers", vec![]),
                    MenuSection::new(
                        "products",
                        "Products",
                        vec![MenuItem::action("all", "All products").into()],
                    ),
                ],
                window,
                cx,
            )
        });
        nav.update(cx, |nav, cx| {
            let state = nav.inspect();
            assert_eq!(state.items, ["Products"]);
            assert_eq!(state.choice_labels.unwrap()[0].0, json!("products"));
            for value in [json!("pricing"), json!("careers"), json!(3)] {
                assert!(nav.apply("setValue", &[value], cx).is_err());
                assert!(nav.value().is_none());
            }
            nav.apply("setValue", &[json!("products")], cx).unwrap();
            assert_eq!(nav.value().unwrap().as_ref(), "products");
            nav.apply("setValue", &[Value::Null], cx).unwrap();
            assert!(nav.value().is_none());
        });
    }

    #[gpui::test]
    fn controlled_navigation_keeps_the_destination_after_closing(cx: &mut TestAppContext) {
        let (nav, cx) = cx.add_window_view(|window, cx| {
            NavigationMenu::new(
                "Site",
                vec![
                    MenuSection::new("learn", "Learn", vec![MenuItem::action("a", "A").into()]),
                    MenuSection::new("pricing", "Pricing", vec![]),
                ],
                window,
                cx,
            )
            .with_default_value("learn")
            .with_controlled_value()
        });
        cx.focus(&nav);
        cx.simulate_keystrokes("right");
        nav.update_in(cx, |nav, window, cx| {
            assert!(nav.open);
            assert!(nav.set_value(None, window, cx));
            assert_eq!(nav.root, 1);
        });
        cx.simulate_keystrokes("enter");
        nav.read_with(cx, |nav, _| assert!(!nav.open));
    }

    #[gpui::test]
    fn navigation_links_only_have_no_panel_value(cx: &mut TestAppContext) {
        let (nav, cx) = cx.add_window_view(|window, cx| {
            NavigationMenu::new(
                "Site",
                vec![MenuSection::new("pricing", "Pricing", vec![])],
                window,
                cx,
            )
        });
        let selections = Rc::new(RefCell::new(Vec::new()));
        cx.update(|_, cx| {
            let selections = selections.clone();
            cx.subscribe(&nav, move |_, selection: &MenuSelection, _| {
                selections.borrow_mut().push(selection.path.clone());
            })
            .detach();
        });
        nav.update(cx, |nav, cx| {
            assert!(nav.apply("setValue", &[json!("pricing")], cx).is_err());
            assert!(nav.value().is_none());
        });
        cx.focus(&nav);
        cx.simulate_keystrokes("space");
        assert!(selections.borrow().is_empty());
        cx.simulate_keystrokes("enter");
        assert_eq!(*selections.borrow(), [vec![SharedString::from("pricing")]]);
        nav.read_with(cx, |nav, _| assert!(nav.value().is_none()));
    }

    #[gpui::test]
    fn navigation_skips_disabled_trigger_and_enters_content(cx: &mut TestAppContext) {
        let (nav, cx) = cx.add_window_view(|window, cx| {
            let mut unavailable = MenuSection::new("disabled", "Disabled", Vec::new());
            unavailable.disabled = true;
            NavigationMenu::new(
                "Site",
                vec![
                    MenuSection::new("home", "Home", Vec::new()),
                    unavailable,
                    MenuSection::new(
                        "docs",
                        "Docs",
                        vec![MenuItem::action("guide", "Guide").into()],
                    ),
                ],
                window,
                cx,
            )
        });
        cx.focus(&nav);
        cx.simulate_keystrokes("right down");
        nav.read_with(cx, |nav, _| {
            assert_eq!(nav.value().unwrap().as_ref(), "docs");
            assert_eq!(nav.highlighted().unwrap().value.as_ref(), "guide");
        });
    }
}
