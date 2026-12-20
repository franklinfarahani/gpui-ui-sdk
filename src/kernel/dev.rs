//! Upstream `foundation/kernel/dev.ts` and `dev-stub.ts`. Call `warn(message, None)`.
//! GPUI reports diagnostics on stderr in debug builds and omits them in release builds.

use std::{fmt::Display, rc::Rc};

use super::{Primitive, SlotFactory, SlotName};

/// Reports a development warning with an optional component name and instance ID.
/// Set the process environment variable `__UI_SDK_DEV__` to `false` to silence warnings.
///
/// # Panics
///
/// Panics in debug builds if development warnings are enabled and the process
/// environment variable `__UI_SDK_STRICT__` is `true`.
pub fn warn(message: impl Display, from: Option<(&str, Option<&str>)>) {
    if !enabled() {
        return;
    }
    let prefix = match from {
        Some((component, Some(id))) if !id.is_empty() => format!("{component}#{id}: "),
        Some((component, _)) => format!("{component}: "),
        None => String::new(),
    };
    assert!(
        std::env::var("__UI_SDK_STRICT__").as_deref() != Ok("true"),
        "[ui-sdk] {prefix}{message}"
    );
    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "kernel")))]
    WARNINGS.with_borrow_mut(|log| log.push(format!("{prefix}{message}")));
    eprintln!("[ui-sdk] {prefix}{message}");
}

pub(super) fn enabled() -> bool {
    cfg!(debug_assertions) && std::env::var("__UI_SDK_DEV__").as_deref() != Ok("false")
}

pub(super) fn warn_missing<P: Primitive>(slots: &Rc<SlotFactory<P>>, slot: SlotName, id: &str) {
    if enabled() && missing::first_warning(slots.clone(), slot) {
        warn(
            format_args!(
                "the \"{slot}\" part isn't defined. A part that ships with a feature registers it with `use` before it renders."
            ),
            Some((P::LABEL, Some(id))),
        );
    }
}

mod missing {
    use std::{
        any::Any,
        cell::RefCell,
        collections::HashSet,
        rc::{Rc, Weak},
    };

    use super::SlotName;

    #[derive(Default)]
    struct Warnings(Vec<(Weak<dyn Any>, HashSet<SlotName>)>);

    thread_local! {
        static MISSING: RefCell<Warnings> = RefCell::default();
    }

    pub(super) fn first_warning(slots: Rc<dyn Any>, slot: SlotName) -> bool {
        let weak = Rc::downgrade(&slots);
        MISSING.with_borrow_mut(|warnings| {
            warnings
                .0
                .retain(|(registered, _)| registered.strong_count() != 0);
            if let Some((_, warned)) = warnings
                .0
                .iter_mut()
                .find(|(registered, _)| registered.ptr_eq(&weak))
            {
                warned.insert(slot)
            } else {
                warnings.0.push((weak, HashSet::from([slot])));
                true
            }
        })
    }

    #[cfg(all(test, any(not(sdk_focus), sdk_focus = "kernel")))]
    #[test]
    fn missing_slot_warning_is_once_per_registry_and_name() {
        let first = Rc::new(());
        let second = Rc::new(());
        assert!(first_warning(first.clone(), "one"));
        assert!(!first_warning(first.clone(), "one"));
        assert!(first_warning(first, "two"));
        assert!(first_warning(second, "one"));
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "kernel")))]
thread_local! {
    pub(super) static WARNINGS: std::cell::RefCell<Vec<String>> = const {std::cell::RefCell::new(Vec::new())};
}
