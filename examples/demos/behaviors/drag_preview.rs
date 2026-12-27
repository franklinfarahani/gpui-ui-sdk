// Adapted from UI SDK's drag preview example (Apache-2.0).
use super::drag_preview_examples::{self, Example, PreviewDemo};
use crate::shared::styles;
use gpui::{
    App, Bounds, Context, Div, FontWeight, IntoElement, Pixels, Role, Window, div, prelude::*, px,
};

pub(super) const TAGS: [&str; 3] = ["Urgent", "Design", "Later"];

pub(super) fn layout(host: &PreviewDemo, cx: &Context<PreviewDemo>) -> Div {
    let colors = styles::colors();
    let controls = styles::row()
        .flex_wrap()
        .children(TAGS.into_iter().enumerate().map(|(id, tag)| {
            host.source_cell(id, cx)
                .role(Role::Button)
                .aria_label(tag)
                .tab_stop(true)
                .focus_visible(styles::search_focus)
                .h(px(28.))
                .px_3()
                .rounded_md()
                .border_1()
                .border_color(colors.line)
                .flex()
                .items_center()
                .text_size(px(13.))
                .bg(colors.surface_1)
                .hover(move |style| style.bg(colors.tint))
                .cursor_grab()
                .child(tag)
                .on_key_down(
                    cx.listener(move |host, event: &gpui::KeyDownEvent, window, cx| {
                        if event.keystroke.key == "enter" {
                            window.prevent_default();
                            cx.stop_propagation();
                            host.add_tag(id);
                            cx.notify();
                        }
                    }),
                )
        }));
    let tags: Vec<_> = host.values[0].iter().map(|id| TAGS[*id]).collect();
    let hint = "Drag a tag here.";
    let over = host.over == Some(0);
    let note = host
        .target_cell(0)
        .role(Role::Group)
        .aria_label("Note")
        .aria_value(if tags.is_empty() {
            hint.to_owned()
        } else {
            tags.join(", ")
        })
        .w_full()
        .min_h(px(96.))
        .flex()
        .flex_col()
        .gap_1()
        .p_3()
        .rounded_lg()
        .border_1()
        .when(!over, |note| {
            note.border_dashed()
                .border_color(colors.line)
                .bg(colors.surface_1)
        })
        .when(over, |note| note.border_color(colors.ink).bg(colors.tint))
        .child(div().font_weight(FontWeight::MEDIUM).child("Launch plan"))
        .child(
            styles::row()
                .flex_wrap()
                .when(tags.is_empty(), |row| row.child(styles::hint().child(hint)))
                .children(tags.into_iter().map(|tag| {
                    div()
                        .text_xs()
                        .rounded_md()
                        .bg(colors.surface_2)
                        .px_2()
                        .child(tag)
                })),
        );
    styles::stack().items_start().child(controls).child(note)
}

pub(super) fn paint(
    id: usize,
    over: bool,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let colors = styles::colors();
    let (background, foreground) = if over {
        (colors.ink, colors.paper)
    } else {
        (colors.surface_1, colors.ink)
    };
    window.paint_quad(gpui::fill(bounds, background).corner_radii(px(6.)));
    window.paint_quad(
        gpui::outline(bounds, colors.line, gpui::BorderStyle::Solid).corner_radii(px(6.)),
    );
    let tag = TAGS[id];
    let run = gpui::TextRun {
        len: tag.len(),
        font: gpui::font(crate::shared::SANS_FONT),
        color: foreground.into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window
        .text_system()
        .shape_line(tag.into(), px(13.), &[run], None);
    let _ = line.paint(
        bounds.origin + gpui::point((bounds.size.width - line.width) / 2., px(0.)),
        bounds.size.height,
        gpui::TextAlign::Left,
        None,
        window,
        cx,
    );
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    drag_preview_examples::open(Example::Tags, window, cx)
}
