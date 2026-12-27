// Adapted from UI SDK's keep-focus-priorities example (Apache-2.0).
use crate::shared::styles;
use gpui::{
    App, ClickEvent, Context, Div, FocusHandle, FontWeight, KeyboardButton, Render, Role, Stateful,
    Window, div, prelude::*, px,
};
use gpui_ui_sdk::{
    focus::keep_focus,
    platform::{AnnounceOptions, announce, prepare_announcements},
};

const PROJECTS: [(&str, &str); 5] = [
    ("Faster checkout", "Payments"),
    ("Saved searches", "Discovery"),
    ("Dark mode", "Design"),
    ("Offline drafts", "Mobile"),
    ("Invoice exports", "Billing"),
];

#[derive(Clone, Copy)]
enum Direction {
    Up,
    Down,
}

impl Direction {
    fn neighbor(self, rank: usize) -> Option<usize> {
        match self {
            Self::Up => rank.checked_sub(1),
            Self::Down => (rank + 1 < PROJECTS.len()).then_some(rank + 1),
        }
    }
}

struct Arrows {
    up: FocusHandle,
    down: FocusHandle,
}

struct Priorities {
    order: [usize; PROJECTS.len()],
    arrows: [Arrows; PROJECTS.len()],
}

impl Priorities {
    fn move_project(
        &mut self,
        project: usize,
        direction: Direction,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(from) = self.order.iter().position(|&id| id == project) else {
            return;
        };
        let Some(to) = direction.neighbor(from) else {
            return;
        };

        self.order.swap(from, to);
        announce(
            format!(
                "{} is now {} of {}.",
                PROJECTS[project].0,
                to + 1,
                self.order.len()
            ),
            AnnounceOptions {
                window: Some(window.window_handle()),
                ..Default::default()
            },
            cx,
        );
        let Arrows { up, down } = &self.arrows[project];
        let continues = direction.neighbor(to).is_some();
        let next = match (direction, continues) {
            (Direction::Up, true) | (Direction::Down, false) => up.clone(),
            (Direction::Down, true) | (Direction::Up, false) => down.clone(),
        };
        keep_focus(move |_, _| Some(next.clone()), window, cx);
        cx.notify();
    }

    fn arrow(
        &self,
        rank: usize,
        project: usize,
        direction: Direction,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let Arrows { up, down } = &self.arrows[project];
        let (name, path, handle) = match direction {
            Direction::Up => ("up", "M12 19V5m-7 7 7-7 7 7", up),
            Direction::Down => ("down", "M12 5v14m-7-7 7 7 7-7", down),
        };
        let label = format!("Move {} {name}", PROJECTS[project].0);
        let selector = label.clone();
        let c = styles::colors();
        let arrow = div()
            .id(label.clone())
            .debug_selector(move || selector)
            .role(Role::Button)
            .aria_label(label)
            .flex_none()
            .flex()
            .size(px(28.))
            .items_center()
            .justify_center()
            .rounded_md()
            .bg(c.surface_1)
            .border_1()
            .child(styles::Icon(path, 16.));
        if direction.neighbor(rank).is_none() {
            return arrow
                .border_color(c.tint)
                .text_color(c.muted)
                .a11y_synthetic_children(|builder| builder.parent_node().set_disabled());
        }
        let pointer = handle.clone();
        arrow
            .track_focus(handle)
            .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| pointer.focus(window, cx))
            .tab_stop(true)
            .border_color(c.line)
            .text_color(c.ink)
            .hover(move |style| style.bg(c.tint))
            .focus_visible(move |style| style.border_2().border_color(c.ink))
            .on_key_down(cx.listener(move |this, event: &gpui::KeyDownEvent, window, cx| {
                if event.keystroke.key == "enter"
                    && !event.keystroke.modifiers.modified()
                    && !window.default_prevented()
                {
                    if !event.is_held {
                        this.move_project(project, direction, window, cx);
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                }
            }))
            .on_click(cx.listener(move |this, event, window, cx| {
                if !matches!(event, ClickEvent::Keyboard(key) if key.button == KeyboardButton::Enter) {
                    this.move_project(project, direction, window, cx);
                }
            }))
    }
}

impl Render for Priorities {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = styles::colors();
        div()
            .id("quarter-priorities")
            .role(Role::List)
            .aria_label("Priorities for this quarter")
            .w_full()
            .flex()
            .flex_col()
            .rounded_lg()
            .bg(c.surface_1)
            .shadow_sm()
            .children(self.order.iter().enumerate().map(|(rank, &project)| {
                let (name, team) = PROJECTS[project];
                styles::row()
                    .id(name)
                    .role(Role::ListItem)
                    .h(px(56.))
                    .gap_1()
                    .px_3()
                    .when(rank > 0, |row| row.border_t_1().border_color(c.tint))
                    .child(
                        styles::hint()
                            .w(px(20.))
                            .flex_none()
                            .child((rank + 1).to_string()),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .truncate()
                                    .child(name),
                            )
                            .child(styles::hint().truncate().child(team)),
                    )
                    .child(self.arrow(rank, project, Direction::Up, cx))
                    .child(self.arrow(rank, project, Direction::Down, cx))
            }))
            .child(prepare_announcements(window, cx))
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| Priorities {
        order: std::array::from_fn(|index| index),
        arrows: std::array::from_fn(|_| Arrows {
            up: cx.focus_handle().tab_stop(true),
            down: cx.focus_handle().tab_stop(true),
        }),
    })
}
