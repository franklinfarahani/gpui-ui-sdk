use gpui::prelude::FluentBuilder;
use std::{cell::Cell, pin::Pin, rc::Rc};

use gpui::{
    App, Bounds, ClipboardItem, Context, ElementId, EventEmitter, FocusHandle, Focusable, Hsla,
    InteractiveElement, IntoElement, KeyDownEvent, KeyUpEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point, Render, StatefulInteractiveElement,
    Styled, Subscription, Window,
    accesskit::{Action, ActionData, Orientation, Role},
    canvas, checkerboard, div, fill, linear_color_stop, linear_gradient, point, px, rgb, rgba,
    size,
};

use serde_json::{Value, json};

use crate::{
    agent::{Control, State},
    forms::{FormControl, FormValue, Violation},
};

use crate::color::{
    Color, ColorFormat, ColorFormatOptions, ColorGamut, ColorSpace, color_distance, convert_color,
    format_color, is_in_gamut, parse_color, to_gamut,
};

/// Color space used by the picker's editing controls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColorPickerSpace {
    /// Hue, saturation and brightness.
    #[default]
    Hsv,
    /// Hue, saturation and lightness.
    Hsl,
    /// Red, green and blue.
    Srgb,
    /// Oklab lightness, chroma and hue.
    Oklch,
}

impl From<ColorPickerSpace> for ColorSpace {
    fn from(space: ColorPickerSpace) -> Self {
        match space {
            ColorPickerSpace::Hsv => Self::Hsv,
            ColorPickerSpace::Hsl => Self::Hsl,
            ColorPickerSpace::Srgb => Self::Srgb,
            ColorPickerSpace::Oklch => Self::Oklch,
        }
    }
}

/// An editable color coordinate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorChannel {
    /// Hue angle in degrees.
    Hue,
    /// Saturation percentage.
    Saturation,
    /// HSV brightness percentage.
    Brightness,
    /// HSL or OKLCH lightness percentage.
    Lightness,
    /// OKLCH chroma from zero to 0.4.
    Chroma,
    /// Red from zero to 255.
    Red,
    /// Green from zero to 255.
    Green,
    /// Blue from zero to 255.
    Blue,
    /// Opacity percentage.
    Alpha,
}

use ColorChannel::*;

impl ColorPickerSpace {
    fn axes(self) -> [ColorChannel; 3] {
        match self {
            Self::Hsv => [Saturation, Brightness, Hue],
            Self::Hsl => [Saturation, Lightness, Hue],
            Self::Srgb => [Red, Green, Blue],
            Self::Oklch => [Chroma, Lightness, Hue],
        }
    }
}

#[derive(Clone, Copy)]
struct Channel {
    name: ColorChannel,
    index: usize,
    label: &'static str,
    max: f64,
    step: f64,
    scale: f64,
    unit: &'static str,
}

impl Channel {
    fn get(space: ColorPickerSpace, name: ColorChannel) -> Option<Self> {
        let index = match (space, name) {
            (_, Alpha) => 3,
            (ColorPickerSpace::Oklch, Lightness) => 0,
            (ColorPickerSpace::Oklch, Chroma) => 1,
            (ColorPickerSpace::Oklch, Hue) => 2,
            (ColorPickerSpace::Srgb, Red) => 0,
            (ColorPickerSpace::Srgb, Green) => 1,
            (ColorPickerSpace::Srgb, Blue) => 2,
            (ColorPickerSpace::Hsv | ColorPickerSpace::Hsl, Hue) => 0,
            (ColorPickerSpace::Hsv | ColorPickerSpace::Hsl, Saturation) => 1,
            (ColorPickerSpace::Hsv, Brightness) | (ColorPickerSpace::Hsl, Lightness) => 2,
            _ => return None,
        };
        let (label, max, step, scale, unit) = match name {
            Hue => ("Hue", 360.0, 1.0, 1.0, "°"),
            Saturation => ("Saturation", 100.0, 1.0, 1.0, "%"),
            Brightness => ("Brightness", 100.0, 1.0, 1.0, "%"),
            Lightness if space == ColorPickerSpace::Oklch => ("Lightness", 100.0, 0.1, 100.0, "%"),
            Lightness => ("Lightness", 100.0, 1.0, 1.0, "%"),
            Chroma => ("Chroma", 0.4, 0.001, 1.0, ""),
            Red => ("Red", 255.0, 1.0, 255.0, ""),
            Green => ("Green", 255.0, 1.0, 255.0, ""),
            Blue => ("Blue", 255.0, 1.0, 255.0, ""),
            Alpha => ("Alpha", 100.0, 1.0, 100.0, "%"),
        };
        Some(Self {
            name,
            index,
            label,
            max,
            step,
            scale,
            unit,
        })
    }

    fn read(self, color: Color) -> f64 {
        let coord = if self.index == 3 {
            color.alpha
        } else {
            color.coords[self.index].unwrap_or_default()
        };
        let value = coord * self.scale;
        (value * 10_000.0).round() / 10_000.0
    }

    fn write(self, mut color: Color, value: f64) -> Color {
        if value.is_finite() {
            let coord = value.clamp(0.0, self.max) / self.scale;
            if self.index == 3 {
                color.alpha = coord;
            } else {
                color.coords[self.index] = Some(coord);
            }
        }
        color
    }

    fn accessible_text(self, color: Color) -> String {
        let text = self.text(color);
        match text.strip_suffix('°') {
            Some(degrees) => format!("{degrees} degrees"),
            None => text,
        }
    }

    fn text(self, color: Color) -> String {
        let precision = match self.name {
            Chroma => 3,
            Lightness if self.scale == 100.0 => 1,
            _ => 0,
        };
        let value = format!("{:.precision$}", self.read(color));
        let value = if precision == 0 {
            value.as_str()
        } else {
            value.trim_end_matches('0').trim_end_matches('.')
        };
        format!("{value}{}", self.unit)
    }
}

/// The edited color and its serialized output.
#[derive(Clone, Debug, PartialEq)]
pub struct ColorChanged {
    /// The editable color in the picker's space.
    pub color: Color,
    /// The output CSS text, using the picker's gamut and format.
    pub value: String,
}

/// The final CSS value after a user finishes an interaction.
#[derive(Clone, Debug, PartialEq)]
pub struct ColorCommitted(pub ColorChanged);

type ChangeFilter = Box<dyn Fn(&ColorChanged) -> bool>;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Surface {
    Area,
    Primary(ColorChannel),
    AlphaTrack,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Field {
    Css,
    Channel(ColorChannel),
}

#[derive(Debug)]
struct Draft {
    field: Field,
    text: String,
    caret: usize,
    anchor: usize,
}

impl Draft {
    fn replace(&mut self, text: &str) {
        let start = self.anchor.min(self.caret);
        let end = self.anchor.max(self.caret);
        self.text.replace_range(start..end, text);
        self.caret = start + text.len();
        self.anchor = self.caret;
    }

    fn left(&self) -> usize {
        self.text[..self.caret]
            .char_indices()
            .next_back()
            .map_or(0, |(i, _)| i)
    }

    fn right(&self) -> usize {
        self.text[self.caret..]
            .chars()
            .next()
            .map_or(self.caret, |ch| self.caret + ch.len_utf8())
    }
}

type EyeDropper = Box<dyn Fn() -> Pin<Box<dyn Future<Output = Option<Color>>>>>;

/// A focusable, inline color editor with pointer, keyboard and clipboard controls.
pub struct ColorPicker {
    initial: Color,
    eyedropper: Option<EyeDropper>,
    sampling: Option<gpui::Task<()>>,
    color: Color,
    controlled_value: Option<String>,
    proposed_color: Option<Color>,
    interaction_change: Option<ColorChanged>,
    accept_change: Option<ChangeFilter>,
    space: ColorPickerSpace,
    format: Option<ColorFormat>,
    gamut: Option<ColorGamut>,
    rtl: bool,
    track_orientations: [Orientation; 2],
    disabled: bool,
    field_disabled: bool,
    read_only: bool,
    swatches: Vec<Option<Color>>,
    swatch_focus: Vec<FocusHandle>,
    swatch_stop: Option<usize>,
    focus: [FocusHandle; 3],
    button_focus: [FocusHandle; 3],
    fields: [FocusHandle; 5],
    blur_subscriptions: Vec<Subscription>,
    draft: Option<Draft>,
    pressed: Option<Surface>,
    interaction_start: Option<String>,
    area_axes: Option<[ColorChannel; 2]>,
    slider: Option<ColorChannel>,
}

impl std::fmt::Debug for ColorPicker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ColorPicker")
            .field("initial", &self.initial)
            .field("sampling", &self.sampling)
            .field("color", &self.color)
            .field("controlled_value", &self.controlled_value)
            .field("proposed_color", &self.proposed_color)
            .field("interaction_change", &self.interaction_change)
            .field("space", &self.space)
            .field("format", &self.format)
            .field("gamut", &self.gamut)
            .field("rtl", &self.rtl)
            .field("track_orientations", &self.track_orientations)
            .field("disabled", &self.disabled)
            .field("field_disabled", &self.field_disabled)
            .field("read_only", &self.read_only)
            .field("swatches", &self.swatches)
            .field("swatch_focus", &self.swatch_focus)
            .field("swatch_stop", &self.swatch_stop)
            .field("focus", &self.focus)
            .field("button_focus", &self.button_focus)
            .field("fields", &self.fields)
            .field("blur_subscriptions", &self.blur_subscriptions)
            .field("draft", &self.draft)
            .field("pressed", &self.pressed)
            .field("interaction_start", &self.interaction_start)
            .field("area_axes", &self.area_axes)
            .field("slider", &self.slider)
            .finish_non_exhaustive()
    }
}

impl ColorPicker {
    /// Initializes a black HSV picker that serializes to hex.
    pub fn with_defaults(cx: &mut Context<Self>) -> Self {
        Self::new(
            Color {
                space: ColorSpace::Srgb,
                coords: [Some(0.0); 3],
                alpha: 1.0,
            },
            ColorPickerSpace::Hsv,
            cx,
        )
    }

    /// Initializes the picker with a color and chooses its editing space.
    pub fn new(color: impl Into<Color>, space: ColorPickerSpace, cx: &mut Context<Self>) -> Self {
        let color = Self::fit(color.into(), space);
        Self {
            initial: color,
            eyedropper: None,
            sampling: None,
            color,
            controlled_value: None,
            proposed_color: None,
            interaction_change: None,
            accept_change: None,
            space,
            format: None,
            gamut: Some(ColorGamut::Srgb),
            rtl: false,
            track_orientations: [Orientation::Horizontal; 2],
            disabled: false,
            field_disabled: false,
            read_only: false,
            swatches: Vec::new(),
            swatch_focus: Vec::new(),
            swatch_stop: None,
            focus: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            button_focus: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            fields: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            blur_subscriptions: Vec::new(),
            draft: None,
            pressed: None,
            interaction_start: None,
            area_axes: None,
            slider: None,
        }
    }

    fn fit(color: Color, space: ColorPickerSpace) -> Color {
        let color = if space != ColorPickerSpace::Oklch && !is_in_gamut(color, ColorGamut::Srgb) {
            to_gamut(color, ColorGamut::Srgb)
        } else {
            color
        };
        convert_color(color, space.into())
    }

    /// Returns the current editable color.
    #[must_use]
    pub fn color(&self) -> Color {
        self.color
    }

    /// Returns the serialized color after applying output gamut mapping.
    #[must_use]
    pub fn value(&self) -> String {
        self.controlled_value
            .clone()
            .unwrap_or_else(|| self.output(self.shown(self.color)))
    }

    /// Sets the value owned by the caller. Passing None resumes local ownership.
    /// Echoing an edit preserves its coordinates, including the hue of a gray.
    pub fn set_controlled_value(&mut self, value: Option<&str>, cx: &mut Context<Self>) {
        if self.controlled_value.as_deref() == value {
            return;
        }
        if let Some(value) = value {
            self.color = self.controlled_color_for(value);
        }
        self.controlled_value = value.map(str::to_owned);
        self.proposed_color = None;
        cx.notify();
    }

    /// Previews an incoming owner value without applying it or consuming a pending edit.
    #[must_use]
    pub fn preview_controlled_value(&self, value: &str) -> Color {
        self.shown(self.controlled_color_for(value))
    }

    fn controlled_color_for(&self, value: &str) -> Color {
        if self.controlled_value.as_deref() == Some(value)
            || value == self.output(self.shown(self.color))
        {
            self.color
        } else if let Some(proposed) = self.proposed_color
            && value == self.output(self.shown(proposed))
        {
            proposed
        } else {
            parse_color(value).map_or(self.color, |color| Self::fit(color, self.space))
        }
    }

    /// Checks a proposed value synchronously before applying or emitting it.
    #[must_use]
    pub fn with_change_filter(mut self, accept: impl Fn(&ColorChanged) -> bool + 'static) -> Self {
        self.accept_change = Some(Box::new(accept));
        self
    }

    fn shown(&self, color: Color) -> Color {
        match self.gamut {
            Some(gamut) if !is_in_gamut(color, gamut) => to_gamut(color, gamut),
            _ => color,
        }
    }

    fn output(&self, color: Color) -> String {
        let format = self.format.unwrap_or(match self.space {
            ColorPickerSpace::Hsv => ColorFormat::Hex,
            ColorPickerSpace::Hsl => ColorFormat::Hsl,
            ColorPickerSpace::Srgb => ColorFormat::Srgb,
            ColorPickerSpace::Oklch => ColorFormat::Oklch,
        });
        format_color(color, Some(format), ColorFormatOptions::default())
    }

    /// Updates the color and emits a change event when it differs.
    pub fn set_color(&mut self, color: impl Into<Color>, cx: &mut Context<Self>) {
        self.change(Self::fit(color.into(), self.space), cx);
    }

    /// Applies a CSS color if the entire string parses.
    pub fn set_value(&mut self, value: &str, cx: &mut Context<Self>) -> bool {
        let Some(color) = parse_color(value) else {
            return false;
        };
        self.change(Self::fit(color, self.space), cx)
    }

    /// Changes editing space while keeping the selected color.
    pub fn set_space(&mut self, space: ColorPickerSpace, cx: &mut Context<Self>) {
        if self.space != space {
            self.space = space;
            self.draft = None;
            self.pressed = None;
            self.interaction_start = None;
            self.color = Self::fit(self.color, space);
            self.proposed_color = None;
            self.interaction_change = None;
            cx.notify();
        }
    }

    /// Configures the output format and optional gamut mapping.
    pub fn set_output(
        &mut self,
        format: Option<ColorFormat>,
        gamut: Option<ColorGamut>,
        cx: &mut Context<Self>,
    ) {
        self.format = format;
        self.gamut = gamut;
        self.draft = None;
        cx.notify();
    }

    /// Configures right-to-left layout, pointer mapping, and horizontal key movement.
    pub fn set_rtl(&mut self, rtl: bool, cx: &mut Context<Self>) {
        self.rtl = rtl;
        cx.notify();
    }

    /// Sets the orientation of the primary and alpha sliders, respectively.
    pub fn set_track_orientations(
        &mut self,
        primary: Orientation,
        alpha: Orientation,
        cx: &mut Context<Self>,
    ) {
        self.track_orientations = [primary, alpha];
        cx.notify();
    }

    /// Returns the gamut-fitted color displayed in the preview.
    #[must_use]
    pub fn preview_color(&self) -> Color {
        self.shown(self.color)
    }

    fn track_is_vertical(&self, surface: Surface) -> bool {
        match surface {
            Surface::Area => false,
            Surface::Primary(_) => self.track_orientations[0] == Orientation::Vertical,
            Surface::AlphaTrack => self.track_orientations[1] == Orientation::Vertical,
        }
    }

    /// Disables user interaction with the picker.
    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        self.disabled = disabled;
        self.finish_when_locked(cx);
        cx.notify();
    }

    /// Allows copying while preventing interactive updates.
    pub fn set_read_only(&mut self, read_only: bool, cx: &mut Context<Self>) {
        self.read_only = read_only;
        self.finish_when_locked(cx);
        cx.notify();
    }

    /// Replaces the selectable preset swatches.
    pub fn set_swatches(&mut self, swatches: Vec<Color>, cx: &mut Context<Self>) {
        self.replace_swatches(swatches.into_iter().map(Some).collect(), cx);
    }

    /// Replaces presets with CSS colors. Invalid entries have no color or selection action.
    pub fn set_css_swatches<'a>(
        &mut self,
        swatches: impl IntoIterator<Item = &'a str>,
        cx: &mut Context<Self>,
    ) {
        self.replace_swatches(swatches.into_iter().map(parse_color).collect(), cx);
    }

    fn replace_swatches(&mut self, swatches: Vec<Option<Color>>, cx: &mut Context<Self>) {
        self.swatch_focus = swatches.iter().map(|_| cx.focus_handle()).collect();
        self.swatch_stop = None;
        self.swatches = swatches;
        cx.notify();
    }

    /// Overrides the area's horizontal and vertical channels and the primary slider channel.
    pub fn set_channels(
        &mut self,
        axes: Option<[ColorChannel; 2]>,
        slider: Option<ColorChannel>,
        cx: &mut Context<Self>,
    ) {
        self.area_axes = axes;
        self.slider = slider;
        cx.notify();
    }

    /// Adjusts a supported channel in the units shown by its input.
    pub fn set_channel(&mut self, channel: ColorChannel, value: f64, cx: &mut Context<Self>) {
        if let Some(channel) = Channel::get(self.space, channel)
            && value.is_finite()
        {
            let snapped = (value / channel.step).round() * channel.step;
            if snapped.clamp(0.0, channel.max) != channel.read(self.color) {
                self.change(channel.write(self.color, snapped), cx);
            }
        }
    }

    /// Add a screen picker. The host returns a color or None on cancellation.
    #[must_use]
    pub fn with_eyedropper<F: Future<Output = Option<Color>> + 'static>(
        mut self,
        sample: impl Fn() -> F + 'static,
    ) -> Self {
        self.eyedropper = Some(Box::new(move || Box::pin(sample())));
        self
    }

    /// Add an eyedropper using the Linux desktop portal's interactive color request.
    /// Cancellation and unavailable portals leave the current color unchanged.
    #[cfg(all(feature = "desktop-portal", target_os = "linux"))]
    #[must_use]
    pub fn with_portal_eyedropper(self) -> Self {
        self.with_eyedropper(|| async {
            let color = ashpd::desktop::Color::pick()
                .send()
                .await
                .ok()?
                .response()
                .ok()?;
            Some(Color {
                space: ColorSpace::Srgb,
                coords: [Some(color.red()), Some(color.green()), Some(color.blue())],
                alpha: 1.,
            })
        })
    }

    /// Start one host selection. A later edit, reset or lock cancels the request.
    pub fn pick_screen_color(&mut self, cx: &mut Context<Self>) -> bool {
        if self.locked() || self.sampling.is_some() {
            return false;
        }
        let Some(sample) = &self.eyedropper else {
            return false;
        };
        let response = sample();
        self.sampling = Some(cx.spawn(async move |picker, cx| {
            let selected = response.await;
            let _ = picker.update(cx, |picker, cx| {
                picker.sampling = None;
                if let Some(color) = selected
                    && !picker.locked()
                {
                    let before = picker.begin_interaction();
                    picker.set_color(color, cx);
                    picker.finish_interaction(before, cx);
                }
                cx.notify();
            });
        }));
        cx.notify();
        true
    }

    /// Writes the current CSS value to the system clipboard.
    pub fn copy(&self, cx: &mut App) {
        cx.write_to_clipboard(ClipboardItem::new_string(self.value()));
    }

    /// Applies a CSS color from the clipboard when editing is enabled.
    pub fn paste(&mut self, cx: &mut Context<Self>) -> bool {
        let before = self.begin_interaction();
        let changed = !self.locked()
            && cx
                .read_from_clipboard()
                .and_then(|item| item.text())
                .is_some_and(|text| self.set_value(&text, cx));
        if changed {
            self.finish_interaction(before, cx);
        }
        changed
    }

    fn finish_when_locked(&mut self, cx: &mut Context<Self>) {
        if self.locked() {
            self.sampling = None;
            self.pressed = None;
            self.finish_surface(cx);
            self.draft = None;
        }
    }

    fn is_disabled(&self) -> bool {
        self.disabled || self.field_disabled
    }

    fn locked(&self) -> bool {
        self.is_disabled() || self.read_only
    }

    fn begin_interaction(&mut self) -> String {
        self.interaction_change = None;
        self.value()
    }

    fn change(&mut self, color: Color, cx: &mut Context<Self>) -> bool {
        let shown = self.shown(color);
        let value = self.output(shown);
        let current_value = self.value();
        if value == current_value {
            if color != self.color {
                self.color = color;
                cx.notify();
            }
            self.proposed_color = None;
            return true;
        }
        let change = ColorChanged {
            color: shown,
            value,
        };
        if self
            .accept_change
            .as_ref()
            .is_some_and(|accept| !accept(&change))
        {
            return false;
        }

        self.sampling = None;
        if self.controlled_value.is_some() {
            self.proposed_color = Some(color);
        } else {
            self.color = color;
        }
        self.interaction_change = Some(change.clone());
        cx.emit(change);
        cx.notify();
        true
    }

    fn finish_interaction(&mut self, before: String, cx: &mut Context<Self>) {
        let change = self.interaction_change.take();
        if let Some(proposed) = self.proposed_color {
            self.proposed_color = Some(self.shown(proposed));
        } else {
            let shown = self.shown(self.color);
            if shown != self.color {
                self.color = shown;
                cx.notify();
            }
        }
        let commit = change
            .filter(|_| self.controlled_value.is_some())
            .unwrap_or_else(|| ColorChanged {
                value: self.value(),
                color: self.shown(self.color),
            });
        if commit.value != before {
            cx.emit(ColorCommitted(commit));
        }
    }

    fn finish_surface(&mut self, cx: &mut Context<Self>) {
        if let Some(before) = self.interaction_start.take() {
            self.finish_interaction(before, cx);
            cx.notify();
        }
    }

    fn field_text(&self, field: Field) -> String {
        match field {
            Field::Css => self.value(),
            Field::Channel(name) => Channel::get(self.space, name)
                .map_or_else(String::new, |spec| spec.text(self.color)),
        }
    }

    fn commit_field(&mut self, field: Field, text: &str, cx: &mut Context<Self>) {
        if self.locked() {
            return;
        }
        let before = self.begin_interaction();
        match field {
            Field::Css => {
                if !self.set_value(text, cx) {
                    return;
                }
            }
            Field::Channel(name) => {
                let text = text.trim().trim_end_matches(['%', '°']).trim();
                let Ok(value) = text.parse::<f64>() else {
                    return;
                };
                if !value.is_finite() {
                    return;
                }
                self.set_channel(name, value, cx);
            }
        }
        self.finish_interaction(before, cx);
    }

    fn finish_edit(&mut self, commit: bool, cx: &mut Context<Self>) {
        if let Some(draft) = self.draft.take() {
            if commit {
                self.commit_field(draft.field, &draft.text, cx);
            }
            cx.notify();
        }
    }

    fn edit_key(&mut self, field: Field, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        if self.is_disabled() {
            return;
        }
        let command = key.modifiers.control || key.modifiers.platform;
        if key.key == "escape" || key.key == "enter" {
            self.finish_edit(key.key == "enter", cx);
            cx.stop_propagation();
            return;
        }
        if command && key.key == "c" {
            if let Some(draft) = self
                .draft
                .as_ref()
                .filter(|draft| draft.field == field && draft.anchor != draft.caret)
            {
                let text = draft.text[draft.anchor.min(draft.caret)..draft.anchor.max(draft.caret)]
                    .to_owned();
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            } else {
                self.copy(cx);
            }
            cx.stop_propagation();
            return;
        }
        if self.locked() {
            return;
        }
        if let Field::Channel(name) = field
            && matches!(key.key.as_str(), "up" | "down")
        {
            self.finish_edit(true, cx);
            let before = self.begin_interaction();
            self.step_channel(
                name,
                if key.key == "up" { 1.0 } else { -1.0 },
                key.modifiers.shift,
                cx,
            );
            self.finish_interaction(before, cx);
            cx.stop_propagation();
            return;
        }
        let typed = key
            .key_char
            .as_deref()
            .or_else(|| (key.key.chars().count() == 1).then_some(key.key.as_str()));
        if (command && !matches!(key.key.as_str(), "a" | "v" | "x"))
            || (!command
                && typed.is_none()
                && !matches!(
                    key.key.as_str(),
                    "backspace" | "delete" | "left" | "right" | "home" | "end"
                ))
        {
            return;
        }
        if self.draft.as_ref().is_none_or(|draft| draft.field != field) {
            let text = self.field_text(field);
            self.draft = Some(Draft {
                field,
                caret: text.len(),
                anchor: 0,
                text,
            });
        }
        let Some(draft) = &mut self.draft else { return };
        match (command, key.key.as_str()) {
            (true, "a") => {
                draft.anchor = 0;
                draft.caret = draft.text.len();
            }
            (true, "v") => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    draft.replace(&text.replace(['\n', '\r'], ""));
                }
            }
            (true, "x") => {
                let text = draft.text[draft.anchor.min(draft.caret)..draft.anchor.max(draft.caret)]
                    .to_owned();
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                draft.replace("");
            }
            (false, "left" | "right" | "home" | "end") => {
                draft.caret = match key.key.as_str() {
                    "left" => draft.left(),
                    "right" => draft.right(),
                    "home" => 0,
                    _ => draft.text.len(),
                };
                if !key.modifiers.shift {
                    draft.anchor = draft.caret;
                }
            }
            (false, "backspace" | "delete") => {
                if draft.anchor == draft.caret {
                    draft.anchor = if key.key == "backspace" {
                        draft.left()
                    } else {
                        draft.right()
                    };
                }
                draft.replace("");
            }
            (false, _) => {
                if let Some(text) = typed {
                    draft.replace(text);
                }
            }
            _ => {}
        }
        cx.notify();
        cx.stop_propagation();
    }

    fn swatch_key(
        &mut self,
        index: usize,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.locked()
            || (event.keystroke.modifiers.control
                || event.keystroke.modifiers.platform
                || event.keystroke.modifiers.shift
                || event.keystroke.modifiers.alt)
        {
            return;
        }
        let last = self.swatches.len().saturating_sub(1);
        let next = index.saturating_add(1).min(last);
        let previous = index.saturating_sub(1);
        let target = match event.keystroke.key.as_str() {
            "left" if self.rtl => next,
            "right" if self.rtl => previous,
            "left" | "up" => previous,
            "right" | "down" => next,
            "home" => 0,
            "end" => last,
            _ => return,
        };
        self.swatch_stop = Some(target);
        self.swatch_focus[target].focus(window, cx);
        cx.stop_propagation();
        cx.notify();
    }

    fn channel(&self, name: ColorChannel) -> Channel {
        Channel::get(self.space, name).unwrap_or_else(|| {
            Channel::get(self.space, self.space.axes()[2]).expect("default slider is supported")
        })
    }

    fn axes(&self) -> [Channel; 2] {
        let [x, y, _] = self.space.axes();
        let defaults = [x, y];
        let axes = self.area_axes.unwrap_or(defaults);
        std::array::from_fn(|i| {
            Channel::get(self.space, axes[i]).unwrap_or_else(|| self.channel(defaults[i]))
        })
    }

    fn step_channel(
        &mut self,
        name: ColorChannel,
        direction: f64,
        coarse: bool,
        cx: &mut Context<Self>,
    ) {
        let spec = self.channel(name);
        let value = spec.read(self.color) + spec.step * direction * if coarse { 10.0 } else { 1.0 };
        self.set_channel(spec.name, value, cx);
    }

    fn surface_key(&mut self, surface: Surface, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        if self.is_disabled() {
            return;
        }
        if key.modifiers.control || key.modifiers.platform {
            match key.key.as_str() {
                "c" => self.copy(cx),
                "v" => {
                    self.paste(cx);
                }
                _ => return,
            }
            cx.stop_propagation();
            return;
        }
        if self.locked() || key.modifiers.alt {
            return;
        }
        let [x, y] = self.axes();
        let horizontal = if self.rtl { -1.0 } else { 1.0 };
        let spec = match (surface, key.key.as_str()) {
            (Surface::Area, "up" | "down" | "pageup" | "pagedown") => y,
            (Surface::Area, _) => x,
            (Surface::Primary(channel), _) => self.channel(channel),
            (Surface::AlphaTrack, _) => self.channel(Alpha),
        };
        let current = spec.read(self.color);
        let step = spec.step * if key.modifiers.shift { 10.0 } else { 1.0 };
        let value = match key.key.as_str() {
            "left" => current - step * horizontal,
            "right" => current + step * horizontal,
            "up" => current + step,
            "down" => current - step,
            "pageup" => current + spec.max / 10.0,
            "pagedown" => current - spec.max / 10.0,
            "home" => 0.0,
            "end" => spec.max,
            _ => return,
        };
        if self.pressed.is_some() {
            return;
        }
        if self.interaction_start.is_none() {
            self.interaction_start = Some(self.begin_interaction());
        }
        self.set_channel(spec.name, value, cx);
        cx.stop_propagation();
    }

    fn pointer(
        &mut self,
        surface: Surface,
        position: Point<Pixels>,
        bounds: Bounds<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let fraction = |distance: Pixels, length: Pixels| {
            if length > px(0.0) {
                (f64::from(distance) / f64::from(length)).clamp(0.0, 1.0)
            } else {
                0.0
            }
        };
        let x = fraction(position.x - bounds.origin.x, bounds.size.width);
        let x = if self.rtl { 1.0 - x } else { x };
        let color = match surface {
            Surface::Area => {
                let [first, second] = self.axes();
                let y = 1.0 - fraction(position.y - bounds.origin.y, bounds.size.height);
                let color = first.write(
                    self.color,
                    (x * first.max / first.step).round() * first.step,
                );
                second.write(color, (y * second.max / second.step).round() * second.step)
            }
            Surface::Primary(_) | Surface::AlphaTrack => {
                let spec = self.track_channel(surface).unwrap();
                let ratio = if self.track_is_vertical(surface) {
                    1.0 - fraction(position.y - bounds.origin.y, bounds.size.height)
                } else {
                    x
                };
                spec.write(
                    self.color,
                    (ratio * spec.max / spec.step).round() * spec.step,
                )
            }
        };
        self.change(color, cx);
    }

    fn track_channel(&self, surface: Surface) -> Option<Channel> {
        match surface {
            Surface::Area => None,
            Surface::Primary(channel) => Some(self.channel(channel)),
            Surface::AlphaTrack => Some(self.channel(Alpha)),
        }
    }

    fn surface(
        &self,
        surface: Surface,
        focus: FocusHandle,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let palette = crate::theme::Palette::get(cx);
        let bounds = Rc::new(Cell::new(Bounds::default()));
        let layout_bounds = bounds.clone();
        let color = self.color;
        let axes = self.axes();
        let is_area = surface == Surface::Area;
        let track = self.track_channel(surface);
        let vertical = self.track_is_vertical(surface);
        let rtl = self.rtl;
        let move_listener = cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
            if this.pressed == Some(surface) {
                if event.pressed_button == Some(MouseButton::Left) {
                    this.pointer(surface, event.position, layout_bounds.get(), cx);
                    cx.stop_propagation();
                } else {
                    this.pressed = None;
                    this.finish_surface(cx);
                }
            }
        });
        let release = cx.listener(move |this, event: &MouseUpEvent, _, cx| {
            if event.button == MouseButton::Left && this.pressed == Some(surface) {
                this.pressed = None;
                this.finish_surface(cx);
            }
        });
        let layout_bounds = bounds.clone();
        let height = if is_area || vertical { 152.0 } else { 22.0 };
        let paint = canvas(
            move |bounds, _, _| layout_bounds.set(bounds),
            move |bounds, (), window, _| {
                window.on_mouse_event(move |event, phase, window, cx| {
                    if phase.capture() {
                        move_listener(event, window, cx);
                    }
                });
                window.on_mouse_event(move |event, phase, window, cx| {
                    if phase.capture() {
                        release(event, window, cx);
                    }
                });
                let (x, y) = if let Some(spec) = track {
                    paint_track(window, bounds, color, spec, rtl, vertical);
                    let ratio = spec.read(color) / spec.max;
                    if vertical {
                        (0.5, 1.0 - ratio)
                    } else {
                        (ratio, 0.5)
                    }
                } else {
                    paint_area(window, bounds, color, axes, rtl);
                    (
                        axes[0].read(color) / axes[0].max,
                        1.0 - axes[1].read(color) / axes[1].max,
                    )
                };
                let x = x.clamp(0.0, 1.0) as f32;
                let y = y.clamp(0.0, 1.0) as f32;
                let center = bounds.origin
                    + point(
                        px(7.0) + (bounds.size.width - px(14.0)) * (if rtl { 1.0 - x } else { x }),
                        px(7.0) + (bounds.size.height - px(14.0)) * y,
                    );
                window.paint_quad(
                    fill(
                        Bounds::new(center - point(px(7.0), px(7.0)), size(px(14.0), px(14.0))),
                        rgb(crate::theme::media::HANDLE_OUTLINE),
                    )
                    .corner_radii(px(7.0)),
                );
                window.paint_quad(
                    fill(
                        Bounds::new(center - point(px(6.0), px(6.0)), size(px(12.0), px(12.0))),
                        rgb(crate::theme::media::HANDLE),
                    )
                    .corner_radii(px(6.0)),
                );
                window.paint_quad(
                    fill(
                        Bounds::new(center - point(px(4.0), px(4.0)), size(px(8.0), px(8.0))),
                        paint_color(Color {
                            alpha: 1.0,
                            ..color
                        }),
                    )
                    .corner_radii(px(4.0)),
                );
            },
        )
        .when(vertical, |canvas| canvas.w(px(22.0)))
        .when(!vertical, |canvas| canvas.w_full())
        .h(px(height));
        let id = match surface {
            Surface::Area => "color-area",
            Surface::AlphaTrack => "color-alpha",
            Surface::Primary(_) => "color-slider",
        };
        let focused = focus.is_focused(window);
        let mouse_focus = focus.clone();
        let mut element = div()
            .id(id)
            .debug_selector(move || id.to_string())
            .when(!self.is_disabled(), |element| element.track_focus(&focus))
            .border_1()
            .border_color(if focused {
                rgb(palette.accent)
            } else {
                rgb(palette.border)
            })
            .on_key_down(
                cx.listener(move |this, event, _, cx| this.surface_key(surface, event, cx)),
            )
            .on_key_up(cx.listener(|this, event: &KeyUpEvent, _, cx| {
                if this.pressed.is_none()
                    && matches!(
                        event.keystroke.key.as_str(),
                        "left" | "right" | "up" | "down" | "pageup" | "pagedown" | "home" | "end"
                    )
                {
                    this.finish_surface(cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    if !this.is_disabled() {
                        mouse_focus.focus(window, cx);
                        if !this.locked() {
                            this.interaction_start = Some(this.begin_interaction());
                            this.pressed = Some(surface);
                            this.pointer(surface, event.position, bounds.get(), cx);
                            cx.stop_propagation();
                        }
                    }
                }),
            )
            .child(paint);

        if let Some(spec) = track {
            element = element
                .role(Role::Slider)
                .aria_label(spec.label)
                .aria_orientation(if vertical {
                    Orientation::Vertical
                } else {
                    Orientation::Horizontal
                })
                .aria_min_numeric_value(0.0)
                .aria_max_numeric_value(spec.max)
                .aria_numeric_value_step(spec.step)
                .aria_numeric_value(spec.read(color))
                .aria_value(spec.accessible_text(color));
            if self.locked() {
                return element;
            }
            let weak = cx.weak_entity();
            for (action, direction) in [(Action::Increment, 1.0), (Action::Decrement, -1.0)] {
                let entity = weak.clone();
                element = element.on_a11y_action(action, move |_, _, cx| {
                    let _ = entity.update(cx, |this, cx| {
                        if !this.locked() {
                            let before = this.begin_interaction();
                            this.step_channel(spec.name, direction, false, cx);
                            this.finish_interaction(before, cx);
                        }
                    });
                });
            }
            element = element.on_a11y_action(Action::SetValue, move |data, _, cx| {
                let _ = weak.update(cx, |this, cx| {
                    if !this.locked() {
                        match data {
                            Some(ActionData::NumericValue(value)) => {
                                let before = this.begin_interaction();
                                this.set_channel(spec.name, *value, cx);
                                this.finish_interaction(before, cx);
                            }
                            Some(ActionData::Value(text)) => {
                                this.commit_field(Field::Channel(spec.name), text, cx);
                            }
                            _ => {}
                        }
                    }
                });
            });
        } else {
            element = element
                .role(Role::Slider)
                .aria_label(format!(
                    "{} and {}",
                    axes[0].label,
                    axes[1].label.to_ascii_lowercase()
                ))
                .aria_min_numeric_value(0.0)
                .aria_max_numeric_value(axes[0].max)
                .aria_numeric_value_step(axes[0].step)
                .aria_numeric_value(axes[0].read(color))
                .aria_value(format!(
                    "{} {}, {} {}",
                    axes[0].label,
                    axes[0].accessible_text(color),
                    axes[1].label,
                    axes[1].accessible_text(color)
                ));
        }
        element
    }

    fn field(
        &self,
        field: Field,
        index: usize,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let palette = crate::theme::Palette::get(cx);
        let focus = self.fields[index].clone();
        let focused = focus.is_focused(window);
        let mouse_focus = focus.clone();
        let label = match field {
            Field::Css => "Color value",
            Field::Channel(name) => self.channel(name).label,
        };
        let draft = self
            .draft
            .as_ref()
            .filter(|draft| draft.field == field && focused);
        let text = draft.map_or_else(|| self.field_text(field), |draft| draft.text.clone());
        let mut preview = div().flex().overflow_hidden();
        if let Some(draft) = draft {
            let start = draft.anchor.min(draft.caret);
            let end = draft.anchor.max(draft.caret);
            preview = preview
                .child(text[..start].to_owned())
                .child(
                    div()
                        .bg(rgb(palette.selection))
                        .child(text[start..end].to_owned()),
                )
                .child(div().w(px(1.0)).bg(rgb(palette.accent)))
                .child(text[end..].to_owned());
        } else {
            preview = preview.child(text.clone());
        }
        let weak = cx.weak_entity();
        div()
            .id(("color-field", index))
            .role(Role::TextInput)
            .aria_label(label)
            .aria_value(text)
            .when(!self.is_disabled(), |element| element.track_focus(&focus))
            .px_2()
            .py_1()
            .min_w(px(52.0))
            .border_1()
            .border_color(if focused {
                rgb(palette.accent)
            } else {
                rgb(palette.border)
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                    if !this.is_disabled() {
                        mouse_focus.focus(window, cx);
                    }
                }),
            )
            .on_key_down(cx.listener(move |this, event, _, cx| this.edit_key(field, event, cx)))
            .when(!self.locked(), |element| {
                element.on_a11y_action(Action::SetValue, move |data, _, cx| {
                    if let Some(ActionData::Value(text)) = data {
                        let _ = weak.update(cx, |this, cx| this.commit_field(field, text, cx));
                    }
                })
            })
            .child(preview)
    }
}

fn describe_color(color: Color) -> String {
    if color.alpha == 0.0 {
        return "transparent".into();
    }
    let [lightness, chroma, hue] = convert_color(color, ColorSpace::Oklch)
        .coords
        .map(|value| value.unwrap_or_default());
    let tone = match lightness {
        l if l < 0.45 => "dark ",
        l if l > 0.82 => "light ",
        _ => "",
    };
    let strength = match chroma {
        c if (0.02..0.08).contains(&c) => "grayish ",
        c if c > 0.2 => "vivid ",
        _ => "",
    };
    let mut name = if chroma < 0.02 && lightness < 0.15 {
        "black".into()
    } else if chroma < 0.02 && lightness > 0.97 {
        "white".into()
    } else if chroma < 0.02 {
        format!("{tone}gray")
    } else {
        let hue = hue.rem_euclid(360.0);
        let name = [
            (20.0, "pink"),
            (45.0, "red"),
            (70.0, "orange"),
            (110.0, "yellow"),
            (135.0, "lime"),
            (170.0, "green"),
            (215.0, "cyan"),
            (270.0, "blue"),
            (320.0, "purple"),
            (350.0, "magenta"),
            (360.0, "pink"),
        ]
        .into_iter()
        .find_map(|(end, name)| (hue < end).then_some(name))
        .unwrap_or("pink");
        format!("{tone}{strength}{name}")
    };
    if color.alpha < 1.0 {
        name.push_str(&format!(", {:.0}% opaque", color.alpha * 100.0));
    }
    name
}

fn paint_color(color: Color) -> Hsla {
    rgba(u32::from_be_bytes(srgb_bytes(color))).into()
}

// The color as 8-bit sRGB and alpha, clipped to what a screen shows.
pub(super) fn srgb_bytes(color: Color) -> [u8; 4] {
    let [red, green, blue] = convert_color(color, ColorSpace::Srgb).coords;
    [red, green, blue, Some(color.alpha)].map(|channel| {
        let channel = channel.filter(|value| !value.is_nan()).unwrap_or_default();
        (channel.clamp(0.0, 1.0) * 255.0).round() as u8
    })
}

fn swatch_color_fill(color: Color) -> gpui::Div {
    div()
        .size_full()
        .bg(rgb(crate::theme::media::HANDLE))
        .child(
            div()
                .size_full()
                .bg(checkerboard(rgb(crate::theme::media::CHECKER), 4.0))
                .child(div().size_full().bg(paint_color(color))),
        )
}

fn gradient(angle: f32, from: Hsla, to: Hsla) -> gpui::Background {
    linear_gradient(
        angle,
        linear_color_stop(from, 0.0),
        linear_color_stop(to, 1.0),
    )
}

fn track_stop(color: Color, channel: Channel, fraction: f64) -> Color {
    let color = channel.write(color, channel.max * fraction);
    Color {
        alpha: if channel.name == Alpha {
            color.alpha
        } else {
            1.0
        },
        ..color
    }
}

fn paint_track(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    color: Color,
    channel: Channel,
    rtl: bool,
    vertical: bool,
) {
    let alpha = channel.name == Alpha;
    if alpha {
        window.paint_quad(fill(bounds, rgb(crate::theme::media::HANDLE)));
        window.paint_quad(fill(
            bounds,
            checkerboard(rgb(crate::theme::media::CHECKER), 4.0),
        ));
    }
    let segments = if channel.name == Hue {
        12
    } else if alpha {
        1
    } else {
        4
    };
    let stride = if vertical {
        point(px(0.0), bounds.size.height / segments as f32)
    } else {
        point(bounds.size.width / segments as f32, px(0.0))
    };
    let segment_size = if vertical {
        size(bounds.size.width, stride.y)
    } else {
        size(stride.x, bounds.size.height)
    };
    let angle = if vertical { 180.0 } else { 90.0 };
    for index in 0..segments {
        let at = |step| {
            let position = if vertical || rtl {
                segments - step
            } else {
                step
            };
            paint_color(track_stop(
                color,
                channel,
                f64::from(position) / f64::from(segments),
            ))
        };
        let segment = Bounds::new(
            bounds.origin + point(stride.x * index as f32, stride.y * index as f32),
            segment_size,
        );
        window.paint_quad(fill(segment, gradient(angle, at(index), at(index + 1))));
    }
}

fn paint_area(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    mut color: Color,
    [x, y]: [Channel; 2],
    rtl: bool,
) {
    color.alpha = 1.0;
    if x.name == Saturation && matches!(y.name, Brightness | Lightness) {
        let at = |saturation| {
            paint_color(y.write(
                x.write(color, saturation),
                if y.name == Brightness { 100.0 } else { 50.0 },
            ))
        };
        let angle = if rtl { 270.0 } else { 90.0 };
        window.paint_quad(fill(bounds, gradient(angle, at(0.0), at(100.0))));
        let black = rgb(0x000000).into();
        let white = rgb(0xffffff).into();
        let clear = rgba(0x00000000).into();
        if y.name == Lightness {
            let half = bounds.size.height / 2.0;
            let top = Bounds::new(bounds.origin, size(bounds.size.width, half));
            let bottom = Bounds::new(bounds.origin + point(px(0.0), half), top.size);
            window.paint_quad(fill(top, gradient(180.0, white, rgba(0xffffff00).into())));
            window.paint_quad(fill(bottom, gradient(180.0, clear, black)));
        } else {
            window.paint_quad(fill(bounds, gradient(180.0, clear, black)));
        }
    } else {
        const COLUMNS: u32 = 48;
        const ROWS: u32 = 32;
        let width = bounds.size.width / COLUMNS as f32;
        let height = bounds.size.height / ROWS as f32;
        for row in 0..ROWS {
            let y_value = y.max * (1.0 - f64::from(row) / f64::from(ROWS - 1));
            let color = y.write(color, y_value);
            for column in 0..COLUMNS {
                let position = if rtl { COLUMNS - 1 - column } else { column };
                let x_value = x.max * f64::from(position) / f64::from(COLUMNS - 1);
                let cell = Bounds::new(
                    bounds.origin + point(width * column as f32, height * row as f32),
                    size(width, height),
                );
                window.paint_quad(fill(cell, paint_color(x.write(color, x_value))));
            }
        }
    }
}

impl FormControl for ColorPicker {
    fn set_field_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        let was_disabled = self.is_disabled();
        self.field_disabled = disabled;
        let effective = self.is_disabled();
        if effective == was_disabled {
            return;
        }
        if effective {
            self.finish_when_locked(cx);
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
        vec![FormValue::Text(self.value().into())]
    }

    fn violations(&self) -> Vec<Violation> {
        Vec::new()
    }

    fn on_submit(&mut self, cx: &mut Context<Self>) {
        self.finish_edit(true, cx);
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        self.sampling = None;
        self.draft = None;
        self.pressed = None;
        self.interaction_start = None;
        self.interaction_change = None;
        self.proposed_color = None;
        if self.controlled_value.is_none() {
            self.set_color(self.initial, cx);
        }
        cx.notify();
    }
}

impl Control for ColorPicker {
    fn name(&self) -> (&str, &str) {
        ("color-picker", "Color picker")
    }

    fn inspect(&self) -> State {
        let mut state = State::writable(json!(self.value()));
        if self.locked() {
            state.actions.clear();
        }
        state.editing = self.draft.is_some() || self.interaction_start.is_some();
        state
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let ("setValue", [Value::String(value)]) = (action, args) else {
            return Err("Expected setValue with a CSS color string".into());
        };
        if self.locked() {
            return Err("Color picker is not editable".into());
        }
        let color = parse_color(value).ok_or("Invalid CSS color")?;
        if !self.change(Self::fit(color, self.space), cx) {
            return Err("Color change was rejected".into());
        }
        self.draft = None;
        self.pressed = None;
        self.interaction_start = None;
        cx.notify();
        Ok(())
    }
}

impl Focusable for ColorPicker {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus[0].clone()
    }
}

impl EventEmitter<ColorChanged> for ColorPicker {}
impl EventEmitter<ColorCommitted> for ColorPicker {}

impl Render for ColorPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::theme::Palette::get(cx);
        if self.is_disabled()
            && self
                .focus
                .iter()
                .chain(&self.fields)
                .chain(&self.swatch_focus)
                .chain(&self.button_focus)
                .any(|focus| focus.is_focused(window))
        {
            window.blur(cx);
        }
        if self.blur_subscriptions.is_empty() {
            self.blur_subscriptions = self
                .fields
                .iter()
                .chain(self.focus.iter())
                .map(|handle| {
                    cx.on_blur(handle, window, |this, _, cx| {
                        this.finish_edit(true, cx);
                        if this.pressed.is_none() {
                            this.finish_surface(cx);
                        }
                    })
                })
                .collect();
        }
        let [first, second, primary] = self.space.axes();
        let slider = self
            .slider
            .and_then(|name| Channel::get(self.space, name))
            .map_or(primary, |spec| spec.name);
        let area = self.surface(Surface::Area, self.focus[0].clone(), window, cx);
        let slider_surface = Surface::Primary(slider);
        let vertical_slider = self.track_is_vertical(slider_surface);
        let slider = self.surface(slider_surface, self.focus[1].clone(), window, cx);
        let alpha = self.surface(Surface::AlphaTrack, self.focus[2].clone(), window, cx);
        let value = self.field(Field::Css, 0, window, cx);
        let shown = self.preview_color();
        let paint = paint_color(shown);
        let preview = div()
            .id("color-preview")
            .debug_selector(|| "color-preview".to_string())
            .role(Role::Image)
            .aria_label(describe_color(shown))
            .size(px(28.0))
            .bg(rgb(crate::theme::media::HANDLE))
            .child(
                div()
                    .size_full()
                    .bg(checkerboard(rgb(crate::theme::media::CHECKER), 4.0))
                    .child(div().size_full().bg(paint)),
            );
        let selected_color = |color: Option<Color>| {
            color.is_some_and(|color| {
                let color = self.shown(Self::fit(color, self.space));
                color_distance(shown, color) < 0.002 && (shown.alpha - color.alpha).abs() < 0.005
            })
        };
        let stop = self
            .swatch_stop
            .or_else(|| self.swatches.iter().copied().position(selected_color))
            .unwrap_or(0);
        let mut buttons = div()
            .id("color-swatches")
            .role(Role::ListBox)
            .aria_label("Color swatches")
            .aria_orientation(Orientation::Horizontal)
            .flex()
            .when(self.rtl, |row| row.flex_row_reverse())
            .flex_wrap()
            .gap_1();
        for (index, color) in self.swatches.iter().copied().enumerate() {
            let selected = selected_color(color);
            let focus = &self.swatch_focus[index];
            let swatch = div()
                .id(ElementId::from(("color-swatch", index)))
                .debug_selector(move || format!("color-swatch-{index}"))
                .when(!self.locked(), |swatch| {
                    swatch.track_focus(&focus.clone().tab_stop(stop == index))
                })
                .role(Role::ListBoxOption)
                .aria_label(color.map_or_else(|| "Invalid color".into(), describe_color))
                .aria_selected(selected)
                .size(px(26.0))
                .border_2()
                .border_color(if focus.is_focused(window) || selected {
                    rgb(palette.accent)
                } else {
                    rgb(palette.border)
                })
                .children(color.map(swatch_color_fill))
                .on_key_down(cx.listener(move |this, event, window, cx| {
                    this.swatch_key(index, event, window, cx)
                }))
                .when(!self.locked(), |swatch| {
                    swatch.on_click(cx.listener(move |this, _, window, cx| {
                        if !this.locked()
                            && let Some(color) = color
                        {
                            this.swatch_stop = Some(index);
                            this.swatch_focus[index].focus(window, cx);
                            cx.notify();
                            let before = this.begin_interaction();
                            this.set_color(color, cx);
                            this.finish_interaction(before, cx);
                        }
                    }))
                });
            buttons = buttons.child(swatch);
        }
        let vertical_alpha = self.track_is_vertical(Surface::AlphaTrack);
        let mut area_row = div()
            .flex()
            .when(self.rtl, |row| row.flex_row_reverse())
            .gap_2()
            .child(div().flex_1().min_w_0().child(area));
        let slider = if vertical_slider {
            area_row = area_row.child(slider);
            None
        } else {
            Some(slider)
        };
        let alpha = if vertical_alpha {
            area_row = area_row.child(alpha);
            None
        } else {
            Some(alpha)
        };
        div()
            .id("color-picker")
            .role(Role::Group)
            .aria_label("Color picker")
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .max_w(px(420.0))
            .p_2()
            .bg(rgb(palette.surface))
            .text_color(rgb(palette.text))
            .text_sm()
            .child(area_row)
            .children(slider)
            .children(alpha)
            .child(
                div()
                    .flex()
                    .gap_2()
                    .items_center()
                    .child(preview)
                    .child(value)
                    .child(
                        div()
                            .id("copy-color")
                            .role(Role::Button)
                            .px_2()
                            .py_1()
                            .bg(rgb(palette.track))
                            .child("Copy")
                            .when(!self.is_disabled(), |button| {
                                button
                                    .track_focus(&self.button_focus[0])
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if !this.is_disabled() {
                                            this.copy(cx);
                                        }
                                    }))
                            }),
                    )
                    .child(
                        div()
                            .id("paste-color")
                            .role(Role::Button)
                            .px_2()
                            .py_1()
                            .bg(rgb(palette.track))
                            .child("Paste")
                            .when(!self.locked(), |button| {
                                button
                                    .track_focus(&self.button_focus[1])
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.paste(cx);
                                    }))
                            }),
                    ),
            )
            .child(
                div().flex().gap_2().flex_wrap().children(
                    [first, second, primary, Alpha]
                        .into_iter()
                        .enumerate()
                        .map(|(index, name)| {
                            div()
                                .flex()
                                .flex_col()
                                .child(self.channel(name).label)
                                .child(self.field(Field::Channel(name), index + 1, window, cx))
                        }),
                ),
            )
            .when(self.eyedropper.is_some(), |root| {
                let pending = self.sampling.is_some();
                root.child(
                    div()
                        .id("pick-screen-color")
                        .role(Role::Button)
                        .aria_label("Pick screen color")
                        .px_2()
                        .py_1()
                        .bg(rgb(palette.track))
                        .child(if pending {
                            "Picking…"
                        } else {
                            "Pick screen color"
                        })
                        .when(!self.locked() && !pending, |button| {
                            button
                                .track_focus(&self.button_focus[2])
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.pick_screen_color(cx);
                                }))
                        }),
                )
            })
            .child(buttons)
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "colors")))]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    #[gpui::test]
    fn black_defaults_and_css_value_fits_srgb(cx: &mut TestAppContext) {
        let (picker, cx) = cx.add_window_view(|_, cx| ColorPicker::with_defaults(cx));
        cx.simulate_accessibility_activation();
        node_with_label(cx, "Group", "Color picker");
        node_with_label(cx, "Image", "black");
        picker.update(cx, |p, cx| {
            assert_eq!(p.value(), "#000000");
            assert_eq!(
                format_color(p.preview_color(), None, Default::default()),
                "hsl(0 0% 0%)"
            );
            assert!(p.set_value("oklch(0.7 0.25 150)", cx));
            assert_eq!(p.value(), "#00c248");
            assert!(!p.set_value("not a color", cx));
            assert_eq!(p.value(), "#00c248");
        });
    }

    #[gpui::test]
    fn area_names_both_channels_and_preserves_hue_in_gray(cx: &mut TestAppContext) {
        let (picker, cx) = cx.add_window_view(|_, cx| {
            ColorPicker::new(
                parse_color("hsl(200 50% 50%)").unwrap(),
                ColorPickerSpace::Hsv,
                cx,
            )
        });
        cx.simulate_accessibility_activation();
        cx.update(|window, cx| picker.read(cx).focus[0].clone().focus(window, cx));
        cx.simulate_keystrokes("home");
        let tree = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        assert!(tree.contains("Saturation and brightness"), "{tree}");
        assert!(tree.contains("Saturation 0%, Brightness 75%"), "{tree}");
        cx.simulate_keystrokes("end");
        let tree = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        assert!(tree.contains("200 degrees"), "{tree}");
        picker.read_with(cx, |p, _| assert_eq!(p.channel(Hue).read(p.color()), 200.0));
    }

    #[gpui::test]
    fn controlled_preview_leaves_the_gray_echo_available(cx: &mut TestAppContext) {
        let (picker, cx) = cx.add_window_view(|_, cx| {
            ColorPicker::new(parse_color("#bf8040").unwrap(), ColorPickerSpace::Hsv, cx)
        });
        picker.update(cx, |p, cx| p.set_controlled_value(Some("#bf8040"), cx));
        cx.update(|window, cx| picker.read(cx).focus[0].clone().focus(window, cx));
        cx.simulate_keystrokes("home");
        picker.update(cx, |p, cx| {
            let preview = p.preview_controlled_value("#bfbfbf");
            assert_eq!(p.output(preview), "#bfbfbf");
            assert_eq!(preview.coords[0], p.color().coords[0]);
            assert_eq!(p.value(), "#bf8040");
            p.set_controlled_value(Some("#bfbfbf"), cx);
        });
        cx.simulate_keystrokes("end");
        picker.read_with(cx, |p, _| {
            assert_eq!(p.output(p.proposed_color.unwrap()), "#bf6000");
        });
    }

    #[gpui::test]
    fn controlled_owner_can_replace_a_change_immediately(cx: &mut TestAppContext) {
        let (picker, cx) = cx.add_window_view(|_, cx| {
            ColorPicker::new(parse_color("red").unwrap(), ColorPickerSpace::Hsv, cx)
        });
        picker.update(cx, |p, cx| p.set_controlled_value(Some("#ff0000"), cx));
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&picker, |picker, _: &ColorChanged, cx| {
                picker.update(cx, |p, cx| p.set_controlled_value(Some("#0000ff"), cx));
            })
        });
        cx.update(|window, cx| picker.read(cx).focus[1].clone().focus(window, cx));
        cx.simulate_keystrokes("pageup");
        picker.read_with(cx, |p, _| {
            assert_eq!(p.value(), "#0000ff");
            assert_eq!(p.color().coords[0], Some(240.0));
        });
    }

    #[gpui::test]
    fn controlled_oklch_key_commit_uses_the_fitted_proposal(cx: &mut TestAppContext) {
        let value = "oklch(0.7 0.1 150)";
        let (picker, cx) = cx.add_window_view(|_, cx| {
            ColorPicker::new(parse_color(value).unwrap(), ColorPickerSpace::Oklch, cx)
        });
        picker.update(cx, |p, cx| p.set_controlled_value(Some(value), cx));
        let changes = Rc::new(std::cell::RefCell::new(Vec::new()));
        let commits = Rc::new(std::cell::RefCell::new(Vec::new()));
        let _subscriptions = cx.update(|_, cx| {
            let changes = changes.clone();
            let commits = commits.clone();
            (
                cx.subscribe(&picker, move |_, change: &ColorChanged, _| {
                    changes.borrow_mut().push(change.clone())
                }),
                cx.subscribe(&picker, move |_, commit: &ColorCommitted, _| {
                    commits.borrow_mut().push(commit.0.clone())
                }),
            )
        });
        cx.update(|window, cx| picker.read(cx).focus[0].clone().focus(window, cx));
        press_and_release(cx, "end");
        let changes = changes.borrow();
        let commits = commits.borrow();
        assert_eq!(changes.len(), 1);
        assert_eq!(*changes, *commits);
        assert!(is_in_gamut(commits[0].color, ColorGamut::Srgb));
        assert!((commits[0].color.coords[1].unwrap() - 0.2104).abs() < 0.0005);
        picker.update(cx, |p, cx| {
            assert_eq!(p.value(), value);
            p.set_controlled_value(Some(&commits[0].value), cx);
            assert!(is_in_gamut(p.color(), ColorGamut::Srgb));
        });
    }

    fn press_and_release(cx: &mut gpui::VisualTestContext, key: &'static str) {
        let keystroke = gpui::Keystroke::parse(key).unwrap();
        cx.simulate_event(KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        cx.simulate_event(KeyUpEvent { keystroke });
    }

    fn click_swatch(cx: &mut gpui::VisualTestContext, selector: &'static str) {
        let pos = cx.debug_bounds(selector).unwrap().center();
        let modifiers = gpui::Modifiers::default();
        cx.simulate_mouse_down(pos, MouseButton::Left, modifiers);
        cx.simulate_mouse_up(pos, MouseButton::Left, modifiers);
    }

    #[gpui::test]
    fn controlled_key_swatch_and_text_commit_without_owner_echo(cx: &mut TestAppContext) {
        let (picker, cx) = cx.add_window_view(|_, cx| {
            ColorPicker::new(parse_color("red").unwrap(), ColorPickerSpace::Hsv, cx)
        });
        picker.update(cx, |p, cx| {
            p.set_controlled_value(Some("#ff0000"), cx);
            p.set_css_swatches(["#00ff00"], cx);
        });
        let commits = Rc::new(std::cell::RefCell::new(Vec::new()));
        let observed = commits.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&picker, move |_, event: &ColorCommitted, _| {
                observed.borrow_mut().push(event.0.value.clone());
            })
        });
        cx.update(|window, cx| picker.read(cx).focus[1].clone().focus(window, cx));
        press_and_release(cx, "shift-right");
        click_swatch(cx, "color-swatch-0");
        picker.update(cx, |p, cx| p.commit_field(Field::Css, "#0000ff", cx));
        assert_eq!(*commits.borrow(), ["#ff2a00", "#00ff00", "#0000ff"]);
        picker.read_with(cx, |p, _| assert_eq!(p.value(), "#ff0000"));
    }

    #[test]
    fn hue_and_alpha_gradient_stops_follow_their_channels() {
        let color = convert_color(parse_color("#ff0000").unwrap(), ColorSpace::Hsv);
        let css = |color| format_color(color, None, Default::default());
        let hue = Channel::get(ColorPickerSpace::Hsv, Hue).unwrap();
        let alpha = Channel::get(ColorPickerSpace::Hsv, Alpha).unwrap();
        assert_eq!(css(track_stop(color, hue, 0.0)), "hsl(0 100% 50%)");
        assert_eq!(css(track_stop(color, hue, 1.0 / 12.0)), "hsl(30 100% 50%)");
        assert_eq!(css(track_stop(color, alpha, 0.0)), "hsl(0 100% 50% / 0)");
        assert_eq!(css(track_stop(color, alpha, 1.0)), "hsl(0 100% 50%)");
    }

    fn node_with_label(cx: &mut gpui::VisualTestContext, role: &str, label: &str) -> Value {
        let tree = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        fn find(node: &Value, role: &str, label: &str) -> Option<Value> {
            if node.get("label") == Some(&json!(label)) && node.get("role") == Some(&json!(role)) {
                return Some(node.clone());
            }
            match node {
                Value::Object(fields) => fields.values().find_map(|node| find(node, role, label)),
                Value::Array(nodes) => nodes.iter().find_map(|node| find(node, role, label)),
                _ => None,
            }
        }
        find(&serde_json::from_str(&tree).unwrap(), role, label).unwrap_or_else(|| panic!("{tree}"))
    }

    #[gpui::test]
    fn css_swatches_select_by_color_and_ignore_invalid_paint(cx: &mut TestAppContext) {
        let (picker, cx) = cx.add_window_view(|_, cx| {
            ColorPicker::new(parse_color("#0000ff").unwrap(), ColorPickerSpace::Hsv, cx)
        });
        let invalid = "red;position:fixed;inset:0";
        picker.update(cx, |p, cx| {
            p.set_css_swatches(["rgb(0 0 255)", "#ff0000", invalid], cx)
        });
        cx.simulate_accessibility_activation();
        let blue = node_with_label(cx, "ListBoxOption", "vivid blue");
        assert_eq!(blue["selected"], true, "{blue}");
        let red = node_with_label(cx, "ListBoxOption", "vivid red");
        assert_eq!(red["selected"], false, "{red}");
        click_swatch(cx, "color-swatch-2");
        picker.read_with(cx, |p, _| {
            assert_eq!(p.swatches[0], parse_color("rgb(0 0 255)"));
            assert_eq!(p.swatches[2], None);
            assert_eq!(p.value(), "#0000ff");
        });
        click_swatch(cx, "color-swatch-1");
        picker.read_with(cx, |p, _| assert_eq!(p.value(), "#ff0000"));
        assert_eq!(
            node_with_label(cx, "ListBoxOption", "vivid red")["selected"],
            true
        );
        node_with_label(cx, "Image", "vivid red");
    }

    #[gpui::test]
    fn wide_swatch_stays_selected_after_gamut_mapping(cx: &mut TestAppContext) {
        for (space, gamut) in [
            (ColorPickerSpace::Oklch, ColorGamut::Srgb),
            (ColorPickerSpace::Hsv, ColorGamut::P3),
        ] {
            let (picker, cx) = cx.add_window_view(|_, cx| {
                ColorPicker::new(parse_color("black").unwrap(), space, cx)
            });
            let vivid = "oklch(0.7 0.3 150)";
            picker.update(cx, |p, cx| {
                p.set_output(None, Some(gamut), cx);
                p.set_css_swatches([vivid], cx);
            });
            cx.simulate_accessibility_activation();
            click_swatch(cx, "color-swatch-0");
            let name = describe_color(parse_color(vivid).unwrap());
            assert_eq!(
                node_with_label(cx, "ListBoxOption", &name)["selected"],
                true
            );
        }
    }

    #[gpui::test]
    fn vertical_alpha_drag_uses_y_and_commits_on_release_in_rtl(cx: &mut TestAppContext) {
        let (picker, cx) = cx.add_window_view(|_, cx| {
            ColorPicker::new(parse_color("red").unwrap(), ColorPickerSpace::Hsv, cx)
        });
        picker.update(cx, |p, cx| {
            p.set_track_orientations(Orientation::Horizontal, Orientation::Vertical, cx);
            p.set_rtl(true, cx);
        });
        let commits = Rc::new(std::cell::RefCell::new(Vec::new()));
        let _subscription = cx.update(|_, cx| {
            let commits = commits.clone();
            cx.subscribe(&picker, move |_, event: &ColorCommitted, _| {
                commits.borrow_mut().push(event.0.color.alpha);
            })
        });
        let alpha = cx.debug_bounds("color-alpha").unwrap();
        assert!(alpha.size.height > alpha.size.width);
        cx.simulate_accessibility_activation();
        let tree = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        let tree: String = tree.chars().filter(|ch| !ch.is_whitespace()).collect();
        assert!(tree.contains(r#""orientation":"Vertical""#), "{tree}");
        let start = alpha.center();
        let end = point(start.x, alpha.top() + alpha.size.height / 4.0);
        let modifiers = gpui::Modifiers::default();
        cx.simulate_mouse_down(start, MouseButton::Left, modifiers);
        picker.read_with(cx, |p, _| assert_eq!(p.preview_color().alpha, 0.5));
        cx.simulate_mouse_move(end, MouseButton::Left, modifiers);
        picker.read_with(cx, |p, _| assert_eq!(p.preview_color().alpha, 0.75));
        assert!(commits.borrow().is_empty());
        cx.simulate_mouse_up(end, MouseButton::Left, modifiers);
        assert_eq!(*commits.borrow(), [0.75]);

        cx.simulate_keystrokes("right up left");
        picker.read_with(cx, |p, _| assert_eq!(p.color().alpha, 0.76));
    }

    #[gpui::test]
    fn rtl_horizontal_track_starts_at_the_right(cx: &mut TestAppContext) {
        let (picker, cx) = cx.add_window_view(|_, cx| {
            ColorPicker::new(parse_color("red").unwrap(), ColorPickerSpace::Hsv, cx)
        });
        picker.update(cx, |p, cx| p.set_rtl(true, cx));
        let track = cx.debug_bounds("color-slider").unwrap();
        let at = point(track.left() + track.size.width / 4.0, track.center().y);
        let modifiers = gpui::Modifiers::default();
        cx.simulate_mouse_down(at, MouseButton::Left, modifiers);
        cx.simulate_mouse_up(at, MouseButton::Left, modifiers);
        picker.read_with(cx, |p, _| assert_eq!(p.color().coords[0], Some(270.0)));
        cx.simulate_keystrokes("right");
        picker.read_with(cx, |p, _| assert_eq!(p.color().coords[0], Some(269.0)));
    }

    #[gpui::test]
    fn oklch_hue_slider_updates_the_rendered_preview_name(cx: &mut TestAppContext) {
        let (picker, cx) = cx.add_window_view(|_, cx| {
            ColorPicker::new(
                parse_color("oklch(0.7 0.1 150)").unwrap(),
                ColorPickerSpace::Oklch,
                cx,
            )
        });
        picker.update(cx, |p, cx| p.set_output(None, None, cx));
        cx.simulate_accessibility_activation();
        cx.update(|window, cx| picker.read(cx).focus[1].clone().focus(window, cx));
        picker.read_with(cx, |p, _| assert_eq!(p.color().coords[2], Some(150.0)));
        cx.simulate_keystrokes("right");
        picker.read_with(cx, |p, _| assert_eq!(p.value(), "oklch(0.7 0.1 151)"));
        cx.simulate_keystrokes("end");
        let tree = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        let tree: String = tree.chars().filter(|ch| !ch.is_whitespace()).collect();
        assert!(tree.contains(r#""label":"pink""#), "{tree}");
    }

    #[gpui::test]
    fn locked_controls_keep_color_and_read_only_area_keeps_focus(cx: &mut TestAppContext) {
        let red = parse_color("red").unwrap();
        let green = parse_color("lime").unwrap();
        let (picker, cx) =
            cx.add_window_view(|_, cx| ColorPicker::new(red, ColorPickerSpace::Hsv, cx));
        picker.update(cx, |p, cx| p.set_swatches(vec![green], cx));
        for disabled in [false, true] {
            picker.update(cx, |p, cx| {
                p.set_read_only(!disabled, cx);
                p.set_disabled(disabled, cx);
            });
            let area = cx.debug_bounds("color-area").unwrap().center();
            let swatch = cx.debug_bounds("color-swatch-0").unwrap().center();
            let modifiers = gpui::Modifiers::default();
            cx.simulate_mouse_down(area, MouseButton::Left, modifiers);
            cx.simulate_mouse_up(area, MouseButton::Left, modifiers);
            if !disabled {
                cx.update(|window, cx| assert!(picker.read(cx).focus[0].is_focused(window)));
            }
            cx.simulate_keystrokes("end");
            cx.simulate_mouse_down(swatch, MouseButton::Left, modifiers);
            cx.simulate_mouse_up(swatch, MouseButton::Left, modifiers);
            picker.read_with(cx, |p, _| assert_eq!(p.value(), "#ff0000"));
        }
        picker.update(cx, |p, cx| p.set_disabled(false, cx));
        let swatch = cx.debug_bounds("color-swatch-0").unwrap().center();
        let modifiers = gpui::Modifiers::default();
        cx.simulate_mouse_down(swatch, MouseButton::Left, modifiers);
        cx.simulate_mouse_up(swatch, MouseButton::Left, modifiers);
        picker.read_with(cx, |p, _| assert_eq!(p.value(), "#00ff00"));
    }

    #[gpui::test]
    fn area_end_previews_and_commits_a_fitted_color(cx: &mut TestAppContext) {
        let source = parse_color("oklch(0.7 0.1 150)").unwrap();
        let (picker, cx) =
            cx.add_window_view(|_, cx| ColorPicker::new(source, ColorPickerSpace::Oklch, cx));
        let changes = Rc::new(std::cell::RefCell::new(Vec::new()));
        let commits = Rc::new(std::cell::RefCell::new(Vec::new()));
        let _subscriptions = cx.update(|_, cx| {
            let changes = changes.clone();
            let commits = commits.clone();
            (
                cx.subscribe(&picker, move |_, change: &ColorChanged, _| {
                    changes.borrow_mut().push(change.clone());
                }),
                cx.subscribe(&picker, move |_, commit: &ColorCommitted, _| {
                    commits.borrow_mut().push(commit.0.clone());
                }),
            )
        });
        cx.update(|window, cx| picker.read(cx).focus[0].clone().focus(window, cx));
        let keystroke = gpui::Keystroke::parse("end").unwrap();
        cx.simulate_event(KeyDownEvent {
            keystroke: keystroke.clone(),
            is_held: false,
            prefer_character_input: false,
        });
        picker.read_with(cx, |p, _| {
            assert_eq!(p.color().coords[1], Some(0.4));
            assert!(is_in_gamut(
                parse_color(&p.value()).unwrap(),
                ColorGamut::Srgb
            ));
        });
        assert!(commits.borrow().is_empty());
        cx.simulate_event(KeyUpEvent { keystroke });
        assert_eq!(changes.borrow().len(), 1);
        assert_eq!(*changes.borrow(), *commits.borrow());
        picker.read_with(cx, |p, _| {
            assert!(is_in_gamut(p.color(), ColorGamut::Srgb));
            assert_ne!(p.color().coords[1], Some(0.4));
        });
    }

    #[gpui::test]
    fn area_end_keeps_wide_color_with_gamut_disabled(cx: &mut TestAppContext) {
        let source = parse_color("oklch(0.7 0.1 150)").unwrap();
        let (picker, cx) =
            cx.add_window_view(|_, cx| ColorPicker::new(source, ColorPickerSpace::Oklch, cx));
        picker.update(cx, |p, cx| p.set_output(None, None, cx));
        cx.update(|window, cx| picker.read(cx).focus[0].clone().focus(window, cx));
        cx.simulate_keystrokes("end");
        picker.read_with(cx, |p, _| {
            assert_eq!(p.value(), "oklch(0.7 0.4 150)");
            assert_eq!(p.color().coords[1], Some(0.4));
        });
    }

    #[gpui::test]
    fn repeated_thumb_keys_commit_once_on_release_or_blur(cx: &mut TestAppContext) {
        let (picker, cx) = cx.add_window_view(|_, cx| {
            ColorPicker::new(parse_color("#3366cc").unwrap(), ColorPickerSpace::Hsv, cx)
        });
        let commits = Rc::new(std::cell::RefCell::new(Vec::new()));
        let _subscription = cx.update(|_, cx| {
            let commits = commits.clone();
            cx.subscribe(&picker, move |_, commit: &ColorCommitted, _| {
                commits.borrow_mut().push(commit.0.value.clone());
            })
        });
        cx.update(|window, cx| {
            window.activate_window();
            window.draw(cx).clear(cx);
        });
        cx.run_until_parked();
        for (surface, blur) in [(0, false), (0, true), (1, false), (1, true)] {
            commits.borrow_mut().clear();
            cx.update(|window, cx| {
                picker.read(cx).focus[surface].clone().focus(window, cx);
                window.draw(cx).clear(cx);
            });
            let key = gpui::Keystroke::parse("right").unwrap();
            for is_held in [false, true, true] {
                cx.simulate_event(KeyDownEvent {
                    keystroke: key.clone(),
                    is_held,
                    prefer_character_input: false,
                });
            }
            assert!(commits.borrow().is_empty());
            if blur {
                cx.update(|window, cx| {
                    picker.read(cx).fields[0].clone().focus(window, cx);
                    window.draw(cx).clear(cx);
                });
                assert_eq!(commits.borrow().len(), 1);
            }
            for _ in 0..2 {
                cx.simulate_event(KeyUpEvent {
                    keystroke: key.clone(),
                });
            }
            picker.read_with(cx, |p, _| assert_eq!(*commits.borrow(), [p.value()]));
        }
    }

    #[gpui::test]
    fn locking_a_drag_commits_once_and_freezes_both_surfaces(cx: &mut TestAppContext) {
        let (picker, cx) = cx.add_window_view(|_, cx| {
            ColorPicker::new(parse_color("red").unwrap(), ColorPickerSpace::Hsv, cx)
        });
        let commits = Rc::new(std::cell::RefCell::new(Vec::new()));
        let _subscription = cx.update(|_, cx| {
            let commits = commits.clone();
            cx.subscribe(&picker, move |_, commit: &ColorCommitted, _| {
                commits.borrow_mut().push(commit.0.value.clone());
            })
        });
        for selector in ["color-area", "color-slider"] {
            picker.update(cx, |p, cx| p.set_read_only(false, cx));
            commits.borrow_mut().clear();
            let bounds = cx.debug_bounds(selector).unwrap();
            let start = bounds.center();
            let reached = start - point(bounds.size.width / 4., px(0.0));
            let modifiers = gpui::Modifiers::default();
            cx.simulate_mouse_down(start, MouseButton::Left, modifiers);
            cx.simulate_mouse_move(reached, MouseButton::Left, modifiers);
            let value = picker.read_with(cx, |p, _| p.value());
            assert!(commits.borrow().is_empty());
            picker.update(cx, |p, cx| p.set_read_only(true, cx));
            cx.simulate_mouse_move(start, MouseButton::Left, modifiers);
            cx.simulate_mouse_up(start, MouseButton::Left, modifiers);
            picker.read_with(cx, |p, _| assert_eq!(p.value(), value));
            assert_eq!(*commits.borrow(), [value]);
        }
    }

    #[gpui::test]
    fn css_field_holds_text_until_enter_and_restores_invalid_text(cx: &mut TestAppContext) {
        let (picker, cx) = cx.add_window_view(|_, cx| {
            ColorPicker::new(parse_color("black").unwrap(), ColorPickerSpace::Hsv, cx)
        });
        let commits = Rc::new(std::cell::RefCell::new(Vec::new()));
        let _subscription = cx.update(|_, cx| {
            let commits = commits.clone();
            cx.subscribe(&picker, move |_, commit: &ColorCommitted, _| {
                commits.borrow_mut().push(commit.0.value.clone());
            })
        });
        cx.update(|window, cx| picker.read(cx).fields[0].clone().focus(window, cx));
        for (draft, before) in [("rebeccapurple", "#000000"), ("pinkish", "#663399")] {
            cx.write_to_clipboard(ClipboardItem::new_string(draft.into()));
            cx.simulate_keystrokes("ctrl-v");
            picker.read_with(cx, |p, _| {
                assert_eq!(p.draft.as_ref().unwrap().text, draft);
                assert_eq!(p.value(), before);
            });
            cx.simulate_keystrokes("enter");
            picker.read_with(cx, |p, _| {
                assert!(p.draft.is_none());
                assert_eq!(p.field_text(Field::Css), "#663399");
            });
        }
        assert_eq!(*commits.borrow(), ["#663399"]);
    }

    #[gpui::test]
    fn controlled_slider_repeats_from_the_owned_value_and_commits_the_proposal(
        cx: &mut TestAppContext,
    ) {
        let (picker, cx) = cx.add_window_view(|_, cx| {
            ColorPicker::new(parse_color("red").unwrap(), ColorPickerSpace::Hsv, cx)
        });
        picker.update(cx, |p, cx| p.set_controlled_value(Some("#ff0000"), cx));
        cx.update(|window, cx| picker.read(cx).focus[1].clone().focus(window, cx));
        let changes = Rc::new(std::cell::RefCell::new(Vec::new()));
        let commits = Rc::new(std::cell::RefCell::new(Vec::new()));
        let _subscriptions = cx.update(|_, cx| {
            let changes = changes.clone();
            let commits = commits.clone();
            (
                cx.subscribe(&picker, move |_, change: &ColorChanged, _| {
                    changes.borrow_mut().push(change.value.clone());
                }),
                cx.subscribe(&picker, move |_, commit: &ColorCommitted, _| {
                    commits.borrow_mut().push(commit.0.value.clone());
                }),
            )
        });
        let keystroke = gpui::Keystroke::parse("pageup").unwrap();
        for is_held in [false, true] {
            cx.simulate_event(KeyDownEvent {
                keystroke: keystroke.clone(),
                is_held,
                prefer_character_input: false,
            });
        }
        assert_eq!(*changes.borrow(), ["#ff9900", "#ff9900"]);
        picker.read_with(cx, |p, _| {
            assert_eq!(p.value(), "#ff0000");
            assert_eq!(p.output(p.preview_color()), "#ff0000");
            assert_eq!(p.color().coords[0], Some(0.0));
        });
        cx.simulate_event(KeyUpEvent { keystroke });
        assert_eq!(*commits.borrow(), ["#ff9900"]);
        picker.update(cx, |p, cx| p.set_controlled_value(Some("#ff9900"), cx));
        picker.read_with(cx, |p, _| {
            assert_eq!(p.color().coords[0], Some(36.0));
            assert_eq!(p.output(p.preview_color()), "#ff9900");
        });
    }

    #[gpui::test]
    fn controlled_gray_echo_preserves_hue(cx: &mut TestAppContext) {
        let (picker, cx) = cx.add_window_view(|_, cx| {
            ColorPicker::new(parse_color("#bf8040").unwrap(), ColorPickerSpace::Hsv, cx)
        });
        picker.update(cx, |p, cx| p.set_controlled_value(Some("#bf8040"), cx));
        cx.update(|window, cx| picker.read(cx).focus[0].clone().focus(window, cx));
        cx.simulate_keystrokes("home");
        picker.update(cx, |p, cx| {
            assert_eq!(p.value(), "#bf8040");
            p.set_controlled_value(Some("#bfbfbf"), cx);
            assert!(p.color().coords[0].is_some());
        });
        cx.simulate_keystrokes("end");
        picker.read_with(cx, |p, _| {
            assert_eq!(p.output(p.proposed_color.unwrap()), "#bf6000");
        });
    }

    #[gpui::test]
    fn canceled_color_change_keeps_value_and_thumb(cx: &mut TestAppContext) {
        let input = "hsl(120 100% 50%)";
        let (picker, cx) = cx.add_window_view(|_, cx| {
            ColorPicker::new(parse_color(input).unwrap(), ColorPickerSpace::Hsv, cx)
                .with_change_filter(|_| false)
        });
        picker.update(cx, |p, cx| {
            p.set_controlled_value(Some(input), cx);
            assert!(crate::agent::Control::apply(p, "setValue", &["red".into()], cx).is_err());
        });
        cx.update(|window, cx| picker.read(cx).focus[1].clone().focus(window, cx));
        cx.simulate_keystrokes("end");
        picker.read_with(cx, |p, _| {
            assert_eq!(p.value(), input);
            assert_eq!(p.color().coords[0], Some(120.0));
        });
    }

    #[gpui::test]
    fn channel_field_edits_red_in_byte_units(cx: &mut TestAppContext) {
        let (picker, cx) = cx.add_window_view(|_, cx| {
            ColorPicker::new(
                parse_color("rgb(10 20 30)").unwrap(),
                ColorPickerSpace::Srgb,
                cx,
            )
        });
        cx.update(|window, cx| picker.read(cx).fields[1].clone().focus(window, cx));
        picker.read_with(cx, |p, _| {
            assert_eq!(p.field_text(Field::Channel(Red)), "10")
        });
        cx.write_to_clipboard(ClipboardItem::new_string("255".into()));
        cx.simulate_keystrokes("ctrl-v enter");
        picker.read_with(cx, |p, _| assert_eq!(p.value(), "rgb(255 20 30)"));
    }

    #[gpui::test]
    fn slider_arrows_shift_and_end_use_channel_steps(cx: &mut TestAppContext) {
        let (picker, cx) = cx.add_window_view(|_, cx| {
            ColorPicker::new(
                parse_color("hsl(10 100% 50%)").unwrap(),
                ColorPickerSpace::Hsv,
                cx,
            )
        });
        cx.update(|window, cx| picker.read(cx).focus[1].clone().focus(window, cx));
        for (key, hue) in [("right", 11.0), ("shift-up", 21.0), ("end", 360.0)] {
            cx.simulate_keystrokes(key);
            picker.read_with(cx, |p, _| assert_eq!(p.color().coords[0], Some(hue)));
        }
    }

    #[gpui::test]
    fn screen_pick_commits_once_and_reset_cancels_a_late_result(cx: &mut TestAppContext) {
        let (picker, cx) = cx.add_window_view(|_, cx| {
            ColorPicker::new(parse_color("red").unwrap(), ColorPickerSpace::Hsv, cx)
                .with_eyedropper(|| async { parse_color("blue") })
        });
        let commits = Rc::new(Cell::new(0));
        let count = commits.clone();
        let _subscription = cx.update(|_, cx| {
            cx.subscribe(&picker, move |_, _: &ColorCommitted, _| {
                count.set(count.get() + 1)
            })
        });
        picker.update(cx, |p, cx| {
            assert!(p.pick_screen_color(cx));
            assert!(!p.pick_screen_color(cx));
            p.reset(cx);
        });
        cx.run_until_parked();
        assert_eq!(commits.get(), 0);
        picker.update(cx, |p, cx| assert!(p.pick_screen_color(cx)));
        cx.run_until_parked();
        assert_eq!(commits.get(), 1);
        picker.read_with(cx, |p, _| assert_eq!(p.value(), "#0000ff"));
    }

    #[gpui::test]
    fn locked_picker_submits_read_only_value_and_resets_the_original_color(
        cx: &mut TestAppContext,
    ) {
        let (picker, cx) = cx.add_window_view(|_, cx| {
            ColorPicker::new(parse_color("red").unwrap(), ColorPickerSpace::Hsv, cx)
        });
        picker.update(cx, |picker, cx| {
            assert!(
                picker
                    .apply("setValue", &[json!("not a color")], cx)
                    .is_err()
            );
            assert!(picker.apply("setValue", &[json!("blue")], cx).is_ok());
            picker.set_read_only(true, cx);
            assert!(picker.inspect().actions.is_empty());
            assert!(picker.apply("setValue", &[json!("lime")], cx).is_err());
            assert_eq!(
                picker.form_values(),
                vec![FormValue::Text("#0000ff".into())]
            );
            picker.set_disabled(true, cx);
            assert!(picker.form_values().is_empty());
            picker.reset(cx);
            assert_eq!(picker.inspect().value, json!("#ff0000"));
        });
    }

    #[gpui::test]
    fn field_disabled_color_picker_blocks_focus_agent_and_submission(cx: &mut TestAppContext) {
        let (control, cx) = cx.add_window_view(|_, cx| {
            ColorPicker::new(parse_color("red").unwrap(), ColorPickerSpace::Hsv, cx)
        });
        cx.update(|window, cx| {
            control.update(cx, |control, cx| control.on_label_press(window, cx))
        });
        cx.update(|window, cx| assert!(control.read(cx).focus_handle(cx).is_focused(window)));
        control.update(cx, |control, cx| {
            control.set_field_disabled(true, cx);
            assert!(control.inspect().actions.is_empty());
            assert!(!control.inspect().editing);
            assert!(control.restore(&json!("blue"), cx).is_err());
            assert!(control.form_values().is_empty());
            assert!(control.violations().is_empty());
            control.set_disabled(true, cx);
            control.set_field_disabled(false, cx);
            assert!(control.form_values().is_empty());
            control.set_disabled(false, cx);
            control.set_field_disabled(true, cx);
            control.set_disabled(true, cx);
            control.set_disabled(false, cx);
            assert!(control.form_values().is_empty());
        });
        cx.simulate_keystrokes("tab right");
        cx.update(|window, cx| {
            control.update(cx, |control, cx| {
                control.on_label_press(window, cx);
                assert!(!control.focus_handle(cx).is_focused(window));
                control.set_field_disabled(false, cx);
                assert_eq!(control.form_values(), [FormValue::Text("#ff0000".into())]);
            })
        });
    }
}
