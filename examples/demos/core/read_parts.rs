use super::test_confirm_button::labeled_checkbox;
use crate::shared::styles;
use gpui::{App, Context, Render, Window, div, prelude::*};
use gpui_ui_sdk::{
    checkbox::Checkbox,
    collapsible::{CollapsibleApi, CollapsibleOptions, CollapsiblePanelProps, CollapsibleState},
    kernel::{BaseSlotProps, define_primitive, part_attrs, part_present, part_state},
};
use std::rc::Rc;

struct ReadParts(bool);

impl Render for ReadParts {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut options = CollapsibleOptions::default();
        options.open = Some(self.0);
        let root = define_primitive::<CollapsibleApi>().create("details", options);
        let trigger = root
            .part::<_, CollapsibleState>("trigger", BaseSlotProps::default(), Rc::new(()), cx)
            .unwrap();
        let panel = root
            .part::<_, CollapsibleState>(
                "panel",
                BaseSlotProps::default(),
                Rc::new(CollapsiblePanelProps::default()),
                cx,
            )
            .unwrap();
        let attrs = part_attrs(&trigger);
        let renderer = part_state(&trigger);
        let report = format!(
            "part_attrs(trigger)\nrole {:?}, expanded {:?}, disabled {}\n\npart_state(trigger)\nopen {}, disabled {}\n\npart_present(panel)\n{}",
            attrs.role,
            attrs.expanded,
            attrs.disabled,
            renderer.open,
            renderer.disabled,
            part_present(&panel)
        );
        let view = cx.weak_entity();
        styles::stack()
            .child(labeled_checkbox(
                "Open it",
                Checkbox::new()
                    .id("read-open")
                    .checked(self.0)
                    .on_checked_change(move |value, _, _, cx| {
                        let _ = view.update(cx, |view, cx| {
                            view.0 = *value == true.into();
                            cx.notify();
                        });
                    }),
            ))
            .child(
                div()
                    .id("part-results")
                    .role(gpui::Role::Status)
                    .aria_label(report.clone())
                    .rounded_md()
                    .bg(styles::colors().surface_2)
                    .p_2()
                    .child(report),
            )
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_keyed_state("read-disclosure-parts", cx, |_, _| ReadParts(false))
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    #[gpui::test]
    fn reading_parts_tracks_the_open_checkbox_in_both_directions(cx: &mut TestAppContext) {
        let view = crate::tests::mount("core/read-parts", cx);
        for (keys, open) in [("tab", false), ("space", true), ("space", false)] {
            crate::tests::press(keys, view);
            view.simulate_event(gpui::KeyUpEvent {
                keystroke: gpui::Keystroke::parse(keys).unwrap(),
            });
            gpui_ui_sdk::testing::settle(view);
            assert_eq!(crate::tests::focused(view)["label"], "Open it");
            let statuses = crate::tests::nodes("Status", view);
            let report = statuses
                .iter()
                .filter_map(|node| node["label"].as_str())
                .find(|text| text.starts_with("part_attrs(trigger)"))
                .expect("part inspection results");
            assert!(
                report.contains(&format!("expanded Some({open})")),
                "{report}"
            );
            assert!(
                report.contains(&format!("open {open}, disabled false")),
                "{report}"
            );
            assert!(
                report.ends_with(&format!("part_present(panel)\n{open}")),
                "{report}"
            );
        }
    }
}
