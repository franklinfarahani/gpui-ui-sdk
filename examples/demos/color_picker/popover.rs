use super::*;
use gpui::{Context, FocusHandle, Render};
use gpui_ui_sdk::popups::{
    POPOVER_PRESET, PopupContentProps, PopupController, PopupTriggerProps, create_popup,
    popup_content, popup_trigger,
};

struct Panel(Entity<ColorPicker>);

impl Render for Panel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        ColorPicker::bind(&self.0, |root, window, cx| {
            named("Background", compact(root, window, cx))
        })
    }
}

struct Preview {
    popup: PopupController<(), String>,
    trigger: FocusHandle,
    content: FocusHandle,
    root: Entity<ColorPicker>,
    panel: Entity<Panel>,
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let color = paint(self.root.read(cx).state().color);
        let trigger = popup_trigger(
            &self.popup,
            "background".into(),
            self.trigger.clone(),
            None,
            PopupTriggerProps {
                label: Some("Background".into()),
                ..Default::default()
            },
            window,
            cx,
            |_| div().size(px(28.)).rounded(px(4.)).bg(color).child(" "),
        );
        let panel = self.panel.clone();
        let content = popup_content(
            &self.popup,
            self.content.clone(),
            PopupContentProps::default(),
            window,
            cx,
            move |_| {
                div()
                    .w(px(190.))
                    .p(px(10.))
                    .bg(rgb(0xffffff))
                    .child(panel.clone())
            },
        );
        stack().child("Background").child(trigger).children(content)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let root = window.use_state(cx, |_, cx| {
        picker(
            ColorPickerOptions {
                default_value: Some("#22c55e".into()),
                ..Default::default()
            },
            cx,
        )
    });
    window.use_state(cx, |_, cx| {
        let panel = cx.new(|_| Panel(root.clone()));
        cx.observe(&root, |_, _, cx| cx.notify()).detach();
        Preview {
            popup: create_popup(POPOVER_PRESET, None, None),
            trigger: cx.focus_handle().tab_stop(true),
            content: cx.focus_handle(),
            root,
            panel,
        }
    })
}
