//! Plumbing shared by every demo, kept out of the demo files that the docs
//! show. A demo file has one `example` function, like upstream's `Example`,
//! which runs on every frame. This file gives it a page, a log and a title.

use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, KeyDownEvent, Window, div, prelude::*, px,
};

#[path = "styles.rs"]
pub mod styles;

/// Prints natively. In the browser the page's console panel receives it.
pub fn log(message: impl AsRef<str>) {
    #[cfg(test)]
    LOGGED.with(|logged| logged.borrow_mut().push(message.as_ref().to_owned()));
    #[cfg(not(target_family = "wasm"))]
    println!("{}", message.as_ref());
    #[cfg(target_family = "wasm")]
    crate::preview_log(message.as_ref());
}

#[cfg(test)]
thread_local!(pub static LOGGED: std::cell::RefCell<Vec<String>> = Default::default());

type Example = fn(&mut Window, &mut App) -> AnyElement;

/// The page around a demo. It is the window's root view.
pub struct Stage {
    id: String,
    example: Example,
    // Where Tab starts from, like a page's body.
    focus: FocusHandle,
}

impl Render for Stage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        styles::begin_frame(cx);
        let colors = styles::colors();
        window.set_window_title(&self.id);
        div()
            .id("stage")
            .track_focus(&self.focus)
            .font_family(FONT)
            .size_full()
            .overflow_hidden()
            .bg(colors.paper)
            .text_color(colors.ink)
            .text_size(px(14.))
            .line_height(px(20.))
            .flex()
            .justify_center()
            .pt(px(24.))
            .on_key_down(|event: &KeyDownEvent, window, cx| {
                let stroke = &event.keystroke;
                let m = stroke.modifiers;
                if stroke.key == "tab" && !m.alt && !m.control && !m.platform {
                    if m.shift {
                        window.focus_prev(cx);
                    } else {
                        window.focus_next(cx);
                    }
                    cx.stop_propagation();
                }
            })
            .child(div().w(px(192.)).child((self.example)(window, cx)))
    }
}

const FONT: &str = if cfg!(target_family = "wasm") {
    "Geist"
} else {
    ".SystemUIFont"
};

macro_rules! demos {
    ($($module:ident),* $(,)?) => {
        $(pub mod $module;)*
        /// Demo names as upstream spells them.
        pub fn names() -> Vec<String> {
            [$(stringify!($module)),*].map(|name| name.replace('_', "-")).into()
        }
        pub fn example(name: &str) -> Option<crate::shared::Example> {
            match name {
                $(n if n == stringify!($module).replace('_', "-") => {
                    Some(|window, cx| $module::example(window, cx).into_any_element())
                })*
                _ => None,
            }
        }
    };
}

#[path = "select/mod.rs"]
pub mod select;

/// Every demo id, such as `select/search-groups`.
pub fn ids() -> Vec<String> {
    select::names()
        .iter()
        .map(|name| format!("select/{name}"))
        .collect()
}

/// Builds the demo for an id. An unknown id is `None`.
pub fn open(id: &str, window: &mut Window, cx: &mut App) -> Option<Entity<Stage>> {
    let (component, name) = id.split_once('/')?;
    let example = match component {
        "select" => select::example(name)?,
        _ => return None,
    };
    let id = id.to_owned();
    let focus = cx.focus_handle();
    focus.focus(window, cx);
    Some(cx.new(|_| Stage { id, example, focus }))
}
