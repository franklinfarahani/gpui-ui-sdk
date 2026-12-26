use crate::shared::styles;
use gpui::{Animation, AnimationExt, App, SharedString, Window, div, prelude::*, px};
use gpui_ui_sdk::tabs::{
    Tabs, TabsList, TabsOptions, TabsPanel, TabsPanelProps, TabsTab, TabsTabProps,
};
use std::rc::Rc;
use std::time::Duration;

const ITEMS: [(&str, &str, &str); 3] = [
    (
        "overview",
        "Overview",
        "The launch is on track for Friday, with 4 of 6 tasks done.",
    ),
    (
        "activity",
        "Activity",
        "Inès Moreau deployed to production and Kofi Mensah left a review.",
    ),
    (
        "settings",
        "Settings",
        "Rename the project, transfer it to another team or archive it.",
    ),
];

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let selection = window.use_state(cx, |_, _| (0_usize, 0.0_f32, 0_u64));
    let (index, direction, revision) = *selection.read(cx);
    let colors = styles::colors();

    Tabs::with_options(TabsOptions {
        value: Some(Some(SharedString::from(ITEMS[index].0))),
        on_value_change: Some(Rc::new(move |selected, _, _, cx| {
            let Some(next) = ITEMS
                .iter()
                .position(|(value, _, _)| Some(*value) == selected.as_deref())
            else {
                return;
            };
            selection.update(cx, |(index, direction, revision), cx| {
                *direction = if next > *index { 1.0 } else { -1.0 };
                *index = next;
                *revision += 1;
                cx.notify();
            });
        })),
        ..Default::default()
    })
    .flex()
    .flex_col()
    .gap_3()
    .child(
        TabsList::with_props(())
            .aria_label("Project")
            .flex()
            .gap_1()
            .rounded_md()
            .bg(colors.surface_2)
            .p_1()
            .children(ITEMS.map(|(value, label, _)| {
                TabsTab::with_props(TabsTabProps {
                    value: value.into(),
                    disabled: false,
                })
                .px_3()
                .py_1()
                .rounded_md()
                .with_state(move |tab, state| tab.when(state.selected, |tab| tab.bg(colors.paper)))
                .child(label)
            })),
    )
    .child(
        div()
            .relative()
            .overflow_hidden()
            .children(ITEMS.map(|(value, _, text)| {
                TabsPanel::with_props(TabsPanelProps {
                    value: value.into(),
                    exit_duration: Duration::from_millis(150),
                    ..Default::default()
                })
                .render(move |props, state, _, cx| {
                    let exiting = state.exiting;
                    let panel = props.apply(
                        div()
                            .relative()
                            .p_3()
                            .text_color(colors.muted)
                            .child(text)
                            .when(exiting, |panel| panel.absolute().inset_0()),
                    );
                    if revision == 0 || cx.reduce_motion() {
                        panel.into_any_element()
                    } else {
                        panel
                            .with_animation(
                                SharedString::from(format!("{value}-{revision}")),
                                Animation::new(Duration::from_millis(150)),
                                move |panel, progress| {
                                    let (x, opacity) = if exiting {
                                        (-12. * direction * progress, 1. - progress)
                                    } else {
                                        (12. * direction * (1. - progress), progress)
                                    };
                                    panel.left(px(x)).opacity(opacity)
                                },
                            )
                            .into_any_element()
                    }
                })
            })),
    )
}
