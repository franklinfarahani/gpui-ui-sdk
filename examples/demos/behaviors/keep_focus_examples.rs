// Adapted from UI SDK's keep-focus and keep-focus-todo examples (Apache-2.0).
use crate::shared::styles;
use gpui::{
    App, ClickEvent, Context, Entity, FocusHandle, KeyboardButton, MouseButton, Render, Role,
    Toggled, Window, div, prelude::*, px,
};
use gpui_ui_sdk::focus::keep_focus;

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum Example {
    Checklist,
    Todo,
}

const CHECKLIST: [&str; 3] = ["Write the intro", "Add examples", "Fix the links"];
const TODOS: [(&str, &str); 5] = [
    ("Book train tickets", "Today"),
    ("Water the plants", "Today"),
    ("Reply to Dana", "Tomorrow"),
    ("Renew library card", "Friday"),
    ("Call the dentist", "Monday"),
];

struct Board {
    example: Example,
    keep: bool,
    option: FocusHandle,
    done: Vec<usize>,
    // A task has a distinct native control in each list.
    tasks: Vec<[FocusHandle; 2]>,
}

impl Board {
    fn toggle(&mut self, task: usize, window: &Window, cx: &mut Context<Self>) {
        let finished = !self.done.contains(&task);
        if finished {
            self.done.push(task);
        } else {
            self.done.retain(|&id| id != task);
        }
        if self.keep {
            let target = self.tasks[task][usize::from(finished)].clone();
            keep_focus(move |_, _| Some(target.clone()), window, cx);
        }
        cx.notify();
    }

    fn control(&self, task: Option<usize>, cx: &Context<Self>) -> impl IntoElement + use<> {
        let c = styles::colors();
        let todo = self.example == Example::Todo;
        let checked = task.map_or(self.keep, |id| self.done.contains(&id));
        let handle = task.map_or(&self.option, |id| &self.tasks[id][usize::from(checked)]);
        let label = match task {
            None => "Keep focus on the task",
            Some(id) if todo => TODOS[id].0,
            Some(id) => CHECKLIST[id],
        };
        let checkbox = todo || task.is_none();
        let pointer = handle.clone();
        div()
            .id(label)
            .debug_selector(move || label.to_owned())
            .role(if checkbox {
                Role::CheckBox
            } else {
                Role::Button
            })
            .aria_label(label)
            .aria_toggled(Toggled::from(checked))
            .track_focus(handle)
            .tab_stop(true)
            .flex()
            .items_center()
            .min_w_0()
            .flex_1()
            .h_full()
            .gap(px(10.))
            .px_2()
            .rounded_md()
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(move |style| style.border_color(c.ink))
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                pointer.focus(window, cx)
            })
            .when_some(task, |el, id| {
                el.on_key_down(
                    cx.listener(move |this, event: &gpui::KeyDownEvent, window, cx| {
                        if event.keystroke.key == "enter"
                            && !event.keystroke.modifiers.modified()
                            && !window.default_prevented()
                        {
                            if !event.is_held {
                                this.toggle(id, window, cx);
                            }
                            window.prevent_default();
                            cx.stop_propagation();
                        }
                    }),
                )
            })
            .on_click(cx.listener(move |this, event, window, cx| {
                if matches!(event, ClickEvent::Keyboard(key) if key.button == KeyboardButton::Enter)
                {
                    return;
                }
                if let Some(id) = task {
                    this.toggle(id, window, cx);
                } else {
                    this.keep = !this.keep;
                    cx.notify();
                }
            }))
            .when(checkbox, |el| {
                el.child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(18.))
                        .rounded_md()
                        .border_1()
                        .border_color(c.line)
                        .bg(c.surface_1)
                        .when(checked, |mark| {
                            mark.bg(c.ink)
                                .border_color(c.ink)
                                .text_color(c.paper)
                                .child(styles::Icon("M4 12l5 5L20 6", 14.))
                        }),
                )
            })
            .child(
                div()
                    .truncate()
                    .when(checked && task.is_some(), |text| {
                        text.text_color(c.muted).line_through()
                    })
                    .child(label),
            )
    }

    fn section(&self, finished: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        let c = styles::colors();
        let todo = self.example == Example::Todo;
        let title = match (todo, finished) {
            (_, true) => "Done",
            (true, false) => "To Do",
            (false, false) => "To do",
        };
        let shown = if todo && finished {
            self.done.clone()
        } else {
            (0..self.tasks.len())
                .filter(|id| self.done.contains(id) == finished)
                .collect()
        };
        div()
            .flex()
            .flex_col()
            .gap(px(1.))
            .min_w_0()
            .when(!todo, |el| {
                el.flex_1()
                    .p(px(5.))
                    .min_h(px(141.))
                    .bg(c.surface_1)
                    .rounded_lg()
                    .shadow_sm()
            })
            .child(
                div()
                    .id(("heading", finished as usize))
                    .role(Role::Heading)
                    .flex()
                    .items_center()
                    .h(px(32.))
                    .px_2()
                    .gap_2()
                    .text_xs()
                    .text_color(c.muted)
                    .child(title)
                    .when(todo, |el| el.child(shown.len().to_string())),
            )
            .child(
                div()
                    .id(title)
                    .role(Role::List)
                    .aria_label(title)
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .children(shown.iter().map(|&id| {
                        div()
                            .id(id)
                            .role(Role::ListItem)
                            .flex()
                            .items_center()
                            .h(px(if todo { 36. } else { 32. }))
                            .rounded_md()
                            .hover(move |style| style.bg(c.tint))
                            .child(self.control(Some(id), cx))
                            .when(todo, |row| {
                                row.gap_2().child(
                                    div()
                                        .flex_none()
                                        .pr_2()
                                        .text_xs()
                                        .text_color(c.muted)
                                        .child(TODOS[id].1),
                                )
                            })
                    })),
            )
            .when(todo && shown.is_empty(), |el| {
                el.child(
                    div()
                        .flex()
                        .items_center()
                        .h(px(36.))
                        .px_2()
                        .text_color(c.muted)
                        .child(if finished {
                            "Nothing done yet."
                        } else {
                            "All done."
                        }),
                )
            })
    }
}

impl Render for Board {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = styles::colors();
        let todo = self.example == Example::Todo;
        div()
            .flex()
            .w_full()
            .flex_col()
            .gap_3()
            .text_sm()
            .text_color(c.ink)
            .when(!todo, |board| {
                board.child(div().flex().h(px(32.)).child(self.control(None, cx)))
            })
            .child(
                div()
                    .flex()
                    .gap_3()
                    .when(todo, |el| {
                        el.flex_col()
                            .gap_2()
                            .min_h(px(320.))
                            .p_2()
                            .rounded_lg()
                            .bg(c.surface_1)
                            .shadow_sm()
                    })
                    .child(self.section(false, cx))
                    .child(self.section(true, cx)),
            )
    }
}

pub(crate) fn open(example: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |_, cx| {
        let todo = example == Example::Todo;
        let count = if todo { TODOS.len() } else { CHECKLIST.len() };
        Board {
            example,
            keep: true,
            option: cx.focus_handle().tab_stop(true),
            done: if todo { vec![1] } else { vec![] },
            tasks: (0..count)
                .map(|_| std::array::from_fn(|_| cx.focus_handle().tab_stop(true)))
                .collect(),
        }
    })
}
