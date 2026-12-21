use super::*;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let root = window.use_state(cx, |_, cx| {
        picker(
            ColorPickerOptions {
                space: ColorPickerSpace::Oklch,
                default_value: Some("oklch(0.62 0.19 259)".into()),
                ..Default::default()
            },
            cx,
        )
    });
    ColorPicker::bind(&root, |root, window, cx| {
        named(
            "Accent",
            stack()
                .child(area(root, window, cx))
                .child(slider(root, ColorChannel::Hue, window, cx))
                .child(slider(root, ColorChannel::Alpha, window, cx))
                .child(
                    row()
                        .child(swatch(root, cx))
                        .child(ColorPickerInput::bind(root, window, cx).aria_label("OKLCH")),
                ),
        )
    })
}
