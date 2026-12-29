//! Scoped Menus share an entity and a focus handle. Their logical popup
//! lifetimes are independent of the currently displayed chain of panels.

use super::*;
use crate::menu::{MenuChangeOptions, MenuCloseOptions, MenuOpenOptions};

pub(super) type Nodes = HashMap<Vec<SharedString>, Rc<Node>>;

#[derive(Debug, Default)]
pub(super) struct Node {
    pub(super) id: usize,
    pub(super) trigger: Rc<crate::platform::TriggerBox>,
    pub(super) open: Cell<bool>,
    payload: RefCell<Option<crate::lists::Value>>,
    pub(super) anchor: RefCell<Option<crate::platform::Anchor>>,
    pub(super) pending_open: Cell<Option<PendingOpen>>,
    pub(super) previous: Cell<Option<usize>>,
    pub(super) session: Cell<u64>,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct PendingOpen {
    pub(super) focus: MenuInitialFocus,
    pub(super) pointer: bool,
}

impl Node {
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
        self.scoped_open(path) || (!self.open.get() && self.panel_depth(path).is_some())
    }

    // A depth is reused by siblings. A measurement belongs to the trigger
    // that opened that particular panel, including during a retained exit.
    pub(super) fn panel_depth(&self, path: &[SharedString]) -> Option<usize> {
        let (depth, owner) = if path.is_empty() {
            (0, self.trigger_id.get())
        } else {
            (path.len() - 1, self.submenus.get(path)?.id)
        };
        let measured = self.measured.borrow();
        let panel = measured.get(depth)?;
        (panel.owner == owner && panel.bounds.is_some()).then_some(depth)
    }

    pub(super) fn submenu_trigger(&self, path: &[SharedString]) -> Option<Bounds<Pixels>> {
        let node = self.submenus.get(path)?;
        let parent = if path.len() == 2 {
            &[]
        } else {
            &path[..path.len() - 1]
        };
        let depth = self.panel_depth(parent)?;
        if self.measured.borrow()[depth]
            .inline_opener
            .is_some_and(|id| id != node.id)
        {
            return None;
        }
        self.geometry.borrow().get(&node.id).copied()
    }
}

impl Menu {
    pub(super) fn node(&self, id: usize) -> &Node {
        self.rows[id].submenu.as_deref().expect("submenu trigger")
    }

    pub(super) fn child_open(&self, id: usize) -> bool {
        self.rows[id]
            .submenu
            .as_ref()
            .is_some_and(|node| node.open.get())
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
    ) -> bool {
        let child = items(self.children_of(parent)).find(|&id| self.child_open(id));
        child.is_none_or(|id| {
            crate::kernel::with_source(source, || {
                self.propose_child_close(id, ChangeReason::ParentClose, None, None)
            })
        })
    }

    // The actual change, including a direct owner write, asks any child
    // that is still open. It cannot veto the already committed parent.
    pub(super) fn parent_closed(&mut self, parent: Option<usize>) {
        let children: Vec<_> = items(self.children_of(parent))
            .filter(|&id| self.child_open(id))
            .collect();
        for id in children {
            self.propose_child_close(id, ChangeReason::ParentClose, None, None);
        }
    }

    pub(super) fn commit_child_close(&mut self, id: usize) {
        if !self.node(id).open.replace(false) {
            return;
        }
        self.node(id)
            .session
            .set(self.node(id).session.get().wrapping_add(1));
        self.node(id).pending_open.take();
        self.parent_closed(Some(id));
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
    ) -> bool {
        let source = reason.source(event.as_ref().map(InputEvent::source), Default::default());
        if !self.child_open(id) || !self.ask_child(Some(id), source) {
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
        if !veto && self.rows[id].controlled_open != Some(true) {
            self.commit_child_close(id);
        }
        !veto
    }

    pub(super) fn close_child(
        &mut self,
        id: usize,
        reason: ChangeReason,
        event: Option<InputEvent>,
        return_value: Option<SharedString>,
        cx: &mut Context<Self>,
    ) -> bool {
        let visible = self.trail.contains(&id);
        let accepted = self.propose_child_close(id, reason, event, return_value);
        self.prune_closed_panels(cx);
        if visible
            && !self.child_open(id)
            && reason == ChangeReason::Imperative
            && let Some(previous) = self.node(id).previous.get()
        {
            self.active = Some(previous);
            self.reveal_row = self.active;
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
        &self,
        id: usize,
        reason: ChangeReason,
        options: MenuOpenOptions,
        pointer: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let node = self.node(id);
        // Siblings have agreed to switch. Like the root, keep this request
        // even if onOpenChange cancels it and the owner opens later.
        if self.rows[id].controlled_open == Some(false) {
            node.pending_open.set(Some(PendingOpen {
                focus: initial_focus(&options),
                pointer,
            }));
        }
        let handlers = &self.rows[id].item.handlers;
        let event = options.event;
        let payload_reason = options
            .reason
            .unwrap_or(MenuPayloadChangeReason::Imperative)
            .into();
        node.anchor.replace(options.anchor);
        node.previous.set(None);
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
            let siblings: Vec<_> = items(self.children_of(parent))
                .filter(|&other| self.child_open(other))
                .collect();
            for sibling in siblings {
                if !self.close_child(sibling, ChangeReason::SubmenuSwitch, None, None, cx) {
                    return false;
                }
            }
            if !self.propose_child_open(id, reason, options, false, cx) {
                return false;
            }
            if self.rows[id].controlled_open == Some(false) {
                return true;
            }
            let node = self.node(id);
            node.previous
                .set(self.active.filter(|row| self.rows[*row].parent == parent));
            node.open.set(true);
        } else if let Some(payload) = options.payload
            && Self::change_payload(
                &self.node(id).payload,
                self.rows[id].item.handlers.submenu_payload.as_deref(),
                payload,
                reason,
                None,
                cx,
            )
            && options.anchor.is_some()
        {
            self.node(id).anchor.replace(options.anchor);
        }
        if !self.is_open() {
            return true;
        }
        let depth = if let Some(parent) = parent {
            let Some(index) = self.trail.iter().position(|&row| row == parent) else {
                return true;
            };
            index + 1
        } else {
            0
        };
        if opening {
            self.submenu_hover = None;
            self.truncate_trail(depth);
            self.push_submenu(id, false);
            self.show_open_children();
        }
        if self.trail.get(depth) == Some(&id) && self.focus_panel(depth + 1, focus, cx) {
            self.focus.focus(window, cx);
        }
        cx.notify();
        true
    }

    // All panels share one GPUI focus handle. The active row represents
    // item focus within that handle, including for disabled menu items.
    pub(super) fn focus_panel(
        &mut self,
        depth: usize,
        focus: MenuInitialFocus,
        cx: &mut Context<Self>,
    ) -> bool {
        let item = match focus {
            MenuInitialFocus::First => self.visible_items(depth).next(),
            MenuInitialFocus::Last => self.visible_items(depth).next_back(),
            MenuInitialFocus::None => return false,
            MenuInitialFocus::Popup => {
                if self.keyboard_depth() != depth {
                    self.active = None;
                }
                self.popup_depth = Some(depth);
                return true;
            }
        };
        let Some(item) = item else {
            return false;
        };
        if !self.focus_item(depth, item, cx) {
            return false;
        }
        self.reveal_row = Some(item);
        true
    }

    pub(super) fn focus_item(&mut self, depth: usize, item: usize, cx: &mut Context<Self>) -> bool {
        if self.trail.get(depth).is_some_and(|&id| id != item)
            && self.refuses_submenu_close(depth, ChangeReason::SubmenuSwitch, None, cx)
        {
            return false;
        }
        self.active = Some(item);
        true
    }
}
