use crate::shared::styles;
use gpui::{
    App, Bounds, Context, Entity, FocusHandle, Pixels, Point, Render, Subscription, Window, canvas,
    div, prelude::*, px,
};
use gpui_ui_sdk::{
    checkbox::{Checkbox, CheckboxIndicator},
    drag_and_drop::{
        BindDragOptions, DragBinding, DragEnd, MoveKeyResult, Reorder, ReorderInput,
        ReorderOptions, ReorderOrientation, create_reorder,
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
}

impl Example {
    fn entry(self) -> (&'static str, &'static [&'static str]) {
        match self {
            Self::Ranking => (
                "Favorite seasons",
                &["Spring", "Summer", "Autumn", "Winter"],
            ),
            Self::Album => (
                "Album",
                &[
                    "Dawn", "Dune", "Fern", "Fjord", "Glacier", "Harbor", "Mesa", "Reef",
                ],
            ),
            Self::Backlog => (
                "Backlog",
                &[
                    "Login page",
                    "Search",
                    "Dark mode",
                    "Exports",
                    "Billing",
                    "Onboarding",
                ],
            ),
            Self::Steps => (
                "Recipe",
                &[
                    "Boil water",
                    "Add pasta",
                    "Make the sauce",
                    "Drain",
                    "Serve",
                ],
            ),
            Self::Tracks => ("Tracks", &["Intro", "Tides", "Ember", "Static"]),
            Self::Queue => (
                "Play queue",
                &[
                    "Slow Morning",
                    "Paper Boats",
                    "Night Bus Home",
                    "Salt and Honey",
                    "Open Windows",
                    "Kite Weather",
                ],
            ),
            Self::Apps => (
                "Home screen",
                &[
                    "Mail", "Calendar", "Photos", "Camera", "Maps", "Weather", "Clock", "Notes",
                    "Music", "Messages", "Files", "Settings",
                ],
            ),
            Self::Form => (
                "Form builder",
                &["Full name", "Email", "Phone", "Preferred date", "Notes"],
            ),
        }
    }

    fn grid(self) -> bool {
        matches!(self, Self::Album | Self::Apps)
    }
}

struct MovementDemo {
    kind: Example,
    movement: Reorder,
    selected: Rc<RefCell<Vec<String>>>,
    focus: HashMap<String, FocusHandle>,
    geometry: Rc<RefCell<HashMap<String, Bounds<Pixels>>>>,
    binding: DragBinding,
    _activation: Subscription,
    active: Option<String>,
}

impl MovementDemo {
    fn place(&mut self, pointer: Point<Pixels>) {
        let order = self.movement.order().to_vec();
        let geometry = self.geometry.borrow();
        self.movement.pointer_position(
            pointer,
            false,
            order
                .iter()
                .filter_map(|item| geometry.get(item).map(|bounds| (item, *bounds))),
        );
    }
}

impl Render for MovementDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let kind = self.kind;
        let (name, _) = kind.entry();
        let order = self.movement.order().to_vec();
        let display = styles::row()
            .id("drag-movement")
            .debug_selector(|| "drag-movement".to_owned())
            .items_start();
        let mut panel = styles::stack()
            .id(name)
            .relative()
            .w(px(140.))
            .flex_shrink_0()
            .child(name);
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
                            geometry.borrow_mut().insert(measure_key, bounds);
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
                        if kind == Example::Backlog && event.modifiers.shift {
                            let mut selected = this.selected.borrow_mut();
                            if let Some(index) = selected.iter().position(|item| item == &press_key)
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
                    let result = this.movement.keydown(
                        event,
                        &keydown_key,
                        false,
                        if kind.grid() { 3 } else { 1 },
                    );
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
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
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
                                this.movement.r#move(
                                    &item,
                                    position.saturating_add_signed(delta),
                                    window,
                                    cx,
                                );
                                cx.notify();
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
            panel = panel.child(rows);
        }
        let mut shell = styles::stack()
            .child(display.child(panel))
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
        let (_, items) = kind.entry();
        let order = items
            .iter()
            .map(|item| (*item).to_owned())
            .collect::<Vec<_>>();
        let selected = Rc::new(RefCell::new(Vec::<String>::new()));
        let group = selected.clone();
        let group = (kind == Example::Backlog).then(|| {
            Box::new(move |item: &str| {
                let selected = group.borrow();
                if selected.iter().any(|selected| selected == item) {
                    selected.clone()
                } else {
                    Vec::new()
                }
            }) as Box<dyn Fn(&str) -> Vec<String>>
        });
        let focus = order
            .iter()
            .map(|item| (item.clone(), cx.focus_handle().tab_stop(true)))
            .collect();
        let movement = create_reorder(
            order,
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
        );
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
                    .is_some_and(|active| this.movement.grab(active, ReorderInput::Pointer))
            },
            |this, sample, _, cx| {
                this.place(sample.event.position);
                cx.notify();
            },
            |this, end, _, cx| {
                if matches!(end, DragEnd::Released(_)) {
                    this.movement.drop();
                } else {
                    this.movement.cancel();
                }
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
            geometry: Rc::default(),
            active: None,
        }
    })
}
