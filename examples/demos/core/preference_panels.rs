use crate::shared::{log, styles};
use gpui::{App, Context, Entity, Render, Subscription, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    button::Button,
    kernel::{ChangeOptions, ChangeReason},
    preferences::{Preference, PreferenceOptions, create_preference},
    segmented_control::{SegmentedControl, SegmentedControlItem},
    storage::create_local_storage,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Example {
    Basic,
    Density,
    Reader,
    Sidebar,
    SkinTone,
}

const FILES: [(&str, &str); 4] = [
    ("Q3 roadmap.pdf", "2.4 MB"),
    ("Launch checklist.md", "12 KB"),
    ("Offsite photos", "24 items"),
    ("Brand assets.zip", "18 MB"),
];
const INVOICES: [(&str, &str, &str, &str, &str); 5] = [
    ("INV-1042", "Ana's Cafe", "Mar 4", "Paid", "$1,240.00"),
    ("INV-1043", "Leo's Books", "Mar 9", "Paid", "$386.50"),
    ("INV-1044", "Fern & Petal", "Mar 12", "Overdue", "$920.00"),
    ("INV-1045", "Hill Cycles", "Mar 18", "Sent", "$2,105.75"),
    ("INV-1046", "Mia's Dental", "Mar 22", "Draft", "$640.00"),
];
const TONES: [(&str, &str, &str); 6] = [
    ("default", "Default", "👋"),
    ("light", "Light", "👋🏻"),
    ("medium-light", "Medium light", "👋🏼"),
    ("medium", "Medium", "👋🏽"),
    ("medium-dark", "Medium dark", "👋🏾"),
    ("dark", "Dark", "👋🏿"),
];
const SIZES: [&str; 4] = ["small", "medium", "large", "x-large"];
const PAGES: [(&str, &str, [&str; 3]); 5] = [
    (
        "Home",
        "⌂",
        [
            "Good morning, Maya · Three things need you today",
            "Spring catalog · Ana left two comments",
            "Team offsite · Leo booked the cabin",
        ],
    ),
    (
        "Inbox",
        "✉",
        [
            "Ana · Notes from the photo shoot",
            "Leo · Cabin is booked for Friday",
            "Sam · Can we move the review?",
        ],
    ),
    (
        "Projects",
        "▤",
        [
            "Spring catalog · 12 of 18 tasks done",
            "Garden redesign · Waiting on samples",
            "Team offsite · Planning",
        ],
    ),
    (
        "Calendar",
        "◷",
        [
            "9:30 · Standup",
            "12:00 · Lunch with Ana",
            "15:00 · Design review",
        ],
    ),
    (
        "Settings",
        "⚙",
        [
            "Profile · Name, photo and time zone",
            "Notifications · Email and push",
            "Members · Five people",
        ],
    ),
];

struct PreferencesPanel {
    example: Example,
    main: Entity<Preference<String>>,
    secondary: Option<Entity<Preference<String>>>,
    page: usize,
    _subscriptions: Vec<Subscription>,
}

fn choice(
    label: &'static str,
    options: &[(&'static str, &'static str)],
    preference: &Entity<Preference<String>>,
    record: bool,
    cx: &mut App,
) -> SegmentedControl {
    let palette = styles::colors();
    let value = preference.read(cx).get().clone();
    let preference = preference.clone();
    let app = cx.to_async();
    SegmentedControl::new()
        .value(Some(value))
        .aria_label(label)
        .on_value_change(move |next, _| {
            let Some(next) = next.as_ref() else { return };
            let value = next.to_string();
            let preference = preference.clone();
            app.spawn(async move |cx| {
                preference.update(cx, |prefs, cx| {
                    let changed = prefs.set(value.clone(), ChangeOptions::default(), cx);
                    if record && changed {
                        log(format!("Saved the {value} view"));
                    }
                });
            })
            .detach();
        })
        .flex()
        .flex_wrap()
        .children(options.iter().map(|(value, label)| {
            SegmentedControlItem::new(*value)
                .border_1()
                .border_color(palette.line)
                .rounded_md()
                .px_1()
                .py_1()
                .text_sm()
                .child(*label)
        }))
}

impl Render for PreferencesPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let main = self.main.read(cx).get().as_str();
        let palette = styles::colors();
        let status = |name: &'static str, state: String| {
            div()
                .id(name)
                .role(gpui::Role::Status)
                .aria_label(state.clone())
                .child(state)
        };
        match self.example {
            Example::Basic => {
                let grid = main == "grid";
                styles::stack()
                    .child(choice(
                        "View",
                        &[("list", "List"), ("grid", "Grid")],
                        &self.main,
                        true,
                        cx,
                    ))
                    .child(status(
                        "preferences-view",
                        if grid {
                            "Grid view".to_owned()
                        } else {
                            "List view".to_owned()
                        },
                    ))
                    .child(
                        div()
                            .flex()
                            .gap_1()
                            .when(!grid, |d| d.flex_col())
                            .when(grid, |d| d.flex_wrap())
                            .children(FILES.map(|(name, detail)| {
                                div()
                                    .when(grid, |d| d.w(px(90.)))
                                    .border_1()
                                    .border_color(palette.line)
                                    .rounded_md()
                                    .p_1()
                                    .child(name)
                                    .child(div().text_xs().child(detail))
                            })),
                    )
            }
            Example::Density => {
                let (name, padding) = match main {
                    "compact" => ("Compact", 2.),
                    "roomy" => ("Roomy", 10.),
                    _ => ("Cozy", 5.),
                };
                styles::stack()
                    .child("Invoices")
                    .child(choice(
                        "Row density",
                        &[("compact", "Compact"), ("cozy", "Cozy"), ("roomy", "Roomy")],
                        &self.main,
                        false,
                        cx,
                    ))
                    .child(status("density-status", format!("{name} rows")))
                    .child("Invoice · Customer · Due · Status · Amount")
                    .children(INVOICES.map(|(invoice, customer, due, status, amount)| {
                        div()
                            .text_xs()
                            .py(px(padding))
                            .border_b_1()
                            .border_color(palette.line)
                            .child(format!(
                                "{invoice} · {customer} · {due} · {status} · {amount}"
                            ))
                    }))
            }
            Example::SkinTone => {
                let wave = TONES.iter().find(|(key, _, _)| *key == main).unwrap().2;
                let selected = TONES.iter().find(|(key, _, _)| *key == main).unwrap().1;
                let choices = TONES.map(|(key, label, _)| (key, label));
                styles::stack()
                    .child(
                        div()
                            .id("waving-hand")
                            .role(gpui::Role::Image)
                            .aria_label(format!("Waving hand · {selected}"))
                            .text_size(px(44.))
                            .child(wave),
                    )
                    .child(choice(
                        "Preferred default emoji skin tone",
                        &choices,
                        &self.main,
                        false,
                        cx,
                    ))
            }
            Example::Reader => {
                let text_size = SIZES.iter().position(|size| *size == main).unwrap();
                let face = self.secondary.as_ref().unwrap();
                let font = match face.read(cx).get().as_str() {
                    "sans" => crate::shared::SANS_FONT,
                    "mono" => crate::shared::MONO_FONT,
                    _ => crate::shared::SERIF_FONT,
                };
                let change = |label: &'static str, index: usize, disabled: bool| {
                    let prefs = self.main.clone();
                    styles::button(Button::new(), false)
                        .aria_label(label)
                        .child(label)
                        .disabled(disabled)
                        .on_click(move |_, _, cx| {
                            prefs.update(cx, |prefs, cx| {
                                prefs.set(SIZES[index].to_owned(), Default::default(), cx)
                            });
                        })
                };
                styles::stack()
                    .child(styles::row().child(change("Smaller Text", text_size.saturating_sub(1), text_size == 0))
                        .child(change("Larger Text", (text_size + 1).min(3), text_size == 3)))
                    .child(status("reader-size", format!("Text size: {}", SIZES[text_size])))
                    .child(choice("Typeface", &[("sans", "Sans"), ("serif", "Serif"), ("mono", "Mono")], face, false, cx))
                    .child(
                        styles::stack().font_family(font).text_size(px([12., 14., 16., 18.][text_size]))
                            .child("A Slow Morning at the Market")
                            .child("By Nora · 4 min read")
                            .child("The first stalls open before the sun clears the rooftops. Crates of pears and late plums go up on folding tables, and someone is always arguing, kindly, about the price of eggs.")
                            .child("By eight the bakery line wraps around the fountain. Nobody seems to mind the wait. It is the best place to hear what happened in town this week, and the bread is still warm."),
                    )
            }
            Example::Sidebar => {
                let collapsed = main == "collapsed";
                let next = if collapsed { "expanded" } else { "collapsed" };
                let prefs = self.main.clone();
                let page = self.page;
                let mut sidebar = styles::stack()
                    .w(px(if collapsed { 46. } else { 106. }))
                    .border_1()
                    .border_color(palette.line)
                    .rounded_md()
                    .p_1()
                    .child(
                        styles::button(Button::new(), false)
                            .aria_label("Sidebar")
                            .child(if collapsed { "›" } else { "‹" })
                            .on_click(move |_, _, cx| {
                                prefs.update(cx, |prefs, cx| {
                                    prefs.set(
                                        next.to_owned(),
                                        ChangeOptions {
                                            reason: Some(ChangeReason::Press),
                                            ..Default::default()
                                        },
                                        cx,
                                    )
                                });
                            }),
                    )
                    .children((!collapsed).then_some("Maya's Team"));
                for (index, (label, icon, _)) in PAGES.iter().enumerate() {
                    let view = cx.weak_entity();
                    sidebar = sidebar.child(
                        styles::button(Button::new(), page == index)
                            .aria_label(*label)
                            .child(if collapsed { *icon } else { *label })
                            .on_click(move |_, _, cx| {
                                let _ = view.update(cx, |this, cx| {
                                    this.page = index;
                                    cx.notify();
                                });
                            }),
                    );
                }
                styles::stack()
                    .child(status(
                        "sidebar-state",
                        if collapsed {
                            "Sidebar collapsed".to_owned()
                        } else {
                            "Sidebar expanded".to_owned()
                        },
                    ))
                    .child(
                        styles::row().child(sidebar).child(
                            styles::stack()
                                .flex_1()
                                .child(PAGES[page].0)
                                .children(PAGES[page].2),
                        ),
                    )
            }
        }
    }
}

pub(crate) fn open(example: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    let create = |values: &[&str], default: &str, key: &str, cx: &mut App| {
        create_preference(
            PreferenceOptions {
                attribute: format!("data-{key}").into(),
                global: false,
                values: values.iter().map(|value| value.to_string()).collect(),
                default_value: default.to_owned(),
                storage: Some(create_local_storage(format!("ui-sdk-{key}"))),
                on_value_change: None,
            },
            cx,
        )
    };
    window.use_state(cx, |_, cx| {
        let (values, default, key): (&[&str], &str, &str) = match example {
            Example::Basic => (&["list", "grid"], "list", "preferences-view"),
            Example::Density => (&["compact", "cozy", "roomy"], "cozy", "table-density"),
            Example::Reader => (&SIZES, "medium", "reader-size"),
            Example::Sidebar => (&["expanded", "collapsed"], "expanded", "sidebar"),
            Example::SkinTone => (
                &[
                    "default",
                    "light",
                    "medium-light",
                    "medium",
                    "medium-dark",
                    "dark",
                ],
                "default",
                "skin-tone",
            ),
        };
        let main = create(values, default, key, cx);
        let secondary = (example == Example::Reader)
            .then(|| create(&["sans", "serif", "mono"], "serif", "reader-face", cx));
        let view = cx.weak_entity();
        let subscriptions = std::iter::once(&main)
            .chain(secondary.as_ref())
            .map(|pref| {
                let view = view.clone();
                Preference::subscribe(
                    pref,
                    move |_, cx| {
                        let _ = view.update(cx, |_, cx| cx.notify());
                    },
                    cx,
                )
            })
            .collect();
        PreferencesPanel {
            example,
            main,
            secondary,
            page: 0,
            _subscriptions: subscriptions,
        }
    })
}
