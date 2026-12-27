// Adapted from UI SDK's transfer-board example (Apache-2.0).
use super::{drag_preview_examples::preview_label, spatial_examples};
use crate::shared::styles;
use gpui::{App, Context, Render, SharedString, WeakEntity, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    drag_and_drop::{
        DragBinding, DragScroll, MoveKeyResult, MovePhase, Transfer, TransferLists,
        TransferOptions, create_transfer, transfer_message,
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

const COLUMNS: [(&str, &str); 3] = [("todo", "To do"), ("doing", "Doing"), ("done", "Done")];
const BLOCKED: &str = "Billing";

struct Board {
    transfer: Rc<RefCell<Transfer>>,
    roving: RovingFocus<CardProps>,
    bindings: HashMap<SharedString, Subscription>,
    drag: Option<DragBinding>,
    pending: Rc<Cell<bool>>,
}

struct BoardPrimitive;
impl Primitive for BoardPrimitive {
    const NAME: &'static str = "board";
    type Options = ();
    type State = ();
    type Key = &'static str;
    fn state(_: &()) {}
    fn setup(_: &PrimitiveContext<Self>) -> Self {
        Self
    }
    fn slots() -> SlotFactory<Self> {
        SlotFactory::default()
            .slot(Column::slot())
            .slot(Card::slot())
    }
}

struct ColumnProps {
    key: &'static str,
    board: WeakEntity<Board>,
}
struct Column;
impl PartSpec for Column {
    type Primitive = BoardPrimitive;
    type Props = ColumnProps;
    type State = ();
    fn key(props: &ColumnProps, _: &Scope) -> SharedString {
        props.key.into()
    }
    fn slot() -> SlotDefinition<BoardPrimitive, ColumnProps, ()> {
        SlotDefinition::new(
            "column",
            |_, _: &PartContext<BoardPrimitive, ColumnProps>| (),
        )
        .role(gpui::Role::ListBox)
    }
    fn bind(
        part: &PartContext<BoardPrimitive, ColumnProps>,
        _: SharedString,
        _: &mut Window,
        cx: &mut App,
    ) {
        let _ = part.props.board.update(cx, |board, _| {
            let key = part.props.key;
            board
                .bindings
                .entry(key.into())
                .or_insert_with(|| board.transfer.borrow().bind_list(key, part.handle.clone()));
        });
    }
}

struct CardProps {
    name: SharedString,
    board: WeakEntity<Board>,
    tab: bool,
    moving: bool,
}
struct Card;
impl PartSpec for Card {
    type Primitive = BoardPrimitive;
    type Props = CardProps;
    type State = ();
    fn key(props: &CardProps, _: &Scope) -> SharedString {
        props.name.clone()
    }
    fn bind(
        part: &PartContext<BoardPrimitive, CardProps>,
        _: SharedString,
        window: &mut Window,
        cx: &mut App,
    ) {
        let _ = part.props.board.update(cx, |board, cx| {
            let name = part.props.name.clone();
            board.bindings.entry(name.clone()).or_insert_with(|| {
                let item = board
                    .transfer
                    .borrow()
                    .bind_item(name.to_string(), part.handle.clone());
                let focus = board.roving.bind(part.handle.clone(), window, cx);
                let owner = Rc::downgrade(&board.transfer);
                let blur = window.on_focus_out(part.handle.focus(), cx, move |_, window, _| {
                    if let Some(owner) = owner.upgrade()
                        && owner.borrow_mut().focus_left_from(&name)
                    {
                        window.refresh();
                    }
                });
                Subscription::new(move || drop((item, focus, blur)))
            });
        });
    }
    fn slot() -> SlotDefinition<BoardPrimitive, CardProps, ()> {
        SlotDefinition::new("card", |_, _: &PartContext<BoardPrimitive, CardProps>| ())
            .role(gpui::Role::ListBoxOption)
            .focusable(|_, part| {
                if part.props.tab {
                    Focusable::Tab
                } else {
                    Focusable::Programmatic
                }
            })
            .attrs(|_, part| Attrs {
                selected: Some(part.props.moving),
                ..Default::default()
            })
            .on_mouse_down(|part, event, window, cx| {
                if window.default_prevented() {
                    return;
                }
                let _ = part.props.board.update(cx, |board, cx| {
                    if let Some(drag) =
                        Transfer::pointerdown(&board.transfer, event, &part.props.name)
                    {
                        board.roving.pointer_down();
                        part.handle.focus().focus(window, cx);
                        board.drag = Some(drag);
                        cx.notify();
                    }
                });
            })
            .on_key_down(|part, event, window, cx| {
                let _ = part.props.board.update(cx, |board, cx| {
                    let result =
                        board
                            .transfer
                            .borrow_mut()
                            .keydown(event, &part.props.name, false);
                    result.apply(window, cx);
                    if result == MoveKeyResult::Unhandled
                        && board
                            .roving
                            .keydown(event, part.handle.focus(), false, window, cx)
                            .is_some()
                    {
                        cx.stop_propagation();
                    }
                    cx.notify();
                });
            })
    }
}

fn card_tag(name: &str) -> &'static str {
    match name {
        "Search" => "Feature",
        BLOCKED => "Blocked",
        "Login" => "Bug",
        "Docs" => "Chore",
        "Icons" => "Design",
        _ => unreachable!(),
    }
}

fn finish(board: WeakEntity<Board>, name: SharedString) -> impl IntoElement {
    let label = format!("Move {name} to Done");
    let colors = styles::colors();
    div()
        .id("finish")
        .debug_selector({
            let label = label.clone();
            move || label.clone()
        })
        .role(gpui::Role::Button)
        .aria_label(label)
        .tab_stop(false)
        .cursor_pointer()
        .size(px(24.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .hover(move |style| style.bg(colors.tint))
        .child(styles::check_icon())
        .on_mouse_down(gpui::MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            let _ = board.update(cx, |board, cx| {
                if board
                    .transfer
                    .borrow_mut()
                    .r#move(&name, "done", 0, window, cx)
                {
                    cx.notify();
                }
            });
        })
}

impl Render for Board {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (instance, id) = use_instance::<BoardPrimitive>("board".into(), (), window, cx);
        let mut transfer = self.transfer.borrow_mut();
        let lists = transfer.lists().clone();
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
        let colors = styles::colors();
        let stop = self.roving.stop_for(|_| true);
        let mut lanes = styles::row()
            .id(id)
            .items_stretch()
            .w_full()
            .debug_selector(|| "drag-movement".to_owned());
        for (key, label) in COLUMNS {
            let (_, items) = lists.iter().find(|(list, _)| list == key).unwrap();
            let mut column = PartElement::<Column>::with_props(ColumnProps {
                key,
                board: cx.weak_entity(),
            })
            .id(key)
            .aria_label(label)
            .render(move |props, _, _, _| {
                props
                    .apply(
                        styles::stack()
                            .gap_2()
                            .flex_1()
                            .min_h(px(160.))
                            .rounded_lg()
                            .bg(colors.tint)
                            .p_2(),
                    )
                    .debug_selector(move || label.to_owned())
            });
            for name in items {
                let tab = stop
                    .as_ref()
                    .map_or(name == "Search", |stop| stop.as_ref() == name);
                let moving = transfer.moving(name);
                let dragging = transfer.dragging(name);
                let name: SharedString = name.clone().into();
                let board = cx.weak_entity();
                let card = PartElement::<Card>::with_props(CardProps {
                    name: name.clone(),
                    board: board.clone(),
                    tab,
                    moving,
                })
                .id(name.clone())
                .aria_label(name.clone())
                .render(move |props, _, _, _| {
                    let blocked = name == BLOCKED;
                    let meta = styles::row()
                        .gap_0()
                        .h(px(20.))
                        .justify_between()
                        .text_xs()
                        .text_color(colors.muted)
                        .child(div().truncate().child(card_tag(&name)))
                        .when(key != "done" && !blocked, |row| {
                            row.child(finish(board, name.clone()))
                        });
                    props
                        .apply(
                            div()
                                .flex_none()
                                .min_w_0()
                                .rounded_md()
                                .bg(colors.surface_1)
                                .border_1()
                                .border_color(colors.line)
                                .p_2()
                                .text_sm()
                                .when(!blocked, |row| row.cursor_grab())
                                .when(moving, |row| {
                                    row.border_color(colors.ink).bg(colors.surface_2)
                                })
                                .when(dragging, |row| row.opacity(0.45))
                                .child(div().truncate().child(name.clone()))
                                .child(meta),
                        )
                        .debug_selector(move || name.to_string())
                        .focus_visible(styles::search_focus)
                        .when(blocked, |row| {
                            row.a11y_synthetic_children(|tree| tree.parent_node().set_disabled())
                        })
                });
                column = column.child(card);
            }
            lanes = lanes.child(
                styles::stack()
                    .flex_1()
                    .gap_2()
                    .min_w_0()
                    .child(
                        styles::row()
                            .justify_between()
                            .px_1()
                            .text_sm()
                            .text_color(colors.muted)
                            .child(label)
                            .when(key == "doing", |row| {
                                row.child(div().text_xs().child("Max 2"))
                            }),
                    )
                    .child(column),
            );
        }
        let mut root = div()
            .w_full()
            .child(Scope::current().with(instance).wrap(lanes));
        if let Some(drag) = &self.drag {
            root = drag.keyboard(root.child(drag.listener()));
            if let Some(preview) = drag.preview()
                && let Some(draft) = transfer.draft()
            {
                let text = draft.key.clone();
                root = root.child(
                    preview
                        .layer(move |bounds, window, cx| preview_label(text, bounds, window, cx)),
                );
            }
        }
        root
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, _| {
        let initial: TransferLists = vec![
            ("done".into(), vec!["Icons".into()]),
            (
                "todo".into(),
                vec!["Search".into(), BLOCKED.into(), "Login".into()],
            ),
            ("doing".into(), vec!["Docs".into()]),
        ];
        let owner = Rc::new(RefCell::new(initial.clone()));
        let current = owner.clone();
        let accepted = owner.clone();
        let pending = Rc::new(Cell::new(false));
        let changed = pending.clone();
        let transfer = create_transfer(
            initial,
            TransferOptions {
                key: Some(Box::new(move || current.borrow().clone())),
                set: Some(Box::new(move |lists, _| {
                    owner.replace(lists.clone());
                    true
                })),
                order: Some(Box::new(|| COLUMNS.map(|(key, _)| key.to_owned()).to_vec())),
                accepts: Some(Box::new(move |card, target| {
                    target != "doing"
                        || accepted
                            .borrow()
                            .iter()
                            .find(|(id, _)| id == "doing")
                            .is_some_and(|(_, items)| {
                                items.iter().filter(|item| item.as_str() != card).count() < 2
                            })
                })),
                disabled: Some(Box::new(|name| name == BLOCKED)),
                list_label: Some(Box::new(|key| {
                    COLUMNS
                        .iter()
                        .find(|(id, _)| *id == key)
                        .map(|(_, label)| label.to_string())
                })),
                message: Some(Box::new(|message| {
                    if message.r#type == MovePhase::Drop {
                        format!("{} is in {} now.", message.label, message.list)
                    } else {
                        transfer_message(message)
                    }
                })),
                announce: Some(Box::new(move |_| changed.set(true))),
                create_auto_scroll: DragScroll::Disabled,
                ..Default::default()
            },
        );
        let mut options = spatial_examples::options("card");
        options.r#move = Some(Rc::new(spatial_move(None)));
        Board {
            transfer: Rc::new(RefCell::new(transfer)),
            roving: create_roving_focus(options),
            bindings: HashMap::new(),
            drag: None,
            pending,
        }
    })
}
