//! Scoped Menus share an entity and a focus handle. Their logical popup
//! lifetimes are independent of the currently displayed panels.

use super::*;
use crate::menu::{MenuChangeOptions, MenuCloseOptions, MenuOpenOptions};

pub(super) type Nodes = HashMap<Vec<SharedString>, Rc<Node>>;

#[derive(Debug, Default)]
pub(super) struct Node {
    pub(super) id: usize,
    pub(super) trigger: Rc<crate::platform::TriggerBox>,
    pub(super) attached: Cell<bool>,
    pub(super) open: Cell<bool>,
    // Re-showing an ancestor lifts this still-open layer above it.
    pub(super) layer_generation: Cell<u64>,
    payload: RefCell<Option<crate::lists::Value>>,
    pub(super) anchor: RefCell<Option<crate::platform::Anchor>>,
    pub(super) pending_focus: Cell<Option<MenuInitialFocus>>,
    pub(super) previous: RefCell<Option<PreviousFocus>>,
    highlight: Cell<Option<usize>>,
    pub(super) input: Cell<PanelInput>,
    pointer_opener: Cell<bool>,
    pub(super) escape_requested: Cell<bool>,
    skip_return: Cell<bool>,
    // A wait keeps the close count of the primitive that started it.
    pub(super) session: RefCell<Rc<Cell<u64>>>,
}

#[derive(Clone, Debug)]
pub(super) enum PreviousFocus {
    Row(usize),
    Panel(usize),
    Trigger(gpui::WeakFocusHandle),
}

impl Node {
    pub(super) fn restart_input(&self) {
        self.input.set(PanelInput::new(self.pointer_opener.get()));
    }

    fn raise_layer(&self) {
        self.layer_generation
            .set(self.layer_generation.get().wrapping_add(1));
    }

    pub(super) fn session(&self) -> u64 {
        self.session.borrow().get()
    }

    pub(super) fn new(id: usize) -> Self {
        Self {
            id,
            ..Self::default()
        }
    }
}

#[derive(Default)]
pub(super) struct Results {
    pub(super) waiters: Vec<futures_channel::oneshot::Sender<MenuResult>>,
    pub(super) aborts: Vec<Task<()>>,
    requested: Option<MenuResult>,
}

impl Results {
    pub(super) fn finish(self, result: MenuResult) {
        for waiter in self.waiters {
            _ = waiter.send(result.clone());
        }
    }
}

impl MenuState {
    pub(crate) fn scope_attached(&self, path: &[SharedString]) -> bool {
        path.is_empty()
            || self
                .submenus
                .get(path)
                .is_some_and(|node| node.attached.get())
    }

    pub(crate) fn scoped_open(&self, path: &[SharedString]) -> bool {
        if path.is_empty() {
            self.open.get()
        } else {
            self.submenus.get(path).is_some_and(|node| node.open.get())
        }
    }

    pub(crate) fn scoped_payload(&self, path: &[SharedString]) -> Option<crate::lists::Value> {
        if path.is_empty() {
            self.payload.borrow().clone()
        } else {
            self.submenus.get(path)?.payload.borrow().clone()
        }
    }

    pub(crate) fn scoped_anchor(&self, path: &[SharedString]) -> Option<Bounds<Pixels>> {
        if path.is_empty() {
            return match self.anchor(None) {
                Some(anchor) => anchor.rendered_rect(),
                None => self.trigger_box()?.bounds.get(),
            };
        }
        let node = self.submenus.get(path)?;
        if let Some(anchor) = node.anchor.borrow().as_ref() {
            return anchor.rendered_rect();
        }
        self.submenu_trigger(path)?;
        node.trigger.bounds.get()
    }

    pub(crate) fn scoped_mounted(&self, path: &[SharedString]) -> bool {
        self.scoped_open(path) || self.measured_panel(path).is_some()
    }

    pub(super) fn measured_panel(&self, path: &[SharedString]) -> Option<PanelId> {
        let key = if path.is_empty() {
            Root
        } else {
            Child(self.submenus.get(path)?.id)
        };
        self.measured.borrow().get(&key)?.bounds?;
        Some(key)
    }

    pub(super) fn submenu_trigger(&self, path: &[SharedString]) -> Option<Bounds<Pixels>> {
        let node = self.submenus.get(path)?;
        let parent = if path.len() == 2 {
            &[]
        } else {
            &path[..path.len() - 1]
        };
        let key = self.measured_panel(parent)?;
        if !self.measured.borrow()[&key].rows.shows(node.id) {
            return None;
        }
        self.geometry.borrow().get(&node.id).copied()
    }
}

// A drill-in hides the parent's other rows and any sibling content
// already mounted. Each close undoes only that drill-in's isolation.
#[derive(Clone, Copy, Debug)]
pub(super) enum SheetRows {
    All,
    Only(usize),
    Except(usize),
    Hidden,
}

impl SheetRows {
    pub(super) fn shows(self, id: usize) -> bool {
        match self {
            Self::All => true,
            Self::Only(opener) => id == opener,
            Self::Except(covered) => id != covered,
            Self::Hidden => false,
        }
    }

    pub(super) fn isolated(self) -> bool {
        matches!(self, Self::Only(_) | Self::Hidden)
    }
}

pub(super) struct SheetCover {
    owner: usize,
    covered: usize,
    released: bool,
    // If both panels were mounted when the first isolated its rows,
    // its sibling content was hidden along with the sibling trigger.
    hides_content: bool,
}

impl Menu {
    pub(super) fn inline_rows(&self, id: usize) -> SheetRows {
        if !self.resolved_sheet {
            return SheetRows::All;
        }
        match self.sheet_covers.iter().find(|cover| cover.owner == id) {
            Some(cover) if cover.released => SheetRows::Except(cover.covered),
            Some(_) => SheetRows::Hidden,
            None => SheetRows::Only(id),
        }
    }

    pub(super) fn panel_visible(&self, key: PanelId) -> bool {
        !self.resolved_sheet
            || self.ancestors(key).all(|id| {
                !self
                    .sheet_covers
                    .iter()
                    .any(|cover| cover.owner == id && !cover.released && cover.hides_content)
            })
    }

    pub(super) fn panel_rows(&self, key: PanelId) -> SheetRows {
        if !self.resolved_sheet {
            return SheetRows::All;
        }
        if !self.panel_visible(key) {
            return SheetRows::Hidden;
        }
        self.mounted_child(key)
            .map_or(SheetRows::All, |id| self.inline_rows(id))
    }

    pub(super) fn mounted_child(&self, key: PanelId) -> Option<usize> {
        self.trail
            .iter()
            .copied()
            .find(|&id| self.parent_panel(id) == key)
    }

    pub(super) fn open_panel_child(&self, key: PanelId) -> Option<usize> {
        let panel = self.panel(key);
        if self.resolved_sheet
            && let Some(cover) = self
                .sheet_covers
                .iter()
                .rev()
                .find(|cover| items(panel).any(|id| id == cover.owner))
        {
            return Some(cover.owner);
        }
        items(panel).find(|&id| self.child_open(id))
    }

    // A fresh mount runs each open child's isolation in registration
    // order. An interrupted close keeps the existing layer order, but
    // both children are already present when the sheet shows again.
    pub(super) fn remount_sheet_children(&mut self, parent: PanelId) {
        let mut existing = false;
        for cover in &mut self.sheet_covers {
            if self.rows[cover.owner].parent.map_or(Root, Child) == parent {
                cover.hides_content = true;
                existing = true;
            }
        }
        if existing {
            return;
        }
        let mut previous = None;
        let mut mounted = Vec::new();
        for owner in items(self.panel(parent)).filter(|&id| self.child_open(id)) {
            if let Some(covered) = previous {
                mounted.push(SheetCover {
                    owner,
                    covered,
                    released: false,
                    hides_content: true,
                });
            }
            previous = Some(owner);
        }
        self.sheet_covers.extend(mounted);
    }

    pub(super) fn cover_sheet_sibling(&mut self, parent: PanelId, id: usize) -> Option<usize> {
        if !self.resolved_sheet {
            return None;
        }
        let covered = self.mounted_child(parent).filter(|&row| row != id)?;
        self.sheet_covers.push(SheetCover {
            owner: id,
            covered,
            released: false,
            hides_content: self.keeps_child(id),
        });
        // The sibling is still open. Keep its own return target intact and
        // remember the actual focus (which can differ from its highlight).
        let previous = if self.in_branch(self.keyboard_panel(), Child(covered))
            || self.active == Some(covered)
        {
            let previous = self.active.take().map(PreviousFocus::Row).or_else(|| {
                let Child(row) = self.focused_popup? else {
                    return None;
                };
                Some(PreviousFocus::Panel(row))
            });
            self.focused_popup = None;
            previous
        } else {
            None
        };
        self.node(id).previous.replace(previous);
        self.search.reset();
        Some(covered)
    }

    pub(super) fn covered_in_sheet(&self, id: usize) -> bool {
        self.sheet_covers
            .iter()
            .any(|cover| cover.covered == id && !cover.released)
    }

    pub(super) fn return_from_child(&mut self, parent: PanelId, id: usize, cx: &mut Context<Self>) {
        let previous = self.node(id).previous.take();
        // A hidden sheet can lose focus altogether. A hover preview
        // instead leaves the keyboard on the parent popup.
        if self.resolved_sheet
            && self.active.is_none()
            && self.focused_popup.is_none()
            && previous.is_none()
        {
            return;
        }
        self.active = None;
        self.focused_popup = Some(parent);
        if let Some(previous) = previous {
            self.restore_parent(previous, cx);
        }
    }

    pub(super) fn node(&self, id: usize) -> &Node {
        self.rows[id].submenu.as_deref().expect("submenu trigger")
    }

    pub(super) fn child_open(&self, id: usize) -> bool {
        self.rows[id]
            .submenu
            .as_ref()
            .is_some_and(|node| node.open.get())
    }

    pub(super) fn keeps_child(&self, id: usize) -> bool {
        self.rows[id].submenu.is_some() && self.rows[id].item.handlers.submenu_keep_mounted
    }

    // A submenu is declared inside its parent's content. Its own content
    // may come and go without losing the trigger or pending focus request.
    pub(super) fn content_attached(&self, panel: PanelId) -> bool {
        (self.is_open() || self.exit.is_some() || self.content_props.keep_mounted)
            && self.ancestors(panel).all(|id| {
                self.child_open(id) || self.keeps_child(id) || self.exiting_panel(Child(id))
            })
    }

    fn children_of(&self, parent: Option<usize>) -> &[PanelRow] {
        parent.map_or_else(
            || self.panels[self.root].as_slice(),
            |id| self.rows[id].children.as_slice(),
        )
    }

    // The rule before a close is cancelable and passes on the input source,
    // but neither the event nor the return value belongs to the descendant.
    pub(super) fn ask_child(
        &mut self,
        parent: Option<usize>,
        source: crate::kernel::ChangeSource,
        cx: &mut Context<Self>,
    ) -> bool {
        let child = items(self.children_of(parent)).find(|&id| self.child_open(id));
        child.is_none_or(|id| {
            crate::kernel::with_source(source, || {
                self.propose_child_close(
                    id,
                    ChangeReason::ParentClose,
                    None,
                    None,
                    FocusReturn::Skip,
                    cx,
                )
            })
        })
    }

    // An open change rearms direct children, not the entire subtree.
    pub(super) fn reset_child_escape(&self, parent: Option<usize>) {
        for row in items(self.children_of(parent)) {
            if let Some(node) = &self.rows[row].submenu {
                node.escape_requested.set(false);
            }
        }
    }

    // The actual change, including a direct owner write, asks any child
    // that is still open. It cannot veto the already committed parent.
    pub(super) fn parent_closed(&mut self, parent: Option<usize>, cx: &mut Context<Self>) {
        self.reset_child_escape(parent);
        let children: Vec<_> = items(self.children_of(parent))
            .filter(|&id| self.child_open(id))
            .collect();
        for id in children {
            self.propose_child_close(
                id,
                ChangeReason::ParentClose,
                None,
                None,
                FocusReturn::Skip,
                cx,
            );
        }
    }

    pub(super) fn commit_child_close(&mut self, id: usize, cx: &mut Context<Self>) {
        if !self.node(id).open.replace(false) {
            return;
        }
        if !self.resolved_sheet {
            // A later popup can return through a sibling that closes first.
            for &other in &self.trail {
                if other == id {
                    continue;
                }
                let mut previous = self.node(other).previous.borrow_mut();
                let target = match *previous {
                    Some(PreviousFocus::Row(row)) => self.parent_panel(row),
                    Some(PreviousFocus::Panel(row)) => Child(row),
                    _ => continue,
                };
                if self.in_branch(target, Child(id)) {
                    *previous = self.node(id).previous.borrow().clone();
                }
            }
        }
        self.begin_child_exit(id, cx);
        if !self.child_exits.contains_key(&id) {
            self.child_layers.retain(|&row| row != id);
        }
        self.positions.remove(&Child(id));
        self.node(id).pointer_opener.set(false);
        self.sheet_covers.retain(|cover| cover.owner != id);
        if let Some(cover) = self
            .sheet_covers
            .iter_mut()
            .find(|cover| cover.covered == id && !cover.released)
        {
            cover.released = true;
            let owner = cover.owner;
            // Inherit the covered popup's return target before it forgets
            // it. The row inside it can no longer receive focus.
            let mut target = self.node(owner).previous.borrow_mut();
            if target.is_some() {
                *target = self.node(id).previous.borrow().clone();
            }
        }
        let node = self.node(id);
        node.session.borrow().set(node.session().wrapping_add(1));
        if self.node(id).skip_return.replace(false) {
            self.node(id).previous.take();
        }
        self.node(id).pending_focus.take();
        self.node(id).highlight.take();
        self.parent_closed(Some(id), cx);
        if !self.resolved_sheet && !self.child_exits.contains_key(&id) && !self.trail.contains(&id)
        {
            self.forget_exit_geometry(id);
        }
        // A synchronous root close can still include a displayed popover
        // in its exit. Release its content when the surface leaves the tree.
        if self.resolved_sheet || !self.trail.contains(&id) {
            self.release_child_content(id);
        }
        if let Some(mut results) = self.results.remove(&Some(id)) {
            let result = results.requested.take().unwrap_or(PopupResult {
                reason: PopupResultReason::Closed(MenuOpenChangeReason::Imperative),
                source: crate::kernel::ChangeSource::Programmatic,
                return_value: None,
            });
            results.finish(result);
        }
    }

    fn propose_child_close(
        &mut self,
        id: usize,
        reason: ChangeReason,
        event: Option<InputEvent>,
        return_value: Option<SharedString>,
        restore_focus: FocusReturn,
        cx: &mut Context<Self>,
    ) -> bool {
        let source = reason.source(event.as_ref().map(InputEvent::source), Default::default());
        if !self.child_open(id) || !self.ask_child(Some(id), source, cx) {
            return false;
        }
        let veto = Self::open_change_veto(
            self.rows[id].item.handlers.submenu_open.as_deref(),
            false,
            reason,
            event,
            return_value.as_ref(),
        );
        if let Some(results) = self.results.get_mut(&Some(id)) {
            results.requested = (!veto).then(|| PopupResult {
                reason: PopupResultReason::Closed(reason.into()),
                source,
                return_value,
            });
        }
        // An explicit controller close can supply the same reason as
        // a keyboard or pointer request while still asking to return focus.
        self.node(id)
            .skip_return
            .set(!veto && restore_focus == FocusReturn::Skip);
        if !veto && self.rows[id].controlled_open != Some(true) {
            self.commit_child_close(id, cx);
        }
        !veto
    }

    pub(super) fn close_child(
        &mut self,
        id: usize,
        reason: ChangeReason,
        event: Option<InputEvent>,
        return_value: Option<SharedString>,
        restore_focus: FocusReturn,
        cx: &mut Context<Self>,
    ) -> bool {
        let held = !self.trail.contains(&id);
        let visible = !held && self.in_branch(self.keyboard_panel(), Child(id));
        let layers = self.child_layers.len();
        let accepted = self.propose_child_close(id, reason, event, return_value, restore_focus, cx);
        self.prune_closed_panels(cx);
        // Pruning only notifies for painted branches. A held child can stay
        // open even when its parent-close request closed a descendant.
        if held && self.child_layers.len() != layers {
            cx.notify();
        }
        if visible && !self.child_open(id) && restore_focus == FocusReturn::Now {
            let previous = self.node(id).previous.take();
            if let Some(previous) = previous {
                self.restore_parent(previous, cx);
            }
        }
        accepted
    }

    pub(crate) fn close_scoped(
        &mut self,
        path: &[SharedString],
        options: MenuCloseOptions,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(id) = self.state.submenus.get(path).map(|node| node.id) else {
            return false;
        };
        self.close_child(
            id,
            options
                .reason
                .unwrap_or(MenuOpenChangeReason::Imperative)
                .into(),
            options.event,
            options.return_value,
            FocusReturn::Now,
            cx,
        )
    }

    pub(crate) fn open_scoped(
        &mut self,
        path: &[SharedString],
        options: MenuChangeOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(id) = self.state.submenus.get(path).map(|node| node.id) else {
            return false;
        };
        !self.child_open(id)
            && self.open_child(
                id,
                MenuOpenOptions {
                    event: options.event,
                    reason: Some(MenuPayloadChangeReason::Imperative),
                    ..Default::default()
                },
                options
                    .reason
                    .unwrap_or(MenuOpenChangeReason::Imperative)
                    .into(),
                window,
                cx,
            )
    }

    pub(super) fn propose_child_open(
        &mut self,
        id: usize,
        reason: ChangeReason,
        options: MenuOpenOptions,
        pointer: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        // Every new opening checks siblings at the time of the request,
        // even if a prior hover already asked them to close.
        let parent = self.rows[id].parent;
        let siblings: Vec<_> = items(self.children_of(parent))
            .filter(|&other| self.child_open(other))
            .collect();
        for sibling in siblings {
            if !self.close_child(
                sibling,
                ChangeReason::SubmenuSwitch,
                None,
                None,
                FocusReturn::Skip,
                cx,
            ) {
                return false;
            }
        }
        let node = self.node(id);
        node.pointer_opener.set(pointer);
        // Siblings have agreed to switch. Like the root, keep this request
        // even if onOpenChange cancels it and the owner opens later.
        if self.rows[id].controlled_open == Some(false)
            && self.content_attached(self.parent_panel(id))
        {
            node.pending_focus.set(Some(initial_focus(&options)));
        }
        let handlers = &self.rows[id].item.handlers;
        let event = options.event;
        let payload_reason = options
            .reason
            .unwrap_or(MenuPayloadChangeReason::Imperative)
            .into();
        node.anchor.replace(options.anchor);
        node.previous.take();
        let previous = node.payload.borrow().clone();
        let write = |value, cx: &mut Context<Self>| {
            Self::change_payload(
                &node.payload,
                handlers.submenu_payload.as_deref(),
                value,
                payload_reason,
                event.clone(),
                cx,
            )
        };
        write(options.payload.flatten(), cx);
        if Self::open_change_veto(
            handlers.submenu_open.as_deref(),
            true,
            reason,
            event.clone(),
            None,
        ) {
            if !write(previous.clone(), cx) {
                node.payload.replace(previous);
            }
            return false;
        }
        true
    }

    pub(super) fn open_child(
        &mut self,
        id: usize,
        options: MenuOpenOptions,
        reason: ChangeReason,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let parent = self.rows[id].parent;
        let opening = !self.child_open(id);
        let focus = if opening {
            initial_focus(&options)
        } else {
            options.focus
        };
        if opening {
            let pointer = PanelInput::pointer_opener(options.event.as_ref(), reason);
            if !self.propose_child_open(id, reason, options, pointer, cx) {
                return false;
            }
            if self.rows[id].controlled_open == Some(false) {
                return true;
            }
            self.commit_child_open(id);
        } else if let Some(payload) = options.payload
            && Self::change_payload(
                &self.node(id).payload,
                self.rows[id].item.handlers.submenu_payload.as_deref(),
                payload,
                options
                    .reason
                    .unwrap_or(MenuPayloadChangeReason::Imperative)
                    .into(),
                None,
                cx,
            )
            && options.anchor.is_some()
        {
            self.node(id).anchor.replace(options.anchor);
        }
        if (!self.is_open() && !self.sheet_attached())
            || parent.is_some_and(|row| !self.trail.contains(&row))
        {
            self.highlight_retained_child(id, focus, cx);
            return true;
        }
        if opening {
            self.submenu_hover = None;
            self.prepare_child(id);
            self.push_submenu(id);
            self.show_open_children(Child(id));
        }
        let shown = self.trail.contains(&id) && self.panel_visible(Child(id));
        if self.resolved_sheet && (!self.is_open() || !shown) {
            self.highlight_child(id, focus);
        } else if shown && self.focus_panel(Child(id), focus, cx) {
            self.focus.focus(window, cx);
        }
        cx.notify();
        true
    }

    pub(super) fn remember_parent_row(&self, id: usize) {
        let previous = self
            .active
            .filter(|&row| !self.resolved_sheet || self.rows[row].parent == self.rows[id].parent)
            .map(PreviousFocus::Row)
            .or_else(|| match self.focused_popup {
                Some(Child(row)) if !self.resolved_sheet => Some(PreviousFocus::Panel(row)),
                _ => None,
            });
        self.node(id).previous.replace(previous);
    }

    pub(super) fn restore_parent(&mut self, previous: PreviousFocus, cx: &mut Context<Self>) {
        match previous {
            PreviousFocus::Panel(id) => {
                if self.trail.contains(&id) {
                    self.active = None;
                    self.focused_popup = Some(Child(id));
                }
            }
            PreviousFocus::Row(row) => {
                if self.rows[row]
                    .parent
                    .is_some_and(|parent| !self.trail.contains(&parent))
                {
                    return;
                }
                self.set_active(row);
                self.reveal_row = Some(row);
            }
            PreviousFocus::Trigger(trigger) => {
                self.active = None;
                self.focused_popup = Some(Root);
                let menu = cx.weak_entity();
                let session = self.open_session;
                let window = self.window;
                cx.defer(move |cx| {
                    _ = window.update(cx, |_, window, cx| {
                        let Some(menu) = menu.upgrade() else { return };
                        let menu = menu.read(cx);
                        if menu.open_session == session
                            && menu.trail.is_empty()
                            && menu.active.is_none()
                            && menu.focus.is_focused(window)
                            && let Some(target) = menu.controller_focus(&[], cx)
                            && trigger == target
                            && target.is_rendered(window)
                        {
                            target.focus(window, cx);
                        }
                    });
                });
            }
        }
    }

    // Highlight is local to a menu. Only the active row owns virtual focus.
    pub(super) fn panel_highlight(&self, parent: Option<usize>) -> Option<usize> {
        parent.map_or(self.root_highlight, |id| self.node(id).highlight.get())
    }

    pub(super) fn clear_panel_highlight(&mut self, panel: PanelId) -> bool {
        match panel {
            Root => self.root_highlight.take(),
            Child(id) => self.node(id).highlight.take(),
        }
        .is_some()
    }

    pub(super) fn set_active(&mut self, item: usize) {
        self.set_highlight(item);
        self.active = Some(item);
    }

    pub(super) fn set_highlight(&mut self, item: usize) {
        if let Some(id) = self.rows[item].parent {
            self.node(id).highlight.set(Some(item));
        } else {
            self.root_highlight = Some(item);
        }
    }

    // Hidden content can update its highlight but cannot take focus.
    pub(super) fn highlight_retained_child(
        &self,
        id: usize,
        focus: MenuInitialFocus,
        cx: &mut Context<Self>,
    ) {
        if !self.content_attached(Child(id)) {
            return;
        }
        self.highlight_child(id, focus);
        cx.notify();
    }

    fn highlight_child(&self, id: usize, focus: MenuInitialFocus) {
        let mut rows = items(&self.rows[id].children);
        let item = match focus {
            MenuInitialFocus::First => rows.next(),
            MenuInitialFocus::Last => rows.next_back(),
            MenuInitialFocus::Popup | MenuInitialFocus::None => None,
        };
        if let Some(item) = item {
            self.node(id).highlight.set(Some(item));
        }
    }

    fn submenu_ids(&self, parent: Option<usize>) -> Vec<usize> {
        items(self.children_of(parent))
            .filter(|&id| self.rows[id].submenu.is_some())
            .collect()
    }

    // A data row survives unmount. Its primitive exists exactly while the
    // parent content exists, independently of the child's own popup.
    pub(super) fn attach_children(&mut self, parent: Option<usize>) {
        for id in self.submenu_ids(parent) {
            if self.node(id).attached.replace(true) {
                continue;
            }
            if self.rows[id].controlled_open == Some(true) {
                self.commit_child_open(id);
            }
            if self.keeps_child(id) {
                self.attach_children(Some(id));
            }
        }
    }

    pub(super) fn commit_child_open(&mut self, id: usize) {
        if self.child_exits.remove(&id).is_some() {
            self.child_layers.retain(|&row| row != id);
        }
        if self.node(id).open.replace(true) {
            return;
        }
        self.node(id).restart_input();
        self.node(id).escape_requested.set(false);
        self.reset_child_escape(Some(id));
        self.node(id).raise_layer();
        if !self.keeps_child(id) {
            self.child_layers.push(id);
            self.attach_children(Some(id));
            return;
        }
        // Showing an ancestor shows its already-open descendants again,
        // in their existing order, above the newly registered layer.
        let mut layers = std::mem::take(&mut self.child_layers);
        let nested = layers
            .extract_if(.., |&mut row| self.in_branch(Child(row), Child(id)))
            .collect::<Vec<_>>();
        for &row in &nested {
            self.node(row).restart_input();
            self.node(row).raise_layer();
        }
        layers.push(id);
        layers.extend(nested);
        self.child_layers = layers;
    }

    pub(super) fn release_child_content(&mut self, id: usize) {
        if !self.child_open(id) && !self.keeps_child(id) && !self.child_exits.contains_key(&id) {
            self.detach_children(Some(id));
        }
    }

    pub(super) fn detach_children(&mut self, parent: Option<usize>) {
        // Sheet isolation belongs to the mounted siblings. On remount their
        // owners may have closed one or both while the declarations were gone.
        self.sheet_covers
            .retain(|cover| self.rows[cover.owner].parent != parent);
        for id in self.submenu_ids(parent) {
            if !self.node(id).attached.replace(false) {
                continue;
            }
            self.child_layers.retain(|&row| row != id);
            self.child_exits.remove(&id);
            self.positions.remove(&Child(id));
            let node = self.node(id);
            node.open.set(false);
            node.highlight.take();
            node.pointer_opener.set(false);
            node.previous.take();
            node.skip_return.set(false);
            node.escape_requested.set(false);
            node.pending_focus.take();
            node.payload.take();
            node.anchor.take();
            // A destroy differs from a close. Existing wait callbacks see
            // their original close count even after this path rebinds.
            let next = node.session().wrapping_add(1);
            Rc::make_mut(&mut node.session.borrow_mut()).set(next);
            // Dropping the senders settles MenuClosed as Unmount and
            // dropping the tasks disconnects aborts from the next mount.
            self.results.remove(&Some(id));
            self.pending_announcements.remove(&Some(id));
            self.pending_actions
                .retain(|key, _| key.panel(&self.rows) != Some(id));
            self.action_errors
                .retain(|key, _| key.panel(&self.rows) != Some(id));
            self.detach_children(Some(id));
        }
    }

    // All panels share one GPUI focus handle. The active row represents
    // item focus within that handle, including for disabled menu items.
    pub(super) fn focus_panel(
        &mut self,
        panel: PanelId,
        focus: MenuInitialFocus,
        cx: &mut Context<Self>,
    ) -> bool {
        let item = match focus {
            MenuInitialFocus::First => self.visible_items(panel).next(),
            MenuInitialFocus::Last => self.visible_items(panel).next_back(),
            MenuInitialFocus::None => return false,
            MenuInitialFocus::Popup => {
                self.active = None;
                self.focused_popup = Some(panel);
                return true;
            }
        };
        let Some(item) = item else {
            return false;
        };
        if !self.focus_item(panel, item, cx) {
            return false;
        }
        self.reveal_row = Some(item);
        true
    }

    pub(super) fn focus_item(
        &mut self,
        panel: PanelId,
        item: usize,
        cx: &mut Context<Self>,
    ) -> bool {
        let child = items(self.panel(panel)).find(|&id| self.child_open(id));
        if let Some(id) = child
            && id != item
            && !self.close_child(
                id,
                ChangeReason::SubmenuSwitch,
                None,
                None,
                FocusReturn::Skip,
                cx,
            )
        {
            return false;
        }
        if self.is_open() && self.on_trail(panel) && self.panel_rows(panel).shows(item) {
            self.set_active(item);
        } else {
            self.set_highlight(item);
        }
        true
    }
}
