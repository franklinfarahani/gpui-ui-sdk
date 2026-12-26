//! Native tree row bindings to the shared subtree movement model.

use super::*;
use crate::{
    drag_and_drop::{MoveKeyResult, TreeReorder},
    kernel::Subscription,
};
use gpui::{KeyDownEvent, MouseDownEvent};

pub(super) fn bind_row(
    part: &Part<TreeItemProps>,
    window: &mut Window,
    cx: &mut App,
) -> Subscription {
    let options = part.instance.context.options();
    options.reorder.as_ref().map_or_else(
        || Subscription::new(|| {}),
        |model| {
            TreeReorder::bind(
                model,
                part.props.value.clone(),
                part.handle.clone(),
                window,
                cx,
            )
        },
    )
}

pub(super) fn start_drag(
    part: &Part<TreeItemProps>,
    event: &MouseDownEvent,
    window: &mut Window,
    cx: &mut App,
) {
    let options = part.instance.context.options();
    let Some(model) = &options.reorder else {
        return;
    };
    if options.read_only
        || part.instance.row_state(&part.props).disabled
        || !part.instance.roving().contains(&part.props.value)
    {
        return;
    }
    if let Some(drag) = TreeReorder::pointerdown(model, event, &part.props.value, options.rtl) {
        part.handle.focus().focus(window, cx);
        part.instance.drag.replace(Some(drag));
        part.instance.context.notify(cx);
        cx.stop_propagation();
    }
}

pub(super) fn keydown(
    part: &Part<TreeItemProps>,
    event: &KeyDownEvent,
    window: &mut Window,
    cx: &mut App,
) -> MoveKeyResult {
    let options = part.instance.context.options();
    let Some(model) = &options.reorder else {
        return MoveKeyResult::Unhandled;
    };
    if options.read_only
        || part.instance.row_state(&part.props).disabled
        || !part.instance.roving().contains(&part.props.value)
    {
        return MoveKeyResult::Unhandled;
    }
    let result = model
        .borrow_mut()
        .keydown(event, &part.props.value, options.rtl);
    if result != MoveKeyResult::Unhandled {
        let announcement = model.borrow().announcement().map(str::to_owned);
        if let Some(announcement) = announcement {
            crate::platform::announce(
                announcement,
                crate::platform::AnnounceOptions {
                    window: Some(window.window_handle()),
                    ..Default::default()
                },
                cx,
            );
        }
        part.instance.context.notify(cx);
        result.apply(window, cx);
    }
    result
}

impl TreeApi {
    pub(super) fn cancel_keyboard_reorder_away_from(&self, target: &str) {
        if let Some(model) = &self.context.options().reorder
            && let Ok(mut model) = model.try_borrow_mut()
            && model
                .grabbed()
                .is_some_and(|key| key != target && !model.dragging(key))
        {
            model.cancel();
        }
    }

    pub(super) fn cancel_reorder(&self) {
        if let Some(drag) = self.drag.take() {
            drag.stop();
        }
        if let Some(model) = &self.context.options().reorder
            && let Ok(mut model) = model.try_borrow_mut()
        {
            model.cancel();
        }
    }
}
