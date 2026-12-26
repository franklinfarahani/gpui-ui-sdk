// Adapted from UI SDK's Create Listbox examples (Apache-2.0).
use gpui::{App, Context, FocusHandle, Render, SharedString, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    listbox::{
        Listbox, ListboxActivation, ListboxItem, ListboxItemIndicator, ListboxOptions, ListboxValue,
    },
    popups::{
        POPOVER_PRESET, PopupContentProps, PopupController, PopupTriggerProps, create_popup,
        popup_content, popup_trigger,
    },
};

const PEOPLE: [(&str, &str); 6] = [
    ("Amara", "Design"),
    ("Ben", "Finance"),
    ("Chidi", "Away"),
    ("Elena", "Sales"),
    ("Mateo", "Design"),
    ("Maya", "Product"),
];

struct Picker {
    popup: PopupController,
    trigger: FocusHandle,
    panel: FocusHandle,
    selected: SharedString,
    finish: bool,
}

impl Render for Picker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = crate::shared::styles::colors();
        if self.finish {
            self.finish = false;
            self.popup.close(Default::default(), None, window, cx);
        }
        let name = self.selected.clone();
        let trigger = popup_trigger(
            &self.popup,
            "assignee".into(),
            self.trigger.clone(),
            None,
            PopupTriggerProps {
                label: Some(format!("Assignee, {name}").into()),
                ..Default::default()
            },
            window,
            cx,
            move |_| {
                div()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .child(name)
            },
        );
        let owner = cx.weak_entity();
        let app = cx.to_async();
        let selected = self.selected.clone();
        let panel = popup_content(
            &self.popup,
            self.panel.clone(),
            PopupContentProps {
                label: Some("Assign to".into()),
                ..Default::default()
            },
            window,
            cx,
            move |_| {
                let mut options = ListboxOptions::default().on_value_change({
                    let app = app.clone();
                    let owner = owner.clone();
                    move |value, _| {
                        if let ListboxValue::Single(Some(value)) = value
                            && let Some(name) = value.get::<SharedString>().cloned()
                        {
                            let owner = owner.clone();
                            app.spawn(async move |cx| {
                                _ = owner.update(cx, |view, cx| {
                                    view.selected = name;
                                    view.finish = true;
                                    cx.notify();
                                });
                            })
                            .detach();
                        }
                    }
                });
                options.activation = Some(ListboxActivation::Manual);
                options.value = Some(ListboxValue::Single(Some(selected.clone().into())));
                div()
                    .w(px(200.))
                    .p_2()
                    .rounded_md()
                    .border_1()
                    .border_color(colors.line)
                    .bg(colors.paper)
                    .child(
                        Listbox::with_options(options)
                            .aria_label("Teammates")
                            .children(PEOPLE.into_iter().map(|(name, team)| {
                                ListboxItem::new(SharedString::from(name))
                                    .disabled(team == "Away")
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .justify_between()
                                    .px_2()
                                    .py_1()
                                    .rounded_md()
                                    .with_state(move |row, state| {
                                        row.when(state.highlighted, |row| row.bg(colors.surface_2))
                                            .when(state.disabled, |row| {
                                                row.text_color(colors.muted)
                                            })
                                    })
                                    .child(name)
                                    .child(div().text_xs().child(team))
                                    .child(ListboxItemIndicator::new(false).child("✓"))
                            })),
                    )
            },
        );
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(div().child("Plan the spring picnic"))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child("Assignee")
                    .child(trigger),
            )
            .children(panel)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_keyed_state("demo-assignee", cx, |_, cx| Picker {
        popup: create_popup(POPOVER_PRESET, None, None),
        trigger: cx.focus_handle().tab_stop(true),
        panel: cx.focus_handle(),
        selected: "Maya".into(),
        finish: false,
    })
}
