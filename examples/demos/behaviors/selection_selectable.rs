use super::selection_examples::{Scene, example as selection_example};
use gpui::{App, Window, prelude::*};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    selection_example::<3>(Scene::Selectable)
}
