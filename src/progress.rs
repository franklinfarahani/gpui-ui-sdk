//! Upstream `components/progress/progress.ts`. Use `Progress::new().child(ProgressValue::new())`.
//! GPUI uses numeric accessibility properties, measured label text and relative widths.

use crate::gauge::GaugeLabelDetails;
use crate::gauge::{
    GaugeAria, GaugeOptions, GaugeSettings, finite, format_gauge_value, gauge_aria, gauge_settings,
    indicator_style, percent_between,
};
use crate::number::NumberFormat;
type ValueLabel = dyn Fn(Option<f64>, GaugeLabelDetails<Option<f64>>) -> String;

/// Phase of the current reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgressStatus {
    /// No value was supplied.
    #[doc(alias = "indeterminate")]
    Indeterminate,
    /// The value is below the upper bound.
    #[doc(alias = "progressing")]
    Progressing,
    /// The upper bound was reached or exceeded.
    #[doc(alias = "complete")]
    Complete,
}
/// Settings for an unstyled progress.
#[derive(Clone, Default)]
pub struct ProgressOptions {
    /// Current reading.
    pub value: Option<f64>,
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
impl std::fmt::Debug for ProgressOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProgressOptions")
            .field("value", &self.value)
            .field("settings", &self.settings())
            .finish_non_exhaustive()
    }
}
/// Current progress reading.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProgressState {
    /// Raw finite value, before clamping.
    pub value: Option<f64>,
    /// Percentage between the bounds.
    pub percent: Option<f64>,
    /// Current progress phase.
    pub status: ProgressStatus,
}
/// Current progress reading.
#[derive(Clone, Debug, PartialEq)]
pub struct ProgressValueState {
    /// Raw finite value, before clamping.
    pub value: Option<f64>,
    /// Percentage between the bounds.
    pub percent: Option<f64>,
    /// Current progress phase.
    pub status: ProgressStatus,
    /// Formatted display value.
    pub text: SharedString,
}
/// The track reads the root state.
pub type ProgressTrackState = ProgressState;
/// The indicator reads the root state.
pub type ProgressIndicatorState = ProgressState;
/// The label reads the root state.
pub type ProgressLabelState = ProgressState;
impl ProgressOptions {
    fn settings(&self) -> GaugeSettings<'_> {
        gauge_settings(GaugeOptions {
            min: self.min,
            max: self.max,
            locale: self.locale.as_deref(),
            format: self.format,
            get_value_label: self.get_value_label.as_deref(),
        })
    }
    fn state(&self) -> ProgressState {
        let settings = self.settings();
        let value = self.value.map(|v| finite(Some(v), 0.));
        let status = match value {
            None => ProgressStatus::Indeterminate,
            Some(v) if v >= settings.max => ProgressStatus::Complete,
            _ => ProgressStatus::Progressing,
        };
        ProgressState {
            value,
            status,
            percent: value.map(|v| percent_between(v, settings.min, settings.max)),
        }
    }
    fn aria(&self, state: ProgressState) -> GaugeAria {
        gauge_aria(state.value, &self.settings())
    }
    fn display(&self, state: ProgressState) -> ProgressValueState {
        ProgressValueState {
            value: state.value,
            percent: state.percent,
            status: state.status,
            text: format_gauge_value(state.value, &self.settings()).into(),
        }
    }
}
crate::gauge::gauge_parts!(
    "progress",
    ProgressIndicator,
    ProgressPrimitive,
    Progress,
    ProgressOptions,
    ProgressState,
    ProgressValueState,
    ProgressTrack,
    ProgressIndicator,
    ProgressLabel,
    ProgressValue,
    Option<f64>
);
impl Progress {
    /// Create a progress root.
    #[must_use]
    #[track_caller]
    #[expect(clippy::new_without_default, reason = "The caller identifies the root")]
    pub fn new() -> Self {
        Self::make(Default::default())
    }
}

/// Host registration for an app that exposes a progress reading to the agent.
#[derive(Debug)]
pub struct AgentProgress {
    /// Accessible name of the root.
    pub label: SharedString,
    /// Same options used by the rendered primitive.
    pub options: ProgressOptions,
}
impl crate::agent::Control for AgentProgress {
    fn name(&self) -> (&str, &str) {
        ("progress", &self.label)
    }
    fn inspect(&self) -> crate::agent::State {
        let settings = self.options.settings();
        crate::agent::State {
            value: serde_json::json!(self.options.state().value),
            properties: [
                ("min".into(), settings.min.into()),
                ("max".into(), settings.max.into()),
            ]
            .into(),
            ..Default::default()
        }
    }
    fn apply(
        &mut self,
        _: &str,
        _: &[serde_json::Value],
        _: &mut gpui::Context<Self>,
    ) -> Result<(), String> {
        Err("Progress is a reading".into())
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "progress")))]
mod tests {
    use super::*;
    use crate::kernel::{BaseSlotProps, define_primitive, part_attrs, part_state};
    use gpui::{TestAppContext, prelude::*};
    #[gpui::test]
    fn label_registration_releases_once_per_binding(cx: &mut TestAppContext) {
        struct Labels(usize);
        impl Render for Labels {
            fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
                Progress::new()
                    .id("transfer")
                    .when(self.0 == 0, |bar| {
                        bar.child(ProgressLabel::new().id("first").child("Upload"))
                    })
                    .when(self.0 < 2, |bar| {
                        bar.child(ProgressLabel::new().id("second").child("Sync"))
                    })
            }
        }
        let mut page = crate::testing::mount(cx, |_, _| Labels(0));
        let root = page.root().clone();
        for (removed, label) in [
            (0, Some("Upload")),
            (1, Some("Sync")),
            (1, Some("Sync")),
            (2, None),
        ] {
            root.update(page.context(), |view, cx| {
                view.0 = removed;
                cx.notify();
            });
            page.settle();
            let tree = page.accessibility_tree().unwrap();
            let bar = tree["nodes"]
                .as_object()
                .unwrap()
                .values()
                .find(|node| node["aria"]["role"] == "ProgressIndicator")
                .unwrap();
            assert_eq!(bar["aria"]["label"].as_str(), label);
        }
    }

    #[gpui::test]
    fn progress_exposes_indeterminate_and_clamped_readings(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let mut opts = ProgressOptions {
                locale: Some("en-US".into()),
                min: Some(20.),
                max: Some(60.),
                get_value_label: Some(Rc::new(|value, details| {
                    if value.is_none() {
                        "Waiting".into()
                    } else {
                        details.formatted
                    }
                })),
                ..Default::default()
            };
            let instance = define_primitive::<ProgressPrimitive>().create("p", opts.clone());
            let root = instance
                .part::<_, ProgressState>("root", BaseSlotProps::default(), Rc::new(()), cx)
                .unwrap();
            let indicator = instance
                .part::<_, ProgressState>("indicator", BaseSlotProps::default(), Rc::new(()), cx)
                .unwrap();
            assert_eq!(part_attrs(&root).value.as_deref(), Some("Waiting"));
            assert_eq!(part_attrs(&root).numeric_range, Some((20., 60., None)));
            assert_eq!(part_state(&indicator).status, ProgressStatus::Indeterminate);
            opts.value = Some(40.);
            instance.set_options(opts.clone());
            assert_eq!(part_state(&indicator).percent, Some(50.));
            assert_eq!(part_attrs(&root).value.as_deref(), Some("50%"));
            opts.value = Some(80.);
            instance.set_options(opts);
            assert_eq!(
                part_state(&indicator),
                ProgressState {
                    value: Some(80.),
                    percent: Some(100.),
                    status: ProgressStatus::Complete
                }
            );
            assert_eq!(part_attrs(&root).numeric_range, Some((20., 60., Some(60.))));
        });
    }
    #[test]
    fn progress_formats_bounds_locale_units_and_callbacks() {
        for (value, min, max, expected) in [
            (30., 0., 60., "50%"),
            (-5., 0., 100., "0%"),
            (150., 0., 100., "100%"),
            (10., 10., 5., "100%"),
            (f64::NAN, 0., 10., "0%"),
        ] {
            let opts = ProgressOptions {
                value: Some(value),
                locale: Some("en-US".into()),
                min: Some(min),
                max: Some(max),
                ..Default::default()
            };
            assert_eq!(opts.display(opts.state()).text, expected);
        }
        let mut opts = ProgressOptions {
            value: Some(3.),
            format: Some(NumberFormat::Custom(&|v| format!("{v} of 12"))),
            ..Default::default()
        };
        assert_eq!(opts.display(opts.state()).text, "3 of 12");
        static UNITS: std::sync::LazyLock<crate::number::NumberFormatOptions> =
            std::sync::LazyLock::new(|| crate::number::NumberFormatOptions {
                style: crate::number::NumberStyle::Unit("gigabyte".into()),
                ..Default::default()
            });
        opts.format = Some(NumberFormat::Options(&UNITS));
        opts.locale = Some("en-US".into());
        assert_eq!(opts.display(opts.state()).text, "3 GB");
        opts.format = None;
        opts.locale = Some("de-DE".into());
        assert!(opts.display(opts.state()).text.contains(' '));
    }
    #[gpui::test]
    fn progress_reads_its_range_and_value(cx: &mut TestAppContext) {
        struct View;
        impl Render for View {
            fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
                Progress::new()
                    .locale("en-US")
                    .value(40.)
                    .child(ProgressLabel::new().child("Upload"))
                    .child(ProgressTrack::new().child(ProgressIndicator::new()))
                    .child(ProgressValue::new())
            }
        }
        let (_, cx) = cx.add_window_view(|_, _| View);
        cx.simulate_accessibility_activation();
        let tree = cx.update(|w, _| w.debug_a11y_tree_json().unwrap());
        for text in [
            "ProgressIndicator",
            "Upload",
            "40%",
            "min_numeric_value",
            "max_numeric_value",
        ] {
            assert!(tree.contains(text), "{tree}");
        }
    }
    #[gpui::test]
    fn progress_exposes_value_label_once_and_omits_unknown_value(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let mut options = ProgressOptions {
                locale: Some("en-US".into()),
                ..Default::default()
            };
            let instance =
                define_primitive::<ProgressPrimitive>().create("progress", options.clone());
            let root = instance
                .part::<_, ProgressState>("root", BaseSlotProps::default(), Rc::new(()), cx)
                .unwrap();
            let value = instance
                .part::<_, ProgressValueState>("value", BaseSlotProps::default(), Rc::new(()), cx)
                .unwrap();
            assert_eq!(part_attrs(&root).value, None);
            assert!(part_state(&value).text.is_empty());
            options.value = Some(3.);
            options.get_value_label = Some(Rc::new(|v, d| {
                format!("{} of {} ({})", v.unwrap(), d.max, d.formatted)
            }));
            instance.set_options(options);
            assert_eq!(part_attrs(&root).value.as_deref(), Some("3 of 100 (3%)"));
            assert_eq!(part_state(&value).text, "3%");
            assert!(part_attrs(&value).hidden);
        });
    }
    #[gpui::test]
    fn mounted_progress_updates_zero_and_unknown_and_releases_its_agent_reading(
        cx: &mut TestAppContext,
    ) {
        use crate::agent::{Access, Agent};
        use gpui::Entity;
        use serde_json::json;

        struct Host(Option<Entity<AgentProgress>>);
        impl Render for Host {
            fn render(&mut self, _: &mut Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
                gpui::div().children(self.0.as_ref().map(|reading| {
                    let reading = reading.read(cx);
                    Progress::with_options(reading.options.clone())
                        .child(ProgressLabel::new().child(reading.label.clone()))
                        .child(ProgressValue::new())
                }))
            }
        }

        let reading = cx.new(|_| AgentProgress {
            label: "Upload".into(),
            options: ProgressOptions {
                max: Some(4.),
                locale: Some("en-US".into()),
                get_value_label: Some(Rc::new(|value, details| {
                    value.map_or_else(|| "Waiting for upload".into(), |_| details.formatted)
                })),
                ..Default::default()
            },
        });
        let agent = cx.new(|_| Agent::new(0));
        agent.update(cx, |agent, cx| {
            agent.track(&reading, Access::ReadOnly, cx);
        });
        let (host, cx) = cx.add_window_view(|_, _| Host(Some(reading.clone())));
        cx.simulate_accessibility_activation();
        crate::testing::settle(cx);
        cx.update(|window, cx| {
            let tree = window.debug_a11y_tree_json().unwrap();
            assert!(tree.contains("Waiting for upload"));
            assert_eq!(agent.read(cx).snapshot(cx)[0].state.value, json!(null));
        });
        reading.update(cx, |reading, cx| {
            reading.options.value = Some(0.);
            cx.notify();
        });
        host.update(cx, |_, cx| cx.notify());
        crate::testing::settle(cx);
        cx.update(|window, cx| {
            let tree = window.debug_a11y_tree_json().unwrap();
            assert!(tree.contains("0%"));
            assert!(!tree.contains("Waiting for upload"));
            assert_eq!(agent.read(cx).snapshot(cx)[0].state.value, json!(0.));
        });
        host.update(cx, |host, cx| {
            host.0 = None;
            cx.notify();
        });
        drop(reading);
        crate::testing::settle(cx);
        cx.update(|window, cx| {
            assert!(!window.debug_a11y_tree_json().unwrap().contains("Upload"));
            assert!(agent.read(cx).snapshot(cx).is_empty());
        });
    }

    #[gpui::test]
    fn agent_progress_snapshot_and_expect_use_the_reading(cx: &mut TestAppContext) {
        use crate::{
            agent::{Access, Agent},
            page::AgentStep,
        };
        use serde_json::json;

        let progress = cx.new(|_| AgentProgress {
            label: "Upload".into(),
            options: ProgressOptions {
                value: Some(2.),
                max: Some(4.),
                ..Default::default()
            },
        });
        let agent = cx.new(|_| Agent::new(0));
        agent.update(cx, |agent, cx| {
            let target = agent.track(&progress, Access::Interactive, cx);
            let snapshot = agent.snapshot(cx);
            assert_eq!(snapshot[0].label, "Upload");
            assert_eq!(snapshot[0].state.value, json!(2.));
            assert_eq!(snapshot[0].state.properties["max"], json!(4.));
            assert!(snapshot[0].state.actions.is_empty());
            let mut step = AgentStep {
                r#ref: target,
                action: "expect".into(),
                args: vec![json!(2.)],
            };
            assert!(agent.act(&[step.clone()], cx).is_ok());
            step.args = vec![json!(3.)];
            assert!(agent.act(&[step], cx).is_err());
        });
    }
}
