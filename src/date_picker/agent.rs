use super::*;
use crate::agent::{Control, State};
use gpui::Context;
use serde_json::{Value, json};

fn as_value(value: DatePickerValue) -> Value {
    match value {
        DatePickerValue::None => Value::Null,
        DatePickerValue::Single(date) => json!(date),
        DatePickerValue::Range(dates) => json!(dates),
    }
}

fn from_value(value: &Value) -> Option<DatePickerValue> {
    match value {
        Value::Null => Some(DatePickerValue::None),
        Value::String(date) => Some(DatePickerValue::Single(date.clone())),
        Value::Array(items) => match items.as_slice() {
            [Value::String(start), Value::String(end)] => {
                Some(DatePickerValue::Range([start.clone(), end.clone()]))
            }
            _ => None,
        },
        _ => None,
    }
}

impl Control for DatePicker {
    fn name(&self) -> (&str, &str) {
        (
            "date-picker",
            self.api
                .label
                .get()
                .map_or("Date picker", |label| label.as_str()),
        )
    }

    fn inspect(&self) -> State {
        let state = self.state();
        let mut inspect = State {
            value: as_value(state.value),
            ..State::default()
        };
        inspect.properties.insert("open".into(), json!(state.open));
        inspect
            .properties
            .insert("month".into(), json!(self.api.get_month()));
        inspect
            .properties
            .insert("disabled".into(), json!(state.disabled));
        inspect
            .properties
            .insert("readOnly".into(), json!(state.read_only));
        if state.mode == DatePickerMode::Range && !state.read_only && !state.disabled {
            inspect.properties.insert(
                "note".into(),
                json!(r#"act's setValue takes [start, end], like ["2030-03-12", "2030-03-14"]."#),
            );
        }
        if !state.disabled {
            inspect
                .actions
                .extend(["setOpen", "setMonth", "previous", "next"]);
            if !state.read_only {
                inspect.actions.extend(["setValue", "clear"]);
            }
        }
        inspect
    }

    fn apply(
        &mut self,
        action: &str,
        args: &[Value],
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.window
            .update(cx, |_, w, cx| run(self, action, args, w, cx))
            .map_err(|err| err.to_string())??;
        cx.notify();
        Ok(())
    }

    fn restore(&mut self, value: &Value, cx: &mut Context<Self>) -> Result<(), String> {
        let value = from_value(value).ok_or("Expected an ISO date or range")?;
        let mut lock = self.api.model.borrow_mut();
        let model = lock.as_mut().ok_or("The date picker is detached")?;
        let valid = match (&value, model.options.mode) {
            (DatePickerValue::None, _) => true,
            (DatePickerValue::Single(day), DatePickerMode::Single) => {
                date::is_iso_date(day.as_str())
            }
            (DatePickerValue::Range(days), DatePickerMode::Range) => {
                days.iter().all(|day| date::is_iso_date(day.as_str()))
            }
            _ => false,
        };
        if !valid {
            return Err("Expected an ISO date or range".into());
        }
        model.value = value.sorted();
        model.drafts = Default::default();
        model.pending = Default::default();
        model.invalid = Default::default();
        drop(lock);
        cx.notify();
        Ok(())
    }

    fn apply_in(
        &mut self,
        action: &str,
        args: &[Value],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Option<gpui::Task<Result<(), String>>>, String> {
        run(self, action, args, window, cx)?;
        cx.notify();
        Ok(None)
    }
}

pub(super) fn run(
    picker: &DatePicker,
    action: &str,
    args: &[Value],
    w: &mut Window,
    cx: &mut App,
) -> Result<(), String> {
    let state = picker.state();
    let api = picker.api();
    if state.disabled || (state.read_only && matches!(action, "setValue" | "clear")) {
        return Err("The picker is disabled or read-only".into());
    }
    let accepted = match (action, args) {
        ("setOpen", [Value::Bool(open)]) => {
            *open == api.is_open() || api.set_open(*open, Default::default(), w, cx)
        }
        ("setValue", [value]) => {
            let value = from_value(value).ok_or("Expected an ISO date or range")?;
            if state.mode == DatePickerMode::Range && matches!(value, DatePickerValue::Single(_)) {
                return Err(
                    "setValue takes [start, end], like [\"2030-03-12\", \"2030-03-14\"]".into(),
                );
            }
            value == state.value || api.set_value(value, Default::default(), w, cx)
        }
        ("clear", []) => {
            state.value == DatePickerValue::None || api.clear(Default::default(), w, cx)
        }
        ("setMonth", [Value::String(month)]) => {
            api.get_month().as_ref() == Some(month)
                || api.set_month(month.clone(), Default::default(), w, cx)
        }
        ("previous", []) => api.previous(Default::default(), w, cx),
        ("next", []) => api.next(Default::default(), w, cx),
        _ => return Err("Invalid date picker action".into()),
    };
    if accepted {
        Ok(())
    } else {
        Err("Date picker rejected the requested change".into())
    }
}
