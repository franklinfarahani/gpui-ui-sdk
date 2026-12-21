use super::*;
use crate::shared::{log, styles};
use gpui::{AsyncApp, WeakEntity};
use gpui_ui_sdk::button::Button;
use std::rc::Rc;

fn options(
    controller: &ColorPickerController,
    root: &WeakEntity<ColorPicker>,
    app: &AsyncApp,
    value: &str,
) -> ColorPickerOptions {
    ColorPickerOptions {
        value: Some(value.to_owned().into()),
        controller: Some(controller.clone()),
        on_value_change: Some(Rc::new({
            let root = root.clone();
            let controller = controller.clone();
            let app = app.clone();
            move |next, _| {
                let next = next.to_owned();
                let root = root.clone();
                let controller = controller.clone();
                app.spawn(async move |cx| {
                    let _ = root.update(cx, |picker, cx| {
                        picker.configure(options(&controller, &root, &cx.to_async(), &next), cx)
                    });
                })
                .detach();
            }
        })),
        on_value_commit: Some(Rc::new(|next, details| {
            use ColorPickerValueChangeReason::*;
            let reason = match details.reason {
                TrackPress => "track-press",
                Drag => "drag",
                StepKey => "step-key",
                InputCommit => "input-commit",
                ItemPress => "item-press",
                EyeDropperPick => "eye-dropper-pick",
                Reset => "reset",
                Restore => "restore",
                Imperative => "imperative",
            };
            log(format!("committed: {next} ({reason})"));
        })),
        ..Default::default()
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let controller = window
        .use_state(cx, |_, _| create_color_picker_controller())
        .read(cx)
        .clone();
    let app = cx.to_async();
    let root = window.use_state(cx, |_, cx| {
        picker(options(&controller, &cx.weak_entity(), &app, "#0ea5e9"), cx)
    });
    stack()
        .child(
            Button::new()
                .map(|button| styles::button(button, false))
                .on_click(move |_, _, cx| {
                    controller.set_value("#663399", Default::default(), cx);
                })
                .child("Use Purple"),
        )
        .child(ColorPicker::bind(&root, |root, window, cx| {
            named("Theme color", compact(root, window, cx))
        }))
}
