// Adapted from UI SDK's transfer examples (Apache-2.0).
use super::{drag_preview_examples::preview_label, spatial_examples};
use crate::shared::styles;
use gpui::{App, Context, Render, SharedString, WeakEntity, Window, div, prelude::*};
use gpui_ui_sdk::{
    drag_and_drop::{
        DragBinding, MoveKeyResult, Transfer, TransferLists, TransferOptions, create_transfer,
    },
    focus::{RovingFocus, create_roving_focus, spatial_move},
    kernel::{
        Attrs, Focusable, PartContext, Primitive, PrimitiveContext, Scope, SlotDefinition,
        SlotFactory, Subscription,
    },
    parts::{PartElement, PartSpec, Provide, use_instance},
    platform::{AnnounceOptions, announce},
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};

pub(super) struct Transfers {
    pub(super) week: Option<super::auto_scroll_board::WeekScroll>,
    first: String,
    carry: Option<fn(&mut Transfer, &str, &gpui::KeyDownEvent) -> bool>,
    pick_on_focus: bool,
    pub(super) picked: Option<SharedString>,
    disabled: Rc<dyn Fn(&str) -> bool>,
    view: View,
    pub(super) transfer: Rc<RefCell<Transfer>>,
    roving: RovingFocus<ItemProps>,
    bindings: HashMap<(&'static str, SharedString), Subscription>,
    drag: Option<DragBinding>,
    pending: Rc<Cell<bool>>,
}

struct TransferPrimitive;
impl Primitive for TransferPrimitive {
    const NAME: &'static str = "transfer";
    type Options = ();
    type State = ();
    type Key = &'static str;
    fn state(_: &()) {}
    fn setup(_: &PrimitiveContext<Self>) -> Self {
        Self
    }
    fn slots() -> SlotFactory<Self> {
        SlotFactory::default().slot(List::slot()).slot(Item::slot())
    }
}

struct ListProps {
    key: SharedString,
    host: WeakEntity<Transfers>,
}
struct List;
impl PartSpec for List {
    type Primitive = TransferPrimitive;
    type Props = ListProps;
    type State = ();
    fn key(props: &ListProps, _: &Scope) -> SharedString {
        props.key.clone()
    }
    fn slot() -> SlotDefinition<TransferPrimitive, ListProps, ()> {
        SlotDefinition::new(
            "list",
            |_, _: &PartContext<TransferPrimitive, ListProps>| (),
        )
        .role(gpui::Role::ListBox)
        .keys(&[])
    }
    fn bind(
        part: &PartContext<TransferPrimitive, ListProps>,
        _: SharedString,
        _: &mut Window,
        cx: &mut App,
    ) {
        let _ = part.props.host.update(cx, |host, _| {
            let key = part.props.key.clone();
            host.bindings
                .entry(("list", key.clone()))
                .or_insert_with(|| {
                    host.transfer
                        .borrow()
                        .bind_list(key.to_string(), part.handle.clone())
                });
        });
    }
}

struct ItemProps {
    name: SharedString,
    title: String,
    host: WeakEntity<Transfers>,
    tab: bool,
    selected: bool,
}
struct Item;
impl PartSpec for Item {
    type Primitive = TransferPrimitive;
    type Props = ItemProps;
    type State = ();
    fn key(props: &ItemProps, _: &Scope) -> SharedString {
        props.name.clone()
    }
    fn bind(
        part: &PartContext<TransferPrimitive, ItemProps>,
        _: SharedString,
        window: &mut Window,
        cx: &mut App,
    ) {
        let _ = part.props.host.update(cx, |host, cx| {
            let name = part.props.name.clone();
            host.bindings
                .entry(("item", name.clone()))
                .or_insert_with(|| {
                    let item = host
                        .transfer
                        .borrow()
                        .bind_item(name.to_string(), part.handle.clone());
                    let focus = host.roving.bind(part.handle.clone(), window, cx);
                    let pick = host.pick_on_focus.then(|| {
                        let target = part.props.host.clone();
                        let key = name.clone();
                        window.on_focus_in(part.handle.focus(), cx, move |_, cx| {
                            let _ = target.update(cx, |host, cx| {
                                host.picked = Some(key.clone());
                                cx.notify();
                            });
                        })
                    });
                    let owner = Rc::downgrade(&host.transfer);
                    let blur = window.on_focus_out(part.handle.focus(), cx, move |_, window, _| {
                        if let Some(owner) = owner.upgrade()
                            && owner.borrow_mut().focus_left_from(&name)
                        {
                            window.refresh();
                        }
                    });
                    Subscription::new(move || drop((item, focus, blur, pick)))
                });
        });
    }
    fn slot() -> SlotDefinition<TransferPrimitive, ItemProps, ()> {
        SlotDefinition::new(
            "item",
            |_, _: &PartContext<TransferPrimitive, ItemProps>| (),
        )
        .role(gpui::Role::ListBoxOption)
        .press(|part, _, window, cx| part.handle.focus().focus(window, cx))
        .focusable(|_, part| {
            if part.props.tab {
                Focusable::Tab
            } else {
                Focusable::Programmatic
            }
        })
        .attrs(|_, part| Attrs {
            selected: Some(part.props.selected),
            ..Default::default()
        })
        .on_mouse_down(|part, event, window, cx| {
            if window.default_prevented() {
                return;
            }
            let _ = part.props.host.update(cx, |host, cx| {
                if let Some(drag) = Transfer::pointerdown(&host.transfer, event, &part.props.name) {
                    host.roving.pointer_down();
                    part.handle.focus().focus(window, cx);
                    host.drag = Some(drag);
                    cx.notify();
                }
            });
        })
        .on_key_down(|part, event, window, cx| {
            let _ = part.props.host.update(cx, |host, cx| {
                let result = {
                    let mut transfer = host.transfer.borrow_mut();
                    if host
                        .carry
                        .is_some_and(|carry| carry(&mut transfer, &part.props.name, event))
                    {
                        MoveKeyResult::Handled
                    } else {
                        transfer.keydown(event, &part.props.name, false)
                    }
                };
                result.apply(window, cx);
                let focus = match result {
                    MoveKeyResult::Unhandled => host
                        .roving
                        .keydown(event, part.handle.focus(), false, window, cx)
                        .map(|moved| {
                            cx.stop_propagation();
                            moved.key
                        }),
                    MoveKeyResult::Handled => Some(part.props.name.clone()),
                    MoveKeyResult::ContinueTab => None,
                };
                if let (Some(scroll), Some(key)) = (&host.week, focus) {
                    scroll.reveal(host.transfer.borrow_mut().lists(), &key);
                }
                cx.notify();
            });
        })
    }
}

type View = fn(&Transfers, &TransferLists, &Context<Transfers>) -> gpui::Div;

impl Transfers {
    pub(super) fn new(
        initial: TransferLists,
        mut options: TransferOptions,
        hold_edges: bool,
        view: View,
    ) -> Self {
        let first = options
            .order
            .as_ref()
            .map(|order| order())
            .unwrap_or_else(|| initial.iter().map(|(id, _)| id.clone()).collect())
            .into_iter()
            .find_map(|id| {
                initial
                    .iter()
                    .find(|(key, _)| *key == id)?
                    .1
                    .first()
                    .cloned()
            })
            .expect("the demo starts with a focusable item");
        let pending = Rc::new(Cell::new(false));
        let changed = pending.clone();
        options.announce = Some(Box::new(move |_| changed.set(true)));
        let disabled: Rc<dyn Fn(&str) -> bool> = options
            .disabled
            .take()
            .unwrap_or_else(|| Box::new(|_| false))
            .into();
        let read = disabled.clone();
        options.disabled = Some(Box::new(move |key| read(key)));
        let transfer = create_transfer(initial, options);
        let mut roving = spatial_examples::options("item");
        let nearest = spatial_move(None);
        roving.r#move = Some(Rc::new(move |event, group| {
            let fallback = if hold_edges {
                spatial_examples::arrow_fallback(&event.keystroke, &group.from.key)
            } else {
                None
            };
            nearest(event, group).or(fallback)
        }));
        Self {
            transfer: Rc::new(RefCell::new(transfer)),
            roving: create_roving_focus(roving),
            bindings: HashMap::new(),
            drag: None,
            pending,
            week: None,
            first,
            carry: None,
            pick_on_focus: false,
            picked: None,
            disabled,
            view,
        }
    }

    pub(super) fn with_carry(
        mut self,
        carry: fn(&mut Transfer, &str, &gpui::KeyDownEvent) -> bool,
    ) -> Self {
        self.carry = Some(carry);
        self
    }

    pub(super) fn pick_on_focus(mut self) -> Self {
        self.pick_on_focus = true;
        self
    }

    pub(super) fn moving(&self, key: &str) -> bool {
        self.transfer.borrow().moving(key)
    }
    pub(super) fn dragging(&self, key: &str) -> bool {
        self.transfer.borrow().dragging(key)
    }

    pub(super) fn list(
        &self,
        key: &str,
        label: &str,
        body: gpui::Div,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let key: SharedString = key.to_owned().into();
        let label = label.to_owned();
        PartElement::<List>::with_props(ListProps {
            key: key.clone(),
            host: cx.weak_entity(),
        })
        .when_some(self.week.as_ref(), |list, scroll| {
            list.overflow_y_scroll().track_scroll(scroll.day(&key))
        })
        .id(key)
        .aria_label(label.clone())
        .render(move |props, _, _, _| props.apply(body).debug_selector(move || label.clone()))
    }

    pub(super) fn item(
        &self,
        key: &str,
        label: &str,
        selector: &str,
        body: gpui::Div,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let name: SharedString = key.to_owned().into();
        let selector = selector.to_owned();
        let disabled = (self.disabled)(key);
        let tab = self
            .roving
            .stop_for(|_| true)
            .as_ref()
            .map_or(key == self.first, |stop| stop == &name);
        PartElement::<Item>::with_props(ItemProps {
            name: name.clone(),
            title: selector.clone(),
            host: cx.weak_entity(),
            tab,
            selected: if self.pick_on_focus {
                self.picked
                    .as_ref()
                    .is_some_and(|item| item.as_ref() == key)
            } else {
                self.moving(key)
            },
        })
        .id(name)
        .aria_label(label.to_owned())
        .render(move |props, _, _, _| {
            props
                .apply(body)
                .debug_selector(move || selector.clone())
                .focus_visible(styles::search_focus)
                .when(disabled, |row| {
                    row.a11y_synthetic_children(|tree| tree.parent_node().set_disabled())
                })
        })
    }
}

impl Render for Transfers {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (instance, id) = use_instance::<TransferPrimitive>("transfer".into(), (), window, cx);
        let lists = self.transfer.borrow_mut().lists().clone();
        let transfer = self.transfer.borrow();
        if self.pending.take()
            && let Some(text) = transfer.announcement()
        {
            announce(
                text.to_owned(),
                AnnounceOptions {
                    window: Some(window.window_handle()),
                    ..Default::default()
                },
                cx,
            );
        }
        let lanes = (self.view)(self, &lists, cx)
            .id(id)
            .when_some(self.week.as_ref(), |lanes, scroll| {
                lanes
                    .role(gpui::Role::Group)
                    .aria_label("Week plan")
                    .overflow_x_scroll()
                    .track_scroll(&scroll.board)
            })
            .debug_selector(|| "drag-movement".to_owned());
        let mut root = div()
            .w_full()
            .child(Scope::current().with(instance).wrap(lanes));
        if let Some(drag) = &self.drag {
            root = drag.keyboard(root.child(drag.listener()));
            if let Some(preview) = drag.preview()
                && let Some(draft) = transfer.draft()
            {
                let text = self
                    .roving
                    .items()
                    .into_iter()
                    .find(|item| item.key.as_ref() == draft.key)
                    .map_or_else(|| draft.key.clone(), |item| item.props.title.clone());
                root = root.child(
                    preview
                        .layer(move |bounds, window, cx| preview_label(text, bounds, window, cx)),
                );
            }
        }
        root
    }
}
