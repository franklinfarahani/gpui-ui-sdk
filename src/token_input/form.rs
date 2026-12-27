//! Register the same native editor with its enclosing form and field.
use super::*;
use crate::{
    field::Around,
    forms::FormControl,
    foundation::forms::{Control, FormData, Missing, Validity},
    kernel::Scope,
};

#[derive(Default)]
struct State {
    value: SharedString,
    name: Option<SharedString>,
    disabled: bool,
    read_only: bool,
    required: bool,
}
struct Member {
    root: gpui::WeakEntity<TokenInput>,
    state: RefCell<State>,
}
impl Member {
    fn refresh(&self, root: &TokenInput) {
        let mut state = self.state.borrow_mut();
        state.value = root.text().into();
        state.disabled = root.disabled;
        state.required = root.required;
        state.read_only = root.read_only;
    }
}
impl Control for Member {
    fn disabled(&self) -> bool {
        self.state.borrow().disabled
    }
    fn validates(&self) -> bool {
        !self.disabled() && !self.state.borrow().read_only
    }
    fn required(&self) -> bool {
        self.state.borrow().required
    }
    fn validity(&self) -> Validity {
        if self.required() && self.state.borrow().value.is_empty() {
            Validity::missing(Missing::Text)
        } else {
            Validity::default()
        }
    }
    fn entries(&self, data: &mut FormData) {
        let state = self.state.borrow();
        if let Some(name) = &state.name {
            data.append(name.clone(), state.value.clone())
        }
    }
    fn before_submit(&self, _: &mut Window, cx: &mut App) {
        if let Some(root) = self.root.upgrade() {
            self.refresh(root.read(cx))
        }
    }
    fn focus(&self, w: &mut Window, cx: &mut App) {
        if let Some(root) = self.root.upgrade() {
            root.read(cx).focus.clone().focus(w, cx)
        }
    }
    fn is_focused(&self, w: &Window, cx: &App) -> bool {
        self.root
            .upgrade()
            .is_some_and(|root| root.read(cx).focus.is_focused(w))
    }
    fn reset(&self, _: &mut Window, cx: &mut App) {
        if let Some(root) = self.root.upgrade() {
            root.update(cx, |editor, cx| {
                editor.reset(cx);
                self.refresh(editor)
            })
        }
    }
}
impl RenderOnce for TokenInputEditor {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let around = Around::find(
            &Scope::for_window(window),
            self.0.read(cx).form_id.as_ref(),
            None,
        );
        let props = around.props();
        let member = window
            .use_keyed_state(("token-input-form", self.0.entity_id()), cx, |_, _| {
                Rc::new(Member {
                    root: self.0.downgrade(),
                    state: RefCell::default(),
                })
            })
            .read(cx)
            .clone();
        self.0.update(cx, |editor, cx| {
            editor.set_field_disabled(props.disabled, cx);
            editor.form = around.form().map(|form| Rc::downgrade(&form));
            member.state.borrow_mut().name = editor.form_name.clone().or(props.name);
            member.refresh(editor);
        });
        let place = around.join_native(member);
        place(self.0.into_any_element())
    }
}
