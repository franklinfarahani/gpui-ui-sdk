//! Runs one demo natively: `cargo run --locked --example demos -- select/demo`.
//! With no id, it lists them.

mod shared;
#[cfg(test)]
mod tests;
pub mod theme;

#[cfg(not(target_family = "wasm"))]
fn main() {
    use crate::theme::Palette;
    use gpui::{App, Bounds, QuitMode, WindowBounds, WindowOptions, px, size};

    let Some(id) = std::env::args().nth(1) else {
        shared::ids().iter().for_each(|id| println!("{id}"));
        return;
    };
    let smoke = id == "--smoke-test";
    let id = if smoke { "select/demo".to_owned() } else { id };
    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            let bounds = Bounds::centered(None, size(px(360.), px(360.)), cx);
            let opening = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                move |window, cx| {
                    cx.set_global(Palette::for_appearance(window.appearance()));
                    window
                        .observe_window_appearance(|window, cx| {
                            cx.set_global(Palette::for_appearance(window.appearance()));
                            cx.refresh_windows();
                        })
                        .detach();
                    let Some(stage) = shared::open(&id, window, cx) else {
                        eprintln!("unknown demo {id:?}; run with no argument to list them");
                        std::process::exit(2);
                    };
                    if smoke {
                        window.on_next_frame(|window, _| {
                            window.on_next_frame(|window, _| {
                                println!("Select demo reached its second frame");
                                window.remove_window();
                            });
                        });
                    }
                    stage
                },
            );
            cx.spawn(async move |cx| {
                opening.await.expect("open the demo window");
                cx.update(|cx| cx.activate(true));
            })
            .detach();
        });
}

#[cfg(target_family = "wasm")]
fn main() {}
