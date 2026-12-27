//! GPUI agents track entities. This registration holds the controller and
//! forwards the same accepted edits and commits that drive the rendered parts.
use super::*;
use crate::agent::{Observation, RequestedChange, State};
use gpui::{Context, Entity, EventEmitter, FocusHandle, Focusable, Render, WeakEntity};
use serde_json::{Value, json};

/// A native registration for an agent that needs to drive a composed slider.
pub struct SliderBinding {
    label: SharedString,
    options: SliderOptions,
    current: SliderValues,
    editing: bool,
    controller: SliderController,
    compose: Rc<dyn Fn(Slider) -> Slider>,
}
impl std::fmt::Debug for SliderBinding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SliderBinding")
            .field("label", &self.label)
            .field("current", &self.current)
            .finish_non_exhaustive()
    }
}
impl SliderBinding {
    /// Registers an uncontrolled slider. The application supplies all parts and styling.
    pub fn new(
        label: impl Into<SharedString>,
        options: SliderOptions,
        compose: impl Fn(Slider) -> Slider + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut controller = create_slider_controller();
        controller.1 = Some(cx.weak_entity());
        let current = SliderApi::state(&options).value;
        Self {
            label: label.into(),
            options,
            current,
            editing: false,
            controller,
            compose: Rc::new(compose),
        }
    }
    /// The current number or ordered range.
    #[must_use]
    pub fn get_value(&self) -> &SliderValues {
        &self.current
    }
    fn locked(&self) -> bool {
        self.controller
            .0
            .instance()
            .map_or_else(|| self.options.locked(), |p| p.context.options().locked())
    }
    fn emit(
        &mut self,
        previous: SliderValues,
        v: SliderValues,
        mode: Option<Observation>,
        thumb: Option<usize>,
        details: &EventDetails<Reason, InputEvent>,
        cx: &mut Context<Self>,
    ) {
        self.current = v.clone();
        self.editing = mode == Some(Observation::Live);
        cx.emit(RequestedChange {
            mode,
            key: "value",
            previous: json!(previous),
            value: json!(v),
            reason: details.reason.into(),
            input: details.source,
            thumb,
        });
        cx.notify();
    }
    /// Writes through the mounted primitive, or prepares its value before the first mount.
    pub fn set_value(&mut self, v: impl Into<SliderValues>, cx: &mut Context<Self>) {
        let v = v.into().snapped(&self.options);
        let v = match self.current {
            SliderValues::Single(_) => {
                SliderValues::Single(v.as_ref().first().copied().unwrap_or(self.options.min))
            }
            SliderValues::Range(_) => SliderValues::Range(v.as_ref().to_vec()),
        };
        if self.locked() || self.current == v {
            return;
        }
        if let Some(p) = self.controller.0.instance() {
            // This registration already has the entity borrowed for the agent's write.
            if !p.propose(v.clone(), interaction(Reason::Imperative, None), None) {
                return;
            }
            p.context.notify(cx);
        }
        self.emit(
            self.current.clone(),
            v,
            None,
            None,
            &interaction(Reason::Imperative, None),
            cx,
        );
    }
}
impl EventEmitter<RequestedChange> for SliderBinding {}
impl Focusable for SliderBinding {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.controller
            .0
            .instance()
            .and_then(|p| p.context.parts().first("thumb"))
            .map_or_else(|| cx.focus_handle(), |h| h.focus().clone())
    }
}
impl Render for SliderBinding {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let mut options = self.options.clone();
        if !self.controller.0.is_attached() {
            options.default_value = Some(self.current.clone());
        }
        options.controller = Some(self.controller.clone());
        (self.compose)(Slider::with_options(options).id("slider-binding"))
    }
}
impl crate::agent::Control for SliderBinding {
    fn name(&self) -> (&str, &str) {
        ("slider", &self.label)
    }
    fn observe_requests(
        view: &Entity<Self>,
        mut notify: impl FnMut(RequestedChange, &mut App) + 'static,
        cx: &mut App,
    ) -> Option<gpui::Subscription> {
        Some(cx.subscribe(view, move |_, event: &RequestedChange, cx| {
            notify(event.clone(), cx)
        }))
    }
    fn inspect(&self) -> State {
        let mut state = State::writable(json!(self.current));
        state.editing = self.editing;
        state
            .properties
            .insert("min".into(), self.options.min.into());
        state
            .properties
            .insert("max".into(), self.options.range().max_on_grid().into());
        let locked = self.locked();
        state.properties.insert("disabled".into(), locked.into());
        if locked {
            state.actions.clear();
        } else if matches!(self.current, SliderValues::Single(_)) {
            state.actions.extend(["increment", "decrement"]);
        }
        state
    }
    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.locked() {
            return Err("Slider is not editable".into());
        }
        let range = self.options.range();
        let v = match (action, args, &self.current) {
            ("setValue", [v], SliderValues::Single(_)) => {
                SliderValues::Single(v.as_f64().ok_or("Expected a number")?)
            }
            ("setValue", [Value::Array(v)], SliderValues::Range(old)) if v.len() == old.len() => {
                SliderValues::Range(
                    v.iter()
                        .map(Value::as_f64)
                        .collect::<Option<Vec<_>>>()
                        .ok_or("Expected numbers")?,
                )
            }
            ("increment" | "decrement", [], SliderValues::Single(n)) => {
                SliderValues::Single(range.step_by(*n, if action == "increment" { 1 } else { -1 }))
            }
            _ => return Err("Invalid slider action".into()),
        };
        if v.as_ref()
            .iter()
            .any(|n| !(range.min..=range.max_on_grid()).contains(n))
        {
            return Err("Slider value is out of range".into());
        }
        if action != "setValue" && self.current == v {
            return Err("Slider is at its limit".into());
        }
        self.set_value(v, cx);
        Ok(())
    }
}
pub(super) fn changed(
    binding: &WeakEntity<SliderBinding>,
    previous: SliderValues,
    v: SliderValues,
    thumb: Option<usize>,
    d: &EventDetails<Reason, InputEvent>,
    cx: &mut App,
) {
    let mode = matches!(
        d.reason,
        Reason::StepKey | Reason::TrackPress | Reason::Drag | Reason::AccessibilityAdjust
    )
    .then_some(Observation::Live);
    let _ = binding.update(cx, |b, cx| b.emit(previous, v, mode, thumb, d, cx));
}
pub(super) fn end_edit(binding: &WeakEntity<SliderBinding>, cx: &mut App) {
    let _ = binding.update(cx, |b, _| b.editing = false);
}

pub(super) fn committed(
    binding: &WeakEntity<SliderBinding>,
    previous: SliderValues,
    v: SliderValues,
    d: &SliderValueCommitDetails,
    cx: &mut App,
) {
    let _ = binding.update(cx, |b, cx| {
        b.emit(previous, v, Some(Observation::Committed), d.thumb, d, cx)
    });
}

#[cfg(all(
    test,
    any(
        not(sdk_focus),
        sdk_focus = "testing",
        sdk_focus = "agent",
        sdk_focus = "slider"
    )
))]
impl SliderBinding {
    pub(crate) fn sample(name: &'static str, r: StepRange, v: f64, cx: &mut Context<Self>) -> Self {
        use gpui::{ParentElement, Styled};
        Self::new(
            name,
            SliderOptions {
                min: r.min,
                max: r.max,
                step: r.step,
                default_value: Some(v.into()),
                ..Default::default()
            },
            move |s| {
                s.child(
                    SliderControl::new().h_8().w_full().child(
                        SliderTrack::new()
                            .relative()
                            .size_full()
                            .child(SliderThumb::new().size_4().aria_label(name)),
                    ),
                )
            },
            cx,
        )
    }
    #[cfg(any(not(sdk_focus), sdk_focus = "testing"))]
    pub(crate) fn sample_direction(mut self, dir: number::TrackDirection) -> Self {
        self.options.rtl = dir == number::TrackDirection::RightToLeft;
        self
    }
}
