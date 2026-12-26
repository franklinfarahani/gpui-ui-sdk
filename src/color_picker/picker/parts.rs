//! Color picker options, controller and independent native part bindings.
use super::*;
use std::cell::RefCell;

/// What initiated a color change.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ColorPickerValueChangeReason {
    /// Initial pointer press.
    #[doc(alias = "track-press")]
    TrackPress,
    /// Pointer movement while pressed.
    #[doc(alias = "drag")]
    Drag,
    /// Keyboard step.
    #[doc(alias = "step-key")]
    StepKey,
    /// Accepted field text.
    #[doc(alias = "input-commit")]
    InputCommit,
    /// Swatch activation.
    #[doc(alias = "item-press")]
    ItemPress,
    /// Successful color sampling.
    #[doc(alias = "eye-dropper-pick")]
    EyeDropperPick,
    /// Form reset.
    #[doc(alias = "reset")]
    Reset,
    /// Restoring a saved form.
    #[doc(alias = "restore")]
    Restore,
    /// A controller write.
    #[default]
    #[doc(alias = "imperative")]
    Imperative,
}
/// Optional reason and native event for a controller change.
pub type ColorPickerChangeOptions = ChangeOptions<ColorPickerValueChangeReason>;
/// Provenance and final color of an interaction.
#[derive(Debug, Clone)]
pub struct ColorPickerValueCommitDetails {
    /// The selected color.
    pub color: Color,
    /// What caused the change.
    pub reason: ColorPickerValueChangeReason,
    /// Event, when a native input initiated the change.
    pub event: Option<InputEvent>,
    /// Input modality.
    pub source: ChangeSource,
}
impl ColorPickerValueCommitDetails {
    pub(super) fn new(color: Color, options: &ColorPickerChangeOptions) -> Self {
        Self {
            color,
            reason: options.reason.unwrap_or_default(),
            event: options.event.clone(),
            source: options
                .event
                .as_ref()
                .map_or(ChangeSource::Programmatic, InputEvent::source),
        }
    }
}
/// A proposal that can be canceled before the picker updates.
#[derive(Debug, Clone)]
pub struct ColorPickerValueChangeDetails {
    details: ColorPickerValueCommitDetails,
    canceled: bool,
}
impl std::ops::Deref for ColorPickerValueChangeDetails {
    type Target = ColorPickerValueCommitDetails;
    fn deref(&self) -> &Self::Target {
        &self.details
    }
}
impl ColorPickerValueChangeDetails {
    pub(super) fn new(color: Color, options: &ColorPickerChangeOptions) -> Self {
        Self {
            details: ColorPickerValueCommitDetails::new(color, options),
            canceled: false,
        }
    }
    /// Refuse the proposal.
    pub fn cancel(&mut self) {
        self.canceled = true;
    }
    /// Whether the proposal was refused.
    #[must_use]
    pub fn canceled(&self) -> bool {
        self.canceled
    }
}
type ChangeListener = Rc<dyn Fn(&str, &mut ColorPickerValueChangeDetails)>;
type CommitListener = Rc<dyn Fn(&str, &ColorPickerValueCommitDetails)>;

/// Options accepted by the picker root.
#[derive(Default, Clone)]
pub struct ColorPickerOptions {
    /// Controlled CSS color.
    pub value: Option<SharedString>,
    /// Initial CSS color. Defaults to black.
    #[doc(alias = "defaultValue")]
    pub default_value: Option<SharedString>,
    /// Receive each cancelable proposal.
    #[doc(alias = "onValueChange")]
    pub on_value_change: Option<ChangeListener>,
    /// Receive a single commit after a changed interaction.
    #[doc(alias = "onValueCommit")]
    pub on_value_commit: Option<CommitListener>,
    /// Editable coordinates.
    pub space: ColorPickerSpace,
    /// CSS output notation.
    pub format: Option<ColorFormat>,
    /// Omitted for sRGB, Some(None) for unlimited.
    pub gamut: Option<Option<ColorGamut>>,
    /// Disable interaction and submission.
    pub disabled: bool,
    /// Preserve focus and submission while blocking edits.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// Required state. A color always exists.
    pub required: bool,
    /// Submitted name.
    pub name: Option<SharedString>,
    /// Associated form.
    pub form: Option<SharedString>,
    /// External access to the mounted root.
    pub controller: Option<ColorPickerController>,
    /// Enable primitive diagnostics.
    pub debug: bool,
}
impl std::fmt::Debug for ColorPickerOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ColorPickerOptions")
            .field("space", &self.space)
            .field("value", &self.value)
            .finish_non_exhaustive()
    }
}
/// A weak reference to the active picker.
#[derive(Clone, Debug, Default)]
pub struct ColorPickerController(Rc<RefCell<Option<WeakEntity<ColorPicker>>>>);
/// Mounted controller API.
pub type ColorPickerApi = ColorPickerController;
/// Create a controller to pass to a root.
#[must_use]
#[doc(alias = "createColorPickerController")]
pub fn create_color_picker_controller() -> ColorPickerController {
    ColorPickerController::default()
}
impl ColorPickerController {
    fn owner(&self) -> Option<Entity<ColorPicker>> {
        self.0.borrow().as_ref()?.upgrade()
    }
    /// Read the current CSS value.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self, cx: &App) -> Option<String> {
        Some(self.owner()?.read(cx).value())
    }
    /// Propose a CSS color, returning false when invalid or canceled.
    #[doc(alias = "setValue")]
    pub fn set_value(&self, value: &str, options: ColorPickerChangeOptions, cx: &mut App) -> bool {
        self.owner().is_some_and(|owner| {
            owner.update(cx, |this, cx| {
                this.interaction = options;
                this.set_value(value, cx)
            })
        })
    }
    /// Focus the area or the first slider.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if let Some(owner) = self.owner() {
            owner.update(cx, |root, cx| root.focus_first(window, cx));
        }
    }
}
/// The core option and slot schema.
#[derive(Debug)]
pub struct ColorPickerPrimitive;
impl ColorPickerPrimitive {
    /// Option kinds used by the adapter.
    #[must_use]
    pub fn options() -> PropSchema {
        use PropKind::*;
        PropSchema::default()
            .with("value", String)
            .with("defaultValue", String)
            .with("onValueChange", Callback)
            .with("onValueCommit", Callback)
            .with("space", String)
            .with("format", String)
            .with("gamut", Value)
            .with("disabled", Boolean)
            .with("readOnly", Boolean)
            .with("required", Boolean)
            .with("name", String)
            .with("form", String)
            .with("controller", Value)
            .with("debug", Boolean)
    }
    /// Available native parts. Forms register the picker directly.
    #[must_use]
    pub const fn slots() -> [&'static str; 11] {
        [
            "area",
            "area-canvas",
            "area-thumb",
            "slider",
            "slider-thumb",
            "input",
            "channel-input",
            "swatch",
            "swatches",
            "swatch-item",
            "eye-dropper",
        ]
    }
}

/// The axes of a two-dimensional picker.
#[derive(Debug, Clone, Copy, Default)]
pub struct ColorPickerAreaProps {
    /// Horizontal channel.
    pub x: Option<ColorChannel>,
    /// Upward channel.
    pub y: Option<ColorChannel>,
}
/// Area canvas axes.
pub type ColorPickerAreaCanvasProps = ColorPickerAreaProps;
/// Area thumb axes.
pub type ColorPickerAreaThumbProps = ColorPickerAreaProps;
/// Slider channel and axis.
#[derive(Debug, Clone, Copy, Default)]
pub struct ColorPickerSliderProps {
    /// The edited coordinate.
    pub channel: Option<ColorChannel>,
    /// Defaults to horizontal.
    pub orientation: Option<Orientation>,
}
/// Slider thumb coordinates.
pub type ColorPickerSliderThumbProps = ColorPickerSliderProps;
/// Channel edited as text.
#[derive(Debug, Clone, Copy, Default)]
pub struct ColorPickerChannelInputProps {
    /// Defaults to the primary slider channel.
    pub channel: Option<ColorChannel>,
}
/// A CSS color in a preset list.
#[derive(Debug, Clone)]
pub struct ColorPickerSwatchItemProps {
    /// Proposed CSS color.
    pub value: SharedString,
}
/// The selected and disabled flags for a preset.
#[derive(Debug, Clone, Copy)]
pub struct ColorPickerSwatchItemState {
    /// Visually matches the current color.
    pub selected: bool,
    /// Cannot change the picker.
    pub disabled: bool,
}
/// Render state of the root and its parts.
#[derive(Debug, Clone)]
pub struct ColorPickerState {
    /// Serialized CSS color.
    pub value: String,
    /// Editable color before gamut mapping.
    pub color: Color,
    /// Coordinate system.
    pub space: ColorPickerSpace,
    /// Unavailable.
    pub disabled: bool,
    /// Focusable but cannot change.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// Marked required.
    pub required: bool,
    /// The editable color is outside the configured gamut.
    #[doc(alias = "outOfGamut")]
    pub out_of_gamut: bool,
}
/// Area render state.
pub type ColorPickerAreaState = ColorPickerState;
/// Area thumb render state.
pub type ColorPickerAreaThumbState = ColorPickerState;
/// CSS input render state.
pub type ColorPickerInputState = ColorPickerState;
/// Channel input render state.
pub type ColorPickerChannelInputState = ColorPickerState;
/// Swatch render state.
pub type ColorPickerSwatchState = ColorPickerState;
/// Swatches render state.
pub type ColorPickerSwatchesState = ColorPickerState;
/// Eye dropper render state.
pub type ColorPickerEyeDropperState = ColorPickerState;
/// Per-slider state including coordinates in user units.
#[derive(Debug, Clone)]
pub struct ColorPickerSliderState {
    /// CSS color.
    pub value: String,
    /// Editable color.
    pub color: Color,
    /// Coordinate system.
    pub space: ColorPickerSpace,
    /// Unavailable.
    pub disabled: bool,
    /// Focusable but cannot change.
    #[doc(alias = "readOnly")]
    pub read_only: bool,
    /// Marked required.
    pub required: bool,
    /// Outside the requested gamut.
    #[doc(alias = "outOfGamut")]
    pub out_of_gamut: bool,
    /// Edited coordinate.
    pub channel: ColorChannel,
    /// Current value in degrees, percentages or RGB bytes.
    #[doc(alias = "channelValue")]
    pub channel_value: f64,
    /// Axis of travel.
    pub orientation: Orientation,
}
/// Slider thumb render state.
pub type ColorPickerSliderThumbState = ColorPickerSliderState;

impl ColorPicker {
    /// Create the native owner of independently styled parts.
    pub fn from_options(options: ColorPickerOptions, cx: &mut Context<Self>) -> Self {
        let mut root = Self::with_defaults(cx);
        root.space = options.space;
        root.initial = Self::fit(
            options
                .default_value
                .as_deref()
                .and_then(parse_color)
                .unwrap_or(root.initial),
            options.space,
        );
        root.color = root.initial;
        root.format = options.format;
        root.gamut = options.gamut.unwrap_or(Some(ColorGamut::Srgb));
        root.read_only = options.read_only;
        root.disabled = options.disabled;
        if let Some(controller) = &options.controller {
            controller.0.replace(Some(cx.weak_entity()));
        }
        root.set_controlled_value(options.value.as_deref(), cx);
        root.options = options;
        root
    }
    /// Apply the owner's latest options without recreating native focus handles.
    pub fn configure(&mut self, options: ColorPickerOptions, cx: &mut Context<Self>) {
        if let Some(old) = &self.options.controller
            && old.0.borrow().as_ref() == Some(&cx.weak_entity())
        {
            old.0.take();
        }
        if let Some(controller) = &options.controller {
            controller.0.replace(Some(cx.weak_entity()));
        }
        self.set_space(options.space, cx);
        let gamut = options.gamut.unwrap_or(Some(ColorGamut::Srgb));
        if self.format != options.format || self.gamut != gamut {
            self.set_output(options.format, gamut, cx);
        }
        self.set_controlled_value(options.value.as_deref(), cx);
        if self.disabled != options.disabled {
            self.set_disabled(options.disabled, cx);
        }
        if self.read_only != options.read_only {
            self.set_read_only(options.read_only, cx);
        }
        self.options = options;
    }

    /// State for app-supplied content and styling.
    #[must_use]
    pub fn state(&self) -> ColorPickerState {
        ColorPickerState {
            value: self.value(),
            color: self.color,
            space: self.space,
            disabled: self.is_disabled(),
            read_only: self.read_only,
            required: self.options.required,
            out_of_gamut: self.gamut.is_some_and(|g| !is_in_gamut(self.color, g)),
        }
    }
    pub(super) fn reason(
        &mut self,
        reason: ColorPickerValueChangeReason,
        event: Option<InputEvent>,
    ) {
        self.interaction = ColorPickerChangeOptions {
            reason: Some(reason),
            event,
        };
    }
    fn swatch_state(&self, color: Option<Color>) -> ColorPickerSwatchItemState {
        let shown = self.preview_color();
        let selected = color.is_some_and(|color| {
            let color = self.shown(Self::fit(color, self.space));
            color_distance(shown, color) < 0.002 && (shown.alpha - color.alpha).abs() < 0.005
        });
        ColorPickerSwatchItemState {
            selected,
            disabled: self.locked(),
        }
    }
    pub(super) fn swatch_item(
        &self,
        index: usize,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let color = self.swatches[index];
        let selected = self.swatch_state(color).selected;
        let stop = self
            .swatch_stop
            .or_else(|| {
                self.swatches
                    .iter()
                    .position(|color| self.swatch_state(*color).selected)
            })
            .unwrap_or(0);
        let focus = &self.swatch_focus[index];
        div()
            .id(ElementId::from(("color-swatch", index)))
            .debug_selector(move || format!("color-swatch-{index}"))
            .when(!self.locked(), |e| {
                e.track_focus(&focus.clone().tab_stop(stop == index))
            })
            .role(Role::ListBoxOption)
            .aria_label(color.map_or_else(|| "Invalid color".into(), describe_color))
            .aria_selected(selected)
            .on_key_down(
                cx.listener(move |this, event, window, cx| {
                    this.swatch_key(index, event, window, cx)
                }),
            )
            .when(!self.locked(), |e| {
                e.on_click(
                    cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                        if !matches!(event,gpui::ClickEvent::Keyboard(click) if click.button == gpui::KeyboardButton::Enter) {
                            this.choose_swatch(index, InputEvent::Click(event.clone()),window,cx);
                        }
                    }),
                )
            })
    }
}

/// Two-dimensional pointer and keyboard surface.
#[derive(Debug)]
pub struct ColorPickerArea;
impl ColorPickerArea {
    /// Attach the area to the native picker. Give the returned element a size.
    pub fn bind(
        root: &Entity<ColorPicker>,
        props: ColorPickerAreaProps,
        window: &mut Window,
        cx: &mut App,
    ) -> gpui::Stateful<gpui::Div> {
        root.update(cx, |this, cx| {
            this.prepare(window, cx);
            let [x, y, _] = this.space.axes();
            this.area_axes = Some([props.x.unwrap_or(x), props.y.unwrap_or(y)]);
            this.surface(Surface::Area, this.focus[0].clone(), window, cx)
        })
    }
}
/// Optional color plane, independent of the pointer surface.
#[derive(Debug)]
pub struct ColorPickerAreaCanvas;
impl ColorPickerAreaCanvas {
    /// Paint the requested pair of coordinates inside the app's bounds.
    pub fn bind(
        root: &Entity<ColorPicker>,
        props: ColorPickerAreaCanvasProps,
        cx: &App,
    ) -> impl IntoElement + Styled + use<> {
        let root = root.read(cx);
        let [x, y] = root.axes();
        let axes = [
            root.channel(props.x.unwrap_or(x.name)),
            root.channel(props.y.unwrap_or(y.name)),
        ];
        let color = root.color;
        let rtl = root.rtl;
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| paint_area(window, bounds, color, axes, rtl),
        )
    }
}
/// The area thumb. Its position is expressed as fractions of the area.
#[derive(Debug)]
pub struct ColorPickerAreaThumb;
impl ColorPickerAreaThumb {
    /// Position the app's thumb at the edited coordinates.
    #[must_use]
    pub fn bind(
        root: &Entity<ColorPicker>,
        props: ColorPickerAreaThumbProps,
        cx: &App,
    ) -> gpui::Div {
        let root = root.read(cx);
        let [x, y] = root.axes();
        let x = root.channel(props.x.unwrap_or(x.name));
        let y = root.channel(props.y.unwrap_or(y.name));
        let fraction = (x.read(root.color) / x.max).clamp(0., 1.) as f32;
        div()
            .absolute()
            .left(gpui::relative(if root.rtl {
                1. - fraction
            } else {
                fraction
            }))
            .top(gpui::relative(
                (1. - y.read(root.color) / y.max).clamp(0., 1.) as f32,
            ))
    }
}
/// Single channel track.
#[derive(Debug)]
pub struct ColorPickerSlider;
impl ColorPickerSlider {
    /// The current channel in display units.
    #[must_use]
    pub fn state(
        root: &Entity<ColorPicker>,
        props: ColorPickerSliderProps,
        cx: &App,
    ) -> ColorPickerSliderState {
        let root = root.read(cx);
        let state = root.state();
        let channel = root.channel(props.channel.unwrap_or(root.space.axes()[2]));
        ColorPickerSliderState {
            color: state.color,
            value: state.value,
            space: state.space,
            disabled: state.disabled,
            read_only: state.read_only,
            required: state.required,
            out_of_gamut: state.out_of_gamut,
            channel: channel.name,
            channel_value: channel.read(state.color),
            orientation: props.orientation.unwrap_or(Orientation::Horizontal),
        }
    }
    /// Bind a slider with native keyboard, pointer and accessibility actions.
    pub fn bind(
        root: &Entity<ColorPicker>,
        props: ColorPickerSliderProps,
        window: &mut Window,
        cx: &mut App,
    ) -> gpui::Stateful<gpui::Div> {
        let state = Self::state(root, props, cx);
        root.update(cx, |this, cx| {
            this.prepare(window, cx);
            let alpha = state.channel == Alpha;
            let i = usize::from(alpha);
            let surface = if alpha {
                Surface::AlphaTrack
            } else {
                Surface::Primary(state.channel)
            };
            this.track_orientations[i] = state.orientation;
            let channel = this.channel(state.channel);
            let rtl = this.rtl;
            this.surface(surface, this.focus[i + 1].clone(), window, cx)
                .child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, (), window, _| {
                            paint_track(
                                window,
                                bounds,
                                state.color,
                                channel,
                                rtl,
                                state.orientation == Orientation::Vertical,
                            )
                        },
                    )
                    .absolute()
                    .size_full(),
                )
        })
    }
}
/// A slider's position, with content and size supplied by the app.
#[derive(Debug)]
pub struct ColorPickerSliderThumb;
impl ColorPickerSliderThumb {
    /// Place the thumb on the selected axis.
    #[must_use]
    pub fn bind(
        root: &Entity<ColorPicker>,
        props: ColorPickerSliderThumbProps,
        cx: &App,
    ) -> gpui::Div {
        let state = ColorPickerSlider::state(root, props, cx);
        let root = root.read(cx);
        let ratio = (state.channel_value / root.channel(state.channel).max).clamp(0., 1.) as f32;
        match state.orientation {
            Orientation::Vertical => div().absolute().top(gpui::relative(1. - ratio)),
            Orientation::Horizontal => {
                div()
                    .absolute()
                    .left(gpui::relative(if root.rtl { 1. - ratio } else { ratio }))
            }
        }
    }
}
/// Editable CSS text.
#[derive(Debug)]
pub struct ColorPickerInput;
impl ColorPickerInput {
    /// Bind the text draft and commit it on Enter or blur.
    pub fn bind(
        root: &Entity<ColorPicker>,
        window: &mut Window,
        cx: &mut App,
    ) -> gpui::Stateful<gpui::Div> {
        root.update(cx, |this, cx| {
            this.prepare(window, cx);
            this.field(Field::Css, 0, window, cx)
        })
    }
}
/// An editable coordinate.
#[derive(Debug)]
pub struct ColorPickerChannelInput;
impl ColorPickerChannelInput {
    /// Edit one coordinate in its display units.
    pub fn bind(
        root: &Entity<ColorPicker>,
        props: ColorPickerChannelInputProps,
        window: &mut Window,
        cx: &mut App,
    ) -> gpui::Stateful<gpui::Div> {
        root.update(cx, |this, cx| {
            this.prepare(window, cx);
            let axes = this.space.axes();
            let name = this.channel(props.channel.unwrap_or(axes[2])).name;
            let index = axes.iter().position(|v| *v == name).unwrap_or(3);
            this.field(Field::Channel(name), index + 1, window, cx)
        })
    }
}
/// The current color's accessible preview.
#[derive(Debug)]
pub struct ColorPickerSwatch;
impl ColorPickerSwatch {
    /// Give the app's preview a native accessible name.
    #[must_use]
    pub fn bind(root: &Entity<ColorPicker>, cx: &App) -> gpui::Stateful<gpui::Div> {
        div()
            .id("color-preview")
            .role(Role::Image)
            .aria_label(describe_color(root.read(cx).preview_color()))
    }
}
/// Preset color list.
#[derive(Debug)]
pub struct ColorPickerSwatches;
impl ColorPickerSwatches {
    /// Register the presets in traversal order.
    pub fn bind(
        root: &Entity<ColorPicker>,
        items: &[ColorPickerSwatchItemProps],
        cx: &mut App,
    ) -> gpui::Stateful<gpui::Div> {
        let colors: Vec<_> = items.iter().map(|item| parse_color(&item.value)).collect();
        root.update(cx, |this, cx| {
            if colors != this.swatches {
                this.replace_swatches(colors, cx)
            }
        });
        div()
            .id("color-swatches")
            .role(Role::ListBox)
            .aria_label("Color swatches")
            .aria_orientation(Orientation::Horizontal)
    }
}
/// A single preset, registered in the swatches list.
#[derive(Debug)]
pub struct ColorPickerSwatchItem;
impl ColorPickerSwatchItem {
    /// Bind a registered preset by its position.
    pub fn bind(
        root: &Entity<ColorPicker>,
        index: usize,
        cx: &mut App,
    ) -> Option<gpui::Stateful<gpui::Div>> {
        root.update(cx, |this, cx| {
            this.swatches
                .get(index)
                .map(|_| this.swatch_item(index, cx))
        })
    }
    /// Resolve visual equality and lock state for an app-supplied swatch.
    #[must_use]
    pub fn state(
        root: &Entity<ColorPicker>,
        props: &ColorPickerSwatchItemProps,
        cx: &App,
    ) -> ColorPickerSwatchItemState {
        root.read(cx).swatch_state(parse_color(&props.value))
    }
}
/// A native sampling action when a provider is available.
#[derive(Debug)]
pub struct ColorPickerEyeDropper;
impl ColorPickerEyeDropper {
    /// Return a button if screen sampling is available.
    pub fn bind(root: &Entity<ColorPicker>, cx: &mut App) -> Option<gpui::Stateful<gpui::Div>> {
        root.update(cx, |this, cx| {
            this.eyedropper.as_ref()?;
            Some(
                div()
                    .id("pick-screen-color")
                    .role(Role::Button)
                    .aria_label("Pick screen color")
                    .when(!this.locked() && this.sampling.is_none(), |button| {
                        button
                            .track_focus(&this.button_focus[2])
                            .on_click(cx.listener(|this, event: &gpui::ClickEvent, _, cx| {
                                this.pick_screen_color(Some(InputEvent::Click(event.clone())), cx);
                            }))
                    }),
            )
        })
    }
}
