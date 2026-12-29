// Adapted from UI SDK's bind-drag-split example (Apache-2.0).
use super::bind_drag::grip;
use crate::shared::styles;
use gpui::{
    App, Context, FocusHandle, KeyDownEvent, Render, Role, Subscription, Window, canvas, div,
    prelude::*, px,
};
use gpui_ui_sdk::drag_and_drop::{BindDragOptions, DRAG_THRESHOLD, DragBinding, DragEnd};
use std::{cell::Cell, rc::Rc};

struct Folder {
    name: &'static str,
    icon: &'static str,
    messages: &'static [(&'static str, &'static str)],
}
const FOLDERS: [Folder; 4] = [
    Folder {
        name: "Inbox",
        icon: "M3 13L6 4H18L21 13V20H3ZM3 13H8L10 16H14L16 13H21",
        messages: &[
            ("Maya", "Lunch on Friday?"),
            ("Leo", "Photos from the trip"),
            ("Ana", "Book club pick for May"),
            ("Sam", "Weekend hike"),
        ],
    },
    Folder {
        name: "Drafts",
        icon: "M3 21L4 16L17 3L21 7L8 20ZM14 6L18 10M13 21H21",
        messages: &[("Ivy", "Birthday plans")],
    },
    Folder {
        name: "Sent",
        icon: "M22 2L15 22L11 13L2 9ZM11 13L22 2",
        messages: &[
            ("Tom", "Moving day checklist"),
            ("Zoe", "The recipe you asked for"),
        ],
    },
    Folder {
        name: "Archive",
        icon: "M3 4H21V9H3ZM5 9V21H19V9M10 13H14",
        messages: &[
            ("Kai", "Concert tickets"),
            ("Uma", "Garden photos"),
            ("Raj", "Thanks for dinner"),
        ],
    },
];
const RAIL: f32 = 48.;
const MIN: f32 = 128.;
const MAX: f32 = 280.;

#[derive(Default)]
struct Measurements {
    root: Cell<f32>,
    sidebar: Cell<f32>,
    press: Cell<f32>,
}

struct Workspace {
    folder: usize,
    size: f32,
    opened: f32,
    draft: Option<f32>,
    widths: Rc<Measurements>,
    binding: DragBinding,
    _activation: Subscription,
    divider: FocusHandle,
    folders: [FocusHandle; 4],
    toggle: FocusHandle,
}

impl Workspace {
    fn limit(&self) -> f32 {
        (self.widths.root.get() - 96.).clamp(RAIL, MAX)
    }

    fn resize(&mut self, width: f32, cx: &mut Context<Self>) {
        if width > 0. {
            self.opened = width;
        }
        self.size = width;
        cx.notify();
    }

    fn toggle(&mut self, cx: &mut Context<Self>) {
        let next = if self.size > 0. {
            0.
        } else {
            self.opened.min(self.limit())
        };
        self.resize(next, cx);
    }

    fn keydown(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let limit = self.limit();
        let size = self.size.min(limit);
        match event.keystroke.key.as_str() {
            "left" if size - 16. < MIN => self.resize(0., cx),
            "left" => self.resize(size - 16., cx),
            "right" if size == 0. => self.resize(MIN, cx),
            "right" => self.resize((size + 16.).min(limit), cx),
            "home" => self.resize(MIN, cx),
            "end" => self.resize(limit, cx),
            "enter" => self.toggle(cx),
            _ => return,
        }
        window.prevent_default();
        cx.stop_propagation();
    }

    // GPUI also emits an Enter click on release. Activate it once on keydown
    // and let Space, pointer and accessibility clicks use the normal path.
    fn button(
        id: impl Into<gpui::ElementId>,
        handle: &FocusHandle,
        cx: &Context<Self>,
        action: impl Fn(&mut Self, &mut Context<Self>) + Copy + 'static,
    ) -> gpui::Stateful<gpui::Div> {
        use gpui::{ClickEvent, KeyboardButton};
        div()
            .id(id)
            .role(Role::Button)
            .track_focus(handle)
            .tab_stop(true)
            .focus_visible(styles::search_focus)
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "enter"
                    && !event.keystroke.modifiers.modified()
                    && !window.default_prevented()
                {
                    if !event.is_held {
                        action(this, cx);
                    }
                    window.prevent_default();
                    cx.stop_propagation();
                }
            }))
            .on_click(cx.listener(move |this, event, _, cx| {
                if !matches!(event, ClickEvent::Keyboard(key) if key.button == KeyboardButton::Enter) {
                    action(this, cx);
                }
            }))
    }

    fn sidebar(&self, width: f32, cx: &Context<Self>) -> impl IntoElement {
        let c = styles::colors();
        let widths = self.widths.clone();
        let collapsed = width == 0.;
        div()
            .id("workspace-sidebar")
            .debug_selector(|| "workspace-sidebar".to_owned())
            .role(Role::Navigation)
            .aria_label("Folders")
            .relative()
            .flex()
            .flex_col()
            .min_w(px(RAIL))
            .w(px(if collapsed { RAIL } else { width }))
            .p_2()
            .gap(px(2.))
            .overflow_hidden()
            .bg(c.tint)
            .child(
                canvas(
                    move |bounds, _, _| widths.sidebar.set(f32::from(bounds.size.width)),
                    |_, (), _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .children(FOLDERS.iter().enumerate().map(|(index, folder)| {
                let count = folder.messages.len().to_string();
                Self::button(
                    ("workspace-folder", index),
                    &self.folders[index],
                    cx,
                    move |this, cx| {
                        this.folder = index;
                        cx.notify();
                    },
                )
                .debug_selector(move || format!("workspace-folder-{index}"))
                .aria_label(folder.name)
                .aria_value(count.clone())
                .flex()
                .items_center()
                .gap_2()
                .px_2()
                .h(px(32.))
                .rounded_md()
                .overflow_hidden()
                .whitespace_nowrap()
                .hover(move |s| s.bg(c.surface_2))
                .when(index == self.folder, |s| {
                    s.bg(c.surface_1).a11y_synthetic_children(|tree| {
                        tree.parent_node()
                            .set_aria_current(gpui::accesskit::AriaCurrent::True)
                    })
                })
                .child(styles::Icon(folder.icon, 16.))
                .when(!collapsed, |s| {
                    s.child(div().flex_1().child(folder.name))
                        .child(styles::hint().child(count))
                })
            }))
    }

    fn messages(&self, expanded: bool, cx: &Context<Self>) -> impl IntoElement {
        let c = styles::colors();
        let folder = &FOLDERS[self.folder];
        let toggle = Self::button("workspace-toggle", &self.toggle, cx, Self::toggle)
            .debug_selector(|| "workspace-toggle".to_owned())
            .aria_label("Sidebar")
            .aria_expanded(expanded)
            .size(px(28.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_md()
            .hover(move |s| s.bg(c.tint))
            .child(styles::Icon("M3 4H21V20H3ZM9 4V20", 16.));
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(95.))
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .h(px(44.))
                    .border_b_1()
                    .border_color(c.line_faint)
                    .child(toggle)
                    .child(
                        div()
                            .truncate()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .child(folder.name),
                    ),
            )
            .child(
                div()
                    .id("workspace-messages")
                    .role(Role::List)
                    .aria_label(folder.name)
                    .children(folder.messages.iter().enumerate().map(
                        |(index, &(sender, subject))| {
                            div()
                                .id(("message", index))
                                .role(Role::ListItem)
                                .aria_label(format!("{sender}, {subject}"))
                                .py_2()
                                .px_3()
                                .border_b_1()
                                .border_color(c.line_faint)
                                .child(
                                    div()
                                        .truncate()
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .child(sender),
                                )
                                .child(styles::hint().truncate().child(subject))
                        },
                    )),
            )
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let size = self.draft.unwrap_or(self.size);
        let widths = self.widths.clone();
        let measure = self.widths.clone();
        let handle = grip(
            &self.binding,
            &self.divider,
            self.draft.is_some(),
            window,
            move || widths.press.set(widths.sidebar.get()),
        )
        .aria_label("Resize sidebar")
        .aria_min_numeric_value(RAIL.into())
        .aria_max_numeric_value(MAX.into())
        .aria_numeric_value(if size == 0. { RAIL } else { size }.into())
        .aria_value(if size == 0. {
            "Collapsed".to_owned()
        } else {
            format!("{size} pixels")
        })
        .on_key_down(cx.listener(Self::keydown));
        let c = styles::colors();
        self.binding.keyboard(
            div()
                .debug_selector(|| "drag-root".to_owned())
                .relative()
                .flex()
                .w_full()
                .h(px(320.))
                .rounded_lg()
                .overflow_hidden()
                .bg(c.surface_1)
                .shadow(vec![
                    gpui::BoxShadow::new(px(0.), px(0.), c.line.into()).spread_radius(px(1.)),
                ])
                .child(
                    canvas(
                        move |bounds, _, _| measure.root.set(f32::from(bounds.size.width)),
                        |_, (), _, _| {},
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
                )
                .child(self.sidebar(size, cx))
                .child(handle)
                .child(self.messages(size > 0., cx))
                .child(self.binding.listener()),
        )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let (binding, activation) = DragBinding::for_view(
            BindDragOptions {
                threshold: DRAG_THRESHOLD,
                cancel_on_escape: true,
                ..Default::default()
            },
            window,
            cx,
            |_: &mut Workspace, _, _, _| true,
            |this, sample, _, cx| {
                let pointer =
                    (this.widths.press.get() + f32::from(sample.x - sample.origin.x)).round();
                this.draft = Some(if pointer < (RAIL + MIN) / 2. {
                    0.
                } else {
                    pointer.max(MIN).min(this.limit())
                });
                cx.notify();
            },
            |this, end, _, cx| {
                if let Some(draft) = this.draft.take() {
                    if matches!(end, DragEnd::Released(..)) {
                        this.resize(draft, cx);
                    } else {
                        cx.notify();
                    }
                }
            },
        );
        Workspace {
            folder: 0,
            size: 160.,
            opened: 160.,
            draft: None,
            widths: Default::default(),
            binding,
            _activation: activation,
            divider: cx.focus_handle().tab_stop(true),
            folders: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            toggle: cx.focus_handle().tab_stop(true),
        }
    })
}
