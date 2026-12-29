#[path = "../../../../examples/demos/theme.rs"]
pub mod theme;
use crate::theme::Palette;
use gpui::{App, Entity, Window, prelude::*};
use wasm_bindgen::prelude::*;

#[path = "../../../../examples/demos/shared.rs"]
mod shared;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name = previewReady)]
    fn preview_ready(update: JsValue);
    #[wasm_bindgen(js_name = previewLog)]
    fn preview_log_js(message: &str);
    #[wasm_bindgen(js_name = previewFragment)]
    fn preview_fragment(fragment: &str);
    #[wasm_bindgen(js_name = previewLeave)]
    fn preview_leave_js(backwards: bool);
    #[wasm_bindgen(js_name = previewCopy)]
    fn preview_copy_js(text: &str, complete: JsValue);
    #[wasm_bindgen(js_name = previewPointerLock)]
    fn preview_pointer_lock(send: JsValue);
    #[wasm_bindgen(js_name = previewUnlock)]
    fn preview_unlock();
}

/// Reaches the page's console panel. Demo files call it through `shared::log`.
pub(crate) fn preview_log(message: &str) {
    preview_log_js(message);
}

/// Tells the page that Tab left the demo, so focus moves on in the page.
pub(crate) fn preview_leave(backwards: bool) {
    preview_leave_js(backwards);
}

/// Starts a browser clipboard write while the click still grants user activation.
pub(crate) fn preview_copy(
    text: &str,
    window: &Window,
    cx: &App,
    complete: impl FnOnce(bool, &mut Window, &mut App) + 'static,
) {
    let mut app = window.to_async(cx);
    let finish = Closure::once_aborting(move |copied: bool| {
        let _ = app.update(|window, cx| complete(copied, window, cx));
    });
    preview_copy_js(text, finish.into_js_value());
}

/// Forward relative mouse movement to the drag that crossed the threshold.
/// A late grant is released by the SDK even if another drag has since begun.
pub(crate) fn request_pointer_lock(
    input: gpui_ui_sdk::drag_and_drop::PointerLockInput,
    window: &Window,
    cx: &App,
) {
    let mut app = window.to_async(cx);
    let send = Closure::wrap(
        Box::new(move |event: String, x: f32, y: f32| match event.as_str() {
            "granted" => {
                input.granted(preview_unlock);
            }
            "move" => {
                let _ = app.update(|window, cx| {
                    input.relative_move(
                        gpui::point(gpui::px(x), gpui::px(y)),
                        window.modifiers(),
                        window,
                        cx,
                    );
                });
            }
            "released" => {
                let _ = app.update(|window, cx| input.released(window, cx));
            }
            "lost" => {
                let _ = app.update(|window, cx| input.lost(window, cx));
            }
            _ => {}
        }) as Box<dyn FnMut(String, f32, f32)>,
    );
    preview_pointer_lock(send.into_js_value());
}

fn palette(dark: bool, accent: Option<u32>, on_accent: Option<u32>) -> Palette {
    let base = if dark { Palette::DARK } else { Palette::LIGHT };
    Palette {
        accent: accent.unwrap_or(base.accent),
        on_accent: on_accent.unwrap_or(base.on_accent),
        ..base
    }
}

#[wasm_bindgen]
pub fn start(
    example: &str,
    dark: bool,
    accent: Option<u32>,
    on_accent: Option<u32>,
) -> Result<(), JsError> {
    let known = shared::ids().iter().any(|id| id == example);
    if !known {
        return Err(JsError::new(&format!("unknown example {example:?}")));
    }
    gpui_platform::web_init();
    let example = example.to_owned();

    gpui_platform::single_threaded_web().run(move |cx: &mut App| {
        cx.set_global(palette(dark, accent, on_accent));
        let geist = include_bytes!("../fonts/Geist.ttf");
        cx.text_system()
            .add_fonts(vec![
                std::borrow::Cow::Borrowed(geist),
                std::borrow::Cow::Borrowed(include_bytes!("../fonts/GeistMono.ttf")),
                std::borrow::Cow::Borrowed(include_bytes!("../fonts/NotoSerif.ttf")),
                std::borrow::Cow::Borrowed(include_bytes!("../fonts/Caveat.ttf")),
                std::borrow::Cow::Borrowed(include_bytes!("../fonts/Symbols.ttf")),
                std::borrow::Cow::Borrowed(include_bytes!("../fonts/Arabic.ttf")),
                std::borrow::Cow::Borrowed(include_bytes!("../fonts/Devanagari.ttf")),
                std::borrow::Cow::Borrowed(include_bytes!("../fonts/Japanese1.ttf")),
                std::borrow::Cow::Borrowed(include_bytes!("../fonts/Japanese2.ttf")),
                std::borrow::Cow::Borrowed(include_bytes!("../fonts/Japanese3.ttf")),
                std::borrow::Cow::Borrowed(include_bytes!("../fonts/Japanese4.ttf")),
                std::borrow::Cow::Borrowed(include_bytes!("../fonts/Japanese5.ttf")),
                std::borrow::Cow::Borrowed(include_bytes!("../fonts/Japanese6.ttf")),
                std::borrow::Cow::Borrowed(include_bytes!("../fonts/Japanese7.ttf")),
                std::borrow::Cow::Borrowed(include_bytes!("../fonts/Japanese8.ttf")),
                std::borrow::Cow::Borrowed(include_bytes!("../fonts/Japanese9.ttf")),
                std::borrow::Cow::Borrowed(include_bytes!("../fonts/Japanese11.ttf")),
                std::borrow::Cow::Borrowed(include_bytes!("../fonts/Japanese15.ttf")),
            ])
            .expect("load preview fonts");
        open(cx, move |window, cx| {
            shared::open(&example, window, cx).expect("start checked the id")
        });
    });
    Ok(())
}

fn open<T: Render + 'static>(
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<T> + 'static,
) {
    let opening = cx.open_window(Default::default(), move |window, cx| {
        window.on_next_frame(|window, _| {
            window.on_next_frame(|_, cx| {
                let app = cx.to_async();
                let update = Closure::wrap(Box::new(move |dark, accent, on_accent| {
                    app.update(|cx| {
                        cx.set_global(palette(dark, accent, on_accent));
                        cx.refresh_windows();
                    });
                })
                    as Box<dyn Fn(bool, Option<u32>, Option<u32>)>);
                preview_ready(update.into_js_value());
            })
        });
        build(window, cx)
    });
    cx.spawn(async move |cx| {
        opening.await.expect("open the preview window");
        cx.update(|cx| cx.activate(true));
    })
    .detach();
}
