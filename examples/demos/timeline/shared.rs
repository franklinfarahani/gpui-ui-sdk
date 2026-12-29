use crate::shared::styles;
use gpui::{BoxShadow, FontWeight, SharedString, Window, prelude::*, px};
use gpui_ui_sdk::timeline::{
    Timeline, TimelineConnector, TimelineDescription, TimelineItem, TimelineMarker, TimelineStatus,
    TimelineTime, TimelineTitle,
};

pub(super) fn vertical(window: &Window, controls: bool, label: &'static str) -> Timeline {
    // Leave room for the stage inset and, when present, the button row.
    let inset = if controls { 88. } else { 36. };
    let height = (f32::from(window.viewport_size().height) - inset).max(0.);
    Timeline::new()
        .aria_label(label)
        .w_full()
        .max_h(px(height))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .p(px(5.))
}

pub(super) fn event(
    key: impl Into<SharedString>,
    title: &'static str,
    time: &'static str,
    description: Option<&'static str>,
    status: Option<TimelineStatus>,
    horizontal: bool,
) -> TimelineItem {
    let colors = styles::colors();
    let complete = status == Some(TimelineStatus::Complete);
    let current = status == Some(TimelineStatus::Current);
    let marker = TimelineMarker::new()
        .absolute()
        .left_0()
        .top_0()
        .size(px(16.))
        .rounded_full()
        .border_2()
        .border_color(if complete || current {
            colors.ink
        } else {
            colors.line
        })
        .bg(if complete { colors.ink } else { colors.paper })
        .flex()
        .items_center()
        .justify_center()
        .when(current, |marker| {
            marker.shadow(vec![
                BoxShadow::new(px(0.), px(0.), colors.line_faint.into()).spread_radius(px(4.)),
            ])
        })
        .when(status == Some(TimelineStatus::Upcoming), |marker| {
            marker.border_dashed()
        })
        .when(complete, |marker| {
            marker
                .text_color(colors.paper)
                .child(styles::Icon("M20 6 9 17l-5-5", 10.))
        });
    let connector = TimelineConnector::new()
        .absolute()
        .bg(if complete {
            colors.ink
        } else {
            colors.line_faint
        })
        .when(horizontal, |rail| {
            rail.left(px(20.)).right(px(4.)).top(px(7.)).h(px(2.))
        })
        .when(!horizontal, |rail| {
            rail.left(px(7.)).top(px(20.)).bottom(px(4.)).w(px(2.))
        })
        .with_state(|rail, state| rail.when(state.index + 1 == state.count, |rail| rail.hidden()));
    TimelineItem::new()
        .value(key)
        .relative()
        .rounded_md()
        .bg(colors.paper)
        .focus_visible(styles::search_focus)
        .when_some(status, |item, status| item.status(status))
        .flex()
        .flex_col()
        .when(horizontal, |item| {
            item.flex_1().min_w_0().pt(px(24.)).pr(px(8.))
        })
        .when(!horizontal, |item| {
            item.flex_none().pl(px(28.)).with_state(|item, state| {
                item.when(state.index + 1 < state.count, |item| item.pb(px(24.)))
            })
        })
        .child(connector)
        .child(marker)
        .child(
            TimelineTitle::new()
                .font_weight(FontWeight::MEDIUM)
                .child(title),
        )
        .child(
            TimelineTime::new()
                .text_xs()
                .text_color(colors.muted)
                .child(time),
        )
        .children(description.map(|text| TimelineDescription::new().mt_1().text_sm().child(text)))
}
