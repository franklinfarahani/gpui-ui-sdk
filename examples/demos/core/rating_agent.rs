// Adapted from UI SDK's core/rating-agent example (Apache-2.0).
use crate::shared::styles;
use gpui::{App, Context, Entity, Role, Window, div, prelude::*};
use gpui_ui_sdk::{
    agent::{Access, State},
    button::Button,
    page::{PageAgent, create_agent, register_tools},
};
use serde_json::{Value, json};

#[derive(Default)]
struct Rating(u8);

impl Rating {
    fn rate(&mut self, value: u8, cx: &mut Context<Self>) {
        self.0 = value;
        cx.notify();
    }
}

struct Example {
    page: PageAgent,
    rating: Entity<Rating>,
    output: String,
}

impl Example {
    fn new(cx: &mut Context<Self>) -> Self {
        let page = create_agent(Default::default(), cx);
        let rating = cx.new(|_| Rating::default());
        cx.observe(&rating, |_, _, cx| cx.notify()).detach();
        page.entity().update(cx, |agent, cx| {
            agent.bind(
                &rating,
                ("rating", "Your rating"),
                Access::Interactive,
                |rating| State {
                    value: json!(rating.0),
                    actions: vec!["rate"],
                    ..Default::default()
                },
                |rating, action, args, cx| {
                    let ("rate", [Value::Number(number)]) = (action, args) else {
                        return Err("Expected one rating".into());
                    };
                    let Some(value @ 1..=5) = number.as_u64() else {
                        return Err("Choose between one and five stars".into());
                    };
                    rating.rate(value as u8, cx);
                    Ok(())
                },
                cx,
            )
        });
        Self {
            page,
            rating,
            output: String::new(),
        }
    }

    fn run(&mut self, read: bool, cx: &mut Context<Self>) {
        let call = register_tools(&self.page, |action| action.action == "rate");
        let result = if read {
            call("snapshot", &json!({}), cx)
        } else {
            call(
                "act",
                &json!({"steps":[{"ref":"Your rating","action":"rate","args":[4]}]}),
                cx,
            )
        };
        self.output = serde_json::to_string_pretty(&result).unwrap();
        cx.notify();
    }
}

impl Render for Example {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.rating.read(cx).0;
        let stars = (1..=5).map(|index| {
            let rating = self.rating.clone();
            let filled = index <= current;
            let title = if index == 1 {
                "1 star".to_owned()
            } else {
                format!("{index} stars")
            };
            div()
                .id(("star", usize::from(index)))
                .role(Role::Button)
                .aria_label(title)
                .aria_toggled(filled.into())
                .focusable()
                .tab_stop(true)
                .cursor_pointer()
                .text_2xl()
                .child(if filled { "★" } else { "☆" })
                .on_click(move |_, _, cx| rating.update(cx, |rating, cx| rating.rate(index, cx)))
        });
        let buttons = ["Read the page", "Ask for 4 stars"]
            .into_iter()
            .enumerate()
            .map(|(i, label)| {
                let example = cx.weak_entity();
                styles::button(Button::new(), i == 1)
                    .child(label)
                    .on_click(move |_, _, cx| {
                        let _ = example.update(cx, |example, cx| example.run(i == 0, cx));
                    })
            });
        styles::stack()
            .child(
                styles::row()
                    .id("rating")
                    .role(Role::Group)
                    .aria_label("Your rating")
                    .children(stars),
            )
            .child(styles::row().children(buttons))
            .when(!self.output.is_empty(), |stack| {
                stack.child(
                    div()
                        .id("rating-result")
                        .role(Role::Status)
                        .text_xs()
                        .child(self.output.clone()),
                )
            })
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| Example::new(cx))
}

#[cfg(test)]
#[gpui::test]
fn registered_rating_reads_and_updates_the_mounted_stars(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, cx| Example::new(cx));
    view.update(cx, |view, cx| {
        view.run(true, cx);
        assert!(view.output.contains("Your rating"));
        assert_eq!(view.rating.read(cx).0, 0);
        view.run(false, cx);
        assert_eq!(view.rating.read(cx).0, 4, "{}", view.output);
        view.run(true, cx);
        assert!(view.output.contains("\"value\": 4"));
    });
}
