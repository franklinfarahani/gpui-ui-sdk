use crate::shared::styles;
use gpui::{App, Context, Entity, FocusHandle, Render, Subscription, Window, div, prelude::*, px};
use gpui_ui_sdk::drag_and_drop::{BindDragOptions, DragBinding, DragEnd, PointerSample};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Example {
    Divider,
    Split,
    Collapse,
    Scrub,
    Compare,
    Dial,
}

impl Example {
    fn label(self) -> &'static str {
        match self {
            Self::Divider => "Resize panes",
            Self::Split | Self::Collapse => "Resize sidebar",
            Self::Scrub => "Opacity",
            Self::Compare => "Original shown",
            Self::Dial => "Volume",
        }
    }

    fn initial(self) -> f32 {
        match self {
            Self::Divider => 180.,
            Self::Split => 192.,
            Self::Collapse => 200.,
            Self::Scrub => 80.,
            Self::Compare => 50.,
            Self::Dial => 65.,
        }
    }

    fn limits(self) -> (f32, f32) {
        match self {
            Self::Divider => (110., 280.),
            Self::Split => (128., 280.),
            Self::Collapse => (160., 280.),
            _ => (0., 100.),
        }
    }
}

struct ResizeDemo {
    example: Example,
    value: f32,
    original: f32,
    raw: f32,
    collapsed: bool,
    was_collapsed: bool,
    dragging: bool,
    binding: DragBinding,
    _activation: Subscription,
    focus: FocusHandle,
}

impl ResizeDemo {
    fn adjust(&mut self, value: f32) {
        let (min, max) = self.example.limits();
        self.value = value.clamp(min, max);
    }

    fn moved(&mut self, sample: PointerSample) {
        let delta = match self.example {
            Example::Dial => -f32::from(sample.y - sample.origin.y),
            Example::Scrub if sample.locked => {
                self.raw += f32::from(sample.movement_x);
                self.raw
            }
            Example::Compare => f32::from(sample.x - sample.origin.x) / 3.2,
            _ => f32::from(sample.x - sample.origin.x),
        };
        let value = self.original + delta;
        self.collapsed = self.example == Example::Collapse && value < 133.;
        self.adjust(value);
    }
}

impl Render for ResizeDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let pane = matches!(
            self.example,
            Example::Divider | Example::Split | Example::Collapse
        );
        let compare = self.example == Example::Compare;
        let label = self.example.label();
        let text = if self.collapsed {
            "Collapsed".to_owned()
        } else if pane {
            format!("{} px", self.value.round())
        } else {
            format!("{}%", self.value.round())
        };
        let handle = div()
            .id("drag-handle")
            .debug_selector(|| "drag-handle".to_owned())
            .role(if pane {
                gpui::Role::Splitter
            } else {
                gpui::Role::Slider
            })
            .aria_label(label)
            .track_focus(&self.focus)
            .tab_stop(true)
            .w(if pane { px(32.) } else { px(86.) })
            .h(if pane { px(142.) } else { px(40.) })
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_center()
            .rounded_md()
            .bg(colors.surface_2)
            .when(self.dragging, |handle| {
                handle.border_1().border_color(colors.line)
            })
            .child(if pane { "⋮".into() } else { text.clone() })
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                let (min, max) = this.example.limits();
                let step = if this.example.limits().1 > 100. {
                    10.
                } else {
                    1.
                };
                match event.keystroke.key.as_str() {
                    "left" | "down" => this.adjust(this.value - step),
                    "right" | "up" => this.adjust(this.value + step),
                    "home" => this.adjust(min),
                    "end" => this.adjust(max),
                    "enter" | "space" if this.example == Example::Collapse => {
                        this.collapsed = !this.collapsed;
                    }
                    _ => return,
                }
                window.prevent_default();
                cx.stop_propagation();
                cx.notify();
            }));
        let handle = self.binding.keyboard(self.binding.handle(handle));
        let body = if pane {
            styles::row()
                .child(
                    div()
                        .w(px(if self.collapsed { 32. } else { self.value }))
                        .h(px(142.))
                        .rounded_md()
                        .bg(colors.surface_2)
                        .overflow_hidden()
                        .p_2()
                        .child(if self.example == Example::Divider {
                            "Navigation"
                        } else {
                            "Files"
                        })
                        .children(
                            (!self.collapsed).then(|| div().child("Inbox · Drafts · Archive")),
                        ),
                )
                .child(handle)
                .child(
                    div()
                        .flex_1()
                        .h(px(142.))
                        .rounded_md()
                        .bg(colors.surface_2)
                        .p_2()
                        .child("Project notes"),
                )
        } else if compare {
            styles::row()
                .child(
                    div().w(px(320.)).h(px(142.)).bg(colors.surface_2).child(
                        div()
                            .w(px(self.value * 3.2))
                            .h_full()
                            .bg(colors.line)
                            .p_2()
                            .child("Original"),
                    ),
                )
                .child(handle)
        } else {
            styles::row().child(handle).child(
                div()
                    .w(px(180.))
                    .h(px(12.))
                    .rounded_md()
                    .bg(colors.surface_2)
                    .child(
                        div()
                            .w(px(self.value * 1.8))
                            .h_full()
                            .bg(colors.line)
                            .rounded_md(),
                    ),
            )
        };
        styles::stack()
            .child(label)
            .child(body)
            .child(
                div()
                    .id("drag-value")
                    .role(gpui::Role::Status)
                    .aria_label(text.clone())
                    .child(text),
            )
            .child(self.binding.listener())
    }
}

pub(crate) fn open(example: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |window, cx| {
        let (binding, activation) = DragBinding::for_view(
            BindDragOptions {
                threshold: px(5.),
                cancel_on_escape: true,
                lock: example == Example::Scrub,
                ..Default::default()
            },
            window,
            cx,
            |this: &mut ResizeDemo, _, _, cx| {
                this.original = this.value;
                this.raw = 0.;
                this.was_collapsed = this.collapsed;
                this.dragging = true;
                cx.notify();
                true
            },
            |this, sample, _, cx| {
                this.moved(sample);
                cx.notify();
            },
            |this, end, _, cx| {
                if matches!(end, DragEnd::Canceled(_)) {
                    this.value = this.original;
                    this.collapsed = this.was_collapsed;
                }
                this.dragging = false;
                cx.notify();
            },
        );
        ResizeDemo {
            example,
            value: example.initial(),
            original: example.initial(),
            raw: 0.,
            collapsed: false,
            was_collapsed: false,
            dragging: false,
            binding,
            _activation: activation,
            focus: cx.focus_handle().tab_stop(true),
        }
    })
}
