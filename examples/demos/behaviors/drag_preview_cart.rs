// Adapted from UI SDK's drag-preview-cart example (Apache-2.0).
use super::drag_preview_examples::{self, Example, PreviewDemo};
use crate::shared::{SANS_FONT, styles};
use gpui::{
    App, Bounds, Context, Div, FontWeight, Hsla, IntoElement, Pixels, Role, SharedString,
    TextAlign, TextRun, TransformationMatrix, Window, div, point, prelude::*, px, size,
};
use gpui_ui_sdk::{
    button::Button,
    platform::{AnnounceOptions, announce},
};

pub(super) const NAMES: [&str; 4] = ["Croissant", "Cookie", "Cake slice", "Coffee"];
const PRICES: [usize; 4] = [350, 200, 450, 300];
const ICONS: [&str; 4] = [
    "M6 7c2-4 10-4 12 0l-2 4H8L6 7ZM6 7 3 9l2 4 3-2m10-4 3 2-2 4-3-2M5 13l-2 6 6-3 2-5m8 2 2 6-6-3-2-5",
    "M21 11a5 5 0 0 1-5-7 9 9 0 1 0 5 7ZM8 9h.01M8 15h.01M13 18h.01M14 12h.01",
    "M4 12 16 4l4 7v8H4zM4 12h16M4 16h16m-9-9 3 2",
    "M4 9h13v6a4 4 0 0 1-4 4H8a4 4 0 0 1-4-4V9Zm13 1h2a2 2 0 0 1 0 4h-2M3 21h16M7 3v3m4-3v3m4-3v3",
];

#[derive(Default)]
pub(super) struct Cart(Vec<(usize, usize)>);

impl Cart {
    pub(super) fn add(&mut self, id: usize, window: &Window, cx: &mut App) {
        let count = if let Some((_, count)) = self.0.iter_mut().find(|(product, _)| *product == id)
        {
            *count += 1;
            *count
        } else {
            self.0.push((id, 1));
            1
        };
        say(
            format!("{} added. {count} in the cart.", NAMES[id]),
            window,
            cx,
        );
    }

    fn clear(&mut self, window: &Window, cx: &mut App) {
        if !self.0.is_empty() {
            self.0.clear();
            say("Cart cleared.".into(), window, cx);
        }
    }

    fn total(&self) -> String {
        dollars(self.0.iter().map(|&(id, count)| PRICES[id] * count).sum())
    }
}

fn say(text: String, window: &Window, cx: &mut App) {
    announce(
        text,
        AnnounceOptions {
            window: Some(window.window_handle()),
            ..Default::default()
        },
        cx,
    );
}

fn dollars(cents: usize) -> String {
    format!("${}.{:02}", cents / 100, cents % 100)
}

fn add_button(id: usize, cx: &Context<PreviewDemo>) -> impl IntoElement {
    let host = cx.weak_entity();
    let label: SharedString = format!("Add {} to Cart", NAMES[id]).into();
    Button::new()
        .id(("cart-add", id))
        .aria_label(label.clone())
        .on_click(move |_, window, cx| {
            let _ = host.update(cx, |this, cx| {
                this.cart.add(id, window, cx);
                cx.notify();
            });
        })
        .render(move |props, _, _, _| {
            let colors = styles::colors();
            props
                .apply(
                    div()
                        .h(px(28.))
                        .mx_2()
                        .mb_2()
                        .rounded_md()
                        .border_1()
                        .border_color(colors.line)
                        .bg(colors.surface_1)
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_xs()
                        .child("Add to Cart"),
                )
                .debug_selector(move || label.to_string())
                .focus_visible(styles::search_focus)
        })
}

fn clear_button(empty: bool, cx: &Context<PreviewDemo>) -> impl IntoElement {
    let host = cx.weak_entity();
    Button::new()
        .id("cart-clear")
        .aria_label("Clear")
        .disabled(empty)
        .focusable_when_disabled(true)
        .on_click(move |_, window, cx| {
            let _ = host.update(cx, |this, cx| {
                this.cart.clear(window, cx);
                cx.notify();
            });
        })
        .render(move |props, _, _, _| {
            let colors = styles::colors();
            props
                .apply(
                    div()
                        .h(px(28.))
                        .px_2()
                        .flex()
                        .items_center()
                        .rounded_md()
                        .text_xs()
                        .text_color(colors.muted)
                        .when(!empty, |button| {
                            button.hover(move |style| style.bg(colors.tint).text_color(colors.ink))
                        })
                        .child("Clear"),
                )
                .debug_selector(|| "Clear".to_owned())
                .focus_visible(styles::search_focus)
        })
}

pub(super) fn layout(host: &PreviewDemo, window: &Window, cx: &Context<PreviewDemo>) -> Div {
    let c = styles::colors();
    let narrow = window.viewport_size().width < px(500.);
    let menu = div()
        .id("bakery")
        .role(Role::List)
        .aria_label("Bakery")
        .grid()
        .grid_cols(2)
        .gap_2()
        .min_w_0()
        .when(narrow, |menu| menu.w_full().flex_none())
        .when(!narrow, |menu| menu.flex_1())
        .children(NAMES.iter().enumerate().map(|(id, &name)| {
            let dragging = host.preview.is_some() && host.source == Some(id);
            div()
                .id(("product", id))
                .role(Role::ListItem)
                .min_w_0()
                .flex()
                .flex_col()
                .rounded_lg()
                .border_1()
                .border_color(c.line_faint)
                .bg(c.surface_1)
                .child(
                    host.source_cell(id, cx)
                        .flex()
                        .flex_col()
                        .gap_2()
                        .p_2()
                        .rounded_lg()
                        .when(!dragging, |product| product.cursor_grab())
                        .when(dragging, |product| product.opacity(0.4).cursor_move())
                        .child(
                            div()
                                .h(px(56.))
                                .rounded_md()
                                .bg(c.tint)
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(styles::Icon(ICONS[id], 28.)),
                        )
                        .child(
                            styles::row()
                                .min_w_0()
                                .justify_between()
                                .text_sm()
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(name),
                                )
                                .child(styles::hint().flex_none().child(dollars(PRICES[id]))),
                        ),
                )
                .child(add_button(id, cx))
        }));
    let empty = host.cart.0.is_empty();
    let total = host.cart.total();
    let over = host.over == Some(0);
    let cart = host
        .target_cell(0)
        .role(Role::Group)
        .aria_label("Cart")
        .aria_value(format!("Total {total}"))
        .flex()
        .flex_col()
        .gap_2()
        .min_w_0()
        .p_3()
        .rounded_lg()
        .border_1()
        .bg(if over { c.tint } else { c.surface_1 })
        .border_color(if over { c.ink } else { c.line })
        .when(narrow, |cart| cart.w_full().min_h(px(200.)))
        .when(!narrow, |cart| cart.w(px(208.)).flex_none())
        .child(
            styles::row()
                .justify_between()
                .child(
                    div()
                        .id("cart-heading")
                        .role(Role::Heading)
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Cart"),
                )
                .child(clear_button(empty, cx)),
        )
        .child(if empty {
            styles::hint()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .child("Drag something here.")
                .into_any_element()
        } else {
            styles::stack()
                .id("cart-items")
                .role(Role::List)
                .gap_2()
                .flex_1()
                .children(host.cart.0.iter().map(|&(id, count)| {
                    let name = NAMES[id];
                    let quantity = format!("× {count}");
                    let price = dollars(PRICES[id] * count);
                    styles::row()
                        .id(("cart-line", id))
                        .role(Role::ListItem)
                        .aria_label(format!("{name} {quantity} {price}"))
                        .child(div().flex_1().min_w_0().truncate().child(name))
                        .child(styles::hint().child(quantity))
                        .child(div().flex_none().child(price))
                }))
                .into_any_element()
        })
        .child(
            styles::row()
                .border_t_1()
                .border_color(c.line_faint)
                .pt_2()
                .justify_between()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child("Total")
                .child(total),
        );
    div()
        .w_full()
        .flex()
        .gap_3()
        .items_stretch()
        .when(narrow, |layout| layout.flex_col())
        .child(menu)
        .child(cart)
}

fn paint_text(
    text: SharedString,
    bounds: Bounds<Pixels>,
    miniature: bool,
    color: Hsla,
    align: TextAlign,
    window: &mut Window,
    cx: &mut App,
) {
    let run = TextRun {
        len: text.len(),
        font: gpui::font(SANS_FONT),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line =
        window
            .text_system()
            .shape_line(text, px(if miniature { 12. } else { 14. }), &[run], None);
    let _ = line.paint(
        bounds.origin,
        px(20.),
        align,
        Some(bounds.size.width),
        window,
        cx,
    );
}

pub(super) fn paint(
    id: usize,
    over: bool,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let c = styles::colors();
    let edge = px(if over { 2. } else { 1. });
    let inset = px(8.);
    let width = (bounds.size.width - inset * 2.).max(px(0.));
    let picture = Bounds::new(bounds.origin + point(inset, inset), size(width, px(56.)));
    window.paint_quad(
        gpui::fill(
            Bounds::new(
                bounds.origin - point(edge, edge),
                size(
                    bounds.size.width + edge * 2.,
                    bounds.size.height + edge * 2.,
                ),
            ),
            if over { c.ink } else { c.line },
        )
        .corner_radii(px(10.)),
    );
    window.paint_quad(gpui::fill(bounds, c.surface_1).corner_radii(px(9.)));
    window.paint_quad(gpui::fill(picture, c.tint).corner_radii(px(5.)));
    let icon = Bounds::new(
        picture.center() - point(px(14.), px(14.)),
        size(px(28.), px(28.)),
    );
    let data = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="{}"/></svg>"#,
        ICONS[id]
    );
    let _ = window.paint_svg(
        icon,
        SharedString::default(),
        Some(data.as_bytes()),
        TransformationMatrix::unit(),
        c.ink.into(),
        cx,
    );
    let text_bounds = Bounds::new(
        picture.origin + point(px(0.), px(64.)),
        size(width, px(20.)),
    );
    paint_text(
        NAMES[id].into(),
        text_bounds,
        false,
        c.ink.into(),
        TextAlign::Left,
        window,
        cx,
    );
    paint_text(
        dollars(PRICES[id]).into(),
        text_bounds,
        true,
        c.muted.into(),
        TextAlign::Right,
        window,
        cx,
    );
    if over {
        let badge = Bounds::new(
            point(bounds.right() - px(14.), bounds.top() - px(8.)),
            size(px(22.), px(22.)),
        );
        window.paint_quad(gpui::fill(badge, c.ink).corner_radii(px(11.)));
        paint_text(
            "+1".into(),
            badge,
            true,
            c.paper.into(),
            TextAlign::Center,
            window,
            cx,
        );
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    drag_preview_examples::open(Example::Cart, window, cx)
}
