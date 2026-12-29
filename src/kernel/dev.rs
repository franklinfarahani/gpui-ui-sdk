//! Upstream `foundation/kernel/dev.ts` and `dev-stub.ts`. Call `warn(message, None)`.
//! GPUI reports diagnostics on stderr in debug builds and omits them in release builds.

#[cfg(debug_assertions)]
pub(crate) mod events;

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
    #[cfg(debug_assertions)]
    events::emit(
        serde_json::json!({"type":"warn","message":message.to_string(),
        "component":from.map(|f|f.0),"id":from.and_then(|f|f.1)}),
    );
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

pub(crate) fn enabled() -> bool {
    cfg!(debug_assertions) && std::env::var("__UI_SDK_DEV__").as_deref() != Ok("false")
}

/// Distinct GPUI hosts retaining a keyed part, including cached views.
#[cfg(debug_assertions)]
pub(crate) struct KeyCheck {
    component: &'static str,
    id: gpui::SharedString,
    slot: SlotName,
    key: gpui::SharedString,
    hosts: std::cell::Cell<usize>,
    pending: std::cell::Cell<bool>,
    warned: std::cell::Cell<bool>,
}

#[cfg(debug_assertions)]
impl KeyCheck {
    pub(crate) fn new<P: Primitive>(
        id: &gpui::SharedString,
        slot: SlotName,
        key: &gpui::SharedString,
    ) -> Self {
        Self {
            component: P::LABEL,
            id: id.clone(),
            slot,
            key: key.clone(),
            hosts: Default::default(),
            pending: Default::default(),
            warned: Default::default(),
        }
    }

    pub(crate) fn attach(&self, lease: &Rc<super::Lease>, cx: &mut gpui::App) {
        self.hosts.set(self.hosts.get() + 1);
        if self.hosts.get() < 2 || self.pending.replace(true) {
            return;
        }
        // A move can mount the new host before the old one has been released.
        let weak = Rc::downgrade(lease);
        cx.defer(move |_| {
            let Some(lease) = weak.upgrade() else { return };
            let check = lease.key_check.get().expect("keyed host");
            check.pending.set(false);
            let shared = check.hosts.get() > 1;
            if !check.warned.replace(shared) && shared {
                warn(
                    format_args!(
                        "two \"{}\" parts share the key \"{}\". Give each an id or a unique value.",
                        check.slot, check.key
                    ),
                    Some((check.component, Some(&check.id))),
                );
            }
        });
    }

    pub(crate) fn detach(&self) {
        self.hosts.set(self.hosts.get() - 1);
        if self.hosts.get() < 2 && !self.pending.get() {
            self.warned.set(false);
        }
    }
}

#[cfg(debug_assertions)]
#[derive(Default)]
pub(crate) struct Control {
    previous: Option<bool>,
    released: bool,
}

#[cfg(debug_assertions)]
impl Control {
    pub(crate) fn update(&mut self, key: &str, controlled: bool, default: bool) -> Option<String> {
        if !enabled() {
            return None;
        }
        match self.previous.replace(controlled) {
            None if controlled && default => {
                let mut chars = key.chars();
                let first = chars.next()?.to_uppercase();
                let suffix = chars.as_str();
                Some(format!(
                    "got `{key}` and `default{first}{suffix}`. Pass one."
                ))
            }
            Some(true) if !controlled && !self.released => {
                self.released = true;
                Some(format!(
                    "stopped controlling `{key}`: it was passed and is now undefined, so the component keeps its last value."
                ))
            }
            _ => None,
        }
    }
}

#[cfg(debug_assertions)]
#[derive(Default)]
pub(super) struct Controls(std::collections::BTreeMap<&'static str, Control>);

#[cfg(debug_assertions)]
impl Controls {
    pub(super) fn report<P: Primitive>(&self, id: &str, action: &str) {
        let controlled: Vec<_> = self
            .0
            .iter()
            .filter_map(|(&k, v)| (v.previous == Some(true)).then_some(k))
            .collect();
        events::instance(P::NAME, id, action, &controlled);
    }

    pub(super) fn check<P: Primitive>(&mut self, id: &str, options: &P::Options) {
        if !enabled() {
            return;
        }
        P::controlled(options, |key, controlled, default| {
            // Form controls use a separate value for reset.
            let control = self.0.entry(key).or_default();
            let paired = control.previous.is_none()
                && controlled
                && default
                && matches!(key, "value" | "checked")
                && P::options().fields.contains_key("form");
            if let Some(message) = control.update(key, controlled, default && !paired) {
                warn(message, Some((P::LABEL, Some(id))));
            }
        });
    }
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

#[cfg(all(
    test,
    not(target_family = "wasm"),
    any(not(sdk_focus), sdk_focus = "kernel")
))]
#[test]
fn strict_native_warning_policy_respects_development_builds() {
    const CHILD: &str = "UI_SDK_STRICT_WARNING_TEST_CHILD";
    const WARNING: &str = "[ui-sdk] controls#main: the item is missing";
    const PRESS: &str =
        "[ui-sdk] strict: the \"item\" part has role ListBoxOption, which needs a press handler";
    if let Ok(case) = std::env::var(CHILD) {
        if case == "slot" {
            use crate::kernel::{
                Focusable, PartContext, PrimitiveContext, SlotDefinition, define_primitive,
            };
            struct Strict;
            impl Primitive for Strict {
                const NAME: &'static str = "strict";
                type Options = ();
                type State = ();
                type Key = ();
                fn state(_: &()) {}
                fn setup(_: &PrimitiveContext<Self>) -> Self {
                    Self
                }
                fn slots() -> SlotFactory<Self> {
                    SlotFactory::default().slot(
                        SlotDefinition::new("item", |_, _: &PartContext<Strict, ()>| ())
                            .role(gpui::accesskit::Role::ListBoxOption)
                            .focusable(|_, _| Focusable::Programmatic),
                    )
                }
            }
            let _factory = define_primitive::<Strict>();
        } else {
            warn("the item is missing", Some(("controls", Some("main"))));
        }
        return;
    }
    let (_, module) = module_path!().split_once("::").unwrap();
    let test = format!("{module}::strict_native_warning_policy_respects_development_builds");
    for (case, message) in [("direct", WARNING), ("slot", PRESS)] {
        for (strict, dev) in [("true", "true"), ("false", "true"), ("true", "false")] {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", &test, "--nocapture"])
                .env(CHILD, case)
                .env("__UI_SDK_STRICT__", strict)
                .env("__UI_SDK_DEV__", dev)
                .output()
                .unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(stdout.contains("running 1 test"), "{stdout}{stderr}");
            let emits_warning = cfg!(debug_assertions) && dev == "true";
            assert_eq!(stderr.contains(message), emits_warning, "{stderr}");
            assert_eq!(
                output.status.success(),
                !(emits_warning && strict == "true"),
                "{stdout}{stderr}"
            );
        }
    }
}
