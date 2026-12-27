use crate::shared::styles;
use gpui::{App, Context, Div, Entity, Render, Subscription, Window, div, prelude::*, rgb};
use gpui_ui_sdk::{
    button::Button,
    input::Textarea,
    preferences::{
        ColorScheme, ColorSchemeOptions, ColorSchemeValue, SystemColorScheme, create_color_scheme,
    },
    segmented_control::{SegmentedControl, SegmentedControlItem},
    storage::create_local_storage,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Example {
    Picker,
    Guide,
    Appearance,
    Editor,
    Header,
}

struct Appearance {
    example: Example,
    scheme: Entity<ColorScheme>,
    tab: usize,
    subscription: Option<Subscription>,
}

const SNIPPET: &str = "// Say hello to a guest\nfunction greet(name, hour) {\n  if (hour < 12) {\n    return `Morning, ${name}!`\n  }\n  return `Hello, ${name}!`\n}\n\ngreet(\"Maya\", 9)";
const THEME_VALUES: [(&str, ColorSchemeValue); 3] = [
    ("System", ColorSchemeValue::System),
    ("Light", ColorSchemeValue::Light),
    ("Dark", ColorSchemeValue::Dark),
];
const RECIPE_SECTIONS: [(&str, &str, [&str; 3]); 3] = [
    (
        "Recipes",
        "This Week",
        [
            "Lemon Pasta · 20 min",
            "Tomato Soup · 35 min",
            "Berry Crumble · 50 min",
        ],
    ),
    (
        "Guides",
        "Start Here",
        [
            "Knife Basics · 5 min read",
            "Stock a Pantry · 8 min read",
            "Bake Bread · 6 min read",
        ],
    ),
    (
        "Saved",
        "Saved by You",
        [
            "Garlic Bread · 15 min",
            "Green Salad · 10 min",
            "Carrot Cake",
        ],
    ),
];

impl Render for Appearance {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.subscription.is_none() {
            let view = cx.weak_entity();
            self.subscription = Some(ColorScheme::subscribe(
                &self.scheme,
                move |_, cx| {
                    let _ = view.update(cx, |_, cx| cx.notify());
                },
                cx,
            ));
        }
        let current = self.scheme.read(cx).get(cx);
        let dark = current.resolved == SystemColorScheme::Dark;
        let paper = rgb(if dark { 0x222221 } else { 0xffffff });
        let ink = rgb(if dark { 0xf7f7f2 } else { 0x202020 });
        let resolved = match current.resolved {
            SystemColorScheme::Dark => "Dark",
            SystemColorScheme::Light => "Light",
            SystemColorScheme::Unknown => "System",
        };
        let style = |panel: Div| {
            panel
                .bg(paper)
                .text_color(ink)
                .rounded_md()
                .border_1()
                .border_color(ink)
                .p_2()
        };
        let prefs = self.scheme.clone();
        let app = cx.to_async();
        let mut choices = THEME_VALUES.map(|(label, value)| {
            if value == ColorSchemeValue::System && self.example == Example::Picker {
                ("Default (System)", value)
            } else {
                (label, value)
            }
        });
        if self.example == Example::Guide {
            choices.rotate_left(1);
        }
        let picked = choices
            .iter()
            .find(|(_, value)| value == &current.value)
            .unwrap()
            .0;
        let picker = SegmentedControl::new()
            .aria_label("Color scheme")
            .value(Some(picked))
            .on_value_change(move |value, _| {
                let Some((_, scheme)) = value
                    .as_ref()
                    .and_then(|value| choices.iter().find(|(label, _)| *label == value.as_ref()))
                else {
                    return;
                };
                let scheme = *scheme;
                let prefs = prefs.clone();
                app.spawn(async move |cx| {
                    let _ = prefs.update(cx, |prefs, cx| prefs.set(scheme, Default::default(), cx));
                })
                .detach();
            })
            .flex()
            .flex_wrap()
            .children(choices.map(|(label, _)| {
                SegmentedControlItem::new(label)
                    .px_1()
                    .py_1()
                    .rounded_md()
                    .text_xs()
                    .border_1()
                    .border_color(ink)
                    .child(label)
            }));
        let preview = |label: &'static str| {
            div()
                .id(label)
                .role(gpui::Role::Status)
                .aria_label(format!("{label} · {resolved}"))
                .child(format!("{label} · {resolved}"))
        };
        style(match self.example {
            Example::Picker => styles::stack().child(preview("Preview")).child(picker),
            Example::Guide => styles::stack()
                .child("Appearance")
                .child("Pick a color scheme, or follow your system.")
                .child(picker),
            Example::Appearance => styles::stack()
                .child("Appearance")
                .child("Choose how the app looks on this device.")
                .child(picker)
                .child(preview("Current appearance")),
            Example::Editor => styles::stack()
                .child("greet.js")
                .child(picker)
                .child(
                    Textarea::new()
                        .aria_label("Code")
                        .default_value(SNIPPET)
                        .font_family(crate::shared::MONO_FONT)
                        .bg(paper)
                        .text_color(ink)
                        .text_xs()
                        .p_1()
                        .h(gpui::px(144.)),
                )
                .child(preview("Editor theme")),
            Example::Header => {
                let prefs = self.scheme.clone();
                let nav =
                    div()
                        .flex()
                        .flex_wrap()
                        .children(RECIPE_SECTIONS.iter().enumerate().map(
                            |(index, (label, _, _))| {
                                let view = cx.weak_entity();
                                styles::button(Button::new(), false).child(*label).on_click(
                                    move |_, _, cx| {
                                        let _ = view.update(cx, |this, cx| {
                                            this.tab = index;
                                            cx.notify();
                                        });
                                    },
                                )
                            },
                        ));
                let (_, heading, recipes) = RECIPE_SECTIONS[self.tab];
                styles::stack()
                    .child("Good Food")
                    .child(nav)
                    .child(
                        styles::button(Button::new(), false)
                            .aria_label("Dark Mode")
                            .child(if dark { "Light Mode" } else { "Dark Mode" })
                            .on_click(move |_, _, cx| {
                                prefs.update(cx, |prefs, cx| {
                                    prefs.set(
                                        if dark {
                                            ColorSchemeValue::Light
                                        } else {
                                            ColorSchemeValue::Dark
                                        },
                                        Default::default(),
                                        cx,
                                    )
                                });
                            }),
                    )
                    .child(heading)
                    .children(recipes)
                    .child(preview("Site theme"))
            }
        })
    }
}

pub(crate) fn open(example: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |window, cx| {
        let (default_value, key) = match example {
            Example::Guide => (ColorSchemeValue::System, Some("ui-sdk-guide-color-scheme")),
            Example::Picker => (ColorSchemeValue::System, Some("ui-sdk-color-scheme")),
            Example::Appearance => (ColorSchemeValue::System, Some("ui-sdk-app-color-scheme")),
            Example::Header => (ColorSchemeValue::System, Some("ui-sdk-site-color-scheme")),
            Example::Editor => (ColorSchemeValue::Dark, None),
        };
        let scheme = create_color_scheme(
            ColorSchemeOptions {
                default_value,
                storage: key.map(create_local_storage),
                view: Some(window),
                ..Default::default()
            },
            cx,
        );
        Appearance {
            example,
            scheme,
            tab: 0,
            subscription: None,
        }
    })
}
