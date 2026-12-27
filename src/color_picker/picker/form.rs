use super::*;
use crate::{
    field::Around,
    foundation::forms::{Control, FormData},
    kernel::Scope,
};
use gpui::{AnyElement, RenderOnce};
use std::cell::RefCell;

struct Member {
    root: WeakEntity<ColorPicker>,
    name: RefCell<Option<SharedString>>,
    value: RefCell<String>,
    disabled: Cell<bool>,
    read_only: Cell<bool>,
    required: Cell<bool>,
}

impl Control for Member {
    fn disabled(&self) -> bool {
        self.disabled.get()
    }

    fn required(&self) -> bool {
        self.required.get()
    }

    fn validates(&self) -> bool {
        !self.disabled() && !self.read_only.get()
    }

    fn before_submit(&self, _: &mut Window, cx: &mut App) {
        if let Some(root) = self.root.upgrade() {
            root.update(cx, |picker, cx| {
                picker.on_submit(cx);
                self.value.replace(picker.value());
            });
        }
    }

    fn entries(&self, data: &mut FormData) {
        if let Some(name) = self.name.borrow().as_ref() {
            data.append(name.clone(), self.value.borrow().clone());
        }
    }

    fn focus(&self, window: &mut Window, cx: &mut App) {
        if let Some(root) = self.root.upgrade() {
            root.update(cx, |picker, cx| picker.focus_first(window, cx));
        }
    }

    fn is_focused(&self, window: &Window, cx: &App) -> bool {
        self.root.upgrade().is_some_and(|root| {
            let picker = root.read(cx);
            picker
                .focus
                .iter()
                .chain(&picker.fields)
                .chain(&picker.swatch_focus)
                .chain(&picker.button_focus)
                .any(|handle| handle.is_focused(window))
        })
    }

    fn reset(&self, _: &mut Window, cx: &mut App) {
        if let Some(root) = self.root.upgrade() {
            root.update(cx, |picker, cx| {
                picker.reset(cx);
                self.value.replace(picker.value());
            });
        }
    }
}

type Content = Box<dyn FnOnce(&Entity<ColorPicker>, &mut Window, &mut App) -> AnyElement>;

#[derive(gpui::IntoElement)]
struct NativeRoot {
    root: Entity<ColorPicker>,
    content: Content,
}

impl RenderOnce for NativeRoot {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let around = Around::find(
            &Scope::for_window(window),
            self.root.read(cx).options.form.as_ref(),
            None,
        );
        let props = around.props();
        let member = window
            .use_keyed_state(
                format!("color-picker-{:?}", self.root.entity_id()),
                cx,
                |_, _| {
                    Rc::new(Member {
                        root: self.root.downgrade(),
                        name: RefCell::default(),
                        value: RefCell::default(),
                        disabled: Cell::default(),
                        read_only: Cell::default(),
                        required: Cell::default(),
                    })
                },
            )
            .read(cx)
            .clone();
        self.root.update(cx, |picker, cx| {
            picker.set_field_disabled(props.disabled, cx);
            member
                .name
                .replace(picker.options.name.clone().or(props.name));
            member.value.replace(picker.value());
            member.disabled.set(picker.is_disabled());
            member.required.set(picker.options.required);
            member.read_only.set(picker.read_only);
        });
        let place = around.join_native(member);
        place((self.content)(&self.root, window, cx).into_any_element())
    }
}

impl ColorPicker {
    /// Render the parts in the current field and register one value with its form.
    pub fn bind<E: IntoElement>(
        root: &Entity<Self>,
        content: impl FnOnce(&Entity<Self>, &mut Window, &mut App) -> E + 'static,
    ) -> AnyElement {
        NativeRoot {
            root: root.clone(),
            content: Box::new(move |root, window, cx| content(root, window, cx).into_any_element()),
        }
        .into_any_element()
    }

    pub(super) fn focus_first(&self, window: &mut Window, cx: &mut App) {
        if !self.is_disabled()
            && let Some(handle) = self
                .focus
                .iter()
                .chain(&self.fields[..1])
                .find(|handle| handle.is_rendered(window))
        {
            handle.clone().focus(window, cx);
        }
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "color_picker")))]
mod tests {
    use super::*;
    use crate::{
        field::Field,
        form::{Form, FormController},
    };
    use gpui::{AppContext, Render, TestAppContext};

    struct Page {
        form: FormController,
        picker: Entity<ColorPicker>,
        data: Rc<RefCell<FormData>>,
        disabled: bool,
    }

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let data = self.data.clone();
            Form::new()
                .controller(&self.form)
                .on_submit(move |submitted, _, _| {
                    data.replace(submitted.clone());
                })
                .child(
                    Field::new()
                        .name("paint")
                        .disabled(self.disabled)
                        .child(ColorPicker::bind(&self.picker, |root, w, cx| {
                            ColorPickerArea::bind(root, Default::default(), w, cx).size(px(100.))
                        })),
                )
        }
    }

    #[gpui::test]
    fn color_picker_registers_one_native_value_and_resets_without_a_gesture(
        cx: &mut TestAppContext,
    ) {
        let form = FormController::new();
        let controller = create_color_picker_controller();
        let data = Rc::new(RefCell::new(FormData::default()));
        let commits = Rc::new(Cell::new(0));
        let handle = commits.clone();
        let (view, cx) = cx.add_window_view(|_, cx| Page {
            form: form.clone(),
            data: data.clone(),
            disabled: false,
            picker: cx.new(|cx| {
                ColorPicker::from_options(
                    ColorPickerOptions {
                        default_value: Some("#ff0000".into()),
                        controller: Some(controller.clone()),
                        on_value_change: Some(Rc::new(|value, details| {
                            if value == "#0000ff" {
                                details.cancel();
                            }
                        })),
                        on_value_commit: Some(Rc::new(move |_, _| handle.set(handle.get() + 1))),
                        ..Default::default()
                    },
                    cx,
                )
            }),
        });
        cx.run_until_parked();
        cx.update(|w, cx| {
            assert!(!controller.set_value("blue", Default::default(), cx));
            assert_eq!(controller.get_value(cx).as_deref(), Some("#ff0000"));
            assert!(controller.set_value("lime", Default::default(), cx));
            form.submit(w, cx);
            assert_eq!(data.borrow().get_all("paint").len(), 1);
            assert_eq!(
                data.borrow()
                    .get("paint")
                    .and_then(crate::forms::FormValue::as_text)
                    .unwrap()
                    .as_str(),
                "#00ff00"
            );
            form.reset(w, cx);
            assert_eq!(controller.get_value(cx).as_deref(), Some("#ff0000"));
            assert_eq!(commits.get(), 0);
            controller.focus(w, cx);
            assert!(view.read(cx).picker.read(cx).focus[0].is_focused(w));
        });
        view.update(cx, |page, cx| {
            page.disabled = true;
            cx.notify()
        });
        cx.update(|w, cx| {
            w.draw(cx).clear(cx);
            form.submit(w, cx);
        });
        assert!(
            data.borrow()
                .get("paint")
                .and_then(crate::forms::FormValue::as_text)
                .is_none()
        );
    }
}
