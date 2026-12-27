// Adapted from UI SDK's auto-scroll-queue example (Apache-2.0).
use super::reorder_preview;
use crate::shared::styles;
use gpui::{App, Div, IntoElement, Window, div, prelude::*, px};

pub(super) const EPISODES: &[(&str, &str, &str)] = &[
    ("bread", "Bread for Beginners", "42 min"),
    ("maps", "How Maps Get Made", "38 min"),
    ("tea", "A Short History of Tea", "51 min"),
    ("cats", "Why Cats Purr", "24 min"),
    ("sky", "The Night Sky in Winter", "47 min"),
    ("balcony", "Gardening on a Balcony", "33 min"),
    ("whistle", "Learning to Whistle", "19 min"),
    ("bicycle", "The Story of the Bicycle", "56 min"),
    ("soup", "Soup Season", "28 min"),
    ("bridges", "How Bridges Stay Up", "44 min"),
    ("birds", "Birds You Hear at Dawn", "36 min"),
    ("chair", "Fixing a Wobbly Chair", "22 min"),
    ("blue", "The Color Blue", "41 min"),
    ("trains", "Trains Across the Mountains", "58 min"),
    ("pickles", "Pickles, Explained", "27 min"),
    ("clouds", "A Field Guide to Clouds", "35 min"),
];

pub(super) fn episode(key: &str) -> Option<(&'static str, &'static str)> {
    EPISODES
        .iter()
        .find(|item| item.0 == key)
        .map(|&(_, title, length)| (title, length))
}

pub(super) const GRIP: f32 = 32.;

pub(super) fn row(row: Div, title: &'static str, length: &'static str) -> Div {
    let colors = styles::colors();
    let dots = || {
        div()
            .flex()
            .gap_1()
            .children((0..2).map(|_| div().size(px(3.)).rounded_full().bg(colors.muted)))
    };
    row.pr_3()
        .child(
            div()
                .w(px(GRIP))
                .h_full()
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(2.))
                .items_center()
                .justify_center()
                .cursor_grab()
                .children([dots(), dots(), dots()]),
        )
        .child(div().flex_1().min_w_0().truncate().child(title))
        .child(
            div()
                .flex_none()
                .ml_2()
                .text_sm()
                .text_color(colors.muted)
                .child(length),
        )
}

// GPUI's scroll_to_item aligns a row to the outer edge. Preserve the
// list's scroll padding at both ends, including during a keyboard move.
pub(super) fn reveal(scroll: &gpui::ScrollHandle, index: usize) {
    let (Some(first), Some(row)) = (scroll.bounds_for_item(0), scroll.bounds_for_item(index))
    else {
        return;
    };
    let viewport = scroll.bounds();
    let inset = first.top() - viewport.top();
    let mut offset = scroll.offset();
    let top = first.top() - row.top();
    let bottom = viewport.bottom() - inset - row.bottom();
    offset.y = offset.y.max(bottom).min(top);
    scroll.set_offset(offset);
}

pub(super) fn header(count: usize) -> impl IntoElement {
    let colors = styles::colors();
    styles::row()
        .flex_none()
        .justify_between()
        .py_3()
        .px_4()
        .border_b_1()
        .border_color(colors.line)
        .child(
            div()
                .id("up-next-heading")
                .role(gpui::Role::Heading)
                .child("Up Next"),
        )
        .child(
            div()
                .text_sm()
                .text_color(colors.muted)
                .child(format!("{count} episodes")),
        )
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    reorder_preview::open(reorder_preview::QueueKind::Episodes, window, cx)
}
