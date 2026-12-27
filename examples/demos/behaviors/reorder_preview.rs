// Adapted from UI SDK's reorder-preview example (Apache-2.0).
use super::{
    auto_scroll_queue as episodes,
    drag_preview_examples::preview_label,
    reorder, reorder_apps as apps, reorder_buttons as recipe,
    reorder_grid::{self as album, Grid},
    reorder_group as backlog, reorder_messages as tracks, reorder_queue as songs, spatial_examples,
};
use crate::shared::styles;
use gpui::{
    App, Context, Render, ScrollHandle, SharedString, WeakEntity, Window, div, prelude::*, px,
};
use gpui_ui_sdk::{
    drag_and_drop::{
        AutoScrollOptions, DragBinding, DragScroll, MoveKeyResult, MovePhase, Reorder,
        ReorderOptions, ReorderOrientation, ScrollTarget, create_reorder, reorder_message,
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

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum QueueKind {
    Preview,
    Episodes,
    Ranking,
    Tracks,
    PlayQueue,
    Album,
    Apps,
    Backlog,
    Recipe,
}

impl QueueKind {
    fn label(self) -> &'static str {
        match self {
            Self::Preview => "Queue",
            Self::Episodes => "Up next",
            Self::Ranking => "Favorite seasons",
            Self::Tracks => "Tracks",
            Self::PlayQueue => "Next up",
            Self::Album => "Album",
            Self::Apps => "Apps",
            Self::Backlog => "Backlog",
            Self::Recipe => "Recipe",
        }
    }

    fn title(self, key: &str) -> &str {
        match self {
            Self::Preview | Self::Ranking | Self::Album | Self::Backlog | Self::Recipe => key,
            Self::Apps => apps::title(key),
            Self::Episodes => episodes::episode(key).expect("known episode").0,
            Self::Tracks => tracks::track(key).0,
            Self::PlayQueue => songs::song(key).0,
        }
    }

    fn grid(self, width: gpui::Pixels) -> Option<Grid> {
        match self {
            Self::Apps => Some(Grid::apps(width)),
            Self::Album => Some(Grid::album(width)),
            _ => None,
        }
    }

    fn preview(self) -> bool {
        matches!(self, Self::Preview | Self::Episodes)
    }
}

impl Queue {
    fn row(
        &self,
        cx: &Context<Self>,
        row: gpui::Div,
        name: SharedString,
        index: usize,
        moving: bool,
        dragging: bool,
    ) -> gpui::Div {
        let colors = styles::colors();
        match self.kind {
            QueueKind::Backlog => self.selection.clone().task(row, name),
            QueueKind::Recipe => row
                .px_3()
                .justify_between()
                .child(name.clone())
                .child(recipe::top(cx.weak_entity(), name)),
            QueueKind::Preview => row.px_3().child(name),
            QueueKind::Episodes => {
                let (title, length) = episodes::episode(&name).expect("known episode");
                episodes::row(row, title, length)
            }
            QueueKind::Ranking => row
                .px_3()
                .gap_3()
                .child(
                    div()
                        .text_color(colors.muted)
                        .child((index + 1).to_string()),
                )
                .child(name),
            QueueKind::Tracks => {
                let (title, hint) = tracks::track(&name);
                row.px_3()
                    .justify_between()
                    .child(title)
                    .child(div().text_xs().text_color(colors.muted).child(hint))
            }
            QueueKind::PlayQueue => songs::row(row, &name),
            QueueKind::Album => row
                .items_end()
                .p(px(6.))
                .when(!moving, |row| row.bg(colors.tint))
                .child(div().truncate().child(name)),
            QueueKind::Apps => apps::tile(row, &name, moving, dragging),
        }
    }
}

pub(super) struct Queue {
    kind: QueueKind,
    selection: backlog::Selection,
    pub(super) reorder: Rc<RefCell<Reorder>>,
    pub(super) roving: RovingFocus<ItemProps>,
    rows: HashMap<SharedString, Subscription>,
    scroll: ScrollHandle,
    drag: Option<DragBinding>,
    pending: Rc<Cell<bool>>,
    press: Option<(gpui::Point<gpui::Pixels>, usize)>,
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
        SlotFactory::default().slot(Item::slot())
    }
}

pub(super) struct ItemProps {
    name: SharedString,
    queue: WeakEntity<Queue>,
    tab: bool,
    moving: bool,
    kind: QueueKind,
}

struct Item;
impl PartSpec for Item {
    type Primitive = QueuePrimitive;
    type Props = ItemProps;
    type State = ();

    fn key(props: &ItemProps, _: &Scope) -> SharedString {
        props.name.clone()
    }

    fn bind(
        part: &PartContext<QueuePrimitive, ItemProps>,
        _: SharedString,
        window: &mut Window,
        cx: &mut App,
    ) {
        let key = part.props.name.clone();
        let _ = part.props.queue.update(cx, |queue, cx| {
            queue.rows.entry(key.clone()).or_insert_with(|| {
                let movement = queue.reorder.borrow().bind("item", part.handle.clone());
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

    fn slot() -> SlotDefinition<QueuePrimitive, ItemProps, ()> {
        SlotDefinition::new("item", |_, _: &PartContext<QueuePrimitive, ItemProps>| ())
            .roles(&[gpui::Role::ListBoxOption, gpui::Role::ListItem])
            .press(|part, _, window, cx| part.handle.focus().focus(window, cx))
            .focusable(|_, part| {
                if part.props.tab {
                    Focusable::Tab
                } else {
                    Focusable::Programmatic
                }
            })
            .attrs(|_, part| Attrs {
                role: Some(if part.props.kind == QueueKind::Backlog { gpui::Role::ListItem } else { gpui::Role::ListBoxOption }),
                selected: (part.props.kind != QueueKind::Backlog).then_some(part.props.moving),
                description: match part.props.kind {
                    QueueKind::PlayQueue => Some("Press Space to pick up a song, the arrow keys to move it, and Space to drop it.".into()),
                    QueueKind::Apps => Some("Press Space to pick up an app, the arrow keys to move it, and Space to drop it.".into()),
                    _ => None,
                },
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
                        queue.press = queue.reorder.borrow_mut().order().iter()
                            .position(|key| key == part.props.name.as_ref())
                            .map(|index| (event.position, index));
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
                    let columns = queue.kind.grid(window.viewport_size().width).map_or(1, |grid| grid.columns);
                    let result = queue.reorder.borrow_mut().keydown(event, name, false, columns);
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
                            QueueKind::Preview => queue.scroll.scroll_to_item(index),
                            QueueKind::Episodes => episodes::reveal(&queue.scroll, index),
                            _ => {}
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
        let colors = styles::colors();
        let mut reorder = self.reorder.borrow_mut();
        let order = reorder.order().to_vec();
        if self.pending.take()
            && let Some(message) = reorder.announcement()
        {
            announce(
                message.to_owned(),
                AnnounceOptions {
                    window: Some(window.window_handle()),
                    ..Default::default()
                },
                cx,
            );
        }
        let kind = self.kind;
        let up_next = kind == QueueKind::Episodes;
        let play_queue = kind == QueueKind::PlayQueue;
        let grid = kind.grid(window.viewport_size().width);
        let height = if play_queue { px(48.) } else { px(36.) };
        let count = order.len();
        let stop = self.roving.stop_for(|_| true);
        let mut list = styles::stack()
            .id(id)
            .debug_selector(|| "queue".to_owned())
            .role(if kind == QueueKind::Backlog {
                gpui::Role::List
            } else {
                gpui::Role::ListBox
            })
            .aria_label(kind.label())
            .when(kind != QueueKind::Backlog, |list| {
                list.a11y_synthetic_children(move |tree| {
                    tree.parent_node().set_role_description(if grid.is_some() {
                        "sortable grid"
                    } else {
                        "sortable list"
                    })
                })
            })
            .w_full()
            .when(up_next, |list| list.flex_1().min_h_0().p_2())
            .when(kind == QueueKind::Preview, |list| list.h(px(192.)).p_1())
            .gap_1()
            .when_some(grid, |list, grid| list.w(grid.width()).gap(grid.gap.y))
            .when(kind != QueueKind::Apps, |list| list.bg(colors.surface_1))
            .rounded_lg()
            .when(kind.preview(), |list| {
                list.overflow_y_scroll().track_scroll(&self.scroll)
            });
        let mut cells = Vec::with_capacity(count);
        for (index, name) in order.into_iter().enumerate() {
            let moving = reorder.moving(&name);
            let dragging = reorder.dragging(&name);
            let name: SharedString = name.into();
            let tab = stop.as_ref().map_or(index == 0, |key| key == &name);
            let label = kind.title(&name).to_owned();
            let accessible = if up_next {
                format!(
                    "{label}, {}",
                    episodes::episode(&name).expect("known episode").1
                )
            } else {
                label.clone()
            };
            let offset = self
                .press
                .filter(|_| {
                    dragging
                        && !kind.preview()
                        && !matches!(kind, QueueKind::Backlog | QueueKind::Recipe)
                })
                .map(|(start, from)| {
                    let displacement = window.mouse_position() - start;
                    if let Some(grid) = grid {
                        return grid.offset(
                            displacement,
                            from,
                            index,
                            count,
                            kind == QueueKind::Apps,
                        );
                    }
                    let stride = height + px(4.);
                    let mut shift = displacement.y - stride * (index as f32 - from as f32);
                    if play_queue {
                        shift = shift
                            .clamp(-stride * index as f32, stride * (count - index - 1) as f32);
                    }
                    gpui::point(px(0.), shift)
                });
            let row = self.row(
                cx,
                div().flex_none().flex().items_center(),
                name.clone(),
                index,
                moving,
                dragging,
            );
            cells.push(
                PartElement::<Item>::with_props(ItemProps {
                    name: name.clone(),
                    queue: cx.weak_entity(),
                    tab,
                    moving,
                    kind,
                })
                .id(name.clone())
                .aria_label(accessible)
                .render(move |props, _, _, _| {
                    props
                        .apply(
                            row.text_sm()
                                .rounded_md()
                                .when_some(grid, |row, grid| row.w(grid.tile.x).h(grid.tile.y))
                                .when(grid.is_none(), |row| row.h(height))
                                .when_some(offset, |row, shift| {
                                    row.relative().top(shift.y).left(shift.x)
                                })
                                .when(!up_next, |row| row.cursor_grab())
                                .when(kind != QueueKind::Apps, |row| {
                                    row.border_1()
                                        .border_color(colors.line)
                                        .hover(move |style| style.border_color(colors.ink))
                                        .when(moving, |row| {
                                            row.bg(colors.surface_2).border_color(colors.ink)
                                        })
                                        .when(
                                            offset.is_some()
                                                || (kind == QueueKind::Backlog && dragging),
                                            |row| row.shadow_md(),
                                        )
                                        .when(dragging && kind.preview(), |row| {
                                            row.text_color(colors.muted).bg(colors.surface_1)
                                        })
                                }),
                        )
                        .debug_selector(move || label.to_string())
                        .focus_visible(styles::search_focus)
                        .when(kind != QueueKind::Backlog, |row| {
                            row.a11y_synthetic_children(|tree| {
                                tree.parent_node().set_role_description("sortable item")
                            })
                        })
                }),
            );
        }
        if let Some(grid) = grid {
            let mut tiles = cells.into_iter().peekable();
            while tiles.peek().is_some() {
                list = list.child(
                    div()
                        .flex()
                        .gap(grid.gap.x)
                        .children(tiles.by_ref().take(grid.columns)),
                );
            }
        } else {
            list = list.children(cells);
        }
        let list = Scope::current().with(queue).wrap(list);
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
            .when(kind == QueueKind::Recipe, |view| {
                view.flex().flex_col().gap_3().child(recipe::controls(
                    cx.weak_entity(),
                    reorder.draft().is_some(),
                ))
            })
            .child(if play_queue {
                songs::layout(list, window.viewport_size().width >= px(480.)).into_any_element()
            } else if kind == QueueKind::Apps {
                apps::layout(list).into_any_element()
            } else {
                list.into_any_element()
            });
        if let Some(drag) = &self.drag {
            view = drag.keyboard(view.child(drag.listener()));
            if let Some(preview) = drag.preview()
                && let Some(draft) = reorder.draft()
            {
                let text = kind.title(draft.key).to_owned();
                view = view.child(preview.layer(move |bounds, window, cx| {
                    preview_label(text, bounds, window, cx);
                }));
            }
        }
        view
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    open(QueueKind::Preview, window, cx)
}

pub(super) fn open(kind: QueueKind, window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, move |_, _| {
        let scroll = ScrollHandle::new();
        let viewport = scroll.clone();
        let pending = Rc::new(Cell::new(false));
        let changed = pending.clone();
        let items = match kind {
            QueueKind::Preview => (1..=16).map(|n| format!("Track {n:02}")).collect(),
            QueueKind::Episodes => episodes::EPISODES.iter().map(|e| e.0.to_owned()).collect(),
            QueueKind::Apps => apps::APPS.iter().map(|app| app.0.to_owned()).collect(),
            QueueKind::Backlog => backlog::TASKS.map(str::to_owned).to_vec(),
            QueueKind::Recipe => recipe::STEPS.map(str::to_owned).to_vec(),
            QueueKind::Album => album::PHOTOS.map(str::to_owned).to_vec(),
            QueueKind::Ranking => reorder::SEASONS.map(str::to_owned).to_vec(),
            QueueKind::Tracks => tracks::TRACKS.iter().map(|e| e.0.to_owned()).collect(),
            QueueKind::PlayQueue => songs::SONGS.iter().map(|e| e.0.to_owned()).collect(),
        };
        let mut roving = spatial_examples::options("item");
        let selection = backlog::Selection::default();
        let group = selection.clone();
        if kind == QueueKind::Recipe {
            (roving.key.set)(Some(recipe::STEPS[0].into()));
        }
        let orientation = if matches!(kind, QueueKind::Apps | QueueKind::Album) {
            roving.r#move = Some(Rc::new(spatial_move(None)));
            ReorderOrientation::Grid
        } else {
            ReorderOrientation::Vertical
        };
        let reorder = create_reorder(
            items,
            ReorderOptions {
                slot: "item",
                orientation,
                group: if kind == QueueKind::Backlog {
                    Some(Box::new(move |key| group.group(key)))
                } else {
                    None
                },
                preview: kind.preview(),
                label: Some(Box::new(move |key| Some(kind.title(key).to_owned()))),
                disabled: Some(Box::new(move |key| {
                    kind == QueueKind::Tracks && key == "intro"
                })),
                message: Some(Box::new(move |message| match (kind, message.r#type) {
                    (QueueKind::Tracks, MovePhase::Move) => {
                        format!("{}, track {}.", message.label, message.position)
                    }
                    (QueueKind::PlayQueue, MovePhase::Drop) if message.position == 1 => {
                        format!("{} plays next.", message.label)
                    }
                    _ => reorder_message(message),
                })),
                announce: Some(Box::new(move |_| changed.set(true))),
                create_auto_scroll: DragScroll::Custom(
                    AutoScrollOptions {
                        edge: px(40.),
                        speed: px(if kind == QueueKind::Episodes { 8. } else { 12. }),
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
            selection,
            reorder: Rc::new(RefCell::new(reorder)),
            roving: create_roving_focus(roving),
            rows: HashMap::new(),
            scroll,
            drag: None,
            pending,
            press: None,
        }
    })
}
