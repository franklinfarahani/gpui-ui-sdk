// Adapted from UI SDK's inline-edit-files example (Apache-2.0).
use crate::shared::styles;
use gpui::{App, BoxShadow, FontWeight, IntoElement, Role, Window, div, hsla, prelude::*, px};

pub(super) const FILES: [(&str, &str, &str, &str); 6] = [
    ("notes", "Meeting notes.txt", "Today", "4 KB"),
    ("plan", "Garden plan.pdf", "Today", "1.2 MB"),
    ("porch", "Porch at dusk.jpg", "Mon", "3.8 MB"),
    ("seeds", "Seed order.csv", "Mon", "18 KB"),
    ("demo", "Kitchen demo.mp3", "Sep 12", "6.1 MB"),
    ("drafts", "Old drafts.zip", "Aug 30", "22 MB"),
];

fn icon_for(name: &str) -> styles::Icon {
    let suffix = name
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let path = match suffix.as_str() {
        "txt" | "pdf" => "M5 2H14L19 7V22H5ZM14 2V7H19M9 12H15M9 16H15",
        "jpg" | "png" => "M5 2H14L19 7V22H5ZM14 2V7H19M5 18L10 13L14 17L17 14L19 16M10 9H10.01",
        "csv" => "M5 2H14L19 7V22H5ZM14 2V7H19M9 11H15V18H9ZM12 11V18M9 14H15",
        "mp3" => {
            "M5 2H14L19 7V22H5ZM14 2V7H19M12 17V11L16 12M12 17a1.5 1.5 0 1 1-3 0a1.5 1.5 0 0 1 3 0Z"
        }
        "zip" => "M5 2H14L19 7V22H5ZM14 2V7H19M10 3H11M11 6H12M10 9H11M11 12H12M10 15H13V19H10Z",
        _ => "M5 2H14L19 7V22H5ZM14 2V7H19",
    };
    styles::Icon(path, 16.)
}

pub(super) fn folder(list: impl IntoElement) -> impl IntoElement {
    let colors = styles::colors();
    div()
        .id("garden-project")
        .role(Role::Group)
        .aria_label("Garden project")
        .w_full()
        .p_1()
        .rounded_lg()
        .bg(colors.surface_1)
        .shadow(vec![
            BoxShadow::new(px(0.), px(0.), colors.line.into()).spread_radius(px(1.)),
            BoxShadow::new(px(0.), px(1.), hsla(0., 0., 0.09, 0.05)).blur_radius(px(1.)),
        ])
        .child(
            styles::row().h(px(40.)).px_3().mb_1().border_b_1().border_color(colors.line_faint)
                .child(div().text_color(colors.muted).child(styles::Icon(
                    "M20 20H4a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h4l2 2h10a2 2 0 0 1 2 2v2M2 18l4-8h16l-2 10",
                    16.,
                )))
                .child(div().min_w_0().flex_1().truncate().font_weight(FontWeight::MEDIUM).child("Garden project"))
                .child(styles::hint().flex_none().child(format!("{} files",FILES.len()))),
        )
        .child(list)
}

pub(super) fn file(
    index: usize,
    name: &str,
    narrow: bool,
    content: impl IntoElement,
) -> impl IntoElement {
    let colors = styles::colors();
    let (_, _, modified, size) = FILES[index];
    styles::row()
        .w_full()
        .h_full()
        .min_w_0()
        .px_3()
        .gap_3()
        .child(
            div()
                .flex_none()
                .text_color(colors.muted)
                .child(icon_for(name)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .flex_1()
                .min_w_0()
                .child(content),
        )
        .when(!narrow, |row| {
            row.child(
                styles::hint()
                    .debug_selector(move || format!("file-modified-{index}"))
                    .w(px(56.))
                    .flex_none()
                    .child(modified),
            )
        })
        .child(
            styles::hint()
                .debug_selector(move || format!("file-size-{index}"))
                .w(px(48.))
                .flex_none()
                .text_right()
                .child(size),
        )
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    super::inline_edit_list::example(window, cx, true)
}
