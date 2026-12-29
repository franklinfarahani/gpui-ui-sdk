use super::{Look, after, layout, push, queue, region};
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::toast::{ToastAction, ToastOptions, ToastPromiseMessages, Toaster};
use std::{cell::Cell, rc::Rc, time::Duration};

fn save(toaster: Toaster, attempts: Rc<Cell<usize>>, window: &mut Window, cx: &mut App) {
    attempts.set(attempts.get() + 1);
    let result = if attempts.get() % 2 == 1 {
        Ok(())
    } else {
        Err(())
    };
    let work = after(Duration::from_millis(1500), result, window, cx);
    let retry = toaster.clone();
    toaster.promise(
        work,
        ToastPromiseMessages {
            loading: ToastOptions::new("Saving changes…"),
            success: Some(Box::new(|_| ToastOptions::new("Changes saved"))),
            error: Some(Box::new(move |_| ToastOptions {
                description: Some("Check your connection and try again.".into()),
                action: Some(ToastAction::new("Retry", move |_, _, window, cx| {
                    save(retry.clone(), attempts.clone(), window, cx);
                })),
                ..ToastOptions::new("Couldn't save changes")
            })),
        },
        cx,
    );
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let toaster = queue(window, cx);
    let attempts = window
        .use_state(cx, |_, _| Rc::new(Cell::new(0)))
        .read(cx)
        .clone();
    layout()
        .child(push(
            "Save Changes",
            &toaster,
            move |toaster, window, cx| {
                save(toaster.clone(), attempts.clone(), window, cx);
            },
        ))
        .child(region(
            toaster,
            Default::default(),
            Look::default(),
            window,
            cx,
        ))
}
