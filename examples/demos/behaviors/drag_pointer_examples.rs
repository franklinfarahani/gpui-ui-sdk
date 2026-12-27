use crate::shared::styles;
use gpui::{App, Context, Entity, FocusHandle, Render, Subscription, Window, div, prelude::*, px};
use gpui_ui_sdk::drag_and_drop::{BindDragOptions, DragBinding, DragEnd, PointerSample};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Example {
    Scrub,
    Dial,
}

impl Example {
    fn label(self) -> &'static str {
        match self {
            Self::Scrub => "Opacity",
            Self::Dial => "Volume",
        }
    }

    fn initial(self) -> f32 {
        match self {
            Self::Scrub => 80.,
            Self::Dial => 65.,
        }
    }
}

struct ResizeDemo {
    example: Example,
    value: f32,
    original: f32,
    raw: f32,
    dragging: bool,
    binding: DragBinding,
    _activation: Subscription,
    focus: FocusHandle,
}

impl ResizeDemo {
    fn adjust(&mut self, value: f32) {
        self.value = value.clamp(0., 100.);
    }

    fn moved(&mut self, sample: PointerSample) {
        let delta = match self.example {
            Example::Dial => -f32::from(sample.y - sample.origin.y),
            Example::Scrub if sample.locked => {
                self.raw += f32::from(sample.movement_x);
                self.raw
            }
            _ => f32::from(sample.x - sample.origin.x),
        };
        let value = self.original + delta;
        self.adjust(value);
    }
}

impl Render for ResizeDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let label = self.example.label();
        let text = format!("{}%", self.value.round());
        let handle = div()
            .id("drag-handle")
            .debug_selector(|| "drag-handle".to_owned())
            .role(gpui::Role::Slider)
            .aria_label(label)
            .track_focus(&self.focus)
            .tab_stop(true)
            .w(px(86.))
            .h(px(40.))
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_center()
            .rounded_md()
            .bg(colors.surface_2)
            .when(self.dragging, |handle| {
                handle.border_1().border_color(colors.line)
            })
            .child(text.clone())
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                let (min, max, step) = (0., 100., 1.);
                match event.keystroke.key.as_str() {
                    "left" | "down" => this.adjust(this.value - step),
                    "right" | "up" => this.adjust(this.value + step),
                    "home" => this.adjust(min),
                    "end" => this.adjust(max),
                    _ => return,
                }
                window.prevent_default();
                cx.stop_propagation();
                cx.notify();
            }));
        let handle = self.binding.keyboard(self.binding.handle(handle));
        let body = styles::row().child(handle).child(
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
        );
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
            dragging: false,
            binding,
            _activation: activation,
            focus: cx.focus_handle().tab_stop(true),
        }
    })
}
