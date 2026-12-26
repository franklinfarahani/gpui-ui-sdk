// Adapted from UI SDK's selection toolbar example (Apache-2.0).
use crate::shared::styles;
use gpui::{
    App, Bounds, Context, Entity, FocusHandle, Focusable, MouseButton, Render, Subscription,
    Window, div, point, prelude::*, px, size,
};
use gpui_ui_sdk::{
    input::editor::{Textarea, TextareaOptions},
    platform::{
        Align, BindLayerOptions, PositionOptions, Side, VirtualAnchor, bind_layer, position,
    },
    text::{EditorReplaceOptions, TextEditorAdapter, TextRange, text_field_adapter},
};
use std::rc::Rc;

const NOTE: &str = concat!(
    "Day one starts at the harbor market. Get there early for fresh bread, then walk the old town before the tour buses arrive.",
    "\n\nFerry tickets are cheaper online. Pack a warm jacket for the evening boat back, and leave room in the bag for olive oil.",
    "\n\nDinner on Saturday is booked for eight. Ask for a table on the terrace if the evening is warm."
);

const FORMATS: [(&str, &str, &str); 4] = [
    ("Bold", "**", "**"),
    ("Italic", "_", "_"),
    ("Underline", "<u>", "</u>"),
    ("Strikethrough", "~~", "~~"),
];

struct Writer {
    editor: Entity<Textarea>,
    adapter: Rc<dyn TextEditorAdapter>,
    selection: Option<TextRange>,
    dismissed: Option<TextRange>,
    pressing: bool,
    focus: [FocusHandle; 4],
    _updates: Option<Subscription>,
}

impl Writer {
    fn hide(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dismissed = self.selection;
        self.selection = None;
        self.editor.read(cx).focus_handle(cx).focus(window, cx);
        cx.notify();
    }
}

impl Render for Writer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        let toolbar_focused = self.focus.iter().any(|focus| focus.is_focused(window));
        if !toolbar_focused {
            let selection = self
                .adapter
                .selection(window, cx)
                .filter(|range| range.start != range.end);
            if selection != self.dismissed {
                self.dismissed = None;
            }
            self.selection =
                selection.filter(|range| Some(*range) != self.dismissed && !self.pressing);
        }
        let view = cx.weak_entity();
        let keyboard = self.focus[0].clone();
        let toolbar = self.selection.and_then(|range| {
            let start = self.adapter.rect_at(range.start, cx)?;
            let end = self.adapter.rect_at(range.end, cx)?;
            let bounds =
                Bounds::new(point(start.x, start.y), size(start.width, start.height)).union(
                    &Bounds::new(point(end.x, end.y), size(end.width, end.height)),
                );
            let focus = self.focus.clone();
            let adapter = self.adapter.clone();
            let editor = self.editor.clone();
            Some(position(
                VirtualAnchor::Rect(Rc::new(move || bounds)),
                move |_, _, _| {
                    let dismiss = view.clone();
                    let row = div()
                        .id("format-selection")
                        .debug_selector(|| "format-selection".into())
                        .role(gpui::Role::Toolbar)
                        .aria_label("Format text")
                        .flex()
                        .gap_1()
                        .p_1()
                        .bg(colors.paper)
                        .border_1()
                        .border_color(colors.line)
                        .rounded_md();
                    bind_layer(
                        row.children(FORMATS.into_iter().enumerate().map(
                            |(index, (label, before, after))| {
                                let adapter = adapter.clone();
                                let editor = editor.clone();
                                let view = view.clone();
                                let all = focus.clone();
                                div()
                                    .id(label)
                                    .track_focus(&focus[index])
                                    .tab_stop(index == 0)
                                    .role(gpui::Role::Button)
                                    .aria_label(label)
                                    .text_xs()
                                    .px_1()
                                    .child(label)
                                    .on_key_down(move |event: &gpui::KeyDownEvent, window, cx| {
                                        let target = match event.keystroke.key.as_str() {
                                            "left" => (index + all.len() - 1) % all.len(),
                                            "right" => (index + 1) % all.len(),
                                            _ => return,
                                        };
                                        all[target].focus(window, cx);
                                        window.prevent_default();
                                        cx.stop_propagation();
                                    })
                                    .on_click(move |_, window, cx| {
                                        let Some(selected) = editor
                                            .read(cx)
                                            .value()
                                            .get(range.start..range.end)
                                            .map(str::to_owned)
                                        else {
                                            return;
                                        };
                                        let formatted = selected
                                            .strip_prefix(before)
                                            .and_then(|text| text.strip_suffix(after))
                                            .map_or_else(
                                                || format!("{before}{selected}{after}"),
                                                str::to_owned,
                                            );
                                        adapter.replace(
                                            range,
                                            formatted.into(),
                                            EditorReplaceOptions::default(),
                                            window,
                                            cx,
                                        );
                                        let _ = view.update(cx, |this, cx| this.hide(window, cx));
                                    })
                            },
                        )),
                        BindLayerOptions::new(move |_, _, window, cx| {
                            let _ = dismiss.update(cx, |this, cx| this.hide(window, cx));
                        }),
                    )
                },
                PositionOptions {
                    side: Side::Top,
                    align: Align::Center,
                    side_offset: px(4.),
                    ..Default::default()
                },
                None,
            ))
        });
        let available = toolbar.is_some();
        styles::stack()
            .id("writer")
            .child("Weekend Trip")
            .child("Edited just now")
            .child(self.editor.clone())
            .children(toolbar)
            .capture_key_down(move |event: &gpui::KeyDownEvent, window, cx| {
                if available && event.keystroke.modifiers.alt && event.keystroke.key == "f10" {
                    keyboard.focus(window, cx);
                    window.prevent_default();
                    cx.stop_propagation();
                }
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.pressing = true;
                    this.dismissed = None;
                    cx.notify();
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.pressing = false;
                    cx.notify();
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.pressing = false;
                    cx.notify();
                }),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| {
        let editor = cx.new(|cx| {
            Textarea::new(
                TextareaOptions {
                    default_value: NOTE.into(),
                    label: "Weekend trip notes".into(),
                    rows: 5,
                    ..Default::default()
                },
                cx,
            )
        });
        let view = cx.weak_entity();
        let adapter = Rc::new(text_field_adapter(&editor));
        let updates = adapter.subscribe(
            Box::new(move |_, cx| {
                let _ = view.update(cx, |_, cx| cx.notify());
            }),
            cx,
        );
        Writer {
            editor,
            adapter,
            _updates: updates,
            selection: None,
            dismissed: None,
            pressing: false,
            focus: std::array::from_fn(|_| cx.focus_handle()),
        }
    })
}
