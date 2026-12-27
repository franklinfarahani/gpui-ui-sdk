//! Upstream: `label` in `@ui-sdk/core`, `packages/core/src/components/label/label.ts`.
//!
//! ```
//! # use gpui::prelude::*;
//! # use gpui_ui_sdk::label::*;
//! # fn email() -> impl IntoElement {
//! Label::new().html_for("email").child("Email")
//! # }
//! ```
//!
//! Label: names a control, and activates it when pressed. It names the control
//! inside it, or the one its `html_for` points at by id.

use crate::{
    foundation::forms::{Control, Members},
    kernel::{PartContext, Primitive, PrimitiveContext, PrimitiveInstance, SlotDefinition},
    parts::{NamedRoot, PartSpec, Root, RootPart},
};
use gpui::{App, SharedString, Window, accesskit::Role};
use std::{
    cell::RefCell,
    cmp::Reverse,
    collections::HashMap,
    rc::{Rc, Weak},
};

/// The label's options.
#[derive(Debug, Clone, Default)]
pub struct LabelOptions {
    /// Enable diagnostics.
    pub debug: bool,
    html_for: Option<SharedString>,
}

/// The label's API.
pub struct LabelApi {
    context: PrimitiveContext<Self>,
    inside: Members<dyn Control>,
}

impl std::fmt::Debug for LabelApi {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LabelApi")
            .field("context", &self.context)
            .finish_non_exhaustive()
    }
}

/// Core definition of Label.
pub type LabelPrimitive = LabelApi;
impl LabelApi {
    pub(crate) fn remove_control(&self, control: &Rc<dyn Control>) {
        self.inside.remove(control);
    }

    /// Declared option types.
    #[must_use]
    pub fn options() -> crate::kernel::PropSchema {
        crate::kernel::PropSchema::default()
    }
    /// Slot definitions for this primitive.
    #[must_use]
    pub fn slots() -> crate::kernel::SlotFactory<Self> {
        crate::kernel::SlotFactory::default().slot(LabelPart::slot())
    }
}
impl Primitive for LabelApi {
    fn options() -> crate::kernel::PropSchema {
        Self::options()
    }
    fn slots() -> crate::kernel::SlotFactory<Self> {
        Self::slots()
    }

    const NAME: &'static str = "label";
    type Options = LabelOptions;
    type State = Option<SharedString>;
    type Key = ();

    fn state(_: &LabelOptions) -> Option<SharedString> {
        None
    }

    fn setup(context: &PrimitiveContext<Self>) -> Self {
        Self {
            context: context.clone(),
            inside: Members::default(),
        }
    }
}

thread_local! {
    static BY_ID: RefCell<HashMap<NamedRoot, Weak<dyn Control>>> = RefCell::default();
    static LABELS: RefCell<HashMap<NamedRoot, Vec<Weak<PrimitiveInstance<LabelApi>>>>> = RefCell::default();
}

impl LabelApi {
    /// What the label says.
    pub fn text(&self) -> Option<SharedString> {
        self.context.store().get()
    }

    fn control(&self, window: &Window) -> Option<Rc<dyn Control>> {
        match &self.context.options().html_for {
            Some(id) => {
                let target = NamedRoot(window.window_handle().window_id(), id.clone());
                BY_ID.with(|controls| controls.borrow().get(&target).and_then(Weak::upgrade))
            }
            None => self.inside.live().into_iter().next(),
        }
    }
}

/// The labels that name a control: the one around it, unless that one points
/// elsewhere, and those whose `html_for` is its id.
pub(crate) fn labels_of(
    around: Option<Rc<PrimitiveInstance<LabelApi>>>,
    id: Option<&NamedRoot>,
) -> Vec<Rc<PrimitiveInstance<LabelApi>>> {
    let mut labels: Vec<_> = around
        .filter(|label| label.options().html_for.is_none())
        .into_iter()
        .collect();
    if let Some(id) = id {
        LABELS.with(|registered| {
            if let Some(matches) = registered.borrow().get(id) {
                labels.extend(matches.iter().filter_map(Weak::upgrade));
            }
        });
    }
    labels
}

pub(crate) fn combined_text(labels: &[Rc<PrimitiveInstance<LabelApi>>]) -> Option<SharedString> {
    let text = labels
        .iter()
        .filter_map(|label| label.text())
        .map(|text| text.to_string())
        .collect::<Vec<_>>()
        .join(" ");
    (!text.is_empty()).then(|| text.into())
}

/// Lets labels find the control.
pub(crate) fn join(
    scoped: Option<&Rc<PrimitiveInstance<LabelApi>>>,
    control: &Rc<dyn Control>,
    id: Option<&NamedRoot>,
) {
    if let Some(label) = scoped {
        label.inside.join(control);
    }
    if let Some(id) = id {
        BY_ID.with(|controls| {
            let mut controls = controls.borrow_mut();
            let weak = Rc::downgrade(control);
            if controls
                .get(id)
                .is_some_and(|existing| existing.ptr_eq(&weak))
            {
                return;
            }
            controls.retain(|_, existing| existing.strong_count() > 0 && !existing.ptr_eq(&weak));
            controls.insert(id.clone(), weak);
        });
    }
}

/// The part behind [`Label`].
#[derive(Debug)]
pub struct LabelPart;

impl PartSpec for LabelPart {
    type Primitive = LabelApi;
    type Props = ();
    type State = ();

    fn slot() -> SlotDefinition<LabelApi, (), ()> {
        SlotDefinition::new("root", |_, _: &PartContext<LabelApi, ()>| ())
            .role(Role::Label)
            .bind_rendered_text()
            .on_mouse_down(|part, event, window, _| {
                // A double press doesn't select the label's text, and focus
                // stays where the press sends it.
                if !part.instance.clicks_control(window, event.position) {
                    window.prevent_default();
                }
            })
            .press(|part: &PartContext<LabelApi, ()>, press, window, cx| {
                let Some(control) = part.instance.control(window) else {
                    return;
                };
                // A press on the control itself is the control's own.
                let at = press.event.and_then(|event| event.mouse_position());
                if at.is_some_and(|at| part.instance.clicks_control(window, at)) {
                    return;
                }
                if !control.disabled() {
                    control.activate(window, cx);
                }
            })
    }

    fn bind(part: &PartContext<LabelApi, ()>, text: SharedString, _: &mut Window, cx: &mut App) {
        let context = part.instance.context();
        if context.store().update(vec![()], false, |label| {
            *label = (!text.is_empty()).then_some(text)
        }) {
            // The control may have laid out before its label.
            context.notify(cx);
        }
    }
}

impl RootPart for LabelPart {
    fn rendered(
        label: &Rc<PrimitiveInstance<LabelApi>>,
        _: &crate::kernel::Scope,
        window: &mut Window,
        cx: &mut App,
    ) {
        let repeated = LABELS.with(|labels| {
            let mut labels = labels.borrow_mut();
            let weak = Rc::downgrade(label);
            let target = label
                .options()
                .html_for
                .as_ref()
                .map(|id| NamedRoot(window.window_handle().window_id(), id.clone()));
            labels.retain(|id, existing| {
                existing.retain(|entry| {
                    entry.strong_count() > 0
                        && (Some(id) == target.as_ref() || !entry.ptr_eq(&weak))
                });
                !existing.is_empty()
            });
            if let Some(target) = target {
                let entries = labels.entry(target.clone()).or_default();
                if !entries.iter().any(|existing| existing.ptr_eq(&weak)) {
                    entries.push(weak);
                }
                (entries.len() > 1).then_some(target)
            } else {
                None
            }
        });
        if let Some(target) = repeated {
            let window = window.window_handle();
            cx.defer(move |cx| {
                let changed = LABELS.with_borrow_mut(|labels| {
                    let Some(entries) = labels.get_mut(&target) else {
                        return false;
                    };
                    let old = entries.clone();
                    entries.sort_by_key(|entry| {
                        let traversal = entry
                            .upgrade()
                            .and_then(|label| label.context().parts().get("root", ""))
                            .map_or((0, usize::MAX), |handle| handle.traversal());
                        (Reverse(traversal.0), traversal.1)
                    });
                    entries.iter().zip(old).any(|(new, old)| !new.ptr_eq(&old))
                });
                if changed {
                    let _ = window.update(cx, |_, window, _| window.refresh());
                }
            });
        }
    }
}

impl LabelApi {
    fn clicks_control(&self, window: &Window, at: gpui::Point<gpui::Pixels>) -> bool {
        self.inside
            .live()
            .into_iter()
            .chain(self.control(window))
            .any(|control| control.bounds().is_some_and(|bounds| bounds.contains(&at)))
    }
}

/// Text that names a control: the one inside it, or the one
/// [`html_for`](Self::html_for) points at. A press on it activates the control.
pub type Label = Root<LabelPart>;

impl Label {
    /// Enables primitive diagnostics.
    #[must_use]
    pub fn debug(self, debug: bool) -> Self {
        self.set(|o| o.debug = debug)
    }

    /// Makes a label.
    #[track_caller]
    #[expect(clippy::new_without_default, reason = "the caller's place is its ID")]
    #[must_use]
    pub fn new() -> Self {
        Self::make(LabelOptions::default())
    }

    /// Names the control whose `id` this is, instead of the one inside.
    #[must_use]
    pub fn html_for(self, id: impl Into<SharedString>) -> Self {
        let id = id.into();
        self.set(|options| options.html_for = Some(id))
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "label")))]
mod tests {
    use super::*;
    use crate::{button::Button, input::Input};
    use gpui::{Context, IntoElement, Render, TestAppContext, div, point, prelude::*, px};
    use std::cell::Cell;

    #[gpui::test]
    fn repeated_labels_follow_their_target_after_reassignment(cx: &mut TestAppContext) {
        struct Fields(bool);
        impl Render for Fields {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div()
                    .flex()
                    .flex_col()
                    .child(Label::new().html_for("alpha").child("Account"))
                    .child(
                        Label::new()
                            .id("secondary-label")
                            .html_for(if self.0 { "beta" } else { "alpha" })
                            .with_state(|part, _| part.child("settings")),
                    )
                    .child(Input::new().id("alpha"))
                    .child(Input::new().id("beta"))
            }
        }
        let mut view = crate::testing::mount(cx, |_, _| Fields(false));
        let labels = |view: &mut crate::testing::Mounted<Fields>| {
            view.accessibility_tree().unwrap()["nodes"]
                .as_object()
                .unwrap()
                .values()
                .filter_map(|node| {
                    let aria = &node["aria"];
                    (aria["role"] == "TextInput")
                        .then(|| aria["label"].as_str().map(str::to_owned))
                        .flatten()
                })
                .collect::<Vec<_>>()
        };
        assert!(labels(&mut view).contains(&"Account settings".into()));
        let root = view.root().clone();
        root.update(view.context(), |view, cx| {
            view.0 = true;
            cx.notify();
        });
        let labels = labels(&mut view);
        assert!(labels.contains(&"Account".into()));
        assert!(labels.contains(&"settings".into()));
        assert!(!labels.contains(&"Account settings".into()));
    }

    #[gpui::test]
    fn repeated_labels_announce_in_native_tree_order_after_moving(cx: &mut TestAppContext) {
        struct Fields(bool);

        impl Render for Fields {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let words = if self.0 {
                    ["settings", "Account"]
                } else {
                    ["Account", "settings"]
                };
                div().child(Input::new().id("account")).children(
                    words.map(|word| Label::new().id(word).html_for("account").child(word)),
                )
            }
        }

        let mut view = crate::testing::mount(cx, |_, _| Fields(false));
        let name = |view: &mut crate::testing::Mounted<Fields>| {
            view.accessibility_tree().unwrap()["nodes"]
                .as_object()
                .unwrap()
                .values()
                .find(|node| node["aria"]["role"] == "TextInput")
                .unwrap()["aria"]["label"]
                .as_str()
                .map(str::to_owned)
        };
        assert_eq!(name(&mut view).as_deref(), Some("Account settings"));
        let root = view.root().clone();
        root.update(view.context(), |view, cx| {
            view.0 = true;
            cx.notify();
        });
        view.settle();
        assert_eq!(name(&mut view).as_deref(), Some("settings Account"));
    }

    #[gpui::test]
    fn a_nested_button_keeps_its_press_without_activating_the_label_target(
        cx: &mut TestAppContext,
    ) {
        struct Nested {
            calls: Rc<Cell<usize>>,
            target: crate::input::InputController,
        }
        impl Render for Nested {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let calls = self.calls.clone();
                div()
                    .flex()
                    .flex_col()
                    .child(
                        Label::new()
                            .html_for("search-target")
                            .w(px(180.))
                            .h(px(30.))
                            .flex()
                            .child(
                                Button::new()
                                    .w(px(70.))
                                    .h_full()
                                    .child("Help")
                                    .on_click(move |_, _, _| calls.set(calls.get() + 1)),
                            )
                            .child(
                                div()
                                    .id("nested-label-caption")
                                    .debug_selector(|| "nested-label-caption".into())
                                    .flex_1()
                                    .h_full()
                                    .child("Search"),
                            ),
                    )
                    .child(Input::new().id("search-target").controller(&self.target))
            }
        }
        let calls = Rc::new(Cell::new(0));
        let target = crate::input::create_input_controller();
        let mut view = crate::testing::mount(cx, |_, _| Nested {
            calls: calls.clone(),
            target: target.clone(),
        });
        view.click(point(px(20.), px(12.)), Default::default());
        assert_eq!(calls.get(), 1);
        view.context().simulate_input("outside");
        assert_eq!(target.get_value().as_str(), "");
        let caption = view.part("nested-label-caption").unwrap();
        view.click(caption, Default::default());
        view.context().simulate_input("inside");
        view.settle();
        assert_eq!(target.get_value().as_str(), "inside");
    }
}
