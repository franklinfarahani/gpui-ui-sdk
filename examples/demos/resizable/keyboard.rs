use super::{ResizableOptions, panel, panel_props, split};
use gpui::{App, IntoElement, Window};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    split(
        ResizableOptions {
            step: Some(5.),
            large_step: Some(25.),
            ..Default::default()
        },
        panel(
            panel_props("original", Some(50.), 20.),
            &["Original", "v1.2.0"],
        ),
        panel(
            panel_props("changes", Some(50.), 20.),
            &["Changes", "v1.3.0"],
        ),
        "Resize original",
        false,
    )
}

#[cfg(test)]
mod tests {
    use crate::tests::{complete_key, mount, nodes, press};
    use gpui::TestAppContext;

    #[gpui::test]
    fn comparison_splitter_moves_by_both_configured_steps(cx: &mut TestAppContext) {
        let view = mount("resizable/keyboard", cx);
        let splitter = &nodes("Splitter", view)[0];
        assert_eq!(splitter["label"], "Resize original");
        assert_eq!(splitter["numeric_value"], 50.);
        press("tab", view);
        complete_key("right", view);
        assert_eq!(nodes("Splitter", view)[0]["numeric_value"], 55.);
        complete_key("shift-left", view);
        assert_eq!(nodes("Splitter", view)[0]["numeric_value"], 30.);
    }
}
