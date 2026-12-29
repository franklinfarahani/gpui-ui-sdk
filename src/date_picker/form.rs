use super::*;
use crate::{
    field::Around,
    foundation::forms::{Control, FormData, Missing, Validity, ValidityKey},
    kernel::Scope,
};
use gpui::{AnyElement, ElementId, IntoElement, RenderOnce, SharedString};

pub(super) struct Member(pub(super) DatePickerApi);

impl Control for Member {
    fn disabled(&self) -> bool {
        self.0.model.borrow().as_ref().is_none_or(Model::disabled)
    }

    fn required(&self) -> bool {
        self.0
            .model
            .borrow()
            .as_ref()
            .is_some_and(|model| model.options.required)
    }

    fn validates(&self) -> bool {
        self.0
            .model
            .borrow()
            .as_ref()
            .is_some_and(|model| !model.disabled() && !model.options.read_only)
    }

    fn validity(&self) -> Validity {
        let lock = self.0.model.borrow();
        let Some(model) = lock.as_ref() else {
            return Validity::default();
        };
        let endpoint = |index: usize| {
            model.drafts[index].as_deref().map_or_else(
                || Ok(model.value.at(index != 0).map(str::to_owned)),
                |text| model.parse(text),
            )
        };
        let candidate = if model.options.mode == DatePickerMode::Single {
            endpoint(0).map(|date| date.map_or(DatePickerValue::None, DatePickerValue::Single))
        } else {
            endpoint(0).and_then(|start| match start.zip(endpoint(1)?) {
                Some((start, end)) if start <= end => Ok(DatePickerValue::Range([start, end])),
                Some(_) => Err(()),
                None => Ok(DatePickerValue::None),
            })
        };
        if model.invalid_at(false)
            || model.invalid_at(true)
            || candidate
                .as_ref()
                .map_or(true, |value| !model.accepts(value))
        {
            return Validity {
                flags: vec![ValidityKey::BadInput],
                message: "Enter a valid date.".into(),
            };
        }
        if self.required() && matches!(candidate, Ok(DatePickerValue::None)) {
            Validity::missing(Missing::Text)
        } else {
            Validity::default()
        }
    }

    fn before_submit(&self, window: &mut Window, cx: &mut App) {
        self.0.commit_input(false, None, window, cx);
        self.0.commit_input(true, None, window, cx);
    }

    fn entries(&self, data: &mut FormData) {
        let lock = self.0.model.borrow();
        let Some(model) = lock.as_ref() else { return };
        let name = model
            .options
            .name
            .as_deref()
            .or(model.field.name.as_deref());
        let start = if model.options.mode == DatePickerMode::Range {
            model.options.start_name.as_deref().or(name)
        } else {
            name
        };
        if let Some(name) = start {
            data.append(
                name.to_owned(),
                model.value.at(false).unwrap_or_default().to_owned(),
            );
        }
        if model.options.mode == DatePickerMode::Range
            && let Some(name) = model.options.end_name.as_deref().or(name)
        {
            data.append(
                name.to_owned(),
                model.value.at(true).unwrap_or_default().to_owned(),
            );
        }
    }

    fn focus(&self, window: &mut Window, cx: &mut App) {
        let input = self.0.model.borrow().as_ref().and_then(|model| {
            let end = usize::from(model.invalid_at(true) && !model.invalid_at(false));
            model.inputs[end]
                .clone()
                .or_else(|| model.inputs[0].clone())
        });
        if let Some(input) = input {
            input.focus(window, cx);
        } else {
            self.0.popup.focus(window, cx);
        }
    }

    fn is_focused(&self, window: &Window, cx: &App) -> bool {
        self.0.model.borrow().as_ref().is_some_and(|model| {
            model
                .inputs
                .iter()
                .flatten()
                .any(|input| input.is_focused(window, cx))
        })
    }

    fn bounds(&self) -> Option<Bounds<Pixels>> {
        self.0.model.borrow().as_ref()?.input_bounds.get()
    }

    fn reset(&self, window: &mut Window, cx: &mut App) {
        let value = self.0.model.borrow().as_ref().and_then(|model| {
            (model.options.value.is_none() || model.options.default_value.is_some())
                .then(|| model.initial.clone())
        });
        if let Some(value) = value {
            self.0.reset_anchor(cx);
            if let Some(model) = self.0.model.borrow_mut().as_mut() {
                model.clear_drafts();
            }
            self.0.request_value(
                value,
                proposal(DatePickerValueChangeReason::Reset, None),
                false,
            );
            window.refresh();
        }
    }
}

#[derive(gpui::IntoElement)]
struct NativeRoot {
    api: DatePickerApi,
    id: ElementId,
    child: AnyElement,
}

impl RenderOnce for NativeRoot {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scope = Scope::for_window(window);
        let name = self
            .api
            .model
            .borrow()
            .as_ref()
            .and_then(|model| model.options.form.clone().map(SharedString::from));
        let around = Around::find(&scope, name.as_ref(), None);
        let props = around.props();
        if let Some(label) = props.label.clone() {
            let _ = self.api.label.set(label);
        }
        let became_disabled = if let Some(model) = self.api.model.borrow_mut().as_mut() {
            let disabled = model.disabled();
            model.field = props;
            !disabled && model.disabled()
        } else {
            false
        };
        let member = window.use_keyed_state(self.id, cx, |_, _| Rc::new(Member(self.api.clone())));
        let place = around.join_native(member.read(cx).clone());
        if became_disabled {
            self.api.close(Default::default(), window, cx);
        }
        place(self.child.into_any_element())
    }
}

pub(super) fn bind_root(api: &DatePickerApi, id: ElementId, child: AnyElement) -> AnyElement {
    NativeRoot {
        api: api.clone(),
        id,
        child,
    }
    .into_any_element()
}
