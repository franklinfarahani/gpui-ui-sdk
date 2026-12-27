// Adapted from UI SDK's reorder-preview example (Apache-2.0).
use super::{
    auto_scroll_queue as episodes, drag_preview_examples::preview_label, spatial_examples,
};
use crate::shared::styles;
use gpui::{
    App, Context, Render, ScrollHandle, SharedString, WeakEntity, Window, div, prelude::*, px,
};
use gpui_ui_sdk::{
    drag_and_drop::{
        AutoScrollOptions, DragBinding, DragScroll, MoveKeyResult, Reorder, ReorderOptions,
        ScrollTarget, create_reorder, reorder_message,
    },
    focus::{RovingFocus, create_roving_focus},
    kernel::{
        Attrs, Focusable, PartContext, Primitive, PrimitiveContext, Scope, SlotDefinition,
        SlotFactory, Subscription,
    },
    parts::{PartElement, PartSpec, Provide, use_instance},
    platform::{AnnounceOptions, announce},
};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum QueueKind {
    Tracks,
    Episodes,
}

struct Queue {
    kind: QueueKind,
    reorder: Rc<RefCell<Reorder>>,
    roving: RovingFocus<SongProps>,
    rows: HashMap<SharedString, Subscription>,
    scroll: ScrollHandle,
    drag: Option<DragBinding>,
    message: Rc<RefCell<Option<String>>>,
}

struct QueuePrimitive;

impl Primitive for QueuePrimitive {
    const NAME: &'static str = "queue";
    type Options = ();
    type State = ();
    type Key = &'static str;
    fn state(_: &()) {}
    fn setup(_: &PrimitiveContext<Self>) -> Self {
        Self
    }
    fn slots() -> SlotFactory<Self> {
        SlotFactory::default().slot(Song::slot())
    }
}

struct SongProps {
    name: SharedString,
    queue: WeakEntity<Queue>,
    tab: bool,
    moving: bool,
}

struct Song;
impl PartSpec for Song {
    type Primitive = QueuePrimitive;
    type Props = SongProps;
    type State = ();

    fn key(props: &SongProps, _: &Scope) -> SharedString {
        props.name.clone()
    }

    fn bind(
        part: &PartContext<QueuePrimitive, SongProps>,
        _: SharedString,
        window: &mut Window,
        cx: &mut App,
    ) {
        let key = part.props.name.clone();
        let _ = part.props.queue.update(cx, |queue, cx| {
            queue.rows.entry(key.clone()).or_insert_with(|| {
                let movement = queue.reorder.borrow().bind("song", part.handle.clone());
                let focus = queue.roving.bind(part.handle.clone(), window, cx);
                let owner = Rc::downgrade(&queue.reorder);
                let blur = window.on_focus_out(part.handle.focus(), cx, move |_, window, _| {
                    if let Some(owner) = owner.upgrade()
                        && owner.borrow_mut().focus_left_from(&key)
                    {
                        window.refresh();
                    }
                });
                Subscription::new(move || drop((movement, focus, blur)))
            });
        });
    }

    fn slot() -> SlotDefinition<QueuePrimitive, SongProps, ()> {
        SlotDefinition::new("song", |_, _: &PartContext<QueuePrimitive, SongProps>| ())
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
                selected: Some(part.props.moving),
                ..Default::default()
            })
            .on_mouse_down(|part, event, window, cx| {
                let _ = part.props.queue.update(cx, |queue, cx| {
                    if queue.kind == QueueKind::Episodes
                        && !part.handle.bounds().is_some_and(|bounds| {
                            event.position.x < bounds.left() + px(episodes::GRIP)
                        })
                    {
                        return;
                    }
                    if let Some(binding) =
                        Reorder::pointerdown(&queue.reorder, event, &part.props.name, false)
                    {
                        queue.roving.pointer_down();
                        part.handle.focus().focus(window, cx);
                        queue.drag = Some(binding);
                        cx.notify();
                    }
                });
            })
            .on_key_down(|part, event, window, cx| {
                let _ = part.props.queue.update(cx, |queue, cx| {
                    let name = &part.props.name;
                    let result = queue.reorder.borrow_mut().keydown(event, name, false, 1);
                    result.apply(window, cx);
                    let focus = match result {
                        MoveKeyResult::Unhandled => {
                            let Some(moved) =
                                queue
                                    .roving
                                    .keydown(event, part.handle.focus(), false, window, cx)
                            else {
                                return;
                            };
                            cx.stop_propagation();
                            moved.key
                        }
                        MoveKeyResult::ContinueTab => {
                            cx.notify();
                            return;
                        }
                        MoveKeyResult::Handled => name.clone(),
                    };
                    if let Some(index) = queue
                        .reorder
                        .borrow_mut()
                        .order()
                        .iter()
                        .position(|item| item == focus.as_ref())
                    {
                        match queue.kind {
                            QueueKind::Tracks => queue.scroll.scroll_to_item(index),
                            QueueKind::Episodes => episodes::reveal(&queue.scroll, index),
                        }
                    }
                    cx.notify();
                });
            })
    }
}

impl Render for Queue {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (queue, id) = use_instance::<QueuePrimitive>("queue".into(), (), window, cx);
        if let Some(message) = self.message.take() {
            announce(
                message,
                AnnounceOptions {
                    window: Some(window.window_handle()),
                    ..Default::default()
                },
                cx,
            );
        }
        let colors = styles::colors();
        let mut reorder = self.reorder.borrow_mut();
        let order = reorder.order().to_vec();
        let up_next = self.kind == QueueKind::Episodes;
        let count = order.len();
        let stop = self.roving.stop_for(|_| true);
        let mut list = styles::stack()
            .id(id)
            .debug_selector(|| "queue".to_owned())
            .role(gpui::Role::ListBox)
            .aria_label(if up_next { "Up next" } else { "Queue" })
            .a11y_synthetic_children(|tree| {
                tree.parent_node().set_role_description("sortable list")
            })
            .w_full()
            .when(up_next, |list| list.flex_1().min_h_0().p_2())
            .when(!up_next, |list| list.h(px(192.)).p_1())
            .gap_1()
            .bg(colors.surface_1)
            .rounded_lg()
            .overflow_y_scroll()
            .track_scroll(&self.scroll);
        for (index, name) in order.into_iter().enumerate() {
            let moving = reorder.moving(&name);
            let dragging = reorder.dragging(&name);
            let name: SharedString = name.into();
            let tab = stop.as_ref().map_or(index == 0, |key| key == &name);
            let episode = episodes::episode(&name);
            let label = episode.map_or_else(|| name.clone(), |(title, _)| title.into());
            let accessible = episode.map_or_else(
                || name.to_string(),
                |(title, length)| format!("{title}, {length}"),
            );
            list = list.child(
                PartElement::<Song>::with_props(SongProps {
                    name: name.clone(),
                    queue: cx.weak_entity(),
                    tab,
                    moving,
                })
                .id(name.clone())
                .aria_label(accessible)
                .render(move |props, _, _, _| {
                    props
                        .apply(
                            div()
                                .flex_none()
                                .h(px(36.))
                                .flex()
                                .items_center()
                                .text_sm()
                                .rounded_md()
                                .border_1()
                                .border_color(colors.line)
                                .hover(move |style| style.border_color(colors.ink))
                                .when(moving, |row| {
                                    row.bg(colors.surface_2).border_color(colors.ink)
                                })
                                .when(dragging, |row| {
                                    row.text_color(colors.muted).bg(colors.surface_1)
                                })
                                .map(|row| match episode {
                                    Some((title, length)) => episodes::row(row, title, length),
                                    None => row.px_3().child(name),
                                }),
                        )
                        .debug_selector(move || label.to_string())
                        .focus_visible(styles::search_focus)
                        .a11y_synthetic_children(|tree| {
                            tree.parent_node().set_role_description("sortable item")
                        })
                }),
            );
        }
        let mut view = div()
            .w_full()
            .debug_selector(|| "drag-movement".to_owned())
            .when(up_next, |view| {
                view.h(px(320.))
                    .flex()
                    .flex_col()
                    .rounded_lg()
                    .bg(colors.surface_1)
                    .child(episodes::header(count))
            })
            .child(Scope::current().with(queue).wrap(list));
        if let Some(drag) = &self.drag {
            view = drag.keyboard(view.child(drag.listener()));
            if let Some(preview) = drag.preview()
                && let Some(draft) = reorder.draft()
            {
                let text = episodes::episode(draft.key)
                    .map_or(draft.key, |(title, _)| title)
                    .to_owned();
                view = view.child(preview.layer(move |bounds, window, cx| {
                    preview_label(text, bounds, window, cx);
                }));
            }
        }
        view
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    open(QueueKind::Tracks, window, cx)
}

pub(super) fn open(kind: QueueKind, window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, move |_, _| {
        let scroll = ScrollHandle::new();
        let viewport = scroll.clone();
        let message = Rc::new(RefCell::new(None));
        let pending = message.clone();
        let (items, speed) = match kind {
            QueueKind::Tracks => ((1..=16).map(|n| format!("Track {n:02}")).collect(), 12.),
            QueueKind::Episodes => (
                episodes::EPISODES.iter().map(|e| e.0.to_owned()).collect(),
                8.,
            ),
        };
        let reorder = create_reorder(
            items,
            ReorderOptions {
                slot: "song",
                preview: true,
                label: Some(Box::new(|key| {
                    episodes::episode(key).map(|(title, _)| title.to_owned())
                })),
                announce: Some(Box::new(move |event| {
                    pending.replace(Some(reorder_message(&event)));
                })),
                create_auto_scroll: DragScroll::Custom(
                    AutoScrollOptions {
                        edge: px(40.),
                        speed: px(speed),
                        ..Default::default()
                    },
                    Rc::new(move |point, _, _| {
                        viewport.bounds().contains(&point).then(|| {
                            vec![ScrollTarget {
                                id: 0,
                                handle: viewport.clone(),
                                inset: Default::default(),
                            }]
                        })
                    }),
                ),
                ..Default::default()
            },
        );
        Queue {
            kind,
            reorder: Rc::new(RefCell::new(reorder)),
            roving: create_roving_focus(spatial_examples::options("song")),
            rows: HashMap::new(),
            scroll,
            drag: None,
            message,
        }
    })
}
