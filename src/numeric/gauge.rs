use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, IntoElement, KeyDownEvent, MouseMoveEvent,
    Render, SharedString, Window, accesskit::Role, div, prelude::*, px, relative, rgb,
};

use serde_json::{Value, json};

use crate::number::{NumberFormatOptions, NumberStyle};
use crate::{
    agent::{Control, State},
    controls::Rating as RatingValue,
    forms::{FormControl, FormValue, Violation},
    gauge::{GaugeLabelDetails, GaugeOptions, fraction_between, gauge_aria, gauge_settings},
    number::{NumberFormat, StepRange},
};

type MeterLabel = Box<dyn Fn(f64, f64, &str) -> String>;

/// Bounded measurement with a visual indicator and accessible value text.
pub struct Meter {
    label: SharedString,
    range: StepRange,
    value: f64,
    format: NumberFormatOptions,
    value_label: Option<MeterLabel>,
}

impl std::fmt::Debug for Meter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Meter")
            .field("label", &self.label)
            .field("range", &self.range)
            .field("value", &self.value)
            .field("format", &self.format)
            .finish_non_exhaustive()
    }
}

impl Meter {
    /// Builds a meter. The step on the supplied range does not affect measurements.
    pub fn new(label: impl Into<SharedString>, range: StepRange, value: f64) -> Self {
        let range = range.bounded();
        let (min, max) = range.bounds();
        Self {
            label: label.into(),
            range,
            value: value.max(min).min(max),
            format: NumberFormatOptions {
                style: NumberStyle::Percent,
                ..Default::default()
            },
            value_label: None,
        }
    }

    /// Uses a custom locale or number style for the meter's value label.
    #[must_use]
    pub fn with_format(mut self, format: NumberFormatOptions) -> Self {
        self.format = format;
        self
    }

    /// Overrides the value label using the value, percentage and formatted text.
    #[must_use]
    pub fn with_value_label(mut self, label: impl Fn(f64, f64, &str) -> String + 'static) -> Self {
        self.value_label = Some(Box::new(label));
        self
    }

    /// Returns the clamped measurement.
    #[must_use]
    pub fn value(&self) -> f64 {
        self.value
    }

    /// Returns the position as a fraction of the configured range.
    #[must_use]
    pub fn fraction(&self) -> f64 {
        let (min, max) = self.range.bounds();
        fraction_between(self.value, min, max)
    }

    /// Updates the measurement and refreshes its label and indicator.
    pub fn set_value(&mut self, value: f64, cx: &mut Context<Self>) {
        let (min, max) = self.range.bounds();
        self.value = value.max(min).min(max);
        cx.notify();
    }

    /// Returns the current formatted or custom measurement label.
    #[must_use]
    pub fn value_text(&self) -> String {
        let (min, max) = self.range.bounds();
        let label = |_: Option<f64>, details: GaugeLabelDetails| {
            self.value_label.as_ref().map_or_else(
                || details.formatted.clone(),
                |label| label(self.value, self.fraction() * 100.0, &details.formatted),
            )
        };
        let settings = gauge_settings(GaugeOptions {
            min: Some(min),
            max: Some(max),
            format: Some(NumberFormat::Options(&self.format)),
            locale: Some(&self.format.locale),
            get_value_label: self.value_label.as_ref().map(|_| &label as _),
        });
        gauge_aria(Some(self.value), &settings)
            .text
            .unwrap_or_default()
    }
}

impl Render for Meter {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::theme::Palette::get(cx);
        let (min, max) = self.range.bounds();
        let text = self.value_text();
        div()
            .id("meter")
            .role(Role::Meter)
            .aria_label(self.label.clone())
            .aria_min_numeric_value(min)
            .aria_max_numeric_value(max)
            .aria_numeric_value(self.value)
            .aria_value(text.clone())
            .w_full()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(self.label.clone())
                    .child(text),
            )
            .child(
                div()
                    .w_full()
                    .h(px(8.0))
                    .overflow_hidden()
                    .rounded_md()
                    .bg(rgb(palette.track))
                    .child(
                        div()
                            .h_full()
                            .w(relative(self.fraction() as f32))
                            .bg(rgb(palette.accent)),
                    ),
            )
    }
}

/// A change to the selected rating.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RatingChanged(pub Option<f64>);

/// A star rating with one radio target per selectable increment.
#[derive(Debug)]
pub struct Rating {
    label: SharedString,
    stars: u32,
    parts: u32,
    model: RatingValue,
    initial: RatingValue,
    read_only_score: Option<f64>,
    focus: Vec<FocusHandle>,
    root_focus: FocusHandle,
    preview: Option<f64>,
    preview_on_hover: bool,
    loop_navigation: bool,
    deselectable: bool,
    read_only: bool,
    disabled: bool,
    field_disabled: bool,
}

impl Rating {
    /// Builds a rating. Returns `None` if the star step is invalid.
    pub fn new(
        label: impl Into<SharedString>,
        stars: u32,
        step: f64,
        value: Option<f64>,
        cx: &mut Context<Self>,
    ) -> Option<Self> {
        let mut model = RatingValue::new(stars, step)?;
        model.set_value(value);
        let parts = step.recip().round().max(1.0) as u32;
        let count = stars.checked_mul(parts)?;
        Some(Self {
            label: label.into(),
            stars,
            parts,
            model,
            initial: model,
            read_only_score: value.filter(|n| n.is_finite() && *n >= 0.0 && *n <= f64::from(stars)),
            focus: (0..count)
                .map(|_| cx.focus_handle().tab_stop(true))
                .collect(),
            root_focus: cx.focus_handle(),
            preview: None,
            preview_on_hover: true,
            loop_navigation: false,
            deselectable: false,
            read_only: false,
            disabled: false,
            field_disabled: false,
        })
    }

    /// Sets whether pressing the selected radio clears the rating.
    #[must_use]
    pub fn deselectable(mut self, enabled: bool) -> Self {
        self.deselectable = enabled;
        self
    }

    /// Sets whether hovering previews a score before selecting it.
    #[must_use]
    pub fn preview_on_hover(mut self, enabled: bool) -> Self {
        self.preview_on_hover = enabled;
        self
    }

    /// Sets whether arrow navigation wraps at the first and last scores.
    #[must_use]
    pub fn loop_navigation(mut self, enabled: bool) -> Self {
        self.loop_navigation = enabled;
        self
    }

    /// Shows the score as an accessible image.
    #[must_use]
    pub fn read_only(mut self, enabled: bool) -> Self {
        self.read_only = enabled;
        self
    }

    /// Prevents user selection.
    #[must_use]
    pub fn disabled(mut self, enabled: bool) -> Self {
        self.disabled = enabled;
        self
    }

    /// Returns the selected score.
    #[must_use]
    pub fn value(&self) -> Option<f64> {
        if self.read_only {
            self.read_only_score
        } else {
            self.model.value()
        }
    }

    /// Sets a score on the rating grid, returning whether it was accepted.
    pub fn set_value(&mut self, value: Option<f64>, cx: &mut Context<Self>) -> bool {
        if self.is_disabled() || self.read_only {
            return false;
        }
        let old = self.model.value();
        if !self.model.set_value(value) {
            return false;
        }
        let value = self.model.value();
        if old != value {
            self.read_only_score = value;
            cx.emit(RatingChanged(value));
            cx.notify();
        }
        true
    }

    /// Returns the fill of a one-based star, including any hover preview.
    #[must_use]
    pub fn fill(&self, star: u32) -> f64 {
        self.model.fill(
            star,
            if self.read_only {
                self.read_only_score
            } else {
                self.preview
            },
        )
    }

    fn is_disabled(&self) -> bool {
        self.disabled || self.field_disabled
    }

    fn score(&self, index: usize) -> Option<f64> {
        let parts = self.parts as usize;
        self.model.pointer_score(
            (index / parts + 1) as u32,
            (index % parts) as f64 / f64::from(self.parts) + 0.5 / f64::from(self.parts),
        )
    }

    fn selected_index(&self) -> usize {
        self.model.value().map_or(0, |score| {
            ((score * f64::from(self.parts)).round() as usize).saturating_sub(1)
        })
    }

    fn press(&mut self, index: usize, cx: &mut Context<Self>) {
        let score = self.score(index);
        let value = if self.deselectable && score == self.model.value() {
            None
        } else {
            score
        };
        self.set_value(value, cx);
    }
}

fn score_label(score: Option<f64>) -> String {
    match score {
        Some(1.0) => "1 star".into(),
        Some(score) => format!("{score} stars"),
        None => "No rating".into(),
    }
}

impl Focusable for Rating {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus
            .get(self.selected_index())
            .cloned()
            .unwrap_or_else(|| self.root_focus.clone())
    }
}

impl FormControl for Rating {
    fn set_field_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        let was_disabled = self.is_disabled();
        self.field_disabled = disabled;
        let effective = self.is_disabled();
        if effective == was_disabled {
            return;
        }
        if effective {
            self.preview = None;
        }
        cx.notify();
    }

    fn on_label_press(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_disabled() {
            self.focus_handle(cx).focus(window, cx);
        }
    }

    fn form_values(&self) -> Vec<FormValue> {
        if self.is_disabled() {
            return Vec::new();
        }
        self.value()
            .map(|score| FormValue::Text(score.to_string().into()))
            .into_iter()
            .collect()
    }

    fn violations(&self) -> Vec<Violation> {
        Vec::new()
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        let old = self.value();
        self.model = self.initial;
        let preview = self.preview.take();
        if old != self.value() {
            cx.emit(RatingChanged(self.value()));
            cx.notify();
        } else if preview.is_some() {
            cx.notify();
        }
    }
}

impl Control for Rating {
    fn name(&self) -> (&str, &str) {
        ("rating", &self.label)
    }

    fn inspect(&self) -> State {
        let mut state = State::writable(json!(self.value()));
        state.properties.insert("max".into(), json!(self.stars));
        state
            .properties
            .insert("step".into(), json!(1.0 / f64::from(self.parts)));
        if self.is_disabled() || self.read_only {
            state.actions.clear();
        }
        state
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let value = match (action, args) {
            ("setValue", [Value::Null]) => None,
            ("setValue", [value]) => Some(value.as_f64().ok_or("Expected a rating or null")?),
            _ => return Err("Invalid rating action or arguments".into()),
        };
        if !self.set_value(value, cx) {
            return Err("Rating is locked or the score is outside its grid".into());
        }
        Ok(())
    }
}

impl EventEmitter<RatingChanged> for Rating {}

impl Render for Rating {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::theme::Palette::get(cx);
        if self.is_disabled()
            && (self.root_focus.is_focused(window)
                || self.focus.iter().any(|f| f.is_focused(window)))
        {
            window.blur(cx);
        }
        let interactive = !self.read_only && !self.is_disabled();
        let selected = self.selected_index();
        let size = px(28.0);
        let mut root = div()
            .id("rating")
            .flex()
            .role(if self.read_only {
                Role::Image
            } else {
                Role::RadioGroup
            })
            .aria_label(if self.read_only {
                SharedString::from(score_label(self.value()))
            } else {
                self.label.clone()
            });
        if interactive && self.preview_on_hover {
            root = root.on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if !hovered && this.preview.take().is_some() {
                    cx.notify();
                }
            }));
        }
        root.children((1..=self.stars).map(|star| {
            let fill = self.fill(star) as f32;
            let mut item = div()
                .relative()
                .size(size)
                .text_size(size)
                .line_height(size)
                .text_color(rgb(palette.border))
                .child("★")
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .h_full()
                        .w(size * fill)
                        .overflow_hidden()
                        .text_color(rgb(palette.warning))
                        .child(div().w(size).child("★")),
                );
            if self.read_only {
                return item;
            }
            let width = size / self.parts as f32;
            for part in 0..self.parts {
                let index = ((star - 1) * self.parts + part) as usize;
                let score = self.score(index);
                let focus = self.focus[index].clone();
                let mut radio = div()
                    .id(("rating-radio", index))
                    .debug_selector(move || format!("rating-radio-{index}"))
                    .absolute()
                    .top_0()
                    .left(width * part as f32)
                    .h_full()
                    .w(width)
                    .role(Role::RadioButton)
                    .aria_label(score_label(score))
                    .aria_toggled((score == self.model.value()).into());
                if interactive {
                    radio = radio
                        .cursor_pointer()
                        .track_focus(&focus.clone().tab_stop(index == selected))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if this.is_disabled() || this.read_only {
                                return;
                            }
                            this.focus[index].focus(window, cx);
                            this.press(index, cx);
                        }))
                        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                            if this.is_disabled() || this.read_only {
                                return;
                            }
                            let len = this.focus.len();
                            let next = match event.keystroke.key.as_str() {
                                "left" | "up" if this.loop_navigation => (index + len - 1) % len,
                                "right" | "down" if this.loop_navigation => (index + 1) % len,
                                "left" | "up" => index.saturating_sub(1),
                                "right" | "down" => (index + 1).min(len - 1),
                                "home" => 0,
                                "end" => len - 1,
                                _ => return,
                            };
                            if event.keystroke.modifiers.modified() {
                                return;
                            }
                            if next != index {
                                this.focus[next].focus(window, cx);
                                this.set_value(this.score(next), cx);
                            }
                            cx.stop_propagation();
                        }));
                    if focus.is_focused(window) {
                        radio = radio.border_1().border_color(rgb(palette.accent));
                    }
                    if self.preview_on_hover {
                        radio = radio.on_mouse_move(cx.listener(
                            move |this, _: &MouseMoveEvent, window, cx| {
                                if !this.is_disabled()
                                    && !this.read_only
                                    && !window.last_input_was_touch()
                                    && this.preview != score
                                {
                                    this.preview = score;
                                    cx.notify();
                                }
                            },
                        ));
                    }
                }
                item = item.child(radio);
            }
            item
        }))
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "numeric")))]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn pressing_the_selected_rating_only_clears_a_deselectable_score(cx: &mut TestAppContext) {
        for enabled in [true, false] {
            let (rating, cx) = cx.add_window_view(|_, cx| {
                Rating::new("Quality", 5, 1.0, Some(3.0), cx)
                    .unwrap()
                    .deselectable(enabled)
            });
            let radio = cx.debug_bounds("rating-radio-2").unwrap().center();
            cx.simulate_click(radio, gpui::Modifiers::default());
            assert_eq!(
                rating.read_with(cx, |rating, _| rating.value()),
                (!enabled).then_some(3.0)
            );
        }
    }

    #[gpui::test]
    fn rating_accepts_thirds_and_rejects_scores_between_its_radios(cx: &mut TestAppContext) {
        let (rating, cx) = cx
            .add_window_view(|_, cx| Rating::new("Quality", 5, 1.0 / 3.0, Some(3.0), cx).unwrap());
        rating.update(cx, |rating, cx| {
            assert_eq!(rating.value(), Some(3.0));
            assert!(rating.set_value(Some(4.0), cx));
            assert_eq!(rating.value(), Some(4.0));
            assert!(rating.set_value(Some(0.3333), cx));
            assert_eq!(rating.value(), Some(0.3333));
            assert!(rating.set_value(Some(2.0 / 3.0), cx));
            assert_eq!(rating.value(), Some(0.6667));
        });
        for (step, invalid) in [
            (1.0, 4.5),
            (1.0, -1.0),
            (0.5, 4.3),
            (1.0, 6.0),
            (1.0, f64::NAN),
        ] {
            let (rating, cx) =
                cx.add_window_view(|_, cx| Rating::new("Quality", 5, step, Some(3.0), cx).unwrap());
            rating.update(cx, |rating, cx| {
                assert!(!rating.set_value(Some(invalid), cx));
                assert_eq!(rating.value(), Some(3.0));
            });
        }
    }

    #[gpui::test]
    fn meter_exposes_measurement_and_range_without_progress_status(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, _| {
            Meter::new("Requests", StepRange::new(0., 100., 1.).unwrap(), 40.)
        });
        cx.simulate_accessibility_activation();
        let tree = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        let tree: String = tree.chars().filter(|ch| !ch.is_whitespace()).collect();
        for expected in [
            "Meter",
            r#""min_numeric_value":0.0"#,
            r#""max_numeric_value":100.0"#,
            r#""numeric_value":40.0"#,
            r#""value":"40%""#,
        ] {
            assert!(tree.contains(expected), "{tree}");
        }
        assert!(!tree.contains("ProgressIndicator"));
        assert_eq!(view.read_with(cx, |view, _| view.fraction()), 0.4);
        let meter = Meter::new("Priority", StepRange::new(1., 5., 1.).unwrap(), 3.);
        assert_eq!(meter.value(), 3.);
        assert_eq!(meter.fraction(), 0.5);
        assert_eq!(meter.value_text(), "50%");
    }

    #[gpui::test]
    fn half_star_radios_and_read_only_ratings_have_score_names(app: &mut TestAppContext) {
        let (view, cx) =
            app.add_window_view(|_, cx| Rating::new("Score", 5, 0.5, Some(2.5), cx).unwrap());
        cx.simulate_accessibility_activation();
        let tree = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        assert!(
            tree.contains("1 star") && tree.contains("2.5 stars"),
            "{tree}"
        );
        assert_eq!(tree.matches("RadioButton").count(), 10);
        view.read_with(cx, |view, _| {
            assert_eq!([view.score(4), view.score(5)], [Some(2.5), Some(3.)])
        });
        let (_, cx) = app.add_window_view(|_, cx| {
            Rating::new("Score", 5, 1., Some(4.2), cx)
                .unwrap()
                .read_only(true)
        });
        cx.simulate_accessibility_activation();
        let tree = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        assert!(
            tree.contains("Image") && tree.contains("4.2 stars"),
            "{tree}"
        );
        assert!(!tree.contains("RadioButton"));
    }

    #[gpui::test]
    fn meter_clamps_measurements_and_passes_value_percent_and_text_to_the_label(
        cx: &mut TestAppContext,
    ) {
        let (meter, cx) = cx.add_window_view(|_, _| {
            Meter::new("Requests", StepRange::new(0.0, 1000.0, 1.0).unwrap(), 750.0)
                .with_value_label(|value, percent, formatted| {
                    assert_eq!(formatted, format!("{percent}%"));
                    format!("{value} of 1000 requests ({percent}%)")
                })
        });
        meter.read_with(cx, |meter, _| {
            assert_eq!(meter.value_text(), "750 of 1000 requests (75%)");
        });
        for (input, expected, fraction) in [
            (1400.0, 1000.0, 1.0),
            (-5.0, 0.0, 0.0),
            (650.0, 650.0, 0.65),
        ] {
            meter.update(cx, |meter, cx| meter.set_value(input, cx));
            meter.read_with(cx, |meter, _| {
                assert_eq!(meter.value(), expected);
                assert_eq!(meter.fraction(), fraction);
                assert_eq!(
                    meter.value_text(),
                    format!("{expected} of 1000 requests ({}%)", fraction * 100.0)
                );
            });
        }
        let meter = Meter::new(
            "Temperature",
            StepRange::new(10.0, 20.0, 1.0).unwrap(),
            f64::NAN,
        );
        assert_eq!(meter.value(), 10.0);
    }

    #[gpui::test]
    #[cfg(debug_assertions)]
    fn rating_hovers_without_selecting_and_can_disable_preview(cx: &mut TestAppContext) {
        for enabled in [true, false] {
            let (rating, cx) = cx.add_window_view(|_, cx| {
                Rating::new("Quality", 3, 1.0, Some(1.0), cx)
                    .unwrap()
                    .preview_on_hover(enabled)
            });
            let radio = cx.debug_bounds("rating-radio-1").unwrap().center();
            cx.simulate_event(MouseMoveEvent {
                position: radio,
                pressed_button: None,
                modifiers: gpui::Modifiers::default(),
            });
            rating.read_with(cx, |rating, _| {
                assert_eq!(rating.value(), Some(1.0));
                assert_eq!(rating.preview, enabled.then_some(2.0));
                assert_eq!(rating.fill(2), if enabled { 1.0 } else { 0.0 });
            });
        }
    }

    #[gpui::test]
    fn rating_arrow_navigation_stops_at_the_end_unless_looping(cx: &mut TestAppContext) {
        for enabled in [true, false] {
            let (rating, cx) = cx.add_window_view(|_, cx| {
                Rating::new("Quality", 3, 1.0, Some(3.0), cx)
                    .unwrap()
                    .loop_navigation(enabled)
            });
            cx.update(|window, cx| rating.read(cx).focus_handle(cx).focus(window, cx));
            cx.simulate_keystrokes("right");
            assert_eq!(
                rating.read_with(cx, |rating, _| rating.value()),
                Some(if enabled { 1.0 } else { 3.0 })
            );
        }
    }

    #[gpui::test]
    fn rating_form_reset_restores_the_initial_score(cx: &mut TestAppContext) {
        let (rating, cx) =
            cx.add_window_view(|_, cx| Rating::new("Quality", 5, 0.5, Some(2.5), cx).unwrap());
        rating.update(cx, |rating, cx| {
            assert!(rating.apply("setValue", &[json!(4.3)], cx).is_err());
            assert!(rating.apply("setValue", &[json!(4.5)], cx).is_ok());
            assert_eq!(rating.form_values(), vec![FormValue::Text("4.5".into())]);
            rating.reset(cx);
            assert_eq!(rating.inspect().value, json!(2.5));
        });
    }

    #[gpui::test]
    fn publishes_meter_text_and_unstepped_measurement(cx: &mut TestAppContext) {
        let range = StepRange::new(0.0, 512.0, 10.0).unwrap();
        let (meter, cx) = cx.add_window_view(|_, _| {
            Meter::new("Disk", range, 128.0).with_format(NumberFormatOptions {
                style: NumberStyle::Unit("GB".into()),
                ..Default::default()
            })
        });
        cx.simulate_accessibility_activation();
        assert_eq!(meter.read_with(cx, |meter, _| meter.value_text()), "128 GB");
        let tree = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        assert!(tree.contains("Meter") && tree.contains("128 GB"), "{tree}");
        meter.update(cx, |meter, cx| meter.set_value(f64::NAN, cx));
        assert_eq!(meter.read_with(cx, |meter, _| meter.value()), 0.0);
    }

    #[gpui::test]
    fn fractional_rating_radios_move_selection_with_keyboard(cx: &mut TestAppContext) {
        let (rating, cx) =
            cx.add_window_view(|_, cx| Rating::new("Quality", 5, 0.5, Some(2.5), cx).unwrap());
        assert_eq!(rating.read_with(cx, |rating, _| rating.fill(3)), 0.5);
        cx.update(|window, cx| rating.read(cx).focus_handle(cx).focus(window, cx));
        cx.simulate_keystrokes("right");
        assert_eq!(rating.read_with(cx, |rating, _| rating.value()), Some(3.0));
        assert!(!rating.update(cx, |rating, cx| rating.set_value(Some(4.3), cx)));
        cx.simulate_accessibility_activation();
        let tree = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        assert_eq!(tree.matches("RadioButton").count(), 10, "{tree}");
    }

    #[gpui::test]
    fn field_disabled_rating_blocks_focus_agent_and_submission(cx: &mut TestAppContext) {
        let (control, cx) =
            cx.add_window_view(|_, cx| Rating::new("Rating", 5, 1.0, Some(3.0), cx).unwrap());
        cx.update(|window, cx| {
            control.update(cx, |control, cx| control.on_label_press(window, cx))
        });
        cx.update(|window, cx| assert!(control.read(cx).focus_handle(cx).is_focused(window)));
        control.update(cx, |control, cx| {
            control.set_field_disabled(true, cx);
            assert!(control.inspect().actions.is_empty());
            assert!(!control.inspect().editing);
            assert!(control.restore(&serde_json::json!(4.0), cx).is_err());
            assert!(control.form_values().is_empty());
            assert!(control.violations().is_empty());
        });
        cx.simulate_keystrokes("tab right");
        cx.update(|window, cx| {
            control.update(cx, |control, cx| {
                control.on_label_press(window, cx);
                assert!(!control.focus_handle(cx).is_focused(window));
                control.set_field_disabled(false, cx);
                assert_eq!(control.form_values(), [FormValue::Text("3".into())]);
            })
        });
    }
}
