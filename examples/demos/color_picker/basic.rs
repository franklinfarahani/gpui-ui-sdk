use super::*;
use crate::shared::styles::{self, check_icon, trigger_icon};
use gpui::SharedString;
use gpui_ui_sdk::color::ColorFormat;
use gpui_ui_sdk::select::{
    Select, SelectContent, SelectItem, SelectItemIndicator, SelectTrigger, SelectValue,
};

const FORMATS: [(&str, &str, ColorFormat); 4] = [
    ("hex", "Hex", ColorFormat::Hex),
    ("srgb", "RGB", ColorFormat::Srgb),
    ("hsl", "HSL", ColorFormat::Hsl),
    ("oklch", "OKLCH", ColorFormat::Oklch),
];

fn options(format: ColorFormat) -> ColorPickerOptions {
    ColorPickerOptions {
        default_value: Some("#0ea5e9".into()),
        format: Some(format),
        ..Default::default()
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let root = window.use_state(cx, |_, cx| picker(options(ColorFormat::Hex), cx));
    let format = window.use_state(cx, |_, _| Some(SharedString::from("hex")));
    ColorPicker::bind(&root, move |root, window, cx| {
        let options_menu = Select::new()
            .value(format.read(cx).clone())
            .on_value_change({
                let root = root.clone();
                let format = format.clone();
                move |next, _, _, cx| {
                    if let Some((_, _, notation)) = FORMATS
                        .iter()
                        .find(|(key, _, _)| Some(*key) == next.as_deref())
                    {
                        format.write(cx, next.clone());
                        root.update(cx, |root, cx| root.configure(options(*notation), cx));
                    }
                }
            })
            .child(
                SelectTrigger::new()
                    .aria_label("Format")
                    .map(styles::trigger)
                    .child(SelectValue::new().map(styles::value))
                    .child(trigger_icon()),
            )
            .child(
                SelectContent::new()
                    .map(styles::content)
                    .children(FORMATS.map(|(key, label, _)| {
                        SelectItem::new(key).map(styles::item).child(label).child(
                            SelectItemIndicator::new()
                                .map(styles::item_indicator)
                                .child(check_icon()),
                        )
                    })),
            );
        named(
            "Brand color",
            stack()
                .child(area(root, window, cx))
                .child(
                    row()
                        .children(eyedropper(root, cx))
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .gap(px(6.))
                                .child(slider(root, ColorChannel::Hue, window, cx))
                                .child(slider(root, ColorChannel::Alpha, window, cx)),
                        )
                        .child(swatch(root, cx)),
                )
                .child(
                    row().child(options_menu).child(
                        div()
                            .id("css-color-demo-field")
                            .debug_selector(|| "css-color-demo-field".into())
                            .child(ColorPickerInput::bind(root, window, cx).aria_label("Color")),
                    ),
                )
                .child(presets(root, cx)),
        )
    })
}
