use super::{export, options, view, viewport};
use crate::shared::styles::{self, check_icon, row, stack, trigger_icon};
use gpui::{App, SharedString, Window, div, img, prelude::*, px};
use gpui_ui_sdk::{
    button::Button,
    select::{Select, SelectContent, SelectItem, SelectItemIndicator, SelectTrigger, SelectValue},
};

const RATIOS: [(&str, &str, Option<f64>); 4] = [
    ("free", "Free", None),
    ("square", "Square", Some(1.0)),
    ("landscape", "4:3", Some(4.0 / 3.0)),
    ("wide", "16:9", Some(16.0 / 9.0)),
];
const RESULT_HEIGHT: f32 = 112.;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let cropper = window.use_state(cx, |_, cx| {
        view(
            "Photo",
            options(None),
            |parts, _, _| viewport(parts, false).into_any_element(),
            cx,
        )
    });
    let ratio = window.use_state(cx, |_, _| Some(SharedString::from("free")));
    let result = window.use_state(cx, |_, _| None);
    stack()
        .child(
            row()
                .child(
                    Select::new()
                        .value(ratio.read(cx).clone())
                        .on_value_change({
                            let cropper = cropper.clone();
                            move |next, _, _, cx| {
                                let aspect = RATIOS
                                    .iter()
                                    .find(|(key, _, _)| Some(*key) == next.as_deref())
                                    .and_then(|(_, _, aspect)| *aspect);
                                ratio.write(cx, next.clone());
                                cropper
                                    .update(cx, |owner, cx| owner.set_options(options(aspect), cx));
                            }
                        })
                        .child(
                            SelectTrigger::new()
                                .aria_label("Aspect ratio")
                                .map(styles::trigger)
                                .child(SelectValue::new().map(styles::value))
                                .child(trigger_icon()),
                        )
                        .child(
                            SelectContent::new()
                                .map(styles::content)
                                .children(RATIOS.map(|(key, label, _)| {
                                    SelectItem::new(key).map(styles::item).child(label).child(
                                        SelectItemIndicator::new()
                                            .map(styles::item_indicator)
                                            .child(check_icon()),
                                    )
                                })),
                        ),
                )
                .child(
                    Button::new()
                        .id("crop")
                        .map(|button| styles::button(button, true))
                        .on_click({
                            let result = result.clone();
                            let cropper = cropper.clone();
                            move |_, _, cx| {
                                let rendered = cropper
                                    .read(cx)
                                    .state()
                                    .crop
                                    .and_then(|crop| export(crop, Default::default()));
                                result.write(cx, rendered);
                            }
                        })
                        .child("Crop"),
                ),
        )
        .child(
            div()
                .w_full()
                .aspect_ratio(super::PHOTO_RATIO)
                .child(cropper),
        )
        .child(
            div()
                .id("crop-result")
                .debug_selector(|| "crop-result".to_owned())
                .h(px(RESULT_HEIGHT))
                .children(result.read(cx).clone().map(|image| {
                    div()
                        .id("crop-preview")
                        .debug_selector(|| "crop-preview".to_owned())
                        .role(gpui::Role::Image)
                        .aria_label("Your crop")
                        .size_full()
                        .flex()
                        .justify_center()
                        .items_center()
                        .child(
                            img(image)
                                .debug_selector(|| "crop-preview-image".to_owned())
                                .max_w_full()
                                .max_h(px(RESULT_HEIGHT))
                                .object_fit(gpui::ObjectFit::Contain),
                        )
                })),
        )
}
