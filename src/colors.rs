//! CSS color utilities and a native GPUI color picker.

mod css;
mod picker;
mod spaces;

pub use crate::color::{Hsva, Rgba};
pub use css::{ColorFormat, ColorFormatOptions, format_color, parse_color};
pub use picker::{ColorChanged, ColorChannel, ColorCommitted, ColorPicker, ColorPickerSpace};
pub use spaces::{
    Color, ColorGamut, ColorHueInterpolation, ColorMixOptions, ColorSpace, color_distance,
    contrast_ratio, convert_color, is_in_gamut, mix_color, to_gamut,
};

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "colors")))]
mod tests {
    use super::*;

    #[test]
    fn converts_all_color_spaces_and_keeps_missing_hues() {
        let origin = parse_color("rgb(39 118 216 / 73%)").unwrap();
        for space in [
            ColorSpace::SrgbLinear,
            ColorSpace::DisplayP3,
            ColorSpace::Hsl,
            ColorSpace::Hsv,
            ColorSpace::Hwb,
            ColorSpace::Lab,
            ColorSpace::Lch,
            ColorSpace::Oklab,
            ColorSpace::Oklch,
            ColorSpace::XyzD50,
            ColorSpace::XyzD65,
        ] {
            let converted = convert_color(origin, space);
            assert_eq!(converted.space, space);
            assert_eq!(converted.alpha, 0.73);
            assert!(color_distance(origin, converted) < 1e-6, "{space:?}");
            assert_eq!(
                convert_color(converted, ColorSpace::Srgb).space,
                ColorSpace::Srgb
            );
        }
        let gray = parse_color("#888").unwrap();
        assert!(convert_color(gray, ColorSpace::Hsl).coords[0].is_none());
        assert!(convert_color(gray, ColorSpace::Oklch).coords[2].is_none());
    }

    #[test]
    fn parses_and_formats_css_color_functions() {
        let options = ColorFormatOptions::default();
        for (source, expected) in [
            ("rebeccapurple", "rgb(102 51 153)"),
            ("rgb(100%, 0%, 50%, 40%)", "rgb(255 0 127.5 / 0.4)"),
            ("hsl(.5turn 100% 50% / none)", "hsl(180 100% 50% / 0)"),
            ("oklch(62% 50% none)", "oklch(0.62 0.2 none)"),
            (
                "color(DISPLAY-P3 1 .4 0/.7)",
                "color(display-p3 1 0.4 0 / 0.7)",
            ),
            ("color(xyz .1 .2 .3)", "color(xyz-d65 0.1 0.2 0.3)"),
        ] {
            assert_eq!(
                format_color(parse_color(source).unwrap(), None, options),
                expected
            );
        }
        for invalid in [
            "navyy",
            "rgb(1 2)",
            "rgb(1 2 3 / .5 / .4)",
            "hsla(none,10%,20%,.5)",
            "rgb(1 2 3deg)",
        ] {
            assert!(parse_color(invalid).is_none(), "{invalid}");
        }
    }

    #[test]
    fn gamut_mapping_and_premultiplied_mix() {
        let p3 = parse_color("color(display-p3 1 0 0 / .7)").unwrap();
        assert!(!is_in_gamut(p3, ColorGamut::Srgb));
        assert!(is_in_gamut(p3, ColorGamut::P3));
        let mapped = to_gamut(p3, ColorGamut::Srgb);
        assert!(is_in_gamut(mapped, ColorGamut::Srgb));
        assert_eq!(mapped.alpha, 0.7);
        let red = parse_color("red").unwrap();
        let clear_blue = parse_color("#00f0").unwrap();
        let options = ColorMixOptions {
            space: ColorSpace::Srgb,
            ..Default::default()
        };
        assert_eq!(
            mix_color(red, clear_blue, 0.5, options),
            Color::new(ColorSpace::Srgb, [1.0, 0.0, 0.0], 0.5)
        );
        assert!(
            (contrast_ratio(parse_color("black").unwrap(), parse_color("white").unwrap()) - 21.0)
                .abs()
                < 1e-12
        );
    }

    #[test]
    fn rejects_non_color_syntax_and_long_invalid_numbers() {
        for invalid in [
            "",
            "red blue",
            "rgb(1 2)",
            "hsl(10% 50% 50%)",
            "lab(50 1deg 0)",
            "oklch(0.5 0.1 1 / 1 / 1)",
            "rgb(\n255 0 0)",
            "rgb(255 0 0\u{2028})",
        ] {
            assert!(parse_color(invalid).is_none(), "{invalid:?}");
        }
        let text = format!("rgb({}x 0 0)", "1".repeat(50_000));
        let start = std::time::Instant::now();
        assert!(parse_color(&text).is_none());
        assert!(start.elapsed() < std::time::Duration::from_millis(100));
        assert_eq!(parse_color("rgb(255\u{a0}0 0)"), parse_color("red"));
    }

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
        let rgb = picker.read_with(cx, |picker, _| Rgba::from(picker.color()).to_bytes());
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

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "colors")))]
mod css_parity {
    use super::{ColorSpace::*, *};

    fn color(text: &str) -> Color {
        parse_color(text).unwrap()
    }

    fn hex(color: Color) -> String {
        format_color(color, Some(ColorFormat::Hex), Default::default())
    }

    fn near(color: Color, expected: [f64; 3], digits: i32) {
        for (actual, expected) in color.coords.into_iter().zip(expected) {
            let actual = actual.unwrap();
            assert!(
                (actual - expected).abs() < 0.5 * 10_f64.powi(-digits),
                "{actual} != {expected} at {digits} decimal places"
            );
        }
    }

    #[test]
    fn named_colors_and_transparent() {
        assert_eq!(
            color("RebeccaPurple"),
            Color::new(Srgb, [0.4, 0.2, 0.6], 1.0)
        );
        assert_eq!(color("transparent"), Color::new(Srgb, [0.0; 3], 0.0));
        assert!(parse_color("currentcolor").is_none());
        assert!(parse_color("constructor").is_none());
    }

    #[test]
    fn css_source_spaces_and_coordinate_ranges() {
        assert_eq!(color("hwb(200 10% 20%)").space, Hwb);
        assert_eq!(
            color("lab(50% 50% -50%)"),
            Color::new(Lab, [50.0, 62.5, -62.5], 1.0)
        );
        assert_eq!(
            color("oklch(70% 50% 2rad)").coords[..2],
            [Some(0.7), Some(0.2)]
        );
        assert_eq!(color("color(display-p3 1 0 0)").space, DisplayP3);
        assert_eq!(color("color(xyz 0.5 0.5 0.5)").space, XyzD65);
        assert_eq!(
            color("rgb(300 -20 0 / 2)"),
            Color::new(Srgb, [1.0, 0.0, 0.0], 1.0)
        );
        assert_eq!(
            color("oklch(1.5 -0.1 0)").coords,
            [Some(1.0), Some(0.0), Some(0.0)]
        );
        assert_eq!(color("color(display-p3 1.2 0 0)").coords[0], Some(1.2));
    }

    #[test]
    fn css_clamps_numeric_overflow_in_bounded_channels() {
        assert_eq!(color("rgb(1e999 -1e999 0 / 1e999)"), color("red"));
        assert_eq!(
            color("oklch(1e999 -1e999 0)").coords,
            [Some(1.0), Some(0.0), Some(0.0)]
        );
        assert!(parse_color("rgb(inf 0 0)").is_none());
        assert!(parse_color("color(display-p3 1e999 0 0)").is_none());
    }

    #[test]
    fn css_color_four_srgb_red_coordinates() {
        for (space, expected, digits) in [
            (Oklab, [0.62796, 0.22486, 0.12585], 4),
            (Oklch, [0.62796, 0.25768, 29.2339], 3),
            (Lab, [54.2905, 80.8049, 69.891], 3),
            (Lch, [54.2905, 106.8372, 40.8577], 3),
            (DisplayP3, [0.91749, 0.20029, 0.13856], 4),
            (XyzD65, [0.41239, 0.21264, 0.01933], 4),
        ] {
            near(convert_color(color("red"), space), expected, digits);
        }
    }

    #[test]
    fn cylindrical_srgb_conversion_coordinates() {
        let original = color("#7654cd");
        near(
            convert_color(original, Hsl),
            [256.8595, 54.7511, 56.6667],
            4,
        );
        near(
            convert_color(original, Hsv),
            [256.8595, 59.0244, 80.3922],
            4,
        );
        near(
            convert_color(original, Hwb),
            [256.8595, 32.9412, 19.6078],
            4,
        );
        assert_eq!(
            hex(convert_color(
                color("hwb(256.8595 32.9412% 19.6078%)"),
                Srgb
            )),
            "#7654cd"
        );

        let wide = Color::new(Srgb, [1.2, 1.1, 1.0], 1.0);
        near(
            convert_color(convert_color(wide, Hsl), Srgb),
            wide.values(),
            6,
        );
    }

    #[test]
    fn missing_channels_and_identity_conversion() {
        let gray = convert_color(color("oklch(0.7 0 0)"), Srgb);
        near(
            convert_color(color("oklch(0.7 none 120)"), Srgb),
            gray.values(),
            4,
        );
        let red = color("rgb(255 0 0 / 0.5)");
        assert_eq!(convert_color(red, Srgb), red);
        assert_eq!(convert_color(red, Oklch).alpha, 0.5);
    }

    #[test]
    fn exact_css_serialization() {
        let red = color("red");
        for (source, format, precision, expected) in [
            (red, None, 5, "rgb(255 0 0)"),
            (red, Some(ColorFormat::Hex), 5, "#ff0000"),
            (red, Some(ColorFormat::Space(Hsl)), 5, "hsl(0 100% 50%)"),
            (
                red,
                Some(ColorFormat::Space(Oklch)),
                5,
                "oklch(0.628 0.2577 29.23)",
            ),
            (
                red,
                Some(ColorFormat::Space(Lab)),
                5,
                "lab(54.29 80.8 69.89)",
            ),
            (
                red,
                Some(ColorFormat::Space(DisplayP3)),
                5,
                "color(display-p3 0.9175 0.2003 0.1386)",
            ),
            (color("rgb(255 0 0 / 0.5)"), None, 5, "rgb(255 0 0 / 0.5)"),
            (
                color("rgb(0 0 0 / 0.5)"),
                Some(ColorFormat::Hex),
                5,
                "#00000080",
            ),
            (
                red,
                Some(ColorFormat::Space(Oklch)),
                3,
                "oklch(0.63 0.26 29)",
            ),
            (color("oklch(0.5 0 none)"), None, 5, "oklch(0.5 0 none)"),
            (
                convert_color(color("hsl(120 50% 50%)"), Hsv),
                None,
                5,
                "hsl(120 50% 50%)",
            ),
            (
                color("white"),
                Some(ColorFormat::Space(Oklch)),
                5,
                "oklch(1 0 0)",
            ),
            (
                color("color(display-p3 1 0 0)"),
                Some(ColorFormat::Hex),
                5,
                "#ff0000",
            ),
        ] {
            assert_eq!(
                format_color(source, format, ColorFormatOptions { precision }),
                expected
            );
        }
    }

    #[test]
    fn css_serialization_rounds_exact_midpoints_away_from_zero() {
        let source = Color::new(Oklab, [0.125, -0.125, 0.125], 0.125);
        assert_eq!(
            format_color(source, None, ColorFormatOptions { precision: 3 }),
            "oklab(0.13 -0.13 0.13 / 0.13)"
        );
        let source = Color::new(Oklab, [0.015, -0.015, 0.015], 1.0);
        assert_eq!(
            format_color(source, None, ColorFormatOptions { precision: 3 }),
            "oklab(0.01 -0.01 0.01)"
        );
    }

    #[test]
    fn gamut_mapping_preserves_color_and_maps_endpoints() {
        let wide = color("oklch(0.7 0.4 150)");
        for gamut in [ColorGamut::Srgb, ColorGamut::P3] {
            let mapped = to_gamut(wide, gamut);
            let [lightness, chroma, hue] = mapped.values();
            assert_eq!(mapped.space, Oklch);
            assert!(is_in_gamut(mapped, gamut));
            assert!((lightness - 0.7).abs() < 0.05);
            assert!((hue - 150.0).abs() < 5.0);
            assert!(chroma < 0.3);
        }
        let red = color("red");
        assert_eq!(to_gamut(red, ColorGamut::Srgb), red);
        assert_eq!(
            hex(to_gamut(color("oklch(1.2 0.2 30)"), ColorGamut::Srgb)),
            "#ffffff"
        );
        assert_eq!(
            hex(to_gamut(color("lab(0 40 40)"), ColorGamut::Srgb)),
            "#000000"
        );
    }

    #[test]
    fn oklab_distance_and_default_mixing() {
        let (red, white, black) = (color("red"), color("white"), color("black"));
        assert_eq!(color_distance(red, red), 0.0);
        assert!(color_distance(red, color("#fe0000")) < 0.02);
        assert!((color_distance(black, white) - 1.0).abs() < 0.000005);
        let mixed = mix_color(white, black, 0.5, ColorMixOptions::default());
        assert_eq!(mixed.space, Oklab);
        near(mixed, [0.5, 0.0, 0.0], 4);
        let mixed = mix_color(
            red,
            color("blue"),
            0.25,
            ColorMixOptions {
                space: Srgb,
                ..Default::default()
            },
        );
        assert_eq!(
            format_color(mixed, None, Default::default()),
            "rgb(191.25 0 63.75)"
        );
    }

    #[test]
    fn follows_each_hue_interpolation_arc() {
        use ColorHueInterpolation::*;
        let red = color("hsl(350 100% 50%)");
        let orange = color("hsl(30 100% 50%)");
        for (first, second, hue, expected) in [
            (red, orange, Shorter, 10.0),
            (red, orange, Longer, 190.0),
            (orange, red, Increasing, 190.0),
            (orange, red, Decreasing, 10.0),
        ] {
            near(
                mix_color(first, second, 0.5, ColorMixOptions { space: Hsl, hue }),
                [expected, 100.0, 50.0],
                2,
            );
        }
    }
}
