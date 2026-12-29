use super::{fulfill_move, navigation_key};
use crate::{
    kernel::{PartHandle, in_document_order},
    navigation::{Orientation, RovingNavigation},
};
use gpui::{App, FocusHandle, KeyDownEvent, SharedString, Subscription, Window};
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

/// The part key and latest props seen by a roving group.
#[derive(Clone, Debug)]
pub struct RovingFocusItem<P> {
    /// Key of the item.
    pub key: SharedString,
    /// Latest item properties.
    pub props: Rc<P>,
    /// Bound native part.
    pub el: Rc<PartHandle>,
}

/// Data provided to a custom movement handler.
#[derive(Debug)]
pub struct RovingFocusMoveContext<P> {
    /// Item where the key was pressed.
    pub from: RovingFocusItem<P>,
    /// Focusable items in traversal order.
    pub items: Vec<RovingFocusItem<P>>,
    /// Whether horizontal reading order is right to left.
    pub rtl: bool,
}

/// Arrow orientation for single-axis groups.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RovingOrientation {
    /// Left and Right.
    #[doc(alias = "horizontal")]
    Horizontal,
    /// Up and Down.
    #[default]
    #[doc(alias = "vertical")]
    Vertical,
}

/// Accessors for a primitive's roving stop field.
#[derive(Clone)]
pub struct RovingFocusKey {
    /// Reads the currently stored stop.
    pub get: Rc<dyn Fn() -> Option<SharedString>>,
    /// Stores the next stop.
    pub set: Rc<dyn Fn(Option<SharedString>)>,
}

impl std::fmt::Debug for RovingFocusKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RovingFocusKey").finish_non_exhaustive()
    }
}

type ItemRule<P> = Rc<dyn Fn(&RovingFocusItem<P>) -> bool>;
type MoveRule<P> = Rc<dyn Fn(&KeyDownEvent, RovingFocusMoveContext<P>) -> Option<SharedString>>;

/// Settings for moving a native roving tab stop.
pub struct RovingFocusOptions<P> {
    /// Name of the slot containing the items.
    pub slot: &'static str,
    /// Reads and writes the active field of the primitive's store.
    pub key: RovingFocusKey,
    /// Arrow keys supported by the group, including both axes.
    pub orientation: Option<Rc<dyn Fn() -> Orientation>>,
    /// Whether moves wrap at either end.
    pub r#loop: Option<Rc<dyn Fn() -> bool>>,
    /// Whether a focused item keeps the stop once focus leaves.
    pub remember: bool,
    /// Whether an item is disabled. Disabled items may still take focus.
    pub disabled: Option<ItemRule<P>>,
    /// Whether an item can take focus.
    pub focusable: Option<ItemRule<P>>,
    /// Whether an eligible item should take the stop when focus is outside.
    pub preferred: Option<ItemRule<P>>,
    /// Selects the initial tab stop before the items bind.
    pub claims: Option<ItemRule<P>>,
    /// Custom movement in response to a native key press.
    pub r#move: Option<MoveRule<P>>,
    /// Reveals a requested item when it cannot yet take focus.
    pub reveal: Option<Rc<dyn Fn(SharedString)>>,
    /// Runs once after joined or removed items have been processed.
    #[doc(alias = "onItemsChange")]
    pub on_items_change: Option<Rc<dyn Fn()>>,
}

impl<P> std::fmt::Debug for RovingFocusOptions<P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RovingFocusOptions")
            .field("slot", &self.slot)
            .field("remember", &self.remember)
            .finish_non_exhaustive()
    }
}

impl<P> RovingFocusOptions<P> {
    /// Creates vertical, bounded navigation that remembers the last stop.
    #[must_use]
    pub fn new(slot: &'static str, key: RovingFocusKey) -> Self {
        Self {
            slot,
            key,
            orientation: None,
            r#loop: None,
            remember: true,
            disabled: None,
            focusable: None,
            preferred: None,
            claims: None,
            r#move: None,
            reveal: None,
            on_items_change: None,
        }
    }
}

#[derive(Debug)]
struct ForeignPart {
    el: Rc<PartHandle>,
    key: SharedString,
    props: Rc<dyn std::any::Any>,
}

#[derive(Debug, Default)]
struct Membership {
    parts: Vec<Rc<PartHandle>>,
    foreign: Vec<ForeignPart>,
    claimed: Option<SharedString>,
    remembered: Option<SharedString>,
    holder: Option<SharedString>,
    pending: Option<PendingRovingMove>,
    rebind: Option<(SharedString, FocusHandle)>,
    keys: Option<Subscription>,
    blur: Option<Subscription>,
    items_changed: bool,
    queued: bool,
}

#[derive(Clone, Debug)]
struct PendingRovingMove {
    key: SharedString,
    origin: Option<FocusHandle>,
    late: bool,
}

/// The shared focus state of a roving group.
#[derive(Debug)]
pub struct RovingFocus<P> {
    options: Rc<RovingFocusOptions<P>>,
    members: Rc<RefCell<Membership>>,
}

struct WeakRoving<P> {
    options: Weak<RovingFocusOptions<P>>,
    members: Weak<RefCell<Membership>>,
}

impl<P> WeakRoving<P> {
    fn upgrade(&self) -> Option<RovingFocus<P>> {
        Some(RovingFocus {
            options: self.options.upgrade()?,
            members: self.members.upgrade()?,
        })
    }
}

impl<P> Clone for RovingFocus<P> {
    fn clone(&self) -> Self {
        Self {
            options: self.options.clone(),
            members: self.members.clone(),
        }
    }
}

/// Creates a group with one tab stop and arrow keys between its parts.
#[must_use]
#[doc(alias = "createRovingFocus")]
pub fn create_roving_focus<P: 'static>(options: RovingFocusOptions<P>) -> RovingFocus<P> {
    RovingFocus {
        options: Rc::new(options),
        members: Rc::default(),
    }
}

/// Result of a handled roving key press.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RovingFocusMove {
    /// Destination key.
    pub key: SharedString,
    /// Starting key.
    pub from: SharedString,
    /// Whether Shift was held.
    pub shift: bool,
}

impl<P: 'static> RovingFocus<P> {
    fn weak(&self) -> WeakRoving<P> {
        WeakRoving {
            options: Rc::downgrade(&self.options),
            members: Rc::downgrade(&self.members),
        }
    }

    fn item(&self, el: Rc<PartHandle>) -> Option<RovingFocusItem<P>> {
        let members = self.members.borrow();
        let (key, props) = if let Some(part) = members
            .foreign
            .iter()
            .find(|part| Rc::ptr_eq(&part.el, &el))
        {
            (part.key.clone(), part.props.clone().downcast::<P>().ok()?)
        } else {
            (el.key().clone(), el.props()?)
        };
        Some(RovingFocusItem { key, props, el })
    }

    fn rules(&self, item: &RovingFocusItem<P>) -> (bool, bool) {
        (
            self.options
                .disabled
                .as_ref()
                .is_some_and(|rule| rule(item)),
            self.options
                .focusable
                .as_ref()
                .is_none_or(|rule| rule(item)),
        )
    }

    /// Focusable items in native part traversal order.
    #[must_use]
    pub fn items(&self) -> Vec<RovingFocusItem<P>> {
        self.registered_items()
            .filter(|item| self.rules(item).1)
            .collect()
    }

    fn registered_items(&self) -> impl Iterator<Item = RovingFocusItem<P>> + '_ {
        let (mut parts, mixed_registries) = {
            let membership = self.members.borrow();
            (membership.parts.clone(), !membership.foreign.is_empty())
        };
        if mixed_registries {
            parts.sort_by_key(|part| {
                let (draw, order) = part.traversal();
                (std::cmp::Reverse(draw), order)
            });
        } else {
            in_document_order(&mut parts);
        }
        parts.into_iter().filter_map(|el| self.item(el))
    }

    fn choose_stop(
        &self,
        items: &[RovingFocusItem<P>],
        preferred: impl Fn(&RovingFocusItem<P>) -> bool,
    ) -> Option<SharedString> {
        let held = {
            let members = self.members.borrow();
            if let Some(pending) = members.pending.as_ref().filter(|pending| !pending.late) {
                return Some(pending.key.clone());
            }
            if self.options.remember {
                &members.remembered
            } else {
                &members.holder
            }
            .clone()
        };
        let chosen = held
            .as_ref()
            .and_then(|key| items.iter().find(|item| &item.key == key))
            .or_else(|| {
                items
                    .iter()
                    .find(|item| !self.rules(item).0 && preferred(item))
                    .or_else(|| items.iter().find(|item| !self.rules(item).0))
                    .or_else(|| items.first())
            })?;
        Some(chosen.key.clone())
    }

    /// Where the stop would go with the supplied preference rule.
    #[must_use]
    #[doc(alias = "stopFor")]
    pub fn stop_for(
        &self,
        preferred: impl Fn(&RovingFocusItem<P>) -> bool,
    ) -> Option<SharedString> {
        let mut items: Vec<_> = self.registered_items().collect();
        if !items.iter().any(&preferred) {
            return None;
        }
        items.retain(|item| self.rules(item).1);
        // A pending move reserves the stored stop, but bound items cannot
        // predict a destination that has yet to become focusable.
        self.choose_stop(&items, preferred)
            .filter(|key| items.iter().any(|item| &item.key == key))
    }

    fn set_stop(&self, stop: Option<SharedString>) {
        if (self.options.key.get)() != stop {
            (self.options.key.set)(stop);
        }
    }

    /// Reconciles the tab stop with the currently bound, focusable items.
    pub fn check(&self) {
        let items = self.items();
        let stop = self.choose_stop(&items, |item| {
            self.options
                .preferred
                .as_ref()
                .is_some_and(|rule| rule(item))
        });
        self.set_stop(stop);
    }

    /// Stores the item as the remembered stop.
    pub fn remember(&self, key: SharedString) {
        if self.options.remember {
            self.members.borrow_mut().remembered = Some(key.clone());
            self.set_stop(Some(key));
        }
    }

    /// Returns zero for the only item that holds the tab stop.
    #[must_use]
    #[doc(alias = "tabIndex")]
    pub fn tab_index(&self, item: &RovingFocusItem<P>) -> i32 {
        if let Some(stop) = (self.options.key.get)() {
            return if stop == item.key { 0 } else { -1 };
        }
        let eligible = self
            .options
            .claims
            .as_ref()
            .map_or_else(|| self.rules(item) == (false, true), |rule| rule(item));
        let mut members = self.members.borrow_mut();
        if members.claimed.is_none() && eligible {
            members.claimed = Some(item.key.clone());
        }
        if members.claimed.as_ref() == Some(&item.key) {
            0
        } else {
            -1
        }
    }

    fn queue(&self, window: &Window) {
        if self.members.borrow().queued {
            return;
        }
        self.members.borrow_mut().queued = true;
        let group = self.weak();
        window.on_next_frame(move |window, cx| {
            let Some(group) = group.upgrade() else { return };
            group.members.borrow_mut().queued = false;
            group.finish(window, cx);
            if let Some(pending) = group.members.borrow_mut().pending.as_mut() {
                pending.late = true;
            }
            group.check();
            let changed = std::mem::take(&mut group.members.borrow_mut().items_changed);
            if changed && let Some(listener) = &group.options.on_items_change {
                listener();
            }
        });
    }

    /// Joins a part until its binding is dropped. Props are read on demand.
    pub fn bind(&self, el: Rc<PartHandle>, window: &mut Window, cx: &mut App) -> Subscription {
        self.bind_part(el, None, window, cx)
    }

    pub(crate) fn bind_as(
        &self,
        el: Rc<PartHandle>,
        key: SharedString,
        props: Rc<P>,
        window: &mut Window,
        cx: &mut App,
    ) -> Subscription {
        self.bind_part(el, Some((key, props)), window, cx)
    }

    fn bind_part(
        &self,
        el: Rc<PartHandle>,
        foreign: Option<(SharedString, Rc<P>)>,
        window: &mut Window,
        cx: &mut App,
    ) -> Subscription {
        let key = foreign
            .as_ref()
            .map_or_else(|| el.key().clone(), |(key, _)| key.clone());
        {
            let mut members = self.members.borrow_mut();
            members.parts.push(el.clone());
            if let Some((key, props)) = foreign {
                members.foreign.push(ForeignPart {
                    el: el.clone(),
                    key,
                    props,
                });
            }
            members.items_changed = true;
        }
        self.queue(window);
        let focused = self.weak();
        let focus_key = key.clone();
        let on_focus = window.on_focus_in(el.focus(), cx, move |_, _| {
            let Some(focused) = focused.upgrade() else {
                return;
            };
            focused.members.borrow_mut().holder = Some(focus_key.clone());
            focused.remember(focus_key.clone());
        });
        let blurred = self.weak();
        let blur_key = key.clone();
        let on_blur = window.on_focus_out(el.focus(), cx, move |_, window, _| {
            let Some(blurred) = blurred.upgrade() else {
                return;
            };
            if blurred.members.borrow().holder.as_ref() == Some(&blur_key) {
                blurred.members.borrow_mut().holder = None;
                if !blurred.options.remember {
                    blurred.queue(window);
                }
            }
        });
        let changed = self.weak();
        let async_window = window.to_async(cx);
        let on_props = el.on_props(move || {
            let Some(changed) = changed.upgrade() else {
                return;
            };
            if changed.members.borrow().pending.is_some() {
                let changed = changed.weak();
                async_window
                    .spawn(async move |window| {
                        window.on_next_frame(move |window, cx| {
                            if let Some(changed) = changed.upgrade() {
                                changed.finish(window, cx);
                                changed.check();
                            }
                        });
                    })
                    .detach();
            } else {
                changed.check();
            }
        });
        let weak = Rc::downgrade(&self.members);
        let options = Rc::downgrade(&self.options);
        let async_window = window.to_async(cx);
        Subscription::new(move || {
            drop((on_focus, on_blur, on_props));
            if let Some(members) = weak.upgrade() {
                {
                    let mut state = members.borrow_mut();
                    state.parts.retain(|part| !Rc::ptr_eq(part, &el));
                    state.foreign.retain(|part| !Rc::ptr_eq(&part.el, &el));
                    state.items_changed = true;
                    if state.holder.as_ref() == Some(&key) {
                        state.holder = None;
                        if state.pending.as_ref().is_none_or(|pending| pending.late) {
                            state.rebind = Some((key, el.focus().clone()));
                        }
                    }
                }
                async_window
                    .spawn(async move |window| {
                        if let (Some(options), Some(members)) = (options.upgrade(), weak.upgrade())
                        {
                            let group = Self { options, members };
                            let _ = window.update(|window, _| group.queue(window));
                        }
                    })
                    .detach();
            }
        })
    }

    fn clear_pending(&self) {
        let mut members = self.members.borrow_mut();
        members.pending = None;
        members.rebind = None;
        members.keys = None;
        members.blur = None;
    }

    fn focus_rendered(&self, key: &SharedString, window: &mut Window, cx: &mut App) -> bool {
        let Some(item) = self
            .items()
            .into_iter()
            .find(|item| &item.key == key && item.el.focus().is_rendered(window))
        else {
            return false;
        };
        self.clear_pending();
        self.members.borrow_mut().holder = Some(item.key.clone());
        self.remember(item.key.clone());
        self.set_stop(Some(item.key));
        item.el.focus().focus(window, cx);
        true
    }

    fn finish(&self, window: &mut Window, cx: &mut App) {
        let rebind = self.members.borrow_mut().rebind.take();
        if let Some((key, origin)) = rebind
            // GPUI keeps the focused handle when its element leaves the
            // tree. An explicit blur clears it, even before on_focus_out.
            && origin.is_focused(window)
            && (self.options.key.get)().as_ref() == Some(&key)
            && let Some(item) = self.items().into_iter().find(|item| {
                (item.key == key || item.el.focus() == &origin)
                    && item.el.focus().is_rendered(window)
            })
        {
            let focus = item.el.focus();
            // A restored stop wins over the late destination. If the stop
            // did not return, the original move can still finish below.
            self.clear_pending();
            self.members.borrow_mut().holder = Some(item.key.clone());
            self.remember(item.key);
            focus.focus(window, cx);
        }

        let Some(pending) = self.members.borrow().pending.clone() else {
            return;
        };
        if !fulfill_move(pending.origin.as_ref(), window, cx) {
            self.clear_pending();
            // Focus change notifications can follow this frame's check.
            if let Some(active) = self
                .items()
                .into_iter()
                .find(|item| item.el.focus().is_focused(window))
            {
                self.members.borrow_mut().holder = Some(active.key.clone());
                self.remember(active.key);
            }
            return;
        }
        self.focus_rendered(&pending.key, window, cx);
    }

    fn wait(&self, window: &mut Window, cx: &mut App) {
        let window_id = window.window_handle();
        let weak = Rc::downgrade(&self.members);
        let options = Rc::downgrade(&self.options);
        let keys = cx.intercept_keystrokes(move |_, window, _| {
            if window.window_handle() == window_id
                && let (Some(members), Some(options)) = (weak.upgrade(), options.upgrade())
            {
                let group = Self { options, members };
                group.clear_pending();
                group.check();
                // A key in this group can start a new move in its regular handler.
            }
        });
        let origin = self
            .members
            .borrow()
            .pending
            .as_ref()
            .and_then(|pending| pending.origin.clone());
        let blur = origin.as_ref().map(|origin| {
            let weak = Rc::downgrade(&self.members);
            let options = Rc::downgrade(&self.options);
            window.on_focus_out(origin, cx, move |_, window, cx| {
                if let (Some(members), Some(options)) = (weak.upgrade(), options.upgrade()) {
                    let group = Self { options, members };
                    window.defer(cx, move |window, cx| {
                        group.finish(window, cx);
                        group.check();
                    });
                }
            })
        });
        let mut members = self.members.borrow_mut();
        members.keys = Some(keys);
        members.blur = blur;
    }

    /// Focuses the requested key, the current stop or the first item.
    pub fn focus(&self, key: Option<SharedString>, window: &mut Window, cx: &mut App) {
        self.clear_pending();
        self.check();
        let allow_reveal = key.is_some();
        let key = key
            .or_else(|| (self.options.key.get)())
            .or_else(|| self.items().first().map(|item| item.key.clone()));
        let Some(key) = key else { return };
        if self.focus_rendered(&key, window, cx) || !allow_reveal {
            return;
        }
        self.members.borrow_mut().pending = Some(PendingRovingMove {
            key: key.clone(),
            origin: window.focused(cx),
            late: false,
        });
        self.set_stop(Some(key.clone()));
        if let Some(reveal) = &self.options.reveal {
            reveal(key);
        }
        self.finish(window, cx);
        if self.members.borrow().pending.is_some() {
            self.wait(window, cx);
            self.queue(window);
        }
    }

    /// Cancels delayed focus when the group or a surrounding view receives a press.
    pub fn pointer_down(&self) {
        self.clear_pending();
        self.check();
    }

    /// Handles an item key press and reports movement for range selection.
    pub fn keydown(
        &self,
        event: &KeyDownEvent,
        el: &FocusHandle,
        rtl: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<RovingFocusMove> {
        let modifiers = event.keystroke.modifiers;
        if window.default_prevented() || modifiers.alt {
            return None;
        }
        let mut items = self.items();
        let index = items.iter().position(|item| item.el.focus() == el)?;
        let from_key = items[index].key.clone();
        let destination = if let Some(move_to) = &self.options.r#move {
            let from = RovingFocusItem {
                key: from_key.clone(),
                props: items[index].props.clone(),
                el: items[index].el.clone(),
            };
            move_to(
                event,
                RovingFocusMoveContext {
                    from,
                    items: std::mem::take(&mut items),
                    rtl,
                },
            )?
        } else {
            if modifiers.control || modifiers.platform {
                return None;
            }
            let navigation = RovingNavigation {
                orientation: self
                    .options
                    .orientation
                    .as_ref()
                    .map_or(Orientation::Vertical, |orientation| orientation()),
                wrap: self.options.r#loop.as_ref().is_some_and(|wrap| wrap()),
                rtl,
            };
            let destination = navigation.destination(
                items.len(),
                index,
                navigation_key(&event.keystroke.key)?,
            )?;
            items[destination].key.clone()
        };
        window.prevent_default();
        self.clear_pending();
        self.check();
        if destination != from_key {
            self.focus(Some(destination.clone()), window, cx);
        }
        Some(RovingFocusMove {
            key: destination,
            from: from_key,
            shift: modifiers.shift,
        })
    }
}

/// Settings from a member primitive that joins another primitive's roving scope.
#[derive(Clone, Default)]
pub struct RovingMember {
    /// Whether the member cannot be activated.
    pub disabled: Option<Rc<dyn Fn() -> bool>>,
    /// Whether the member can take focus.
    pub focusable: Option<Rc<dyn Fn() -> bool>>,
    /// Whether the member is preferred as the group's stop.
    pub preferred: Option<Rc<dyn Fn() -> bool>>,
}

impl std::fmt::Debug for RovingMember {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RovingMember").finish_non_exhaustive()
    }
}

type Follow = Rc<dyn Fn(SharedString, Rc<dyn Fn()>) -> Subscription>;

/// Access to a shared roving group for a member from another primitive.
pub struct RovingScope {
    /// Group that owns the stop.
    pub group: RovingFocus<RovingMember>,
    /// Direction of the group.
    pub orientation: Rc<dyn Fn() -> RovingOrientation>,
    /// Whether the whole group is disabled.
    pub disabled: Rc<dyn Fn() -> bool>,
    /// Subscribes a member to relevant group changes.
    pub follow: Follow,
}

impl std::fmt::Debug for RovingScope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RovingScope")
            .field("group", &self.group)
            .finish_non_exhaustive()
    }
}

impl RovingScope {
    /// Joins a member's native part.
    pub fn bind(&self, el: Rc<PartHandle>, window: &mut Window, cx: &mut App) -> Subscription {
        self.group.bind(el, window, cx)
    }

    /// Whether the member receives the tab stop.
    #[must_use]
    pub fn claim(&self, item: &RovingFocusItem<RovingMember>) -> bool {
        self.group.tab_index(item) == 0
    }

    /// Queues a check after a member's settings change.
    #[doc(alias = "queueCheck")]
    pub fn queue_check(&self, window: &Window) {
        self.group.queue(window);
    }

    /// Routes the member's key event to the group.
    pub fn keydown(
        &self,
        event: &KeyDownEvent,
        el: &FocusHandle,
        rtl: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.group.keydown(event, el, rtl, window, cx);
    }

    /// Current tab stop, if resolved.
    #[must_use]
    pub fn stop(&self) -> Option<SharedString> {
        (self.group.options.key.get)()
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "focus")))]
mod tests {
    use super::*;
    use crate::kernel::{Parts, commit};
    use gpui::{
        Context, InteractiveElement, IntoElement, ParentElement, Render, TestAppContext, div,
    };

    struct ExampleRoving {
        parts: Parts,
        group: RovingFocus<(bool, bool)>,
        bindings: Vec<Subscription>,
        items: Vec<Rc<PartHandle>>,
        other: FocusHandle,
        reveal: Rc<RefCell<Vec<SharedString>>>,
        rtl: bool,
        last_move: Option<RovingFocusMove>,
    }

    impl ExampleRoving {
        fn new(cx: &mut Context<Self>) -> Self {
            Self::with_options(cx, |_| {})
        }

        fn with_options(
            cx: &mut Context<Self>,
            configure: impl FnOnce(&mut RovingFocusOptions<(bool, bool)>),
        ) -> Self {
            let key = Rc::new(RefCell::new(None));
            let mut options = RovingFocusOptions::<(bool, bool)>::new(
                "item",
                RovingFocusKey {
                    get: Rc::new({
                        let key = key.clone();
                        move || key.borrow().clone()
                    }),
                    set: Rc::new(move |next| {
                        key.replace(next);
                    }),
                },
            );
            options.disabled = Some(Rc::new(|item| item.props.0));
            options.preferred = Some(Rc::new(|item| item.props.1));
            let reveal = Rc::new(RefCell::new(Vec::new()));
            let revealed = reveal.clone();
            options.reveal = Some(Rc::new(move |key| revealed.borrow_mut().push(key)));
            configure(&mut options);
            Self {
                parts: Parts::default(),
                group: create_roving_focus(options),
                items: Vec::new(),
                bindings: Vec::new(),
                other: cx.focus_handle(),
                reveal,
                rtl: false,
                last_move: None,
            }
        }

        fn replace_second(
            &mut self,
            key: &str,
            window: &mut Window,
            cx: &mut Context<Self>,
        ) -> Rc<PartHandle> {
            self.items.remove(1);
            drop(self.bindings.remove(1));
            self.parts = Parts::default();
            self.add(key, window, cx)
        }

        fn stops(&self) -> Vec<SharedString> {
            self.group
                .items()
                .into_iter()
                .filter(|item| self.group.tab_index(item) == 0)
                .map(|item| item.key)
                .collect()
        }

        fn add(
            &mut self,
            key: &str,
            window: &mut Window,
            cx: &mut Context<Self>,
        ) -> Rc<PartHandle> {
            let part = self.parts.ensure("item", &key.to_owned().into(), cx);
            commit(&part, Rc::new((false, false)));
            self.bindings
                .push(self.group.bind(part.clone(), window, cx));
            self.items.push(part.clone());
            cx.notify();
            part
        }
    }

    impl Render for ExampleRoving {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            if self.items.is_empty() {
                for (key, props) in [
                    ("one", (true, false)),
                    ("two", (false, false)),
                    ("three", (false, true)),
                ] {
                    let part = self.parts.ensure("item", &key.into(), cx);
                    commit(&part, Rc::new(props));
                    self.bindings
                        .push(self.group.bind(part.clone(), window, cx));
                    self.items.push(part);
                }
            }
            div()
                .child(div().track_focus(&self.other))
                .children(self.items.iter().map(|part| {
                    let focus = part.focus().clone();
                    div().track_focus(&focus).on_key_down(cx.listener(
                        move |view, event, window, cx| {
                            view.last_move =
                                view.group.keydown(event, &focus, view.rtl, window, cx);
                        },
                    ))
                }))
        }
    }

    #[gpui::test]
    fn before_binding_only_the_first_eligible_or_selected_item_claims_the_stop(
        cx: &mut TestAppContext,
    ) {
        for selected in [false, true] {
            let (view, cx) = cx.add_window_view(|_, cx| {
                let view = ExampleRoving::with_options(cx, |options| {
                    if selected {
                        options.claims = Some(Rc::new(|item| item.props.1));
                    }
                });
                let indices = ["a", "b", "c"].map(|key| {
                    view.group.tab_index(&RovingFocusItem {
                        key: key.into(),
                        props: Rc::new((!selected && key == "a", selected && key == "c")),
                        el: view.parts.ensure("item", &key.into(), cx),
                    })
                });
                assert_eq!(indices, if selected { [-1, -1, 0] } else { [-1, 0, -1] });
                view
            });
            crate::testing::settle(cx);
            cx.update(|_, cx| assert_eq!(view.read(cx).stops(), ["three"]));
        }
    }

    #[gpui::test]
    fn roving_group_prefers_an_enabled_item_and_can_focus_a_disabled_item(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| ExampleRoving::new(cx));
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            let group = view.read(cx).group.clone();
            group.check();
            let items = group.items();
            assert_eq!(group.tab_index(&items[2]), 0);
            assert_eq!(group.tab_index(&items[0]), -1);
            group.focus(Some("one".into()), window, cx);
            assert!(items[0].el.focus().is_focused(window));
            assert_eq!(group.tab_index(&items[0]), 0);
            commit(&items[2].el, Rc::new((true, true)));
            group.check();
            assert_eq!(group.tab_index(&items[0]), 0);
        });
    }

    #[gpui::test]
    fn a_reused_focus_handle_tracks_its_new_key_unless_a_move_is_pending(cx: &mut TestAppContext) {
        for pending in [false, true] {
            let (view, cx) = cx.add_window_view(|_, cx| ExampleRoving::new(cx));
            cx.update(|window, cx| {
                window.draw(cx).clear(cx);
                view.read(cx)
                    .group
                    .clone()
                    .focus(Some("two".into()), window, cx);
            });
            cx.update(|window, cx| {
                view.update(cx, |view, cx| {
                    if pending {
                        view.group.focus(Some("late".into()), window, cx);
                    }
                    drop(view.bindings.remove(1));
                    let guard = view.group.bind_as(
                        view.items[1].clone(),
                        "new".into(),
                        Rc::new((false, false)),
                        window,
                        cx,
                    );
                    view.bindings.insert(1, guard);
                    if pending {
                        view.add("late", window, cx);
                    }
                });
                window.draw(cx).clear(cx);
                window.simulate_next_frame(cx);
                let view = view.read(cx);
                let expected = if pending { "late" } else { "new" };
                assert_eq!((view.group.options.key.get)().as_deref(), Some(expected));
                let items = view.group.items();
                assert_eq!(
                    items
                        .iter()
                        .filter(|item| view.group.tab_index(item) == 0)
                        .count(),
                    1
                );
                let target = items.iter().find(|item| item.key == expected).unwrap();
                assert!(target.el.focus().is_focused(window));
            });
        }
    }

    #[gpui::test]
    fn remembered_stop_survives_reconciliation_while_focus_is_elsewhere(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| ExampleRoving::new(cx));
        crate::testing::settle(cx);
        cx.update(|window, cx| {
            let group = view.read(cx).group.clone();
            group.focus(Some("one".into()), window, cx);
            group.remember("three".into());
            group.check();
            let items = group.items();
            assert!(items[0].el.focus().is_focused(window));
            assert_eq!(
                items
                    .iter()
                    .filter(|item| group.tab_index(item) == 0)
                    .map(|item| item.key.as_ref())
                    .collect::<Vec<_>>(),
                ["three"]
            );
        });
    }

    #[gpui::test]
    fn roving_rtl_dispatch_respects_horizontal_and_both_orientations(cx: &mut TestAppContext) {
        let horizontal = [("left", "two"), ("down", "two"), ("right", "one")];
        let both = [
            ("down", "two"),
            ("left", "three"),
            ("up", "two"),
            ("right", "one"),
            ("end", "three"),
            ("home", "one"),
        ];
        for (orientation, steps) in [
            (Orientation::Horizontal, horizontal.as_slice()),
            (Orientation::Both, both.as_slice()),
        ] {
            let (view, cx) = cx.add_window_view(|_, cx| {
                let mut view = ExampleRoving::with_options(cx, |options| {
                    options.orientation = Some(Rc::new(move || orientation));
                });
                view.rtl = true;
                view
            });
            crate::testing::settle(cx);
            cx.update(|window, cx| {
                view.read(cx)
                    .group
                    .clone()
                    .focus(Some("one".into()), window, cx);
            });
            for &(keys, expected) in steps {
                cx.simulate_keystrokes(keys);
                cx.update(|window, cx| {
                    let group = &view.read(cx).group;
                    let items = group.items();
                    let target = items.iter().find(|item| item.key == expected).unwrap();
                    assert!(target.el.focus().is_focused(window), "{keys}");
                    assert_eq!(group.tab_index(target), 0);
                    assert_eq!(
                        items
                            .iter()
                            .filter(|item| group.tab_index(item) == 0)
                            .count(),
                        1
                    );
                });
            }
        }
    }

    #[gpui::test]
    fn roving_skips_non_focusable_members_and_batches_membership_changes(cx: &mut TestAppContext) {
        let changes = Rc::new(std::cell::Cell::new(0));
        let (view, cx) = cx.add_window_view(|_, cx| {
            ExampleRoving::with_options(cx, |options| {
                options.focusable = Some(Rc::new(|item| item.key != "two"));
                options.on_items_change = Some(Rc::new({
                    let changes = changes.clone();
                    move || changes.set(changes.get() + 1)
                }));
            })
        });
        crate::testing::settle(cx);
        assert_eq!(changes.get(), 1);
        cx.update(|_, cx| {
            let group = &view.read(cx).group;
            assert_eq!(
                group.stop_for(|item| item.key == "two"),
                Some("three".into())
            );
            assert_eq!(group.stop_for(|item| item.key == "missing"), None);
        });
        cx.update(|window, cx| {
            view.read(cx)
                .group
                .clone()
                .focus(Some("one".into()), window, cx);
        });
        cx.simulate_keystrokes("shift-down");
        cx.update(|window, cx| {
            let view = view.read(cx);
            assert!(view.items[2].focus().is_focused(window));
            let moved = view.last_move.as_ref().unwrap();
            assert_eq!(moved.from.as_ref(), "one");
            assert_eq!(moved.key.as_ref(), "three");
            assert!(moved.shift);
        });
        assert_eq!(changes.get(), 1);
        cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.replace_second("new", window, cx);
            });
        });
        crate::testing::settle(cx);
        assert_eq!(changes.get(), 2);
    }

    #[gpui::test]
    fn roving_custom_move_reveals_a_mounted_item_until_it_can_focus(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            ExampleRoving::with_options(cx, |options| {
                options.focusable = Some(Rc::new(|item| item.key != "late" || item.props.1));
                options.r#move = Some(Rc::new(|event, context| {
                    assert!(!context.rtl);
                    match (event.keystroke.key.as_str(), context.from.key.as_ref()) {
                        ("down", "one") => {
                            assert_eq!(context.items.len(), 3);
                            Some("three".into())
                        }
                        ("pagedown", "three") => Some("late".into()),
                        _ => None,
                    }
                }));
            })
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.add("late", window, cx);
                view.group.focus(Some("one".into()), window, cx);
            });
        });
        crate::testing::settle(cx);
        cx.simulate_keystrokes("down pagedown");
        cx.update(|window, cx| {
            let view = view.read(cx);
            assert!(view.items[2].focus().is_focused(window));
            assert_eq!(view.reveal.borrow().as_slice(), ["late"]);
            commit(&view.items[3], Rc::new((false, true)));
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| {
            let view = view.read(cx);
            assert!(view.items[3].focus().is_focused(window));
            let items = view.group.items();
            assert_eq!(
                items
                    .iter()
                    .filter(|item| view.group.tab_index(item) == 0)
                    .count(),
                1
            );
            assert_eq!(view.group.tab_index(&items[3]), 0);
        });
    }

    #[gpui::test]
    fn moving_to_a_rendered_roving_item_does_not_reveal_it(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| ExampleRoving::new(cx));
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            view.read(cx)
                .group
                .clone()
                .focus(Some("two".into()), window, cx);
        });
        cx.simulate_keystrokes("down");
        cx.update(|window, cx| {
            let view = view.read(cx);
            assert!(view.items[2].focus().is_focused(window));
            assert_eq!((view.group.options.key.get)().as_deref(), Some("three"));
            assert!(view.reveal.borrow().is_empty());
        });
    }

    #[gpui::test]
    fn a_roving_page_change_transfers_focus_and_the_only_stop_in_both_directions(
        cx: &mut TestAppContext,
    ) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            ExampleRoving::with_options(cx, |options| {
                options.r#move = Some(Rc::new(|event, context| {
                    match (event.keystroke.key.as_str(), context.from.key.as_ref()) {
                        ("pagedown", "two") => Some("four".into()),
                        ("pageup", "four") => Some("two".into()),
                        _ => None,
                    }
                }));
            })
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.group.focus(Some("two".into()), window, cx)
            })
        });
        for (key, page, index) in [
            ("pagedown", &["four", "five"][..], 0),
            ("pageup", &["one", "two", "three"][..], 1),
        ] {
            cx.simulate_keystrokes(key);
            cx.update(|window, cx| {
                view.update(cx, |view, cx| {
                    assert_eq!(view.reveal.borrow().last().unwrap().as_ref(), page[index]);
                    view.bindings.clear();
                    view.items.clear();
                    view.parts = Parts::default();
                    for key in page {
                        view.add(key, window, cx);
                    }
                });
            });
            crate::testing::settle(cx);
            cx.update(|window, cx| {
                let view = view.read(cx);
                assert!(view.items[index].focus().is_focused(window), "{key}");
                assert_eq!(view.stops(), [page[index]]);
            });
        }
    }

    #[gpui::test]
    fn blurring_before_a_page_unmounts_cancels_the_move_to_a_late_item(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| ExampleRoving::new(cx));
        crate::testing::settle(cx);
        cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.group.focus(Some("two".into()), window, cx);
                view.group.focus(Some("late".into()), window, cx);
                window.blur(cx);
                view.replace_second("late", window, cx);
            });
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| assert!(window.focused(cx).is_none()));
    }

    #[gpui::test]
    fn a_replacement_does_not_override_a_different_remembered_stop(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| ExampleRoving::new(cx));
        crate::testing::settle(cx);
        let replacement = cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.group.focus(Some("two".into()), window, cx);
                view.group.remember("three".into());
                view.replace_second("two", window, cx)
            })
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| {
            assert!(!replacement.focus().is_focused(window));
            assert_eq!(view.read(cx).stops(), ["three"]);
        });
    }

    #[gpui::test]
    fn a_replacement_never_takes_focus_after_the_user_blurs_the_group(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| ExampleRoving::new(cx));
        crate::testing::settle(cx);
        cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.group.focus(Some("three".into()), window, cx);
                view.replace_second("two", window, cx);
            });
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                assert!(view.items[1].focus().is_focused(window));
                window.blur(cx);
                view.replace_second("three", window, cx);
            });
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| assert!(window.focused(cx).is_none()));
    }

    #[gpui::test]
    fn a_page_that_never_binds_returns_the_only_stop_to_the_focused_item(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            ExampleRoving::with_options(cx, |options| {
                options.r#move = Some(Rc::new(|event, _| {
                    (event.keystroke.key == "pagedown").then(|| "missing".into())
                }));
            })
        });
        crate::testing::settle(cx);
        cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.group.focus(Some("two".into()), window, cx);
            });
            window.dispatch_keystroke(gpui::Keystroke::parse("pagedown").unwrap(), cx);
            assert_eq!(view.read(cx).last_move.as_ref().unwrap().key, "missing");
            assert!(view.read(cx).stops().is_empty());
            window.simulate_next_frame(cx);
            window.simulate_next_frame(cx);
            let view = view.read(cx);
            assert!(view.items[1].focus().is_focused(window));
            assert_eq!(view.stops(), ["two"]);
        });
    }

    #[gpui::test]
    fn a_late_item_is_revealed_and_leaves_a_tab_stop_before_it_binds(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| ExampleRoving::new(cx));
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            view.update(cx, |view, cx| {
                view.group.focus(Some("three".into()), window, cx);
                view.group.focus(Some("late".into()), window, cx);
                assert_eq!(
                    view.reveal.borrow().last().map(SharedString::as_ref),
                    Some("late")
                );
                assert_eq!((view.group.options.key.get)().as_deref(), Some("late"));
                assert_eq!(view.group.stop_for(|item| item.key == "three"), None);
                view.group.check();
                assert_eq!((view.group.options.key.get)().as_deref(), Some("late"));
                assert!(view.stops().is_empty());
                assert!(view.items[2].focus().is_focused(window));
            });
            window.simulate_next_frame(cx);
            let view = view.read(cx);
            assert_eq!((view.group.options.key.get)().as_deref(), Some("three"));
            assert_eq!(view.stops(), ["three"]);
            assert_eq!(
                view.group.stop_for(|item| item.key == "three"),
                Some("three".into())
            );
            assert!(view.items[2].focus().is_focused(window));
        });
        cx.update(|window, cx| {
            let late = view.update(cx, |view, cx| view.add("late", window, cx));
            window.draw(cx).clear(cx);
            window.simulate_next_frame(cx);
            assert!(late.focus().is_focused(window));
            assert_eq!(view.read(cx).stops(), ["late"]);
        });
    }

    #[gpui::test]
    fn a_pending_move_never_steals_focus_from_another_control(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| ExampleRoving::new(cx));
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            view.update(cx, |view, cx| {
                view.group.focus(Some("three".into()), window, cx);
                view.group.focus(Some("late".into()), window, cx);
                view.other.focus(window, cx);
                view.add("late", window, cx);
            });
            window.draw(cx).clear(cx);
            window.simulate_next_frame(cx);
            let view = view.read(cx);
            assert!(view.other.is_focused(window));
            assert_eq!((view.group.options.key.get)().as_deref(), Some("three"));
        });
    }

    #[gpui::test]
    fn a_page_press_cancels_the_pending_roving_move(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| ExampleRoving::new(cx));
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            view.update(cx, |view, cx| {
                view.group.focus(Some("two".into()), window, cx);
                view.group.focus(Some("late".into()), window, cx);
                view.group.pointer_down();
                view.add("late", window, cx);
            });
            window.draw(cx).clear(cx);
            window.simulate_next_frame(cx);
            let view = view.read(cx);
            assert!(view.items[1].focus().is_focused(window));
            assert_eq!((view.group.options.key.get)().as_deref(), Some("two"));
        });
    }

    #[gpui::test]
    fn newer_focus_or_keyboard_input_cancels_a_late_move(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| ExampleRoving::new(cx));
        for (key, expected) in [
            ("home", Some(0)),
            ("explicit", Some(1)),
            ("other", Some(2)),
            ("blur", None),
        ] {
            cx.update(|window, cx| {
                window.draw(cx).clear(cx);
                view.update(cx, |view, cx| {
                    let from = if key == "home" { "one" } else { "two" };
                    view.group.focus(Some(from.into()), window, cx);
                    view.group.focus(Some(key.into()), window, cx);
                });
                window.draw(cx).clear(cx);
            });
            if key == "home" {
                cx.simulate_keystrokes("home");
            }
            cx.update(|window, cx| {
                view.update(cx, |view, cx| match key {
                    "explicit" => view.group.focus(Some("two".into()), window, cx),
                    "other" => view.items[2].focus().focus(window, cx),
                    "blur" => window.blur(cx),
                    _ => {}
                });
                window.draw(cx).clear(cx);
                window.simulate_next_frame(cx);
                view.update(cx, |view, cx| view.add(key, window, cx));
                window.draw(cx).clear(cx);
                window.simulate_next_frame(cx);
                let view = view.read(cx);
                assert_eq!(
                    window.focused(cx).as_ref(),
                    expected.map(|i| view.items[i].focus()),
                    "{key}"
                );
                let stop = view.items[expected.unwrap_or(1)].key().as_ref();
                assert_eq!(
                    (view.group.options.key.get)().as_deref(),
                    Some(stop),
                    "{key}"
                );
            });
        }
    }

    #[gpui::test]
    fn a_removed_origin_leaves_the_move_pending_until_a_new_key(cx: &mut TestAppContext) {
        for interrupt in [false, true] {
            let (view, cx) = cx.add_window_view(|_, cx| ExampleRoving::new(cx));
            cx.update(|window, cx| {
                window.draw(cx).clear(cx);
                view.update(cx, |view, cx| {
                    view.group.focus(Some("two".into()), window, cx);
                    view.group.focus(Some("late".into()), window, cx);
                    view.replace_second("different", window, cx);
                });
                window.draw(cx).clear(cx);
                window.simulate_next_frame(cx);
            });
            if interrupt {
                cx.simulate_keystrokes("pagedown");
            }
            cx.update(|window, cx| {
                let late = view.update(cx, |view, cx| view.add("late", window, cx));
                window.draw(cx).clear(cx);
                window.simulate_next_frame(cx);
                assert_eq!(late.focus().is_focused(window), !interrupt);
            });
        }
    }

    #[gpui::test]
    fn a_rebound_origin_supersedes_a_late_move(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| ExampleRoving::new(cx));
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            view.update(cx, |view, cx| {
                view.group.focus(Some("two".into()), window, cx);
                view.group.focus(Some("late".into()), window, cx);
            });
            window.draw(cx).clear(cx);
            window.simulate_next_frame(cx);
            let replacement = view.update(cx, |view, cx| view.replace_second("two", window, cx));
            window.draw(cx).clear(cx);
            window.simulate_next_frame(cx);
            assert!(replacement.focus().is_focused(window));
            view.update(cx, |view, cx| view.add("late", window, cx));
            window.draw(cx).clear(cx);
            window.simulate_next_frame(cx);
            assert!(replacement.focus().is_focused(window));
        });
    }

    #[gpui::test]
    fn focus_follows_the_same_item_to_a_replacement_handle(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| ExampleRoving::new(cx));
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            view.update(cx, |view, cx| {
                view.group.focus(Some("two".into()), window, cx)
            });
            window.draw(cx).clear(cx);
            let replacement = view.update(cx, |view, cx| view.replace_second("two", window, cx));
            window.draw(cx).clear(cx);
            window.simulate_next_frame(cx);
            assert!(replacement.focus().is_focused(window));
        });
    }

    #[gpui::test]
    fn destroying_the_roving_group_releases_pending_focus_watchers(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| ExampleRoving::new(cx));
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            view.update(cx, |view, cx| {
                let replacement = ExampleRoving::new(cx).group;
                let group = std::mem::replace(&mut view.group, replacement);
                group.focus(Some("two".into()), window, cx);
                group.focus(Some("late".into()), window, cx);
                let weak = group.weak();
                drop(group);
                assert!(weak.upgrade().is_none());
            });
            window.simulate_next_frame(cx);
            assert!(view.read(cx).items[1].focus().is_focused(window));
        });
    }
}
