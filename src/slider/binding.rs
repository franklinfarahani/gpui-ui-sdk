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
    /// Registers a slider. The application supplies all parts and styling.
    pub fn new(
        label: impl Into<SharedString>,
        options: SliderOptions,
        compose: impl Fn(Slider) -> Slider + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut controller = options.controller.clone().unwrap_or_default();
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
    fn mounted(&self) -> Option<Rc<PrimitiveInstance<SliderApi>>> {
        // The application can reattach its controller to a different slider.
        // A registration may only drive its own composed instance.
        self.controller.0.instance().filter(|p| {
            p.options().controller.as_ref().and_then(|c| c.1.as_ref()) == self.controller.1.as_ref()
        })
    }
    fn live_options(&self) -> Rc<SliderOptions> {
        self.mounted()
            .map_or_else(|| Rc::new(self.options.clone()), |p| p.options())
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
        let options = self.live_options();
        let v = v
            .into()
            .snapped(&options)
            .shaped(&self.current, options.min);
        if options.locked() || self.current == v {
            return;
        }
        let details = interaction(Reason::Imperative, None);
        let value = if let Some(p) = self.mounted() {
            // The entity is already borrowed here. Emit once, with the
            // owner's actual value, instead of re-entering it via request.
            if !p.propose(v, details.clone(), None) {
                return;
            }
            p.context.notify(cx);
            p.get_value()
        } else {
            if crate::kernel::dispatch(&v, details.clone(), |v, d| options.change(v, d, None))
                || options.value.is_some()
            {
                return;
            }
            v
        };
        if value == self.current {
            return;
        }
        self.emit(self.current.clone(), value, None, None, &details, cx);
        if details.source == ChangeSource::Agent
            && let Some(cb) = &options.on_value_commit
        {
            cb(
                &self.current,
                &SliderValueCommitDetails {
                    thumb: None,
                    details,
                },
            );
        }
    }
}
impl EventEmitter<RequestedChange> for SliderBinding {}
impl Focusable for SliderBinding {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.mounted()
            .and_then(|p| p.context.parts().get("thumb", "0"))
            .map_or_else(|| cx.focus_handle(), |h| h.focus().clone())
    }
}
impl Render for SliderBinding {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let mut options = self.options.clone();
        // Only seed a value written before mount. Supplying an artificial
        // default to a controlled composition would change form reset.
        if !self.controller.0.is_attached()
            && options.value.is_none()
            && self.current != SliderApi::state(&options).value
        {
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
        let options = self.live_options();
        state.properties.insert("min".into(), options.min.into());
        state.properties.insert("max".into(), options.max.into());
        state
            .properties
            .insert("step".into(), options.range().step.into());
        state
            .properties
            .insert("disabled".into(), options.disabled.into());
        state
            .properties
            .insert("readOnly".into(), options.read_only.into());
        if options.locked() {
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
        let options = self.live_options();
        if options.locked() {
            return Err("Slider is not editable".into());
        }
        let range = options.range();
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
            _ => return Err("Invalid slider action".into()),
        };
        if v.as_ref()
            .iter()
            .any(|n| !(range.min..=range.max).contains(n))
        {
            return Err("Slider value is out of range".into());
        }
        self.set_value(v, cx);
        Ok(())
    }
}
pub(super) fn sync(binding: &WeakEntity<SliderBinding>, value: SliderValues, cx: &mut App) {
    let _ = binding.update(cx, |b, cx| {
        if b.current != value {
            b.current = value;
            cx.notify();
        }
    });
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
