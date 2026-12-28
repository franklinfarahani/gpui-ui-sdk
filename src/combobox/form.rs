use super::*;
use crate::{
    field::{Around, FieldProps},
    foundation::forms::{Control, ControlKind, FormData, Missing, Validity},
    kernel::Scope,
};
use gpui::{AnyElement, RenderOnce};

#[derive(Default)]
struct FormState {
    name: Option<SharedString>,
    values: Vec<SharedString>,
    text_value: bool,
    disabled: bool,
    read_only: bool,
    required: bool,
}

struct Member {
    root: WeakEntity<Combobox>,
    state: RefCell<FormState>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
}

impl Member {
    fn refresh(&self, combo: &Combobox, field: &FieldProps) {
        self.state.replace(FormState {
            name: combo.options.name.clone().or_else(|| field.name.clone()),
            values: if combo.options.text_value {
                vec![combo.get_query()]
            } else {
                combo
                    .get_value()
                    .values()
                    .iter()
                    .map(|value| combo.options.control.to_key(value))
                    .collect()
            },
            text_value: combo.options.text_value,
            disabled: combo.is_disabled(),
            read_only: combo.options.read_only,
            required: combo.options.required,
        });
    }
}

impl Control for Member {
    fn kind(&self) -> ControlKind {
        if self.state.borrow().text_value {
            ControlKind::Text
        } else {
            ControlKind::Value
        }
    }

    fn disabled(&self) -> bool {
        self.state.borrow().disabled
    }

    fn required(&self) -> bool {
        self.state.borrow().required
    }

    fn validates(&self) -> bool {
        let state = self.state.borrow();
        !state.disabled && !state.read_only
    }

    fn validity(&self) -> Validity {
        let state = self.state.borrow();
        if state.required && state.values.iter().all(|value| value.is_empty()) {
            Validity::missing(if state.text_value {
                Missing::Text
            } else {
                Missing::Select
            })
        } else {
            Validity::default()
        }
    }

    fn before_submit(&self, _: &mut Window, cx: &mut App) {
        if let Some(root) = self.root.upgrade() {
            let combo = root.read(cx);
            self.refresh(combo, &combo.field);
        }
    }

    fn entries(&self, data: &mut FormData) {
        let state = self.state.borrow();
        if let Some(name) = &state.name {
            for value in &state.values {
                data.append(name.clone(), value.clone());
            }
        }
    }

    fn focus(&self, window: &mut Window, cx: &mut App) {
        if let Some(focus) = self
            .root
            .upgrade()
            .and_then(|root| root.read(cx).field_focus_target(cx))
        {
            focus.focus(window, cx);
        }
    }

    fn is_focused(&self, window: &Window, cx: &App) -> bool {
        self.root
            .upgrade()
            .and_then(|root| root.read(cx).field_focus_target(cx))
            .is_some_and(|focus| focus.contains_focused(window, cx))
    }

    fn bounds(&self) -> Option<Bounds<Pixels>> {
        Some(self.bounds.get())
    }

    fn reset(&self, window: &mut Window, cx: &mut App) {
        if let Some(root) = self.root.upgrade() {
            root.update(cx, |combo, cx| {
                if combo.options.text_value {
                    if combo.options.query.is_none() {
                        combo.change_query(
                            combo.options.default_query.clone().unwrap_or_default(),
                            QueryWrite::Search,
                            ComboboxChangeOptions {
                                reason: Some(ChangeReason::Reset),
                                event: None,
                            },
                            window,
                            cx,
                        );
                        self.refresh(combo, &combo.field);
                    }
                } else if combo.options.value.is_none() {
                    let value = combo.options.default_value.clone().unwrap_or_else(|| {
                        if combo.options.multiple {
                            ComboboxSelection::Multiple(Vec::new())
                        } else {
                            ComboboxSelection::Single(None)
                        }
                    });
                    let how = ComboboxChangeOptions {
                        reason: Some(ChangeReason::Reset),
                        event: None,
                    };
                    combo.request_value(value, how.clone(), cx);
                    let query = combo
                        .options
                        .default_query
                        .clone()
                        .or_else(|| {
                            combo
                                .selected
                                .values()
                                .first()
                                .map(|value| value_label(&combo.options, value))
                        })
                        .unwrap_or_default();
                    let write = if combo.options.default_query.is_some() {
                        QueryWrite::Search
                    } else {
                        QueryWrite::Display
                    };
                    combo.change_query(query, write, how, window, cx);
                    self.refresh(combo, &combo.field);
                }
            });
        }
    }
}

#[derive(gpui::IntoElement)]
struct FormRoot(Entity<Combobox>);

impl RenderOnce for FormRoot {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let around = Around::find(
            &Scope::for_window(window),
            self.0.read(cx).options.form.as_ref(),
            None,
        );
        let props = around.props();
        let member = window
            .use_keyed_state(("combobox-form", self.0.entity_id()), cx, |_, cx| {
                Rc::new(Member {
                    root: self.0.downgrade(),
                    state: RefCell::default(),
                    bounds: self.0.read(cx).bounds.clone(),
                })
            })
            .read(cx)
            .clone();
        let form = around.form();
        self.0.update(cx, |combo, cx| {
            combo.bound_to_form = true;
            combo.native_form = form.as_ref().map_or_else(std::rc::Weak::new, Rc::downgrade);

            if combo.field != props {
                combo.field = props;
                // During layout GPUI invalidates the view but skips observers.
                // Autocomplete also needs the effective field state after this draw.
                let id = cx.entity_id();
                cx.defer(move |cx| cx.notify(id));
            }
            member.refresh(combo, &combo.field);
        });
        let place = around.join_native(member);
        place(self.0.into_any_element())
    }
}

impl Combobox {
    /// Mounts this combobox in the current Field and native Form.
    /// The submitted values are the keys resolved by the root's callback.
    #[must_use]
    pub fn bind(root: &Entity<Self>) -> AnyElement {
        FormRoot(root.clone()).into_any_element()
    }
}
