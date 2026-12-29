// A root owns the popup. A controller follows the current root without
// extending its lifetime. Calls already in flight stay with the original popup.
use super::*;
use std::rc::Weak;

#[derive(Debug)]
pub(crate) struct PopupLink<P, R>(Rc<Binding<P, R>>);

#[derive(Debug)]
struct Binding<P, R> {
    target: RefCell<Weak<RefCell<Popup<P, R>>>>,
    #[cfg(debug_assertions)]
    before_attach: RefCell<Option<Vec<&'static str>>>,
}

impl<P, R> Clone for PopupLink<P, R> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}
impl<P, R> PopupLink<P, R> {
    pub(crate) fn new() -> Self {
        Self(Rc::new(Binding {
            target: RefCell::default(),
            #[cfg(debug_assertions)]
            before_attach: RefCell::new(Some(Vec::new())),
        }))
    }

    fn attach(&self, popup: &PopupController<P, R>) {
        self.0.target.replace(Rc::downgrade(&popup.0));
        #[cfg(debug_assertions)]
        self.0.before_attach.take();
    }

    pub(crate) fn current(&self) -> Option<PopupController<P, R>> {
        self.0
            .target
            .borrow()
            .upgrade()
            .map(PopupController)
            .filter(|popup| !popup.detached())
    }

    pub(crate) fn action(&self, _name: &'static str) -> Option<PopupController<P, R>> {
        #[cfg(debug_assertions)]
        if let Some(names) = self.0.before_attach.borrow_mut().as_mut()
            && !names.contains(&_name)
        {
            names.push(_name);
            crate::kernel::warn(
                format!("{_name}() was called before its component attached and did nothing."),
                None,
            );
        }
        self.current()
    }
}

impl<P, R> PopupController<P, R> {
    pub(crate) fn link(&self) -> PopupLink<P, R> {
        let link = PopupLink::new();
        link.attach(self);
        link
    }

    pub(crate) fn connect(&self, next: Option<PopupLink<P, R>>, window: &mut Window) {
        let mut popup = self.0.borrow_mut();
        match (&popup.controller, &next) {
            (Some(old), Some(new)) if Rc::ptr_eq(&old.0, &new.0) => return,
            (None, None) => return,
            _ => {}
        }
        if let Some(old) = popup.controller.take()
            && old.0.target.borrow().ptr_eq(&Rc::downgrade(&self.0))
        {
            old.0.target.take();
        }
        if let Some(next) = next {
            next.attach(self);
            popup.controller = Some(next);
        }
        // Triggers can be rendered in a different view from their owner.
        window.refresh();
    }
}

impl<P: Clone + PartialEq + 'static, R: Clone + 'static> PopupLink<P, R> {
    pub(crate) fn open<PayloadReason: Into<ChangeReason>, Reason: From<ChangeReason>>(
        &self,
        options: PopupOpenOptions<P, PayloadReason>,
        window: &mut Window,
        cx: &mut gpui::App,
    ) -> impl Future<Output = PopupResult<R, PopupResultReason<Reason>>> + use<P, R, PayloadReason, Reason>
    {
        // Start synchronously. Only the result waits, and it always belongs
        // to the root that received the request.
        let pending = self.action("open").map(|popup| {
            popup.open(
                PopupOpenOptions {
                    reason: options.reason.map(Into::into),
                    payload: options.payload,
                    event: options.event,
                    anchor: options.anchor,
                    signal: options.signal,
                },
                window,
                cx,
            )
        });
        async move {
            let result = match pending {
                Some(pending) => pending.await,
                None => PopupResult {
                    reason: ChangeReason::Unmount,
                    return_value: None,
                    source: ChangeSource::Programmatic,
                },
            };
            PopupResult {
                reason: match result.reason {
                    ChangeReason::Unmount => PopupResultReason::Unmount,
                    reason => PopupResultReason::Closed(reason.into()),
                },
                return_value: result.return_value,
                source: result.source,
            }
        }
    }
}

// The seven methods from popup.ts. Only the payload, return value and
// component reason unions vary between these public controllers.
macro_rules! popup_methods {
    ($reason:ty, $payload:ty, $result:ty $(, $capture:ident)?) => {
        /// Whether the popup is open.
        #[must_use]
        #[doc(alias = "isOpen")]
        pub fn is_open(&self) -> bool {
            self.link.current().is_some_and(|popup| popup.is_open())
        }
        /// Payload of the opening trigger.
        #[must_use]
        #[doc(alias = "getPayload")]
        pub fn get_payload(&self) -> Option<P> {
            self.link.current().and_then(|popup| popup.get_payload())
        }
        /// Open and await the result of closing.
        pub fn open(
            &self,
            options: $crate::popups::PopupOpenOptions<P, $payload>,
            window: &mut Window,
            cx: &mut App,
        ) -> impl Future<Output = $crate::popups::PopupResult<$result, $crate::popups::PopupResultReason<$reason>>> + use<P $(, $capture)?> {
            self.link.open(options, window, cx)
        }
        /// Propose an open or closed state.
        #[doc(alias = "setOpen")]
        pub fn set_open(
            &self,
            open: bool,
            options: $crate::popups::PopupChangeOptions<$reason>,
            window: &mut Window,
            cx: &mut App,
        ) -> bool {
            self.link.action("setOpen").is_some_and(|popup| {
                popup.set_open(open, options.into_shared(), window, cx)
            })
        }
        /// Close with an optional return value.
        pub fn close(
            &self,
            options: $crate::popups::PopupChangeOptions<$reason>,
            value: Option<$result>,
            window: &mut Window,
            cx: &mut App,
        ) -> bool {
            self.link.action("close").is_some_and(|popup| {
                popup.close(options.into_shared(), value, window, cx)
            })
        }
        /// Toggle the popup.
        pub fn toggle(
            &self,
            options: $crate::popups::PopupChangeOptions<$reason>,
            window: &mut Window,
            cx: &mut App,
        ) -> bool {
            self.link.action("toggle").is_some_and(|popup| {
                popup.toggle(options.into_shared(), window, cx)
            })
        }
        /// Focus the opening trigger, or the first trigger.
        pub fn focus(&self, window: &mut Window, cx: &mut App) {
            if let Some(popup) = self.link.action("focus") {
                popup.focus(window, cx);
            }
        }
    };
}
pub(crate) use popup_methods;
