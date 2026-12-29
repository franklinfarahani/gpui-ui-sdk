use super::*;
use crate::{
    checkbox::create_checkbox_controller,
    switch::{Switch, SwitchThumb, create_switch_controller},
};
use std::cell::Cell;

#[gpui::test]
fn checkbox_and_switch_refuse_clicks_until_root_and_fieldset_are_enabled(cx: &mut TestAppContext) {
    let root_disabled = Rc::new(Cell::new(false));
    let fieldset_disabled = Rc::new(Cell::new(false));
    let checkbox = create_checkbox_controller();
    let switch = create_switch_controller();
    let (cx, log) = mount(cx, {
        let root_disabled = root_disabled.clone();
        let fieldset_disabled = fieldset_disabled.clone();
        let checkbox = checkbox.clone();
        let switch = switch.clone();
        move |log| {
            let disabled = root_disabled.get() || fieldset_disabled.get();
            let checkbox_log = log.clone();
            let switch_log = log.clone();
            FieldSet::new().disabled(fieldset_disabled.get()).child(
                div()
                    .flex()
                    .flex_col()
                    .child(tagged(
                        "choice-checkbox",
                        Checkbox::new()
                            .aria_label("Accept")
                            .controller(&checkbox)
                            .disabled(root_disabled.get())
                            .on_checked_change(move |_, _, _, _| {
                                checkbox_log.borrow_mut().push("checkbox".into())
                            })
                            .render(move |mut props, state, _, _| {
                                assert_eq!(state.disabled, disabled);
                                assert_eq!(props.attrs_mut().disabled, disabled);
                                props.apply(div().size(px(32.)).child(CheckboxIndicator::new()))
                            }),
                    ))
                    .child(tagged(
                        "choice-switch",
                        Switch::new()
                            .aria_label("Wi-Fi")
                            .controller(&switch)
                            .disabled(root_disabled.get())
                            .on_checked_change(move |_, _, _, _| {
                                switch_log.borrow_mut().push("switch".into())
                            })
                            .render(move |mut props, state, _, _| {
                                assert_eq!(state.disabled, disabled);
                                assert_eq!(props.attrs_mut().disabled, disabled);
                                props.apply(div().size(px(32.)).child(SwitchThumb::new()))
                            }),
                    )),
            )
        }
    });
    let mut checked = false;
    for (root, inherited) in [
        (false, false),
        (true, false),
        (false, false),
        (false, true),
        (false, false),
    ] {
        root_disabled.set(root);
        fieldset_disabled.set(inherited);
        cx.update(|window, _| window.refresh());
        crate::testing::settle(cx);
        log.borrow_mut().clear();

        click(cx, "choice-checkbox");
        click(cx, "choice-switch");

        if root || inherited {
            assert!(log.borrow().is_empty());
        } else {
            checked = !checked;
            assert_eq!(*log.borrow(), ["checkbox", "switch"]);
        }
        assert_eq!(checkbox.get_checked(), CheckedState::from(checked));
        assert_eq!(switch.get_checked(), checked);
    }
}
