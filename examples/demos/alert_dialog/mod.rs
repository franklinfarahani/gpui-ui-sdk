demos!(
    animation,
    async_action,
    basic,
    confirm_anywhere,
    confirm,
    controlled,
    nested,
    queue,
    rtl,
    shortcut
);

use crate::shared::dialog::{actions, backdrop, button, description, panel, title};
use gpui::{AnyElement, App, Div, FocusHandle, SharedString, Window, div, prelude::*};
use gpui_ui_sdk::dialog::*;
use std::rc::Rc;

pub(crate) struct Question<P = ()> {
    pub(crate) root: Rc<AlertDialog<P>>,
    trigger: FocusHandle,
    content: FocusHandle,
    cancel: FocusHandle,
    answer: FocusHandle,
}

impl<P: Clone + PartialEq + 'static> Question<P> {
    pub(crate) fn new(options: AlertDialogOptions<P>, window: &mut Window, cx: &mut App) -> Self {
        Self {
            root: Rc::new(AlertDialog::new(options, window, cx)),
            trigger: cx.focus_handle().tab_stop(true),
            content: cx.focus_handle(),
            cancel: cx.focus_handle().tab_stop(true),
            answer: cx.focus_handle().tab_stop(true),
        }
    }

    fn trigger(
        &self,
        label: &'static str,
        shortcut: Option<&'static str>,
        solid: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        AlertDialogTrigger::bind(
            &self.root,
            label.into(),
            self.trigger.clone(),
            AlertDialogTriggerProps {
                shortcut: shortcut.map(Into::into),
                disabled: false,
                focusable_when_disabled: false,
                payload: None,
                label: Some(label.into()),
            },
            window,
            cx,
            |_| {
                button(label, solid)
                    .debug_selector(|| "alert-trigger".into())
                    .children(shortcut.map(|_| {
                        AlertDialogShortcut::bind(Default::default(), |state| {
                            div().ml_2().text_xs().child(state.text)
                        })
                    }))
            },
        )
    }

    pub(crate) fn shell(
        &self,
        question: impl Into<SharedString>,
        detail: impl Into<SharedString>,
    ) -> Div {
        let question = question.into();
        let detail = detail.into();
        panel().child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(AlertDialogTitle::bind(
                    &self.root,
                    question.clone(),
                    title(question),
                ))
                .child(AlertDialogDescription::bind(
                    &self.root,
                    detail.clone(),
                    description(detail),
                )),
        )
    }

    pub(crate) fn cancel(&self, label: impl Into<SharedString>) -> AnyElement {
        let label = label.into();
        AlertDialogClose::bind(
            &self.root,
            "cancel".into(),
            self.cancel.clone(),
            AlertDialogCloseProps {
                label: Some(label.clone()),
                ..Default::default()
            },
            |_| button(label, false),
        )
    }

    pub(crate) fn answer(&self, label: impl Into<SharedString>) -> AnyElement {
        let label = label.into();
        AlertDialogClose::bind(
            &self.root,
            "confirm".into(),
            self.answer.clone(),
            AlertDialogCloseProps {
                value: Some("confirm".into()),
                label: Some(label.clone()),
                ..Default::default()
            },
            |_| button(label, true),
        )
    }

    pub(crate) fn surface(
        &self,
        window: &mut Window,
        cx: &mut App,
        render: impl FnOnce(AlertDialogContentState<P>, &mut Window, &mut App) -> Div,
    ) -> Option<AnyElement> {
        AlertDialogContent::bind(
            &self.root,
            self.content.clone(),
            Default::default(),
            window,
            cx,
            render,
        )
    }

    pub(crate) fn backdrop(&self) -> Option<AnyElement> {
        AlertDialogBackdrop::bind(&self.root, |_| backdrop())
    }
}

#[track_caller]
fn question(window: &mut Window, cx: &mut App, options: AlertDialogOptions) -> Rc<Question> {
    window
        .use_state(cx, |window, cx| Rc::new(Question::new(options, window, cx)))
        .read(cx)
        .clone()
}

struct HostedQuestion {
    question: Rc<Question<ConfirmOptions>>,
    entry: ConfirmEntry,
}

impl Drop for HostedQuestion {
    fn drop(&mut self) {
        self.entry.done();
    }
}

pub(crate) fn hosted(
    entry: &gpui_ui_sdk::overlays::OverlayEntry,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    let confirm = entry.data.downcast_ref::<ConfirmEntry>()?.clone();
    let mounted =
        window.use_keyed_state(SharedString::from(entry.id.as_str()), cx, |window, cx| {
            let entry = confirm.clone();
            let question = Question::new(
                AlertDialogOptions {
                    controller: Some(confirm.controller.clone()),
                    on_open_change_complete: Some(Rc::new(move |open| {
                        if !open {
                            entry.done();
                        }
                    })),
                    ..Default::default()
                },
                window,
                cx,
            );
            HostedQuestion {
                question: Rc::new(question),
                entry: confirm.clone(),
            }
        });
    let question = mounted.read(cx).question.clone();
    if !question.root.api().is_open() {
        window.defer(cx, move |window, cx| confirm.open(window, cx));
    }
    let content = question.surface(window, cx, |state, _, _| {
        let options = state.payload.unwrap_or_default();
        question
            .shell(options.title, options.description.unwrap_or_default())
            .child(
                actions()
                    .child(question.cancel(options.cancel_label))
                    .child(question.answer(options.confirm_label)),
            )
    });
    Some(
        div()
            .children(question.backdrop())
            .children(content)
            .into_any_element(),
    )
}

struct HostRegistration {
    release: Box<dyn Fn()>,
    unsubscribe: Box<dyn Fn()>,
}

impl Drop for HostRegistration {
    fn drop(&mut self) {
        (self.unsubscribe)();
        (self.release)();
    }
}

pub(crate) fn host(
    overlays: &gpui_ui_sdk::overlays::Overlays,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let _registration = window.use_state(cx, |window, cx| {
        let app = window.to_async(cx);
        HostRegistration {
            release: Box::new(overlays.attach_host()),
            unsubscribe: Box::new(overlays.subscribe(move || {
                app.spawn(async move |cx| {
                    let _ = cx.update(|window, _| window.refresh());
                })
                .detach();
            })),
        }
    });
    let entries = overlays.entries();
    let children = entries
        .iter()
        .filter_map(|entry| {
            hosted(entry, window, cx).or_else(|| crate::shared::toast::hosted(entry, window, cx))
        })
        .collect::<Vec<_>>();
    div().children(children)
}
