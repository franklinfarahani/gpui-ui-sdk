// Adapted from UI SDK's keep-focus-stages example (Apache-2.0).
use crate::shared::styles;
use gpui::{
    App, ClickEvent, Context, FocusHandle, FontWeight, IntoElement, KeyDownEvent, KeyboardButton,
    MouseButton, Render, Role, Window, div, prelude::*, px,
};
use gpui_ui_sdk::{
    focus::keep_focus,
    platform::{AnnounceOptions, announce, prepare_announcements},
};

const STAGES: [&str; 3] = ["Applied", "Interview", "Offer"];
const PEOPLE: [(&str, &str, usize); 5] = [
    ("Amara", "Designer", 0),
    ("Diego", "Analyst", 1),
    ("Lena", "Support lead", 0),
    ("Noah", "Developer", 2),
    ("Priya", "Engineer", 1),
];

struct Person {
    stage: usize,
    card: FocusHandle,
    arrow: FocusHandle,
}

struct Hiring {
    people: [Person; PEOPLE.len()],
    reset: FocusHandle,
}

impl Hiring {
    fn advance(&mut self, index: usize, window: &Window, cx: &mut Context<Self>) {
        let person = &mut self.people[index];
        let next = person.stage + 1;
        let Some(stage) = STAGES.get(next) else {
            return;
        };
        person.stage = next;
        let target = if next == STAGES.len() - 1 {
            person.card.clone()
        } else {
            person.arrow.clone()
        };
        keep_focus(move |_, _| Some(target.clone()), window, cx);
        announce(
            format!("{} moved to {stage}.", PEOPLE[index].0),
            AnnounceOptions {
                window: Some(window.window_handle()),
                ..Default::default()
            },
            cx,
        );
        cx.notify();
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        for (person, (_, _, stage)) in self.people.iter_mut().zip(PEOPLE) {
            person.stage = stage;
        }
        cx.notify();
    }

    fn action(
        label: String,
        focus: &FocusHandle,
        cx: &mut Context<Self>,
        activate: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + Clone + 'static,
    ) -> gpui::Stateful<gpui::Div> {
        let colors = styles::colors();
        let press = activate.clone();
        let pointer = focus.clone();
        let debug = label.clone();
        div()
            .id(label.clone())
            .debug_selector(move || debug)
            .role(Role::Button)
            .aria_label(label)
            .track_focus(focus)
            .tab_stop(true)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .h(px(30.))
            .rounded_md()
            .border_1()
            .border_color(colors.line)
            .bg(colors.surface_1)
            .text_color(colors.ink)
            .hover(move |style| style.bg(colors.tint))
            .focus_visible(move |style| style.border_2().border_color(colors.ink))
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                pointer.focus(window, cx);
            })
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "enter" && !event.keystroke.modifiers.modified() && !window.default_prevented() {
                    if !event.is_held {
                        press(this, window, cx);
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                }
            }))
            .on_click(cx.listener(move |this, event, window, cx| {
                if !matches!(event, ClickEvent::Keyboard(key) if key.button == KeyboardButton::Enter) {
                    activate(this, window, cx);
                }
            }))
    }

    fn card(&self, index: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let colors = styles::colors();
        let (name, role, _) = PEOPLE[index];
        let person = &self.people[index];
        div()
            .id(name)
            .debug_selector(move || name.into())
            .role(Role::ListItem)
            .aria_label(format!("{name}, {role}"))
            .track_focus(&person.card)
            .tab_stop(false)
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .flex_none()
            .h(px(56.))
            .mb(px(6.))
            .pl_3()
            .pr_2()
            .rounded_md()
            .bg(colors.surface_1)
            .border_1()
            .border_color(colors.line)
            .focus_visible(move |style| style.border_2().border_color(colors.ink))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(name))
                    .child(styles::hint().child(role)),
            )
            .children(STAGES.get(person.stage + 1).map(|stage| {
                Self::action(
                    format!("Move {name} to {stage}"),
                    &person.arrow,
                    cx,
                    move |this, window, cx| this.advance(index, window, cx),
                )
                .w(px(30.))
                .child(styles::Icon("M5 12h14m-7-7 7 7-7 7", 14.))
            }))
    }
}

impl Render for Hiring {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let wide = window.viewport_size().width >= px(448.);
        let board = div()
            .w_full()
            .grid()
            .grid_cols(if wide { 3 } else { 1 })
            .gap_2()
            .children(STAGES.into_iter().enumerate().map(|(stage, title)| {
                let shown = self
                    .people
                    .iter()
                    .enumerate()
                    .filter(|(_, person)| person.stage == stage);
                let count = shown.clone().count();
                div()
                    .min_w_0()
                    .rounded_md()
                    .bg(colors.tint)
                    .px(px(6.))
                    .child(
                        div()
                            .id(("stage-heading", stage))
                            .role(Role::Heading)
                            .h(px(32.))
                            .px(px(6.))
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_xs()
                            .text_color(colors.muted)
                            .font_weight(FontWeight::MEDIUM)
                            .child(title)
                            .child(count.to_string()),
                    )
                    .child(
                        div()
                            .id(title)
                            .debug_selector(move || title.into())
                            .role(Role::List)
                            .aria_label(title)
                            .flex()
                            .flex_col()
                            .when(wide, |list| list.min_h(px(310.)))
                            .children(shown.map(|(index, _)| self.card(index, cx))),
                    )
            }));
        styles::stack()
            .child(
                div().child(
                    Self::action("Start Over".into(), &self.reset, cx, |this, _, cx| {
                        this.reset(cx);
                    })
                    .px_2()
                    .child("Start Over"),
                ),
            )
            .child(board)
            .child(prepare_announcements(window, cx))
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| Hiring {
        people: PEOPLE.map(|(_, _, stage)| Person {
            stage,
            card: cx.focus_handle().tab_stop(false),
            arrow: cx.focus_handle().tab_stop(true),
        }),
        reset: cx.focus_handle().tab_stop(true),
    })
}
