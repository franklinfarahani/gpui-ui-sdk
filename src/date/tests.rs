use super::*;

fn s(text: &str) -> Option<String> {
    Some(text.to_owned())
}

// Options as upstream's tests write them, like `"2-digit"`.
fn options(
    weekday: Option<&str>,
    year: Option<&str>,
    month: Option<&str>,
    day: Option<&str>,
) -> DateTimeFormatOptions {
    let number = |value: &str| match value {
        "numeric" => NumericFormat::Numeric,
        "2-digit" => NumericFormat::TwoDigit,
        _ => panic!("{value}"),
    };
    DateTimeFormatOptions {
        weekday: weekday.map(|value| match value {
            "long" => NameWidth::Long,
            "short" => NameWidth::Short,
            "narrow" => NameWidth::Narrow,
            _ => panic!("{value}"),
        }),
        year: year.map(number),
        month: month.map(|value| match value {
            "numeric" => MonthFormat::Numeric,
            "2-digit" => MonthFormat::TwoDigit,
            "long" => MonthFormat::Long,
            "short" => MonthFormat::Short,
            "narrow" => MonthFormat::Narrow,
            _ => panic!("{value}"),
        }),
        day: day.map(number),
        ..Default::default()
    }
}

fn style(date_style: &str) -> Option<DateTimeFormatOptions> {
    Some(DateTimeFormatOptions {
        date_style: Some(match date_style {
            "full" => DateStyle::Full,
            "long" => DateStyle::Long,
            "medium" => DateStyle::Medium,
            "short" => DateStyle::Short,
            _ => panic!("{date_style}"),
        }),
        ..Default::default()
    })
}

fn reference(date: &str) -> ParseDateOptions {
    ParseDateOptions {
        reference_date: s(date),
    }
}

fn parse(text: &str, locale: &str) -> Option<String> {
    parse_date(text, Some(locale), ParseDateOptions::default())
}

// ISO dates

#[test]
fn a_real_date_is_an_iso_date_and_an_impossible_one_isnt() {
    assert!(is_iso_date("2026-10-16"));
    assert!(is_iso_date("2028-02-29"));
    assert!(!is_iso_date("2026-02-29"));
    assert!(!is_iso_date("2026-13-01"));
    assert!(!is_iso_date("2026-1-16"));
    assert!(!is_iso_date("2026-10-16T00:00"));
    assert!(!is_iso_date(None));
}

#[test]
fn dates_split_into_their_parts_and_back() {
    assert_eq!(
        date_parts("2026-10-16"),
        Some(DateParts {
            year: 2026,
            month: 10,
            day: 16
        })
    );
    assert_eq!(iso_date(2026, 10, 16), s("2026-10-16"));
    assert_eq!(iso_date(33, 1, 5), s("0033-01-05"));
    assert_eq!(iso_date(2026, 2, 30), None);
}

#[test]
fn a_date_gives_the_year_month_and_day_its_user_saw_in_any_time_zone() {
    let date = time::Date::from_calendar_date(2026, time::Month::October, 16).unwrap();
    assert_eq!(to_iso_date(date.midnight()), s("2026-10-16"));
    let late = date
        .with_hms(23, 59, 0)
        .unwrap()
        .assume_offset(time::UtcOffset::from_hms(-10, 0, 0).unwrap());
    assert_eq!(to_iso_date(late), s("2026-10-16"));
    assert_eq!(to_iso_date(None::<time::Date>), None);
}

#[test]
fn anything_with_a_year_month_and_day_converts_like_a_temporal_plain_date() {
    let parts = DateParts {
        year: 2026,
        month: 10,
        day: 16,
    };
    assert_eq!(to_iso_date(parts), s("2026-10-16"));
    assert_eq!(
        to_iso_date(jiff::civil::date(2026, 10, 16)),
        s("2026-10-16")
    );
    assert_eq!(to_iso_date("2026-10-16"), s("2026-10-16"));
    assert_eq!(to_iso_date("October 16"), None);
}

#[test]
fn months_have_their_lengths_with_february_29_in_leap_years_only() {
    assert_eq!(days_in_month(2026, 1), 31);
    assert_eq!(days_in_month(2026, 4), 30);
    assert_eq!(days_in_month(2026, 2), 28);
    assert_eq!(days_in_month(2028, 2), 29);
    assert_eq!(days_in_month(1900, 2), 28);
    assert_eq!(days_in_month(2000, 2), 29);
    assert_eq!(days_in_month(2026, 13), 0);
}

// date arithmetic

#[test]
fn adding_days_crosses_months_years_and_daylight_saving_changes() {
    assert_eq!(add_days("2026-10-31", 1), "2026-11-01");
    assert_eq!(add_days("2026-12-31", 1), "2027-01-01");
    assert_eq!(add_days("2026-03-01", -1), "2026-02-28");
    assert_eq!(add_days("2026-03-29", -1), "2026-03-28");
    assert_eq!(add_days("2026-10-16", 365), "2027-10-16");
}

#[test]
fn adding_months_keeps_the_day_where_it_can() {
    assert_eq!(add_months("2026-01-31", 1), "2026-02-28");
    assert_eq!(add_months("2028-01-31", 1), "2028-02-29");
    assert_eq!(add_months("2026-03-31", -1), "2026-02-28");
    assert_eq!(add_months("2026-11-16", 2), "2027-01-16");
    assert_eq!(add_months("2026-01-16", -13), "2024-12-16");
}

#[test]
fn adding_years_moves_february_29_to_february_28_in_a_common_year() {
    assert_eq!(add_years("2028-02-29", 1), "2029-02-28");
    assert_eq!(add_years("2026-10-16", -10), "2016-10-16");
}

#[test]
fn arithmetic_stays_within_the_years_an_iso_date_can_hold() {
    assert_eq!(add_days("9999-12-31", 1), "9999-12-31");
    assert_eq!(add_months("0001-01-16", -1), "0001-01-01");
    assert_eq!(add_years("9999-06-01", 1), "9999-12-31");
}

#[test]
fn days_between_counts_whole_days_whatever_the_time_zone() {
    assert_eq!(days_between("2026-03-01", "2026-04-01"), 31);
    assert_eq!(days_between("2026-10-20", "2026-10-16"), -4);
    assert_eq!(days_between("2000-01-01", "2026-10-16"), 9785);
}

#[test]
fn weekdays_count_from_sunday_like_date_get_day() {
    assert_eq!(weekday("2026-10-16"), 5);
    assert_eq!(weekday("2026-10-18"), 0);
    assert_eq!(weekday("1970-01-01"), 4);
    assert_eq!(weekday("1969-12-31"), 3);
    assert_eq!(weekday("0001-01-01"), 1);
}

#[test]
fn weeks_start_on_the_day_asked_for() {
    assert_eq!(start_of_week("2026-10-16", 0), "2026-10-11");
    assert_eq!(start_of_week("2026-10-16", 1), "2026-10-12");
    assert_eq!(start_of_week("2026-10-12", 1), "2026-10-12");
    assert_eq!(start_of_week("2026-10-16", 6), "2026-10-10");
    assert_eq!(end_of_week("2026-10-16", 1), "2026-10-18");
}

#[test]
fn the_end_of_the_month_is_its_last_day() {
    assert_eq!(end_of_month("2026-02-10"), "2026-02-28");
    assert_eq!(end_of_month("2026-10-16"), "2026-10-31");
    assert_eq!(start_of_month("2026-10-16"), "2026-10-01");
    assert!(is_same_month("2026-10-01", "2026-10-31"));
    assert!(!is_same_month("2026-10-01", "2027-10-01"));
}

#[test]
fn a_date_is_clamped_between_optional_bounds() {
    assert_eq!(
        clamp_date("2026-10-16", Some("2026-10-20"), None),
        "2026-10-20"
    );
    assert_eq!(
        clamp_date("2026-10-16", None, Some("2026-10-01")),
        "2026-10-01"
    );
    assert_eq!(clamp_date("2026-10-16", None, None), "2026-10-16");
}

#[test]
#[should_panic(expected = "is not an ISO date")]
fn a_date_that_isnt_real_throws_so_a_bad_value_fails_loudly() {
    let _ = add_days("2026-02-30", 1);
}

// month grids

#[test]
fn six_weeks_starting_on_sunday_with_the_months_around_it_filling_in() {
    let weeks = month_grid("2026-10-16", MonthGridOptions::default());
    assert_eq!(weeks.len(), 6);
    assert_eq!(
        weeks[0],
        [
            "2026-09-27",
            "2026-09-28",
            "2026-09-29",
            "2026-09-30",
            "2026-10-01",
            "2026-10-02",
            "2026-10-03",
        ]
    );
    assert_eq!(weeks[5][6], "2026-11-07");
}

#[test]
fn weeks_start_on_the_locales_day() {
    let monday = MonthGridOptions {
        week_starts_on: Some(1),
        ..Default::default()
    };
    assert_eq!(month_grid("2026-10-01", monday)[0][0], "2026-09-28");
    assert_eq!(month_grid("2026-11-01", monday)[0][0], "2026-10-26");
}

#[test]
fn without_fixed_weeks_a_grid_has_only_the_weeks_the_month_touches() {
    let loose = MonthGridOptions {
        fixed_weeks: Some(false),
        ..Default::default()
    };
    assert_eq!(month_grid("2026-02-01", loose).len(), 4);
    assert_eq!(month_grid("2026-10-01", loose).len(), 5);
    assert_eq!(month_grid("2026-08-01", loose).len(), 6);
}

// first day of the week

#[test]
fn the_first_day_follows_the_locales_region() {
    assert_eq!(first_day_of_week(Some("en-US")), 0);
    assert_eq!(first_day_of_week(Some("en-GB")), 1);
    assert_eq!(first_day_of_week(Some("de")), 1);
    assert_eq!(first_day_of_week(Some("pt-BR")), 0);
    assert_eq!(first_day_of_week(Some("ar-EG")), 6);
}

#[test]
fn a_tags_fw_extension_wins() {
    assert_eq!(first_day_of_week(Some("en-US-u-fw-mon")), 1);
    assert_eq!(first_day_of_week(Some("de-u-fw-sun")), 0);
}

// Upstream deletes `getWeekInfo` to reach these; this port always reads CLDR's regions.
#[test]
fn engines_without_week_info_fall_back_to_cldrs_regions() {
    assert_eq!(first_day_of_week(Some("en-CA")), 0);
    assert_eq!(first_day_of_week(Some("fr-FR")), 1);
    assert_eq!(first_day_of_week(Some("fa-IR")), 6);
    assert_eq!(first_day_of_week(Some("dv-MV")), 5);
    assert_eq!(first_day_of_week(Some("ja")), 0);
}

#[test]
fn a_tag_intl_rejects_starts_weeks_on_monday() {
    assert_eq!(first_day_of_week(Some("not a locale!")), 1);
}

// names and labels

#[test]
fn a_dates_label_is_its_long_form_in_the_locale() {
    assert_eq!(
        format_date("2026-10-16", Some("en-US"), None),
        "Friday, October 16, 2026"
    );
    assert_eq!(
        format_date("2026-10-16", Some("de"), None),
        "Freitag, 16. Oktober 2026"
    );
}

#[test]
fn labels_never_move_a_day_whatever_the_runtimes_time_zone() {
    assert_eq!(
        format_date(
            "2026-10-16",
            Some("en-US"),
            Some(options(None, None, None, Some("numeric")))
        ),
        "16"
    );
    assert_eq!(
        format_date(
            "0033-01-05",
            Some("en-US"),
            Some(options(None, Some("numeric"), None, None))
        ),
        "33"
    );
}

#[test]
fn a_locale_on_another_calendar_labels_the_gregorian_grid_it_shows() {
    let latin = |year, month| DateTimeFormatOptions {
        numbering_system: Some("latn"),
        ..options(None, year, month, None)
    };
    assert_eq!(
        format_date(
            "2026-10-16",
            Some("fa-IR"),
            Some(latin(None, Some("numeric")))
        ),
        "10"
    );
    assert!(
        format_date(
            "2026-10-16",
            Some("th-TH"),
            Some(latin(Some("numeric"), None))
        )
        .contains("2569")
    );
}

#[test]
fn ranges_read_as_one_phrase_with_the_same_spaces_on_every_icu() {
    assert_eq!(
        format_date_range("2026-10-16", "2026-10-20", Some("en-US"), None),
        "Oct 16 – 20, 2026"
    );
    let month_year = Some(options(None, Some("numeric"), Some("long"), None));
    assert_eq!(
        format_date_range(
            "2026-10-01",
            "2026-11-01",
            Some("en-US"),
            month_year.clone()
        ),
        "October – November 2026"
    );
    assert_eq!(
        format_date_range("2026-10-01", "2026-11-01", Some("ru-RU"), month_year),
        "октябрь 2026 г. – ноябрь 2026 г."
    );
}

#[test]
fn month_names_stand_alone_as_a_heading_or_a_select_shows_them() {
    assert_eq!(month_names(Some("en-US"), NameWidth::Long)[9], "October");
    assert_eq!(month_names(Some("ru"), NameWidth::Long)[0], "январь");
    assert_eq!(month_names(Some("en-US"), NameWidth::Short).len(), 12);
}

#[test]
fn weekday_names_start_on_the_day_asked_for() {
    assert_eq!(
        weekday_names(Some("en-US"), WeekdayWidth::Short, 0),
        ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]
    );
    assert_eq!(
        weekday_names(Some("en-US"), WeekdayWidth::Long, 1)[0],
        "Monday"
    );
    assert_eq!(
        weekday_names(Some("en-US"), WeekdayWidth::Narrow, 6),
        ["S", "S", "M", "T", "W", "T", "F"]
    );
}

#[test]
fn two_letter_weekday_names_fall_back_to_short_ones_where_theyd_repeat() {
    assert_eq!(
        weekday_names(Some("en-US"), WeekdayWidth::TwoLetter, 0),
        ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"]
    );
    assert_eq!(
        weekday_names(Some("de-DE"), WeekdayWidth::TwoLetter, 1)[0],
        "Mo"
    );
    assert_eq!(
        weekday_names(Some("ar"), WeekdayWidth::TwoLetter, 0),
        weekday_names(Some("ar"), WeekdayWidth::Short, 0)
    );
}

#[test]
fn two_letter_weekday_names_cut_between_whole_characters() {
    let short = weekday_names(Some("ml"), WeekdayWidth::Short, 0);
    for (day, name) in weekday_names(Some("ml"), WeekdayWidth::TwoLetter, 0)
        .iter()
        .enumerate()
    {
        assert!(short[day].starts_with(name.as_str()));
        assert!(!name.ends_with('\u{0d4d}'));
    }
}

#[test]
fn today_is_the_date_in_the_time_zone_asked_for() {
    let now = jiff::Timestamp::from_second(1_792_193_400).unwrap();
    assert_eq!(format::today_at(now, Some("UTC")), "2026-10-16");
    assert_eq!(format::today_at(now, Some("Asia/Tokyo")), "2026-10-17");
    assert_eq!(
        format::today_at(now, Some("America/Los_Angeles")),
        "2026-10-16"
    );
    assert!(is_iso_date(today_date(Some("UTC")).as_str()));
}

// typing a date

#[test]
fn each_locales_numeric_order_and_separator() {
    use DateField::*;
    for (locale, fields, separator) in [
        ("en-US", [Month, Day, Year], "/"),
        ("de", [Day, Month, Year], "."),
        ("ja", [Year, Month, Day], "/"),
    ] {
        let pattern = date_pattern(Some(locale));
        assert_eq!(pattern.fields, fields);
        assert_eq!(pattern.separator, separator);
    }
}

#[test]
fn placeholders_use_the_locales_own_letters_where_its_script_has_capitals() {
    assert_eq!(date_pattern(Some("en-US")).placeholder, "MM/DD/YYYY");
    assert_eq!(date_pattern(Some("de")).placeholder, "TT.MM.JJJJ");
    assert_eq!(date_pattern(Some("ru")).placeholder, "ДД.ММ.ГГГГ");
    assert_eq!(date_pattern(Some("ja")).placeholder, "YYYY/MM/DD");
}

#[test]
fn right_to_left_locales_have_no_invisible_marks_in_their_hint() {
    let example = date_pattern(Some("ar-EG")).example;
    assert!(!example.contains(['\u{200E}', '\u{200F}', '\u{061C}']));
}

#[test]
fn reads_the_locales_order_with_any_separator() {
    assert_eq!(parse("10/16/2026", "en-US"), s("2026-10-16"));
    assert_eq!(parse("16.10.2026", "de"), s("2026-10-16"));
    assert_eq!(parse("16/10/2026", "en-GB"), s("2026-10-16"));
    assert_eq!(parse("16 10 2026", "fr"), s("2026-10-16"));
    assert_eq!(parse("16-10-2026", "fr"), s("2026-10-16"));
    assert_eq!(parse("2026/10/16", "ja"), s("2026-10-16"));
}

#[test]
fn reads_the_full_width_digits_east_asian_input_methods_commit() {
    assert_eq!(parse("２０２６/１０/１６", "ja"), s("2026-10-16"));
    assert_eq!(parse("１０/１６/２０２６", "en-US"), s("2026-10-16"));
}

#[test]
fn reads_iso_dates_in_any_locale() {
    assert_eq!(parse("2026-10-16", "en-US"), s("2026-10-16"));
    assert_eq!(parse(" 2026-10-16 ", "de"), s("2026-10-16"));
}

#[test]
fn reads_digits_alone_as_a_phones_number_pad_types_them() {
    assert_eq!(parse("10162026", "en-US"), s("2026-10-16"));
    assert_eq!(parse("16102026", "de"), s("2026-10-16"));
    assert_eq!(
        parse_date("161026", Some("de"), reference("2026-01-01")),
        s("2026-10-16")
    );
}

#[test]
fn two_digit_years_land_near_the_reference_year() {
    let at = |text| parse_date(text, Some("en-US"), reference("2026-01-01"));
    assert_eq!(at("10/16/26"), s("2026-10-16"));
    assert_eq!(at("3/4/70"), s("1970-03-04"));
    assert_eq!(at("3/4/46"), s("2046-03-04"));
}

#[test]
fn a_missing_year_is_the_reference_year() {
    assert_eq!(
        parse_date("10/16", Some("en-US"), reference("2026-01-01")),
        s("2026-10-16")
    );
    assert_eq!(
        parse_date("16.10.", Some("de"), reference("2027-05-01")),
        s("2027-10-16")
    );
}

#[test]
fn reads_month_names_short_or_long_in_the_locale() {
    assert_eq!(parse("October 16, 2026", "en-US"), s("2026-10-16"));
    assert_eq!(parse("Oct 16 2026", "en-US"), s("2026-10-16"));
    assert_eq!(parse("16 oct. 2026", "fr"), s("2026-10-16"));
    assert_eq!(parse("16 января 2026", "ru"), s("2026-01-16"));
    assert_eq!(parse("16 de octubre de 2026", "es"), s("2026-10-16"));
    assert_eq!(
        parse_date("octo 16", Some("en-US"), reference("2026-01-01")),
        s("2026-10-16")
    );
}

#[test]
fn reads_a_pasted_label_with_its_weekday() {
    assert_eq!(parse("Friday, October 16, 2026", "en-US"), s("2026-10-16"));
}

#[test]
fn reads_the_words_some_locales_write_between_numbers() {
    assert_eq!(parse("2026年10月16日", "ja"), s("2026-10-16"));
    assert_eq!(parse("2026년 10월 16일", "ko"), s("2026-10-16"));
}

#[test]
fn reads_the_long_date_each_locale_shows_with_its_month_name_as_written_there() {
    for locale in ["sv", "th", "hi", "ga", "he", "ca", "vi", "da"] {
        let shown = format_date("2026-10-16", Some(locale), style("long"));
        assert_eq!(parse(&shown, locale), s("2026-10-16"), "{locale} {shown}");
    }
    assert_eq!(parse("fredag den 16. oktober 2026", "da"), s("2026-10-16"));
    assert_eq!(parse("16 tháng 1, 2026", "vi"), s("2026-01-16"));
}

#[test]
fn reads_a_month_name_date_in_the_numeric_order_when_the_long_one_doesnt_fit_and_numbers_as_numbers()
 {
    let date = |locale, date_style| format_date("2026-12-10", Some(locale), style(date_style));
    assert_eq!(parse(&date("mg", "medium"), "mg"), s("2026-12-10"));
    assert_eq!(parse(&date("ug", "full"), "ug"), s("2026-12-10"));
    for locale in ["cs", "fi", "bg", "ja"] {
        assert_eq!(
            parse(&date(locale, "medium"), locale),
            s("2026-12-10"),
            "{locale}"
        );
    }
}

#[test]
fn reads_a_locales_own_order_before_the_iso_shape_and_the_short_dates_order_when_typed_with_its_separator()
 {
    assert_eq!(parse("2026-05-01", "ky-KG"), s("2026-01-05"));
    assert_eq!(parse("2026-05-01", "en-US"), s("2026-05-01"));
    assert_eq!(
        parse_date("1/5/26", Some("zu-ZA"), reference("2026-01-01")),
        s("2026-01-05")
    );
    assert_eq!(parse("2026-01-05", "zu-ZA"), s("2026-01-05"));
}

#[test]
fn reads_years_in_the_calendar_the_locale_writes_them_in() {
    let shown = format_date(
        "2026-10-16",
        Some("th-TH"),
        Some(options(
            None,
            Some("numeric"),
            Some("2-digit"),
            Some("2-digit"),
        )),
    );
    assert_eq!(parse(&shown, "th-TH"), s("2026-10-16"));
    assert_eq!(parse("16/10/2569", "th-TH"), s("2026-10-16"));
    assert_eq!(
        parse_date("16/10/69", Some("th-TH"), reference("2026-01-01")),
        s("2026-10-16")
    );
    assert_eq!(
        parse_date("16/10", Some("th-TH"), reference("2026-01-01")),
        s("2026-10-16")
    );
    assert_eq!(parse("10/16/2569", "en-US-u-ca-buddhist"), s("2026-10-16"));
    assert_eq!(parse("115/10/16", "zh-TW-u-ca-roc"), s("2026-10-16"));
    assert_eq!(parse("2026/10/16", "ja-JP-u-ca-japanese"), s("2026-10-16"));
}

#[test]
fn reads_the_locales_own_digits() {
    assert_eq!(parse("١٦/١٠/٢٠٢٦", "ar-EG"), s("2026-10-16"));
}

#[test]
fn text_that_isnt_a_real_date_gives_none() {
    for text in [
        "",
        "02/30/2026",
        "13/13/2026",
        "Octber 16",
        "tomorrow",
        "1/2/3/4",
        "2026",
    ] {
        assert_eq!(parse(text, "en-US"), None, "{text}");
    }
}

// parse-date-eras.test.ts

#[test]
fn reads_a_year_in_its_era_or_a_month_in_letters() {
    for (locale, text, date) in [
        ("ja-JP-u-ca-japanese", "R8/10/16", "2026-10-16"),
        ("ja-JP-u-ca-japanese", "令和8年10月16日", "2026-10-16"),
        ("ja-JP-u-ca-japanese", "平成31年4月30日", "2019-04-30"),
        ("ja-JP-u-ca-japanese", "令和元年10月16日", "2019-10-16"),
        ("ja-JP-u-ca-japanese", "平成元年1月8日", "1989-01-08"),
        ("zh-TW-u-ca-roc", "民國115/10/16", "2026-10-16"),
        ("en-US-u-ca-buddhist", "10/16/2569 BE", "2026-10-16"),
        ("ar-u-ca-roc", "5/1/115 جمهورية الصي", "2026-01-05"),
    ] {
        assert_eq!(
            parse_date(text, Some(locale), reference("2026-06-01")),
            s(date),
            "{locale} {text}"
        );
    }
}

#[test]
fn reads_a_month_in_letters() {
    for (text, date) in [("5/i/26", "2026-01-05"), ("16/x/26", "2026-10-16")] {
        assert_eq!(
            parse_date(text, Some("haw"), reference("2026-06-01")),
            s(date),
            "haw {text}"
        );
    }
}

#[test]
fn refuses_a_date_outside_its_era() {
    for (locale, text) in [
        ("ja-JP-u-ca-japanese", "平成31年5月1日"),
        ("zh-TW-u-ca-roc", "民國前1/10/16"),
    ] {
        assert_eq!(parse(text, locale), None, "{locale} {text}");
    }
}

// Coverage kept from the earlier `dates::utility` tests and tools/reference.ts.

#[test]
fn today_follows_each_zones_offset_at_the_instant() {
    for line in include_str!("../../tests/reference.jsonl").lines() {
        let case: serde_json::Value = serde_json::from_str(line).unwrap();
        if case[0] != "today" {
            continue;
        }
        let now = jiff::Timestamp::from_second(case[2].as_i64().unwrap()).unwrap();
        assert_eq!(
            format::today_at(now, case[1].as_str()),
            case[3].as_str().unwrap(),
            "{case}"
        );
    }
}

#[test]
fn edges_of_weeks_months_and_locales() {
    assert_eq!(start_of_week("0001-01-01", 0), "0001-01-01");
    assert_eq!(end_of_week("0001-01-01", 0), "0001-01-07");
    assert_eq!(add_months("2024-01-31", 1), "2024-02-29");
    assert_eq!(add_years("2024-02-29", 1), "2025-02-28");
    assert_eq!(first_day_of_week(Some("fr-CA")), 0);
    assert_eq!(first_day_of_week(Some("en-US-u-fw-thu")), 4);
    assert_eq!(
        format_date("2026-10-16", Some("ja-JP-u-ca-japanese"), style("long")),
        "令和8年10月16日"
    );
    assert_eq!(
        format_date_range("2026-10-01", "2026-10-01", Some("en-US"), None),
        "Oct 1, 2026"
    );
}

// Locales, scripts and calendars as Bun's ICU 78 writes them, from tools/date-intl.ts.
#[test]
fn every_locale_intl_supports_in_its_own_script_calendar_and_week() {
    assert_eq!(
        format_date("2026-10-16", Some("sr-Latn"), style("long")),
        "16. oktobar 2026."
    );
    assert_eq!(
        format_date("2026-10-16", Some("fr-u-ca-buddhist"), style("long")),
        "16 octobre 2569 E. B."
    );
    assert_eq!(
        format_date("2026-10-16", Some("ksh"), style("long")),
        "16. Oktohber 2026"
    );
    // Colognian writes the year of the week, which January 1 2027 is still in 2026.
    assert_eq!(
        format_date(
            "2027-01-01",
            Some("ksh"),
            Some(options(None, Some("numeric"), Some("numeric"), None))
        ),
        "2026-01"
    );
    assert_eq!(
        format_date_range(
            "2024-12-30",
            "2026-01-02",
            Some("en-JP"),
            Some(DateTimeFormatOptions {
                calendar: Some("buddhist"),
                ..options(
                    Some("narrow"),
                    Some("numeric"),
                    Some("numeric"),
                    Some("numeric")
                )
            })
        ),
        "BE 2567/12/30, M – F, 2569/01/02, F"
    );
}

#[test]
fn explicit_era_and_midnight_fields_follow_the_locale() {
    let mut fields = DateTimeFormatOptions {
        era: Some(NameWidth::Short),
        year: Some(NumericFormat::Numeric),
        ..Default::default()
    };
    assert_eq!(
        format_date("2026-10-16", Some("en-US"), Some(fields.clone())),
        "2026 AD"
    );
    fields.era = Some(NameWidth::Long);
    assert_eq!(
        format_date("2026-10-16", Some("en-US"), Some(fields)),
        "2026 Anno Domini"
    );
    let mut time = DateTimeFormatOptions {
        hour: Some(NumericFormat::Numeric),
        minute: Some(NumericFormat::TwoDigit),
        second: Some(NumericFormat::TwoDigit),
        ..Default::default()
    };
    assert_eq!(
        format_date("2026-10-16", Some("en-US"), Some(time.clone())),
        "12:00:00 AM"
    );
    time.hour12 = Some(false);
    assert_eq!(
        format_date("2026-10-16", Some("en-US"), Some(time)),
        "00:00:00"
    );
}

#[test]
fn historical_calendar_labels_observe_the_icu_cutover() {
    for (calendar, date, expected) in [
        ("gregory", "1500-03-01", "03/01/1500"),
        ("iso8601", "1500-03-01", "1500-03-01"),
        ("buddhist", "1500-03-01", "02/20/2043 BE"),
        ("buddhist", "1582-10-14", "10/04/2125 BE"),
        ("buddhist", "1582-10-15", "10/15/2125 BE"),
        ("roc", "1500-01-01", "12/23/413 B.R.O.C."),
        ("japanese", "1500-03-01", "02/20/9 Meiō (1492–1501)"),
    ] {
        let mut fields = options(None, Some("numeric"), Some("2-digit"), Some("2-digit"));
        fields.calendar = Some(calendar);
        assert_eq!(
            format_date(date, Some("en-US"), Some(fields)),
            expected,
            "{calendar} {date}"
        );
    }
}

#[test]
fn named_time_zones_preserve_skipped_days_and_historical_offsets() {
    for (instant, zone, expected) in [
        ("2011-12-30T09:59:59Z", "Pacific/Apia", "2011-12-29"),
        ("2011-12-30T10:00:00Z", "Pacific/Apia", "2011-12-31"),
        ("1985-12-31T18:29:59Z", "Asia/Kathmandu", "1985-12-31"),
        ("1985-12-31T18:30:00Z", "Asia/Kathmandu", "1986-01-01"),
        ("1900-01-01T23:55:00Z", "Europe/Paris", "1900-01-02"),
    ] {
        assert_eq!(
            format::today_at(instant.parse().unwrap(), Some(zone)),
            expected,
            "{instant} in {zone}"
        );
    }
}

#[test]
fn explicit_era_width_uses_the_selected_calendar_and_date() {
    for (locale, calendar, date, width, expected) in [
        (
            "en-US",
            "japanese",
            "2019-05-01",
            NameWidth::Long,
            "05/01/1 Reiwa",
        ),
        (
            "en-US",
            "japanese",
            "1989-01-08",
            NameWidth::Short,
            "01/08/1 Heisei",
        ),
        (
            "en-US",
            "roc",
            "1500-01-01",
            NameWidth::Long,
            "12/23/413 B.R.O.C.",
        ),
        (
            "en-US",
            "buddhist",
            "1500-03-01",
            NameWidth::Long,
            "02/20/2043 BE",
        ),
        (
            "fr-FR",
            "gregory",
            "1500-03-01",
            NameWidth::Long,
            "01/03/1500 après Jésus-Christ",
        ),
    ] {
        let mut fields = options(None, Some("numeric"), Some("2-digit"), Some("2-digit"));
        fields.calendar = Some(calendar);
        fields.era = Some(width);
        assert_eq!(format_date(date, Some(locale), Some(fields)), expected);
    }
}

#[test]
fn localized_time_styles_use_midnight_utc_for_each_endpoint() {
    let options = DateTimeFormatOptions {
        date_style: Some(DateStyle::Long),
        time_style: Some(DateStyle::Full),
        ..Default::default()
    };
    let date = "2026-08-19";
    let next = "2026-08-20";
    let parts = format_date_to_parts(date, Some("en"), Some(options.clone()));
    assert!(
        parts
            .iter()
            .any(|p| p.r#type == DateTimeFormatPartTypes::TimeZoneName
                && p.value == "Coordinated Universal Time")
    );
    assert_eq!(
        format_date_range(date, next, Some("en"), Some(options.clone())),
        "August 19, 2026 at 12:00:00 AM Coordinated Universal Time – August 20, 2026 at 12:00:00 AM Coordinated Universal Time"
    );
    assert_eq!(
        format_date_range(date, next, Some("ja"), Some(options.clone())),
        "2026/8/19 0時00分00秒 協定世界時～2026/8/20 0時00分00秒 協定世界時"
    );
    let time = DateTimeFormatOptions {
        date_style: None,
        ..options
    };
    assert_eq!(
        format_date_range(date, next, Some("en"), Some(time.clone())),
        "8/19/2026, 12:00:00 AM Coordinated Universal Time – 8/20/2026, 12:00:00 AM Coordinated Universal Time"
    );
    assert_eq!(
        format_date(
            date,
            Some("de"),
            Some(DateTimeFormatOptions {
                time_style: Some(DateStyle::Short),
                ..Default::default()
            })
        ),
        "00:00"
    );
    assert_eq!(
        date_formatter(Some("fa-IR"), &time)
            .resolved_options()
            .calendar,
        "gregory"
    );
}

#[test]
fn a_sparse_midnight_range_supplies_the_distinguishing_calendar_fields() {
    let options = DateTimeFormatOptions {
        year: Some(NumericFormat::Numeric),
        hour: Some(NumericFormat::Numeric),
        ..Default::default()
    };
    for (end, label) in [
        ("2026-08-20", "2026 (day: 3), 12 AM – 2026 (day: 20), 12 AM"),
        ("2026-09-04", "8/3/2026, 12 AM – 9/4/2026, 12 AM"),
        ("2027-09-04", "2026, 12 AM – 2027, 12 AM"),
    ] {
        assert_eq!(
            format_date_range("2026-08-03", end, Some("en"), Some(options.clone())),
            label
        );
    }
}

#[test]
#[should_panic(expected = "timeStyle")]
fn time_style_and_individual_fields_are_exclusive() {
    date_formatter(
        Some("en"),
        &DateTimeFormatOptions {
            time_style: Some(DateStyle::Short),
            hour: Some(NumericFormat::Numeric),
            ..Default::default()
        },
    );
}
