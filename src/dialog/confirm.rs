use super::*;
use crate::page::{OVERLAYS, Overlays};
use futures_channel::oneshot;
use std::collections::VecDeque;

/// The question and labels a host renders in its alert dialog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfirmOptions {
    /// The question.
    pub title: SharedString,
    /// What agreeing does.
    pub description: Option<SharedString>,
    /// Label of the button that returns `confirm`.
    #[doc(alias = "confirmLabel")]
    pub confirm_label: SharedString,
    /// Label of the other button.
    #[doc(alias = "cancelLabel")]
    pub cancel_label: SharedString,
}
impl Default for ConfirmOptions {
    fn default() -> Self {
        Self {
            title: SharedString::default(),
            description: None,
            confirm_label: "Continue".into(),
            cancel_label: "Cancel".into(),
        }
    }
}

struct Question<P> {
    payload: Option<P>,
    answer: RefCell<Option<oneshot::Sender<bool>>>,
    retired: RefCell<Option<oneshot::Sender<()>>>,
    opened: Cell<bool>,
    abort: RefCell<Option<gpui::Task<()>>>,
    opened_abort: RefCell<Option<oneshot::Sender<()>>>,
    owner: RefCell<Option<popups::PopupLink<P, String>>>,
    session: Cell<u64>,
    pending_open: Cell<bool>,
    entry_id: RefCell<Option<String>>,
}
struct Queue<P> {
    controller: AlertDialogController<P>,
    overlays: Overlays,
    hosted: Cell<usize>,
    questions: RefCell<VecDeque<Rc<Question<P>>>>,
}

/// A host receives one of these for an overlay of type `confirm`.
#[derive(Clone)]
pub struct ConfirmEntry<P = ConfirmOptions> {
    /// Attach this controller to the host's alert dialog.
    pub controller: AlertDialogController<P>,
    /// Payload supplied by the caller.
    pub payload: Option<P>,
    queue: Rc<Queue<P>>,
    question: Rc<Question<P>>,
    done: Rc<Cell<bool>>,
}
impl<P> std::fmt::Debug for ConfirmEntry<P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConfirmEntry")
            .field("opened", &self.question.opened.get())
            .finish_non_exhaustive()
    }
}

impl<P: Clone + PartialEq + 'static> ConfirmEntry<P> {
    /// Open once after mounting the alert dialog.
    pub fn open(&self, window: &mut Window, cx: &mut App) {
        if !self.done.get() && self.question.answer.borrow().is_some() {
            self.queue.open(&self.question, window, cx);
        }
    }
    /// Retire the entry after exit, or withdraw a question that never opened.
    pub fn done(&self) {
        if self.done.replace(true) {
            return;
        }
        self.queue.unmount(&self.question);
        if !self.question.opened.get() {
            self.question.resolve(false);
        }
    }
}

impl<P> Question<P> {
    fn resolve(&self, answer: bool) {
        if let Some(retire) = self.retired.take() {
            let _ = retire.send(());
        }
        self.reply(answer);
    }
    fn reply(&self, answer: bool) {
        self.abort.take();
        self.opened_abort.take();
        if let Some(send) = self.answer.take() {
            let _ = send.send(answer);
        }
    }
}

/// A callable confirmation queue and its optional application-owned controller.
#[derive(Clone)]
pub struct Confirm<P = ConfirmOptions> {
    /// Pass this to an alert dialog to render the questions yourself.
    pub controller: AlertDialogController<P>,
    queue: Rc<Queue<P>>,
}
impl<P> std::fmt::Debug for Confirm<P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Confirm")
            .field("queued", &self.queue.questions.borrow().len())
            .finish_non_exhaustive()
    }
}

/// Creates a FIFO confirmation queue, using the shared host registry by default.
#[must_use]
#[doc(alias = "createConfirm")]
pub fn create_confirm<P>(overlays: Option<Overlays>) -> Confirm<P> {
    let controller = create_alert_dialog_controller();
    Confirm {
        controller: controller.clone(),
        queue: Rc::new(Queue {
            controller,
            overlays: overlays.unwrap_or_else(|| OVERLAYS.with(Clone::clone)),
            hosted: Cell::default(),
            questions: RefCell::default(),
        }),
    }
}

impl<P: Clone + PartialEq + 'static> Queue<P> {
    fn unmount(&self, question: &Question<P>) {
        if let Some(id) = question.entry_id.take() {
            self.hosted.set(self.hosted.get() - 1);
            self.overlays.unmount(&id);
        }
    }
    fn open(self: &Rc<Self>, question: &Rc<Question<P>>, window: &mut Window, cx: &mut App) {
        if question.opened.replace(true) {
            return;
        }
        let (abort, signal) = oneshot::channel();
        question.opened_abort.replace(Some(abort));
        let answer = self.controller.open(
            popups::PopupOpenOptions {
                payload: question.payload.clone(),
                signal: Some(signal),
                ..Default::default()
            },
            window,
            cx,
        );
        // An abort belongs to this opening, even if the app hands the
        // external controller to another alert before it dispatches.
        if let Some(owner) = self.controller.link.current() {
            question.session.set(owner.session());
            question.pending_open.set(!owner.is_open());
            question.owner.replace(Some(owner.link()));
        }
        let question = question.clone();
        cx.spawn(async move |_| {
            question.resolve(answer.await.return_value.as_deref() == Some("confirm"));
        })
        .detach();
    }
    fn next(self: &Rc<Self>, window: &mut Window, cx: &mut App) {
        let current = self.questions.borrow().front().cloned();
        let Some(question) = current else {
            return;
        };
        if self.controller.link.current().is_some() && self.hosted.get() == 0 {
            self.open(&question, window, cx);
        } else {
            let entry = ConfirmEntry {
                controller: self.controller.clone(),
                payload: question.payload.clone(),
                queue: self.clone(),
                question: question.clone(),
                done: Rc::default(),
            };
            self.overlays.mount_before_notify("confirm", entry, |id| {
                self.hosted.set(self.hosted.get() + 1);
                question.entry_id.replace(Some(id.to_owned()));
            });
            #[cfg(debug_assertions)]
            if crate::kernel::dev::enabled()
                && let Some(id) = question.entry_id.borrow().clone()
            {
                let overlays = self.overlays.clone();
                let timer = cx
                    .background_executor()
                    .timer(std::time::Duration::from_secs(1));
                window
                    .spawn(cx, async move |_| {
                        timer.await;
                        if !overlays.has_host()
                            && overlays.entries().iter().any(|entry| entry.id == id)
                        {
                            crate::kernel::warn(
                                "A confirm opened, but no host renders it. Mount an overlay host once in your app.",
                                Some(("confirm", Some(&id))),
                            );
                        }
                    })
                    .detach();
            }
            window.refresh();
        }
    }
}

impl<P: Clone + PartialEq + 'static> Confirm<P> {
    /// Ask now or after prior questions. Sending on the signal withdraws this question.
    pub fn ask(
        &self,
        payload: Option<P>,
        mut signal: Option<oneshot::Receiver<()>>,
        window: &mut Window,
        cx: &mut App,
    ) -> impl Future<Output = bool> + use<P> {
        let (resolve, answer) = oneshot::channel();
        let (retire, retired) = oneshot::channel();
        let question = Rc::new(Question {
            payload,
            answer: RefCell::new(Some(resolve)),
            retired: RefCell::new(Some(retire)),
            opened: Cell::default(),
            abort: RefCell::default(),
            opened_abort: RefCell::default(),
            owner: RefCell::default(),
            session: Cell::default(),
            pending_open: Cell::default(),
            entry_id: RefCell::default(),
        });
        let queue = self.queue.clone();
        if signal
            .as_mut()
            .is_some_and(|rx| matches!(rx.try_recv(), Ok(Some(()))))
        {
            question.resolve(false);
        } else {
            let idle = queue.questions.borrow().is_empty();
            queue.questions.borrow_mut().push_back(question.clone());
            if let Some(signal) = signal {
                let weak = Rc::downgrade(&question);
                let queue = Rc::downgrade(&queue);
                question
                    .abort
                    .replace(Some(window.spawn(cx, async move |cx| {
                        if signal.await.is_err() {
                            return;
                        }
                        let (Some(queue), Some(question)) = (queue.upgrade(), weak.upgrade())
                        else {
                            return;
                        };
                        _ = cx.update(|window, _| {
                            if question.opened.get() {
                                let Some(owner) = question
                                    .owner
                                    .borrow()
                                    .as_ref()
                                    .and_then(|link| link.current())
                                else {
                                    return;
                                };
                                let session = owner.session();
                                let opened = question.session.get();
                                if session == opened
                                    || question.pending_open.get()
                                        && session == opened.wrapping_add(1)
                                {
                                    let request = question.opened_abort.take();
                                    if request.is_some_and(|abort| abort.send(()).is_ok()) {
                                        question.reply(false);
                                    }
                                }
                            } else {
                                question.resolve(false);
                                queue.unmount(&question);
                                window.refresh();
                            }
                        });
                    })));
            }
            if idle {
                queue.next(window, cx);
            }
        }
        window
            .spawn(cx, async move |cx| {
                let _ = retired.await;
                _ = cx.update(|window, cx| {
                    let mut waiting = queue.questions.borrow_mut();
                    let was_first = waiting
                        .front()
                        .is_some_and(|first| Rc::ptr_eq(first, &question));
                    waiting.retain(|q| !Rc::ptr_eq(q, &question));
                    drop(waiting);
                    if was_first {
                        queue.next(window, cx);
                    }
                });
            })
            .detach();
        async move { answer.await.unwrap_or(false) }
    }
}

thread_local! {
    static SHARED:Confirm=create_confirm(None);
}

/// Ask through the shared overlay host. Only a Close value of `"confirm"` accepts.
pub fn confirm(
    options: ConfirmOptions,
    window: &mut Window,
    cx: &mut App,
) -> impl Future<Output = bool> + use<> {
    SHARED.with(|queue| queue.ask(Some(options), None, window, cx))
}
