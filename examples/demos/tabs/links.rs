use crate::shared::styles;
use gpui::{App, Bounds, Window, canvas, div, fill, point, prelude::*, px, size};
use gpui_ui_sdk::kernel::InputEvent;
use gpui_ui_sdk::tabs::{
    Tabs, TabsIndicator, TabsList, TabsOptions, TabsPanel, TabsPanelProps, TabsTab, TabsTabProps,
};
use std::rc::Rc;

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let items = [
        (
            "overview",
            "Overview",
            "Hollis Grant started this project in March. It has 14 open issues.",
        ),
        (
            "activity",
            "Activity",
            "Wren Takahashi merged 3 pull requests and closed 5 issues this week.",
        ),
        (
            "members",
            "Members",
            "Hollis Grant owns the project. Wren Takahashi and 3 others can edit it.",
        ),
    ];
    Tabs::with_options(TabsOptions {
        default_value: Some(Some("overview".into())),
        on_value_change: Some(Rc::new(|value, details, _, _| {
            if let Some(InputEvent::Click(event)) = details.event.as_ref()
                && event.modifiers().modified()
            {
                details.cancel();
                return;
            }
            if let Some(value) = value {
                crate::shared::follow_fragment(&format!("project-{value}"));
            }
        })),
        ..Default::default()
    })
    .flex()
    .flex_col()
    .gap_3()
    .child(
        TabsList::with_props(())
            .aria_label("Project")
            .relative()
            .flex()
            .gap_1()
            .rounded_md()
            .bg(colors.surface_2)
            .p_1()
            .children(items.map(|(value, label, _)| {
                TabsTab::with_props(TabsTabProps {
                    value: value.into(),
                    disabled: false,
                })
                .render(move |props, state, _, _| {
                    props.apply(
                        div()
                            .px_3()
                            .py_1()
                            .rounded_md()
                            .underline()
                            .when(state.selected, |tab| tab.bg(colors.paper)),
                    )
                })
                .child(label)
            }))
            .child(
                TabsIndicator::with_props(Default::default())
                    .absolute()
                    .size_full()
                    .with_state(move |indicator, state| {
                        let bounds = state.bounds;
                        indicator.child(
                            canvas(
                                |_, _, _| (),
                                move |_, (), window, _| {
                                    if let Some(bounds) = bounds {
                                        let line = Bounds::new(
                                            point(bounds.left(), bounds.bottom() - px(2.)),
                                            size(bounds.size.width, px(2.)),
                                        );
                                        window.paint_quad(fill(line, colors.ink));
                                    }
                                },
                            )
                            .size_full(),
                        )
                    }),
            ),
    )
    .children(items.map(|(value, _, content)| {
        TabsPanel::with_props(TabsPanelProps {
            value: value.into(),
            keep_mounted: false,
            ..Default::default()
        })
        .p_3()
        .text_color(colors.muted)
        .child(content)
    }))
}
