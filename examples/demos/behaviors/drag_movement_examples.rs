use crate::shared::styles;
use gpui::{
    App, Bounds, Context, Entity, FocusHandle, Pixels, Point, Render, ScrollHandle, Subscription,
    Window, canvas, div, prelude::*, px,
};
use gpui_ui_sdk::{
    checkbox::{Checkbox, CheckboxIndicator},
    drag_and_drop::{
        AutoScroll, AutoScrollOptions, BindDragOptions, DragBinding, DragEnd, MoveKeyResult,
        Reorder, ReorderInput, ReorderOptions, ReorderOrientation, ScrollTarget, Transfer,
        TransferLists, TransferOptions, create_auto_scroll, create_reorder, create_transfer,
    },
};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Example {
    Ranking,
    Album,
    Backlog,
    Steps,
    Tracks,
    Queue,
    Apps,
    Form,
    Packing,
    Board,
    Columns,
    Meals,
    Teams,
    Week,
    UpNext,
}

impl Example {
    fn entries(self) -> &'static [(&'static str, &'static [&'static str])] {
        match self {
            Self::Ranking => &[(
                "Favorite seasons",
                &["Spring", "Summer", "Autumn", "Winter"],
            )],
            Self::Album => &[(
                "Album",
                &[
                    "Dawn", "Dune", "Fern", "Fjord", "Glacier", "Harbor", "Mesa", "Reef",
                ],
            )],
            Self::Backlog => &[(
                "Backlog",
                &[
                    "Login page",
                    "Search",
                    "Dark mode",
                    "Exports",
                    "Billing",
                    "Onboarding",
                ],
            )],
            Self::Steps => &[(
                "Recipe",
                &[
                    "Boil water",
                    "Add pasta",
                    "Make the sauce",
                    "Drain",
                    "Serve",
                ],
            )],
            Self::Tracks => &[("Tracks", &["Intro", "Tides", "Ember", "Static"])],
            Self::Queue => &[(
                "Play queue",
                &[
                    "Slow Morning",
                    "Paper Boats",
                    "Night Bus Home",
                    "Salt and Honey",
                    "Open Windows",
                    "Kite Weather",
                ],
            )],
            Self::Apps => &[(
                "Home screen",
                &[
                    "Mail", "Calendar", "Photos", "Camera", "Maps", "Weather", "Clock", "Notes",
                    "Music", "Messages", "Files", "Settings",
                ],
            )],
            Self::Form => &[(
                "Form builder",
                &["Full name", "Email", "Phone", "Preferred date", "Notes"],
            )],
            Self::Packing => &[
                ("Closet", &["Jacket", "Boots", "Scarf"]),
                ("Bag", &["Passport", "Charger"]),
            ],
            Self::Board => &[
                ("To do", &["Search", "Billing", "Login"]),
                ("Doing", &["Docs"]),
                ("Done", &["Icons"]),
            ],
            Self::Columns => &[
                ("Shown", &["Name", "Role", "Team", "Status"]),
                ("Hidden", &["City", "Joined"]),
            ],
            Self::Meals => &[
                ("Mon", &["Tomato soup", "Greek salad"]),
                ("Tue", &["Bean tacos"]),
                ("Wed", &[]),
                ("Thu", &["Veggie curry", "Lemon pasta"]),
                ("Fri", &["Pizza night"]),
            ],
            Self::Teams => &[
                ("Unassigned", &["Ana", "Ben", "Emi", "Finn"]),
                ("Design", &["Chloe", "Dev"]),
                ("Support", &["Gus"]),
            ],
            Self::Week => &[
                (
                    "Mon",
                    &["Water the plants", "Team standup", "Plan the menu"],
                ),
                (
                    "Tue",
                    &["Call the plumber", "Swim practice", "Send the report"],
                ),
                ("Wed", &["Grocery run", "Piano lesson", "Laundry"]),
                ("Thu", &["Dentist", "Pay the bills", "Clean the kitchen"]),
                ("Fri", &["Movie night"]),
                ("Sat", &["Farmers market", "Bike ride"]),
                ("Sun", &["Meal prep"]),
            ],
            Self::UpNext => &[(
                "Up next",
                &[
                    "Bread for Beginners",
                    "How Maps Get Made",
                    "A Short History of Tea",
                    "Why Cats Purr",
                    "The Night Sky in Winter",
                    "Gardening on a Balcony",
                    "Learning to Whistle",
                    "The Story of the Bicycle",
                    "Soup Season",
                    "How Bridges Stay Up",
                    "Birds You Hear at Dawn",
                    "Fixing a Wobbly Chair",
                    "The Color Blue",
                    "Trains Across the Mountains",
                    "Pickles, Explained",
                    "A Field Guide to Clouds",
                ],
            )],
        }
    }

    fn grid(self) -> bool {
        matches!(self, Self::Album | Self::Apps)
    }

    fn scroll(self) -> bool {
        matches!(self, Self::Week | Self::UpNext)
    }
}

enum Movement {
    Reorder(Reorder),
    Transfer(Transfer),
}

impl Movement {
    fn lists(&mut self, kind: Example) -> TransferLists {
        match self {
            Self::Reorder(controller) => {
                vec![(kind.entries()[0].0.into(), controller.order().to_vec())]
            }
            Self::Transfer(controller) => controller.lists().to_vec(),
        }
    }

    fn moving(&self, item: &str) -> bool {
        match self {
            Self::Reorder(controller) => controller.moving(item),
            Self::Transfer(controller) => controller.moving(item),
        }
    }

    fn key(&mut self, kind: Example, event: &gpui::KeyDownEvent, item: &str) -> MoveKeyResult {
        match self {
            Self::Reorder(controller) => {
                controller.keydown(event, item, false, if kind.grid() { 3 } else { 1 })
            }
            Self::Transfer(controller) => controller.keydown(event, item, false),
        }
    }

    fn grab(&mut self, item: &str) -> bool {
        match self {
            Self::Reorder(controller) => controller.grab(item, ReorderInput::Pointer),
            Self::Transfer(controller) => controller.grab(item, ReorderInput::Pointer),
        }
    }

    fn place(&mut self, point: Point<Pixels>, lists: &TransferLists, geometry: &Geometry) {
        match self {
            Self::Reorder(controller) => {
                controller.pointer_position(
                    point,
                    false,
                    lists[0]
                        .1
                        .iter()
                        .filter_map(|item| geometry.rows.get(item).map(|bounds| (item, *bounds))),
                );
            }
            Self::Transfer(controller) => {
                controller.pointer_position(
                    point,
                    lists.iter().filter_map(|(list, _)| {
                        geometry.lists.get(list).map(|bounds| (list, *bounds))
                    }),
                    |item| geometry.rows.get(item).copied(),
                );
            }
        }
    }

    fn finish(&mut self, drop_now: bool) {
        match self {
            Self::Reorder(controller) => {
                if drop_now {
                    controller.drop();
                } else {
                    controller.cancel();
                }
            }
            Self::Transfer(controller) => {
                if drop_now {
                    controller.drop();
                } else {
                    controller.cancel();
                }
            }
        }
    }

    fn announcement(&self) -> Option<&str> {
        match self {
            Self::Reorder(controller) => controller.announcement(),
            Self::Transfer(controller) => controller.announcement(),
        }
    }
}

#[derive(Default)]
struct Geometry {
    rows: HashMap<String, Bounds<Pixels>>,
    lists: HashMap<String, Bounds<Pixels>>,
}

struct MovementDemo {
    kind: Example,
    movement: Movement,
    selected: Rc<RefCell<Vec<String>>>,
    focus: HashMap<String, FocusHandle>,
    geometry: Rc<RefCell<Geometry>>,
    binding: DragBinding,
    _activation: Subscription,
    active: Option<String>,
    scroll: ScrollHandle,
    columns: HashMap<String, ScrollHandle>,
    autoscroll: Option<AutoScroll>,
    pointer: Point<Pixels>,
}

impl MovementDemo {
    fn place(&mut self, pointer: Point<Pixels>) {
        let lists = self.movement.lists(self.kind);
        self.movement
            .place(pointer, &lists, &self.geometry.borrow());
    }

    fn scroll_targets(&self, pointer: Point<Pixels>) -> Vec<ScrollTarget> {
        let mut targets = self
            .columns
            .values()
            .enumerate()
            .filter(|(_, handle)| handle.bounds().contains(&pointer))
            .map(|(index, handle)| ScrollTarget {
                id: index + 1,
                handle: handle.clone(),
                inset: Default::default(),
            })
            .collect::<Vec<_>>();
        targets.push(ScrollTarget {
            id: 0,
            handle: self.scroll.clone(),
            inset: Default::default(),
        });
        targets
    }
}

impl Render for MovementDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let kind = self.kind;
        let lists = self.movement.lists(kind);
        let mut display = styles::row()
            .id("drag-movement")
            .debug_selector(|| "drag-movement".to_owned())
            .items_start();
        for (name, order) in lists {
            let measure = self.geometry.clone();
            let key = name.clone();
            let mut panel = styles::stack()
                .id(name.clone())
                .relative()
                .w(px(140.))
                .flex_shrink_0()
                .child(name.clone())
                .child(
                    canvas(
                        move |bounds, _, _| {
                            measure.borrow_mut().lists.insert(key, bounds);
                        },
                        |_, (), _, _| {},
                    )
                    .absolute()
                    .size_full(),
                );
            let mut rows = Vec::new();
            for (position, item) in order.into_iter().enumerate() {
                let focus = self.focus[&item].clone();
                let keyboard_focus = focus.clone();
                let selected = self.selected.borrow().contains(&item);
                let geometry = self.geometry.clone();
                let measure_key = item.clone();
                let press_key = item.clone();
                let keydown_key = item.clone();
                let binding = self.binding.clone();
                let state = cx.weak_entity();
                let moving = self.movement.moving(&item);
                let mut row = div()
                    .id(item.clone())
                    .role(gpui::Role::Button)
                    .aria_label(item.clone())
                    .aria_selected(selected)
                    .relative()
                    .track_focus(&focus)
                    .tab_stop(true)
                    .min_h(px(32.))
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .p_1()
                    .when(moving || selected, |element| element.bg(colors.surface_2))
                    .child(item.clone())
                    .child(
                        canvas(
                            move |bounds, _, _| {
                                geometry.borrow_mut().rows.insert(measure_key, bounds);
                            },
                            |_, (), _, _| {},
                        )
                        .absolute()
                        .size_full(),
                    )
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                            if window.default_prevented() {
                                return;
                            }
                            focus.focus(window, cx);
                            if matches!(kind, Example::Backlog | Example::Teams)
                                && event.modifiers.shift
                            {
                                let mut selected = this.selected.borrow_mut();
                                if let Some(index) =
                                    selected.iter().position(|item| item == &press_key)
                                {
                                    selected.remove(index);
                                } else {
                                    selected.push(press_key.clone());
                                }
                                cx.notify();
                            } else if binding.press(event) {
                                this.active = Some(press_key.clone());
                            }
                        }),
                    )
                    .on_key_down(cx.listener(move |this, event, window, cx| {
                        if !keyboard_focus.is_focused(window) {
                            return;
                        }
                        let result = this.movement.key(kind, event, &keydown_key);
                        result.apply(window, cx);
                        if result != MoveKeyResult::Unhandled {
                            cx.notify();
                        }
                    }));
                if kind == Example::Backlog {
                    let selection = state.clone();
                    let key = item.clone();
                    row = row.child(
                        div()
                            .id("group-select")
                            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                                cx.stop_propagation()
                            })
                            .child(
                                Checkbox::new()
                                    .checked(selected)
                                    .aria_label(format!("Select {item}"))
                                    .map(styles::checkbox)
                                    .child(
                                        CheckboxIndicator::new()
                                            .map(styles::checkbox_indicator)
                                            .child(styles::check_icon()),
                                    )
                                    .on_checked_change(move |checked, _, _, cx| {
                                        let _ = selection.update(cx, |this, cx| {
                                            let mut selected = this.selected.borrow_mut();
                                            selected.retain(|item| item != &key);
                                            if *checked == true.into() {
                                                selected.push(key.clone());
                                            }
                                            cx.notify();
                                        });
                                    }),
                            ),
                    );
                }
                if kind == Example::Steps {
                    row = row.children([(-1, "Up"), (1, "Down")].map(|(delta, label)| {
                        let state = state.clone();
                        let item = item.clone();
                        div()
                            .id(label)
                            .role(gpui::Role::Button)
                            .aria_label(label)
                            .child(label)
                            .on_click(move |_, window, cx| {
                                let _ = state.update(cx, |this, cx| {
                                    if let Movement::Reorder(reorder) = &mut this.movement {
                                        reorder.r#move(
                                            &item,
                                            position.saturating_add_signed(delta),
                                            window,
                                            cx,
                                        );
                                        cx.notify();
                                    }
                                });
                            })
                    }));
                }
                rows.push(row);
            }
            if kind.grid() {
                let mut rows = rows.into_iter().peekable();
                while rows.peek().is_some() {
                    panel = panel.child(styles::row().children(rows.by_ref().take(3)));
                }
            } else {
                let rows = styles::stack()
                    .id(format!("move-rows-{name}"))
                    .children(rows);
                panel = panel.child(rows.when_some(self.columns.get(&name), |rows, handle| {
                    rows.h(px(96.)).overflow_y_scroll().track_scroll(handle)
                }));
            }
            display = display.child(panel);
        }
        if kind.scroll() {
            display = display.track_scroll(&self.scroll);
            display = if kind == Example::Week {
                display.overflow_x_scroll()
            } else {
                display.max_h(px(280.)).overflow_y_scroll()
            };
        }
        let mut shell = styles::stack()
            .child(display)
            .child(self.binding.listener());
        if let Some(message) = self.movement.announcement() {
            shell = shell.child(
                div()
                    .id("move-announcement")
                    .role(gpui::Role::Status)
                    .aria_label(message.to_owned())
                    .child(message.to_owned()),
            );
        }
        shell
    }
}

pub(crate) fn open(kind: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |window, cx| {
        let lists: TransferLists = kind
            .entries()
            .iter()
            .map(|(name, items)| {
                (
                    (*name).to_owned(),
                    items.iter().map(|item| (*item).to_owned()).collect(),
                )
            })
            .collect();
        let selected = Rc::new(RefCell::new(Vec::<String>::new()));
        let group = selected.clone();
        let group = matches!(kind, Example::Backlog | Example::Teams).then(|| {
            Box::new(move |item: &str| {
                let selected = group.borrow();
                if selected.iter().any(|selected| selected == item) {
                    selected.clone()
                } else {
                    Vec::new()
                }
            }) as Box<dyn Fn(&str) -> Vec<String>>
        });
        let focus = lists
            .iter()
            .flat_map(|(_, items)| items)
            .map(|item| (item.clone(), cx.focus_handle().tab_stop(true)))
            .collect();
        let movement = if lists.len() == 1 {
            Movement::Reorder(create_reorder(
                lists[0].1.clone(),
                ReorderOptions {
                    group,
                    orientation: if kind.grid() {
                        ReorderOrientation::Grid
                    } else {
                        ReorderOrientation::Vertical
                    },
                    disabled: (kind == Example::Queue).then(|| {
                        Box::new(|item: &str| item == "Slow Morning") as Box<dyn Fn(&str) -> bool>
                    }),
                    ..Default::default()
                },
            ))
        } else {
            Movement::Transfer(
                create_transfer(
                    lists,
                    TransferOptions {
                        group,
                        disabled: (kind == Example::Board).then(|| {
                            Box::new(|item: &str| item == "Billing") as Box<dyn Fn(&str) -> bool>
                        }),
                        ..Default::default()
                    },
                )
                .with_accepts_in(move |lists, item, target| {
                    if kind == Example::Columns {
                        return item != "Name" || target == "Shown";
                    }
                    if kind == Example::Meals || (kind == Example::Board && target == "Doing") {
                        return lists.iter().any(|(name, items)| {
                            name == target
                                && items.iter().filter(|key| key.as_str() != item).count() < 2
                        });
                    }
                    true
                }),
            )
        };
        let scroll = ScrollHandle::new();
        let columns = if kind == Example::Week {
            kind.entries()
                .iter()
                .map(|(name, _)| ((*name).to_owned(), ScrollHandle::new()))
                .collect()
        } else {
            HashMap::new()
        };
        let scroll_view: gpui::WeakEntity<MovementDemo> = cx.weak_entity();
        let hit_view = scroll_view.clone();
        let autoscroll = kind.scroll().then(|| {
            create_auto_scroll(AutoScrollOptions {
                on_scroll: Some(Rc::new(move |_, window, _| {
                    let view = scroll_view.clone();
                    window.on_next_frame(move |_, cx| {
                        let _ = view.update(cx, |this, cx| {
                            this.place(this.pointer);
                            cx.notify();
                        });
                    });
                })),
                ..Default::default()
            })
            .with_hit_path(move |pointer, _, cx| {
                let view = hit_view.upgrade()?;
                Some(view.read(cx).scroll_targets(pointer))
            })
        });
        let (binding, activation) = DragBinding::for_view(
            BindDragOptions {
                threshold: px(5.),
                cancel_on_escape: true,
                ..Default::default()
            },
            window,
            cx,
            |this: &mut MovementDemo, _, _, _| {
                this.active
                    .as_deref()
                    .is_some_and(|active| this.movement.grab(active))
            },
            |this, sample, window, cx| {
                this.pointer = sample.event.position;
                this.place(this.pointer);
                if let Some(autoscroll) = &this.autoscroll {
                    autoscroll.update(
                        this.pointer,
                        Some(this.scroll_targets(this.pointer)),
                        window,
                    );
                }
                cx.notify();
            },
            |this, end, _, cx| {
                if let Some(autoscroll) = &this.autoscroll {
                    autoscroll.stop();
                }
                this.movement.finish(matches!(end, DragEnd::Released(_)));
                this.active = None;
                cx.notify();
            },
        );
        MovementDemo {
            kind,
            movement,
            selected,
            focus,
            binding,
            _activation: activation,
            geometry: Rc::new(RefCell::new(Geometry::default())),
            active: None,
            scroll,
            columns,
            autoscroll,
            pointer: Point::default(),
        }
    })
}
