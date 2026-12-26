use super::{ColorSpace::*, *};

fn color(text: &str) -> Color {
    parse_color(text).unwrap_or_else(|| panic!("{text} isn't a color"))
}

fn coords_of(text: &str, space: ColorSpace) -> [Option<f64>; 3] {
    convert_color(color(text), space).coords
}

fn close_to(actual: f64, expected: f64, digits: i32) -> bool {
    (actual - expected).abs() < 10_f64.powi(-digits) / 2.0
}

#[track_caller]
fn expect_close(actual: f64, expected: f64, digits: i32) {
    assert!(
        close_to(actual, expected, digits),
        "{actual} isn't {expected} to {digits} digits"
    );
}

#[track_caller]
fn expect_coords(coords: [Option<f64>; 3], expected: [Option<f64>; 3], digits: i32) {
    for (value, expected) in coords.into_iter().zip(expected) {
        match expected {
            None => assert_eq!(value, None),
            Some(expected) => expect_close(value.unwrap(), expected, digits),
        }
    }
}

fn some(values: [f64; 3]) -> [Option<f64>; 3] {
    values.map(Some)
}

fn opaque(space: ColorSpace, values: [f64; 3], alpha: f64) -> Color {
    Color {
        space,
        coords: some(values),
        alpha,
    }
}

fn format(color: Color, format: Option<ColorFormat>) -> String {
    format_color(color, format, ColorFormatOptions::default())
}

fn in_space(space: ColorSpace) -> ColorMixOptions {
    ColorMixOptions {
        space,
        ..Default::default()
    }
}

mod parsing {
    use super::*;

    #[test]
    fn reads_hex_in_every_length() {
        assert_eq!(color("#f00"), opaque(Srgb, [1.0, 0.0, 0.0], 1.0));
        expect_close(color("#ff000080").alpha, 0.502, 3);
        assert_eq!(color("#F0F8").coords, some([1.0, 0.0, 1.0]));
        assert_eq!(parse_color("#12"), None);
    }

    #[test]
    fn reads_named_colors_and_transparent_in_any_case() {
        assert_eq!(color("RebeccaPurple"), opaque(Srgb, [0.4, 0.2, 0.6], 1.0));
        assert_eq!(color("transparent"), opaque(Srgb, [0.0, 0.0, 0.0], 0.0));
        assert_eq!(parse_color("currentcolor"), None);
        assert_eq!(parse_color("constructor"), None);
    }

    #[test]
    fn reads_modern_and_legacy_rgb_and_hsl() {
        assert_eq!(
            color("rgb(255 0 0 / 50%)"),
            opaque(Srgb, [1.0, 0.0, 0.0], 0.5)
        );
        assert_eq!(
            color("rgba(255, 0, 0, 0.5)"),
            opaque(Srgb, [1.0, 0.0, 0.0], 0.5)
        );
        assert_eq!(color("rgb(100% 50% 0%)").coords, some([1.0, 0.5, 0.0]));
        assert_eq!(
            color("hsl(120deg 50% 25%)"),
            opaque(Hsl, [120.0, 50.0, 25.0], 1.0)
        );
        assert_eq!(
            color("hsla(0.5turn, 50%, 25%, 1)").coords,
            some([180.0, 50.0, 25.0])
        );
    }

    #[test]
    fn keeps_the_space_a_color_is_written_in() {
        assert_eq!(color("hwb(200 10% 20%)").space, Hwb);
        assert_eq!(
            color("lab(50% 50% -50%)"),
            opaque(Lab, [50.0, 62.5, -62.5], 1.0)
        );
        assert_eq!(color("oklch(70% 50% 2rad)").coords[0], Some(0.7));
        assert_eq!(color("oklch(70% 50% 2rad)").coords[1], Some(0.2));
        assert_eq!(color("color(display-p3 1 0 0)").space, DisplayP3);
        assert_eq!(color("color(xyz 0.5 0.5 0.5)").space, XyzD65);
    }

    #[test]
    fn reads_none_as_a_missing_channel() {
        assert_eq!(
            color("oklch(0.7 0.1 none)").coords,
            [Some(0.7), Some(0.1), None]
        );
        assert_eq!(parse_color("rgb(none, 0, 0)"), None);
    }

    #[test]
    fn clamps_where_css_clamps() {
        assert_eq!(
            color("rgb(300 -20 0 / 2)"),
            opaque(Srgb, [1.0, 0.0, 0.0], 1.0)
        );
        assert_eq!(color("oklch(1.5 -0.1 0)").coords, some([1.0, 0.0, 0.0]));
        assert_eq!(color("color(display-p3 1.2 0 0)").coords[0], Some(1.2));
    }

    #[test]
    fn returns_none_for_text_that_isnt_a_color() {
        for text in [
            "",
            "red blue",
            "rgb(1 2)",
            "hsl(10% 50% 50%)",
            "lab(50 1deg 0)",
            "oklch(0.5 0.1 1 / 1 / 1)",
        ] {
            assert_eq!(parse_color(text), None, "{text:?}");
        }
    }

    #[test]
    fn rejects_a_long_number_with_a_bad_suffix_in_linear_time() {
        let text = format!("rgb({}x 0 0)", "1".repeat(50_000));
        let start = std::time::Instant::now();
        assert_eq!(parse_color(&text), None);
        assert!(start.elapsed() < std::time::Duration::from_millis(100));
    }

    #[test]
    fn reads_css_color_functions_back_as_css() {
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
            assert_eq!(format(color(source), None), expected);
        }
        for invalid in [
            "navyy",
            "rgb(1 2 3 / .5 / .4)",
            "hsla(none,10%,20%,.5)",
            "rgb(1 2 3deg)",
        ] {
            assert_eq!(parse_color(invalid), None, "{invalid}");
        }
    }

    #[test]
    fn follows_javascript_whitespace_and_line_breaks() {
        for invalid in ["rgb(\n255 0 0)", "rgb(255 0 0\u{2028})"] {
            assert_eq!(parse_color(invalid), None, "{invalid:?}");
        }
        assert_eq!(parse_color("rgb(255\u{a0}0 0)"), parse_color("red"));
        assert_eq!(parse_color("\u{feff}red\u{3000}"), parse_color("red"));
        assert_eq!(parse_color("\u{85}red"), None);
        assert_eq!(
            color("rgb(1.e1 +.5e+1 0)").coords,
            some([10.0 / 255.0, 5.0 / 255.0, 0.0])
        );
    }

    #[test]
    fn keeps_overflow_where_css_doesnt_clamp() {
        assert_eq!(color("rgb(1e999 -1e999 0 / 1e999)"), color("red"));
        assert_eq!(color("oklch(1e999 -1e999 0)").coords, some([1.0, 0.0, 0.0]));
        assert_eq!(parse_color("rgb(inf 0 0)"), None);
        assert_eq!(
            color("color(display-p3 1e999 0 0)").coords[0],
            Some(f64::INFINITY)
        );
        assert!(color("hsl(1e999 0% 0%)").coords[0].unwrap().is_nan());
    }
}

mod converting {
    use super::*;

    // sRGB red in each space, as CSS Color 4 and its sample code convert it.
    #[test]
    fn matches_css_color_4_for_srgb_red() {
        expect_coords(
            coords_of("red", Oklab),
            some([0.62796, 0.22486, 0.12585]),
            4,
        );
        expect_coords(
            coords_of("red", Oklch),
            some([0.62796, 0.25768, 29.2339]),
            3,
        );
        expect_coords(coords_of("red", Lab), some([54.2905, 80.8049, 69.891]), 3);
        expect_coords(coords_of("red", Lch), some([54.2905, 106.8372, 40.8577]), 3);
        expect_coords(
            coords_of("red", DisplayP3),
            some([0.91749, 0.20029, 0.13856]),
            4,
        );
        expect_coords(
            coords_of("red", XyzD65),
            some([0.41239, 0.21264, 0.01933]),
            4,
        );
    }

    #[test]
    fn goes_through_hsl_hsv_and_hwb() {
        expect_coords(
            coords_of("#7654cd", Hsl),
            some([256.8595, 54.7511, 56.6667]),
            4,
        );
        expect_coords(
            coords_of("#7654cd", Hsv),
            some([256.8595, 59.0244, 80.3922]),
            4,
        );
        expect_coords(
            coords_of("#7654cd", Hwb),
            some([256.8595, 32.9412, 19.6078]),
            4,
        );
        assert_eq!(
            format(
                convert_color(color("hwb(256.8595 32.9412% 19.6078%)"), Srgb),
                Some(ColorFormat::Hex)
            ),
            "#7654cd"
        );
    }

    #[test]
    fn round_trips_through_every_space() {
        let start = color("#7654cd");
        for space in [
            SrgbLinear, DisplayP3, Hsl, Hsv, Hwb, Lab, Lch, Oklab, Oklch, XyzD50,
        ] {
            expect_coords(
                convert_color(convert_color(start, space), Srgb).coords,
                start.coords,
                6,
            );
        }
    }

    #[test]
    fn round_trips_with_alpha_through_every_space() {
        let origin = color("rgb(39 118 216 / 73%)");
        for space in [
            SrgbLinear, DisplayP3, Hsl, Hsv, Hwb, Lab, Lch, Oklab, Oklch, XyzD50, XyzD65,
        ] {
            let converted = convert_color(origin, space);
            assert_eq!(converted.space, space);
            assert_eq!(converted.alpha, 0.73);
            assert!(color_distance(origin, converted) < 1e-6, "{space:?}");
        }
    }

    #[test]
    fn keeps_an_out_of_gamut_color_through_hsl() {
        let light = opaque(Srgb, [1.2, 1.1, 1.0], 1.0);
        expect_coords(
            convert_color(convert_color(light, Hsl), Srgb).coords,
            light.coords,
            6,
        );
    }

    #[test]
    fn marks_the_hue_of_a_grey_as_missing() {
        assert_eq!(coords_of("white", Oklch)[2], None);
        assert_eq!(coords_of("#808080", Hsl)[0], None);
        assert_eq!(coords_of("black", Lch)[2], None);
    }

    #[test]
    fn counts_a_missing_channel_as_0() {
        expect_coords(
            coords_of("oklch(0.7 none 120)", Srgb),
            coords_of("oklch(0.7 0 0)", Srgb),
            4,
        );
    }

    #[test]
    fn returns_the_color_itself_in_its_own_space_and_keeps_its_alpha() {
        let red = color("rgb(255 0 0 / 0.5)");
        assert_eq!(convert_color(red, Srgb), red);
        assert_eq!(convert_color(red, Oklch).alpha, 0.5);
    }
}

mod formatting {
    use super::*;

    #[test]
    fn writes_each_space_in_its_css_syntax() {
        let red = color("red");
        assert_eq!(format(red, None), "rgb(255 0 0)");
        assert_eq!(format(red, Some(ColorFormat::Hex)), "#ff0000");
        assert_eq!(format(red, Some(ColorFormat::Hsl)), "hsl(0 100% 50%)");
        assert_eq!(
            format(red, Some(ColorFormat::Oklch)),
            "oklch(0.628 0.2577 29.23)"
        );
        assert_eq!(format(red, Some(ColorFormat::Lab)), "lab(54.29 80.8 69.89)");
        assert_eq!(
            format(red, Some(ColorFormat::DisplayP3)),
            "color(display-p3 0.9175 0.2003 0.1386)"
        );
    }

    #[test]
    fn writes_alpha_after_a_slash_and_in_hex_as_a_fourth_byte() {
        assert_eq!(
            format(color("rgb(255 0 0 / 0.5)"), None),
            "rgb(255 0 0 / 0.5)"
        );
        assert_eq!(
            format(color("rgb(0 0 0 / 0.5)"), Some(ColorFormat::Hex)),
            "#00000080"
        );
    }

    #[test]
    fn hex_rounds_at_the_adjacent_channel_values_around_a_half_byte() {
        for (midpoint, expected) in [
            (0.5_f64.next_down(), "#7f7f7f7f"),
            (0.5, "#80808080"),
            (0.5_f64.next_up(), "#80808080"),
        ] {
            let color = opaque(Srgb, [midpoint; 3], midpoint);
            assert_eq!(format(color, Some(ColorFormat::Hex)), expected);
        }
    }

    #[test]
    fn rounds_to_the_precision() {
        assert_eq!(
            format_color(
                color("red"),
                Some(ColorFormat::Oklch),
                ColorFormatOptions { precision: 3 }
            ),
            "oklch(0.63 0.26 29)"
        );
        assert_eq!(
            format(color("oklch(0.5 0 none)"), None),
            "oklch(0.5 0 none)"
        );
    }

    #[test]
    fn rounds_exact_midpoints_away_from_zero_like_to_fixed() {
        let options = ColorFormatOptions { precision: 3 };
        let source = opaque(Oklab, [0.125, -0.125, 0.125], 0.125);
        assert_eq!(
            format_color(source, None, options),
            "oklab(0.13 -0.13 0.13 / 0.13)"
        );
        let source = opaque(Oklab, [0.015, -0.015, 0.015], 1.0);
        assert_eq!(
            format_color(source, None, options),
            "oklab(0.01 -0.01 0.01)"
        );
    }

    #[test]
    fn writes_hsv_as_hsl() {
        assert_eq!(
            format(convert_color(color("hsl(120 50% 50%)"), Hsv), None),
            "hsl(120 50% 50%)"
        );
    }

    #[test]
    fn writes_a_hue_lost_in_conversion_as_0() {
        assert_eq!(
            format(color("white"), Some(ColorFormat::Oklch)),
            "oklch(1 0 0)"
        );
    }

    #[test]
    fn clips_a_wide_color_to_fit_an_srgb_format() {
        assert_eq!(
            format(color("color(display-p3 1 0 0)"), Some(ColorFormat::Hex)),
            "#ff0000"
        );
    }
}

mod gamut {
    use super::*;

    #[test]
    fn says_which_screens_can_show_a_color() {
        assert!(is_in_gamut(color("red"), ColorGamut::Srgb));
        assert!(!is_in_gamut(
            color("color(display-p3 1 0 0)"),
            ColorGamut::Srgb
        ));
        assert!(is_in_gamut(
            color("color(display-p3 1 0 0)"),
            ColorGamut::P3
        ));
        assert!(!is_in_gamut(color("oklch(0.7 0.4 150)"), ColorGamut::P3));
    }

    #[test]
    fn gamut_checks_use_the_css_round_trip_tolerance() {
        for (space, gamut) in [(Srgb, ColorGamut::Srgb), (DisplayP3, ColorGamut::P3)] {
            for (channel, expected) in [
                (-0.000075, true),
                (1.000075, true),
                ((-0.000075_f64).next_down(), false),
                (1.000075_f64.next_up(), false),
            ] {
                let color = Color {
                    space,
                    coords: [Some(channel), Some(0.5), None],
                    alpha: 0.4,
                };
                assert_eq!(is_in_gamut(color, gamut), expected, "{color:?}");
            }
        }
    }

    #[test]
    fn maps_a_color_into_the_gamut_keeping_its_lightness_and_hue() {
        let wide = color("oklch(0.7 0.4 150)");
        for gamut in [ColorGamut::Srgb, ColorGamut::P3] {
            let mapped = to_gamut(wide, gamut);
            let [lightness, chroma, hue] = mapped.coords;
            assert_eq!(mapped.space, Oklch);
            assert!(is_in_gamut(mapped, gamut));
            expect_close(lightness.unwrap(), 0.7, 1);
            assert!((hue.unwrap() - 150.0).abs() < 5.0);
            assert!(chroma.unwrap() < 0.3);
        }
    }

    #[test]
    fn keeps_alpha_when_mapping() {
        let p3 = color("color(display-p3 1 0 0 / .7)");
        let mapped = to_gamut(p3, ColorGamut::Srgb);
        assert!(is_in_gamut(mapped, ColorGamut::Srgb));
        assert_eq!(mapped.alpha, 0.7);
    }

    #[test]
    fn leaves_a_color_that_fits_as_it_is() {
        let red = color("red");
        assert_eq!(to_gamut(red, ColorGamut::Srgb), red);
    }

    #[test]
    fn maps_colors_past_white_and_black_to_them() {
        assert_eq!(
            format(
                to_gamut(color("oklch(1.2 0.2 30)"), ColorGamut::Srgb),
                Some(ColorFormat::Hex)
            ),
            "#ffffff"
        );
        assert_eq!(
            format(
                to_gamut(color("lab(0 40 40)"), ColorGamut::Srgb),
                Some(ColorFormat::Hex)
            ),
            "#000000"
        );
    }
}

mod comparing {
    use super::*;

    #[test]
    fn gives_the_wcag_2_contrast_ratio() {
        expect_close(contrast_ratio(color("black"), color("white")), 21.0, 5);
        expect_close(contrast_ratio(color("white"), color("black")), 21.0, 5);
        expect_close(contrast_ratio(color("#777"), color("#fff")), 4.48, 2);
        assert_eq!(contrast_ratio(color("red"), color("red")), 1.0);
    }

    #[test]
    fn measures_how_different_two_colors_look_in_oklab() {
        assert_eq!(color_distance(color("red"), color("red")), 0.0);
        assert!(color_distance(color("red"), color("#fe0000")) < 0.02);
        expect_close(color_distance(color("black"), color("white")), 1.0, 5);
    }
}

mod mixing {
    use super::*;

    #[test]
    fn mixes_halfway_in_oklab_by_default_like_color_mix() {
        let mixed = mix_color(
            color("white"),
            color("black"),
            0.5,
            ColorMixOptions::default(),
        );
        assert_eq!(mixed.space, Oklab);
        expect_coords(mixed.coords, some([0.5, 0.0, 0.0]), 4);
        assert_eq!(
            format(
                mix_color(color("red"), color("blue"), 0.25, in_space(Srgb)),
                None
            ),
            "rgb(191.25 0 63.75)"
        );
    }

    #[test]
    fn takes_the_shorter_way_around_the_hue_wheel_or_the_one_asked_for() {
        use ColorHueInterpolation::*;
        let red = color("hsl(350 100% 50%)");
        let orange = color("hsl(30 100% 50%)");
        for (first, second, hue, expected) in [
            (red, orange, Shorter, 10.0),
            (red, orange, Longer, 190.0),
            (orange, red, Increasing, 190.0),
            (orange, red, Decreasing, 10.0),
        ] {
            let mixed = mix_color(first, second, 0.5, ColorMixOptions { space: Hsl, hue });
            expect_close(mixed.coords[0].unwrap(), expected, 2);
        }
    }

    #[test]
    fn mixes_premultiplied_by_alpha_and_a_missing_channel_takes_the_others() {
        let mixed = mix_color(
            color("rgb(255 0 0 / 0)"),
            color("rgb(0 0 255)"),
            0.5,
            in_space(Srgb),
        );
        assert_eq!(mixed.alpha, 0.5);
        expect_coords(mixed.coords, some([0.0, 0.0, 1.0]), 4);
        expect_coords(
            mix_color(
                color("oklch(0.6 0 none)"),
                color("oklch(0.8 0.2 120)"),
                0.5,
                in_space(Oklch),
            )
            .coords,
            some([0.7, 0.1, 120.0]),
            4,
        );
    }

    #[test]
    fn mixing_two_fully_transparent_colors_keeps_interpolated_channels() {
        let first = color("rgb(255 none 0 / 0)");
        let second = color("rgb(0 none 255 / 0)");
        let options = in_space(Srgb);
        let midpoint = mix_color(first, second, 0.5, options);
        assert_eq!(midpoint.alpha, 0.0);
        assert_eq!(midpoint.coords, [Some(0.5), None, Some(0.5)]);
        assert_eq!(mix_color(first, second, -1.0, options), first);
        assert_eq!(mix_color(first, second, 2.0, options), second);
    }

    #[test]
    fn keeps_an_opaque_color_against_a_clear_one() {
        assert_eq!(
            mix_color(color("red"), color("#00f0"), 0.5, in_space(Srgb)),
            opaque(Srgb, [1.0, 0.0, 0.0], 0.5)
        );
    }
}
