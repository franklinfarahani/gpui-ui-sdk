// Adapted from UI SDK's popup-presets example (Apache-2.0).
use crate::shared::styles;
use gpui::{
    App, Context, Div, FocusHandle, FontWeight, IntoElement, Render, Role, Window, div, prelude::*,
    px,
};
use gpui_ui_sdk::{
    checkbox::{Checkbox, CheckboxIndicator},
    input::Input,
    popups::{
        DIALOG_PRESET, POPOVER_PRESET, PopupContentProps, PopupController, PopupPreset,
        PopupTriggerProps, TOOLTIP_PRESET, create_popup, popup_backdrop, popup_close,
        popup_content, popup_title, popup_trigger,
    },
};

const HELP: &str = "Filters narrow the list, and Rename changes the file's name.";

struct Preset {
    popup: PopupController,
    trigger: FocusHandle,
    content: FocusHandle,
}

impl Preset {
    fn new(preset: PopupPreset, cx: &mut App) -> Self {
        Self {
            popup: create_popup(preset, None, None),
            trigger: cx.focus_handle().tab_stop(true),
            content: cx.focus_handle(),
        }
    }

    fn trigger(
        &self,
        id: &'static str,
        label: &'static str,
        icon: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> gpui::AnyElement {
        popup_trigger(
            &self.popup,
            id.into(),
            self.trigger.clone(),
            None,
            PopupTriggerProps {
                label: Some(label.into()),
                ..Default::default()
            },
            window,
            cx,
            move |state| {
                let c = styles::colors();
                let button = div()
                    .id(id)
                    .role(Role::Button)
                    .aria_label(label)
                    .debug_selector(move || id.into())
                    .h(px(34.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(c.ink)
                    .bg(c.surface_1)
                    .when(state.open, |button| button.bg(c.tint))
                    .font_weight(FontWeight::MEDIUM)
                    .hover(move |style| style.bg(c.tint))
                    .focus_visible(styles::search_focus);
                if icon {
                    button.w(px(34.)).child(styles::Icon(
                        "M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0ZM9.09 9A3 3 0 0 1 15 10c0 2-3 2.5-3 4m0 3h.01",
                        16.,
                    ))
                } else {
                    button.px(px(14.)).child(label)
                }
            },
        )
    }

    fn content(
        &self,
        props: PopupContentProps,
        window: &mut Window,
        cx: &mut App,
        render: impl Fn(&PopupController) -> Div + 'static,
    ) -> Option<gpui::AnyElement> {
        let popup = self.popup.clone();
        popup_content(
            &self.popup,
            self.content.clone(),
            props,
            window,
            cx,
            move |_| render(&popup),
        )
    }
}

struct Presets {
    filters: Preset,
    rename: Preset,
    help: Preset,
}

fn title(popup: &PopupController, label: &'static str) -> impl IntoElement {
    popup_title(
        popup,
        label,
        div()
            .text_size(px(16.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(label),
    )
}

fn close(
    popup: &PopupController,
    id: &'static str,
    label: &'static str,
    solid: bool,
) -> impl IntoElement {
    let c = styles::colors();
    popup_close(
        popup,
        id,
        None,
        div()
            .id(id)
            .aria_label(label)
            .debug_selector(move || id.into())
            .h(px(28.))
            .px_3()
            .flex()
            .items_center()
            .justify_center()
            .rounded_md()
            .border_1()
            .border_color(c.ink)
            .text_sm()
            .font_weight(FontWeight::MEDIUM)
            .focus_visible(styles::search_focus)
            .bg(c.surface_2)
            .when(solid, |button| button.bg(c.ink).text_color(c.paper))
            .child(label),
    )
}

fn filters_panel(popup: &PopupController) -> Div {
    let c = styles::colors();
    let unread_only = Checkbox::new()
        .id("preset-unread-only")
        .aria_label("Unread only")
        .default_checked(true)
        .render(move |props, state, _, _| {
            let mark = div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(16.))
                .rounded_sm()
                .border_1()
                .border_color(c.line)
                .when(state.checked, |mark| {
                    mark.bg(c.ink).border_color(c.ink).text_color(c.paper)
                })
                .child(
                    CheckboxIndicator::new()
                        .map(styles::checkbox_indicator)
                        .child(styles::check_icon()),
                );
            props
                .apply(
                    styles::row()
                        .bg(c.surface_2)
                        .rounded_sm()
                        .text_sm()
                        .child(mark)
                        .child("Unread only"),
                )
                .debug_selector(|| "preset-unread-only".into())
                .focus_visible(styles::search_focus)
        });
    styles::stack()
        .debug_selector(|| "preset-filters-content".into())
        .w(px(224.))
        .p_3()
        .rounded_lg()
        .bg(c.surface_2)
        .shadow_lg()
        .child(title(popup, "Filters"))
        .child(unread_only)
        .child(
            div()
                .flex()
                .justify_end()
                .child(close(popup, "preset-done", "Done", false)),
        )
}

fn rename_panel(popup: &PopupController) -> Div {
    let c = styles::colors();
    styles::stack()
        .debug_selector(|| "preset-rename-content".into())
        .w(px(288.))
        .max_w_full()
        .p(px(18.))
        .gap_4()
        .rounded_lg()
        .bg(c.surface_2)
        .shadow_lg()
        .child(title(popup, "Rename file"))
        .child(
            Input::new()
                .id("preset-file-name")
                .aria_label("Name")
                .default_value("notes.md")
                .h(px(34.))
                .px_2()
                .border_1()
                .border_color(c.line)
                .rounded_md(),
        )
        .child(
            div()
                .flex()
                .justify_end()
                .child(close(popup, "preset-save", "Save", true)),
        )
}

fn help_panel(_: &PopupController) -> Div {
    let c = styles::colors();
    div()
        .debug_selector(|| "preset-help-content".into())
        .max_w(px(240.))
        .px_3()
        .py_2()
        .rounded_md()
        .bg(c.ink)
        .text_color(c.paper)
        .text_sm()
        .child(HELP)
}

impl Render for Presets {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let filters = self
            .filters
            .trigger("preset-filters", "Filters", false, window, cx);
        let rename = self
            .rename
            .trigger("preset-rename", "Rename", false, window, cx);
        let help = self.help.trigger("preset-help", "Help", true, window, cx);
        let offset = PopupContentProps {
            side_offset: Some(px(6.)),
            ..Default::default()
        };
        let dialog = PopupContentProps::default();
        // GPUI has no ::backdrop pseudo-element for the modal dialog.
        let backdrop = popup_backdrop(&self.rename.popup, &dialog, |_| {
            div()
                .size_full()
                .bg(styles::colors().paper.opacity(0.72))
                .into_any_element()
        });
        let rename_dialog = self
            .rename
            .content(dialog, window, cx, rename_panel)
            .map(|panel| styles::centered_dialog(panel, window));
        styles::row()
            .justify_center()
            .child(filters)
            .child(rename)
            .child(help)
            .children(
                self.filters
                    .content(offset.clone(), window, cx, filters_panel),
            )
            .child(backdrop)
            .children(rename_dialog)
            .children(self.help.content(
                PopupContentProps {
                    label: Some(HELP.into()),
                    ..offset
                },
                window,
                cx,
                help_panel,
            ))
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, cx| Presets {
        filters: Preset::new(POPOVER_PRESET, cx),
        rename: Preset::new(DIALOG_PRESET, cx),
        help: Preset::new(TOOLTIP_PRESET, cx),
    })
}

#[cfg(test)]
mod tests {
    use super::HELP;
    use crate::tests::{click, complete_key, focused, mount, nodes, press};
    use gpui::TestAppContext;
    use gpui_ui_sdk::testing::settle;

    #[gpui::test]
    fn popup_presets_filters_toggles_the_default_checked_option_and_closes(
        cx: &mut TestAppContext,
    ) {
        let view = mount("behaviors/popup-presets", cx);
        assert!(view.debug_bounds("preset-filters-content").is_none());
        click("preset-filters", view);
        settle(view);
        assert!(view.debug_bounds("preset-filters-content").is_some());
        assert_eq!(focused(view)["label"], "Unread only");
        assert_eq!(focused(view)["toggled"], "True");
        complete_key("space", view);
        assert_eq!(focused(view)["toggled"], "False");
        press("tab", view);
        assert_eq!(focused(view)["label"], "Done");
        complete_key("enter", view);
        assert!(view.debug_bounds("preset-filters-content").is_none());
        assert_eq!(focused(view)["label"], "Filters");
    }

    #[gpui::test]
    fn filters_allows_tab_to_leave_for_rename(cx: &mut TestAppContext) {
        let view = mount("behaviors/popup-presets", cx);
        press("tab enter", view);
        settle(view);
        assert_eq!(focused(view)["label"], "Unread only");
        press("tab tab", view);
        settle(view);
        assert_eq!(focused(view)["label"], "Rename");
        assert!(view.debug_bounds("preset-filters-content").is_none());
    }

    #[gpui::test]
    fn popup_presets_rename_traps_tab_and_returns_focus_after_save(cx: &mut TestAppContext) {
        let view = mount("behaviors/popup-presets", cx);
        click("preset-rename", view);
        settle(view);
        assert!(
            nodes("Dialog", view)
                .iter()
                .any(|node| node["label"] == "Rename file")
        );
        let panel = view.debug_bounds("preset-rename-content").unwrap();
        let viewport = view.update(|w, _| w.viewport_size());
        assert!((panel.center().x - viewport.width / 2.).abs() <= gpui::px(1.));
        assert!((panel.center().y - viewport.height / 2.).abs() <= gpui::px(1.));
        assert_eq!(focused(view)["label"], "Name");
        assert_eq!(focused(view)["value"], "notes.md");
        press("tab", view);
        assert_eq!(focused(view)["label"], "Save");
        press("tab", view);
        assert_eq!(focused(view)["label"], "Name");
        press("shift-tab", view);
        assert_eq!(focused(view)["label"], "Save");
        complete_key("enter", view);
        assert!(view.debug_bounds("preset-rename-content").is_none());
        assert_eq!(focused(view)["label"], "Rename");
    }

    #[gpui::test]
    fn popup_presets_help_focus_opens_tooltip_without_moving_focus(cx: &mut TestAppContext) {
        let view = mount("behaviors/popup-presets", cx);
        press("tab tab tab", view);
        settle(view);
        assert_eq!(focused(view)["label"], "Help");
        assert!(view.debug_bounds("preset-help-content").is_some());
        assert!(
            nodes("Tooltip", view)
                .iter()
                .any(|node| node["label"] == HELP)
        );
        press("escape", view);
        settle(view);
        assert!(view.debug_bounds("preset-help-content").is_none());
        assert_eq!(focused(view)["label"], "Help");
    }
}
