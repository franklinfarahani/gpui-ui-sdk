use super::*;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let root = window.use_state(cx, |_, cx| {
        picker(
            ColorPickerOptions {
                default_value: Some("#0ea5e9".into()),
                disabled: true,
                ..Default::default()
            },
            cx,
        )
    });
    ColorPicker::bind(&root, |root, window, cx| {
        named("Brand color", compact(root, window, cx).opacity(0.5))
    })
}
