// Adapted from UI SDK's controller example (Apache-2.0).
use super::variant::{action, countries, country_parts};
use crate::shared::log;
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::combobox::{
    Combobox, ComboboxOptions, ComboboxSelection, create_combobox_controller,
};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let controller = window
        .use_state(cx, |_, _| create_combobox_controller())
        .read(cx)
        .clone();

    let mut options = ComboboxOptions::default()
        .controller(Some(controller.clone()))
        .items(countries());
    options.label = Some("Country".into());
    options.placeholder = Some("Search countries…".into());
    let combo = window.use_state(cx, |_, cx| {
        let mut combo = Combobox::new(options, cx);
        combo.set_parts(country_parts(), cx);
        combo
    });
    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .flex()
                .gap_2()
                .flex_wrap()
                .child(action("Open and Wait").on_click({
                    let controller = controller.clone();
                    move |_, window, cx| {
                        let closed = controller.open(Default::default(), window, cx);
                        let controller = controller.clone();
                        cx.spawn(async move |cx| {
                            let result = closed.await;
                            cx.update(|cx| {
                                let value = controller.get_value(cx);
                                let key = match &value {
                                    Some(ComboboxSelection::Single(Some(key))) => key
                                        .get::<gpui::SharedString>()
                                        .map(AsRef::as_ref)
                                        .unwrap_or("nothing"),
                                    _ => "nothing",
                                };
                                log(format!("Closed by {}, with {key}", result.reason.as_str()));
                            });
                        })
                        .detach();
                    }
                }))
                .child(action("Search “sw”").on_click({
                    let controller = controller.clone();
                    move |_, window, cx| {
                        controller.focus(window, cx);
                        controller.set_query("sw", Default::default(), window, cx);
                        drop(controller.open(Default::default(), window, cx));
                    }
                }))
                .child(action("Choose Germany").on_click({
                    let controller = controller.clone();
                    move |_, _, cx| {
                        controller.set_value(
                            ComboboxSelection::Single(Some("de".into())),
                            Default::default(),
                            cx,
                        );
                    }
                }))
                .child(action("Clear").on_click(move |_, window, cx| {
                    controller.clear(Default::default(), window, cx);
                })),
        )
        .child(combo)
}
