// Adapted from UI SDK's focus-recovery-tabs example (Apache-2.0).
use super::spatial_examples;
use crate::shared::styles;
use gpui::{
    App, Context, FocusHandle, IntoElement, KeyDownEvent, MouseButton, Render, Role, ScrollHandle,
    SharedString, Subscription, Window, div, prelude::*, px,
};
use gpui_ui_sdk::{
    focus::{FocusRecovery, Orientation, RovingFocus, create_focus_recovery, create_roving_focus},
    kernel::{Parts, commit},
    platform::{AnnounceOptions, announce, prepare_announcements},
};
use std::{cell::RefCell, rc::Rc};

const DRAFTS: [(&str, &str); 4] = [
    (
        "notes.md",
        "# Trip notes\n\nThe ferry leaves at nine.\nPack the tent the night before.\nAsk Sam about the stove.",
    ),
    ("budget.csv", "item,cost\nferry,48\ncampsite,60\nfood,85"),
    (
        "packing.txt",
        "Tent\nSleeping bags\nCamp stove\nRain jackets\nHeadlamps",
    ),
    (
        "route.txt",
        "Harbor to North Point, 40 min\nNorth Point to camp, 3 km on foot",
    ),
];

struct File {
    name: SharedString,
    draft: &'static str,
    row: FocusHandle,
    tab: FocusHandle,
    close: FocusHandle,
    _bindings: [Subscription; 2],
}

struct Workbench {
    files: Vec<File>,
    active: Rc<RefCell<Option<SharedString>>>,
    recovery_target: Rc<RefCell<FocusHandle>>,
    group: RovingFocus<()>,
    recovery: FocusRecovery<()>,
    parts: Parts,
    bar: ScrollHandle,
    add_focus: FocusHandle,
    panel_focus: FocusHandle,
    untitled: usize,
}

impl Workbench {
    fn insert(
        &mut self,
        name: SharedString,
        draft: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let part = self.parts.ensure("tab", &name, cx);
        commit(&part, Rc::new(()));
        let tab = part.focus().clone();
        let bound = self.group.bind(part, window, cx);
        let open = name.clone();
        let focused = cx.on_focus(&tab, window, move |this, _, cx| {
            this.open(&open);
            cx.notify();
        });
        let row = cx.focus_handle();
        self.recovery
            .bind(name.to_string(), (), row.clone(), window, cx);
        self.files.push(File {
            name,
            draft,
            row,
            tab,
            close: cx.focus_handle(),
            _bindings: [bound, focused],
        });
    }

    fn open(&self, name: &str) {
        if let Some(index) = self
            .files
            .iter()
            .position(|file| file.name.as_str() == name)
        {
            let file = &self.files[index];
            self.active.replace(Some(file.name.clone()));
            self.recovery_target.replace(file.tab.clone());
            self.bar.scroll_to_item(index);
        }
    }

    fn close(&mut self, name: &str, window: &Window, cx: &mut Context<Self>) {
        let Some(index) = self
            .files
            .iter()
            .position(|file| file.name.as_str() == name)
        else {
            return;
        };
        let file = self.files.remove(index);
        if self.active.borrow().as_deref() == Some(name) {
            if let Some(beside) = self.files.get(index).or_else(|| self.files.last()) {
                let beside = beside.name.clone();
                self.open(&beside);
            } else {
                self.active.replace(None);
                self.recovery_target.replace(self.add_focus.clone());
            }
        }
        self.recovery.unbind(&file.row, window, cx);
        announce(
            format!("{name} closed."),
            AnnounceOptions {
                window: Some(window.window_handle()),
                ..Default::default()
            },
            cx,
        );
        cx.notify();
    }

    fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.untitled += 1;
        let name: SharedString = format!("untitled-{}.txt", self.untitled).into();
        self.insert(name.clone(), "", window, cx);
        self.open(&name);
        self.group.focus(Some(name), window, cx);
        cx.notify();
    }
}

impl Render for Workbench {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.parts.begin_frame();
        let colors = styles::colors();
        let active = self.active.borrow().clone();
        let mut tabs = div()
            .id("open-files")
            .debug_selector(|| "open-files".into())
            .role(Role::TabList)
            .aria_label("Open files")
            .flex()
            .flex_1()
            .min_w_0()
            .overflow_x_scroll()
            .track_scroll(&self.bar);
        for (file, item) in self.files.iter().zip(self.group.items()) {
            let name = file.name.clone();
            let selected = active.as_ref() == Some(&name);
            let press = name.clone();
            let delete = name.clone();
            let close = name.clone();
            let close_label = format!("Close {name}");
            let close_focus = file.close.clone();
            tabs = tabs.child(
                div()
                    .id(name.clone())
                    .track_focus(&file.row)
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(px(36.))
                    .pr_1()
                    .border_r_1()
                    .border_color(colors.line)
                    .when(selected, |row| row.bg(colors.surface_1))
                    .child(
                        spatial_examples::button(
                            &self.group,
                            &item,
                            cx,
                            // Roving focus changes before GPUI delivers the focus
                            // listener. Paint the new panel with the focused tab.
                            Self::open,
                            move |this, _, cx| {
                                this.open(&press);
                                cx.notify();
                            },
                        )
                        .role(Role::Tab)
                        .aria_label(name.clone())
                        .aria_selected(selected)
                        .h_full()
                        .flex()
                        .items_center()
                        .text_sm()
                        .pl_3()
                        .pr_1()
                        .focus_visible(move |s| s.bg(colors.ink).text_color(colors.paper))
                        .capture_key_down(cx.listener(
                            move |this, event: &KeyDownEvent, window, cx| {
                                if event.keystroke.key == "delete" {
                                    window.prevent_default();
                                    cx.stop_propagation();
                                    this.close(&delete, window, cx);
                                }
                            },
                        ))
                        .child(name),
                    )
                    .child(
                        div()
                            .id("close")
                            .debug_selector({
                                let label = close_label.clone();
                                move || label
                            })
                            .role(Role::Button)
                            .aria_label(close_label)
                            .track_focus(&file.close)
                            .tab_stop(false)
                            .size(px(20.))
                            .rounded_sm()
                            .flex()
                            .items_center()
                            .justify_center()
                            .hover(move |style| style.bg(colors.tint))
                            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                close_focus.focus(window, cx);
                            })
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.close(&close, window, cx);
                            }))
                            .child(styles::Icon("M18 6 6 18M6 6l12 12", 12.)),
                    ),
            );
        }

        div()
            .w_full()
            .flex()
            .flex_col()
            .min_h(px(238.))
            .rounded_lg()
            .border_1()
            .border_color(colors.line)
            .bg(colors.surface_1)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .pr_1()
                    .h(px(36.))
                    .bg(colors.tint)
                    .child(tabs)
                    .child(
                        div()
                            .id("new-file")
                            .debug_selector(|| "New File".into())
                            .role(Role::Button)
                            .aria_label("New File")
                            .track_focus(&self.add_focus)
                            .tab_stop(true)
                            .size(px(28.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_md()
                            .hover(move |style| style.bg(colors.surface_1))
                            .focus_visible(move |s| s.bg(colors.ink).text_color(colors.paper))
                            .on_key_down(cx.listener(|this, key: &KeyDownEvent, window, cx| {
                                if key.keystroke.key == "enter" && !key.keystroke.modifiers.modified() {
                                    if !key.is_held {
                                        this.add(window, cx);
                                    }
                                    window.prevent_default();
                                    cx.stop_propagation();
                                }
                            }))
                            .on_click(cx.listener(|this, event, window, cx| {
                                if !matches!(event, gpui::ClickEvent::Keyboard(key) if key.button == gpui::KeyboardButton::Enter) {
                                    this.add(window, cx);
                                }
                            }))
                            .child(styles::Icon("M12 5v14M5 12h14", 14.)),
                    ),
            )
            .child(
                if let Some(file) = self
                    .files
                    .iter()
                    .find(|file| active.as_ref() == Some(&file.name))
                {
                    div()
                        .id("workbench-panel")
                        .debug_selector(|| "workbench-panel".into())
                        .role(Role::TabPanel)
                        .aria_label(file.name.clone())
                        .track_focus(&self.panel_focus)
                        .tab_stop(true)
                        .flex_1()
                        .px_4()
                        .py_3()
                        .focus_visible(move |style| style.border_1().border_color(colors.ink))
                        .children(file.draft.split('\n').enumerate().map(|(line, draft)| {
                            div()
                                .flex()
                                .gap_4()
                                .text_sm()
                                .min_h(px(20.))
                                .font_family(crate::shared::MONO_FONT)
                                .child(
                                    div()
                                        .w(px(18.))
                                        .text_right()
                                        .text_color(colors.muted)
                                        .child((line + 1).to_string()),
                                )
                                .child(draft.to_owned())
                        }))
                        .into_any_element()
                } else {
                    styles::hint()
                        .px_4()
                        .py_3()
                        .child("No open files.")
                        .into_any_element()
                },
            )
            .child(prepare_announcements(window, cx))
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |window, cx| {
        let active = Rc::new(RefCell::new(Some(SharedString::from(DRAFTS[0].0))));
        let preferred = active.clone();
        let mut options = spatial_examples::options("tab");
        options.orientation = Some(Rc::new(|| Orientation::Horizontal));
        options.remember = false;
        options.preferred = Some(Rc::new(move |item| {
            preferred.borrow().as_ref() == Some(&item.key)
        }));
        options.claims = options.preferred.clone();
        let add_focus = cx.focus_handle().tab_stop(true);
        let recovery_target = Rc::new(RefCell::new(add_focus.clone()));
        let target = recovery_target.clone();
        let mut demo = Workbench {
            files: Vec::new(),
            active,
            recovery_target,
            group: create_roving_focus(options),
            recovery: create_focus_recovery(move |_, _, _| Some(target.borrow().clone())),
            parts: Parts::default(),
            bar: ScrollHandle::new(),
            add_focus,
            panel_focus: cx.focus_handle().tab_stop(true),
            untitled: 0,
        };
        for (name, draft) in DRAFTS {
            demo.insert(name.into(), draft, window, cx);
        }
        demo.recovery_target.replace(demo.files[0].tab.clone());
        demo
    })
}
