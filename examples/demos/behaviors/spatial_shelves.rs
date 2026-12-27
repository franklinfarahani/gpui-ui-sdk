// Adapted from UI SDK's spatial-shelves example (Apache-2.0).
use crate::shared::styles;
use gpui::{
    App, ClickEvent, Context, KeyboardButton, Render, Role, ScrollHandle, SharedString,
    Subscription, Window, div, linear_color_stop, linear_gradient, prelude::*, px, rgb,
};
use gpui_ui_sdk::{
    focus::{RovingFocus, RovingFocusKey, RovingFocusOptions, create_roving_focus, spatial_move},
    kernel::{Parts, commit},
    platform::{AnnounceOptions, announce, prepare_announcements},
};
use std::{cell::RefCell, collections::HashSet, rc::Rc};

struct Shelf {
    title: &'static str,
    width: f32,
    height: f32,
    films: &'static [(&'static str, &'static str, u32)],
}

const SHELVES: &[Shelf] = &[
    Shelf {
        title: "Continue Watching",
        width: 128.,
        height: 72.,
        films: &[
            ("The Paper Kite", "24 min left", 0x7cc4f8),
            ("Salt and Cedar", "1 hr 10 min left", 0xf2a66b),
            ("Quiet Orbit", "8 min left", 0xb79cf2),
            ("Lemon Street", "52 min left", 0xf5c542),
            ("Low Tide Club", "35 min left", 0x6fd3c7),
            ("Nine Lanterns", "1 hr 2 min left", 0xf59bb5),
        ],
    },
    Shelf {
        title: "New This Week",
        width: 84.,
        height: 112.,
        films: &[
            ("Moth Season", "Drama", 0x8fd694),
            ("Tin Robot Summer", "Family", 0xf5c542),
            ("The Slow Train North", "Travel", 0x7cc4f8),
            ("Glass Garden", "Mystery", 0xf59bb5),
            ("Pocket Atlas", "Adventure", 0xf2a66b),
            ("Small Hours", "Comedy", 0xb79cf2),
            ("Copper Moon", "Western", 0xe58a8a),
            ("Bright Static", "Thriller", 0x6fd3c7),
            ("Winter Bees", "Nature", 0x8fd694),
            ("Third Floor Left", "Comedy", 0x7cc4f8),
        ],
    },
    Shelf {
        title: "Short Films",
        width: 104.,
        height: 56.,
        films: &[
            ("Kettle", "6 min", 0xe58a8a),
            ("Two Umbrellas", "11 min", 0x6fd3c7),
            ("Night Bus Home", "9 min", 0xb79cf2),
            ("Sandbox", "4 min", 0xf5c542),
            ("The Last Postcard", "14 min", 0xf2a66b),
            ("Fold", "7 min", 0xf59bb5),
            ("Paper Boats", "12 min", 0x7cc4f8),
            ("Echo Room", "5 min", 0x8fd694),
        ],
    },
];

struct Poster {
    shelf: usize,
    column: usize,
    scroll: ScrollHandle,
}

struct Shelves {
    group: RovingFocus<Poster>,
    _bindings: Vec<Subscription>,
    saved: HashSet<&'static str>,
    rows: Vec<ScrollHandle>,
}

impl Shelves {
    fn toggle(&mut self, name: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let action = if self.saved.remove(name) {
            "removed from"
        } else {
            self.saved.insert(name);
            "added to"
        };
        announce(
            format!("{name} {action} My List."),
            AnnounceOptions {
                window: Some(window.window_handle()),
                ..Default::default()
            },
            cx,
        );
        self.reveal(name);
        cx.notify();
    }

    fn reveal(&self, key: &str) {
        if let Some(item) = self.group.items().iter().find(|item| item.key == key) {
            item.props.scroll.scroll_to_item(item.props.column);
        }
    }
}

impl Render for Shelves {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let mut home = styles::stack()
            .id("home")
            .role(Role::Group)
            .aria_label("Home")
            .min_w_0()
            .p_3()
            .rounded_lg()
            .bg(colors.surface_1);
        let items = self.group.items();
        for (index, shelf) in SHELVES.iter().enumerate() {
            let mut row = styles::row()
                .id(("shelf", index))
                .debug_selector(move || format!("shelf-{index}"))
                .role(Role::Group)
                .aria_label(shelf.title)
                .w_full()
                .flex_none()
                .overflow_x_scroll()
                .track_scroll(&self.rows[index]);
            for item in items.iter().filter(|item| item.props.shelf == index) {
                let (name, note, color) = shelf.films[item.props.column];
                let saved = self.saved.contains(name);
                let tab = self.group.tab_index(item) == 0;
                let handle = item.el.focus().clone();
                let keyboard = handle.clone();
                row = row.child(
                    div().id(name).debug_selector(move || name.to_owned())
                        .track_focus(&handle.tab_stop(tab)).tab_stop(tab)
                        .role(Role::Button).aria_label(name).aria_toggled(gpui::Toggled::from(saved))
                        .relative().flex_none().flex().flex_col().justify_end()
                        .w(px(shelf.width)).h(px(shelf.height)).p_2().rounded_md()
                        .cursor_pointer().text_xs().line_height(px(14.)).text_color(colors.ink)
                        .bg(linear_gradient(180.,
                            linear_color_stop(colors.surface_1.blend(rgb(color).opacity(0.26)), 0.),
                            linear_color_stop(colors.surface_1.blend(rgb(color).opacity(0.62)), 1.)))
                        .border_1().border_color(colors.line)
                        .hover(move |s| s.border_color(colors.ink))
                        .focus_visible(move |s| s.border_2().border_color(colors.ink))
                        .when(saved, |d| d.child(div().absolute().top_1().right_1().rounded_full()
                            .bg(colors.ink).text_color(colors.paper).px_1().child("✓")))
                        .child(name).child(div().text_size(px(11.)).child(note))
                        .on_key_down(cx.listener(move |this, event: &gpui::KeyDownEvent, window, cx| {
                            if let Some(moved) = this.group.keydown(event, &keyboard, false, window, cx) {
                                this.reveal(&moved.key);
                                cx.stop_propagation();
                                cx.notify();
                            } else if event.keystroke.key == "enter" && !event.keystroke.modifiers.modified()
                                && !window.default_prevented() {
                                if !event.is_held {
                                    this.toggle(name, window, cx);
                                }
                                window.prevent_default();
                                cx.stop_propagation();
                            }
                        }))
                        .on_click(cx.listener(move |this, event, window, cx| {
                            // Enter already activated on key down. Space activates on release.
                            if !matches!(event, ClickEvent::Keyboard(key) if key.button == KeyboardButton::Enter) {
                                this.toggle(name, window, cx);
                            }
                        })),
                );
            }
            home = home.child(
                styles::stack()
                    .gap_1()
                    .child(div().text_sm().child(shelf.title))
                    .child(row),
            );
        }
        home.child(prepare_announcements(window, cx))
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let focused = Rc::new(RefCell::new(None));
        let read = focused.clone();
        let mut options = RovingFocusOptions::<Poster>::new(
            "poster",
            RovingFocusKey {
                get: Rc::new(move || read.borrow().clone()),
                set: Rc::new(move |key| {
                    focused.replace(key);
                }),
            },
        );
        // GPUI reports child bounds before the shelf's scroll translation.
        let nearest = spatial_move::<Poster>(Some(Rc::new(|handle| {
            let poster = handle.props::<Poster>()?;
            let mut bounds = poster.scroll.bounds_for_item(poster.column)?;
            bounds.origin += poster.scroll.offset();
            Some(bounds.into())
        })));
        options.r#move = Some(Rc::new(move |event, mut ctx| {
            let key = &event.keystroke;
            let shelf = ctx.from.props.shelf;
            let target = match key.key.as_str() {
                "up" => shelf.checked_sub(1),
                "down" => Some(shelf + 1),
                _ => Some(shelf),
            };
            ctx.items.retain(|item| Some(item.props.shelf) == target);
            let stay = (matches!(key.key.as_str(), "left" | "right" | "up" | "down")
                && !key.modifiers.control
                && !key.modifiers.platform
                && !key.modifiers.alt)
                .then(|| ctx.from.key.clone());
            nearest(event, ctx).or(stay)
        }));
        let group = create_roving_focus(options);
        let parts = Parts::default();
        let mut bindings = Vec::new();
        let mut rows = Vec::new();
        for (shelf, row) in SHELVES.iter().enumerate() {
            let scroll = ScrollHandle::new();
            for (column, &(name, _, _)) in row.films.iter().enumerate() {
                let part = parts.ensure("poster", &SharedString::from(name), cx);
                commit(
                    &part,
                    Rc::new(Poster {
                        shelf,
                        column,
                        scroll: scroll.clone(),
                    }),
                );
                bindings.push(group.bind(part, window, cx));
            }
            rows.push(scroll);
        }
        group.check();
        Shelves {
            group,
            _bindings: bindings,
            saved: HashSet::from(["Quiet Orbit"]),
            rows,
        }
    })
}
