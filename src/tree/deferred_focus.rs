//! Focus that follows an owner update or a virtualized row mounting.

use super::*;
use crate::kernel::ChangeSource;
use gpui::{FocusHandle, KeyDownEvent};

#[derive(Debug)]
pub(super) struct PendingFocus {
    origin: Option<FocusHandle>,
    target: FocusTarget,
}

#[derive(Debug)]
enum FocusTarget {
    Reveal {
        key: SharedString,
        reported: bool,
    },
    Child {
        branch: SharedString,
        event: KeyDownEvent,
    },
    Navigation {
        from: SharedString,
        target: SharedString,
        event: KeyDownEvent,
    },
}

impl TreeApi {
    pub(super) fn focus_or_defer(
        &self,
        key: &SharedString,
        origin: Option<FocusHandle>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if self.mounted_row(key).is_some() && self.roving().contains(key) {
            self.focus(Some(key), window, cx);
        } else {
            let reported = self.roving().contains(key);
            self.pending_focus.replace(Some(PendingFocus {
                origin,
                target: FocusTarget::Reveal {
                    key: key.clone(),
                    reported,
                },
            }));
            if reported {
                self.report_highlight(key, None, window, cx);
            }
            self.context.notify(cx);
        }
    }

    pub(super) fn wait_for_child(
        &self,
        branch: &SharedString,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.pending_focus.replace(Some(PendingFocus {
            origin: window.focused(cx),
            target: FocusTarget::Child {
                branch: branch.clone(),
                event: event.clone(),
            },
        }));
    }

    pub(super) fn cancel_child_step(&self, key: &SharedString) {
        let should_clear =
            self.pending_focus
                .borrow()
                .as_ref()
                .is_some_and(|pending| match &pending.target {
                    FocusTarget::Child { branch, .. } => branch == key,
                    FocusTarget::Navigation { from, .. } => from == key,
                    FocusTarget::Reveal { .. } => false,
                });
        if should_clear {
            self.pending_focus.take();
        }
    }

    fn mounted_row(&self, key: &SharedString) -> Option<Rc<crate::kernel::PartHandle>> {
        self.context.element("item", Some(key))
    }

    fn report_highlight(
        &self,
        target: &SharedString,
        event: Option<InputEvent>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(highlight) = &self.context.options().on_highlight {
            highlight(
                target,
                crate::lists::ListHighlightDetails {
                    index: self.roving().iter().position(|key| key == target),
                    event,
                },
                window,
                cx,
            );
        }
    }

    pub(super) fn navigate_to(
        &self,
        from: &SharedString,
        target: SharedString,
        event: KeyDownEvent,
        window: &mut Window,
        cx: &mut App,
    ) {
        let origin = window.focused(cx);
        self.report_highlight(&target, Some(InputEvent::Key(event.clone())), window, cx);
        if self.mounted_row(&target).is_none() {
            self.pending_focus.replace(Some(PendingFocus {
                origin,
                target: FocusTarget::Navigation {
                    from: from.clone(),
                    target,
                    event,
                },
            }));
            return;
        }
        self.finish_navigation(from, target, event, window, cx);
    }

    fn finish_navigation(
        &self,
        from: &SharedString,
        target: SharedString,
        event: KeyDownEvent,
        window: &mut Window,
        cx: &mut App,
    ) {
        let options = self.context.options();
        let shift = event.keystroke.modifiers.shift;
        self.focus(Some(&target), window, cx);
        let how = EventDetails {
            reason: TreeValueChangeReason::ListNavigation,
            event: Some(InputEvent::Key(event)),
            source: ChangeSource::Keyboard,
        };
        if options.mode == TreeMode::Multiple && shift {
            self.extend_selection(&self.roving(), from, &target, how, window, cx);
        } else {
            self.range.take();
            if options.activation == TreeActivation::Automatic
                && options.mode == TreeMode::Single
                && self.selectable(&target)
            {
                self.set_value(vec![target], how, window, cx);
            }
        }
    }

    pub(super) fn repair_collapsed_focus(&self, window: &mut Window, cx: &mut App) {
        let Some(row) = self
            .context
            .parts()
            .all("item")
            .into_iter()
            .find(|row| row.focus().is_focused(window))
        else {
            return;
        };
        let visible = self.roving();
        if visible.contains(row.key()) {
            return;
        }
        let options = self.context.options();
        let target = self
            .ancestors(row.key())
            .into_iter()
            .rev()
            .chain(visible.iter().cloned())
            .find(|key| {
                visible.contains(key) && (options.focusable_when_disabled || self.selectable(key))
            });
        if let Some(key) = target {
            self.focus(Some(&key), window, cx);
            self.report_highlight(&key, None, window, cx);
        }
    }

    pub(super) fn finish_pending_focus(&self, window: &mut Window, cx: &mut App) {
        let Some(mut pending) = self.pending_focus.take() else {
            return;
        };
        let options = self.context.options();
        if options.disabled || pending.origin != window.focused(cx) {
            return;
        }
        let visible = self.roving();
        match &mut pending.target {
            FocusTarget::Reveal { key, reported } => {
                if !self.collection().has(key) {
                    return;
                }
                if visible.contains(key) {
                    if self.mounted_row(key).is_some() {
                        self.focus(Some(key), window, cx);
                        return;
                    }
                    if !*reported {
                        *reported = true;
                        self.report_highlight(key, None, window, cx);
                    }
                }
            }
            FocusTarget::Child { branch, event } => {
                let tree = self.collection();
                if !tree.is_branch(branch) || !visible.contains(branch) {
                    return;
                }
                if self.is_expanded(branch)
                    && !matches!(
                        self.loads.borrow().get(branch),
                        Some(ChildLoad::Loading { .. })
                    )
                    && let Some(child) = tree
                        .children(Some(branch))
                        .into_iter()
                        .find(|key| options.focusable_when_disabled || self.selectable(key))
                {
                    self.navigate_to(branch, child, event.clone(), window, cx);
                    return;
                }
            }
            FocusTarget::Navigation { target, .. } if !visible.contains(target) => return,
            FocusTarget::Navigation {
                from,
                target,
                event,
            } if self.mounted_row(target).is_some() => {
                self.finish_navigation(from, target.clone(), event.clone(), window, cx);
                return;
            }
            _ => {}
        }
        self.pending_focus.replace(Some(pending));
    }
}
