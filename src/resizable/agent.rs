//! The three actions declared by resizable.ts use the mounted controller.
use super::*;
use crate::agent::{Control, State};
use serde_json::{Value, json};

impl Control for ResizableController {
    fn name(&self) -> (&str, &str) {
        ("resizable", "")
    }

    fn inspect(&self) -> State {
        let Some(instance) = self.0.instance() else {
            return State::default();
        };
        let group = instance.ctx.store().get();
        let disabled = instance.ctx.options().disabled;
        let mut state = State {
            value: json!(group.state.layout),
            editing: group.state.dragging,
            ..Default::default()
        };
        state
            .properties
            .insert("layout".into(), state.value.clone());
        state.properties.insert("disabled".into(), disabled.into());
        if !disabled {
            state.actions.extend(["setLayout", "collapse", "expand"]);
        }
        state
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut gpui::Context<Self>,
    ) -> Result<(), String> {
        let group = self.0.instance().ok_or("Resizable is not mounted")?;
        if group.ctx.options().disabled {
            return Err("Resizable is disabled".into());
        }
        let accepted = crate::kernel::with_source(ChangeSource::Agent, || match (action, args) {
            ("setLayout", [layout]) => {
                let sizes = serde_json::from_value(layout.clone())
                    .map_err(|_| "Expected panel percentages")?;
                Ok(group.set_layout(sizes, Default::default(), cx))
            }
            ("collapse" | "expand", [panel]) => {
                let id = match panel {
                    Value::String(id) => SharedString::new(id.clone()),
                    index => index
                        .as_u64()
                        .and_then(|i| usize::try_from(i).ok())
                        .and_then(|i| group.panel_ids.borrow().get(i).cloned())
                        .ok_or("Expected a panel id or index")?,
                };
                Ok(if action == "collapse" {
                    group.collapse(&id, Default::default(), cx)
                } else {
                    group.expand(&id, Default::default(), cx)
                })
            }
            _ => Err("Expected setLayout, collapse or expand with one argument"),
        })?;
        if accepted {
            cx.notify();
            Ok(())
        } else {
            Err("Resizable declined the layout change".into())
        }
    }
}
