use crate::shared::{Example, log, styles};
use gpui::{AnyElement, App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    button::Button,
    meter::{Meter, MeterIndicator, MeterLabel, MeterTrack, MeterValue},
    number::{NumberFormat, NumberFormatOptions, NumberStyle},
    progress::{Progress, ProgressIndicator, ProgressLabel, ProgressTrack, ProgressValue},
};
use std::sync::LazyLock;

static GIGABYTES: LazyLock<NumberFormatOptions> = LazyLock::new(|| NumberFormatOptions {
    style: NumberStyle::Unit("gigabyte".into()),
    ..Default::default()
});
static DOLLARS: LazyLock<NumberFormatOptions> = LazyLock::new(|| NumberFormatOptions {
    style: NumberStyle::Currency("USD".into()),
    maximum_fraction_digits: Some(0),
    ..Default::default()
});
static DECIMAL: LazyLock<NumberFormatOptions> = LazyLock::new(NumberFormatOptions::default);
static PERCENT: LazyLock<NumberFormatOptions> = LazyLock::new(|| NumberFormatOptions {
    style: NumberStyle::Percent,
    maximum_fraction_digits: Some(1),
    ..Default::default()
});

macro_rules! example_list {
    ($(($name:literal, $example:expr)),+ $(,)?) => {
        const EXAMPLES: &[(&str, Example)] = &[$(($name, $example)),+];
        pub(crate) fn names() -> Vec<String> {
            EXAMPLES.iter().map(|(name, _)| (*name).into()).collect()
        }
        pub(crate) fn example(name: &str) -> Option<Example> {
            EXAMPLES.iter().find(|(id, _)| *id == name).map(|(_, example)| *example)
        }
    };
}

pub(crate) mod meter {
    use super::*;

    example_list!(
        ("basic", |_, _| view(
            "Storage used",
            Meter::new(68.),
            true,
            false,
            false
        )),
        ("format", |_, _| styles::stack()
            .child(view(
                "Storage",
                Meter::new(120.)
                    .max(250.)
                    .format(NumberFormat::Options(&GIGABYTES)),
                true,
                false,
                false
            ))
            .child(view(
                "Budget",
                Meter::new(1840.)
                    .max(2500.)
                    .format(NumberFormat::Options(&DOLLARS)),
                true,
                false,
                false
            ))
            .child(view(
                "Seats",
                Meter::new(18.)
                    .max(25.)
                    .format(NumberFormat::Custom(&|seats| format!(
                        "{seats} of 25 seats"
                    ))),
                true,
                false,
                false
            ))
            .child(view(
                "Auslastung",
                Meter::new(40.).locale("de-DE"),
                true,
                false,
                false
            ))
            .into_any_element()),
        ("label", |_, _| view(
            "Battery",
            Meter::new(42.),
            false,
            false,
            false
        )),
        ("min-max", |_, _| view(
            "Credit score",
            Meter::new(720.)
                .min(300.)
                .max(850.)
                .format(NumberFormat::Options(&DECIMAL)),
            true,
            false,
            false
        )),
        ("render", |_, _| view(
            "Disk",
            Meter::new(91.),
            true,
            false,
            true
        )),
        ("rtl", |_, _| view(
            "مساحة التخزين",
            Meter::new(68.).locale("ar-EG"),
            true,
            true,
            false
        )),
        ("value-label", |_, _| view(
            "API requests",
            Meter::new(750.)
                .max(1000.)
                .get_value_label(|value, details| {
                    format!("{value} of {} requests, {}", details.max, details.formatted)
                }),
            true,
            false,
            false
        )),
    );

    fn view(label: &'static str, meter: Meter, value: bool, rtl: bool, custom: bool) -> AnyElement {
        let colors = styles::colors();
        meter
            .flex()
            .flex_col()
            .gap(px(5.))
            .w_full()
            .child(
                styles::row()
                    .justify_between()
                    .when(rtl, |row| row.flex_row_reverse())
                    .child(MeterLabel::new().child(label))
                    .children(value.then(|| {
                        MeterValue::new().when(custom, |part| {
                            part.with_state(|part, state| {
                                part.child(format!("{} used", state.text))
                            })
                        })
                    })),
            )
            .child(
                MeterTrack::new()
                    .h(px(8.))
                    .w_full()
                    .rounded_md()
                    .bg(colors.surface_2)
                    .overflow_hidden()
                    .flex()
                    .when(rtl, |track| track.flex_row_reverse())
                    .child(
                        MeterIndicator::new()
                            .h_full()
                            .rounded_md()
                            .bg(colors.ink)
                            .when(custom, |indicator| {
                                indicator.with_state(move |indicator, state| {
                                    indicator
                                        .w(gpui::relative((state.percent / 100.) as f32))
                                        .when(state.percent >= 90., |indicator| {
                                            indicator.bg(colors.danger)
                                        })
                                })
                            }),
                    ),
            )
            .into_any_element()
    }
}

pub(crate) mod progress {
    use super::*;

    example_list!(
        ("basic", |_, _| view(
            "Exporting video",
            Progress::new().value(60.),
            true,
            false,
            false
        )),
        ("controlled", controlled),
        ("format", |_, _| styles::stack()
            .child(view(
                "Download",
                Progress::new()
                    .value(120.)
                    .max(250.)
                    .format(NumberFormat::Options(&GIGABYTES)),
                true,
                false,
                false
            ))
            .child(view(
                "Video render",
                Progress::new()
                    .value(87.25)
                    .format(NumberFormat::Options(&PERCENT)),
                true,
                false,
                false
            ))
            .child(view(
                "Backup",
                Progress::new()
                    .value(45.)
                    .max(60.)
                    .format(NumberFormat::Custom(&|minutes| format!(
                        "{} min left",
                        60. - minutes
                    ))),
                true,
                false,
                false
            ))
            .child(view(
                "Synchronisierung",
                Progress::new().value(40.).locale("de-DE"),
                true,
                false,
                false
            ))
            .into_any_element()),
        ("indeterminate", |_, _| view(
            "Connecting to server",
            Progress::new(),
            false,
            false,
            false
        )),
        ("label", |_, _| view(
            "Upload progress",
            Progress::new().value(56.),
            false,
            false,
            false
        )),
        ("min-max", |_, _| view(
            "Account setup, step 3 of 5",
            Progress::new().value(3.).min(1.).max(5.),
            true,
            false,
            false
        )),
        ("render", |_, _| view(
            "Battery",
            Progress::new().value(18.),
            true,
            false,
            true
        )),
        ("rtl", |_, _| view(
            "تقدم الرفع",
            Progress::new().value(56.).locale("ar-EG"),
            true,
            true,
            false
        )),
        ("value-label", |_, _| view(
            "Copying files",
            Progress::new()
                .value(3.)
                .max(12.)
                .get_value_label(|value, details| {
                    value.map_or_else(String::new, |value| {
                        format!("{value} of {} files, {}", details.max, details.formatted)
                    })
                }),
            true,
            false,
            false
        )),
    );

    fn view(
        label: &'static str,
        progress: Progress,
        value: bool,
        rtl: bool,
        custom: bool,
    ) -> AnyElement {
        let colors = styles::colors();
        progress
            .flex()
            .flex_col()
            .gap(px(5.))
            .w_full()
            .child(
                styles::row()
                    .justify_between()
                    .when(rtl, |row| row.flex_row_reverse())
                    .child(ProgressLabel::new().child(label))
                    .children(value.then(|| {
                        ProgressValue::new().when(custom, |part| {
                            part.with_state(|part, state| {
                                part.child(
                                    if state.status
                                        == gpui_ui_sdk::progress::ProgressStatus::Complete
                                    {
                                        "Charged".to_owned()
                                    } else {
                                        format!("{} charged", state.text)
                                    },
                                )
                            })
                        })
                    })),
            )
            .child(
                ProgressTrack::new()
                    .h(px(8.))
                    .w_full()
                    .rounded_md()
                    .bg(colors.surface_2)
                    .overflow_hidden()
                    .flex()
                    .when(rtl, |track| track.flex_row_reverse())
                    .child(
                        ProgressIndicator::new()
                            .h_full()
                            .rounded_md()
                            .bg(colors.ink)
                            .with_state(move |part, state| {
                                part.w(gpui::relative((state.percent.unwrap_or(35.) / 100.) as f32))
                                    .when(
                                        custom && state.percent.unwrap_or_default() < 20.,
                                        |part| part.bg(colors.danger),
                                    )
                            }),
                    ),
            )
            .into_any_element()
    }

    fn controlled(window: &mut Window, cx: &mut App) -> AnyElement {
        let uploaded = window.use_keyed_state("progress-upload", cx, |_, _| 1_u32);
        let count = *uploaded.read(cx);
        let reset = uploaded.clone();
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                styles::row()
                    .child(
                        styles::button(Button::new(), false)
                            .disabled(count >= 5)
                            .focusable_when_disabled(true)
                            .child("Upload Next")
                            .on_click(move |_, _, cx| {
                                uploaded.update(cx, |count, cx| {
                                    if *count < 5 {
                                        *count += 1;
                                        log(format!("Uploaded {count} of 5 photos"));
                                        cx.notify();
                                    }
                                });
                            }),
                    )
                    .child(
                        styles::button(Button::new(), false)
                            .child("Reset")
                            .on_click(move |_, _, cx| {
                                reset.update(cx, |count, cx| {
                                    *count = 0;
                                    cx.notify();
                                });
                                log("Reset to 0 photos");
                            }),
                    ),
            )
            .child(view(
                "Uploading photos",
                Progress::new().value(f64::from(count) * 20.),
                true,
                false,
                false,
            ))
            .into_any_element()
    }
}
