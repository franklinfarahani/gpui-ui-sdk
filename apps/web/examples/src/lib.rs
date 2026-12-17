use gpui::{App, Context, Entity, Focusable, Window, div, prelude::*, rgb};
use gpui_ui_sdk::{
    basic::{Accordion, AccordionItem},
    controls::AccordionMode,
    theme::Palette,
};
use wasm_bindgen::prelude::*;

#[path = "../../../../examples/gallery.rs"]
mod gallery;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name = previewReady)]
    fn preview_ready(update: JsValue);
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
pub fn start(example: &str, dark: bool, accent: Option<u32>, on_accent: Option<u32>) {
    gpui_platform::web_init();
    let accordion = example == "accordion";
    gpui_platform::single_threaded_web().run(move |cx: &mut App| {
        cx.set_global(palette(dark, accent, on_accent));
        let geist = include_bytes!("../fonts/Geist.ttf");
        cx.text_system()
            .add_fonts(vec![
                std::borrow::Cow::Borrowed(geist),
                std::borrow::Cow::Borrowed(include_bytes!("../fonts/Symbols.ttf")),
            ])
            .expect("load preview fonts");
        if accordion {
            open(cx, Panels::new);
        } else {
            open(cx, gallery::Gallery::new);
        }
    });
}

fn open<T: Render + 'static>(cx: &mut App, new: fn(&mut Window, &mut Context<T>) -> T) {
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
        cx.new(|cx| new(window, cx))
    });
    cx.spawn(async move |cx| {
        opening.await.expect("open the preview window");
        cx.update(|cx| cx.activate(true));
    })
    .detach();
}

struct Panels(Entity<Accordion>);

impl Panels {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let panels = cx.new(|cx| {
            let mut accordion = Accordion::new(
                "Meeting details",
                vec![
                    AccordionItem::new("Host", "Host", |_, _| div().p_3().child("Grace Hopper")),
                    AccordionItem::new("Location", "Location", |_, _| div().p_3().child("Remote")),
                    AccordionItem::new("Recording", "Recording", |_, _| div()).disabled(),
                ],
                AccordionMode::Single { collapsible: true },
                cx,
            );
            accordion.set_open_items(["Host".into()], cx);
            accordion
        });
        window.focus(&panels.focus_handle(cx), cx);
        cx.observe(&panels, |_, _, cx| cx.notify()).detach();
        Self(panels)
    }
}

impl Render for Panels {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = Palette::get(cx);
        let open = self
            .0
            .read(cx)
            .open_items()
            .first()
            .map_or("Closed", |key| key.as_ref());
        window.set_window_title(&format!("Meeting details · {open}"));
        div()
            .font_family("Geist")
            .size_full()
            .bg(rgb(palette.surface))
            .text_color(rgb(palette.text))
            .p_5()
            .child(self.0.clone())
    }
}
