use super::*;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let root = window.use_state(cx, |_, cx| {
        picker(
            ColorPickerOptions {
                space: ColorPickerSpace::Srgb,
                format: Some(gpui_ui_sdk::color::ColorFormat::Hex),
                default_value: Some("#0ea5e9".into()),
                ..Default::default()
            },
            cx,
        )
    });
    ColorPicker::bind(&root, |root, window, cx| {
        named(
            "Label color",
            stack().child(presets(root, cx)).child(
                row()
                    .children(
                        [ColorChannel::Red, ColorChannel::Green, ColorChannel::Blue].map(
                            |channel| {
                                ColorPickerChannelInput::bind(
                                    root,
                                    ColorPickerChannelInputProps {
                                        channel: Some(channel),
                                    },
                                    window,
                                    cx,
                                )
                                .w(px(44.))
                            },
                        ),
                    )
                    .children(eyedropper(root, cx)),
            ),
        )
    })
}
