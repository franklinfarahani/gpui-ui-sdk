use crate::shared::styles;
use gpui::{App, Context, Entity, Render, SharedString, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    button::Button,
    color::{
        Color, ColorFormat, ColorGamut, ColorMixOptions, ColorSpace, contrast_ratio, convert_color,
        format_color, is_in_gamut, mix_color, parse_color, to_gamut,
    },
    field::{Field, FieldLabel},
    input::Input,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Example {
    Formats,
    Mix,
    Contrast,
}

struct ColorDemo {
    kind: Example,
    inputs: [SharedString; 2],
    space: ColorSpace,
}

fn display(color: Color) -> gpui::Rgba {
    let fitted = convert_color(to_gamut(color, ColorGamut::Srgb), ColorSpace::Srgb);
    gpui::Rgba {
        r: fitted.coords[0].unwrap_or_default() as f32,
        g: fitted.coords[1].unwrap_or_default() as f32,
        b: fitted.coords[2].unwrap_or_default() as f32,
        a: fitted.alpha as f32,
    }
}

impl ColorDemo {
    fn field(&self, index: usize, label: &'static str, cx: &mut Context<Self>) -> Field {
        let owner = cx.weak_entity();
        Field::new().child(FieldLabel::new().child(label)).child(
            Input::new()
                .value(self.inputs[index].clone())
                .on_value_change(move |value, _, _, cx| {
                    let _ = owner.update(cx, |this, cx| {
                        this.inputs[index] = value.clone();
                        cx.notify();
                    });
                }),
        )
    }
}

impl Render for ColorDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let mut shell = styles::stack()
            .id("color-demo")
            .debug_selector(|| "color-demo".to_owned());
        let status;
        match self.kind {
            Example::Formats => {
                shell = shell.child(self.field(0, "Color", cx));
                if let Some(color) = parse_color(&self.inputs[0]) {
                    shell = shell.child(div().h(px(45.)).rounded_md().bg(display(color)));
                    for (label, format, gamut) in [
                        ("Hex", ColorFormat::Hex, Some(ColorGamut::Srgb)),
                        ("RGB", ColorFormat::Srgb, Some(ColorGamut::Srgb)),
                        ("HSL", ColorFormat::Hsl, Some(ColorGamut::Srgb)),
                        ("OKLCH", ColorFormat::Oklch, None),
                        ("Display P3", ColorFormat::DisplayP3, Some(ColorGamut::P3)),
                    ] {
                        let fit = gamut.map_or(color, |gamut| to_gamut(color, gamut));
                        let text = format_color(fit, Some(format), Default::default());
                        shell = shell.child(
                            styles::row()
                                .child(div().w(px(85.)).child(label))
                                .child(text),
                        );
                    }
                    status = if is_in_gamut(color, ColorGamut::Srgb) {
                        "Every screen shows this color."
                    } else if is_in_gamut(color, ColorGamut::P3) {
                        "Outside sRGB, inside P3. Hex, RGB and HSL show the closest sRGB color."
                    } else {
                        "Outside sRGB and P3. Each format shows the closest color it holds."
                    }
                    .to_owned();
                } else {
                    status = "Invalid CSS color".to_owned();
                }
            }
            Example::Mix => {
                shell = shell.child(
                    styles::row()
                        .child(self.field(0, "From", cx))
                        .child(self.field(1, "To", cx)),
                );
                shell = shell.child(
                    styles::row().children(
                        [
                            ("sRGB", ColorSpace::Srgb),
                            ("OKLab", ColorSpace::Oklab),
                            ("OKLCH", ColorSpace::Oklch),
                        ]
                        .map(|(label, space)| {
                            styles::button(Button::new(), self.space == space)
                                .aria_label(label)
                                .child(label)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.space = space;
                                    cx.notify();
                                }))
                        }),
                    ),
                );
                if let (Some(first), Some(second)) =
                    (parse_color(&self.inputs[0]), parse_color(&self.inputs[1]))
                {
                    shell = shell.child(styles::row().children((0..=6).map(|index| {
                        let mixed = mix_color(
                            first,
                            second,
                            f64::from(index) / 6.,
                            ColorMixOptions {
                                space: self.space,
                                ..Default::default()
                            },
                        );
                        let label = format_color(mixed, Some(ColorFormat::Hex), Default::default());
                        div()
                            .id(("mix", index as usize))
                            .role(gpui::Role::Label)
                            .aria_label(label)
                            .flex_1()
                            .h(px(52.))
                            .rounded_md()
                            .border_1()
                            .border_color(colors.line)
                            .bg(display(mixed))
                    })));
                    status = format!("Mixing in {:?}", self.space);
                } else {
                    status = "Enter two valid CSS colors".to_owned();
                }
            }
            Example::Contrast => {
                shell = shell.child(
                    styles::row()
                        .child(self.field(0, "Text", cx))
                        .child(self.field(1, "Background", cx)),
                );
                if let (Some(text), Some(background)) =
                    (parse_color(&self.inputs[0]), parse_color(&self.inputs[1]))
                {
                    let ratio = contrast_ratio(text, background);
                    shell = shell.child(
                        div()
                            .rounded_md()
                            .px_2()
                            .py_1()
                            .bg(display(background))
                            .text_color(display(text))
                            .child(div().text_xl().child("Sample text"))
                            .child("The quick brown fox"),
                    );
                    let verdict = if ratio >= 4.5 {
                        "Passes for all text"
                    } else if ratio >= 3. {
                        "Passes for large text only"
                    } else {
                        "Fails for normal and large text"
                    };
                    status = format!("{ratio:.2}:1 · {verdict}");
                } else {
                    status = "Enter two valid CSS colors".to_owned();
                }
            }
        }
        shell.child(
            div()
                .id("color-status")
                .role(gpui::Role::Status)
                .aria_label(status.clone())
                .child(status),
        )
    }
}

pub(crate) fn open(kind: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |_, _| ColorDemo {
        kind,
        inputs: match kind {
            Example::Formats => ["oklch(0.7 0.25 150)".into(), SharedString::default()],
            Example::Mix => ["#2563eb".into(), "#facc15".into()],
            Example::Contrast => ["#8a8a8a".into(), "#ffffff".into()],
        },
        space: ColorSpace::Oklab,
    })
}
