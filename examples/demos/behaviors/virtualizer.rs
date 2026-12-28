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
        let output = format!("{rendered} of 10,000 rows in the page");
        div()
            .id("ledger-frame")
            .font_features(gpui::FontFeatures(vec![("tnum".into(), 1)].into()))
            .flex()
            .flex_col()
            .w_full()
            .h(px(256.))
            .overflow_hidden()
            .bg(colors.surface_1)
            .rounded_lg()
            .shadow_sm()
            .child(
                div()
                    .id("ledger")
                    .debug_selector(|| "ledger".into())
                    .role(Role::List)
                    .aria_label("Ledger")
                    .flex_1()
                    .min_h_0()
                    .child(self.list.clone()),
            )
            .child(
                div()
                    .id("ledger-output")
                    .debug_selector(|| "ledger-output".into())
                    .role(Role::Status)
                    .aria_label(output.clone())
                    .flex_none()
                    .border_t_1()
                    .border_color(colors.line_faint)
                    .px_3()
                    .py(px(6.))
                    .text_sm()
                    .child(output),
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
                let cents = item.index * 7919 % 100_000;
                let amount = format!("${}.{:02}", cents / 100, cents % 100);
                let entry = format!("Entry {}", item.index + 1);
                div()
                    .id(("ledger-entry", item.index))
                    .role(Role::ListItem)
                    .aria_label(format!("{entry} {amount}"))
                    .aria_position_in_set(item.index + 1)
                    .aria_size_of_set(COUNT)
                    .flex()
                    .justify_between()
                    .items_center()
                    .h(px(HEIGHT as f32))
                    .border_b_1()
                    .border_color(colors.line_faint)
                    .px_3()
                    .text_sm()
                    .child(div().text_color(colors.muted).child(entry))
                    .child(amount)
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
