//! The look of the demos, in place of upstream's `examples/styles` and
//! `select.css`. The SDK's parts have no style, so a demo passes each one
//! through a function here: `SelectTrigger::new().map(styles::trigger)`.

use crate::theme::Palette;
use gpui::{
    App, BoxShadow, Div, Entity, Rgba, SharedString, StyleRefinement, Window, div, hsla,
    prelude::{FluentBuilder, *},
    px, rgb, svg,
};
use gpui_ui_sdk::{
    button::Button,
    checkbox::{Checkbox, CheckboxIndicator},
    field::{Field, FieldDescription, FieldError, FieldLabel},
    label::Label,
    select::*,
};
use std::cell::Cell;

/// The colors in `tokens.css`.
#[derive(Clone, Copy)]
pub(crate) struct Colors {
    pub ink: Rgba,
    pub paper: Rgba,
    pub surface_1: Rgba,
    pub surface_2: Rgba,
    pub line: Rgba,
    pub input_edge: Rgba,
    focus_ring: Rgba,
    pub(crate) option_fill: Rgba,
    pub(crate) line_faint: Rgba,
    line_disabled: Rgba,
    pub danger: Rgba,
    pub tint: Rgba,
    pub muted: Rgba,
}

thread_local!(static DARK: Cell<bool> = const { Cell::new(false) });

/// Picks light or dark for the rest of the frame, as the page around the demo
/// does. Style functions have no `cx`, as CSS has none.
pub(crate) fn begin_frame(cx: &App) {
    DARK.set(Palette::get(cx).background & 0xff < 0x80);
}

pub(crate) fn colors() -> Colors {
    colors_for(DARK.get())
}

fn colors_for(dark: bool) -> Colors {
    let pick = |light, night| rgb(if dark { night } else { light });
    Colors {
        ink: pick(0x171717, 0xdedcd7),
        paper: pick(0xffffff, 0x141413),
        surface_1: pick(0xffffff, 0x1a1a19),
        surface_2: pick(0xffffff, 0x212120),
        line: pick(0xa2a2a0, 0x6f6e6b),
        input_edge: pick(0x777774, 0x82827f),
        focus_ring: pick(0x545452, 0xdddcd7),
        option_fill: pick(0xe9e9e6, 0x30302d),
        line_faint: pick(0xe2e2e0, 0x3a3937),
        line_disabled: pick(0xa8a8a6, 0x5f5e5b),
        danger: pick(0xd60020, 0xec7a72),
        tint: pick(0xf4f4f3, 0x262625),
        muted: pick(0x6f6f6c, 0x9a9893),
    }
}

// CSS blurs by half the radius it is given, and GPUI by all of it.
fn shadow(y: f32, blur: f32, spread: f32, alpha: f32) -> BoxShadow {
    BoxShadow::new(px(0.), px(y), hsla(0., 0., 0.09, alpha))
        .blur_radius(px(blur / 2.))
        .spread_radius(px(spread))
}

/// A 24-unit path in the color of the text around it.
#[derive(IntoElement)]
pub(crate) struct Icon(pub(crate) &'static str, pub(crate) f32);

impl RenderOnce for Icon {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        let data = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="{}"/></svg>"#,
            self.0
        );
        svg()
            .data(data.as_bytes())
            .flex_none()
            .size(px(self.1))
            .text_color(window.text_style().color)
    }
}

pub(crate) fn check_icon() -> Icon {
    Icon("M20 6 9 17l-5-5", 14.)
}
pub(crate) fn minus_icon() -> Icon {
    Icon("M5 12h14", 14.)
}
pub(crate) fn x_icon() -> Icon {
    Icon("M18 6 6 18M6 6l12 12", 14.)
}
pub(crate) fn chevron_down_icon() -> Icon {
    Icon("m6 9 6 6 6-6", 16.)
}
pub(crate) fn chevron_up_icon() -> Icon {
    Icon("m18 15-6-6-6 6", 16.)
}
pub(crate) fn text_align_start_icon() -> Icon {
    Icon("M21 5H3M15 12H3M17 19H3", 14.)
}
pub(crate) fn text_align_center_icon() -> Icon {
    Icon("M21 5H3M17 12H7M19 19H5", 14.)
}
pub(crate) fn text_align_end_icon() -> Icon {
    Icon("M21 5H3M21 12H9M21 19H7", 14.)
}

pub(crate) fn stack() -> Div {
    div().w_full().flex().flex_col().gap_3()
}

pub(crate) fn row() -> Div {
    div().flex().items_center().gap_2()
}

/// The fixed, centered surface used by dialog examples. The dialog preset
/// leaves placement to its author, and a deferred GPUI child keeps its layout.
pub(crate) fn centered_dialog(
    content: gpui::AnyElement,
    window: &Window,
) -> impl IntoElement + use<> {
    let viewport = window.viewport_size();
    gpui::anchored().position(gpui::Point::default()).child(
        div()
            .w(viewport.width)
            .h(viewport.height)
            .p_4()
            .flex()
            .items_center()
            .justify_center()
            .child(content),
    )
}

pub(crate) fn hint() -> Div {
    div().text_size(px(13.)).text_color(colors().muted)
}

pub(crate) fn field(field: Field) -> Field {
    field.w_full().flex().flex_col().gap_2()
}

pub(crate) fn field_label(label: FieldLabel) -> FieldLabel {
    label
        .font_weight(gpui::FontWeight::MEDIUM)
        .with_state(|label, state| {
            label.when(state.disabled, |label| {
                label.text_color(colors().line_disabled)
            })
        })
}

pub(crate) fn field_description(description: FieldDescription) -> FieldDescription {
    description.text_size(px(13.)).text_color(colors().muted)
}

pub(crate) fn field_error(error: FieldError) -> FieldError {
    error.text_size(px(13.)).text_color(colors().danger)
}

/// `button` in `base.css`, plain or `data-variant="solid"`.
pub(crate) fn button(button: Button, solid: bool) -> Button {
    let c = colors();
    button
        .h(px(34.))
        .px(px(14.))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap_2()
        .rounded(px(8.))
        .font_weight(gpui::FontWeight::MEDIUM)
        .map(|button| {
            if solid {
                button.bg(c.ink).text_color(c.paper)
            } else {
                button
                    .bg(c.surface_1)
                    .text_color(c.ink)
                    .border_1()
                    .border_color(c.ink)
            }
        })
}

/// `checkbox.css`.
pub(crate) fn checkbox(checkbox: Checkbox) -> Checkbox {
    let c = colors();
    checkbox
        .size(px(16.))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .border_1()
        .text_color(c.paper)
        .with_state(move |checkbox, state| {
            let on = state.checked || state.indeterminate;
            checkbox
                .border_color(if on { c.ink } else { c.line })
                .bg(if on { c.ink } else { c.surface_1 })
        })
}

pub(crate) fn checkbox_indicator(indicator: CheckboxIndicator) -> CheckboxIndicator {
    indicator.flex().items_center().justify_center()
}

/// A `label` around a checkbox and its text.
pub(crate) fn check_label(label: Label) -> Label {
    label.flex().items_center().gap_2()
}

pub(crate) fn trigger(trigger: SelectTrigger) -> SelectTrigger {
    let c = colors();
    trigger
        .h(px(34.))
        .w_full()
        .min_w(px(192.))
        .pl(px(9.))
        .pr(px(7.))
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .rounded(px(8.))
        .border_1()
        .bg(c.surface_1)
        .focus_visible(search_focus)
        .with_state(move |trigger, state| {
            if state.disabled {
                trigger
                    .border_color(c.line_faint)
                    .text_color(c.line_disabled)
            } else if state.read_only {
                trigger.border_color(c.input_edge)
            } else {
                trigger
                    .border_color(if state.invalid {
                        c.danger
                    } else {
                        c.input_edge
                    })
                    .shadow(vec![shadow(2., 3., -1., 0.16)])
                    .hover(|style| style.bg(c.tint))
            }
        })
}

/// The chevron at the trigger's end.
pub(crate) fn trigger_icon() -> Div {
    div().text_color(colors().muted).child(chevron_down_icon())
}

pub(crate) fn value(value: SelectValue) -> SelectValue {
    value
        .flex_1()
        .min_w_0()
        .truncate()
        .with_state(|value, state| {
            value.when(state.placeholder && !state.disabled, |value| {
                value.text_color(colors().muted)
            })
        })
}

pub(crate) fn value_icon(icon: SelectValueIcon) -> SelectValueIcon {
    icon.text_color(colors().muted)
}

fn surface(content: SelectContent) -> SelectContent {
    let c = colors();
    content
        .p(px(4.))
        .flex()
        .flex_col()
        .rounded(px(12.))
        .border_1()
        .border_color(c.line)
        .bg(c.surface_2)
        .text_color(c.ink)
        .shadow(vec![shadow(2., 4., -1., 0.06), shadow(9., 22., -6., 0.16)])
        .scroll_padding(px(32.))
        .with_state(|content, state| {
            content
                .min_w(state.geometry.anchor.width.max(px(160.)))
                .max_h(state.geometry.available.height.min(px(320.)))
        })
}

/// A popup that scrolls.
pub(crate) fn content(content: SelectContent) -> SelectContent {
    surface(content).overflow_y_scroll()
}

/// A popup around a `SelectList`, which scrolls instead.
pub(crate) fn content_with_list(content: SelectContent) -> SelectContent {
    surface(content).gap_1().overflow_hidden()
}

pub(crate) fn list(list: SelectList) -> SelectList {
    list.min_h_0().flex().flex_col().overflow_y_scroll()
}

pub(crate) fn input(input: SelectInput) -> SelectInput {
    let c = colors();
    input
        .flex_none()
        .h(px(34.))
        .px(px(9.))
        .flex()
        .items_center()
        .rounded(px(8.))
        .border_1()
        .border_color(c.ink)
        .bg(c.surface_1)
}

/// Gives a focused search editor an opaque ring with two pixels of spread.
pub(crate) fn search_focus(style: StyleRefinement) -> StyleRefinement {
    let ring = colors().focus_ring;
    style.shadow(vec![
        BoxShadow::new(px(0.), px(0.), ring.into()).spread_radius(px(2.)),
    ])
}

/// Reserves the same border space for regular and highlighted search options.
pub(crate) fn search_option<P: Styled + FluentBuilder>(row: P, highlighted: bool) -> P {
    let c = colors();
    row.border_1()
        .border_color(if highlighted {
            c.focus_ring.into()
        } else {
            gpui::transparent_black()
        })
        .when(highlighted, |row| row.bg(c.option_fill).text_color(c.ink))
}

fn option<P: Styled + FluentBuilder>(option: P, highlighted: bool, disabled: bool) -> P {
    let c = colors();
    search_option(
        option
            .relative()
            .flex_none()
            .min_h(px(32.))
            .flex()
            .items_center()
            .gap_2()
            .py(px(5.))
            .pl(px(9.))
            .pr(px(29.))
            .rounded(px(7.)),
        highlighted,
    )
    .when(disabled, |option| option.text_color(c.line_disabled))
}

pub(crate) fn item(item: SelectItem) -> SelectItem {
    item.mt(px(1.))
        .with_state(|item, state| option(item, state.highlighted, state.disabled))
}

pub(crate) fn select_all(all: SelectSelectAll) -> SelectSelectAll {
    all.with_state(|all, state| option(all, state.highlighted, state.disabled))
}

pub(crate) fn item_indicator(indicator: SelectItemIndicator) -> SelectItemIndicator {
    indicator.absolute().right(px(9.))
}

/// The select-all option's check or dash, where an item has its indicator.
pub(crate) fn select_all_icon(icon: Icon) -> Div {
    div().absolute().right(px(9.)).child(icon)
}

pub(crate) fn item_icon(icon: SelectItemIcon) -> SelectItemIcon {
    icon.with_state(|icon, state| {
        icon.when(!state.highlighted, |icon| icon.text_color(colors().muted))
    })
}

/// Shows the text that matched the search stronger than the rest.
pub(crate) fn item_text(text: SelectItemText) -> SelectItemText {
    text.flex().with_state(|text, state| {
        let c = colors();
        text.when(state.matched && !state.highlighted, |text| {
            text.text_color(c.muted)
        })
        .children(state.segments.iter().map(|(segment, matched)| {
            div()
                .when(*matched, |d| {
                    d.text_color(c.ink).font_weight(gpui::FontWeight::SEMIBOLD)
                })
                .child(segment.clone())
        }))
    })
}

pub(crate) fn group(group: SelectGroup) -> SelectGroup {
    group.flex_none().flex().flex_col()
}

pub(crate) fn group_label(label: SelectGroupLabel) -> SelectGroupLabel {
    label
        .pt_2()
        .px(px(10.))
        .pb_1()
        .text_size(px(10.))
        .line_height(px(14.))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(colors().line)
}

pub(crate) fn separator(separator: SelectSeparator) -> SelectSeparator {
    separator
        .flex_none()
        .h(px(1.))
        .my_1()
        .mx(px(-4.))
        .bg(colors().line_faint)
}

pub(crate) fn empty(empty: SelectEmpty) -> SelectEmpty {
    empty
        .px_2()
        .py_3()
        .flex()
        .justify_center()
        .text_size(px(13.))
        .text_color(colors().muted)
}

pub(crate) fn status(status: SelectStatus) -> SelectStatus {
    status
        .px(px(10.))
        .py(px(6.))
        .text_size(px(13.))
        .text_color(colors().muted)
}

pub(crate) fn clear(clear: SelectClear) -> SelectClear {
    let c = colors();
    clear
        .absolute()
        .right(px(32.))
        .top(px(5.))
        .size(px(24.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(5.))
        .text_color(c.muted)
        .hover(|style| style.bg(c.tint).text_color(c.ink))
}

pub(crate) fn scroll_up_arrow(arrow: SelectScrollUpArrow) -> SelectScrollUpArrow {
    arrow
        .flex_none()
        .flex()
        .justify_center()
        .text_color(colors().muted)
}

pub(crate) fn scroll_down_arrow(arrow: SelectScrollDownArrow) -> SelectScrollDownArrow {
    arrow
        .flex_none()
        .flex()
        .justify_center()
        .text_color(colors().muted)
}

/// Demo select linked to an application field.
pub(crate) fn select_control(
    label: &'static str,
    options: &'static [&'static str],
    selection: Entity<SharedString>,
    cx: &App,
) -> impl IntoElement + use<> {
    Select::new()
        .id(label)
        .value(Some(selection.read(cx).clone()))
        .on_value_change(move |next, _, _, cx| {
            if let Some(next) = next {
                selection.write(cx, next.clone());
            }
        })
        .child(SelectLabel::new().child(label))
        .child(
            SelectTrigger::new()
                .map(trigger)
                .child(SelectValue::new().map(value))
                .child(trigger_icon()),
        )
        .child(
            SelectContent::new()
                .map(content)
                .children(options.iter().map(|option| {
                    SelectItem::new(*option).map(item).child(*option).child(
                        SelectItemIndicator::new()
                            .map(item_indicator)
                            .child(check_icon()),
                    )
                })),
        )
}

#[cfg(test)]
mod contrast_tests {
    use super::*;

    fn luminance(color: Rgba) -> f64 {
        let linear = |component: f32| {
            let component = f64::from(component);
            if component <= 0.04045 {
                component / 12.92
            } else {
                ((component + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
    }

    fn contrast(left: Rgba, right: Rgba) -> f64 {
        let left = luminance(left);
        let right = luminance(right);
        (left.max(right) + 0.05) / (left.min(right) + 0.05)
    }

    #[test]
    fn search_edges_and_focus_rings_reach_three_to_one_in_both_palettes() {
        for (dark, palette) in [(false, Palette::LIGHT), (true, Palette::DARK)] {
            let c = colors_for(dark);
            for edge in [c.input_edge, c.focus_ring] {
                for background in [rgb(palette.background), c.paper, c.surface_1, c.surface_2] {
                    assert!(
                        contrast(edge, background) >= 3.,
                        "dark={dark}: {edge:?} on {background:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn highlighted_option_ring_and_text_contrast_with_their_fill_in_both_palettes() {
        for dark in [false, true] {
            let c = colors_for(dark);
            assert_ne!(c.paper, c.option_fill);
            assert_ne!(c.surface_2, c.option_fill);
            assert!(contrast(c.focus_ring, c.option_fill) >= 3., "dark={dark}");
            assert!(contrast(c.ink, c.option_fill) >= 4.5, "dark={dark}");
        }
    }
}
