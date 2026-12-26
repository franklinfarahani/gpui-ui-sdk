use super::lasso_collection::{Kind, example as collection};
use gpui::{App, Window, prelude::*};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    collection(Kind::Desktop, window, cx)
}
