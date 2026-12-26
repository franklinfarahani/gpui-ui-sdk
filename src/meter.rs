//! Upstream `components/meter/meter.ts`. Use `Meter::new(42.).child(MeterValue::new())`.
//! GPUI uses numeric accessibility properties, measured label text and relative widths.

use crate::gauge::GaugeLabelDetails;
use crate::gauge::{
    GaugeAria, GaugeOptions, GaugeSettings, finite, format_gauge_value, gauge_aria, gauge_settings,
    indicator_style, percent_between,
};
use crate::number::NumberFormat;
type ValueLabel = dyn Fn(f64, GaugeLabelDetails<f64>) -> String;

/// A meter always has a numeric value and percentage.
pub type MeterLabelDetails = GaugeLabelDetails<f64>;
/// Settings for an unstyled meter.
#[derive(Clone, Default)]
pub struct MeterOptions {
    /// Current reading.
    pub value: f64,
    /// Minimum, defaulting to zero.
    pub min: Option<f64>,
    /// Maximum, defaulting to 100.
    pub max: Option<f64>,
    /// Number formatting options or formatter.
    pub format: Option<NumberFormat<'static>>,
    /// Locale of the containing interface.
    pub locale: Option<SharedString>,
    /// Override the accessible value text.
    #[doc(alias = "getValueLabel")]
    pub get_value_label: Option<Rc<ValueLabel>>,
    /// Enable diagnostics.
    pub debug: bool,
}
impl std::fmt::Debug for MeterOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MeterOptions")
            .field("value", &self.value)
            .field("settings", &self.settings())
            .finish_non_exhaustive()
    }
}
/// Current meter reading.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeterState {
    /// Raw finite value, before clamping.
    pub value: f64,
    /// Percentage between the bounds.
    pub percent: f64,
}
/// Current meter reading.
#[derive(Clone, Debug, PartialEq)]
pub struct MeterValueState {
    /// Raw finite value, before clamping.
    pub value: f64,
    /// Percentage between the bounds.
    pub percent: f64,
    /// Formatted display value.
    pub text: SharedString,
}
/// The track reads the root state.
pub type MeterTrackState = MeterState;
/// The indicator reads the root state.
pub type MeterIndicatorState = MeterState;
/// The label reads the root state.
pub type MeterLabelState = MeterState;
impl MeterOptions {
    fn settings(&self) -> GaugeSettings<'_> {
        gauge_settings(GaugeOptions {
            min: self.min,
            max: self.max,
            locale: self.locale.as_deref(),
            format: self.format,
            get_value_label: None,
        })
    }
    fn state(&self) -> MeterState {
        let settings = self.settings();
        let value = finite(Some(self.value), settings.min);
        MeterState {
            value,
            percent: percent_between(value, settings.min, settings.max),
        }
    }
    fn aria(&self, state: MeterState) -> GaugeAria {
        let settings = self.settings();
        let label = |_: Option<f64>, details: GaugeLabelDetails| {
            self.get_value_label
                .as_ref()
                .map_or_else(String::new, |read| {
                    read(
                        state.value,
                        MeterLabelDetails {
                            percent: state.percent,
                            min: details.min,
                            max: details.max,
                            formatted: details.formatted,
                        },
                    )
                })
        };
        gauge_aria(
            Some(state.value),
            &GaugeSettings {
                get_value_label: self
                    .get_value_label
                    .as_ref()
                    .map(|_| &label as &dyn Fn(Option<f64>, GaugeLabelDetails) -> String),
                ..settings
            },
        )
    }
    fn display(&self, state: MeterState) -> MeterValueState {
        MeterValueState {
            value: state.value,
            percent: state.percent,
            text: format_gauge_value(Some(state.value), &self.settings()).into(),
        }
    }
}
crate::gauge::gauge_parts!(
    "meter",
    Meter,
    MeterPrimitive,
    Meter,
    MeterOptions,
    MeterState,
    MeterValueState,
    MeterTrack,
    MeterIndicator,
    MeterLabel,
    MeterValue,
    f64
);
impl Meter {
    /// Create a meter root.
    #[must_use]
    #[track_caller]
    pub fn new(value: f64) -> Self {
        Self::make(MeterOptions {
            value,
            ..Default::default()
        })
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "meter")))]
mod tests {
    use super::*;
    use crate::kernel::{BaseSlotProps, define_primitive, part_attrs, part_state};
    use gpui::{TestAppContext, prelude::*};
    #[gpui::test]
    fn meter_exposes_measurement_and_range_without_progress_status(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let mut opts = MeterOptions {
                value: 40.,
                locale: Some("en-US".into()),
                ..Default::default()
            };
            let instance = define_primitive::<MeterPrimitive>().create("m", opts.clone());
            let root = instance
                .part::<_, MeterState>("root", BaseSlotProps::default(), Rc::new(()), cx)
                .unwrap();
            let value = instance
                .part::<_, MeterValueState>("value", BaseSlotProps::default(), Rc::new(()), cx)
                .unwrap();
            assert_eq!(part_attrs(&root).role, Some(gpui::Role::Meter));
            assert_eq!(part_attrs(&root).numeric_range, Some((0., 100., Some(40.))));
            assert!(part_attrs(&value).hidden);
            for slot in ["root", "indicator", "track", "label"] {
                let part = instance
                    .part::<_, MeterState>(slot, BaseSlotProps::default(), Rc::new(()), cx)
                    .unwrap();
                opts.value += 5.;
                instance.set_options(opts.clone());
                let state = part_state(&part);
                assert_eq!(state.value, opts.value);
                assert!((state.percent - opts.value).abs() < 1e-12);
                assert_eq!(part_state(&value).text, format!("{}%", opts.value));
            }
        });
    }
    #[test]
    fn meter_clamps_measurements_and_passes_value_percent_and_text_to_the_label() {
        let mut opts = MeterOptions {
            value: 750.,
            max: Some(1000.),
            get_value_label: Some(Rc::new(|v, d| {
                format!("{v} of {} requests ({})", d.max, d.formatted)
            })),
            ..Default::default()
        };
        assert_eq!(
            opts.aria(opts.state()).text.as_deref(),
            Some("750 of 1000 requests (75%)")
        );
        opts.value = 1400.;
        assert_eq!(opts.state().percent, 100.);
        assert_eq!(opts.aria(opts.state()).now, Some(1000.));
        opts.min = Some(17.);
        opts.value = f64::NAN;
        assert_eq!(opts.state().value, 17.);
    }
    #[gpui::test]
    fn publishes_meter_text_and_unstepped_measurement(cx: &mut TestAppContext) {
        struct View;
        impl Render for View {
            fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
                Meter::new(128.5)
                    .max(1024.)
                    .format(NumberFormat::Custom(&|v| format!("{v} GB")))
                    .child(
                        MeterLabel::new()
                            .aria_label("Disk")
                            .child(gpui::div().child("Disk")),
                    )
                    .child(MeterTrack::new().child(MeterIndicator::new()))
                    .child(MeterValue::new())
            }
        }
        let (_, cx) = cx.add_window_view(|_, _| View);
        cx.simulate_accessibility_activation();
        let tree = cx.update(|w, _| w.debug_a11y_tree_json().unwrap());
        for text in ["Meter", "128.5 GB", "numeric_value"] {
            assert!(tree.contains(text), "{tree}");
        }
        let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
        let meter = tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .find(|n| n["aria"]["role"] == "Meter")
            .unwrap();
        assert_eq!(meter["aria"]["label"], "Disk");
    }

    #[gpui::test]
    fn meter_indicator_uses_the_available_track_width(cx: &mut TestAppContext) {
        struct Width {
            track: gpui::Pixels,
            measured: Rc<std::cell::Cell<gpui::Pixels>>,
        }
        impl Render for Width {
            fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
                let measured = self.measured.clone();
                Meter::new(35.).min(20.).max(80.).child(
                    MeterTrack::new().w(self.track).h(gpui::px(8.)).child(
                        MeterIndicator::new().h_full().child(
                            gpui::canvas(
                                move |bounds, _, _| measured.set(bounds.size.width),
                                |_, (), _, _| {},
                            )
                            .size_full(),
                        ),
                    ),
                )
            }
        }
        let measured = Rc::new(std::cell::Cell::new(gpui::px(0.)));
        let (width, cx) = cx.add_window_view(|_, _| Width {
            track: gpui::px(200.),
            measured: measured.clone(),
        });
        crate::testing::settle(cx);
        assert_eq!(measured.get(), gpui::px(50.));
        width.update(cx, |width, cx| {
            width.track = gpui::px(120.);
            cx.notify();
        });
        crate::testing::settle(cx);
        assert_eq!(measured.get(), gpui::px(30.));
    }

    #[gpui::test]
    fn blank_author_labels_keep_the_mounted_meter_name(cx: &mut TestAppContext) {
        struct View(Option<&'static str>, Option<&'static str>);
        impl Render for View {
            fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
                let label = MeterLabel::new()
                    .child("Usage")
                    .when_some(self.1, |label, name| label.aria_label(name));
                Meter::new(40.)
                    .id("meter")
                    .child(label)
                    .when_some(self.0, |meter, name| meter.aria_label(name))
            }
        }

        let name = |tree: serde_json::Value| {
            let meter = tree["nodes"]
                .as_object()
                .unwrap()
                .values()
                .find(|n| n["aria"]["role"] == "Meter")
                .unwrap();
            meter["aria"]["label"].clone()
        };
        let mut view = crate::testing::mount(cx, |_, _| View(None, None));
        let root = view.root().clone();
        for (outer, inner, expected) in [
            (None, None, "Usage"),
            (Some("Disk usage"), None, "Disk usage"),
            (Some("  "), None, "Usage"),
            (None, Some("Capacity"), "Capacity"),
            (Some("Override"), Some("Capacity"), "Override"),
            (None, Some("Capacity"), "Capacity"),
            (None, Some(" \t"), "Usage"),
            (None, None, "Usage"),
        ] {
            root.update(view.context(), |view, cx| {
                *view = View(outer, inner);
                cx.notify();
            });
            view.settle();
            assert_eq!(name(view.accessibility_tree().unwrap()), expected);
        }
        let mut fresh = crate::testing::mount(cx, |_, _| View(Some(" "), Some("")));
        fresh.settle();
        assert_eq!(name(fresh.accessibility_tree().unwrap()), "Usage");
    }

    #[gpui::test]
    fn meter_uses_the_remaining_label_until_the_last_one_unmounts(cx: &mut TestAppContext) {
        struct View(usize);
        impl Render for View {
            fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
                Meter::new(40.)
                    .id("meter")
                    .when(self.0 == 0, |m| {
                        m.child(MeterLabel::new().id("first").child("Usage"))
                    })
                    .when(self.0 < 2, |m| {
                        m.child(MeterLabel::new().id("second").child("Disk"))
                    })
            }
        }
        let (view, cx) = cx.add_window_view(|_, _| View(0));
        cx.simulate_accessibility_activation();
        for (removed, expected) in [Some("Usage"), Some("Disk"), None].into_iter().enumerate() {
            view.update(cx, |view, cx| {
                view.0 = removed;
                cx.notify();
            });
            cx.update(|window, cx| window.simulate_next_frame(cx));
            let tree = cx.update(|w, _| w.debug_a11y_tree_json().unwrap());
            let tree: serde_json::Value = serde_json::from_str(&tree).unwrap();
            let meter = tree["nodes"]
                .as_object()
                .unwrap()
                .values()
                .find(|n| n["aria"]["role"] == "Meter")
                .unwrap();
            assert_eq!(meter["aria"]["label"].as_str(), expected);
        }
    }
}
