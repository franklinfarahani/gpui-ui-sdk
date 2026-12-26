use crate::shared::styles::{row, stack};
use gpui::{App, Entity, Window, div, prelude::*, px, rgb, rgba};
use gpui_ui_sdk::{
    color::{Color, ColorSpace, convert_color, parse_color},
    color_picker::*,
};

demos!(basic, oklch, swatches, popover, disabled, controlled, form);

const PRESETS: [&str; 8] = [
    "#ef4444", "#f97316", "#eab308", "#22c55e", "#0ea5e9", "#6366f1", "#a855f7", "#ec4899",
];

fn paint(color: Color) -> gpui::Rgba {
    let color = convert_color(color, ColorSpace::Srgb);
    let channel = |v: Option<f64>| (v.unwrap_or(0.).clamp(0., 1.) * 255.0).round() as u32;
    let [red, green, blue] = color.coords.map(channel);
    rgba(red << 24 | green << 16 | blue << 8 | channel(Some(color.alpha)))
}

fn picker(options: ColorPickerOptions, cx: &mut Context<ColorPicker>) -> ColorPicker {
    let picker = ColorPicker::from_options(options, cx);
    #[cfg(target_os = "linux")]
    #[cfg(feature = "desktop-portal")]
    let picker = picker.with_portal_eyedropper();
    picker
}

fn area(root: &Entity<ColorPicker>, window: &mut Window, cx: &mut App) -> impl IntoElement {
    let props = ColorPickerAreaProps::default();
    ColorPickerArea::bind(root, props, window, cx)
        .relative()
        .h(px(112.))
        .w_full()
        .rounded(px(6.))
        .child(
            ColorPickerAreaCanvas::bind(root, props, cx)
                .absolute()
                .size_full(),
        )
        .child(thumb(ColorPickerAreaThumb::bind(root, props, cx)).mt(px(-6.)))
}

fn slider(
    root: &Entity<ColorPicker>,
    channel: ColorChannel,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let props = ColorPickerSliderProps {
        channel: Some(channel),
        ..Default::default()
    };
    ColorPickerSlider::bind(root, props, window, cx)
        .relative()
        .w_full()
        .h(px(12.))
        .rounded(px(6.))
        .child(thumb(ColorPickerSliderThumb::bind(root, props, cx)))
}

fn thumb(element: gpui::Div) -> gpui::Div {
    element
        .size(px(12.))
        .ml(px(-6.))
        .rounded_full()
        .border_2()
        .border_color(rgb(0xffffff))
        .bg(rgb(0x262626))
}

fn swatch(root: &Entity<ColorPicker>, cx: &App) -> impl IntoElement {
    ColorPickerSwatch::bind(root, cx)
        .size(px(24.))
        .rounded(px(4.))
        .bg(paint(root.read(cx).state().color))
}

fn presets(root: &Entity<ColorPicker>, cx: &mut App) -> impl IntoElement {
    let props = PRESETS.map(|value| ColorPickerSwatchItemProps {
        value: value.into(),
    });
    ColorPickerSwatches::bind(root, &props, cx)
        .aria_label("Presets")
        .flex()
        .gap(px(4.))
        .children(props.iter().enumerate().filter_map(|(index, props)| {
            let state = ColorPickerSwatchItem::state(root, props, cx);
            ColorPickerSwatchItem::bind(root, index, cx).map(|item| {
                item.size(px(19.))
                    .rounded(px(4.))
                    .bg(paint(parse_color(&props.value).expect("valid preset")))
                    .when(state.selected, |item| {
                        item.border_2().border_color(rgb(0xffffff))
                    })
            })
        }))
}

fn eyedropper(root: &Entity<ColorPicker>, cx: &mut App) -> Option<impl IntoElement> {
    ColorPickerEyeDropper::bind(root, cx).map(|button| {
        button
            .aria_label("Pick from screen")
            .p(px(3.))
            .rounded(px(4.))
            .child("⌁")
    })
}

fn compact(root: &Entity<ColorPicker>, window: &mut Window, cx: &mut App) -> gpui::Div {
    stack()
        .child(area(root, window, cx))
        .child(slider(root, ColorChannel::Hue, window, cx))
        .child(ColorPickerInput::bind(root, window, cx).aria_label("Hex"))
}

fn named(label: &'static str, content: impl IntoElement) -> impl IntoElement {
    div()
        .id(label)
        .role(gpui::accesskit::Role::Group)
        .aria_label(label)
        .child(content)
}

#[cfg(test)]
mod tests {
    use crate::{
        shared::LOGGED,
        tests::{click, focused, mount, nodes, press},
    };
    use gpui::{TestAppContext, VisualTestContext};

    fn color(cx: &mut VisualTestContext) -> String {
        nodes("TextInput", cx)
            .into_iter()
            .next()
            .expect("color input")["value"]
            .as_str()
            .expect("serialized color")
            .to_owned()
    }

    #[gpui::test]
    fn basic_presets_update_all_editors(cx: &mut TestAppContext) {
        let cx = mount("color-picker/basic", cx);
        assert_eq!(color(cx), "#0ea5e9");
        click("color-swatch-0", cx);
        assert_eq!(color(cx), "#ef4444");
        click("color-area", cx);
        assert_ne!(color(cx), "#ef4444");
        assert_eq!(nodes("Slider", cx).len(), 3);
        assert_eq!(
            nodes("Button", cx)
                .iter()
                .any(|node| node["label"] == "Pick from screen"),
            cfg!(all(target_os = "linux", feature = "desktop-portal"))
        );
    }

    #[gpui::test]
    fn basic_named_color_is_serialized_when_the_editor_commits(cx: &mut TestAppContext) {
        let cx = mount("color-picker/basic", cx);
        click("css-color-demo-field", cx);
        assert_eq!(focused(cx)["label"], "Color");
        let select_all = cx.update(|_, app| {
            if gpui_ui_sdk::platform::is_apple(app) {
                "cmd-a"
            } else {
                "ctrl-a"
            }
        });
        press(select_all, cx);
        cx.simulate_input("rebeccapurple");
        press("enter", cx);
        assert_eq!(color(cx), "#663399");
    }

    #[gpui::test]
    fn oklch_hue_updates_the_serialized_color(cx: &mut TestAppContext) {
        let cx = mount("color-picker/oklch", cx);
        let initial = color(cx);
        assert!(initial.starts_with("oklch("), "{initial}");
        click("color-slider", cx);
        let clicked = color(cx);
        assert_ne!(clicked, initial);
        press("left", cx);
        assert_ne!(color(cx), clicked);
    }

    #[gpui::test]
    fn swatch_keyboard_selection_updates_the_channels(cx: &mut TestAppContext) {
        let cx = mount("color-picker/swatches", cx);
        click("color-swatch-0", cx);
        assert_eq!(focused(cx)["selected"], true);
        let channels = |cx: &mut VisualTestContext| {
            nodes("TextInput", cx)
                .into_iter()
                .find(|node| node["label"] == "Green")
                .expect("green channel")["value"]
                .clone()
        };
        let red = channels(cx);
        press("right enter", cx);
        assert_ne!(channels(cx), red);
    }

    #[gpui::test]
    fn popover_anchors_the_color_picker_and_escape_dismisses_it(cx: &mut TestAppContext) {
        let cx = mount("color-picker/popover", cx);
        assert!(nodes("Slider", cx).is_empty());
        press("tab enter", cx);
        assert_eq!(color(cx), "#22c55e");
        click("color-area", cx);
        assert_ne!(color(cx), "#22c55e");
        press("escape", cx);
        assert!(nodes("Slider", cx).is_empty());
        assert_eq!(focused(cx)["label"], "Background");
    }

    #[gpui::test]
    fn disabled_color_picker_ignores_pointer_and_keys(cx: &mut TestAppContext) {
        let cx = mount("color-picker/disabled", cx);
        let initial = color(cx);
        click("color-area", cx);
        press("tab right", cx);
        assert_eq!(color(cx), initial);
    }

    #[gpui::test]
    fn controlled_picker_echoes_and_logs_a_committed_color(cx: &mut TestAppContext) {
        let cx = mount("color-picker/controlled", cx);
        assert_eq!(color(cx), "#0ea5e9");
        press("tab enter", cx);
        assert_eq!(color(cx), "#663399");
        assert!(LOGGED.take().is_empty());
        click("color-area", cx);
        let chosen = color(cx);
        assert_ne!(chosen, "#663399");
        let logs = LOGGED.take();
        assert!(
            logs.iter()
                .any(|line| line.starts_with(&format!("committed: {chosen} ("))),
            "{logs:?}"
        );
    }

    #[gpui::test]
    fn form_submits_the_current_color_and_reset_restores_orange(cx: &mut TestAppContext) {
        let cx = mount("color-picker/form", cx);
        click("color-area", cx);
        press("tab tab enter", cx);
        let changed = LOGGED.take();
        let submitted = changed.last().expect("submitted brand");
        assert!(submitted.starts_with("Submitted brand="), "{submitted}");
        assert_ne!(submitted, "Submitted brand=#f97316");
        press("tab enter shift-tab enter", cx);
        assert_eq!(
            LOGGED.take().last().map(String::as_str),
            Some("Submitted brand=#f97316")
        );
    }
}
