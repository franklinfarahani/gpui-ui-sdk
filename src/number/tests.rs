use super::*;

fn range(min: f64, max: f64, step: f64) -> StepRange {
    StepRange { min, max, step }
}

#[test]
fn grid_rounding_and_unbounded_steps_follow_number_tests() {
    for (value, decimals) in [(1.0, 0), (0.25, 2), (1e-7, 7), (1.5e-7, 8)] {
        assert_eq!(decimals_of(value), decimals);
    }
    assert_eq!(round_to(2.5, 0), 3.0);
    assert_eq!(round_to(-2.5, 0), -3.0);
    for (value, grid, expected) in [
        (0.30000000000000004, range(0.0, 1.0, 0.1), 0.3),
        (7.0, range(1.0, 100.0, 5.0), 6.0),
        (-3.4, range(-10.0, 10.0, 0.5), -3.5),
        (100.0, range(0.0, 100.0, 3.0), 99.0),
        (12.37, range(f64::NEG_INFINITY, f64::INFINITY, 1.0), 12.0),
        (12.37, range(f64::NEG_INFINITY, f64::INFINITY, 0.25), 12.25),
    ] {
        assert_eq!(
            scrub_to(value, grid.into(), true, ScrubEase::Off).value,
            expected
        );
    }
    let grid = range(0.0, 10.0, 1.0);
    for (value, steps, expected) in [(1.5, 1., 2.), (1.5, -1., 1.), (2., 1., 3.), (10., 1., 10.)] {
        assert_eq!(step_value(value, steps, grid), expected);
    }
    let grid = range(0., 1., 0.1);
    assert_eq!((0..3).fold(0., |value, _| step_value(value, 1., grid)), 0.3);
    assert_eq!(step_value(0., 1., range(0., 1., 1e-7)), 1e-7);
    let cents = range(f64::NEG_INFINITY, f64::INFINITY, 0.01);
    assert_eq!(
        scrub_to(98_765_432_101.23, cents.into(), true, ScrubEase::Off).value,
        98_765_432_101.23
    );
    assert_eq!(step_value(98_765_432_101.23, 1., cents), 98_765_432_101.24);
}

#[test]
fn public_grid_uses_the_pinned_fifteen_digit_tie_rounding_and_invalid_steps() {
    let unbounded = range(f64::NEG_INFINITY, f64::INFINITY, 1.);
    assert_eq!(
        step_value(1_234_567_890_123_445., 1., unbounded),
        1_234_567_890_123_451.
    );
    assert_eq!(
        step_value(-1_234_567_890_123_445., -1., unbounded),
        -1_234_567_890_123_451.
    );
    for step in [0., -1., f64::NAN] {
        let invalid = range(0., 10., step);
        assert_eq!(max_on_grid(invalid), 10.);
        assert_eq!(step_value(1.4, 1., invalid), 2.4);
    }
}

#[test]
fn values_and_fractions_follow_linear_logarithmic_and_custom_scales() {
    let linear = NumberScale::Linear;
    assert_eq!(fraction_of(50., range(0., 200., 0.), linear), 0.25);
    assert_eq!(value_at(0.25, range(0., 200., 0.), linear), 50.);
    assert_eq!(fraction_of(-5., range(0., 10., 0.), linear), 0.);
    assert_eq!(fraction_of(15., range(0., 10., 0.), linear), 1.);
    assert_eq!(fraction_of(5., range(3., 3., 0.), linear), 0.);
    let log = NumberScale::Log;
    let spans = range(20., 20_000., 0.);
    assert!((fraction_of(200., range(2., 2000., 0.), log) - 2. / 3.).abs() < 1e-10);
    assert!((value_at(0.5, spans, log) - 400_000.0_f64.sqrt()).abs() < 1e-10);
    assert!((value_at(fraction_of(1234., spans, log), spans, log) - 1234.).abs() < 1e-10);
    let squared = NumberScale::Custom {
        to: f64::sqrt,
        from: |position| position * position,
    };
    assert_eq!(fraction_of(25., range(0., 100., 0.), squared), 0.5);
    assert_eq!(value_at(0.5, range(0., 100., 0.), squared), 25.);
}

#[test]
fn key_moves_respect_modifiers_direction_arrow_filter_and_composition() {
    use NumberMove::{Decrease, Increase};
    use NumberStepSize::{Large, Small, Step};
    let key = |name| gpui::Keystroke::parse(name).unwrap();
    let defaults = NumberKeyOptions::default();
    for (name, movement) in [
        ("up", Some(Increase(Step))),
        ("right", Some(Increase(Step))),
        ("shift-left", Some(Decrease(Large))),
        ("alt-down", Some(Decrease(Small))),
        ("pageup", Some(Increase(Large))),
        ("pagedown", Some(Decrease(Large))),
        ("home", Some(NumberMove::Min)),
        ("end", Some(NumberMove::Max)),
        ("a", None),
    ] {
        assert_eq!(step_from_key(&key(name), defaults, false), movement);
    }
    assert_eq!(step_from_key(&key("down"), defaults, true), None);
    let rtl = NumberKeyOptions {
        dir: NumberDirection::Rtl,
        ..defaults
    };
    assert_eq!(
        step_from_key(&key("right"), rtl, false),
        Some(Decrease(Step))
    );
    let vertical = NumberKeyOptions {
        orientation: NumberOrientation::Vertical,
        ..rtl
    };
    assert_eq!(
        step_from_key(&key("right"), vertical, false),
        Some(Increase(Step))
    );
    let field = NumberKeyOptions {
        arrows: NumberArrows::Vertical,
        ..defaults
    };
    assert_eq!(step_from_key(&key("left"), field, false), None);
    let horizontal = NumberKeyOptions {
        arrows: NumberArrows::Horizontal,
        ..rtl
    };
    assert_eq!(step_from_key(&key("up"), horizontal, false), None);
    assert_eq!(
        step_from_key(&key("right"), horizontal, false),
        Some(Decrease(Step))
    );
    let grid = NumberRange {
        large_step: Some(20.),
        ..range(0., 100., 5.).into()
    };
    assert_eq!(
        step_by(
            50.,
            step_from_key(&key("shift-right"), defaults, false).unwrap(),
            grid,
            true
        ),
        70.
    );
}

#[test]
fn scrub_and_step_use_the_grid_and_snap_points() {
    use NumberMove::{Decrease, Increase};
    use NumberStepSize::{Large, Small, Step};
    let timeline = NumberRange {
        large_step: Some(5.),
        small_step: Some(0.01),
        snap: Some(NumberSnap {
            points: &[0., 9.5, 24., 38.5, 52.],
            threshold: 1.5,
        }),
        ..range(0., 60., 0.1).into()
    };
    for (pointer, expected, point) in [
        (23., 24., Some(24.)),
        (25.4, 24., Some(24.)),
        (25.6, 25.6, None),
        (30.04, 30., None),
    ] {
        assert_eq!(
            scrub_to(pointer, timeline, true, ScrubEase::Off),
            NumberScrub {
                value: expected,
                point
            }
        );
    }
    assert_eq!(
        scrub_to(23.456, timeline, false, ScrubEase::Off).value,
        23.5
    );
    assert_eq!(
        scrub_to(
            23.456,
            NumberRange {
                step: 0.,
                ..timeline
            },
            false,
            ScrubEase::Off
        )
        .value,
        23.456
    );
    assert_eq!(
        scrub_to(22.5, timeline, true, ScrubEase::Linear).value,
        22.5
    );
    assert_eq!(
        scrub_to(23.25, timeline, true, ScrubEase::Linear).value,
        23.625
    );
    assert_eq!(
        scrub_to(23.25, timeline, true, ScrubEase::Curve(|t| t * t)).value,
        23.4375
    );
    assert_eq!(step_by(22.4, Increase(Step), timeline, true), 24.);
    assert_eq!(step_by(22.3, Increase(Step), timeline, true), 22.4);
    assert_eq!(step_by(24., Increase(Step), timeline, true), 24.1);
    assert_eq!(step_by(24.1, Decrease(Step), timeline, true), 24.);
    assert_eq!(step_by(36., Increase(Large), timeline, true), 38.5);
    assert_eq!(step_by(36., Increase(Large), timeline, false), 41.);
    assert_eq!(step_by(36., Increase(Small), timeline, false), 36.01);
    assert_eq!(step_by(36., NumberMove::Min, timeline, true), 0.);
    assert_eq!(
        step_by(36., NumberMove::Max, range(0., 100., 3.).into(), true),
        99.
    );
}

#[test]
fn locale_facade_reuses_formatters_and_reads_input() {
    let locale = Some("de-DE");
    assert!(Rc::ptr_eq(
        &number_formatter(locale, None),
        &number_formatter(locale, None)
    ));
    assert_eq!(format_number(Some(1234.5), locale, None), "1.234,5");
    assert_eq!(parse_number("1.234,5", locale, None), Some(1234.5));
    assert!(is_partial_number("-", locale, None, true));
    assert!(!is_partial_number("-", locale, None, false));
    assert_eq!(parse_range("1 / 3.5"), Some(vec![1., 3.5]));
    assert_eq!(parse_range("0x10/0b10/0o10"), Some(vec![16., 2., 8.]));
    assert_eq!(parse_range("1 /"), None);
}

#[test]
fn bounded_controls_recognize_their_written_values_after_origin_subtraction() {
    let grid = range(10., 11., 0.1);
    let terminal = range(10., 10.1, 0.1);
    // These are the pinned results using a 15-significant-digit count.
    assert_eq!(step_value(10.1, 1., grid), 10.1);
    assert_eq!(step_value(10.2, 1., grid), 10.2);
    assert_eq!(max_on_grid(terminal), 10.);

    assert_eq!(grid.step_by(10.1, 1), 10.2);
    assert_eq!(grid.step_by(10.3, -1), 10.2);
    assert_eq!(grid.step_by(10.099, 1), 10.1);
    assert_eq!(terminal.max_on_grid(), 10.1);
    assert_eq!(
        grid.key_target(10.1, super::domain::NumberKey::Up, Default::default()),
        Some(10.2)
    );
}

#[test]
fn public_number_parsing_strips_locale_grouping_before_validation() {
    for (text, locale, expected) in [
        ("1,", "en-US", 1.0),
        ("1,,234,.5", "en-US", 1234.5),
        ("1  234,5", "fr-FR", 1234.5),
        ("1 234, 5", "fr-FR", 1234.5),
        ("1’'234.5", "de-CH", 1234.5),
    ] {
        assert_eq!(parse_number(text, Some(locale), None), Some(expected));
        assert!(is_partial_number(text, Some(locale), None, true));
    }
    for (text, locale) in [("1.2,34", "en-US"), ("1,5.3", "de-DE")] {
        assert_eq!(parse_number(text, Some(locale), None), None);
        assert!(!is_partial_number(text, Some(locale), None, true));
    }
    assert_eq!(parse_number(",", Some("en-US"), None), None);
    assert!(!is_partial_number("-1,", Some("en-US"), None, false));

    let native = NumberFormatOptions::new("en-US");
    assert_eq!(native.parse("1,"), Some(1.));
    assert_eq!(native.parse("1,,2"), Some(12.));
}

#[test]
fn number_edits_follow_the_locale_and_explicit_precision() {
    assert_eq!(parse_number("(1)", Some("en-US"), None), Some(-1.));
    assert!(!is_partial_number("(1)", Some("en-US"), None, false));
    assert_eq!(parse_number("١٢٣", Some("en-US"), None), None);
    assert_eq!(parse_number("๑๒๓", Some("th-u-nu-thai"), None), Some(123.));
    let fixed = NumberFormatOptions {
        maximum_fraction_digits: Some(1),
        ..Default::default()
    };
    assert_eq!(fixed.with_step_precision(0.001).format(Some(1.25)), "1.3");
}

#[test]
fn localized_decimal_format_preserves_the_shortest_decimal_before_rounding() {
    let fixed = NumberFormatOptions {
        maximum_fraction_digits: Some(2),
        ..Default::default()
    };
    assert_eq!(fixed.format(Some(1.005)), "1.01");
    assert_eq!(fixed.format(Some(1.005_f64.next_down())), "1");
    assert_eq!(
        fixed.format(Some(1000000000000000100.)),
        "1,000,000,000,000,000,100"
    );
    assert_eq!(format_number(Some(1234.5), Some("es-ES"), None), "1234,5");
}

#[test]
fn compact_parts_and_ranges_use_the_local_magnitude_and_separator() {
    let options = NumberFormatOptions {
        notation: NumberNotation::Compact,
        ..Default::default()
    };
    let format = Some(NumberFormat::Options(&options));
    for (locale, expected, range) in [
        ("en-US", "1.2M", "1.2M – 9.8M"),
        ("de-DE", "1,2 Mio.", "1,2–9,8 Mio."),
        ("ja-JP", "123万", "123万 ～ 980万"),
        ("zh-CN", "123万", "123万 - 980万"),
        ("ar-EG", "١٫٢ مليون", "١٫٢–٩٫٨ مليون"),
        ("hi-IN", "12 लाख", "12–98 लाख"),
    ] {
        let parts = format_number_to_parts(Some(1_234_567.), Some(locale), format);
        assert!(parts.iter().any(|p| p.kind == NumberPartKind::Compact));
        assert_eq!(
            parts.into_iter().map(|p| p.value).collect::<String>(),
            expected
        );
        assert_eq!(
            format_number_range(1_234_567., 9_800_000., Some(locale), format),
            range
        );
    }
    assert_eq!(options.format(Some(999_999.)), "1M");
}

#[test]
fn significant_precision_and_localized_units_survive_round_trip() {
    let format = NumberFormatOptions {
        minimum_significant_digits: Some(3),
        maximum_significant_digits: Some(3),
        ..Default::default()
    };
    for (n, label) in [(0.001235, "0.00124"), (9999., "10,000"), (1.2, "1.20")] {
        assert_eq!(format.format(Some(n)), label);
    }
    for (locale, label) in [
        ("hi-IN", "88 कि॰मी॰/घं॰"),
        ("ar-EG", "٨٨ كم/س"),
        ("ja-JP", "88 km/h"),
    ] {
        let options = NumberFormatOptions {
            style: NumberStyle::Unit("kilometer-per-hour".into()),
            ..NumberFormatOptions::new(locale)
        };
        assert_eq!(options.format(Some(88.)), label);
        assert_eq!(parse_number(label, None, Some(&options)), Some(88.));
    }
}

#[test]
fn currency_separators_and_group_widths_follow_the_resolved_profile() {
    let eur = NumberFormatOptions {
        style: NumberStyle::Currency("EUR".into()),
        ..Default::default()
    };
    for (locale, expected) in [
        ("de-AT", "€ 1.234,50"),
        ("fr-CH", "1'234.50 €"),
        ("en-BE", "€1,234.50"),
    ] {
        let value = format_number(
            Some(1234.5),
            Some(locale),
            Some(NumberFormat::Options(&eur)),
        );
        assert_eq!(value, expected, "{locale}");
        assert_eq!(parse_number(&value, Some(locale), Some(&eur)), Some(1234.5));
    }
    for (locale, value, label) in [
        ("tok", 123456.7, "12 34 56,7"),
        ("ee", 12345., "12345"),
        ("ee", 123456., "123,456"),
    ] {
        assert_eq!(format_number(Some(value), Some(locale), None), label);
        assert_eq!(parse_number(label, Some(locale), None), Some(value));
    }
}
