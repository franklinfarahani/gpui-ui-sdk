use super::*;
use crate::{
    agent::{Access, Agent, AgentCheckbox, AgentSwitch, ToggleOptions},
    button::{AgentButton, Pressed},
    page::AgentStep,
};
use gpui::{AppContext, Entity, Focusable, prelude::*};
use std::cell::Cell;

struct Actions {
    inherited: bool,
    direct: bool,
    button: Entity<AgentButton>,
    checkbox: Entity<AgentCheckbox>,
    switch: Entity<AgentSwitch>,
    regular: Rc<Cell<usize>>,
}

impl Render for Actions {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let count = self.regular.clone();
        let disabled = self.direct || self.inherited;
        FieldSet::new()
            .disabled(self.inherited)
            .child(tagged(
                "plain",
                Button::new()
                    .disabled(self.direct)
                    .on_click(move |_, _, _| count.set(count.get() + 1))
                    .render(move |mut props, state, _, _| {
                        assert_eq!(state.disabled, disabled);
                        assert_eq!(props.attrs_mut().disabled, disabled);
                        props.apply(div().size(px(32.)).child("Save"))
                    }),
            ))
            .child(tagged("button", self.button.clone()))
            .child(tagged("checkbox", self.checkbox.clone()))
            .child(tagged("switch", self.switch.clone()))
    }
}

#[gpui::test]
fn native_button_and_checked_agent_views_follow_live_fieldset_disabling(app: &mut TestAppContext) {
    let regular = Rc::new(Cell::new(0));
    let (view, cx) = app.add_window_view(|_, cx| Actions {
        inherited: true,
        direct: false,
        button: cx.new(|cx| AgentButton::new("Save", cx)),
        checkbox: cx.new(|cx| AgentCheckbox::new("Accept", Default::default(), cx)),
        switch: cx.new(|cx| AgentSwitch::new("Wireless", Default::default(), cx)),
        regular: regular.clone(),
    });
    let presses = Rc::new(Cell::new(0));
    let count = presses.clone();
    let (button, checkbox, switch) = cx.update(|window, cx| {
        window.activate_window();
        let page = view.read(cx);
        (
            page.button.clone(),
            page.checkbox.clone(),
            page.switch.clone(),
        )
    });
    let agent = cx.new(|cx| {
        cx.subscribe(&button, move |_, _, _: &Pressed, _| {
            count.set(count.get() + 1)
        })
        .detach();
        let mut agent = Agent::new(16);
        agent.track(&button, Access::Interactive, cx);
        agent.track(&checkbox, Access::Interactive, cx);
        agent.track(&switch, Access::Interactive, cx);
        agent
    });
    for (inherited, direct) in [
        (true, false),
        (false, false),
        (false, true),
        (true, true),
        (true, false),
        (false, false),
    ] {
        view.update(cx, |page, cx| {
            page.inherited = inherited;
            if page.direct != direct {
                page.direct = direct;
                page.button
                    .update(cx, |b, cx| b.set_disabled(direct, false, cx));
                page.checkbox.update(cx, |c, cx| {
                    c.set_options(
                        ToggleOptions {
                            disabled: direct,
                            ..Default::default()
                        },
                        cx,
                    )
                });
                page.switch.update(cx, |s, cx| {
                    s.set_options(
                        ToggleOptions {
                            disabled: direct,
                            ..Default::default()
                        },
                        cx,
                    )
                });
            }
            cx.notify();
        });
        crate::testing::settle(cx);
        let disabled = inherited || direct;
        cx.update(|window, cx| {
            for handle in [
                button.read(cx).focus_handle(cx),
                checkbox.read(cx).focus_handle(cx),
                switch.read(cx).focus_handle(cx),
            ] {
                assert_eq!(handle.is_rendered(window), !disabled);
            }
        });
        let delta = usize::from(!disabled);
        let before = presses.get();
        let base = regular.get();
        for name in ["plain", "button", "checkbox", "switch"] {
            click(cx, name);
        }
        assert_eq!(regular.get(), base + delta);
        assert_eq!(presses.get(), before + delta);
        cx.update(|_, cx| {
            assert_eq!(checkbox.read(cx).checked(), CheckedState::from(!disabled));
            assert_eq!(switch.read(cx).checked(), !disabled);
        });
        agent.update(cx, |agent, cx| {
            let snapshot = agent.snapshot(cx);
            assert_eq!(snapshot.len(), 3);
            for item in &snapshot {
                assert_eq!(
                    item.state.properties["disabled"], disabled,
                    "{}",
                    item.component
                );
                assert_eq!(item.state.actions.is_empty(), disabled);
            }
            for (target, action, args) in [
                ("Save", "press", vec![]),
                ("Accept", "setChecked", vec![disabled.into()]),
                ("Wireless", "setChecked", vec![disabled.into()]),
            ] {
                let result = agent.act(
                    &[AgentStep {
                        r#ref: target.into(),
                        action: action.into(),
                        args,
                    }],
                    cx,
                );
                assert_eq!(result.is_err(), disabled, "{target}: {result:?}");
            }
        });
        assert_eq!(presses.get(), before + delta * 2);
        cx.update(|_, cx| {
            assert_eq!(checkbox.read(cx).checked(), CheckedState::Unchecked);
            assert!(!switch.read(cx).checked());
        });
    }
}
