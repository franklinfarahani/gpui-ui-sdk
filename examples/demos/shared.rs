//! Plumbing shared by every demo, kept out of the demo files that the docs
//! show. A demo file has one `example` function, like upstream's `Example`,
//! which runs on every frame. This file gives it a page, a log and a title.

use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, KeyDownEvent, Window, div, prelude::*, px,
};

#[path = "styles.rs"]
pub(crate) mod styles;

/// Prints natively. In the browser the page's console panel receives it.
pub(crate) fn log(message: impl AsRef<str>) {
    #[cfg(test)]
    LOGGED.with(|logged| logged.borrow_mut().push(message.as_ref().to_owned()));
    #[cfg(not(target_family = "wasm"))]
    println!("{}", message.as_ref());
    #[cfg(target_family = "wasm")]
    crate::preview_log(message.as_ref());
}

/// Route a guide link to its containing page. Standalone demos print the destination.
pub(crate) fn follow_fragment(fragment: &str) {
    #[cfg(target_family = "wasm")]
    crate::preview_fragment(fragment);
    #[cfg(not(target_family = "wasm"))]
    log(format!("#{fragment}"));
}

#[cfg(test)]
thread_local!(pub static LOGGED: std::cell::RefCell<Vec<String>> = Default::default());

type Example = fn(&mut Window, &mut App) -> AnyElement;

/// The page around a demo. It is the window's root view.
pub(crate) struct Stage {
    id: String,
    example: Example,
    // Where Tab starts from, like a page's body.
    focus: FocusHandle,
    // In a browser, Tab past either end leaves the demo for the page.
    ends: Option<(FocusHandle, FocusHandle)>,
}

impl Stage {
    // Tab onto the sentinel in the direction of travel leaves the demo; onto the
    // other one means focus came from the stage itself, so it steps past it.
    fn tab(&mut self, backwards: bool, window: &mut Window, cx: &mut App) {
        let step = |window: &mut Window, cx: &mut App, back: bool| {
            if back {
                window.focus_prev(cx);
            } else {
                window.focus_next(cx);
            }
        };
        step(window, cx, backwards);
        let Some((first, last)) = &self.ends else {
            return;
        };
        let (exit, entry) = if backwards {
            (first, last)
        } else {
            (last, first)
        };
        if exit.is_focused(window) {
            #[cfg(target_family = "wasm")]
            crate::preview_leave(backwards);
            step(window, cx, !backwards);
        } else if entry.is_focused(window) {
            step(window, cx, backwards);
        }
    }

    fn end(handle: Option<&FocusHandle>) -> Option<AnyElement> {
        let handle = handle?;
        Some(div().track_focus(handle).size_0().into_any_element())
    }
}

impl Render for Stage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        styles::begin_frame(cx);
        let colors = styles::colors();
        window.set_window_title(&self.id);
        let content_width = match self.id.as_str() {
            "drawer/outlet" | "drawer/non-modal" | "drawer/sides" => 240.,
            "dialog/inline" => 320.,
            "dialog/payload" => 310.,
            "alert-dialog/confirm" | "toast/overlay-host" => 240.,
            _ => 192.,
        };
        let stage = if self.id == "command/dialog"
            || self.id.starts_with("dialog/")
            || self.id.starts_with("drawer/")
            || self.id.starts_with("alert-dialog/")
        {
            use gpui_ui_sdk::shortcuts::{SHORTCUTS, bind_shortcuts};
            bind_shortcuts(div(), SHORTCUTS(window, cx), |_, _| Default::default())
        } else {
            div()
        };
        stage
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
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let stroke = &event.keystroke;
                let m = stroke.modifiers;
                if stroke.key == "tab" && !m.alt && !m.control && !m.platform {
                    this.tab(m.shift, window, cx);
                    cx.stop_propagation();
                }
            }))
            .children(Self::end(self.ends.as_ref().map(|(first, _)| first)))
            .child(
                div()
                    .w(px(content_width))
                    .max_w_full()
                    .child((self.example)(window, cx)),
            )
            .children(Self::end(self.ends.as_ref().map(|(_, last)| last)))
    }
}

const FONT: &str = if cfg!(target_family = "wasm") {
    "Geist"
} else {
    ".SystemUIFont"
};

macro_rules! demos {
    ($($module:ident),* $(,)?) => {
        $(pub(crate) mod $module;)*
        /// Demo names as upstream spells them.
        pub(crate) fn names() -> Vec<String> {
            [$(stringify!($module)),*].map(|name| name.trim_start_matches("r#").replace('_', "-")).into()
        }
        pub(crate) fn example(name: &str) -> Option<crate::shared::Example> {
            match name {
                $(n if n == stringify!($module).trim_start_matches("r#").replace('_', "-") => {
                    Some(|window, cx| $module::example(window, cx).into_any_element())
                })*
                _ => None,
            }
        }
    };
}

#[path = "alert_dialog/mod.rs"]
pub(crate) mod alert_dialog;
#[path = "autocomplete/mod.rs"]
pub(crate) mod autocomplete;
#[path = "color_picker/mod.rs"]
pub(crate) mod color_picker;
#[path = "combobox/mod.rs"]
pub(crate) mod combobox;
#[path = "command/mod.rs"]
pub(crate) mod command;
#[path = "date_picker/mod.rs"]
pub(crate) mod date_picker;
#[path = "dialog/mod.rs"]
pub(crate) mod dialog;
#[path = "drawer/mod.rs"]
pub(crate) mod drawer;
#[path = "hover_card/mod.rs"]
pub(crate) mod hover_card;
#[path = "image_cropper/mod.rs"]
pub(crate) mod image_cropper;
#[path = "listbox/mod.rs"]
pub(crate) mod listbox;
#[path = "menu/mod.rs"]
pub(crate) mod menu;
#[path = "menubar/mod.rs"]
pub(crate) mod menubar;
#[path = "navigation_menu/mod.rs"]
pub(crate) mod navigation_menu;
#[path = "number_input/mod.rs"]
pub(crate) mod number_input;
#[path = "popover/mod.rs"]
pub(crate) mod popover;
#[path = "select/mod.rs"]
pub(crate) mod select;
#[path = "tabs/mod.rs"]
pub(crate) mod tabs;
#[path = "toast/mod.rs"]
pub(crate) mod toast;
#[path = "toggle/mod.rs"]
pub(crate) mod toggle;
#[path = "token_input/mod.rs"]
pub(crate) mod token_input;
#[path = "tooltip/mod.rs"]
pub(crate) mod tooltip;
#[path = "tree/mod.rs"]
pub(crate) mod tree;
#[path = "trigger_menu/mod.rs"]
pub(crate) mod trigger_menu;
#[path = "waterfall/mod.rs"]
pub(crate) mod waterfall;

/// Every demo id, such as `select/search-groups`.
pub(crate) fn ids() -> Vec<String> {
    [
        ("color-picker", color_picker::names()),
        ("date-picker", date_picker::names()),
        ("hover-card", hover_card::names()),
        ("image-cropper", image_cropper::names()),
        ("menubar", menubar::names()),
        ("number-input", number_input::names()),
        ("listbox", listbox::names()),
        ("menu", menu::names()),
        ("alert-dialog", alert_dialog::names()),
        ("dialog", dialog::names()),
        ("drawer", drawer::names()),
        ("toast", toast::names()),
        ("popover", popover::names()),
        ("tabs", tabs::names()),
        ("toggle", toggle::names()),
        ("tooltip", tooltip::names()),
        ("tree", tree::names()),
        ("waterfall", waterfall::names()),
        ("autocomplete", autocomplete::names()),
        ("combobox", combobox::names()),
        ("trigger-menu", trigger_menu::names()),
        ("command", command::names()),
        ("token-input", token_input::names()),
        ("navigation-menu", navigation_menu::names()),
        ("select", select::names()),
    ]
    .into_iter()
    .flat_map(|(component, names)| {
        names
            .into_iter()
            .map(move |name| format!("{component}/{name}"))
    })
    .collect()
}

/// Builds the demo for an id. An unknown id is `None`.
pub(crate) fn open(id: &str, window: &mut Window, cx: &mut App) -> Option<Entity<Stage>> {
    let (component, name) = id.split_once('/')?;
    let example = match component {
        "color-picker" => color_picker::example(name)?,
        "date-picker" => date_picker::example(name)?,
        "hover-card" => hover_card::example(name)?,
        "image-cropper" => image_cropper::example(name)?,
        "menubar" => menubar::example(name)?,
        "number-input" => number_input::example(name)?,
        "listbox" => listbox::example(name)?,
        "menu" => menu::example(name)?,
        "alert-dialog" => alert_dialog::example(name)?,
        "dialog" => dialog::example(name)?,
        "drawer" => drawer::example(name)?,
        "toast" => toast::example(name)?,
        "popover" => popover::example(name)?,
        "tabs" => tabs::example(name)?,
        "toggle" => toggle::example(name)?,
        "tooltip" => tooltip::example(name)?,
        "tree" => tree::example(name)?,
        "waterfall" => waterfall::example(name)?,
        "autocomplete" => autocomplete::example(name)?,
        "combobox" => combobox::example(name)?,
        "trigger-menu" => trigger_menu::example(name)?,
        "command" => command::example(name)?,
        "token-input" => token_input::example(name)?,
        "navigation-menu" => navigation_menu::example(name)?,
        "select" => select::example(name)?,
        _ => return None,
    };
    let id = id.to_owned();
    let focus = cx.focus_handle();
    focus.focus(window, cx);
    Some(cx.new(|cx| {
        let ends = cfg!(target_family = "wasm").then(|| {
            (
                cx.focus_handle().tab_stop(true),
                cx.focus_handle().tab_stop(true),
            )
        });
        Stage {
            id,
            example,
            focus,
            ends,
        }
    }))
}
