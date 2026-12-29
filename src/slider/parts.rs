use super::*;
use crate::parts::Mount;
use gpui::{
    Styled,
    accesskit::{Action, ActionData},
    relative,
};

/// State supplied to slider parts.
#[derive(Clone, Debug, PartialEq)]
pub struct SliderState {
    /// The current value.
    pub value: SliderValues,

    /// Whether the slider is disabled.
    pub disabled: bool,
    /// Whether changes are refused.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// Whether the value is required.
    pub required: bool,
    /// Whether a drag is active.
    pub dragging: bool,
    /// The track axis.
    pub orientation: NumberOrientation,
}
/// State supplied to Thumb parts.
#[derive(Clone, Debug, PartialEq)]
pub struct SliderThumbState {
    /// Position in the ordered values.
    pub index: usize,
    /// This thumb's value.
    #[doc(alias = "thumbValue")]
    pub thumb_value: f64,
    /// Position from zero to one hundred.
    pub percent: f64,

    /// Whether the slider is disabled.
    pub disabled: bool,
    /// Whether changes are refused.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// Whether the value is required.
    pub required: bool,
    /// Whether a drag is active.
    pub dragging: bool,
    /// The track axis.
    pub orientation: NumberOrientation,
}
/// State supplied to Value parts.
#[derive(Clone, Debug, PartialEq)]
pub struct SliderValueState {
    /// The current value.
    pub value: SliderValues,
    /// Formatted values joined by an en dash.
    pub text: SharedString,
    /// Whether the slider is disabled.
    pub disabled: bool,
    /// Whether changes are refused.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// Whether the value is required.
    pub required: bool,
    /// Whether a drag is active.
    pub dragging: bool,
    /// The track axis.
    pub orientation: NumberOrientation,
}
/// State of the pointer surface.
pub type SliderControlState = SliderState;
/// State of the track.
pub type SliderTrackState = SliderState;
/// State of the filled interval.
pub type SliderIndicatorState = SliderState;
/// A thumb's position in the ordered range.
#[derive(Clone, Debug, Default)]
pub struct SliderThumbProps {
    /// Zero-based thumb index.
    pub index: usize,
}
type Part<P = ()> = PartContext<SliderApi, P>;
fn disabled_attrs(_: &SliderStore, p: &Part) -> Attrs {
    Attrs {
        disabled: p.instance.context.options().disabled,
        ..Default::default()
    }
}
fn state(s: &SliderStore, p: &Part) -> SliderState {
    let o = p.instance.context.options();
    SliderState {
        value: s.value.clone(),
        disabled: o.disabled,
        read_only: o.read_only,
        required: o.required,
        dragging: p.instance.gesture.borrow().is_some(),
        orientation: o.orientation,
    }
}
impl SliderApi {
    /// Slots exposed by the primitive.
    #[must_use]
    pub fn slots() -> SlotFactory<Self> {
        SlotFactory::default()
            .slot(SliderRootPart::slot())
            .slot(SliderControlPart::slot())
            .slot(SliderTrackPart::slot())
            .slot(SliderIndicatorPart::slot())
            .slot(SliderThumbPart::slot())
            .slot(SliderValuePart::slot())
    }
}
/// Slider root slot.
#[derive(Debug)]
pub struct SliderRootPart;
impl PartSpec for SliderRootPart {
    type Primitive = SliderApi;
    type Props = ();
    type State = SliderState;
    fn slot() -> SlotDefinition<SliderApi, (), SliderState> {
        SlotDefinition::new("root", state).attrs(|s, p| Attrs {
            role: (s.value.as_ref().len() > 1).then_some(Role::Group),
            label: (s.value.as_ref().len() > 1)
                .then(|| Around::find(&p.around, None, None).props().label)
                .flatten(),
            disabled: p.instance.context.options().disabled,
            ..Default::default()
        })
    }
}
impl RootPart for SliderRootPart {
    fn prepare(o: &mut SliderOptions, scope: &Scope) {
        let field = Around::find(scope, o.form.as_ref(), None).props();
        o.disabled |= field.disabled;
        if o.name.is_none() {
            o.name = field.name;
        }
    }
    fn rendered(
        instance: &Rc<PrimitiveInstance<SliderApi>>,
        scope: &Scope,
        _: &mut Window,
        cx: &mut App,
    ) {
        Around::find(scope, instance.context.options().form.as_ref(), None).join(instance.clone());
        if let Some(binding) = instance
            .context
            .options()
            .controller
            .as_ref()
            .and_then(|c| c.1.as_ref())
        {
            binding::sync(binding, instance.get_value(), cx);
        }
        if let Some(edit) = instance.locked_edit.take() {
            let instance = Rc::downgrade(instance);
            cx.defer(move |cx| {
                if let Some(instance) = instance.upgrade() {
                    instance.commit(edit, cx);
                }
            });
        }
    }
}
/// Unstyled slider root.
pub type Slider = Root<SliderRootPart>;
impl Slider {
    /// Starts an uncontrolled slider at zero.
    #[must_use]
    #[track_caller]
    #[expect(
        clippy::new_without_default,
        reason = "caller location identifies the root"
    )]
    pub fn new() -> Self {
        Self::with_options(Default::default())
    }
    /// Starts a slider with the supplied options.
    #[must_use]
    #[track_caller]
    pub fn with_options(options: SliderOptions) -> Self {
        Self::make(options)
    }
    /// Sets `SliderOptions::value`.
    #[must_use]
    pub fn value(self, v: impl Into<SliderValues>) -> Self {
        self.set(|o| o.value = Some(v.into()))
    }
    /// Sets `SliderOptions::default_value`.
    #[must_use]
    #[doc(alias = "defaultValue")]
    pub fn default_value(self, v: impl Into<SliderValues>) -> Self {
        self.set(|o| o.default_value = Some(v.into()))
    }
    /// Sets `SliderOptions::min`.
    #[must_use]
    pub fn min(self, v: f64) -> Self {
        self.set(|o| o.min = v)
    }
    /// Sets `SliderOptions::max`.
    #[must_use]
    pub fn max(self, v: f64) -> Self {
        self.set(|o| o.max = v)
    }
    /// Sets `SliderOptions::step`.
    #[must_use]
    pub fn step(self, v: f64) -> Self {
        self.set(|o| o.step = v)
    }
    /// Sets `SliderOptions::large_step`.
    #[must_use]
    #[doc(alias = "largeStep")]
    pub fn large_step(self, v: f64) -> Self {
        self.set(|o| o.large_step = Some(v))
    }
    /// Sets `SliderOptions::min_steps_between_thumbs`.
    #[must_use]
    #[doc(alias = "minStepsBetweenThumbs")]
    pub fn min_steps_between_thumbs(self, v: f64) -> Self {
        self.set(|o| o.min_steps_between_thumbs = v)
    }
    /// Sets `SliderOptions::orientation`.
    #[must_use]
    pub fn orientation(self, v: NumberOrientation) -> Self {
        self.set(|o| o.orientation = v)
    }
    /// Sets `SliderOptions::thumb_alignment`.
    #[must_use]
    #[doc(alias = "thumbAlignment")]
    pub fn thumb_alignment(self, v: ThumbAlignment) -> Self {
        self.set(|o| o.thumb_alignment = v)
    }
    /// Sets `SliderOptions::rtl`.
    #[must_use]
    pub fn rtl(self, v: bool) -> Self {
        self.set(|o| o.rtl = v)
    }
    /// Sets `SliderOptions::disabled`.
    #[must_use]
    pub fn disabled(self, v: bool) -> Self {
        self.set(|o| o.disabled = v)
    }
    /// Sets `SliderOptions::read_only`.
    #[must_use]
    #[doc(alias = "readOnly")]
    pub fn read_only(self, v: bool) -> Self {
        self.set(|o| o.read_only = v)
    }
    /// Sets `SliderOptions::required`.
    #[must_use]
    pub fn required(self, v: bool) -> Self {
        self.set(|o| o.required = v)
    }
    /// Sets `SliderOptions::debug`.
    #[must_use]
    pub fn debug(self, v: bool) -> Self {
        self.set(|o| o.debug = v)
    }
    /// Sets `SliderOptions::name`.
    #[must_use]
    pub fn name(self, v: impl Into<SharedString>) -> Self {
        self.set(|o| o.name = Some(v.into()))
    }
    /// Sets `SliderOptions::form`.
    #[must_use]
    pub fn form(self, v: impl Into<SharedString>) -> Self {
        self.set(|o| o.form = Some(v.into()))
    }
    /// Sets `SliderOptions::locale`.
    #[must_use]
    pub fn locale(self, v: impl Into<SharedString>) -> Self {
        self.set(|o| o.locale = Some(v.into()))
    }
    /// Sets `SliderOptions::format`.
    #[must_use]
    pub fn format(self, v: number::NumberFormat<'static>) -> Self {
        self.set(|o| o.format = Some(v))
    }
    /// Sets `SliderOptions::controller`.
    #[must_use]
    pub fn controller(self, v: &SliderController) -> Self {
        self.set(|o| o.controller = Some(v.clone()))
    }
    /// Sets `SliderOptions::on_value_change`.
    #[must_use]
    #[doc(alias = "onValueChange")]
    pub fn on_value_change(
        self,
        v: impl Fn(&SliderValues, &mut SliderValueChangeDetails) + 'static,
    ) -> Self {
        self.set(|o| o.on_value_change = Some(Rc::new(v)))
    }
    /// Sets `SliderOptions::on_value_commit`.
    #[must_use]
    #[doc(alias = "onValueCommit")]
    pub fn on_value_commit(
        self,
        v: impl Fn(&SliderValues, &SliderValueCommitDetails) + 'static,
    ) -> Self {
        self.set(|o| o.on_value_commit = Some(Rc::new(v)))
    }
}
/// Track of a slider.
pub type SliderTrack = PartElement<SliderTrackPart>;
impl SliderTrack {
    /// Builds the track.
    #[must_use]
    #[expect(
        clippy::new_without_default,
        reason = "created inside an enclosing slider"
    )]
    pub fn new() -> Self {
        Self::with_props(())
    }
}
/// Slider track slot.
#[derive(Debug)]
pub struct SliderTrackPart;
/// Control of a slider.
pub type SliderControl = PartElement<SliderControlPart>;
impl SliderControl {
    /// Builds the control.
    #[must_use]
    #[expect(
        clippy::new_without_default,
        reason = "created inside an enclosing slider"
    )]
    pub fn new() -> Self {
        Self::with_props(())
    }
}
/// Slider control slot.
#[derive(Debug)]
pub struct SliderControlPart;
/// Indicator of a slider.
pub type SliderIndicator = PartElement<SliderIndicatorPart>;
impl SliderIndicator {
    /// Builds the indicator.
    #[must_use]
    #[expect(
        clippy::new_without_default,
        reason = "created inside an enclosing slider"
    )]
    pub fn new() -> Self {
        Self::with_props(())
    }
}
/// Slider indicator slot.
#[derive(Debug)]
pub struct SliderIndicatorPart;
/// Value of a slider.
pub type SliderValue = PartElement<SliderValuePart>;
impl SliderValue {
    /// Builds the value.
    #[must_use]
    #[expect(
        clippy::new_without_default,
        reason = "created inside an enclosing slider"
    )]
    pub fn new() -> Self {
        Self::with_props(())
    }
}
/// Slider value slot.
#[derive(Debug)]
pub struct SliderValuePart;
/// Thumb of a slider.
pub type SliderThumb = PartElement<SliderThumbPart>;
impl SliderThumb {
    /// Builds the thumb.
    #[must_use]
    #[expect(
        clippy::new_without_default,
        reason = "created inside an enclosing slider"
    )]
    pub fn new() -> Self {
        Self::with_props(Default::default())
    }
    /// Selects a thumb in a range.
    #[must_use]
    pub fn index(self, index: usize) -> Self {
        self.map_props(|p| p.index = index)
    }
}
/// Slider thumb slot.
#[derive(Debug)]
pub struct SliderThumbPart;
impl PartSpec for SliderTrackPart {
    type Primitive = SliderApi;
    type Props = ();
    type State = SliderTrackState;
    fn slot() -> SlotDefinition<SliderApi, (), SliderState> {
        SlotDefinition::new("track", state).attrs(disabled_attrs)
    }
}
impl PartSpec for SliderIndicatorPart {
    type Primitive = SliderApi;
    type Props = ();
    type State = SliderIndicatorState;
    fn slot() -> SlotDefinition<SliderApi, (), SliderState> {
        SlotDefinition::new("indicator", state).attrs(disabled_attrs)
    }
    fn place(m: Mount<Self>, w: &mut Window, cx: &mut App) -> gpui::AnyElement {
        let api = &m.context().instance;
        let o = api.context.options();
        let v = api.get_value();
        let vs = v.as_ref();
        let start = if vs.len() > 1 { o.percent(vs[0]) } else { 0. };
        let end = o.percent(vs.last().copied().unwrap_or(o.min));
        let pos = relative((start / 100.) as f32);
        let span = relative(((end - start) / 100.) as f32);
        m.style(|d| {
            if o.orientation == NumberOrientation::Vertical {
                d.absolute().bottom(pos).h(span).left_0().right_0()
            } else if o.rtl {
                d.absolute().right(pos).w(span).top_0().bottom_0()
            } else {
                d.absolute().left(pos).w(span).top_0().bottom_0()
            }
        })
        .build(w, cx)
    }
}
impl PartSpec for SliderValuePart {
    type Primitive = SliderApi;
    type Props = ();
    type State = SliderValueState;
    fn slot() -> SlotDefinition<SliderApi, (), SliderValueState> {
        SlotDefinition::new("value", |s, p: &Part| {
            let st = state(s, p);
            let o = p.instance.context.options();
            let text = st
                .value
                .as_ref()
                .iter()
                .map(|v| o.format(*v))
                .collect::<Vec<_>>()
                .join(" – ")
                .into();
            SliderValueState {
                value: st.value,
                text,
                disabled: st.disabled,
                read_only: st.read_only,
                required: st.required,
                dragging: st.dragging,
                orientation: st.orientation,
            }
        })
        .role(Role::Status)
    }
    fn children(_: &Part, s: &SliderValueState) -> Option<gpui::AnyElement> {
        Some(s.text.clone().into_any_element())
    }
}
impl PartSpec for SliderControlPart {
    type Primitive = SliderApi;
    type Props = ();
    type State = SliderControlState;
    fn slot() -> SlotDefinition<SliderApi, (), SliderState> {
        SlotDefinition::new("control", state)
            .attrs(disabled_attrs)
            .on_mouse_down(|p, e, w, cx| {
                p.instance.press(e, w, cx);
            })
    }
    fn place(m: Mount<Self>, w: &mut Window, cx: &mut App) -> gpui::AnyElement {
        let api = &m.context().instance;
        let binding = api
            .drag
            .borrow_mut()
            .get_or_insert_with(|| {
                let moving = Rc::downgrade(api);
                let ending = moving.clone();
                bind_drag(BindDragOptions {
                    on_move: Some(Box::new(move |sample, w, cx| {
                        if let Some(p) = moving.upgrade() {
                            p.motion(sample.event, w, cx);
                        }
                    })),
                    on_end: Some(Box::new(move |_, _, cx| {
                        if let Some(p) = ending.upgrade()
                            && let Some(mut g) = p.gesture.take()
                        {
                            if let Some(release) = g.release {
                                g.edit.event = Some(release);
                            }
                            p.commit(g.edit, cx);
                            p.context.notify(cx);
                        }
                    })),
                    ..Default::default()
                })
            })
            .clone();
        let weak = Rc::downgrade(api);
        // Capture the terminal event separately. The drag listener may still
        // deliver a queued move immediately before calling on_end.
        let mouse = weak.clone();
        let touch = weak.clone();
        let release = gpui::canvas(
            |_, _, _| (),
            move |_, (), w, _| {
                w.on_mouse_event(move |e: &gpui::MouseUpEvent, phase, _, _| {
                    if phase == gpui::DispatchPhase::Capture
                        && e.button == gpui::MouseButton::Left
                        && let Some(p) = mouse.upgrade()
                        && let Some(g) = p.gesture.borrow_mut().as_mut()
                        && !matches!(g.edit.event, Some(InputEvent::TouchDrag(_)))
                    {
                        g.release = Some(InputEvent::MouseUp(e.clone()));
                    }
                });
                w.on_mouse_event(move |e: &gpui::TouchDragEvent, phase, _, _| {
                    if phase == gpui::DispatchPhase::Capture
                        && matches!(
                            e.phase,
                            gpui::TouchPhase::Ended | gpui::TouchPhase::Cancelled
                        )
                        && let Some(p) = touch.upgrade()
                        && let Some(g) = p.gesture.borrow_mut().as_mut()
                        && matches!(g.edit.event, Some(InputEvent::TouchDrag(_)))
                    {
                        g.release = Some(InputEvent::TouchDrag(e.clone()));
                    }
                });
            },
        )
        .absolute()
        .size(gpui::px(0.));
        m.child(release)
            .child(binding.touch_handle(move |e, w, cx| {
                weak.upgrade().is_some_and(|p| {
                    p.begin(e.start_position, InputEvent::TouchDrag(e.clone()), w, cx)
                })
            }))
            .child(binding.listener())
            .build(w, cx)
    }
}
impl PartSpec for SliderThumbPart {
    type Primitive = SliderApi;
    type Props = SliderThumbProps;
    type State = SliderThumbState;
    fn key(p: &SliderThumbProps, _: &Scope) -> SharedString {
        p.index.to_string().into()
    }
    fn slot() -> SlotDefinition<SliderApi, SliderThumbProps, SliderThumbState> {
        let mut slot =
            SlotDefinition::new("thumb", |s: &SliderStore, p: &Part<SliderThumbProps>| {
                let o = p.instance.context.options();
                let i = p.props.index;
                let v = s.value.as_ref().get(i).copied().unwrap_or(o.min);
                SliderThumbState {
                    index: i,
                    thumb_value: v,
                    percent: o.percent(v),
                    disabled: o.disabled,
                    read_only: o.read_only,
                    required: o.required,
                    dragging: p.instance.gesture.borrow().is_some(),
                    orientation: o.orientation,
                }
            })
            .key(|p| p.index.to_string().into())
            .props(PropSchema::default().with("index", PropKind::Number))
            .role(Role::Slider)
            .keys(&[
                "ArrowUp",
                "ArrowDown",
                "ArrowLeft",
                "ArrowRight",
                "shift+ArrowUp",
                "shift+ArrowDown",
                "shift+ArrowLeft",
                "shift+ArrowRight",
                "alt+ArrowUp",
                "alt+ArrowDown",
                "alt+ArrowLeft",
                "alt+ArrowRight",
                "PageUp",
                "PageDown",
                "Home",
                "End",
                "Escape",
            ])
            .focusable(|_, p| {
                if p.instance.context.options().disabled {
                    Focusable::No
                } else {
                    Focusable::Tab
                }
            })
            .attrs(|s, p| {
                let o = p.instance.context.options();
                let i = p.props.index;
                let v = s.value.as_ref().get(i).copied().unwrap_or(o.min);
                let (lo, hi) = o.bounds(s.value.as_ref(), i);
                let field = Around::find(&p.around, o.form.as_ref(), None).props();
                let flags = [
                    o.read_only.then_some("Read only"),
                    o.required.then_some("Required"),
                    field.description.as_deref(),
                ]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>();
                Attrs {
                    invalid: field.invalid,
                    numeric_range: Some((lo, hi, Some(v))),
                    orientation: Some(if o.orientation == NumberOrientation::Vertical {
                        gpui::Orientation::Vertical
                    } else {
                        gpui::Orientation::Horizontal
                    }),
                    value: Some(o.format(v).into()),
                    disabled: o.disabled,
                    description: (!flags.is_empty()).then(|| flags.join(". ").into()),
                    ..Default::default()
                }
            })
            .on_mouse_down(|p, e, w, cx| p.instance.press(e, w, cx))
            .on_key_down(|p, e, w, cx| p.instance.key(p.props.index, e, w, cx))
            .on_key_up(|p, _, _, cx| p.instance.commit_keys(cx))
            .bind_native(|p, w, cx| {
                let weak = Rc::downgrade(&p.instance);
                let sub = w.on_focus_out(p.handle.focus(), cx, move |_, _, cx| {
                    if let Some(api) = weak.upgrade() {
                        api.commit_keys(cx);
                    }
                });
                crate::kernel::Subscription::new(move || drop(sub))
            });
        slot.adjust = Some(|p, action, data, _, cx| {
            let api = &p.instance;
            let i = p.props.index;
            let start = api.get_value();
            let Some(&v) = start.as_ref().get(i) else {
                return;
            };
            let range = api.context.options().range();
            let target = match (action, data) {
                (Action::Increment, _) => number::step_value(v, 1., range),
                (Action::Decrement, _) => number::step_value(v, -1., range),
                (Action::SetValue, Some(ActionData::NumericValue(n))) if n.is_finite() => *n,
                (Action::SetValue, Some(ActionData::Value(s))) => {
                    let Some(n) = s.trim().parse::<f64>().ok().filter(|n| n.is_finite()) else {
                        return;
                    };
                    n
                }
                _ => return,
            };
            if api.adjust(i, target, Reason::AccessibilityAdjust, None, cx) {
                api.commit(
                    Edit {
                        start,
                        index: Some(i),
                        reason: Reason::AccessibilityAdjust,
                        event: None,
                    },
                    cx,
                );
            }
        });
        slot
    }
    fn place(m: Mount<Self>, w: &mut Window, cx: &mut App) -> gpui::AnyElement {
        let p = m.context();
        let o = p.instance.context.options();
        let v = p.instance.get_value();
        let t = (o.percent(v.as_ref().get(p.props.index).copied().unwrap_or(o.min)) / 100.) as f32;
        let shift = if o.thumb_alignment == ThumbAlignment::Edge {
            t
        } else {
            0.5
        };
        let (x, y, dx, dy) = if o.orientation == NumberOrientation::Vertical {
            (0.5, 1. - t, 0.5, 1. - shift)
        } else if o.rtl {
            (1. - t, 0.5, 1. - shift, 0.5)
        } else {
            (t, 0.5, shift, 0.5)
        };
        // A single thumb is the field's label target. In a range the
        // field names the group and the caller names the individual thumbs.
        let label = (v.as_ref().len() == 1 && p.props.index == 0)
            .then(|| Around::find(&p.around, o.form.as_ref(), None).props().label)
            .flatten();
        m.style(|d| {
            let d = d.absolute().left(relative(x)).top(relative(y));
            if let Some(label) = label {
                d.aria_label(label)
            } else {
                d
            }
        })
        .translate(-dx, -dy)
        .build(w, cx)
    }
}

impl SliderApi {
    fn press(&self, e: &gpui::MouseDownEvent, w: &mut Window, cx: &mut App) {
        if !self.context.options().locked()
            && let Some(d) = self.drag.borrow().clone()
            && d.press(e)
        {
            if self.begin(e.position, InputEvent::MouseDown(e.clone()), w, cx) {
                w.prevent_default();
            } else {
                d.stop();
            }
        }
    }
    fn key(&self, i: usize, e: &gpui::KeyDownEvent, w: &mut Window, cx: &mut App) {
        let o = self.context.options();
        if o.disabled {
            return;
        }
        if e.keystroke.key == "escape"
            && let Some(g) = self.gesture.take()
        {
            if let Some(d) = self.drag.borrow().clone() {
                d.cancel(w, cx);
            }
            self.request(g.edit.start, g.edit.reason, g.edit.event, g.edit.index, cx);
            if let Some(binding) = o.controller.as_ref().and_then(|c| c.1.as_ref()) {
                binding::end_edit(binding, cx);
            }
            self.context.notify(cx);
            w.prevent_default();
            cx.stop_propagation();
            return;
        }
        let Some(step) = number::step_from_key(
            &e.keystroke,
            number::NumberKeyOptions {
                orientation: o.orientation,
                dir: if o.rtl {
                    number::NumberDirection::Rtl
                } else {
                    number::NumberDirection::Ltr
                },
                ..Default::default()
            },
            false,
        ) else {
            return;
        };
        w.prevent_default();
        if o.read_only {
            return;
        }
        let start = self.get_value();
        let Some(&v) = start.as_ref().get(i) else {
            return;
        };
        let (lo, hi) = o.bounds(start.as_ref(), i);
        let target = match step {
            number::NumberMove::Min => lo,
            number::NumberMove::Max => hi,
            _ => number::step_by(
                v,
                step,
                number::NumberRange {
                    large_step: o.large_step,
                    ..o.range().into()
                },
                true,
            ),
        };
        let event = Some(InputEvent::Key(e.clone()));
        self.keys
            .borrow_mut()
            .get_or_insert(Edit {
                start,
                index: Some(i),
                reason: Reason::StepKey,
                event: None,
            })
            .event = event.clone();
        self.adjust(i, target, Reason::StepKey, event, cx);
    }
    fn commit_keys(&self, cx: &mut App) {
        if let Some(edit) = self.keys.take() {
            self.commit(edit, cx);
        }
    }
    fn begin(&self, at: Point<Pixels>, event: InputEvent, w: &mut Window, cx: &mut App) -> bool {
        let o = self.context.options();
        if o.locked() || self.gesture.borrow().is_some() {
            return false;
        }
        let parts = self.context.parts();
        let Some(mut rect) = parts
            .first("track")
            .or_else(|| parts.first("control"))
            .and_then(|h| h.bounds())
        else {
            return false;
        };
        let start = self.get_value();
        let vs = start.as_ref();
        if vs.is_empty() {
            return false;
        }
        let thumb = parts
            .all("thumb")
            .into_iter()
            .filter(|h| h.bounds().is_some_and(|b| b.contains(&at)))
            // Ties follow paint order, except for the most recently moved thumb.
            .max_by_key(|h| self.last.get().is_some_and(|i| h.key().parse() == Ok(i)));
        let pressed = thumb
            .as_ref()
            .and_then(|h| h.key().parse::<usize>().ok())
            .filter(|&i| i < vs.len());
        if o.thumb_alignment == ThumbAlignment::Edge
            && let Some(b) = thumb
                .or_else(|| parts.first("thumb"))
                .and_then(|h| h.bounds())
        {
            if o.orientation == NumberOrientation::Vertical {
                rect.origin.y += b.size.height / 2.;
                rect.size.height -= b.size.height;
            } else {
                rect.origin.x += b.size.width / 2.;
                rect.size.width -= b.size.width;
            }
        }
        let target = value_at(&o, rect, at);
        let i = pressed.unwrap_or_else(|| {
            (0..vs.len())
                .min_by(|&a, &b| (vs[a] - target).abs().total_cmp(&(vs[b] - target).abs()))
                .unwrap_or(0)
        });
        let first = vs.iter().position(|v| *v == vs[i]).unwrap_or(i);
        let last = vs.iter().rposition(|v| *v == vs[i]).unwrap_or(i);
        let index = if first == last {
            Some(i)
        } else if pressed.is_some() || target == vs[i] {
            None
        } else if target < vs[i] {
            Some(first)
        } else {
            Some(last)
        };
        let offset = if pressed.is_some() {
            target - vs[i]
        } else {
            0.
        };
        if pressed.is_none()
            && let Some(i) = index
        {
            self.adjust(i, target, Reason::TrackPress, Some(event.clone()), cx);
        }
        self.gesture.replace(Some(Gesture {
            edit: Edit {
                start,
                index,
                reason: Reason::TrackPress,
                event: Some(event),
            },
            release: None,
            track: rect,
            offset,
            stack: (first, last),
        }));
        self.focus(index.or(Some(first)), w, cx);
        self.context.notify(cx);
        true
    }
    fn motion(&self, e: gpui::MouseMoveEvent, w: &mut Window, cx: &mut App) {
        let (i, target, event) = {
            let mut drag = self.gesture.borrow_mut();
            let Some(g) = drag.as_mut() else { return };
            let target = value_at(&self.context.options(), g.track, e.position) - g.offset;
            let i = if let Some(i) = g.edit.index {
                i
            } else {
                let v = self.get_value();
                let Some(&v) = v.as_ref().get(g.stack.0) else {
                    return;
                };
                if target == v {
                    return;
                }
                let i = if target < v { g.stack.0 } else { g.stack.1 };
                g.edit.index = Some(i);
                self.focus(Some(i), w, cx);
                i
            };
            let event = match g.edit.event.clone() {
                Some(InputEvent::TouchDrag(mut t)) => {
                    t.position = e.position;
                    t.phase = gpui::TouchPhase::Moved;
                    InputEvent::TouchDrag(t)
                }
                _ => InputEvent::MouseMove(e),
            };
            (i, target, event)
        };
        if self.adjust(i, target, Reason::Drag, Some(event.clone()), cx)
            && let Some(g) = self.gesture.borrow_mut().as_mut()
        {
            g.edit.reason = Reason::Drag;
            g.edit.event = Some(event);
        }
    }
}
fn value_at(o: &SliderOptions, b: Bounds<Pixels>, at: Point<Pixels>) -> f64 {
    let ratio = |distance: Pixels, length: Pixels| {
        f64::from(f32::from(distance)) / f64::from(f32::from(length))
    };
    let f = if o.orientation == NumberOrientation::Vertical {
        ratio(b.bottom() - at.y, b.size.height)
    } else if o.rtl {
        ratio(b.right() - at.x, b.size.width)
    } else {
        ratio(at.x - b.left(), b.size.width)
    };
    let f = if f.is_finite() { f.clamp(0., 1.) } else { 0. };
    o.min + f * (o.max - o.min)
}
