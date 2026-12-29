//! Plumbing shared by every demo, kept out of the demo files that the docs
//! show. A demo file has one `example` function, like upstream's `Example`,
//! which runs on every frame. This file gives it a page, a log and a title.

use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, KeyDownEvent, Window, div, prelude::*, px,
};

#[path = "search_popup.rs"]
mod search_popup;
#[path = "styles.rs"]
pub(crate) mod styles;

/// Return only text entries when a demo logs form values.
pub(crate) fn form_text(value: &gpui_ui_sdk::forms::FormValue) -> Option<&str> {
    match value {
        gpui_ui_sdk::forms::FormValue::Text(text) => Some(text),
        _ => None,
    }
}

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
    fn tab_direction(event: &KeyDownEvent) -> Option<bool> {
        let stroke = &event.keystroke;
        let m = stroke.modifiers;
        (stroke.key == "tab" && !m.alt && !m.control && !m.platform).then_some(m.shift)
    }

    fn step(backwards: bool, window: &mut Window, cx: &mut App) {
        if backwards {
            window.focus_prev(cx);
        } else {
            window.focus_next(cx);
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
            "behaviors/image-crop" => 280.,
            "image-cropper/basic" | "image-cropper/aspect-ratio" => {
                (f32::from(window.viewport_size().width) - 24.).clamp(0., 384.)
            }
            "drawer/outlet" | "drawer/non-modal" | "drawer/sides" => 240.,
            id if id.starts_with("carousel/") => {
                let max = if id == "carousel/pages" { 512. } else { 384. };
                (f32::from(window.viewport_size().width) - 16.).clamp(0., max)
            }
            id if id.starts_with("slider/") => {
                (f32::from(window.viewport_size().width) - 24.).clamp(0., 320.)
            }
            "timeline/horizontal" => {
                (f32::from(window.viewport_size().width) - 24.).clamp(0., 512.)
            }
            id if id.starts_with("timeline/") => {
                (f32::from(window.viewport_size().width) - 24.).clamp(0., 352.)
            }
            id if id.starts_with("waterfall/") => {
                waterfall::shared::width(window.viewport_size().width)
            }
            id if id.starts_with("segmented-control/") => {
                (f32::from(window.viewport_size().width) - 16.).clamp(0., 310.)
            }
            "toggle/basic" | "collapsible/basic" => {
                (f32::from(window.viewport_size().width) - 16.).clamp(0., 320.)
            }
            id if id.starts_with("resizable/")
                || id.starts_with("accordion/")
                || id.starts_with("pagination/")
                || id.starts_with("toolbar/") =>
            {
                (f32::from(window.viewport_size().width) - 16.).clamp(0., 448.)
            }
            "behaviors/area"
            | "behaviors/area-picker"
            | "behaviors/area-color"
            | "behaviors/area-effect"
            | "behaviors/area-focal"
            | "behaviors/hold-delete"
            | "behaviors/hold-cart"
            | "behaviors/hold-voice"
            | "behaviors/preview"
            | "behaviors/preview-fonts"
            | "behaviors/preview-themes"
            | "behaviors/preview-wallpaper"
            | "behaviors/preview-tabs"
            | "behaviors/preview-filters"
            | "behaviors/swipe-actions"
            | "behaviors/swipe-full"
            | "behaviors/swipe-mail"
            | "behaviors/swipe-alerts"
            | "behaviors/swipe-dismiss"
            | "behaviors/swipe-groceries" => {
                let max = match self.id.as_str() {
                    "behaviors/area-focal" => 302.,
                    id if id.starts_with("behaviors/area") => 274.,
                    "behaviors/hold-delete" | "behaviors/hold-cart" => 520.,
                    "behaviors/preview-wallpaper" => 256.,
                    _ => 370.,
                };
                (f32::from(window.viewport_size().width) - 16.).clamp(0., max)
            }
            "behaviors/move"
            | "behaviors/resize"
            | "behaviors/spans"
            | "behaviors/move-board"
            | "behaviors/move-snap"
            | "behaviors/move-group"
            | "behaviors/move-zoom"
            | "behaviors/move-live"
            | "behaviors/move-seating"
            | "behaviors/move-desktop"
            | "behaviors/resize-dashboard"
            | "behaviors/resize-ratio"
            | "behaviors/resize-windows"
            | "behaviors/resize-draw"
            | "behaviors/resize-slide"
            | "behaviors/resize-region"
            | "behaviors/spans-calendar"
            | "behaviors/spans-week"
            | "behaviors/spans-edit"
            | "behaviors/spans-roadmap"
            | "behaviors/spans-video" => {
                let max = match self.id.as_str() {
                    "behaviors/move-zoom" => 410.,
                    "behaviors/resize-slide" => 482.,
                    id if id.starts_with("behaviors/spans") => 560.,
                    _ => 274.,
                };
                (f32::from(window.viewport_size().width) - 16.).clamp(0., max)
            }
            "behaviors/connect" | "behaviors/connect-patch" => 288.,
            "behaviors/connect-schema"
            | "behaviors/connect-automation"
            | "behaviors/connect-match"
            | "behaviors/viewport"
            | "behaviors/viewport-org-chart"
            | "behaviors/viewport-find"
            | "behaviors/viewport-fit"
            | "behaviors/viewport-pan"
            | "behaviors/viewport-points"
            | "behaviors/viewport-photo"
            | "behaviors/viewport-whiteboard" => {
                let max = match self.id.as_str() {
                    "behaviors/viewport-photo" => 440.,
                    "behaviors/connect-match" => 480.,
                    _ => 560.,
                };
                (f32::from(window.viewport_size().width) - 16.).clamp(0., max)
            }
            "behaviors/popup-account" | "behaviors/popup-share" => 480.,
            "behaviors/scroll-picker-alarm"
            | "behaviors/scroll-picker-birthday"
            | "behaviors/scroll-picker-pages"
            | "behaviors/scroll-picker-timer" => 384.,
            "behaviors/stick-to-bottom" | "behaviors/stick-chat" => 320.,
            "behaviors/stick-assistant" | "behaviors/stick-build" => 520.,
            "behaviors/stick-comments" => 600.,
            "behaviors/listbox" => 224.,
            "behaviors/listbox-assignee"
            | "behaviors/listbox-commands"
            | "behaviors/listbox-emoji" => 368.,
            "behaviors/tree-check-strategies" => 320.,
            "core/tree-checkboxes" => 288.,
            "behaviors/tree-check-filters" | "behaviors/tree-check-access" => 600.,
            "behaviors/tree-check-backup" => 384.,
            "behaviors/tree-outline"
            | "behaviors/tree-flat"
            | "behaviors/tree-expand"
            | "behaviors/tree-paths" => 320.,
            "behaviors/tree-nav" | "behaviors/tree-explorer" | "behaviors/tree-replies" => 560.,
            "behaviors/virtualizer" => 288.,
            "behaviors/virtualizer-find" => 416.,
            "behaviors/virtualizer-horizontal" | "behaviors/virtualizer-measure" => 320.,
            "behaviors/virtualizer-contacts" | "behaviors/virtualizer-jump" => 378.,
            "behaviors/virtualizer-logs" | "behaviors/virtualizer-frames" => 544.,
            "behaviors/popup-presets" => 320.,
            "behaviors/popup-controller" => 288.,
            "behaviors/popup-options" | "behaviors/popup-payload" => 384.,
            "behaviors/popup-profile" => 520.,
            "experiments/link-preview" => 448.,
            "behaviors/grid-focus" | "behaviors/grid-focus-disabled" => 236.,
            "behaviors/inline-edit" | "behaviors/inline-edit-fields" => 320.,
            "behaviors/inline-edit-files" => 480.,
            "combobox/async" | "combobox/infinite" => 304.,
            "combobox/positioning" => {
                (f32::from(window.viewport_size().width) - 32.).clamp(0., 320.)
            }
            "autocomplete/positioning" => {
                (f32::from(window.viewport_size().width) - 24.).clamp(0., 352.)
            }
            "autocomplete/animation"
            | "autocomplete/presentation"
            | "autocomplete/rtl"
            | "autocomplete/icons"
            | "autocomplete/clear"
            | "autocomplete/custom-rendering"
            | "autocomplete/demo"
            | "autocomplete/auto-highlight"
            | "autocomplete/inline"
            | "autocomplete/data"
            | "autocomplete/groups"
            | "autocomplete/disabled"
            | "autocomplete/controller"
            | "autocomplete/controlled"
            | "autocomplete/form"
            | "autocomplete/search"
            | "autocomplete/async"
            | "autocomplete/filter"
            | "autocomplete/highlight"
            | "autocomplete/recent"
            | "autocomplete/open-on-focus"
            | "combobox/animation"
            | "combobox/clear"
            | "combobox/demo"
            | "combobox/disabled"
            | "combobox/icons"
            | "combobox/rtl"
            | "combobox/form"
            | "combobox/popup"
            | "combobox/presentation"
            | "combobox/auto-highlight"
            | "combobox/chips-overflow"
            | "combobox/controlled"
            | "combobox/controller"
            | "combobox/create"
            | "combobox/max-selected"
            | "combobox/multiple"
            | "combobox/select-all"
            | "combobox/custom-items"
            | "combobox/custom-rendering"
            | "combobox/groups"
            | "combobox/object-values"
            | "combobox/virtualized"
            | "combobox/custom-value"
            | "combobox/filter"
            | "combobox/highlight"
            | "combobox/recent" => {
                // Leave the same edge clearance as the popup collision padding.
                (f32::from(window.viewport_size().width) - 16.).clamp(0., 320.)
            }
            id if id.starts_with("command/")
                && !matches!(id, "command/dialog" | "command/popover") =>
            {
                (f32::from(window.viewport_size().width) - 16.).clamp(0., 384.)
            }
            "behaviors/inline-edit-prices" | "behaviors/inline-edit-profile" => 416.,
            "behaviors/grid-focus-range" => 224.,
            "behaviors/grid-focus-budget" | "behaviors/grid-focus-month" => 520.,
            "behaviors/grid-focus-reveal" => 288.,
            "behaviors/grid-focus-access"
            | "behaviors/spatial-shelves"
            | "behaviors/spatial-tiles" => 584.,
            "behaviors/spatial-focus" | "behaviors/keep-focus" => 384.,
            "behaviors/keep-focus-todo" | "behaviors/keep-focus-priorities" => 448.,
            "behaviors/keep-focus-stages" => 640.,
            "behaviors/tree-reorder"
            | "behaviors/tree-reorder-limits"
            | "behaviors/drag-preview" => 288.,
            "behaviors/drag-preview-album"
            | "behaviors/drag-preview-cart"
            | "behaviors/drag-preview-files" => 600.,
            "behaviors/reorder-preview"
            | "behaviors/reorder"
            | "behaviors/reorder-messages"
            | "behaviors/reorder-group"
            | "behaviors/auto-scroll" => 240.,
            "behaviors/reorder-queue" => 584.,
            "behaviors/reorder-grid" => 320.,
            "behaviors/reorder-buttons" => 288.,
            "behaviors/reorder-apps" => 448.,
            "behaviors/reorder-form" => 520.,
            "calendar/range" | "calendar/two-months" | "calendar/formats" => {
                if window.viewport_size().width >= px(calendar::TWO_MONTH_WIDTH) {
                    calendar::TWO_MONTH_WIDTH
                } else {
                    280.
                }
            }
            "calendar/custom-grid" => 300.,
            id if id.starts_with("calendar/")
                || id.starts_with("date-picker/")
                || id.starts_with("date-input/") =>
            {
                280.
            }
            "behaviors/auto-scroll-day" => 352.,
            "behaviors/auto-scroll-queue" => 384.,
            "behaviors/auto-scroll-board" => 584.,
            "behaviors/transfer-board" | "behaviors/transfer-teams" => 416.,
            "behaviors/transfer" => 304.,
            "behaviors/transfer-columns" => 448.,
            "behaviors/transfer-meals" => 352.,
            "behaviors/bind-drag" | "behaviors/bind-drag-collapse" => 448.,
            "behaviors/bind-drag-split"
            | "behaviors/bind-drag-dial"
            | "behaviors/tree-reorder-folders"
            | "behaviors/tree-reorder-layers"
            | "behaviors/tree-reorder-outline" => 600.,
            "behaviors/bind-drag-scrub" => 192.,
            "behaviors/bind-drag-compare" => 400.,
            "behaviors/focus-recovery" => 256.,
            "behaviors/focus-recovery-recipients" | "behaviors/focus-recovery-notifications" => {
                448.
            }
            "behaviors/focus-recovery-tabs" => 560.,
            "behaviors/roving-focus-items" => 288.,
            "behaviors/roving-focus-move" => 122.,
            "behaviors/roving-focus-toolbar"
            | "behaviors/roving-focus-labels"
            | "behaviors/roving-focus-reactions" => 448.,
            "behaviors/roving-focus-remember" => 320.,
            "behaviors/roving-focus-ring" => 240.,
            "behaviors/roving-focus" => 320.,
            "behaviors/spatial-seats" => 448.,
            "behaviors/input-hints-checkout" | "behaviors/input-hints-contact" => 448.,
            "behaviors/input-hints" | "behaviors/input-hints-code" => 320.,
            "behaviors/typeahead-files" | "behaviors/typeahead-contacts" => 448.,
            "core/city-picker" => 248.,
            "core/read-parts" | "core/test-inputs" | "core/test-confirm-button" => 448.,
            "core/check-tabs" | "core/check-direction" | "core/check-server" => 320.,
            "core/command-search" | "core/command-highlights" | "behaviors/typeahead-countries" => {
                320.
            }
            "behaviors/nearest-city" | "dialog/inline" => 320.,
            "dialog/payload" => 310.,
            "alert-dialog/confirm" | "toast/overlay-host" => 240.,
            id if id.starts_with("otp-input/")
                || id.starts_with("file-input/")
                || id.starts_with("guides/")
                || id == "core/rating-agent"
                || id.starts_with("behaviors/number-")
                || id.starts_with("behaviors/date-")
                || id == "behaviors/month-sizes"
                || id == "core/month-grid" =>
            {
                328.
            }
            _ => 192.,
        };
        let stage = if self.id.starts_with("command/")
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
            .font_family(SANS_FONT)
            .size_full()
            .overflow_hidden()
            .bg(colors.paper)
            .text_color(colors.ink)
            .text_size(px(14.))
            .line_height(px(20.))
            .flex()
            .justify_center()
            .pt(px(24.))
            // A popup may move focus itself and consume Tab. Check the
            // destination after dispatch even if the key never bubbles here.
            .when_some(self.ends.clone(), |stage, (first, last)| {
                stage.capture_key_down(move |event, window, cx| {
                    let Some(backwards) = Self::tab_direction(event) else {
                        return;
                    };
                    let exit = if backwards { &first } else { &last }.clone();
                    window.defer(cx, move |window, cx| {
                        if exit.is_focused(window) {
                            #[cfg(target_family = "wasm")]
                            crate::preview_leave(backwards);
                            Self::step(!backwards, window, cx);
                        }
                    });
                })
            })
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if let Some(backwards) = Self::tab_direction(event) {
                    Self::step(backwards, window, cx);
                    // Entering the demo from the stage skips the near sentinel.
                    if let Some((first, last)) = &this.ends
                        && (if backwards { last } else { first }).is_focused(window)
                    {
                        Self::step(backwards, window, cx);
                    }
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
            .when(
                self.id.starts_with("command/")
                    || self.id.starts_with("toast/")
                    || self.id.starts_with("autocomplete/")
                    || self.id.starts_with("combobox/")
                    || matches!(
                        self.id.as_str(),
                        "behaviors/auto-scroll-day"
                            | "behaviors/auto-scroll-board"
                            | "behaviors/auto-scroll-queue"
                            | "behaviors/transfer-board"
                            | "behaviors/transfer"
                            | "behaviors/transfer-teams"
                            | "behaviors/transfer-meals"
                            | "behaviors/transfer-columns"
                            | "behaviors/reorder-preview"
                            | "behaviors/reorder"
                            | "behaviors/reorder-messages"
                            | "behaviors/reorder-queue"
                            | "behaviors/reorder-buttons"
                            | "behaviors/reorder-form"
                            | "behaviors/reorder-group"
                            | "behaviors/reorder-grid"
                            | "behaviors/reorder-apps"
                            | "behaviors/tree-reorder"
                            | "behaviors/tree-reorder-limits"
                            | "behaviors/tree-reorder-outline"
                            | "behaviors/tree-reorder-folders"
                            | "behaviors/tree-reorder-layers"
                            | "behaviors/virtualizer-contacts"
                            | "behaviors/popup-share"
                            | "behaviors/drag-preview-cart"
                            | "behaviors/drag-preview-files"
                            | "behaviors/drag-preview-album"
                    ),
                |stage| stage.child(gpui_ui_sdk::platform::prepare_announcements(window, cx)),
            )
            .children(Self::end(self.ends.as_ref().map(|(_, last)| last)))
    }
}

// The WASM text system can only resolve families loaded by the preview host.
pub(crate) const SERIF_FONT: &str = if cfg!(target_family = "wasm") {
    "Noto Serif"
} else {
    "serif"
};

pub(crate) const SCRIPT_FONT: &str = if cfg!(target_family = "wasm") {
    "Caveat"
} else {
    "Comic Sans MS"
};

pub(crate) const MONO_FONT: &str = if cfg!(target_family = "wasm") {
    "Geist Mono"
} else {
    "monospace"
};

pub(crate) const SANS_FONT: &str = if cfg!(target_family = "wasm") {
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

#[path = "accordion/mod.rs"]
pub(crate) mod accordion;
#[path = "alert_dialog/mod.rs"]
pub(crate) mod alert_dialog;
#[path = "autocomplete/mod.rs"]
pub(crate) mod autocomplete;
#[path = "avatar/mod.rs"]
pub(crate) mod avatar;
#[path = "behaviors/mod.rs"]
pub(crate) mod behaviors;
#[path = "button/mod.rs"]
pub(crate) mod button;
#[path = "calendar/mod.rs"]
pub(crate) mod calendar;
#[path = "carousel/mod.rs"]
pub(crate) mod carousel;
#[path = "check_controls/mod.rs"]
mod check_controls;
#[path = "collapsible/mod.rs"]
pub(crate) mod collapsible;
#[path = "color_picker/mod.rs"]
pub(crate) mod color_picker;
#[path = "combobox/mod.rs"]
pub(crate) mod combobox;
#[path = "command/mod.rs"]
pub(crate) mod command;
#[path = "core/mod.rs"]
pub(crate) mod core;
#[path = "date_input/mod.rs"]
pub(crate) mod date_input;
#[path = "date_picker/mod.rs"]
pub(crate) mod date_picker;
#[path = "dialog/mod.rs"]
pub(crate) mod dialog;
#[path = "drawer/mod.rs"]
pub(crate) mod drawer;
#[path = "field/mod.rs"]
pub(crate) mod field;
#[path = "file_input/mod.rs"]
pub(crate) mod file_input;
#[path = "gauges/mod.rs"]
mod gauges;
#[path = "guides/mod.rs"]
pub(crate) mod guides;
#[path = "hover_card/mod.rs"]
pub(crate) mod hover_card;
#[path = "image_cropper/mod.rs"]
pub(crate) mod image_cropper;
#[path = "label/mod.rs"]
pub(crate) mod label;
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
#[path = "otp_input/mod.rs"]
pub(crate) mod otp_input;
#[path = "pagination/mod.rs"]
pub(crate) mod pagination;
#[path = "popover/mod.rs"]
pub(crate) mod popover;
#[path = "preferences/mod.rs"]
pub(crate) mod preferences;
#[path = "rating/mod.rs"]
pub(crate) mod rating;
#[path = "resizable/mod.rs"]
pub(crate) mod resizable;
#[path = "scroll_area/mod.rs"]
pub(crate) mod scroll_area;
#[path = "segmented_control/mod.rs"]
pub(crate) mod segmented_control;
#[path = "select/mod.rs"]
pub(crate) mod select;
#[path = "separator/mod.rs"]
pub(crate) mod separator;
#[path = "shortcuts/mod.rs"]
pub(crate) mod shortcuts;
#[path = "slider/mod.rs"]
pub(crate) mod slider;
#[path = "tabs/mod.rs"]
pub(crate) mod tabs;
#[path = "text_fields/mod.rs"]
mod text_fields;
#[path = "timeline/mod.rs"]
pub(crate) mod timeline;
#[path = "toast/mod.rs"]
pub(crate) mod toast;
#[path = "toggle/mod.rs"]
pub(crate) mod toggle;
#[path = "token_input/mod.rs"]
pub(crate) mod token_input;
#[path = "toolbar/mod.rs"]
pub(crate) mod toolbar;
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
        ("accordion", accordion::names()),
        ("avatar", avatar::names()),
        ("button", button::names()),
        ("collapsible", collapsible::names()),
        ("color-picker", color_picker::names()),
        ("date-picker", date_picker::names()),
        ("hover-card", hover_card::names()),
        ("image-cropper", image_cropper::names()),
        ("label", label::names()),
        ("menubar", menubar::names()),
        ("calendar", calendar::names()),
        ("meter", gauges::meter::names()),
        ("pagination", pagination::names()),
        ("progress", gauges::progress::names()),
        ("rating", rating::names()),
        ("guides", guides::names()),
        ("file-input", file_input::names()),
        ("otp-input", otp_input::names()),
        ("input", text_fields::input::names()),
        ("password-input", text_fields::password_input::names()),
        ("textarea", text_fields::textarea::names()),
        ("checkbox", check_controls::checkbox::names()),
        ("radio", check_controls::radio::names()),
        ("switch", check_controls::switch::names()),
        ("timeline", timeline::names()),
        ("date-input", date_input::names()),
        ("number-input", number_input::names()),
        ("listbox", listbox::names()),
        ("menu", menu::names()),
        ("alert-dialog", alert_dialog::names()),
        ("dialog", dialog::names()),
        ("behaviors", behaviors::names()),
        ("carousel", carousel::names()),
        ("core", core::names()),
        ("experiments", vec!["link-preview".into()]),
        ("preferences", preferences::names()),
        ("shortcuts", shortcuts::names()),
        ("drawer", drawer::names()),
        ("field", field::names()),
        ("toast", toast::names()),
        ("popover", popover::names()),
        ("resizable", resizable::names()),
        ("scroll-area", scroll_area::names()),
        ("segmented-control", segmented_control::names()),
        ("slider", slider::names()),
        ("tabs", tabs::names()),
        ("toggle", toggle::names()),
        ("tooltip", tooltip::names()),
        ("toolbar", toolbar::names()),
        ("tree", tree::names()),
        ("waterfall", waterfall::names()),
        ("autocomplete", autocomplete::names()),
        ("combobox", combobox::names()),
        ("trigger-menu", trigger_menu::names()),
        ("command", command::names()),
        ("token-input", token_input::names()),
        ("navigation-menu", navigation_menu::names()),
        ("select", select::names()),
        ("separator", separator::names()),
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
        "accordion" => accordion::example(name)?,
        "avatar" => avatar::example(name)?,
        "button" => button::example(name)?,
        "collapsible" => collapsible::example(name)?,
        "color-picker" => color_picker::example(name)?,
        "date-picker" => date_picker::example(name)?,
        "hover-card" => hover_card::example(name)?,
        "image-cropper" => image_cropper::example(name)?,
        "label" => label::example(name)?,
        "menubar" => menubar::example(name)?,
        "calendar" => calendar::example(name)?,
        "meter" => gauges::meter::example(name)?,
        "pagination" => pagination::example(name)?,
        "progress" => gauges::progress::example(name)?,
        "rating" => rating::example(name)?,
        "guides" => guides::example(name)?,
        "file-input" => file_input::example(name)?,
        "otp-input" => otp_input::example(name)?,
        "input" => text_fields::input::example(name)?,
        "password-input" => text_fields::password_input::example(name)?,
        "textarea" => text_fields::textarea::example(name)?,
        "checkbox" => check_controls::checkbox::example(name)?,
        "radio" => check_controls::radio::example(name)?,
        "switch" => check_controls::switch::example(name)?,
        "timeline" => timeline::example(name)?,
        "date-input" => date_input::example(name)?,
        "number-input" => number_input::example(name)?,
        "listbox" => listbox::example(name)?,
        "menu" => menu::example(name)?,
        "alert-dialog" => alert_dialog::example(name)?,
        "dialog" => dialog::example(name)?,
        "behaviors" => behaviors::example(name)?,
        "carousel" => carousel::example(name)?,
        "core" => core::example(name)?,
        "experiments" if name == "link-preview" => |window: &mut Window, cx: &mut App| {
            behaviors::link_preview::example(window, cx).into_any_element()
        },
        "preferences" => preferences::example(name)?,
        "shortcuts" => shortcuts::example(name)?,
        "drawer" => drawer::example(name)?,
        "field" => field::example(name)?,
        "toast" => toast::example(name)?,
        "popover" => popover::example(name)?,
        "resizable" => resizable::example(name)?,
        "scroll-area" => scroll_area::example(name)?,
        "segmented-control" => segmented_control::example(name)?,
        "slider" => slider::example(name)?,
        "tabs" => tabs::example(name)?,
        "toggle" => toggle::example(name)?,
        "tooltip" => tooltip::example(name)?,
        "toolbar" => toolbar::example(name)?,
        "tree" => tree::example(name)?,
        "waterfall" => waterfall::example(name)?,
        "autocomplete" => autocomplete::example(name)?,
        "combobox" => combobox::example(name)?,
        "trigger-menu" => trigger_menu::example(name)?,
        "command" => command::example(name)?,
        "token-input" => token_input::example(name)?,
        "navigation-menu" => navigation_menu::example(name)?,
        "select" => select::example(name)?,
        "separator" => separator::example(name)?,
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

#[cfg(all(test, not(target_family = "wasm")))]
#[gpui::test]
fn desktop_select_tab_wraps_on_the_trigger_after_escape(cx: &mut gpui::TestAppContext) {
    use crate::tests::{focused, mount, nodes, press};

    let cx = mount("select/demo", cx);
    press("tab enter", cx);
    assert!(!nodes("ListBox", cx).is_empty());
    press("escape", cx);
    assert!(nodes("ListBox", cx).is_empty());
    let trigger = focused(cx);
    assert_eq!(trigger["label"], "Role");
    assert_eq!(trigger["role"], "ComboBox");

    for key in ["tab", "shift-tab"] {
        press(key, cx);
        assert_eq!(focused(cx), trigger, "{key} after Escape");
    }
}
