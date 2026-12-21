use super::demo::item;
use crate::shared::log;
use gpui::{App, SharedString, Window, prelude::*};
use gpui_ui_sdk::{
    lists::tree_from_paths,
    tree::{Tree, TreeActivation, TreeOptions},
};
use std::{rc::Rc, time::Duration};

const PATHS: [&str; 8] = [
    "src/index.ts",
    "src/lib/format.ts",
    "src/lib/parse.ts",
    "src/routes/home.tsx",
    "src/routes/about.tsx",
    "tests/",
    "package.json",
    "tsconfig.json",
];

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let items = tree_from_paths(PATHS);
    Tree::with_options(TreeOptions {
        paths: PATHS.map(SharedString::from).into(),
        default_expanded: vec!["src".into()],
        default_value: vec!["src/index.ts".into()],
        activation: TreeActivation::Automatic,
        on_action: Some(Rc::new(|key, _, window, cx| {
            if !PATHS
                .iter()
                .any(|path| *path == key.as_ref() && !path.ends_with('/'))
            {
                return None;
            }
            let key = key.clone();
            let timer = cx.background_executor().timer(Duration::from_millis(600));
            Some(window.spawn(cx, async move |_| {
                timer.await;
                log(format!("Opened {key}"));
            }))
        })),
        ..Default::default()
    })
    .aria_label("Project")
    .w_full()
    .children(items.iter().map(item))
}
