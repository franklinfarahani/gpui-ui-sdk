// Adapted from UI SDK's Create Virtualizer example (Apache-2.0).
use gpui::{App, Context, Entity, Render, Role, Subscription, Window, div, prelude::*, px};
use gpui_ui_sdk::lists::{Virtualizer, VirtualizerOptions, create_virtualizer};

const COUNT: usize = 10_000;
const HEIGHT: f64 = 32.;

struct Ledger {
    list: Entity<Virtualizer>,
    _updates: Subscription,
}

impl Render for Ledger {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rendered = self.list.read(cx).items().len();
        let colors = crate::shared::styles::colors();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .max_w(px(360.))
            .child(
                div()
                    .id("ledger")
                    .role(Role::List)
                    .aria_label("Ledger")
                    .h(px(238.))
                    .border_1()
                    .border_color(colors.line)
                    .rounded_md()
                    .child(self.list.clone()),
            )
            .child(
                div()
                    .text_sm()
                    .child(format!("{rendered} of 10,000 rows in the page")),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_keyed_state("demo-ledger", cx, |_, cx| {
        let colors = crate::shared::styles::colors();
        let list = create_virtualizer(
            VirtualizerOptions {
                count: Box::new(|| COUNT),
                estimate: Box::new(|_| HEIGHT),
                ..Default::default()
            },
            move |item, _, _| {
                let amount = item.index * 7919 % 100_000;
                div()
                    .id(("ledger-entry", item.index))
                    .role(Role::ListItem)
                    .flex()
                    .justify_between()
                    .items_center()
                    .h(px(HEIGHT as f32))
                    .border_b_1()
                    .border_color(colors.line)
                    .px_3()
                    .text_sm()
                    .child(format!("Entry {}", item.index + 1))
                    .child(format!("${}.{:02}", amount / 100, amount % 100))
                    .into_any_element()
            },
            cx,
        );
        let view = cx.weak_entity();
        let updates = Virtualizer::subscribe(
            &list,
            move |cx| {
                _ = view.update(cx, |_, cx| cx.notify());
            },
            cx,
        );
        Ledger {
            list,
            _updates: updates,
        }
    })
}
