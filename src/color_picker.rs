//! Upstream `components/color-picker/color-picker.ts`.
//! Use `ColorPicker::from_options(options, cx)` and bind each part to its entity.
//! Native GPUI focus, text editing, form registration and sampled colors replace
//! browser inputs, pointer capture, CSS color syntax and the browser eye dropper.
mod picker;
pub use picker::*;

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "color_picker")))]
mod tests {
    use super::*;
    use crate::color::parse_color;

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn area_drag_and_alpha_keyboard_update_picker(cx: &mut gpui::TestAppContext) {
        let (picker, cx) = cx.add_window_view(|_, cx| {
            ColorPicker::new(parse_color("red").unwrap(), ColorPickerSpace::Hsv, cx)
        });
        let area = cx.debug_bounds("color-area").unwrap();
        let midpoint = area.center();
        let modifiers = gpui::Modifiers::default();
        cx.simulate_mouse_down(midpoint, gpui::MouseButton::Left, modifiers);
        let rgb = picker.read_with(cx, |picker, _| picker::srgb_bytes(picker.color()));
        assert_eq!(rgb, [128, 64, 64, 255]);
        let outside = gpui::point(area.right() + gpui::px(20.0), area.top() - gpui::px(20.0));
        cx.simulate_mouse_move(outside, gpui::MouseButton::Left, modifiers);
        cx.simulate_mouse_up(outside, gpui::MouseButton::Left, modifiers);
        assert_eq!(picker.read_with(cx, |picker, _| picker.value()), "#ff0000");
        let alpha = cx.debug_bounds("color-alpha").unwrap().center();
        cx.simulate_mouse_down(alpha, gpui::MouseButton::Left, modifiers);
        cx.simulate_mouse_up(alpha, gpui::MouseButton::Left, modifiers);
        cx.simulate_keystrokes("home right");
        assert_eq!(picker.read_with(cx, |picker, _| picker.color().alpha), 0.01);
    }

    #[gpui::test]
    fn exposes_sliders_and_color_text_to_accesskit(cx: &mut gpui::TestAppContext) {
        let (_, cx) = cx.add_window_view(|_, cx| {
            ColorPicker::new(parse_color("red").unwrap(), ColorPickerSpace::Hsv, cx)
        });
        cx.simulate_accessibility_activation();
        let tree = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        let tree: String = tree.chars().filter(|ch| !ch.is_whitespace()).collect();
        assert!(tree.contains(r#""role":"Slider""#), "{tree}");
        assert!(tree.contains(r#""label":"Alpha""#), "{tree}");
        assert!(tree.contains(r#""label":"Colorvalue""#), "{tree}");
        assert!(tree.contains(r##""value":"#ff0000""##), "{tree}");
    }

    #[gpui::test]
    fn clipboard_and_read_only(cx: &mut gpui::TestAppContext) {
        let (picker, cx) = cx.add_window_view(|_, cx| {
            ColorPicker::new(parse_color("red").unwrap(), ColorPickerSpace::Hsv, cx)
        });
        picker.update(cx, |picker, cx| picker.copy(cx));
        assert_eq!(
            cx.read_from_clipboard().unwrap().text().as_deref(),
            Some("#ff0000")
        );
        cx.write_to_clipboard(gpui::ClipboardItem::new_string("blue".into()));
        picker.update(cx, |picker, cx| {
            assert!(picker.paste(cx));
            picker.set_read_only(true, cx);
        });
        cx.write_to_clipboard(gpui::ClipboardItem::new_string("red".into()));
        picker.update(cx, |picker, cx| {
            assert!(!picker.paste(cx));
            assert_eq!(picker.value(), "#0000ff");
        });
    }
}
