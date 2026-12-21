use crate::shared::styles;
use gpui::{
    App, ScrollStrategy, SharedString, UniformListScrollHandle, Window, div, prelude::*, px,
    relative, uniform_list,
};
use gpui_ui_sdk::waterfall::{
    Waterfall, WaterfallBar, WaterfallDataItem, WaterfallIndicator, WaterfallOptions, WaterfallRow,
    WaterfallRowHeader, WaterfallRowProps, visible_waterfall_rows,
};
use std::rc::Rc;

fn trace() -> Vec<WaterfallDataItem> {
    (1..=2000)
        .map(|job| {
            let start = f64::from(job - 1) * 4.;
            WaterfallDataItem {
                value: format!("job-{job}").into(),
                label: format!("job {job}").into(),
                start,
                duration: 60.,
                children: Some(
                    (1..=4)
                        .map(|step| WaterfallDataItem {
                            value: format!("job-{job}/step-{step}").into(),
                            label: format!("step {step}").into(),
                            start: start + f64::from(step - 1) * 15.,
                            duration: 15.,
                            children: None,
                        })
                        .collect(),
                ),
            }
        })
        .collect()
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let items = window.use_state(cx, |_, _| trace()).read(cx).clone();
    let expanded = window.use_state(cx, |_, _| vec![SharedString::from("job-1")]);
    let open = expanded.read(cx).clone();
    let scroll = window
        .use_state(cx, |_, _| UniformListScrollHandle::new())
        .read(cx)
        .clone();
    let reveal = scroll.clone();
    let rows: Rc<[_]> = visible_waterfall_rows(&items, &open)
        .into_iter()
        .map(|row| {
            (
                row.item.value.clone(),
                row.item.label.clone(),
                row.item.children.is_some(),
                row.level,
            )
        })
        .collect();
    Waterfall::with_options(WaterfallOptions {
        items,
        range: Some([0., 400.]),
        expanded: Some(open),
        on_expanded_change: Some(Rc::new(move |open, _, _, cx| {
            expanded.update(cx, |expanded, cx| {
                expanded.clone_from(open);
                cx.notify();
            });
        })),
        on_highlight: Some(Rc::new(move |_, details, _, _| {
            if let Some(index) = details.index {
                reveal.scroll_to_item(index, ScrollStrategy::Nearest);
            }
        })),
        ..Default::default()
    })
    .aria_label("Build trace")
    .child(
        uniform_list("waterfall-trace", rows.len(), move |range, _, _| {
            range
                .map(|index| {
                    let (value, label, branch, level) = &rows[index];
                    WaterfallRow::with_props(WaterfallRowProps {
                        value: value.clone(),
                    })
                    .h(px(32.))
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        WaterfallRowHeader::with_props(())
                            .flex()
                            .items_center()
                            .gap_2()
                            .w(px(112.))
                            .pl(px(8. + (*level - 1) as f32 * 16.))
                            .when(*branch, |header| {
                                header.child(WaterfallIndicator::with_props(()).with_state(
                                    |indicator, state| {
                                        indicator.child(if state.expanded { "⌄" } else { "›" })
                                    },
                                ))
                            })
                            .child(label.clone()),
                    )
                    .child(
                        WaterfallBar::with_props(()).render(move |props, state, _, _| {
                            props.apply(
                                div().relative().flex_1().h_4().overflow_hidden().child(
                                    div()
                                        .absolute()
                                        .left(relative(state.start as f32 / 100.))
                                        .w(relative(state.size as f32 / 100.))
                                        .h_4()
                                        .rounded_sm()
                                        .bg(colors.ink),
                                ),
                            )
                        }),
                    )
                })
                .collect()
        })
        .h(px(288.))
        .track_scroll(&scroll),
    )
}
