use gpui::IntoElement;

demos!(
    basic,
    first_component,
    group,
    group_rtl,
    group_single,
    render,
    rtl
);

#[cfg(test)]
mod tests {
    use crate::tests::{focused, mount, nodes, press};
    use gpui::TestAppContext;

    #[gpui::test]
    fn single_alignment_replaces_the_choice_and_cannot_deselect(cx: &mut TestAppContext) {
        let view = mount("toggle/group-single", cx);
        press("tab right enter enter", view);
        let focus = focused(view);
        assert_eq!(focus["label"], "Align center");
        assert_eq!(focus["toggled"], "True");
        assert!(
            nodes("Button", view)
                .iter()
                .any(|button| button["label"] == "Align start" && button["toggled"] == "False")
        );
    }
}
