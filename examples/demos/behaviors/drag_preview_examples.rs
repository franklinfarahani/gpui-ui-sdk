use crate::shared::styles;
use gpui::{
    App, Bounds, Context, Entity, FocusHandle, Pixels, Point, Render, ScrollHandle, Subscription,
    Window, canvas, div, prelude::*, px,
};
use gpui_ui_sdk::drag_and_drop::{
    AutoScroll, AutoScrollOptions, BindDragOptions, DragBinding, DragEnd, DragPreview,
    ScrollTarget, bind_drag_preview, create_auto_scroll,
};
use std::{cell::RefCell, rc::Rc};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Example {
    Tags,
    Files,
    Cart,
    Album,
    Reorder,
    Book,
}

impl Example {
    fn labels(self) -> (&'static [&'static str], &'static [&'static str]) {
        match self {
            Self::Tags => (&["Work", "Personal", "Ideas"], &["Note"]),
            Self::Files => (
                &[
                    "Budget.csv",
                    "Beach.jpg",
                    "Agenda.txt",
                    "Demo.mp3",
                    "Tickets.pdf",
                    "Roadmap.txt",
                    "Packing list.txt",
                ],
                &["Downloads", "Work", "Travel", "Music"],
            ),
            Self::Cart => (&["Croissant", "Cookie", "Cake slice", "Coffee"], &["Cart"]),
            Self::Album => (
                &[
                    "Morning fog",
                    "Harbor lights",
                    "Tide pools",
                    "Canyon trail",
                    "Lake cabin",
                    "Wildflowers",
                    "Night market",
                    "Snowy ridge",
                    "Old bridge",
                    "Desert dunes",
                    "Pine forest",
                    "City rooftops",
                ],
                &["Favorites", "Road trip", "Family"],
            ),
            Self::Reorder => (
                &[
                    "Track 01", "Track 02", "Track 03", "Track 04", "Track 05", "Track 06",
                    "Track 07", "Track 08", "Track 09", "Track 10", "Track 11", "Track 12",
                    "Track 13", "Track 14", "Track 15", "Track 16",
                ],
                &[],
            ),
            Self::Book => (
                &["Bookmark"],
                &[
                    "Chapter 1",
                    "Chapter 2",
                    "Chapter 3",
                    "Chapter 4",
                    "Chapter 5",
                    "Chapter 6",
                    "Chapter 7",
                    "Chapter 8",
                    "Chapter 9",
                    "Chapter 10",
                    "Chapter 11",
                    "Chapter 12",
                    "Chapter 13",
                    "Chapter 14",
                    "Chapter 15",
                    "Chapter 16",
                    "Chapter 17",
                    "Chapter 18",
                    "Chapter 19",
                    "Chapter 20",
                    "Chapter 21",
                    "Chapter 22",
                    "Chapter 23",
                    "Chapter 24",
                ],
            ),
        }
    }
}

#[derive(Default)]
struct Geometry {
    root: Bounds<Pixels>,
    sources: Vec<Bounds<Pixels>>,
    targets: Vec<Bounds<Pixels>>,
}

struct PreviewDemo {
    kind: Example,
    binding: DragBinding,
    _activation: Subscription,
    geometry: Rc<RefCell<Geometry>>,
    source: Option<usize>,
    over: Option<usize>,
    selected: Vec<usize>,
    current: usize,
    folder: usize,
    preview: Option<DragPreview>,
    values: Vec<Vec<usize>>,
    order: Vec<usize>,
    focus: Vec<FocusHandle>,
    folders: Vec<FocusHandle>,
    scroll: ScrollHandle,
    auto: Option<AutoScroll>,
    pointer: Point<Pixels>,
}

impl PreviewDemo {
    fn toggle_photo(&mut self, id: usize) {
        if let Some(index) = self.selected.iter().position(|item| *item == id) {
            self.selected.remove(index);
        } else {
            self.selected.push(id);
        }
    }

    fn destination(&self, point: Point<Pixels>) -> Option<usize> {
        let geometry = self.geometry.borrow();
        if self.kind == Example::Reorder {
            geometry
                .sources
                .iter()
                .enumerate()
                .find(|(_, bounds)| bounds.contains(&point))
                .map(|(index, _)| index)
        } else {
            geometry
                .targets
                .iter()
                .enumerate()
                .find(|(_, bounds)| bounds.contains(&point))
                .map(|(index, _)| index)
        }
    }

    fn submit(&mut self, source: usize, target: usize) {
        if self.kind == Example::Reorder {
            let from = self
                .order
                .iter()
                .position(|value| *value == source)
                .unwrap_or(0);
            let item = self.order.remove(from);
            self.order.insert(target.min(self.order.len()), item);
            return;
        }
        let items = if self.kind == Example::Album && self.selected.contains(&source) {
            std::mem::take(&mut self.selected)
        } else {
            vec![source]
        };
        for item in items {
            if matches!(self.kind, Example::Files | Example::Book) {
                for folder in &mut self.values {
                    folder.retain(|id| *id != item);
                }
            }
            if self.kind == Example::Cart || !self.values[target].contains(&item) {
                self.values[target].push(item);
            }
        }
    }
}

impl Render for PreviewDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kind = self.kind;
        let (sources, targets) = kind.labels();
        let colors = styles::colors();
        let measure = self.geometry.clone();
        let mut origin = styles::stack()
            .id("preview-library")
            .when(kind == Example::Album, |element| {
                element.role(gpui::Role::ListBox).aria_label("Library")
            })
            .child(match kind {
                Example::Tags => "Tags",
                Example::Files => targets[self.folder],
                Example::Cart => "Bakery",
                Example::Album => "Library",
                Example::Reorder => "Playlist",
                Example::Book => "Reading list",
            });
        let order = if kind == Example::Files {
            &self.values[self.folder]
        } else {
            &self.order
        };
        for (position, &id) in order.iter().enumerate() {
            let binding = self.binding.clone();
            let measure = measure.clone();
            let focus = self.focus[id].clone();
            let tab = kind != Example::Album || self.current == position;
            origin = origin.child(
                div()
                    .id(("preview-source", id))
                    .debug_selector(move || format!("preview-source-{id}"))
                    .role(if kind == Example::Album {
                        gpui::Role::ListBoxOption
                    } else {
                        gpui::Role::Button
                    })
                    .aria_label(if kind == Example::Cart {
                        format!("Add {} to Cart", sources[id])
                    } else {
                        sources[id].to_owned()
                    })
                    .aria_selected(self.selected.contains(&id))
                    .track_focus(&focus.clone().tab_stop(tab))
                    .tab_stop(tab)
                    .relative()
                    .border_1()
                    .border_color(colors.line)
                    .rounded_md()
                    .p_1()
                    .when(self.source == Some(id), |element| element.opacity(0.48))
                    .when(
                        kind == Example::Reorder && self.over == Some(position),
                        |element| element.bg(colors.surface_2),
                    )
                    .child(sources[id])
                    .child(
                        canvas(
                            move |bounds, _, _| measure.borrow_mut().sources[position] = bounds,
                            |_, (), _, _| {},
                        )
                        .absolute()
                        .size_full(),
                    )
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(move |this, event, window, cx| {
                            if binding.press(event) {
                                this.current = position;
                                this.source = Some(id);
                                focus.focus(window, cx);
                                cx.notify();
                            }
                        }),
                    )
                    .on_key_down(cx.listener(
                        move |this, event: &gpui::KeyDownEvent, window, cx| {
                            match event.keystroke.key.as_str() {
                                "space" | "enter"
                                    if matches!(kind, Example::Cart | Example::Tags) =>
                                {
                                    this.submit(id, 0);
                                }
                                "space" | "enter" if kind == Example::Album => {
                                    this.toggle_photo(id);
                                }
                                "up" | "down" | "left" | "right" if kind == Example::Album => {
                                    let delta =
                                        if matches!(event.keystroke.key.as_str(), "up" | "left") {
                                            -1
                                        } else {
                                            1
                                        };
                                    this.current = position
                                        .saturating_add_signed(delta)
                                        .min(sources.len() - 1);
                                    this.focus[this.current].focus(window, cx);
                                }
                                "escape" if this.source.is_some() => {
                                    this.source = None;
                                    this.over = None;
                                }
                                "space" | "enter" if this.source == Some(id) => {
                                    this.submit(id, this.over.unwrap_or(0));
                                    this.source = None;
                                    this.over = None;
                                }
                                "space" | "enter" => {
                                    this.source = Some(id);
                                    this.over = Some(if kind == Example::Reorder {
                                        position
                                    } else {
                                        0
                                    });
                                }
                                "up" | "down" | "left" | "right" if this.source == Some(id) => {
                                    let limit = if kind == Example::Reorder {
                                        this.order.len()
                                    } else {
                                        targets.len()
                                    };
                                    let target = this.over.unwrap_or(0);
                                    let delta =
                                        if matches!(event.keystroke.key.as_str(), "up" | "left") {
                                            -1
                                        } else {
                                            1
                                        };
                                    this.over = Some(
                                        target
                                            .saturating_add_signed(delta)
                                            .min(limit.saturating_sub(1)),
                                    );
                                }
                                _ => return,
                            }
                            window.prevent_default();
                            cx.stop_propagation();
                            cx.notify();
                        },
                    ))
                    .when(kind == Example::Album, |element| {
                        element.on_click(cx.listener(move |this, _, _, cx| {
                            if this.preview.is_none() {
                                this.toggle_photo(id);
                                cx.notify();
                            }
                        }))
                    }),
            );
        }
        let destinations =
            styles::stack().children(targets.iter().enumerate().map(|(index, &label)| {
                let measure = measure.clone();
                let activate = cx.weak_entity();
                let folder = &self.folders[index];
                let items = &self.values[index];
                let detail = if kind == Example::Cart {
                    let prices = [350, 200, 450, 300];
                    let cents: u32 = items.iter().map(|id| prices[*id]).sum();
                    format!(
                        "{} items · ${}.{:02}",
                        items.len(),
                        cents / 100,
                        cents % 100
                    )
                } else if kind == Example::Album {
                    format!("{} photos", items.len())
                } else if kind == Example::Files {
                    format!("{} files", items.len())
                } else {
                    items
                        .iter()
                        .map(|id| sources[*id])
                        .collect::<Vec<_>>()
                        .join(" · ")
                };
                div()
                    .id(("preview-target", index))
                    .debug_selector(move || format!("preview-target-{index}"))
                    .role(if matches!(kind, Example::Album | Example::Files) {
                        gpui::Role::Button
                    } else {
                        gpui::Role::Group
                    })
                    .aria_label(label)
                    .when(matches!(kind, Example::Album | Example::Files), |element| {
                        element.track_focus(folder).tab_stop(true)
                    })
                    .relative()
                    .min_w(px(120.))
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .when(self.over == Some(index), |element| {
                        element.bg(colors.surface_2)
                    })
                    .p_2()
                    .child(label)
                    .child(div().text_xs().child(detail))
                    .child(
                        canvas(
                            move |bounds, _, _| measure.borrow_mut().targets[index] = bounds,
                            |_, (), _, _| {},
                        )
                        .absolute()
                        .size_full(),
                    )
                    .on_click(move |_, _, cx| {
                        let _ = activate.update(cx, |this, cx| {
                            if kind == Example::Files {
                                this.folder = index;
                                cx.notify();
                            } else if kind == Example::Album
                                && let Some(source) = this.selected.first().copied()
                            {
                                this.submit(source, index);
                                cx.notify();
                            }
                        });
                    })
            }));
        let destinations =
            destinations
                .id("preview-drop-targets")
                .when(kind == Example::Book, |element| {
                    element
                        .max_h(px(275.))
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll)
                });
        let origin = origin.when(kind == Example::Reorder, |element| {
            element
                .max_h(px(275.))
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
        });
        let root = self.geometry.clone();
        let mut demo = div()
            .debug_selector(|| "drag-movement".to_owned())
            .relative()
            .child(
                styles::row()
                    .items_start()
                    .child(origin)
                    .child(destinations),
            )
            .child(
                canvas(
                    move |bounds, _, _| root.borrow_mut().root = bounds,
                    |_, (), _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .child(self.binding.listener());
        if let Some(preview) = self.preview
            && let Some(source) = self.source
        {
            let bounds = preview.bounds();
            let origin = self.geometry.borrow().root.origin;
            let caption = if preview.count > 1 {
                format!("{} · {}", sources[source], preview.count)
            } else {
                sources[source].to_owned()
            };
            demo = demo.child(
                div()
                    .absolute()
                    .left(bounds.origin.x - origin.x)
                    .top(bounds.origin.y - origin.y)
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .bg(colors.surface_2)
                    .p_1()
                    .opacity(0.9)
                    .child(caption),
            );
        }
        demo
    }
}

pub(crate) fn open(kind: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |window, cx| {
        let (sources, targets) = kind.labels();
        let view: gpui::WeakEntity<PreviewDemo> = cx.weak_entity();
        let auto = matches!(kind, Example::Book | Example::Reorder).then(|| {
            create_auto_scroll(AutoScrollOptions {
                edge: px(48.),
                speed: px(16.),
                on_scroll: Some(Rc::new(move |_, window, _| {
                    let view = view.clone();
                    window.on_next_frame(move |_, cx| {
                        let _ = view.update(cx, |this, cx| {
                            this.over = this.destination(this.pointer);
                            cx.notify();
                        });
                    });
                })),
                ..Default::default()
            })
        });
        let (binding, activation) = DragBinding::for_view(
            BindDragOptions {
                threshold: px(5.),
                cancel_on_escape: true,
                ..Default::default()
            },
            window,
            cx,
            |this: &mut PreviewDemo, _, _, _| this.source.is_some(),
            |this, sample, window, cx| {
                if this.preview.is_none() {
                    let bounds = this.geometry.borrow().sources[this.current];
                    let mut preview = bind_drag_preview(bounds, sample.origin);
                    if this
                        .source
                        .is_some_and(|source| this.selected.contains(&source))
                    {
                        preview.count = this.selected.len();
                    }
                    this.preview = Some(preview);
                }
                let point = sample.event.position;
                this.pointer = point;
                if let Some(preview) = &mut this.preview {
                    preview.r#move(point);
                }
                this.over = this.destination(point);
                if let Some(auto) = &this.auto {
                    auto.update(
                        point,
                        Some(vec![ScrollTarget {
                            id: 0,
                            handle: this.scroll.clone(),
                            inset: Default::default(),
                        }]),
                        window,
                    );
                }
                cx.notify();
            },
            |this, end, _, cx| {
                if let Some(auto) = &this.auto {
                    auto.stop();
                }
                let is_drag = this.preview.take().is_some();
                if let Some(source) = this.source.take()
                    && is_drag
                    && let DragEnd::Released(point) = end
                    && let Some(target) = this.destination(point)
                {
                    this.submit(source, target);
                }
                this.over = None;
                cx.notify();
            },
        );
        PreviewDemo {
            kind,
            binding,
            _activation: activation,
            geometry: Rc::new(RefCell::new(Geometry {
                sources: vec![Bounds::default(); sources.len()],
                targets: vec![Bounds::default(); targets.len()],
                ..Default::default()
            })),
            source: None,
            over: None,
            selected: Vec::new(),
            current: 0,
            folder: 0,
            preview: None,
            values: if kind == Example::Files {
                vec![vec![0, 1, 2, 3, 4], vec![5], vec![6], vec![]]
            } else {
                vec![Vec::new(); targets.len()]
            },
            order: (0..sources.len()).collect(),
            focus: sources
                .iter()
                .map(|_| cx.focus_handle().tab_stop(true))
                .collect(),
            folders: targets
                .iter()
                .map(|_| cx.focus_handle().tab_stop(true))
                .collect(),
            scroll: ScrollHandle::new(),
            auto,
            pointer: Point::default(),
        }
    })
}
