//! Menu content receives pointer movement, even over gaps between rows.
//! GPUI also fires hover changes during layout and keyboard navigation.
//! Only actual moves and window exits change the pointer's menu target.

use super::*;

#[derive(Default)]
pub(super) struct Pointer {
    target: Option<(PanelId, Option<usize>)>,
    hit: Rc<Cell<bool>>,
}

impl Pointer {
    pub(super) fn on_row(&self, id: usize) -> bool {
        matches!(self.target, Some((_, Some(row))) if row == id)
    }

    pub(super) fn reset(&mut self) {
        self.target = None;
    }

    pub(super) fn remove(&mut self, panel: PanelId) {
        if self.target.is_some_and(|(key, _)| key == panel) {
            self.reset();
        }
    }
}

impl Menu {
    // Observe the original target before the popup layers handle Escape.
    // The recipient can belong to another Menu and can move focus on veto.
    pub(super) fn track_keys(&self, window: &mut Window, cx: &mut Context<Self>) {
        let menu = cx.weak_entity();
        window.use_keyed_state(("menu-input", menu.entity_id()), cx, |window, cx| {
            let owner = window.window_handle();
            cx.intercept_keystrokes(move |event, window, cx| {
                if owner != window.window_handle() || !crate::kernel::modality_key(&event.keystroke)
                {
                    return;
                }
                let Some(menu) = menu.upgrade() else { return };
                let Some(target) = menu.read(cx).key_target(window, cx) else {
                    return;
                };
                menu.update(cx, |menu, cx| {
                    menu.track_input(target, |input| input.key(&event.keystroke), cx);
                });
            })
        });
    }

    fn key_target(&self, window: &Window, cx: &App) -> Option<PanelId> {
        if self.is_open() && self.focus.contains_focused(window, cx) {
            // Only the actual focused opener counts, never a saved highlight
            // or a sibling that happens to be open in the same panel.
            if let Some(id) = self.active {
                let parent = self.parent_panel(id);
                if self.on_trail(parent) && self.panel_rows(parent).shows(id) {
                    return Some(if self.child_open(id) {
                        Child(id)
                    } else {
                        parent
                    });
                }
                return None;
            }
            return self
                .focused_popup
                .or_else(|| (!self.resolved_sheet).then(|| self.keyboard_panel()));
        }
        self.controller_focus(&[], cx)
            .filter(|trigger| trigger.contains_focused(window, cx))
            .map(|_| Root)
    }

    // Popovers paint on separate GPUI surfaces but their content still
    // belongs to every enclosing Menu. Each tracker has its own last point.
    fn track_input(
        &self,
        mut key: PanelId,
        update: impl Fn(&mut PanelInput) -> bool,
        cx: &mut Context<Self>,
    ) {
        let mut changed = false;
        loop {
            let slot = self.panel_input(key);
            let mut input = slot.get();
            changed |= update(&mut input);
            slot.set(input);
            let Child(id) = key else { break };
            key = self.parent_panel(id);
        }
        if changed {
            cx.notify();
        }
    }

    // The exposed half of the arrow belongs to the same panel.
    pub(super) fn bind_panel_input(
        panel: gpui::Stateful<gpui::Div>,
        key: PanelId,
        cx: &Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        panel
            .capture_any_mouse_down(cx.listener(move |menu, _, _, cx| {
                menu.track_input(key, PanelInput::press, cx);
            }))
            .on_mouse_move(cx.listener(move |menu, event, window, cx| {
                menu.pointer_move(key, None, event, window, cx);
                menu.track_input(key, |input| input.moved(event.position), cx);
            }))
    }

    // An exiting panel is still measured, but cannot be the event target.
    // Check the top painted surface before its opener, which can be covered
    // by another popover. The platform stops at the first containing layer.
    fn popover_contains(&self, id: usize, at: Point<Pixels>, cx: &App) -> bool {
        // A fading modal keeps its place in the stack and shields
        // older layers. Its inert content does not consume the press.
        if !self.child_open(id) {
            return self.exiting_panel(Child(id)) && self.effective_modal() != MenubarModal::None;
        }
        use crate::platform::MenuScope;
        match self.input_scope(cx) {
            MenuScope::Covered => return false,
            MenuScope::PanelAndTriggers
                if self
                    .menubar_scope()
                    .is_some_and(|bar| bar.contains_point(at)) =>
            {
                return true;
            }
            MenuScope::Unrestricted
                if self.menubar_scope().is_some_and(|bar| bar.on_trigger(at)) =>
            {
                return true;
            }
            _ => {}
        }
        if !self.is_open() || !self.trail.contains(&id) {
            return false;
        }
        let measured = self.state.measured.borrow();
        let arrows = self.state.arrows.borrow();
        let panel = self
            .trail
            .iter()
            .rev()
            .copied()
            .map(Child)
            .chain([Root])
            .find(|key| {
                measured
                    .get(key)
                    .and_then(|panel| panel.bounds)
                    .is_some_and(|bounds| bounds.contains(&at))
                    || arrows
                        .get(key)
                        .is_some_and(|(_, bounds)| bounds.contains(&at))
            });
        panel == Some(Child(id))
            || (panel == Some(self.parent_panel(id))
                && self
                    .node(id)
                    .trigger
                    .bounds
                    .get()
                    .is_some_and(|bounds| bounds.contains(&at)))
    }

    pub(super) fn child_inputs(&self, cx: &Context<Self>) -> Vec<gpui::AnyElement> {
        let mut inputs = Vec::new();
        if self.resolved_sheet && !self.child_layers.is_empty() {
            // All inline panels share a press target and viewport.
            let menu = cx.weak_entity();
            inputs.push(crate::platform::bind_popup_input(
                "sheet-input",
                None,
                None,
                None,
                |_, _| false,
                move |_, event, window, cx| {
                    if let Some(InputEvent::MouseDown(event)) = event {
                        _ = menu.update(cx, |menu, cx| menu.press_sheet(&event, window, cx));
                    }
                },
            ));
        }
        inputs.extend(self.child_layers.iter().map(|&id| self.child_input(id, cx)));
        inputs
    }

    // Another menu can open between two children, even in a sheet.
    fn child_input(&self, id: usize, cx: &Context<Self>) -> gpui::AnyElement {
        let menu = cx.weak_entity();
        let key = menu.clone();
        let contains = (!self.resolved_sheet).then(|| {
            let hit = menu.clone();
            let contains: crate::platform::PopupContains = Rc::new(move |at, _, cx| {
                hit.upgrade()
                    .is_some_and(|menu| menu.read(cx).popover_contains(id, at, cx))
            });
            contains
        });
        let sheet = self.resolved_sheet;
        let layer = crate::platform::bind_popup_input(
            "child-input",
            None,
            None,
            contains,
            move |window, cx| {
                key.upgrade()
                    .is_some_and(|menu| menu.read(cx).child_escape_target(id, window).is_some())
            },
            move |_, event, window, cx| match event {
                Some(InputEvent::Key(_)) => {
                    _ = menu.update(cx, |menu, cx| {
                        if let Some(target) = menu.child_escape_target(id, window) {
                            menu.escape_panel(target, event, window, cx);
                        }
                    });
                }
                Some(InputEvent::MouseDown(event)) if !sheet => {
                    _ = menu.update(cx, |menu, cx| {
                        if !menu.child_open(id) {
                            return;
                        }
                        menu.dismiss_child(id, &event, window, cx);
                        if menu.effective_modal() != MenubarModal::None {
                            menu.consume_outside(&event, window, cx);
                        }
                    });
                }
                _ => {}
            },
        );
        div()
            .id(("menu-layer", id))
            .absolute()
            .size_0()
            .child(div().id(self.node(id).layer_generation.get()).child(layer))
            .into_any_element()
    }

    fn dismiss_child(
        &mut self,
        id: usize,
        event: &gpui::MouseDownEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.close_child(
            id,
            ChangeReason::OutsidePress,
            Some(Self::outside_input(event, window)),
            None,
            FocusReturn::Skip,
            cx,
        );
    }

    // Only painted sheet rows and panels can stop a press. Hidden layers
    // still receive it, including when the entire root is inert or hidden.
    fn sheet_target(&self, position: Point<Pixels>) -> Option<(PanelId, Option<usize>)> {
        if !self.is_open() || !self.contains_panel(&[], position) {
            return None;
        }
        let measured = self.state.measured.borrow();
        let panel = self
            .trail
            .iter()
            .rev()
            .copied()
            .map(Child)
            .find(|key| {
                measured
                    .get(key)
                    .and_then(|panel| panel.bounds)
                    .is_some_and(|bounds| bounds.contains(&position))
            })
            .unwrap_or(Root);
        let geometry = self.state.geometry.borrow();
        let row = self.visible_items(panel).find(|id| {
            geometry
                .get(id)
                .is_some_and(|bounds| bounds.contains(&position))
        });
        Some((panel, row))
    }

    fn press_sheet(
        &mut self,
        event: &gpui::MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = if matches!(self.input_scope(cx), crate::platform::MenuScope::Covered) {
            None
        } else {
            self.sheet_target(event.position)
        };
        let dismissed = self
            .child_layers
            .iter()
            .rev()
            .copied()
            .take_while(|&id| {
                !target
                    .is_some_and(|(panel, row)| row == Some(id) || self.in_branch(panel, Child(id)))
            })
            .collect::<Vec<_>>();
        if dismissed.is_empty() {
            return;
        }
        for id in dismissed {
            self.dismiss_child(id, event, window, cx);
        }
        // A press still focuses the hit row when the modal layer prevents
        // the subsequent click. In GPUI all rows share one focus handle.
        if let Some((panel, Some(id))) = target
            && self.on_trail(panel)
            && self.panel_rows(panel).shows(id)
        {
            self.focus_opener(id);
            self.focus.focus(window, cx);
            cx.notify();
        }
        if self.effective_modal() != MenubarModal::None {
            self.consume_outside(event, window, cx);
        }
    }

    // Painted before the panels. The deepest hit runs first on bubble,
    // followed by the panel and finally this fallback for moves outside.
    pub(super) fn watch_pointer(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let hit = self.pointer.hit.clone();
        let menu = cx.weak_entity();
        gpui::canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                let moving = menu.clone();
                window.on_mouse_event(move |event: &gpui::MouseMoveEvent, phase, window, cx| {
                    if phase.capture() {
                        hit.set(false);
                    } else if !hit.get() && !window.last_input_was_touch() {
                        _ = moving.update(cx, |menu, cx| {
                            menu.move_pointer_to(None, event.position, cx)
                        });
                    }
                });
                window.on_mouse_event(move |event: &gpui::MouseExitEvent, phase, window, cx| {
                    if phase.capture() && !window.last_input_was_touch() {
                        _ = menu.update(cx, |menu, cx| {
                            menu.move_pointer_to(None, event.position, cx)
                        });
                    }
                });
            },
        )
        .absolute()
        .size_0()
    }

    pub(super) fn pointer_move(
        &mut self,
        panel: PanelId,
        row: Option<usize>,
        event: &gpui::MouseMoveEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.pointer.hit.replace(true) || window.last_input_was_touch() {
            return;
        }
        self.move_pointer_to(Some((panel, row)), event.position, cx);
        // PanelInput records this point after the row has handled it.
        if let Some(id) = row
            && !window.default_prevented()
            && (self.panel_input(panel).get().last != Some(event.position)
                || self.panel_highlight(self.rows[id].parent).is_none())
        {
            self.hover_row(id, event, window, cx);
        }
    }

    fn move_pointer_to(
        &mut self,
        target: Option<(PanelId, Option<usize>)>,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let previous = std::mem::replace(&mut self.pointer.target, target);
        if previous == target {
            return;
        }
        let panel = target.map(|(panel, _)| panel);
        if let Some((old, row)) = previous {
            if let Some(id) = row {
                self.leave_submenu_trigger(id, position);
                if self
                    .submenu_hover
                    .as_ref()
                    .is_some_and(|(row, _)| *row == id)
                {
                    self.submenu_hover = None;
                }
            }
            if panel != Some(old)
                && !self.resolved_sheet
                && self.open_panel_child(old).is_none()
                && self.clear_panel_highlight(old)
            {
                self.active = None;
                self.focused_popup = Some(old);
                cx.notify();
            }
        }
        if let Some(Child(id)) = panel
            && previous.map(|(key, _)| key) != panel
            && self
                .submenu_aim
                .as_ref()
                .is_some_and(|(trigger, _)| self.parent_panel(*trigger) == self.parent_panel(id))
        {
            self.submenu_aim = None;
            self.submenu_rest = None;
        }
    }
}
