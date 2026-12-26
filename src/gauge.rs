//! Upstream `foundation/gauge/gauge.ts`.
//!
//! Use `GaugeOptions::default()` for a 0–100 range. Native
//! gauges pass numeric values and labels to GPUI accessibility. Widths use
//! GPUI layout values in place of CSS declarations.

use crate::{
    number::{NumberFormatOptions, NumberStyle, clamp, format_number},
    text::{locale_of, user_locale},
};

use crate::number::NumberFormat;

/// What a gauge passes alongside the value to a custom value label.
#[derive(Clone, Debug, PartialEq)]
pub struct GaugeLabelDetails<Percent = Option<f64>> {
    /// Formatted value, empty when there is no value.
    pub formatted: String,
    /// Percentage of the range, absent for an indeterminate gauge.
    pub percent: Percent,
    /// Lower bound.
    pub min: f64,
    /// Upper bound.
    pub max: f64,
}

type ValueLabel<'a, Value> = dyn Fn(Value, GaugeLabelDetails<Value>) -> String + 'a;

/// Options shared by Progress and Meter.
#[derive(Clone, Copy, Default)]
pub struct GaugeOptions<'a, Value = Option<f64>> {
    /// Lower bound, defaulting to zero.
    pub min: Option<f64>,
    /// Upper bound, defaulting to 100.
    pub max: Option<f64>,
    /// Number format or a custom formatter. Defaults to a percentage.
    pub format: Option<NumberFormat<'a>>,
    /// Formatting locale. Defaults to the effective page locale, then English.
    pub locale: Option<&'a str>,
    /// Overrides the formatted accessibility label.
    #[doc(alias = "getValueLabel")]
    pub get_value_label: Option<&'a ValueLabel<'a, Value>>,
}

impl<Value> std::fmt::Debug for GaugeOptions<'_, Value> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GaugeOptions")
            .field("min", &self.min)
            .field("max", &self.max)
            .field("format", &self.format)
            .field("locale", &self.locale)
            .finish_non_exhaustive()
    }
}

/// Resolved gauge options used by the parts during rendering.
#[derive(Clone, Copy)]
pub(crate) struct GaugeSettings<'a> {
    /// Resolved lower bound.
    pub min: f64,
    /// Resolved upper bound.
    pub max: f64,
    /// Display format.
    pub format: Option<NumberFormat<'a>>,
    /// Explicit formatting locale.
    pub locale: Option<&'a str>,
    /// The locale of the containing interface.
    pub page_locale: Option<&'a str>,
    /// Custom accessibility label.
    pub get_value_label: Option<&'a ValueLabel<'a, Option<f64>>>,
}

impl std::fmt::Debug for GaugeSettings<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GaugeSettings")
            .field("min", &self.min)
            .field("max", &self.max)
            .field("format", &self.format)
            .field("locale", &self.locale)
            .field("page_locale", &self.page_locale)
            .finish_non_exhaustive()
    }
}

/// Returns the value if it is finite, or the fallback otherwise.
#[must_use]
pub(crate) fn finite(value: Option<f64>, fallback: f64) -> f64 {
    value.filter(|value| value.is_finite()).unwrap_or(fallback)
}

/// Resolves default bounds and collapses an inverted range to its minimum.
#[must_use]
#[doc(alias = "gaugeSettings")]
pub(crate) fn gauge_settings(options: GaugeOptions<'_>) -> GaugeSettings<'_> {
    let min = finite(options.min, 0.0);
    GaugeSettings {
        min,
        max: min.max(finite(options.max, 100.0)),
        format: options.format,
        locale: options.locale,
        page_locale: None,
        get_value_label: options.get_value_label,
    }
}

/// Returns the value's clamped position between the bounds as a percentage.
#[must_use]
#[doc(alias = "percentBetween")]
pub(crate) fn percent_between(value: f64, min: f64, max: f64) -> f64 {
    fraction_between(value, min, max) * 100.0
}

pub(crate) fn fraction_between(value: f64, min: f64, max: f64) -> f64 {
    if max <= min {
        return if value >= max { 1.0 } else { 0.0 };
    }
    (clamp(value, min, max) - min) / (max - min)
}

/// Formats the value for display. An indeterminate gauge displays an empty string.
#[must_use]
#[doc(alias = "formatGaugeValue")]
pub(crate) fn format_gauge_value(value: Option<f64>, settings: &GaugeSettings<'_>) -> String {
    let Some(value) = value else {
        return String::new();
    };
    let fallback = if settings.locale.is_none() && settings.page_locale.is_none() {
        user_locale()
    } else {
        None
    };
    let locale = Some(locale_of(
        settings.locale,
        settings.page_locale.or(fallback.as_deref()),
    ));
    match settings.format {
        Some(NumberFormat::Custom(format)) => format(value),
        Some(NumberFormat::Options(options)) if options.style != NumberStyle::Percent => {
            format_number(Some(value), locale, settings.format)
        }
        format => {
            let defaults = NumberFormatOptions {
                style: NumberStyle::Percent,
                ..Default::default()
            };
            let percent = percent_between(value, settings.min, settings.max);
            format_number(
                Some(percent / 100.0),
                locale,
                format.or(Some(NumberFormat::Options(&defaults))),
            )
        }
    }
}

/// The gauge's range and value for native accessibility.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct GaugeAria {
    /// Minimum value.
    pub min: f64,
    /// Maximum value.
    pub max: f64,
    /// Clamped value, absent while indeterminate.
    pub now: Option<f64>,
    /// Value announcement, absent when neither formatted nor customized.
    pub text: Option<String>,
}

/// Computes the properties conveyed by the root to assistive technology.
#[must_use]
#[doc(alias = "gaugeAria")]
pub(crate) fn gauge_aria(value: Option<f64>, settings: &GaugeSettings<'_>) -> GaugeAria {
    let formatted = format_gauge_value(value, settings);
    let GaugeSettings { min, max, .. } = *settings;
    let text = match settings.get_value_label {
        Some(label) => Some(label(
            value,
            GaugeLabelDetails {
                formatted,
                percent: value.map(|value| percent_between(value, min, max)),
                min,
                max,
            },
        )),
        None => (!formatted.is_empty()).then_some(formatted),
    };
    GaugeAria {
        min,
        max,
        now: value.map(|value| clamp(value, min, max)),
        text,
    }
}

/// Rounds an indicator percentage to four decimal places.
#[must_use]
#[doc(alias = "roundPercent")]
fn round_percent(percent: f64) -> f64 {
    let scaled = percent * 1e4;
    let floor = scaled.floor();
    (if scaled - floor >= 0.5 {
        floor + 1.0
    } else {
        floor
    }) / 1e4
}

/// Returns the native indicator width relative to the available track.
#[must_use]
#[doc(alias = "indicatorStyle")]
pub(crate) fn indicator_style(percent: Option<f64>) -> Option<gpui::DefiniteLength> {
    percent.map(|percent| gpui::relative((round_percent(percent) / 100.0) as f32))
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "gauge")))]
mod tests {
    use super::*;

    #[test]
    fn places_a_value_between_the_bounds_clamped() {
        assert_eq!(percent_between(30., 0., 60.), 50.);
        assert_eq!(percent_between(-5., 0., 100.), 0.);
        assert_eq!(percent_between(150., 0., 100.), 100.);
        assert_eq!(percent_between(5., 5., 5.), 100.);
        assert_eq!(percent_between(4., 5., 5.), 0.);
    }

    #[test]
    fn treats_a_maximum_below_the_minimum_as_the_minimum() {
        let settings = gauge_settings(GaugeOptions {
            min: Some(10.),
            max: Some(5.),
            ..Default::default()
        });
        assert_eq!((settings.min, settings.max), (10., 10.));
        let settings = gauge_settings(GaugeOptions {
            min: Some(f64::NAN),
            max: Some(f64::INFINITY),
            ..Default::default()
        });
        assert_eq!((settings.min, settings.max), (0., 100.));
    }

    #[test]
    fn formats_the_share_of_the_range_as_a_percent_by_default() {
        let settings = gauge_settings(GaugeOptions {
            max: Some(60.),
            locale: Some("en-US"),
            ..Default::default()
        });
        assert_eq!(format_gauge_value(Some(30.), &settings), "50%");
        assert_eq!(format_gauge_value(None, &settings), "");
    }

    #[test]
    fn formats_the_value_itself_in_any_other_style() {
        let options = NumberFormatOptions {
            style: NumberStyle::Unit("gigabyte".into()),
            ..Default::default()
        };
        let settings = gauge_settings(GaugeOptions {
            max: Some(512.),
            format: Some(NumberFormat::Options(&options)),
            locale: Some("en-US"),
            ..Default::default()
        });
        assert_eq!(format_gauge_value(Some(128.), &settings), "128 GB");
    }

    #[test]
    fn formats_in_the_locale_it_is_given() {
        let settings = gauge_settings(GaugeOptions {
            max: Some(1.),
            locale: Some("de-DE"),
            ..Default::default()
        });
        let display = format_gauge_value(Some(0.5), &settings);
        assert_eq!(display.split_whitespace().collect::<Vec<_>>(), ["50", "%"]);
    }

    #[test]
    fn gauge_locale_prefers_explicit_locale_over_the_inherited_locale() {
        let settings = GaugeSettings {
            page_locale: Some("de-DE"),
            ..gauge_settings(GaugeOptions::default())
        };
        let localized = format_gauge_value(Some(50.), &settings);
        assert_eq!(
            localized.split_whitespace().collect::<Vec<_>>(),
            ["50", "%"]
        );
        let settings = GaugeSettings {
            locale: Some("en-US"),
            ..settings
        };
        assert_eq!(format_gauge_value(Some(50.), &settings), "50%");
    }

    #[test]
    fn formats_with_a_function() {
        let format = |value| format!("{value} of 12");
        let settings = gauge_settings(GaugeOptions {
            max: Some(12.),
            format: Some(NumberFormat::Custom(&format)),
            ..Default::default()
        });
        assert_eq!(format_gauge_value(Some(3.), &settings), "3 of 12");
    }

    #[test]
    fn value_label_gets_original_value_and_clamped_percent() {
        let label = |value, details: GaugeLabelDetails| {
            assert_eq!(value, Some(15.));
            assert_eq!(details.percent, Some(100.));
            assert_eq!(details.formatted, "100%");
            "custom".into()
        };
        let settings = gauge_settings(GaugeOptions {
            max: Some(12.),
            get_value_label: Some(&label),
            locale: Some("en-US"),
            ..Default::default()
        });
        let aria = gauge_aria(Some(15.), &settings);
        assert_eq!(aria.now, Some(12.));
        assert_eq!(aria.text.as_deref(), Some("custom"));
        let settings = gauge_settings(GaugeOptions::default());
        assert_eq!(gauge_aria(None, &settings).now, None);
        assert_eq!(gauge_aria(None, &settings).text, None);
    }
}

// Both primitives have the same five slots. The value type, settings and
// status calculation stay with each primitive.
macro_rules! gauge_parts {
    ($name:literal,$role:ident,$primitive:ident,$root:ident,$options:ident,$state:ident,$value_state:ident,
     $track:ident,$indicator:ident,$label:ident,$value:ident,$value_type:ty) => {
        use crate::{
            kernel::{
                Attrs, PartContext, Primitive, PrimitiveContext, PropKind, PropSchema,
                SlotDefinition, SlotFactory, StatePatch, Subscription,
            },
            parts::{PartElement, PartSpec, Root, RootPart},
        };
        use gpui::{App, SharedString, Styled, Window};
        use std::rc::Rc;

        /// Native gauge primitive.
        #[derive(Debug)]
        pub struct $primitive;
        impl $primitive {
            /// Option schema shared by renderers.
            #[must_use]
            pub fn options() -> PropSchema {
                PropSchema::default()
                    .with("min", PropKind::Number)
                    .with("max", PropKind::Number)
                    .with("format", PropKind::Value)
                    .with("locale", PropKind::String)
                    .with("getValueLabel", PropKind::Value)
                    .with("value", PropKind::Number)
            }
            /// Root and the four gauge parts.
            #[must_use]
            pub fn slots() -> SlotFactory<Self> {
                SlotFactory::default()
                    .slot(Self::slot())
                    .slot(Track::slot())
                    .slot(Indicator::slot())
                    .slot(Label::slot())
                    .slot(Value::slot())
            }
        }
        impl Primitive for $primitive {
            const NAME: &'static str = $name;
            type Options = $options;
            type State = crate::gauge::Reading<$state>;
            type Key = ();
            fn options() -> PropSchema {
                Self::options()
            }
            fn slots() -> SlotFactory<Self> {
                Self::slots()
            }
            fn state(o: &$options) -> Self::State {
                crate::gauge::Reading {
                    state: o.state(),
                    labels: Vec::new(),
                }
            }
            fn setup(_: &PrimitiveContext<Self>) -> Self {
                Self
            }
            fn project(o: &$options, _: &Self::State) -> StatePatch<Self::State, ()> {
                let mut patch = StatePatch::default();
                patch.set((), |s: &mut Self::State| &mut s.state, o.state());
                patch
            }
            fn sync(&self, _: &$options, c: &PrimitiveContext<Self>) {
                let state = c.options().state();
                c.store().update(vec![()], false, |s| s.state = state);
            }
        }
        impl PartSpec for $primitive {
            type Primitive = Self;
            type Props = ();
            type State = $state;
            fn slot() -> SlotDefinition<Self, (), $state> {
                let slot =
                    SlotDefinition::<Self, (), _>::new("root", |s, _| s.state).attrs(|s, p| {
                        let aria = p.instance.options().aria(s.state);
                        Attrs {
                            role: Some(gpui::Role::$role),
                            label: s
                                .labels
                                .iter()
                                .find(|(_, text)| !text.trim().is_empty())
                                .map(|(_, t)| t.clone()),
                            numeric_range: Some((aria.min, aria.max, aria.now)),
                            value: aria.text.map(Into::into),
                            ..Default::default()
                        }
                    });
                #[cfg(debug_assertions)]
                let slot = slot.bind_native(|p, _, cx| {
                    if crate::kernel::dev::enabled()
                        && p.around
                            .find::<crate::parts::HiddenFromAccessibility>()
                            .is_none()
                    {
                        // Labels join after the root. The value text never names a gauge.
                        let instance = Rc::downgrade(&p.instance);
                        p.handle.lease().check_name_after_mount(cx, move || {
                            if let Some(instance) = instance.upgrade()
                                && !instance
                                    .store()
                                    .get()
                                    .labels
                                    .iter()
                                    .any(|(_, text)| !text.trim().is_empty())
                            {
                                crate::kernel::warn(
                                    concat!(
                                        stringify!($root),
                                        " has no accessible name. Add text or an aria-label."
                                    ),
                                    Some(($name, Some(instance.id()))),
                                );
                            }
                        });
                    }
                    Subscription::new(|| {})
                });
                slot
            }
        }
        impl RootPart for $primitive {}
        /// Unstyled root with native range semantics.
        pub type $root = Root<$primitive>;
        impl $root {
            /// Supply all settings together.
            #[must_use]
            #[track_caller]
            pub fn with_options(options: $options) -> Self {
                Self::make(options)
            }
            /// Set the lower bound.
            #[must_use]
            pub fn min(self, min: f64) -> Self {
                self.set(|o| o.min = Some(min))
            }
            /// Set the upper bound.
            #[must_use]
            pub fn max(self, max: f64) -> Self {
                self.set(|o| o.max = Some(max))
            }
            /// Set the raw value.
            #[must_use]
            pub fn value(self, value: impl Into<$value_type>) -> Self {
                self.set(|o| o.value = value.into())
            }
            /// Explicit number locale.
            #[must_use]
            pub fn locale(self, locale: impl Into<SharedString>) -> Self {
                self.set(|o| o.locale = Some(locale.into()))
            }
            /// Use a number style or formatter.
            #[must_use]
            pub fn format(self, format: NumberFormat<'static>) -> Self {
                self.set(|o| o.format = Some(format))
            }
            /// Set the accessible value independently of the displayed text.
            #[must_use]
            #[doc(alias = "getValueLabel")]
            pub fn get_value_label(
                self,
                read: impl Fn($value_type, GaugeLabelDetails<$value_type>) -> String + 'static,
            ) -> Self {
                self.set(|o| o.get_value_label = Some(Rc::new(read)))
            }
            /// Enable diagnostics.
            #[must_use]
            pub fn debug(self, debug: bool) -> Self {
                self.set(|o| o.debug = debug)
            }
        }
        /// Track definition.
        #[derive(Debug)]
        pub struct Track;
        impl PartSpec for Track {
            type Primitive = $primitive;
            type Props = ();
            type State = $state;
            fn slot() -> SlotDefinition<$primitive, (), $state> {
                SlotDefinition::<$primitive, (), _>::new("track", |s, _| s.state)
            }
        }
        /// Track surrounding the indicator.
        pub type $track = PartElement<Track>;
        impl $track {
            /// Create an unstyled track.
            #[must_use]
            #[expect(
                clippy::new_without_default,
                reason = "Parts are constructed inside their owning gauge"
            )]
            pub fn new() -> Self {
                Self::with_props(())
            }
        }
        /// Indicator definition.
        #[derive(Debug)]
        pub struct Indicator;
        impl PartSpec for Indicator {
            type Primitive = $primitive;
            type Props = ();
            type State = $state;
            fn slot() -> SlotDefinition<$primitive, (), $state> {
                SlotDefinition::<$primitive, (), _>::new("indicator", |s, _| s.state)
            }
        }
        /// Indicator sized by the gauge's clamped percentage.
        pub type $indicator = PartElement<Indicator>;
        impl $indicator {
            /// Create an indicator. Indeterminate readings have no automatic width.
            #[must_use]
            #[expect(
                clippy::new_without_default,
                reason = "Parts are constructed inside their owning gauge"
            )]
            pub fn new() -> Self {
                Self::with_props(()).with_state(|part, state| {
                    match indicator_style(Option::<f64>::from(state.percent)) {
                        Some(width) => part.w(width),
                        None => part,
                    }
                })
            }
        }
        /// Accessible label definition.
        #[derive(Debug)]
        pub struct Label;
        impl PartSpec for Label {
            type Primitive = $primitive;
            type Props = ();
            type State = $state;
            fn slot() -> SlotDefinition<$primitive, (), $state> {
                SlotDefinition::<$primitive, (), _>::new("label", |s, _| s.state).bind_native(
                    |p, _, cx| {
                        use gpui::AppContext as _;
                        let weak = Rc::downgrade(&p.instance);
                        let id = Rc::as_ptr(&p.handle) as usize;
                        // Lease cleanup needs an App to redraw the surviving root.
                        let label = cx.new(|_| ());
                        cx.observe_release(&label, move |_, cx| {
                            if let Some(i) = weak.upgrade() {
                                let context = i.context();
                                if context.store().update(vec![()], false, |s| {
                                    s.labels.retain(|(k, _)| *k != id);
                                }) {
                                    context.notify(cx);
                                }
                            }
                        })
                        .detach();
                        Subscription::new(move || drop(label))
                    },
                )
            }
            fn bind(
                p: &PartContext<$primitive, ()>,
                text: SharedString,
                _: &mut Window,
                cx: &mut App,
            ) {
                let text = p.handle.explicit_label.borrow().clone().unwrap_or(text);
                let id = Rc::as_ptr(&p.handle) as usize;
                let context = p.instance.context();
                if context.store().update(vec![()], false, |s| {
                    if let Some((_, old)) = s.labels.iter_mut().find(|(k, _)| *k == id) {
                        *old = text;
                    } else {
                        s.labels.push((id, text));
                    }
                }) {
                    context.notify(cx);
                }
            }
        }
        /// Label supplying the root's accessible name. Use `aria_label` on
        /// this part when its content is nested in a styled element.
        pub type $label = PartElement<Label>;
        impl $label {
            /// Create a label.
            #[must_use]
            #[expect(
                clippy::new_without_default,
                reason = "Parts are constructed inside their owning gauge"
            )]
            pub fn new() -> Self {
                Self::with_props(())
            }
        }
        /// Formatted value definition.
        #[derive(Debug)]
        pub struct Value;
        impl PartSpec for Value {
            type Primitive = $primitive;
            type Props = ();
            type State = $value_state;
            fn slot() -> SlotDefinition<$primitive, (), $value_state> {
                SlotDefinition::<$primitive, (), _>::new("value", |s, p| {
                    p.instance.options().display(s.state)
                })
                .attrs(|_, _| Attrs {
                    hidden: true,
                    ..Default::default()
                })
            }
            fn children(
                _: &PartContext<$primitive, ()>,
                state: &$value_state,
            ) -> Option<gpui::AnyElement> {
                use gpui::IntoElement;
                Some(state.text.clone().into_any_element())
            }
        }
        /// Displayed text, hidden from accessibility to avoid reading the value twice.
        pub type $value = PartElement<Value>;
        impl $value {
            /// Create a value part.
            #[must_use]
            #[expect(
                clippy::new_without_default,
                reason = "Parts are constructed inside their owning gauge"
            )]
            pub fn new() -> Self {
                Self::with_props(())
            }
        }
    };
}
pub(crate) use gauge_parts;

/// A gauge's raw reading and currently mounted native labels.
#[derive(Clone, Debug, PartialEq)]
pub struct Reading<S> {
    pub(crate) state: S,
    pub(crate) labels: Vec<(usize, gpui::SharedString)>,
}
