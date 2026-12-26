use super::{ResizableOptions, SplitStyle, details, named_split};
use crate::shared::{log, styles};
use gpui::div;
use gpui::{App, Context, Render, Window, prelude::*};
use gpui_ui_sdk::button::Button;
use std::rc::Rc;

struct Layout(Vec<f32>);

impl Render for Layout {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.weak_entity();
        let app = cx.to_async();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(div().flex().gap_2().children(
                [("Split Evenly", [50., 50.]), ("Reset", [30., 70.])].map(|(label, sizes)| {
                    let view = view.clone();
                    styles::button(Button::new(), false)
                        .child(label)
                        .on_click(move |_, _, cx| {
                            let _ = view.update(cx, |view, cx| {
                                view.0 = sizes.to_vec();
                                cx.notify();
                            });
                        })
                }),
            ))
            .child(named_split(
                ResizableOptions {
                    layout: Some(self.0.clone()),
                    on_layout_change: Some(Rc::new(move |sizes, details| {
                        let reason = details.reason;
                        let sizes = sizes.to_vec();
                        let view = view.clone();
                        app.spawn(async move |cx| {
                            cx.update(|cx| {
                                let _ = view.update(cx, |view, cx| {
                                    log(format!("{sizes:?} ({reason:?})"));
                                    view.0 = sizes;
                                    cx.notify();
                                });
                            });
                        })
                        .detach();
                    })),
                    ..Default::default()
                },
                details(),
                ["Files", "Editor"],
                SplitStyle::PanelSize,
            ))
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_keyed_state("resizable-controlled", cx, |_, _| Layout(vec![30., 70.]))
}
