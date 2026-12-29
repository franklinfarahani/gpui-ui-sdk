use super::{Question, actions, button};
use gpui::{App, Entity, FocusHandle, Role, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    dialog::{AlertDialogOptions, create_confirm},
    overlays::create_overlays,
};
use std::{future::Future, pin::Pin, rc::Rc};

pub(crate) const PROJECTS: [&str; 3] = ["Acme", "Globex", "Initech"];
pub(crate) const CONSEQUENCE: &str =
    "The project and its files will be deleted for everyone on your team.";

type Answer = Pin<Box<dyn Future<Output = bool>>>;

fn control(
    label: &'static str,
    accessible: impl Into<gpui::SharedString>,
    focus: FocusHandle,
    activate: impl Fn(&mut Window, &mut App) + 'static,
) -> gpui::Stateful<gpui::Div> {
    let activate = Rc::new(activate);
    let on_enter = activate.clone();
    button(label, false)
        .id(&focus)
        .track_focus(&focus)
        .tab_index(0)
        .role(Role::Button)
        .aria_label(accessible)
        .on_key_down(move |event, window, cx| {
            if event.keystroke.key == "enter"
                && !event.is_held
                && !event.keystroke.modifiers.modified()
                && !window.default_prevented()
            {
                window.prevent_default();
                cx.stop_propagation();
                on_enter(window, cx);
            }
        })
        .on_click(move |event, window, cx| {
            if !window.default_prevented()
                && !matches!(event, gpui::ClickEvent::Keyboard(click)
                    if click.button == gpui::KeyboardButton::Enter)
            {
                activate(window, cx);
            }
        })
}

#[derive(Clone)]
pub(crate) struct Projects {
    rows: Entity<[bool; 3]>,
    buttons: [FocusHandle; 3],
    reset: FocusHandle,
}

impl Projects {
    pub(crate) fn new(cx: &mut App) -> Self {
        Self {
            rows: cx.new(|_| [true; 3]),
            buttons: PROJECTS.map(|_| cx.focus_handle().tab_stop(true)),
            reset: cx.focus_handle().tab_stop(true),
        }
    }

    pub(crate) fn render(
        &self,
        ask: impl Fn(&'static str, &mut Window, &mut App) -> Answer + Clone + 'static,
        removed: impl Fn(&'static str) + Clone + 'static,
        cx: &App,
    ) -> gpui::Div {
        let displayed = *self.rows.read(cx);
        let mut list = div()
            .id("projects")
            .flex()
            .flex_col()
            .gap_2()
            .role(Role::List)
            .aria_label("Projects");
        for (index, name) in PROJECTS.into_iter().enumerate() {
            if !displayed[index] {
                continue;
            }
            let ask = ask.clone();
            let removed = removed.clone();
            let projects = self.clone();
            list = list.child(
                div()
                    .id(name)
                    .role(Role::ListItem)
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(name)
                    .child(control(
                        "Delete",
                        format!("Delete {name}"),
                        self.buttons[index].clone(),
                        move |window, cx| {
                            let answer = ask(name, window, cx);
                            let projects = projects.clone();
                            let removed = removed.clone();
                            window
                                .spawn(cx, async move |cx| {
                                    if answer.await {
                                        let _ = cx.update(|window, cx| {
                                            let mut rows = *projects.rows.read(cx);
                                            rows[index] = false;
                                            let next = ((index + 1)..rows.len())
                                                .chain((0..index).rev())
                                                .find(|&row| rows[row]);
                                            next.map_or(&projects.reset, |next| {
                                                &projects.buttons[next]
                                            })
                                            .focus(window, cx);
                                            projects.rows.write(cx, rows);
                                            window.refresh();
                                            removed(name);
                                        });
                                    }
                                })
                                .detach();
                        },
                    )),
            );
        }
        let rows = self.rows.clone();
        div()
            .w(px(240.))
            .flex()
            .flex_col()
            .items_start()
            .gap_3()
            .child(control(
                "Reset Projects",
                "Reset Projects",
                self.reset.clone(),
                move |window, cx| {
                    rows.write(cx, [true; 3]);
                    window.refresh();
                },
            ))
            .child(list.w_full())
            .when(!displayed.into_iter().any(|visible| visible), |el| {
                el.child("All projects deleted.")
            })
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let (confirm, alert, projects) = window
        .use_state(cx, |window, cx| {
            let confirm = create_confirm::<&'static str>(Some(create_overlays()));
            let alert = Question::new(
                AlertDialogOptions {
                    controller: Some(confirm.controller.clone()),
                    ..Default::default()
                },
                window,
                cx,
            );
            (confirm, Rc::new(alert), Projects::new(cx))
        })
        .read(cx)
        .clone();
    let rows = projects.render(
        move |name, window, cx| Box::pin(confirm.ask(Some(name), None, window, cx)),
        |_| {},
        cx,
    );
    let content = alert.surface(window, cx, |payload, _, _| {
        alert
            .shell(
                format!("Delete {}?", payload.payload.unwrap_or_default()),
                CONSEQUENCE,
            )
            .child(
                actions()
                    .child(alert.cancel("Cancel"))
                    .child(alert.answer("Delete")),
            )
    });
    div()
        .child(rows)
        .children(alert.backdrop())
        .children(content)
}
