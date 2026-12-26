use crate::shared::{log, styles};
use gpui::{App, Context, Entity, Render, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    button::Button,
    carousel::{
        Carousel, CarouselAlign, CarouselContent, CarouselController, CarouselIndicator,
        CarouselIndicatorGroup, CarouselItem, CarouselNext, CarouselOptions, CarouselOrientation,
        CarouselPageOptions, CarouselPlayToggle, CarouselPrevious, CarouselSlidesPerPage,
        CarouselViewport, create_carousel_controller,
    },
    parts::{PartElement, PartSpec},
};
use std::{rc::Rc, time::Duration};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Example {
    Basic,
    Align,
    Autoplay,
    Controlled,
    Controller,
    DefaultPage,
    Indicators,
    Loop,
    Pages,
    Progress,
    Render,
    Thumbnails,
    Vertical,
}

const PHOTOS: [&str; 6] = ["Dunes", "Forest", "Glacier", "Canyon", "Meadow", "Harbor"];
const SCENES: [(u32, u32); 6] = [
    (0xffdfa4, 0xcc9956),
    (0xcee4cc, 0x7e9c7a),
    (0xd8edf5, 0x8bafc3),
    (0xf3ccb8, 0xbb826c),
    (0xe7e7b4, 0x96a95d),
    (0xd3deef, 0x6c92a9),
];

impl Example {
    fn photo(self) -> bool {
        matches!(
            self,
            Self::Align | Self::Autoplay | Self::Indicators | Self::Render | Self::Thumbnails
        )
    }

    fn names(self) -> Vec<String> {
        if self.photo() {
            PHOTOS.iter().map(|photo| (*photo).to_owned()).collect()
        } else if self == Self::Pages {
            (1..=8).map(|index| format!("Product {index}")).collect()
        } else {
            (1..=5).map(|index| format!("Slide {index}")).collect()
        }
    }
}

struct Showcase {
    kind: Example,
    controller: CarouselController,
    page: usize,
    align: CarouselAlign,
    status: String,
}

fn control_style<P: PartSpec>(part: PartElement<P>) -> PartElement<P> {
    let colors = styles::colors();
    part.rounded_md()
        .border_1()
        .border_color(colors.line)
        .px_2()
        .py_1()
        .text_xs()
}

fn slide_face(name: &str, index: usize, photo: bool, compact: bool) -> gpui::Div {
    let colors = styles::colors();
    let (sky, land) = SCENES[index % SCENES.len()];
    div()
        .relative()
        .size_full()
        .overflow_hidden()
        .rounded_md()
        .border_1()
        .border_color(colors.line)
        .bg(if photo {
            gpui::rgb(sky)
        } else {
            colors.surface_2
        })
        .when(photo, |tile| {
            tile.child(
                div()
                    .absolute()
                    .top(px(if compact { 14. } else { 36. }))
                    .left(px(10.))
                    .w_full()
                    .h_full()
                    .rounded_full()
                    .bg(gpui::rgb(land)),
            )
        })
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .relative()
                .text_color(if photo {
                    gpui::rgb(0x202024)
                } else {
                    colors.ink
                })
                .text_size(px(if compact { 10. } else { 18. }))
                .child(name.to_owned()),
        )
}

impl Render for Showcase {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kind = self.kind;
        let names = kind.names();
        let external = kind == Example::Controller;
        let vertical = kind == Example::Vertical;
        let photo = kind.photo();
        let control = self.controller.clone();
        let async_window = window.to_async(cx);
        let view = cx.weak_entity();
        let mut options = CarouselOptions {
            controller: Some(control.clone()),
            page: matches!(kind, Example::Controlled | Example::Thumbnails).then_some(self.page),
            default_page: match kind {
                Example::DefaultPage => 3,
                Example::Align => 2,
                _ => 1,
            },
            orientation: if vertical {
                CarouselOrientation::Vertical
            } else {
                CarouselOrientation::Horizontal
            },
            r#loop: matches!(kind, Example::Loop | Example::Autoplay),
            slides_per_page: CarouselSlidesPerPage::Fixed(if kind == Example::Pages {
                3
            } else {
                1
            }),
            align: self.align,
            drag: !external,
            interval: Duration::from_secs(4),
            on_page_change: Some(Rc::new(move |page, details| {
                let reason = details.reason;
                if matches!(kind, Example::Controlled | Example::Progress) {
                    log(format!("Page {page} ({reason:?})"));
                }
                let view = view.clone();
                async_window
                    .spawn(async move |cx| {
                        let _ = cx.update(|_, cx| {
                            let _ = view.update(cx, |this, cx| {
                                this.page = page;
                                if kind == Example::Controlled {
                                    this.status = format!("Page {page} ({reason:?})");
                                }
                                cx.notify();
                            });
                        });
                    })
                    .detach();
            })),
            ..Default::default()
        };
        if kind == Example::Autoplay {
            options.on_playing_change = Some(Rc::new(|playing, details| {
                log(format!("Playing {playing} ({:?})", details.reason));
            }));
        }
        if kind == Example::Progress {
            options.on_page_change_complete =
                Some(Rc::new(|page| log(format!("Rested on page {page}"))));
        }

        let width = if kind == Example::Align {
            230.
        } else if kind == Example::Pages {
            110.
        } else {
            330.
        };
        let height = if vertical { 128. } else { 142. };
        let strip = CarouselContent::new()
            .flex()
            .flex_none()
            .when(vertical, |strip| {
                strip.flex_col().h(px(height * names.len() as f32))
            })
            .when(!vertical, |strip| {
                let gap = if kind == Example::Align { 12. } else { 0. };
                strip.w(px(
                    width * names.len() as f32 + gap * names.len().saturating_sub(1) as f32
                ))
            })
            .gap(if kind == Example::Align {
                px(12.)
            } else {
                px(0.)
            })
            .children(names.iter().enumerate().map(|(index, name)| {
                let text = name.clone();
                let stateful = kind == Example::Render;
                CarouselItem::new(name.clone())
                    .aria_label(name.clone())
                    .flex_none()
                    .w(px(width))
                    .h(px(height))
                    .render(move |props, state, _, _| {
                        let mut slide = slide_face(&text, index, photo, false);
                        if stateful {
                            slide =
                                slide.child(div().absolute().bottom_0().text_xs().child(format!(
                                    "Slide {} · {} · {}",
                                    state.index + 1,
                                    if state.active { "Active" } else { "Inactive" },
                                    if state.in_view {
                                        "In view"
                                    } else {
                                        "Outside view"
                                    },
                                )));
                        }
                        props.apply(slide)
                    })
            }));
        let label = if photo {
            "Photos"
        } else if kind == Example::Pages {
            "Products"
        } else {
            "Featured"
        };
        let mut root = Carousel::new(options).aria_label(label).child(
            CarouselViewport::new()
                .debug_selector(|| "carousel-viewport".to_owned())
                .aria_label("Slides")
                .w(px(330.))
                .h(px(height))
                .child(strip),
        );
        if !external {
            let previous = if kind == Example::Pages {
                "Previous page"
            } else {
                "Previous slide"
            };
            let next = if kind == Example::Pages {
                "Next page"
            } else {
                "Next slide"
            };
            root = root.child(
                styles::row()
                    .child(
                        CarouselPrevious::new()
                            .aria_label(previous)
                            .map(control_style)
                            .child(if vertical { "↑" } else { "Previous" }),
                    )
                    .child(
                        CarouselNext::new()
                            .aria_label(next)
                            .map(control_style)
                            .child(if vertical { "↓" } else { "Next" }),
                    ),
            );
        }
        if matches!(kind, Example::Indicators | Example::Pages) {
            let count = if kind == Example::Pages {
                3
            } else {
                names.len()
            };
            root = root.child(
                CarouselIndicatorGroup::new()
                    .aria_label(if photo {
                        "Choose a photo"
                    } else {
                        "Choose a page"
                    })
                    .flex()
                    .gap_1()
                    .children((1..=count).map(|page| {
                        let label = if photo {
                            names[page - 1].clone()
                        } else {
                            format!("Page {page}")
                        };
                        CarouselIndicator::new()
                            .page(page)
                            .aria_label(label)
                            .map(control_style)
                            .child(page.to_string())
                    })),
            );
        }
        if kind == Example::Autoplay {
            root = root.child(CarouselPlayToggle::new().with_state(|button, state| {
                let label = if state.playing {
                    "Stop rotation"
                } else {
                    "Start rotation"
                };
                button.aria_label(label).map(control_style).child(label)
            }));
        }
        if kind == Example::Progress {
            let bar = control.clone();
            root = root.with_state(move |root, _| {
                let value = bar.get_progress().clamp(0., 1.);
                root.child(
                    div()
                        .id("carousel-progress")
                        .role(gpui::Role::ProgressIndicator)
                        .aria_label(format!("Scroll progress {:.0}%", value * 100.))
                        .w(px(330.))
                        .h(px(5.))
                        .rounded_md()
                        .bg(styles::colors().surface_2)
                        .child(
                            div()
                                .w(px(330. * value))
                                .h_full()
                                .bg(styles::colors().ink)
                                .rounded_md(),
                        ),
                )
            });
        }

        let mut shell = styles::stack();
        if external {
            shell = shell.child(
                styles::row()
                    .child(
                        CarouselPrevious::new()
                            .controller(control.clone())
                            .aria_label("Previous slide")
                            .map(control_style)
                            .child("Previous"),
                    )
                    .child(
                        CarouselNext::new()
                            .controller(control.clone())
                            .aria_label("Next slide")
                            .map(control_style)
                            .child("Next"),
                    ),
            );
        }
        if kind == Example::Align {
            shell = shell.child(
                styles::row().children(
                    [
                        ("Start", CarouselAlign::Start),
                        ("Center", CarouselAlign::Center),
                        ("End", CarouselAlign::End),
                    ]
                    .map(|(label, align)| {
                        styles::button(Button::new(), self.align == align)
                            .aria_label(label)
                            .child(label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.align = align;
                                cx.notify();
                            }))
                    }),
                ),
            );
        }
        let message = self.status.clone();
        shell = shell.child(root.with_state(move |root, state| {
            let status = if message.is_empty() {
                format!("Page {}", state.page)
            } else {
                message
            };
            root.child(
                div()
                    .id("carousel-status")
                    .role(gpui::Role::Status)
                    .aria_label(status.clone())
                    .child(status),
            )
        }));
        if kind == Example::Thumbnails {
            shell = shell.child(
                Carousel::new(CarouselOptions {
                    default_page: self.page,
                    slides_per_page: CarouselSlidesPerPage::Auto,
                    ..Default::default()
                })
                .aria_label("Thumbnails")
                .child(
                    CarouselViewport::new().w(px(330.)).h(px(58.)).child(
                        CarouselContent::new().flex().gap_1().children(
                            names.iter().enumerate().map(|(index, name)| {
                                let controller = control.clone();
                                CarouselItem::new(name.clone())
                                    .aria_label(name.clone())
                                    .w(px(68.))
                                    .h(px(55.))
                                    .flex_none()
                                    .child(
                                        div()
                                            .id(("thumbnail", index))
                                            .role(gpui::Role::Button)
                                            .aria_label(name.clone())
                                            .size_full()
                                            .child(slide_face(name, index, true, true))
                                            .on_click(move |_, _, cx| {
                                                let _ = controller.set_page(
                                                    index + 1,
                                                    CarouselPageOptions::default(),
                                                    cx,
                                                );
                                            }),
                                    )
                            }),
                        ),
                    ),
                ),
            );
        }
        shell
    }
}

pub(crate) fn open(kind: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |_, _| Showcase {
        kind,
        controller: create_carousel_controller(),
        page: match kind {
            Example::DefaultPage => 3,
            Example::Align => 2,
            _ => 1,
        },
        align: if kind == Example::Align {
            CarouselAlign::Center
        } else {
            CarouselAlign::Start
        },
        status: String::new(),
    })
}
