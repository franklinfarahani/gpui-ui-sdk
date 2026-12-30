mod indexed;
mod listeners;
mod listing;
mod locale;
use super::*;
use crate::field::{Field, FieldLabel};
use gpui::{
    Context, FocusHandle, Modifiers, MouseButton, Point, Render, TestAppContext, VisualTestContext,
    point, prelude::*, px,
};
use std::{cell::RefCell, time::Duration};

type Build = Box<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// A window whose content is what `build` returns, between two focus stops.
struct Page {
    build: Build,
    before: FocusHandle,
    after: FocusHandle,
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let stop = |name: &'static str, focus: &FocusHandle| {
            div()
                .id(name)
                .debug_selector(move || name.into())
                .size(px(10.))
                .track_focus(&focus.clone().tab_stop(true))
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_start()
            .child(stop("before", &self.before))
            .child((self.build)(window, cx))
            .child(stop("after", &self.after))
    }
}

struct Mounted<'a> {
    cx: &'a mut VisualTestContext,
    select: SelectController,
    before: FocusHandle,
    after: FocusHandle,
    log: Log,
}

type Log = Rc<RefCell<Vec<String>>>;

fn mount_any<E: IntoElement>(
    cx: &mut TestAppContext,
    build: impl Fn(&Log) -> E + 'static,
) -> (&mut VisualTestContext, FocusHandle, FocusHandle, Log) {
    let log = Log::default();
    let heard = log.clone();
    let (page, cx) = cx.add_window_view(move |_, cx| Page {
        build: Box::new(move |_, _| build(&heard).into_any_element()),
        before: cx.focus_handle(),
        after: cx.focus_handle(),
    });
    let (before, after) = page.read_with(cx, |page, _| (page.before.clone(), page.after.clone()));
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    (cx, before, after, log)
}

/// Mounts a select, and logs its changes as `value viewer item-press`.
fn mount<E: IntoElement>(
    cx: &mut TestAppContext,
    build: impl Fn(Select) -> E + 'static,
) -> Mounted<'_> {
    let select = SelectController::new();
    let controller = select.clone();
    let (cx, before, after, log) = mount_any(cx, move |log| {
        let (values, opens) = (log.clone(), log.clone());
        build(
            Select::new()
                .placeholder("Select a role")
                .controller(&controller)
                .on_value_change(move |value, details, _, _| {
                    let value = value.as_deref().unwrap_or("none");
                    let entry = format!("value {value} {}", details.reason.as_str());
                    values.borrow_mut().push(entry)
                })
                .on_open_change(move |open, details, _, _| {
                    let entry = format!("open {open} {}", details.reason.as_str());
                    opens.borrow_mut().push(entry)
                }),
        )
    });
    Mounted {
        cx,
        select,
        before,
        after,
        log,
    }
}

#[gpui::test]
fn select_dismissible_false_refuses_dismissals_but_allows_imperative_close(
    cx: &mut TestAppContext,
) {
    let attempts = Rc::new(RefCell::new(Vec::new()));
    let heard = attempts.clone();
    let page = mount(cx, move |select| {
        let heard = heard.clone();
        roles(
            select
                .default_open(true)
                .dismissible(false)
                .on_dismiss_attempt(move |details, _, _| heard.borrow_mut().push(details.reason)),
        )
    });
    assert!(page.select.is_open());
    page.cx.update(|window, cx| {
        for reason in [
            SelectOpenChangeReason::EscapeKey,
            SelectOpenChangeReason::OutsidePress,
            SelectOpenChangeReason::FocusOut,
        ] {
            assert!(!page.select.set_open(
                false,
                SelectChangeOptions {
                    reason: Some(reason),
                    event: None
                },
                window,
                cx,
            ));
            assert!(page.select.is_open());
        }
        assert_eq!(
            *attempts.borrow(),
            [ChangeReason::EscapeKey, ChangeReason::OutsidePress]
        );
        assert!(page.log.borrow().is_empty());
        assert!(page.select.set_open(false, Default::default(), window, cx));
        assert!(!page.select.is_open());
    });
    page.cx.run_until_parked();
    assert_eq!(*page.log.borrow(), ["open false imperative"]);
    assert_eq!(
        *attempts.borrow(),
        [ChangeReason::EscapeKey, ChangeReason::OutsidePress]
    );
}

#[gpui::test]
fn select_dismissible_defaults_to_allowing_escape(cx: &mut TestAppContext) {
    let page = mount(cx, |select| roles(select.default_open(true)));
    assert!(page.select.is_open());
    page.cx.update(|window, cx| {
        assert!(page.select.set_open(
            false,
            SelectChangeOptions {
                reason: Some(SelectOpenChangeReason::EscapeKey),
                event: None
            },
            window,
            cx,
        ));
        assert!(!page.select.is_open());
    });
}

fn trigger() -> SelectTrigger {
    SelectTrigger::new()
        .w(px(120.))
        .h(px(20.))
        .child(SelectValue::new())
}

fn item(value: &'static str, label: &'static str) -> SelectItem {
    SelectItem::new(value).h(px(20.)).child(label)
}

fn roles(select: Select) -> Select {
    select.child(trigger()).child(
        SelectContent::new()
            .child(item("viewer", "Viewer"))
            .child(item("commenter", "Commenter").disabled(true))
            .child(item("editor", "Editor"))
            .child(item("admin", "Admin")),
    )
}

impl Mounted<'_> {
    fn press(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
        self.cx.run_until_parked();
    }

    fn focus_trigger(&mut self) {
        let select = self.select.clone();
        self.cx.update(|window, cx| select.focus(window, cx));
        self.cx.run_until_parked();
    }

    fn at(&mut self, part: &'static str) -> Point<Pixels> {
        let bounds = self.cx.debug_bounds(part);
        bounds.unwrap_or_else(|| panic!("{part} shows")).center()
    }

    fn shows(&mut self, part: &'static str) -> bool {
        self.cx.debug_bounds(part).is_some()
    }

    fn click(&mut self, part: &'static str) {
        let at = self.at(part);
        self.cx.simulate_click(at, Modifiers::default());
        self.cx.run_until_parked();
    }

    fn highlighted(&self) -> Option<SharedString> {
        self.select.0.instance().unwrap().state().highlighted
    }

    fn value(&self) -> Option<SharedString> {
        self.select.get_value()
    }

    fn take_log(&self) -> Vec<String> {
        self.log.take()
    }

    /// The accessibility properties of the focused element.
    fn focused(&mut self) -> serde_json::Value {
        let tree = self.tree();
        let focus = tree["gpui_focus"].as_str().expect("something has focus");
        tree["nodes"][focus].clone()
    }

    fn tree(&mut self) -> serde_json::Value {
        self.cx.simulate_accessibility_activation();
        self.cx.run_until_parked();
        let tree = self
            .cx
            .update(|window, _| window.debug_a11y_tree_json().unwrap());
        serde_json::from_str(&tree).unwrap()
    }

    fn trigger_is_focused(&mut self) -> bool {
        self.focused()["aria"]["role"] == "ComboBox" || self.focused()["role"] == "ComboBox"
    }
}

fn nodes<'a>(
    tree: &'a serde_json::Value,
    role: &'a str,
) -> impl Iterator<Item = &'a serde_json::Value> {
    let nodes = tree["nodes"].as_object().unwrap().values();
    nodes.filter(move |node| node["aria"]["role"] == role || node["role"] == role)
}

// ---- Keyboard ----

#[gpui::test]
fn dismissal_skips_disabled_options_and_only_enter_commits(cx: &mut TestAppContext) {
    let mut page = mount(cx, |select| {
        select.default_value("Alpha").child(trigger()).child(
            SelectContent::new()
                .child(item("Alpha", "Alpha"))
                .child(item("Beta", "Beta").disabled(true))
                .child(item("Gamma", "Gamma")),
        )
    });
    for key in ["tab", "escape", "enter"] {
        page.focus_trigger();
        page.press("down down");
        assert_eq!(page.highlighted().as_deref(), Some("Gamma"));
        assert!(
            !page
                .cx
                .update(|window, cx| page.select.trigger_focused(window, cx))
        );
        page.press(key);
        assert!(!page.select.is_open());
        if key == "tab" {
            assert!(page.cx.update(|window, _| page.after.is_focused(window)));
        } else {
            assert!(page.trigger_is_focused());
        }
        let committed = key == "enter";
        assert_eq!(
            page.value().as_deref(),
            Some(if committed { "Gamma" } else { "Alpha" })
        );
        let events = page.take_log();
        assert_eq!(
            events.iter().filter(|s| s.starts_with("value ")).count(),
            usize::from(committed)
        );
    }
}

#[gpui::test]
fn keys_open_the_list_on_the_selected_item_or_an_end(cx: &mut TestAppContext) {
    let mut page = mount(cx, |select| roles(select.default_value("editor")));
    page.focus_trigger();
    for (key, highlighted) in [
        ("down", "editor"),
        ("up", "editor"),
        ("home", "viewer"),
        ("end", "admin"),
        ("enter", "editor"),
        ("space", "editor"),
    ] {
        assert!(!page.shows("select-content"));
        page.press(key);
        assert!(page.select.is_open(), "{key}");
        assert!(page.shows("select-content"), "{key}");
        assert_eq!(page.highlighted().as_deref(), Some(highlighted), "{key}");
        assert_eq!(page.take_log(), ["open true trigger-press"], "{key}");
        page.press("escape");
        assert_eq!(page.take_log(), ["open false escape-key"], "{key}");
        assert!(page.trigger_is_focused(), "{key}");
    }
    assert_eq!(page.value().as_deref(), Some("editor"));
}

#[gpui::test]
fn arrows_skip_disabled_items_and_wrap(cx: &mut TestAppContext) {
    let mut page = mount(cx, roles);
    page.focus_trigger();
    page.press("down");
    let mut seen = vec![page.highlighted().unwrap()];
    for _ in 0..3 {
        page.press("down");
        seen.push(page.highlighted().unwrap());
    }
    assert_eq!(seen, ["viewer", "editor", "admin", "viewer"]);
    page.press("up");
    assert_eq!(page.highlighted().as_deref(), Some("admin"));
    page.press("pageup");
    assert_eq!(page.highlighted().as_deref(), Some("viewer"));
    page.press("pagedown");
    assert_eq!(page.highlighted().as_deref(), Some("admin"));
}

#[gpui::test]
fn arrows_stop_at_the_ends_without_wrap(cx: &mut TestAppContext) {
    let mut page = mount(cx, |select| roles(select.r#loop(false)));
    page.focus_trigger();
    page.press("end down");
    page.press("down");
    assert_eq!(page.highlighted().as_deref(), Some("admin"));
    page.press("home up");
    assert_eq!(page.highlighted().as_deref(), Some("viewer"));
}

#[gpui::test]
fn enter_chooses_closes_and_returns_focus(cx: &mut TestAppContext) {
    let mut page = mount(cx, roles);
    page.focus_trigger();
    page.press("down down");
    assert_eq!(page.value(), None, "moving the highlight selects nothing");
    page.take_log();
    page.press("enter");
    assert_eq!(page.value().as_deref(), Some("editor"));
    assert_eq!(
        page.take_log(),
        ["value editor item-press", "open false item-press"]
    );
    assert!(page.trigger_is_focused());
    assert_eq!(page.focused()["aria"]["value"], "Editor");
    // The list closes the same way when the item was already selected.
    page.press("enter enter");
    assert_eq!(
        page.take_log(),
        ["open true trigger-press", "open false item-press"]
    );
}

#[gpui::test]
fn escape_closes_without_choosing_and_returns_focus(cx: &mut TestAppContext) {
    let mut page = mount(cx, |select| roles(select.default_value("viewer")));
    page.focus_trigger();
    page.press("down down escape");
    assert_eq!(page.value().as_deref(), Some("viewer"));
    assert_eq!(page.highlighted(), None);
    assert!(page.trigger_is_focused());
    assert!(!page.shows("select-content"));
}

#[gpui::test]
fn tab_closes_the_list_and_moves_on_from_the_trigger(cx: &mut TestAppContext) {
    let mut page = mount(cx, roles);
    page.focus_trigger();
    page.press("down tab");
    assert_eq!(
        page.take_log(),
        ["open true trigger-press", "open false focus-out"]
    );
    let after = page.after.clone();
    assert!(page.cx.update(|window, _| after.is_focused(window)));
    page.focus_trigger();
    page.press("down shift-tab");
    let before = page.before.clone();
    assert!(page.cx.update(|window, _| before.is_focused(window)));
    assert_eq!(page.value(), None);
}

#[gpui::test]
fn typeahead_collapses_nested_item_text_but_preserves_explicit_labels(cx: &mut TestAppContext) {
    for (explicit, expected) in [(true, "folder"), (false, "file")] {
        let mut page = mount(cx, move |select| {
            let file = SelectItem::new("file").child(SelectItemText::new().child("Open    file"));
            select.child(trigger()).child(
                SelectContent::new()
                    .child(item("start", "Start"))
                    .child(if explicit {
                        file.label("Open    file")
                    } else {
                        file
                    })
                    .child(item("folder", "Open folder")),
            )
        });
        page.focus_trigger();
        page.press("down o p e n space f");
        assert_eq!(page.highlighted().as_deref(), Some(expected));
    }
}

#[gpui::test]
fn typing_moves_the_highlight_and_space_continues_a_search(cx: &mut TestAppContext) {
    let mut page = mount(cx, |select| {
        select.child(trigger()).child(
            SelectContent::new()
                .child(item("ada", "Ada"))
                .child(item("york", "New York"))
                .child(item("orleans", "New Orleans"))
                .child(item("emilie", "Émilie")),
        )
    });
    page.focus_trigger();
    page.press("down n");
    assert_eq!(page.highlighted().as_deref(), Some("york"));
    page.press("e w space o");
    assert_eq!(page.highlighted().as_deref(), Some("orleans"));
    assert!(page.select.is_open(), "the space continued the search");
    page.cx.executor().advance_clock(Duration::from_secs(2));
    page.press("e");
    assert_eq!(page.highlighted().as_deref(), Some("emilie"));
    page.cx.executor().advance_clock(Duration::from_secs(2));
    page.press("space");
    assert_eq!(page.value().as_deref(), Some("emilie"));
}

#[gpui::test]
fn typing_on_the_closed_trigger_selects(cx: &mut TestAppContext) {
    let mut page = mount(cx, roles);
    page.focus_trigger();
    page.press("a");
    assert_eq!(page.value().as_deref(), Some("admin"));
    assert_eq!(page.take_log(), ["value admin list-navigation"]);
    page.cx.executor().advance_clock(Duration::from_secs(2));
    page.press("c");
    assert_eq!(page.value().as_deref(), Some("admin"), "it is disabled");
    assert!(!page.select.is_open());
}

#[gpui::test]
fn typing_on_the_trigger_reads_data_items(cx: &mut TestAppContext) {
    let mut page = mount(cx, |select| {
        select
            .items([
                ListItem::new("fr", "France"),
                ListItem::new("de", "Germany"),
            ])
            .child(trigger())
            .child(SelectContent::new())
    });
    page.focus_trigger();
    page.press("g");
    assert_eq!(page.value().as_deref(), Some("de"));
    page.press("down");
    assert!(page.shows("select-item-fr") && page.shows("select-item-de"));
}

#[gpui::test]
fn alt_up_chooses_and_a_held_enter_does_not(cx: &mut TestAppContext) {
    let mut page = mount(cx, roles);
    page.focus_trigger();
    page.press("down down alt-up");
    assert_eq!(page.value().as_deref(), Some("editor"));
    assert!(!page.select.is_open());
    page.press("down");
    page.cx.simulate_event(gpui::KeyDownEvent {
        keystroke: gpui::Keystroke::parse("enter").unwrap(),
        is_held: true,
        prefer_character_input: false,
    });
    assert!(page.select.is_open());
}

// ---- Pointer ----

#[gpui::test]
fn the_mouse_opens_on_press_and_chooses_on_click(cx: &mut TestAppContext) {
    let mut page = mount(cx, roles);
    let trigger = page.at("select-trigger");
    page.cx
        .simulate_mouse_down(trigger, MouseButton::Left, Modifiers::default());
    page.cx.run_until_parked();
    assert!(page.shows("select-content"), "opens before the release");
    page.cx
        .simulate_mouse_up(trigger, MouseButton::Left, Modifiers::default());
    page.cx.run_until_parked();
    assert!(page.select.is_open());

    page.click("select-item-commenter");
    assert!(page.select.is_open(), "a disabled item does nothing");
    page.click("select-item-admin");
    assert_eq!(page.value().as_deref(), Some("admin"));
    assert_eq!(
        page.take_log(),
        [
            "open true trigger-press",
            "value admin item-press",
            "open false item-press"
        ]
    );
    assert!(page.trigger_is_focused());

    page.click("select-trigger");
    page.click("select-trigger");
    assert_eq!(
        page.take_log(),
        ["open true trigger-press", "open false trigger-press"]
    );
}

#[gpui::test]
fn delayed_stationary_select_release_leaves_covering_option_unselected(cx: &mut TestAppContext) {
    for (shift_trigger, dx, delay, selected) in [
        (false, 0., 300, false),
        (true, 0., 300, false),
        (true, 4., 300, false),
        (true, 5., 0, true),
    ] {
        let shift = Rc::new(std::cell::Cell::new(px(0.)));
        let offset = shift.clone();
        let page = mount(cx, move |select| {
            select.child(trigger().ml(offset.get())).child(
                SelectContent::new()
                    .anchor(point(px(0.), px(10.)))
                    .align(crate::platform::Align::Start)
                    .side_offset(px(0.))
                    .collision_padding(px(0.))
                    .w(px(120.))
                    .child(item("viewer", "Viewer")),
            )
        });
        let at = page.cx.debug_bounds("select-trigger").unwrap().center();
        page.cx
            .simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
        if shift_trigger {
            shift.set(px(180.));
            page.cx.update(|window, _| window.refresh());
        }
        crate::testing::settle(page.cx);
        let release = at + point(px(dx), px(0.));
        assert!(
            page.cx
                .debug_bounds("select-item-viewer")
                .unwrap()
                .contains(&release)
        );
        assert_eq!(
            page.cx
                .debug_bounds("select-trigger")
                .unwrap()
                .contains(&release),
            !shift_trigger
        );
        page.cx
            .executor()
            .advance_clock(Duration::from_millis(delay));
        page.cx
            .simulate_mouse_up(release, MouseButton::Left, Modifiers::default());
        crate::testing::settle(page.cx);
        assert_eq!(page.value().as_deref(), selected.then_some("viewer"));
        assert_eq!(page.select.is_open(), !selected);
    }
}

#[gpui::test]
fn dragging_from_the_trigger_chooses_on_release(cx: &mut TestAppContext) {
    let mut page = mount(cx, roles);
    let trigger = page.at("select-trigger");
    page.cx
        .simulate_mouse_down(trigger, MouseButton::Left, Modifiers::default());
    page.cx.run_until_parked();
    let editor = page.at("select-item-editor");
    page.cx
        .simulate_mouse_move(editor, MouseButton::Left, Modifiers::default());
    page.cx.run_until_parked();
    assert_eq!(page.highlighted().as_deref(), Some("editor"));
    page.cx
        .simulate_mouse_up(editor, MouseButton::Left, Modifiers::default());
    page.cx.run_until_parked();
    assert_eq!(page.value().as_deref(), Some("editor"));
    assert!(!page.select.is_open());
}

#[gpui::test]
fn the_pointer_highlights_enabled_items(cx: &mut TestAppContext) {
    let mut page = mount(cx, roles);
    page.click("select-trigger");
    for (part, highlighted) in [
        ("select-item-editor", "editor"),
        ("select-item-commenter", "editor"),
        ("select-item-admin", "admin"),
    ] {
        let at = page.at(part);
        page.cx.simulate_mouse_move(at, None, Modifiers::default());
        page.cx.run_until_parked();
        assert_eq!(page.highlighted().as_deref(), Some(highlighted));
    }
}

fn beside_a_button(select: Select, log: &Log) -> impl IntoElement + use<> {
    let log = log.clone();
    div().child(roles(select)).child(
        div()
            .id("button")
            .debug_selector(|| "button".into())
            .mt(px(200.))
            .size(px(20.))
            .on_click(move |_, _, _| log.borrow_mut().push("button".into())),
    )
}

#[gpui::test]
fn an_outside_press_only_closes_the_list(cx: &mut TestAppContext) {
    let presses = Log::default();
    let heard = presses.clone();
    let mut page = mount(cx, move |select| beside_a_button(select, &heard));
    page.click("select-trigger");
    page.click("button");
    assert_eq!(
        page.take_log(),
        ["open true trigger-press", "open false outside-press"]
    );
    assert!(presses.borrow().is_empty());
    assert!(page.trigger_is_focused());
    page.click("button");
    assert_eq!(presses.take(), ["button"]);
}

#[gpui::test]
fn without_modal_an_outside_press_reaches_what_it_hits(cx: &mut TestAppContext) {
    let presses = Log::default();
    let heard = presses.clone();
    let mut page = mount(cx, move |select| {
        beside_a_button(select.modal(SelectModal::Off), &heard)
    });
    page.click("select-trigger");
    page.click("button");
    assert!(!page.select.is_open());
    assert_eq!(presses.take(), ["button"]);
}

#[gpui::test]
fn focus_moving_away_closes_the_list(cx: &mut TestAppContext) {
    let mut page = mount(cx, roles);
    page.click("select-trigger");
    let after = page.after.clone();
    page.cx.update(|window, cx| after.focus(window, cx));
    page.cx.run_until_parked();
    assert!(!page.select.is_open());
    assert_eq!(page.take_log()[1], "open false focus-out");
    assert!(page.cx.update(|window, _| page.after.is_focused(window)));
}

// ---- Options ----

#[gpui::test]
fn a_handler_can_cancel_and_changes_carry_their_event(cx: &mut TestAppContext) {
    let select = SelectController::new();
    let controller = select.clone();
    let (cx, _, _, log) = mount_any(cx, move |log| {
        let log = log.clone();
        roles(
            Select::new()
                .controller(&controller)
                .on_value_change(move |_, details, _, _| {
                    let entry = format!("{} {:?}", details.reason.as_str(), details.source);
                    log.borrow_mut().push(entry);
                    details.cancel();
                }),
        )
    });
    cx.update(|window, cx| select.focus(window, cx));
    cx.simulate_keystrokes("down enter");
    assert_eq!(select.get_value(), None);
    assert!(!select.is_open(), "it closes even when the value stays");
    cx.update(|window, cx| select.set_value(Some("admin".into()), Default::default(), window, cx));
    assert_eq!(select.get_value(), None);
    assert_eq!(
        log.take(),
        ["item-press Keyboard", "imperative Programmatic"]
    );
}

#[gpui::test]
fn a_controlled_value_changes_only_with_its_owner(cx: &mut TestAppContext) {
    let owner = Rc::new(RefCell::new(Some(SharedString::from("viewer"))));
    let read = owner.clone();
    let mut page = mount(cx, move |select| roles(select.value(read.borrow().clone())));
    page.focus_trigger();
    page.press("down end enter");
    assert_eq!(page.value().as_deref(), Some("viewer"));
    assert!(page.take_log().contains(&"value admin item-press".into()));
    owner.replace(Some("admin".into()));
    page.cx.update(|window, _| window.refresh());
    page.cx.run_until_parked();
    assert_eq!(page.value().as_deref(), Some("admin"));
    assert_eq!(page.focused()["aria"]["value"], "Admin");
    owner.replace(None);
    page.cx.update(|window, _| window.refresh());
    page.cx.run_until_parked();
    assert_eq!(page.value(), None);
}

#[gpui::test]
fn a_controlled_list_opens_and_closes_with_its_owner(cx: &mut TestAppContext) {
    let owner = Rc::new(std::cell::Cell::new(false));
    let read = owner.clone();
    let mut page = mount(cx, move |select| roles(select.open(read.get())));
    page.click("select-trigger");
    assert_eq!(page.take_log(), ["open true trigger-press"]);
    assert!(!page.shows("select-content"));
    owner.set(true);
    page.cx.update(|window, _| window.refresh());
    page.cx.run_until_parked();
    assert!(page.shows("select-content"));
    assert_eq!(page.highlighted().as_deref(), Some("viewer"));
    page.press("escape");
    assert!(page.shows("select-content"), "the owner kept it open");
    owner.set(false);
    page.cx.update(|window, _| window.refresh());
    page.cx.run_until_parked();
    assert!(!page.shows("select-content"));
    assert!(page.trigger_is_focused());
}

#[gpui::test]
fn select_owner_close_unmounts_content_and_completes_once(cx: &mut TestAppContext) {
    let owner = Rc::new(std::cell::Cell::new(false));
    let completed = Rc::new(RefCell::new(Vec::new()));
    let (read, heard) = (owner.clone(), completed.clone());
    let mut page = mount(cx, move |select| {
        let heard = heard.clone();
        roles(
            select
                .open(read.get())
                .on_open_change_complete(move |open, _, _| {
                    heard.borrow_mut().push(open);
                }),
        )
    });
    assert!(!page.select.is_open());
    assert!(!page.shows("select-content"));

    for open in [true, false, false] {
        owner.set(open);
        page.cx.update(|window, _| window.refresh());
        crate::testing::settle(page.cx);
        assert_eq!(page.select.is_open(), open);
        assert_eq!(page.shows("select-content"), open);
    }
    assert_eq!(*completed.borrow(), [true, false]);
    assert!(page.take_log().is_empty());
}

#[gpui::test]
fn a_list_can_start_open(cx: &mut TestAppContext) {
    let mut page = mount(cx, |select| {
        roles(select.default_open(true).default_value("admin"))
    });
    assert!(page.shows("select-content"));
    assert_eq!(page.highlighted().as_deref(), Some("admin"));
    page.press("escape");
    assert!(!page.shows("select-content"));
}

#[gpui::test]
fn disabled_and_read_only_selects_keep_their_value(cx: &mut TestAppContext) {
    for disabled in [true, false] {
        let mut page = mount(cx, move |select| {
            let select = select
                .default_value("viewer")
                .disabled(disabled)
                .read_only(!disabled);
            div().child(roles(select))
        });
        page.click("select-trigger");
        assert_eq!(page.select.is_open(), !disabled, "read-only still opens");
        if !disabled {
            page.click("select-item-admin");
        }
        let select = page.select.clone();
        page.cx
            .update(|window, cx| select.clear(Default::default(), window, cx));
        assert_eq!(page.value().as_deref(), Some("viewer"));
    }
}

#[gpui::test]
fn public_select_restore_respects_owner_and_form_guards(cx: &mut TestAppContext) {
    for guard in ["disabled", "read-only", "form"] {
        let single = SelectController::<SharedString>::new();
        let multiple = SelectController::<SharedString, Multiple>::new();
        let one = single.clone();
        let many = multiple.clone();
        let (cx, ..) = mount_any(cx, move |_| {
            let select = || {
                Select::new()
                    .disabled(guard == "disabled")
                    .read_only(guard == "read-only")
            };
            div()
                .child(
                    Field::new()
                        .disabled(guard == "form")
                        .child(select().controller(&one).child(trigger())),
                )
                .child(
                    Field::new()
                        .disabled(guard == "form")
                        .child(select().multiple().controller(&many).child(trigger())),
                )
        });
        cx.update(|window, cx| {
            let options = SelectChangeOptions {
                reason: Some(SelectValueChangeReason::Restore),
                ..Default::default()
            };
            assert!(
                !single.set_value(Some("b".into()), options.clone(), window, cx),
                "{guard}"
            );
            assert!(
                !multiple.set_value(vec!["b".into()], options, window, cx),
                "{guard}"
            );
            assert_eq!(single.get_value(), None);
            assert!(multiple.get_value().is_empty());
            let reset = SelectChangeOptions {
                reason: Some(SelectValueChangeReason::Reset),
                event: None,
            };
            assert!(single.set_value(Some("b".into()), reset.clone(), window, cx));
            assert!(multiple.set_value(vec!["b".into()], reset.clone(), window, cx));
            assert_eq!(single.get_value().as_deref(), Some("b"));
            assert_eq!(multiple.get_value(), ["b"]);
            assert!(single.clear(reset.clone(), window, cx));
            assert!(multiple.clear(reset, window, cx));
            assert_eq!(single.get_value(), None);
            assert!(multiple.get_value().is_empty());
        });
    }
}

#[gpui::test]
fn multiple_toggles_items_and_stays_open(cx: &mut TestAppContext) {
    let select = SelectController::<SharedString, Multiple>::new();
    let controller = select.clone();
    let select_all = Rc::new(std::cell::Cell::new(None));
    let select_all_probe = select_all.clone();
    let (cx, ..) = mount_any(cx, move |_| {
        let select_all_probe = select_all_probe.clone();
        Select::new()
            .multiple()
            .default_value(["viewer"])
            .controller(&controller)
            .child(trigger())
            .child(
                SelectContent::new()
                    .child(SelectSelectAll::new().render(move |props, state, _, _| {
                        select_all_probe.set(Some((state.checked, state.indeterminate)));
                        props.apply(div().h(px(20.)).child("All"))
                    }))
                    .child(item("viewer", "Viewer"))
                    .child(item("commenter", "Commenter").disabled(true))
                    .child(item("editor", "Editor")),
            )
    });
    cx.update(|window, cx| select.focus(window, cx));
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    assert_eq!(select_all.get(), Some((false, true)));
    cx.simulate_keystrokes("down enter");
    assert_eq!(select.get_value(), ["viewer", "editor"]);
    cx.simulate_keystrokes("up space");
    assert_eq!(select.get_value(), ["editor"]);
    assert!(select.is_open());
    assert_eq!(select_all.get(), Some((false, true)));
    cx.simulate_keystrokes("up enter");
    assert_eq!(select.get_value(), ["editor", "viewer"]);
    cx.run_until_parked();
    assert_eq!(select_all.get(), Some((true, false)));
    cx.simulate_keystrokes("enter");
    assert!(select.get_value().is_empty());
}

#[gpui::test]
fn clear_selects_nothing_and_focuses_the_trigger(cx: &mut TestAppContext) {
    let mut page = mount(cx, |select| {
        let clear = SelectClear::new().absolute().top(px(5.)).right(px(5.));
        roles(select.default_value("viewer"))
            .w(px(120.))
            .relative()
            .child(clear.size(px(10.)))
    });
    page.click("select-clear");
    assert_eq!(page.take_log(), ["value none clear-press"]);
    assert!(!page.select.is_open(), "the trigger under it heard nothing");
    assert!(!page.shows("select-clear"));
    assert!(page.trigger_is_focused());
}

#[gpui::test]
fn reset_returns_to_the_default_value(cx: &mut TestAppContext) {
    let mut page = mount(cx, |select| roles(select.default_value("viewer")));
    page.focus_trigger();
    page.press("down end enter");
    page.take_log();
    let select = page.select.clone();
    page.cx.update(|window, cx| select.reset(window, cx));
    assert_eq!(page.value().as_deref(), Some("viewer"));
    assert_eq!(page.take_log(), ["value viewer reset"]);
}

#[gpui::test]
async fn open_resolves_with_why_the_list_closed(cx: &mut TestAppContext) {
    let mut page = mount(cx, roles);
    let select = page.select.clone();
    let closed = page
        .cx
        .update(|window, cx| select.open(Default::default(), window, cx));
    assert!(!crate::kernel::is_promise(&closed));
    page.cx.run_until_parked();
    assert!(page.shows("select-content"));
    let from_action = page
        .cx
        .update(|window, cx| select.open(Default::default(), window, cx));
    assert!(matches!(
        crate::kernel::ActionResult::into_pending(from_action),
        Ok(None)
    ));
    assert!(page.select.is_open());
    page.press("escape");
    assert_eq!(
        closed.await,
        (ChangeReason::EscapeKey, ChangeSource::Keyboard)
    );
}

#[gpui::test]
fn values_can_be_any_type(cx: &mut TestAppContext) {
    #[derive(Clone, Debug, PartialEq)]
    struct Person {
        id: u32,
        name: &'static str,
    }
    impl crate::kernel::ItemKey for Person {
        fn item_key(&self) -> SharedString {
            panic!("the callback replaces the default key")
        }
    }
    let people = [
        Person { id: 1, name: "Ada" },
        Person {
            id: 2,
            name: "Grace",
        },
    ];
    let select = SelectController::<Person>::new();
    let controller = select.clone();
    let listed = people.clone();
    let (cx, ..) = mount_any(cx, move |_| {
        Select::of::<Person>()
            .name("assignee")
            .item_to_value(|member| format!("{}-{}", member.id, member.name).into())
            .item_to_label(|member| format!("Member {}", member.name).into())
            .is_item_equal_to_value(|item, value| item.id == value.id)
            .default_value(Person {
                id: 1,
                name: "Ada Lovelace",
            })
            .controller(&controller)
            .child(trigger())
            .child(
                SelectContent::new().children(
                    listed
                        .iter()
                        .map(|person| SelectItem::new(person.clone()).child(person.name)),
                ),
            )
    });
    let instance = select.0.instance().unwrap();
    assert_eq!(instance.labels(), ["Member Ada Lovelace"]);
    assert!(instance.selected(&instance.value(), &people[0].clone().into()));
    assert_eq!(instance.to_key(&instance.value()[0]), "1-Ada Lovelace");
    cx.update(|window, cx| select.focus(window, cx));
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    assert_eq!(instance.state().highlighted.as_deref(), Some("1-Ada"));
    cx.simulate_keystrokes("down enter");
    assert_eq!(select.get_value().as_ref(), Some(&people[1]));
    assert_eq!(instance.labels(), ["Member Grace"]);
    let mut data = crate::form::FormData::default();
    crate::foundation::forms::Control::entries(instance.as_ref(), &mut data);
    assert_eq!(
        data.get("assignee")
            .and_then(crate::forms::FormValue::as_text)
            .unwrap()
            .as_str(),
        "2-Grace"
    );
}

// ---- Composition ----

/// The app's own component, which knows nothing about the select around it.
#[derive(IntoElement)]
struct Mine;
impl RenderOnce for Mine {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div().child(div().child(trigger()))
    }
}

#[gpui::test]
fn parts_work_in_any_order_with_other_elements_between(cx: &mut TestAppContext) {
    let mut page = mount(cx, |select| {
        select
            .child(
                SelectContent::new()
                    .child(div().h(px(5.)).child("Pick one"))
                    .child(
                        div().child(div().child(item("editor", "Editor"))).child(
                            SelectGroup::new()
                                .child(item("viewer", "Viewer"))
                                .child(SelectGroupLabel::new().child("Readers")),
                        ),
                    ),
            )
            .child(div().h(px(30.)).child("Unrelated"))
            .child(div().child(Mine))
    });
    page.focus_trigger();
    page.press("down");
    let (trigger, content) = (
        page.cx.debug_bounds("select-trigger").unwrap(),
        page.cx.debug_bounds("select-content").unwrap(),
    );
    assert!(content.top() >= trigger.bottom(), "it opens by its trigger");
    assert_eq!(page.highlighted().as_deref(), Some("editor"));
    page.press("down");
    assert_eq!(page.highlighted().as_deref(), Some("viewer"));
    let tree = page.tree();
    assert!(nodes(&tree, "Group").any(|group| group["aria"]["label"] == "Readers"));
    page.press("enter");
    assert_eq!(page.value().as_deref(), Some("viewer"));
    assert_eq!(page.focused()["aria"]["value"], "Viewer");
}

#[gpui::test]
fn open_select_group_names_follow_their_mounted_headings(cx: &mut TestAppContext) {
    #[derive(Clone, Copy)]
    enum Heading {
        Original,
        Removed,
        Empty,
        Replaced,
        External,
        StateBuilt(&'static str),
    }

    fn includes_option(tree: &serde_json::Value, node: &serde_json::Value, option: &str) -> bool {
        if node["aria"]["role"] == "ListBoxOption" && node["aria"]["label"] == option {
            return true;
        }
        node["children"].as_array().is_some_and(|children| {
            children
                .iter()
                .filter_map(serde_json::Value::as_str)
                .any(|id| includes_option(tree, &tree["nodes"][id], option))
        })
    }

    fn group_name<'a>(tree: &'a serde_json::Value, option: &str) -> Option<&'a str> {
        let mut groups = nodes(tree, "Group").filter(|group| includes_option(tree, group, option));
        let group = groups
            .next()
            .expect("the option has an accessibility group");
        assert!(
            groups.next().is_none(),
            "{option} must have exactly one group"
        );
        group["aria"]["label"]
            .as_str()
            .filter(|label| !label.is_empty())
    }

    let heading = Rc::new(std::cell::Cell::new(Heading::Removed));
    let rendered_heading = heading.clone();
    let mut page = mount(cx, move |select| {
        let label = match rendered_heading.get() {
            Heading::Original => Some(
                SelectGroupLabel::new()
                    .id("readers-heading")
                    .child("Readers"),
            ),
            Heading::Removed | Heading::External => None,
            Heading::Empty => Some(SelectGroupLabel::new().id("replacement-heading")),
            Heading::Replaced => Some(
                SelectGroupLabel::new()
                    .id("replacement-heading")
                    .child("Reviewers"),
            ),
            Heading::StateBuilt(text) => Some(
                SelectGroupLabel::new()
                    .id("replacement-heading")
                    .with_state(move |part, _| part.child(text)),
            ),
        };
        select.id("label-lifetime-select").child(trigger()).child(
            SelectContent::new()
                .children(
                    matches!(rendered_heading.get(), Heading::External).then(|| {
                        SelectGroupLabel::new()
                            .group("readers-group")
                            .child("External heading")
                    }),
                )
                .child(
                    SelectGroup::new()
                        .id("readers-group")
                        .children(label)
                        .child(item("reader", "Viewer")),
                )
                .child(
                    SelectGroup::new()
                        .id("writers-group")
                        .child(SelectGroupLabel::new().child("Writers"))
                        .child(item("writer", "Editor")),
                )
                .child(
                    SelectGroup::new()
                        .id("unnamed-group")
                        .child(item("guest", "Guest")),
                ),
        )
    });

    page.focus_trigger();
    page.press("down");
    assert!(page.select.is_open());
    let tree = page.tree();
    assert_eq!(group_name(&tree, "Viewer"), None);
    assert_eq!(group_name(&tree, "Editor"), Some("Writers"));

    for (mode, expected) in [
        (Heading::Original, Some("Readers")),
        (Heading::Removed, None),
        (Heading::External, Some("External heading")),
        (Heading::Replaced, Some("Reviewers")),
        (Heading::Empty, None),
        (Heading::StateBuilt("Auditors"), Some("Auditors")),
        (Heading::StateBuilt("Approvers"), Some("Approvers")),
    ] {
        heading.set(mode);
        page.cx.update(|window, _| window.refresh());
        page.cx.run_until_parked();
        assert!(page.select.is_open());
        let tree = page.tree();
        assert_eq!(group_name(&tree, "Viewer"), expected);
        assert_eq!(group_name(&tree, "Editor"), Some("Writers"));
        assert_eq!(group_name(&tree, "Guest"), None);
    }
}

#[gpui::test]
fn each_select_has_its_own_parts(cx: &mut TestAppContext) {
    let selects = [0, 1].map(|_| SelectController::new());
    let controllers = selects.clone();
    let (cx, ..) = mount_any(cx, move |_| {
        div().children(controllers.iter().enumerate().map(|(index, controller)| {
            roles(Select::new().id(("role", index)).controller(controller))
        }))
    });
    cx.update(|window, cx| selects[1].focus(window, cx));
    cx.simulate_keystrokes("down enter");
    assert_eq!(selects[0].get_value(), None);
    assert_eq!(selects[1].get_value().as_deref(), Some("viewer"));
}

#[gpui::test]
fn a_part_renders_as_the_apps_own_element(cx: &mut TestAppContext) {
    let mut page =
        mount(cx, |select| {
            select
                .child(SelectTrigger::new().child(SelectValue::new()).render(
                    |props, state, _, _| {
                        let name = if state.open { "mine-open" } else { "mine" };
                        props
                            .apply(div().size(px(200.)))
                            .child(div().size(px(5.)).debug_selector(move || name.into()))
                    },
                ))
                .child(SelectContent::new().child(item("viewer", "Viewer")))
        });
    page.click("mine");
    assert!(page.shows("mine-open"));
    page.press("enter");
    assert_eq!(page.value().as_deref(), Some("viewer"));
    assert!(page.shows("mine"));
}

#[gpui::test]
fn parts_restyle_by_their_state(cx: &mut TestAppContext) {
    let mut page = mount(cx, |select| {
        select
            .default_value("viewer")
            .child(trigger())
            .child(
                SelectContent::new().children(["viewer", "editor"].map(|value| {
                    item(value, value)
                        .with_state(|item, state| {
                            item.when(state.highlighted, |item| item.h(px(33.)))
                        })
                        .child(
                            SelectItemIndicator::new().child(
                                div()
                                    .debug_selector(move || format!("check-{value}"))
                                    .size(px(2.)),
                            ),
                        )
                })),
            )
    });
    page.focus_trigger();
    page.press("down");
    let height = |page: &mut Mounted, part| page.cx.debug_bounds(part).unwrap().size.height;
    assert_eq!(height(&mut page, "select-item-viewer"), px(33.));
    assert_eq!(height(&mut page, "select-item-editor"), px(20.));
    assert!(page.shows("check-viewer") && !page.shows("check-editor"));
    page.press("down");
    assert_eq!(height(&mut page, "select-item-viewer"), px(20.));
    assert_eq!(height(&mut page, "select-item-editor"), px(33.));
}

#[gpui::test]
fn the_list_sees_its_anchors_size_and_scrolls_to_the_highlight(cx: &mut TestAppContext) {
    let mut page = mount(cx, |select| {
        select.child(trigger()).child(
            SelectContent::new()
                .with_state(|content, state| {
                    content
                        .w(state.geometry.anchor.width)
                        .max_h(px(60.))
                        .overflow_y_scroll()
                })
                .children((0..20).map(|index| {
                    SelectItem::new(index.to_string())
                        .flex_none()
                        .h(px(20.))
                        .child(index.to_string())
                })),
        )
    });
    page.focus_trigger();
    page.press("end");
    let content = page.cx.debug_bounds("select-content").unwrap();
    assert_eq!(
        (content.size.width, content.size.height),
        (px(120.), px(60.))
    );
    let last = page.cx.debug_bounds("select-item-19").unwrap();
    assert!(last.top() >= content.top() && last.bottom() <= content.bottom());
}

// ---- Names and accessibility ----

#[gpui::test]
fn a_fields_label_names_the_select_and_focuses_it(cx: &mut TestAppContext) {
    let mut page = mount(cx, |select| {
        Field::new()
            .child(FieldLabel::new().child("Role"))
            .child(roles(select))
    });
    assert_eq!(page.take_log(), Vec::<String>::new());
    page.click("field-label");
    assert!(page.trigger_is_focused());
    assert!(!page.select.is_open());
    let trigger = page.focused();
    assert_eq!(trigger["aria"]["label"], "Role");
    assert_eq!(trigger["aria"]["placeholder"], "Select a role");
    assert_eq!(trigger["aria"]["expanded"], false);
    page.press("down down");
    let tree = page.tree();
    let list = nodes(&tree, "ListBox").next().expect("the list is there");
    assert_eq!(list["aria"]["label"], "Role");
    let options: Vec<_> = nodes(&tree, "ListBoxOption").collect();
    assert_eq!(options.len(), 4);
    let focused = page.focused();
    assert_eq!(focused["aria"]["label"], "Editor");
    assert_eq!(focused["aria"]["selected"], false);
    assert_eq!(focused["aria"]["position_in_set"], 3);
    assert_eq!(focused["aria"]["size_of_set"], 4);
}

#[gpui::test]
fn a_field_disables_its_select(cx: &mut TestAppContext) {
    let mut page = mount(cx, |select| {
        Field::new()
            .disabled(true)
            .child(FieldLabel::new().child("Role"))
            .child(roles(select))
    });
    page.click("select-trigger");
    assert!(!page.select.is_open());
    let tree = page.tree();
    let trigger = nodes(&tree, "ComboBox").next().unwrap();
    assert_eq!(trigger["aria"]["description"], "Unavailable");
}

#[gpui::test]
fn a_selects_own_label_names_it(cx: &mut TestAppContext) {
    let mut page = mount(cx, |select| {
        roles(select.child(SelectLabel::new().child("Role")))
    });
    page.click("select-label");
    assert!(page.trigger_is_focused());
    assert_eq!(page.focused()["aria"]["label"], "Role");
    page.press("down");
    let tree = page.tree();
    assert_eq!(
        nodes(&tree, "ListBox").next().unwrap()["aria"]["label"],
        "Role"
    );
}

#[gpui::test]
fn an_explicit_trigger_label_names_the_list_even_with_search(cx: &mut TestAppContext) {
    for search in [false, true] {
        let mut page = mount(cx, move |select| {
            let mut content = SelectContent::new();
            if search {
                content = content.child(SelectInput::new("Search roles").h(px(20.)));
            }
            select
                .child(trigger().aria_label("Role"))
                .child(content.child(SelectList::new().child(item("editor", "Editor"))))
        });
        page.focus_trigger();
        assert_eq!(page.focused()["aria"]["label"], "Role");
        page.press("down");
        let tree = page.tree();
        assert_eq!(
            nodes(&tree, "ListBox").next().unwrap()["aria"]["label"],
            "Role"
        );
    }
}

#[gpui::test]
fn the_closed_trigger_learns_labels_from_its_items(cx: &mut TestAppContext) {
    let mut page = mount(cx, |select| roles(select.default_value("editor")));
    page.focus_trigger();
    assert_eq!(page.focused()["aria"]["value"], "Editor");
    assert!(!page.shows("select-item-editor"), "the items stay hidden");
}

// ---- Focus ----

#[gpui::test]
fn virtual_focus_keeps_focus_on_the_trigger(cx: &mut TestAppContext) {
    let mut page = mount(cx, |select| roles(select.virtual_focus(true)));
    page.focus_trigger();
    page.press("down down");
    assert_eq!(page.highlighted().as_deref(), Some("editor"));
    assert!(page.trigger_is_focused());
    let trigger_layer = |window: &mut Window, cx: &mut App| {
        let trigger = window.focused(cx).unwrap();
        matches!(
            crate::platform::opener_layer(&trigger, window, cx),
            Some(crate::platform::OpenerLayer::Other)
        )
    };
    assert!(page.cx.update(trigger_layer));
    page.press("escape");
    assert!(!page.cx.update(trigger_layer));
    assert_eq!(page.value(), None);
    page.press("down end enter");
    assert_eq!(page.value().as_deref(), Some("admin"));
    assert!(page.trigger_is_focused());
    page.press("down tab");
    let after = page.after.clone();
    assert!(page.cx.update(|window, _| after.is_focused(window)));
    assert!(!page.select.is_open());
}

#[gpui::test]
fn initial_and_final_focus_go_where_they_are_told(cx: &mut TestAppContext) {
    let target = cx.update(|cx| cx.focus_handle());
    let handle = target.clone();
    let mut page = mount(cx, move |select| {
        div().child(div().size(px(5.)).track_focus(&handle)).child(
            select.child(trigger()).child(
                SelectContent::new()
                    .initial_focus(SelectInitialFocus::None)
                    .final_focus(SelectFinalFocus::Handle(handle.clone()))
                    .child(item("viewer", "Viewer")),
            ),
        )
    });
    page.click("select-trigger");
    assert!(page.select.is_open());
    assert!(page.trigger_is_focused());
    page.click("select-item-viewer");
    assert!(page.cx.update(|window, _| target.is_focused(window)));
}

// ---- Long lists ----

#[gpui::test]
fn reaching_the_end_asks_for_each_page_once(cx: &mut TestAppContext) {
    let pages = Rc::new(std::cell::Cell::new(1usize));
    let shown = pages.clone();
    let loads = Rc::new(std::cell::Cell::new(0));
    let asked = loads.clone();
    let mut page = mount(cx, move |select| {
        let asked = asked.clone();
        select
            .on_load_more(move |_, _| asked.set(asked.get() + 1))
            .child(trigger())
            .child(
                SelectContent::new().children(
                    (0..shown.get() * 3)
                        .map(|index| SelectItem::new(index.to_string()).child(index.to_string())),
                ),
            )
    });
    page.focus_trigger();
    page.press("down end");
    page.press("home end");
    assert_eq!(loads.get(), 1);
    pages.set(2);
    page.cx.update(|window, _| window.refresh());
    page.cx.run_until_parked();
    page.press("end");
    assert_eq!(loads.get(), 2);
    assert_eq!(page.highlighted().as_deref(), Some("5"));
}

#[gpui::test]
fn the_selected_item_can_open_over_the_trigger(cx: &mut TestAppContext) {
    let mut page = mount(cx, |select| {
        div().pt(px(150.)).child(
            select.default_value("2").child(trigger()).child(
                SelectContent::new()
                    .align_item_with_trigger(true)
                    .children(["0", "1", "2", "3"].map(|value| item(value, value))),
            ),
        )
    });
    page.focus_trigger();
    page.press("down");
    assert_eq!(page.at("select-item-2").y, page.at("select-trigger").y);
    page.press("down");
    let moved = page.at("select-item-3").y - page.at("select-item-2").y;
    assert_eq!(moved, px(20.), "the list stays where it opened");
    assert_eq!(page.at("select-item-2").y, page.at("select-trigger").y);
}

#[gpui::test]
fn select_aligns_the_item_matched_by_custom_equality(cx: &mut TestAppContext) {
    let mut page = mount(cx, |select| {
        div().pt(px(150.)).child(
            select
                .default_value("SECOND")
                .is_item_equal_to_value(|item, selected| item.eq_ignore_ascii_case(selected))
                .child(trigger())
                .child(
                    SelectContent::new()
                        .align_item_with_trigger(true)
                        .children(["first", "second", "third"].map(|value| item(value, value))),
                ),
        )
    });
    page.focus_trigger();
    page.press("down");
    assert_eq!(page.highlighted().as_deref(), Some("second"));
    assert_eq!(page.at("select-item-second").y, page.at("select-trigger").y);
}

#[gpui::test]
fn scroll_arrows_show_where_the_list_can_scroll_and_scroll_it(cx: &mut TestAppContext) {
    let mut page = mount(cx, |select| {
        select.child(trigger()).child(
            SelectContent::new()
                .child(SelectScrollUpArrow::new().h(px(10.)).flex_none())
                .child(
                    SelectList::new()
                        .max_h(px(60.))
                        .overflow_y_scroll()
                        .children((0..20).map(|index| {
                            SelectItem::new(index.to_string())
                                .w(px(50.))
                                .h(px(20.))
                                .flex_none()
                        })),
                )
                .child(SelectScrollDownArrow::new().h(px(10.)).flex_none()),
        )
    });
    page.click("select-trigger");
    assert!(page.shows("select-scroll-down-arrow"));
    assert!(!page.shows("select-scroll-up-arrow"));
    let scrolled = |page: &mut Mounted| page.at("select-item-5").y - page.at("select-list").y;
    let before = scrolled(&mut page);
    let down = page.at("select-scroll-down-arrow");
    page.cx
        .simulate_mouse_move(down, None, Modifiers::default());
    page.cx.run_until_parked();
    assert!(scrolled(&mut page) < before);
    page.cx
        .simulate_mouse_move(point(px(500.), px(500.)), None, Modifiers::default());
    page.cx.run_until_parked();
    assert!(page.shows("select-scroll-up-arrow"));
}

#[gpui::test]
fn the_trigger_shows_the_selected_items_icon(cx: &mut TestAppContext) {
    let mut page = mount(cx, |select| {
        select
            .default_value("left")
            .child(
                SelectTrigger::new()
                    .child(SelectValueIcon::new())
                    .child(SelectValue::new()),
            )
            .child(
                SelectContent::new().children(["left", "right"].map(|value| {
                    SelectItem::new(value)
                        .child(SelectItemIcon::new(move || {
                            div()
                                .size(px(4.))
                                .debug_selector(move || format!("icon-{value}"))
                        }))
                        .child(SelectItemText::new().child(value))
                })),
            )
    });
    assert!(page.shows("icon-left") && !page.shows("icon-right"));
    page.focus_trigger();
    page.press("down end enter");
    assert!(page.shows("icon-right") && !page.shows("icon-left"));
    assert_eq!(page.focused()["aria"]["value"], "right");
}

#[gpui::test]
fn late_icon_appears_only_while_its_value_is_selected(cx: &mut TestAppContext) {
    let loaded = Rc::new(std::cell::Cell::new(false));
    let ready = loaded.clone();
    let mut page = mount(cx, move |select| {
        select
            .default_value("apple")
            .child(
                SelectTrigger::new()
                    .child(SelectValueIcon::new())
                    .child(SelectValue::new()),
            )
            .child(
                SelectContent::new()
                    .child(
                        SelectItem::new("apple")
                            .children(ready.get().then(|| {
                                SelectItemIcon::new(|| {
                                    div().size(px(4.)).debug_selector(|| "apple-icon".into())
                                })
                            }))
                            .child(SelectItemText::new().child("Apple")),
                    )
                    .child(item("pear", "Pear")),
            )
    });
    assert!(!page.shows("apple-icon"));
    loaded.set(true);
    page.cx.update(|window, _| window.refresh());
    crate::testing::settle(page.cx);
    assert!(page.shows("apple-icon"));
    page.focus_trigger();
    page.press("down end enter");
    assert_eq!(page.value().as_deref(), Some("pear"));
    assert!(!page.shows("apple-icon"));
}

// Closed lists may still lay out their items. Only the trigger should paint an icon.
#[derive(Clone, Default)]
struct ValueIconProbe {
    painted: Rc<std::cell::Cell<Option<&'static str>>>,
    mirror: Rc<std::cell::Cell<Option<bool>>>,
}

impl ValueIconProbe {
    fn trigger(&self) -> SelectTrigger {
        self.painted.set(None);
        self.mirror.set(None);
        let mirror = self.mirror.clone();
        trigger().child(SelectValueIcon::new().with_state(move |icon, state| {
            mirror.set(Some(state.mirror));
            icon
        }))
    }

    fn item(&self, key: &'static str, glyph: &'static str, mirror: bool) -> SelectItem {
        let painted = self.painted.clone();
        item(key, key).child(
            SelectItemIcon::new(move || {
                let painted = painted.clone();
                gpui::canvas(|_, _, _| (), move |_, _, _, _| painted.set(Some(glyph))).size(px(4.))
            })
            .mirror(mirror),
        )
    }

    fn check(&self, cx: &mut VisualTestContext, expected: Option<(&str, bool)>) {
        crate::testing::settle(cx);
        assert_eq!(self.painted.get(), expected.map(|(glyph, _)| glyph));
        assert_eq!(self.mirror.get(), expected.map(|(_, mirror)| mirror));
    }
}

#[gpui::test]
fn multiple_select_copies_only_the_single_selected_icon_and_its_mirror(cx: &mut TestAppContext) {
    let controller = SelectController::<SharedString, Multiple>::new();
    let root = controller.clone();
    let probe = ValueIconProbe::default();
    let icons = probe.clone();
    let (view, ..) = mount_any(cx, move |_| {
        Select::new()
            .multiple()
            .default_value(["apple"])
            .controller(&root)
            .child(icons.trigger())
            .child(
                SelectContent::new()
                    .keep_mounted(true)
                    .child(icons.item("apple", "A", true))
                    .child(icons.item("pear", "P", false)),
            )
    });
    probe.check(view, Some(("A", true)));
    for (values, expected) in [
        (&["apple", "pear"][..], None),
        (&["pear"][..], Some(("P", false))),
        (&[][..], None),
    ] {
        view.update(|window, cx| {
            let keys = values.iter().copied().map(SharedString::from).collect();
            assert!(controller.set_value(keys, Default::default(), window, cx));
        });
        probe.check(view, expected);
        assert!(!controller.is_open());
    }
}

#[gpui::test]
fn select_keeps_removed_item_icon_and_replaces_it_with_late_registration(cx: &mut TestAppContext) {
    let variant = Rc::new(std::cell::Cell::new(Some(("first", true))));
    let visible = variant.clone();
    let probe = ValueIconProbe::default();
    let icons = probe.clone();
    let build = |select: Select, icons: &ValueIconProbe, variant: Option<(&'static str, bool)>| {
        select.default_value("apple").child(icons.trigger()).child(
            SelectContent::new()
                .keep_mounted(true)
                .children(variant.map(|(glyph, mirror)| icons.item("apple", glyph, mirror)))
                .child(item("pear", "Pear")),
        )
    };
    let page = mount(cx, move |select| build(select, &icons, visible.get()));
    probe.check(page.cx, Some(("first", true)));
    for (next, expected) in [
        (None, ("first", true)),
        (Some(("second", true)), ("second", true)),
        (Some(("last", false)), ("last", false)),
    ] {
        variant.set(next);
        page.cx.update(|window, _| window.refresh());
        probe.check(page.cx, Some(expected));
        assert_eq!(page.select.get_value().as_deref(), Some("apple"));
    }
    let icons = probe.clone();
    let fresh = mount(cx, move |select| {
        build(select, &icons, Some(("last", false)))
    });
    probe.check(fresh.cx, Some(("last", false)));
}

#[gpui::test]
fn select_item_and_value_icons_hide_authored_children_and_expose_mirror(cx: &mut TestAppContext) {
    use std::cell::Cell;

    for mirror in [None, Some(true), Some(false)] {
        let item_info = Rc::new(Cell::new(None));
        let value_info = Rc::new(Cell::new(None));
        let (item_probe, value_probe) = (item_info.clone(), value_info.clone());
        let mut page = mount(cx, move |select| {
            let (item_probe, value_probe) = (item_probe.clone(), value_probe.clone());
            let icon = SelectItemIcon::new(|| {
                div()
                    .id("select-icon-glyph")
                    .role(gpui::Role::Label)
                    .aria_label("Decorative fruit")
                    .size(px(8.))
            });
            let icon = match mirror {
                Some(mirror) => icon.mirror(mirror),
                None => icon,
            };
            select
                .default_value("apple")
                .child(trigger().child(SelectValueIcon::new().render(
                    move |mut props, state, _, _| {
                        let attrs = props.attrs_mut();
                        assert_eq!(attrs.slot.as_deref(), Some("select-value-icon"));
                        value_probe.set(Some((state.mirror, attrs.hidden, attrs.role)));
                        props.apply(div())
                    },
                )))
                .child(
                    SelectContent::new().child(item("apple", "Apple").child(icon.render(
                        move |mut props, state, _, _| {
                            let attrs = props.attrs_mut();
                            assert_eq!(attrs.slot.as_deref(), Some("select-item-icon"));
                            item_probe.set(Some((state.mirror, attrs.hidden, attrs.role)));
                            props.apply(div())
                        },
                    ))),
                )
        });
        crate::testing::settle(page.cx);
        assert!(value_info.get().is_some());
        page.focus_trigger();
        page.press("down");
        crate::testing::settle(page.cx);
        assert!(page.select.is_open());
        let expected = Some((mirror.unwrap_or(false), true, Some(gpui::Role::Group)));
        assert_eq!(
            [item_info.get(), value_info.get()],
            [expected, expected],
            "mirror {mirror:?}"
        );
    }
}

// ---- Search ----

fn searchable(select: Select) -> Select {
    select.child(trigger()).child(
        SelectContent::new()
            .w(px(120.))
            .child(
                SelectInput::new("Search cities")
                    .placeholder("Search")
                    .h(px(20.)),
            )
            .child(SelectEmpty::new().child("No cities found."))
            .child(SelectStatus::new().with_state(|status, state| {
                let said = format!("count-{}", state.count);
                status.child(div().size(px(1.)).debug_selector(move || said))
            }))
            .child(
                SelectList::new()
                    .child(
                        SelectGroup::new()
                            .child(item("paris", "Paris").disabled(true))
                            .child(item("parma", "Parma")),
                    )
                    .child(SelectSeparator::new().h(px(1.)))
                    .child(item("zurich", "Zürich"))
                    .child(
                        SelectItem::new("york")
                            .child(SelectItemText::new().with_state(|text, state| {
                                let matched = state.matched;
                                text.child(
                                    div()
                                        .size(px(1.))
                                        .debug_selector(move || format!("matched-{matched}")),
                                )
                            }))
                            .label("New York"),
                    ),
            ),
    )
}

#[gpui::test]
fn the_search_field_narrows_the_list_and_keeps_focus(cx: &mut TestAppContext) {
    let queries = Log::default();
    let heard = queries.clone();
    let mut page = mount(cx, move |select| {
        let heard = heard.clone();
        searchable(select.on_query_change(move |query, details, _, _| {
            let entry = format!("{query:?} {}", details.reason.as_str());
            heard.borrow_mut().push(entry);
        }))
    });
    page.focus_trigger();
    page.press("down");
    assert_eq!(page.focused()["aria"]["label"], "Search cities");
    assert_eq!(page.highlighted().as_deref(), Some("parma"));
    assert!(page.shows("count-4") && page.shows("select-separator"));
    page.press("z u");
    assert_eq!(page.focused()["aria"]["label"], "Search cities");
    assert_eq!(page.highlighted().as_deref(), Some("zurich"));
    assert!(page.shows("count-1"));
    for gone in ["select-item-parma", "select-separator", "select-group"] {
        assert!(!page.shows(gone), "{gone}");
    }
    page.press("x");
    assert!(page.shows("select-empty") && page.shows("count-0"));
    assert_eq!(page.highlighted(), None);
    page.press("enter");
    assert!(page.select.is_open(), "there is nothing to choose");
    page.press("backspace enter");
    assert_eq!(page.value().as_deref(), Some("zurich"));
    assert!(page.trigger_is_focused());
    assert_eq!(
        queries.take(),
        [
            "\"z\" input-change",
            "\"zu\" input-change",
            "\"zux\" input-change",
            "\"zu\" input-change",
            "\"\" item-press"
        ]
    );
    page.press("down");
    assert!(page.shows("count-4"), "it opens with an empty search");
    assert_eq!(page.highlighted().as_deref(), Some("zurich"));
}

#[gpui::test]
fn a_press_inside_the_select_list_positions_its_search_field_caret(cx: &mut TestAppContext) {
    use crate::text::NativeEditor;

    let mut page = mount(cx, |select| {
        select.child(trigger()).child(
            SelectContent::new().w(px(160.)).child(
                SelectList::new()
                    .child(SelectInput::new("Search cities").w(px(160.)).h(px(24.)))
                    .child(item("paris", "Paris"))
                    .child(item("parma", "Parma")),
            ),
        )
    });
    page.focus_trigger();
    page.press("down");
    page.cx.update(|window, cx| {
        assert!(page.select.set_query("par", Default::default(), window, cx));
    });
    page.cx.run_until_parked();
    page.press("home");
    let editor = page
        .select
        .0
        .instance()
        .unwrap()
        .field
        .borrow()
        .as_ref()
        .expect("the popup has a search field")
        .input
        .clone();
    assert_eq!(page.select.get_query().as_ref(), "par");
    assert_eq!(
        editor.read_with(page.cx, |field, _| field.editor_selection()),
        0..0
    );

    let bounds = page.cx.debug_bounds("select-input").unwrap();
    let point = point(bounds.right() - px(4.), bounds.center().y);
    page.cx
        .simulate_mouse_down(point, MouseButton::Left, Modifiers::default());
    page.cx.run_until_parked();
    assert_eq!(page.focused()["aria"]["label"], "Search cities");
    assert_eq!(
        editor.read_with(page.cx, |field, _| field.editor_selection()),
        3..3
    );
    page.cx
        .simulate_mouse_up(point, MouseButton::Left, Modifiers::default());
    page.cx.simulate_input("x");
    page.cx.run_until_parked();
    assert_eq!(page.select.get_query().as_ref(), "parx");
    assert!(page.select.is_open());
    assert_eq!(page.value(), None);
}

#[gpui::test]
fn tab_leaves_the_search_field_for_the_page(cx: &mut TestAppContext) {
    let mut page = mount(cx, searchable);
    page.focus_trigger();
    page.press("down tab");
    let after = page.after.clone();
    assert!(page.cx.update(|window, _| after.is_focused(window)));
    page.focus_trigger();
    page.press("down shift-tab");
    let before = page.before.clone();
    assert!(page.cx.update(|window, _| before.is_focused(window)));
}

#[gpui::test]
fn a_controlled_search_follows_its_owner(cx: &mut TestAppContext) {
    let mut page = mount(cx, |select| searchable(select.query("par")));
    page.focus_trigger();
    page.press("down");
    assert!(page.shows("count-2"));
    page.press("x");
    assert!(page.shows("count-2"));
    assert_eq!(page.focused()["aria"]["value"], "par");
}

#[gpui::test]
fn empty_items_show_until_someone_searches(cx: &mut TestAppContext) {
    let mut page = mount(cx, |select| {
        select
            .items(["Chile", "China"].map(|name| ListItem::new(name, name)))
            .empty_items([ListEntry::Group {
                label: "Popular".into(),
                items: vec![ListItem::new("Japan", "Japan")],
            }])
            .child(trigger())
            .child(
                SelectContent::new()
                    .w(px(120.))
                    .child(SelectInput::new("Search"))
                    .child(SelectList::new()),
            )
    });
    let instance = page.select.0.instance().unwrap();
    assert_eq!(instance.label_of(&"Chile".into()).as_deref(), Some("Chile"));
    assert_eq!(instance.label_of(&"Japan".into()).as_deref(), Some("Japan"));
    page.focus_trigger();
    page.press("down");
    assert!(Rc::ptr_eq(
        &instance.shown_items().unwrap(),
        instance.options().empty_items.as_ref().unwrap(),
    ));
    let keys = || {
        instance
            .rows()
            .into_iter()
            .map(|row| row.key)
            .collect::<Vec<_>>()
    };
    assert_eq!(keys(), ["Japan"]);
    assert!(page.shows("select-item-Japan") && page.shows("select-group-label"));
    assert!(!page.shows("select-item-Chile"));
    page.press("c h");
    assert_eq!(keys(), ["Chile", "China"]);
    assert!(page.shows("select-item-Chile") && page.shows("select-item-China"));
    assert!(!page.shows("select-item-Japan"));
    page.press("z");
    assert!(keys().is_empty());
    assert_eq!(instance.label_of(&"Japan".into()).as_deref(), Some("Japan"));
}

#[gpui::test]
fn a_list_can_render_only_the_items_in_view(cx: &mut TestAppContext) {
    let scroll = gpui::UniformListScrollHandle::new();
    let heard = scroll.clone();
    let names: Vec<SharedString> = (0..1000).map(|n| format!("Item {n}").into()).collect();
    let mut page = mount(cx, move |select| {
        let (scroll, heard, rows) = (scroll.clone(), heard.clone(), names.clone());
        select
            .items(
                names
                    .iter()
                    .map(|name| ListItem::new(name.clone(), name.clone())),
            )
            .on_highlight(move |_, at, _, _| {
                if let Some(index) = at.index {
                    heard.scroll_to_item(index, gpui::ScrollStrategy::Nearest);
                }
            })
            .child(trigger())
            .child(
                SelectContent::new().w(px(120.)).child(
                    gpui::uniform_list("rows", rows.len(), move |range, _, _| {
                        range
                            .map(|index| {
                                SelectItem::new(rows[index].clone())
                                    .index(index)
                                    .h(px(20.))
                                    .child(rows[index].clone())
                            })
                            .collect()
                    })
                    .h(px(100.))
                    .track_scroll(&scroll),
                ),
            )
    });
    page.focus_trigger();
    page.press("down up");
    assert_eq!(page.highlighted().as_deref(), Some("Item 999"));
    assert!(page.shows("select-item-Item 999") && !page.shows("select-item-Item 0"));
    let option = page.focused();
    assert_eq!(option["aria"]["position_in_set"], 1000);
    assert_eq!(option["aria"]["size_of_set"], 1000);
    let at = page.at("select-content");
    page.cx.simulate_event(gpui::ScrollEvent {
        position: at,
        delta: gpui::ScrollDelta::Pixels(point(px(0.), px(5000.))),
        ..Default::default()
    });
    page.cx.run_until_parked();
    assert!(!page.shows("select-item-Item 999"), "it scrolled out");
    assert_eq!(page.highlighted().as_deref(), Some("Item 999"));
    page.press("up enter");
    assert_eq!(page.value().as_deref(), Some("Item 998"));
    page.press("I t e m space 5 0");
    assert_eq!(page.value().as_deref(), Some("Item 50"));
}

#[gpui::test]
fn an_items_text_can_come_from_its_label(cx: &mut TestAppContext) {
    let mut page = mount(cx, searchable);
    page.focus_trigger();
    page.press("down y o");
    assert!(page.shows("matched-true"));
    page.press("enter");
    assert_eq!(page.focused()["aria"]["value"], "New York");
}

// ---- In a dialog ----

#[gpui::test]
fn in_a_dialog_tab_stays_inside_and_escape_closes_one_at_a_time(cx: &mut TestAppContext) {
    use crate::{
        dialog::{Dialog, DialogContent, DialogOptions, create_dialog_controller},
        popups::Modal,
    };

    struct DialogPage(Build);
    impl Render for DialogPage {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            (self.0)(window, cx)
        }
    }
    for modality in [Modal::Full, Modal::None] {
        for search in [false, true] {
            let select = SelectController::new();
            let controller = select.clone();
            let dialog = create_dialog_controller::<(), String>();
            let api = dialog.clone();
            let (_, cx) = cx.add_window_view(move |window, cx| {
                window.activate_window();
                let root = Dialog::new(
                    DialogOptions {
                        controller: Some(api),
                        default_open: true,
                        modal: modality,
                        ..Default::default()
                    },
                    window,
                    cx,
                );
                let panel = cx.focus_handle();
                DialogPage(Box::new(move |window, cx| {
                    div()
                        .size_full()
                        .children(DialogContent::bind(
                            &root,
                            panel.clone(),
                            Default::default(),
                            window,
                            cx,
                            |_, _, _| {
                                let select = Select::new().controller(&controller);
                                let select = if search {
                                    searchable(select)
                                } else {
                                    roles(select)
                                };
                                div().w(px(220.)).child(select)
                            },
                        ))
                        .into_any_element()
                }))
            });
            cx.executor().advance_clock(Duration::from_secs(1));
            cx.run_until_parked();
            let on_trigger = |cx: &mut VisualTestContext| {
                let select = select.0.instance().unwrap();
                cx.update(|window, cx| select.focus_of("trigger", "", cx).is_focused(window))
            };
            cx.update(|window, cx| select.focus(window, cx));
            for key in ["tab", "shift-tab"] {
                cx.simulate_keystrokes("down");
                cx.run_until_parked();
                assert!(select.is_open());
                cx.simulate_keystrokes(key);
                cx.run_until_parked();
                assert!(!select.is_open());
                assert!(on_trigger(cx), "{modality:?} search {search} {key}");
            }
            cx.simulate_keystrokes("down");
            cx.run_until_parked();
            let item = if search {
                "select-item-zurich"
            } else {
                "select-item-admin"
            };
            let item = cx.debug_bounds(item).unwrap().center();
            cx.simulate_click(item, Modifiers::default());
            assert!(
                select.get_value().is_some(),
                "a press in the list is inside"
            );
            cx.simulate_keystrokes("down escape");
            cx.run_until_parked();
            assert!(!select.is_open() && on_trigger(cx));
            assert!(dialog.is_open());
            cx.simulate_keystrokes("escape");
            assert!(!dialog.is_open());
        }
    }
}

#[gpui::test]
fn the_list_paints_in_the_frame_it_opens(cx: &mut TestAppContext) {
    for aligned in [false, true] {
        let frames = Rc::new(std::cell::Cell::new((0, 0)));
        let seen = frames.clone();
        let page = mount(cx, move |select| {
            let seen = seen.clone();
            let counted = SelectItem::new("15").h(px(20.)).flex_none().child(
                gpui::canvas(
                    {
                        let seen = seen.clone();
                        move |_, _, _| seen.set((seen.get().0 + 1, seen.get().1))
                    },
                    move |_, _, _, _| {
                        if seen.get().1 == 0 {
                            seen.set((seen.get().0, seen.get().0))
                        }
                    },
                )
                .size(px(1.)),
            );
            div().pt(px(150.)).child(
                select.default_value("15").child(trigger()).child(
                    SelectContent::new().align_item_with_trigger(aligned).child(
                        SelectList::new()
                            .max_h(px(60.))
                            .overflow_y_scroll()
                            .children((0..15).map(|index| {
                                SelectItem::new(index.to_string()).h(px(20.)).flex_none()
                            }))
                            .child(counted)
                            .children((16..30).map(|index| {
                                SelectItem::new(index.to_string()).h(px(20.)).flex_none()
                            })),
                    ),
                ),
            )
        });
        let select = page.select.clone();
        page.cx
            .update(|window, cx| drop(select.open(Default::default(), window, cx)));
        page.cx.run_until_parked();
        let (laid, painted) = frames.get();
        assert_eq!(painted, 1, "aligned {aligned}: laid out {laid} times");
        let list = page.cx.debug_bounds("select-list").unwrap();
        let item = page.cx.debug_bounds("select-item-15").unwrap();
        assert!(list.contains(&item.center()), "aligned {aligned}");
        assert_eq!(page.highlighted().as_deref(), Some("15"));
    }
}

#[gpui::test]
fn a_sheet_sits_at_the_bottom_of_the_window(cx: &mut TestAppContext) {
    let mut page = mount(cx, |select| {
        roles(select.presentation(SelectPresentation::Sheet))
    });
    page.click("select-trigger");
    assert!(page.shows("select-viewport"));
    let viewport = page.cx.debug_bounds("select-viewport").unwrap();
    let content = page.cx.debug_bounds("select-content").unwrap();
    assert_eq!(
        viewport.size,
        page.cx.update(|window, _| window.viewport_size())
    );
    assert_eq!(content.bottom(), viewport.bottom());
    page.press("escape");
    assert!(!page.shows("select-viewport"));
}

#[gpui::test]
fn typing_pauses_say_how_many_items_match(cx: &mut TestAppContext) {
    let mut page = mount(cx, |select| {
        select
            .announcement(|change| match change {
                ListAnnouncement::Results { count, query, .. } => {
                    Some(format!("{count} for {query}").into())
                }
                _ => None,
            })
            .child(trigger())
            .child(
                SelectContent::new()
                    .w(px(120.))
                    .child(SelectInput::new("Search"))
                    .child(
                        SelectList::new()
                            .children(["Chile", "China", "Japan"].map(|city| item(city, city))),
                    ),
            )
    });
    let said = |page: &mut Mounted| {
        let tree = page.tree();
        nodes(&tree, "Status")
            .filter_map(|node| node["aria"]["label"].as_str().map(str::to_owned))
            .collect::<Vec<_>>()
    };
    page.focus_trigger();
    page.press("down");
    page.press("c h");
    assert!(said(&mut page).is_empty(), "not while typing");
    page.cx.executor().advance_clock(Duration::from_millis(500));
    page.cx.run_until_parked();
    let held = page.select.0.instance().unwrap().announced.borrow().clone();
    assert_eq!(held.as_deref(), Some("2 for ch"));
    assert_eq!(said(&mut page), ["2 for ch"]);
}

#[gpui::test]
fn kernel_item_parts_require_an_item_from_their_select(cx: &mut TestAppContext) {
    use crate::kernel::{BaseSlotProps, define_primitive, part_present, part_state};

    cx.update(|cx| {
        let factory = define_primitive::<SelectApi>();
        let owner = factory.create(
            "owner",
            SelectOptions {
                default_value: vec!["chosen".into()],
                ..SelectOptions::default()
            },
        );
        let other = factory.create("other", SelectOptions::default());

        let text = |instance: &Rc<PrimitiveInstance<SelectApi>>, cx: &mut App| {
            instance.part::<(), SelectItemTextState>(
                "item-text",
                BaseSlotProps::default(),
                Rc::new(()),
                cx,
            )
        };
        let indicator = |instance: &Rc<PrimitiveInstance<SelectApi>>, cx: &mut App| {
            instance.part::<SelectItemIndicatorProps, SelectItemIndicatorState>(
                "item-indicator",
                BaseSlotProps::default(),
                Rc::new(SelectItemIndicatorProps::default()),
                cx,
            )
        };
        let icon = |instance: &Rc<PrimitiveInstance<SelectApi>>, cx: &mut App| {
            instance.part::<SelectItemIconProps, SelectItemIconState>(
                "item-icon",
                BaseSlotProps::default(),
                Rc::new(SelectItemIconProps::default()),
                cx,
            )
        };

        assert!(text(&owner, cx).is_none());
        assert!(indicator(&owner, cx).is_none());
        assert!(icon(&owner, cx).is_none());

        let scope = ItemPart::provide(&PartContext {
            instance: owner.clone(),
            props: Rc::new(SelectItemProps {
                projected: false,
                value: "chosen".into(),
                label: None,
                disabled: false,
                index: None,
                agent_confirm: None,
            }),
            handle: owner.context().parts().ensure("item", &"chosen".into(), cx),
            around: Scope::default().with(owner.clone()),
        });
        scope.clone().with(other.clone()).enter(|| {
            assert!(text(&other, cx).is_none());
            assert!(indicator(&other, cx).is_none());
            assert!(icon(&other, cx).is_none());
        });

        scope.enter(|| {
            assert!(!part_state(&text(&owner, cx).unwrap()).highlighted);
            let chosen = indicator(&owner, cx).unwrap();
            assert!(part_present(&chosen));
            assert!(part_state(&chosen).selected);
            assert!(!part_state(&icon(&owner, cx).unwrap()).highlighted);
        });
    });
}

#[gpui::test]
fn select_and_custom_layer_share_escape_and_outside_order(cx: &mut TestAppContext) {
    use crate::platform::{BindLayerOptions, LayerDismissReason, bind_layer};
    let heard = Rc::new(RefCell::new(Vec::new()));
    let log = heard.clone();
    let mut page = mount(cx, move |s| {
        let log = log.clone();
        bind_layer(
            roles(s),
            BindLayerOptions::new(move |why, _, _, _| log.borrow_mut().push(why)),
        )
    });
    page.focus_trigger();
    page.press("down");
    let item = page.at("select-item-admin");
    page.cx.simulate_click(item, Modifiers::none());
    assert!(heard.borrow().is_empty());
    page.press("down escape");
    assert!(!page.select.is_open());
    assert!(heard.borrow().is_empty());
    page.press("escape");
    assert_eq!(*heard.borrow(), [LayerDismissReason::EscapeKey]);
}

#[gpui::test]
fn select_trigger_and_agent_follow_direct_and_inherited_disabling(app: &mut TestAppContext) {
    use crate::{
        agent::{Access, Agent},
        field::FieldSet,
        page::AgentStep,
    };
    use std::cell::Cell;

    let controller = SelectController::new();
    let disabled = Rc::new(Cell::new((false, false)));
    let (cx, _, _, log) = mount_any(app, {
        let controller = controller.clone();
        let disabled = disabled.clone();
        move |log| {
            let (direct, inherited) = disabled.get();
            let log = log.clone();
            FieldSet::new().disabled(inherited).child(
                Select::new()
                    .disabled(direct)
                    .controller(&controller)
                    .items([
                        ListItem::new("apple", "Apple"),
                        ListItem::new("pear", "Pear"),
                    ])
                    .on_value_change(move |value, _, _, _| {
                        log.borrow_mut()
                            .push(value.as_deref().unwrap_or_default().into());
                    })
                    .child(SelectTrigger::new().aria_label("Fruit").render(
                        move |mut props, state, _, _| {
                            assert_eq!(state.disabled, direct || inherited);
                            assert_eq!(props.attrs_mut().disabled, state.disabled);
                            props.apply(div().w(px(120.)).h(px(24.)).child(SelectValue::new()))
                        },
                    ))
                    .child(
                        SelectContent::new()
                            .child(item("apple", "Apple"))
                            .child(item("pear", "Pear")),
                    ),
            )
        }
    });
    let binding =
        cx.update(|window, cx| cx.new(|cx| SelectBinding::new("Fruit", &controller, window, cx)));
    let agent = cx.new(|cx| {
        let mut agent = Agent::new(8);
        agent.track(&binding, Access::Interactive, cx);
        agent
    });

    for (direct, inherited) in [
        (false, false),
        (true, false),
        (false, false),
        (false, true),
        (false, false),
    ] {
        disabled.set((direct, inherited));
        cx.update(|window, _| window.refresh());
        crate::testing::settle(cx);
        let unavailable = direct || inherited;
        let before = controller.get_value();
        let count = log.borrow().len();
        let trigger = controller
            .0
            .instance()
            .unwrap()
            .context
            .parts()
            .first("trigger")
            .unwrap();
        cx.simulate_click(trigger.bounds().unwrap().center(), Modifiers::none());
        crate::testing::settle(cx);
        assert_eq!(controller.is_open(), !unavailable);
        assert_eq!(controller.get_value(), before);
        assert_eq!(log.borrow().len(), count);
        if !unavailable {
            cx.simulate_keystrokes("escape");
            crate::testing::settle(cx);
            assert!(!controller.is_open());
        }

        let next = if before.as_deref() == Some("apple") {
            "pear"
        } else {
            "apple"
        };
        agent.update(cx, |agent, cx| {
            let snapshot = agent.snapshot(cx);
            assert_eq!(snapshot.len(), 1);
            let state = &snapshot[0].state;
            assert_eq!(state.properties["disabled"], unavailable);
            let result = agent.act(
                &[AgentStep {
                    r#ref: "Fruit".into(),
                    action: "setValue".into(),
                    args: vec![next.into()],
                }],
                cx,
            );
            if unavailable {
                assert!(state.actions.is_empty());
                assert!(result.is_err());
            } else {
                assert!(state.actions.contains(&"setValue"));
                result.unwrap();
            }
        });
        if unavailable {
            assert_eq!(controller.get_value(), before);
            assert_eq!(log.borrow().len(), count);
        } else {
            assert_eq!(controller.get_value().as_deref(), Some(next));
            assert_eq!(&log.borrow()[count..], [next]);
        }
    }
}

#[gpui::test]
fn composed_select_accepts_agent_keys_but_rejects_disabled_items(cx: &mut TestAppContext) {
    use crate::{
        agent::{Access, Agent},
        page::AgentStep,
    };
    use serde_json::json;
    let page = mount(cx, |select| {
        roles(select.items([
            ListItem::new("viewer", "Viewer"),
            ListItem {
                disabled: true,
                ..ListItem::new("commenter", "Commenter")
            },
            ListItem::new("editor", "Editor"),
            ListItem::new("admin", "Admin"),
        ]))
    });
    let binding = page
        .cx
        .update(|window, cx| cx.new(|cx| SelectBinding::new("Role", &page.select, window, cx)));
    let registry = page.cx.new(|cx| {
        let mut registry = Agent::new(5);
        registry.track(&binding, Access::Interactive, cx);
        registry
    });
    registry.update(page.cx, |a, cx| {
        let choose = |key: &str| AgentStep {
            r#ref: "Role".into(),
            action: "setValue".into(),
            args: vec![json!(key)],
        };
        assert!(a.act(&[choose("editor")], cx).is_ok());
        assert_eq!(a.snapshot(cx)[0].state.value, "editor");
        assert!(a.act(&[choose("commenter")], cx).is_err());
        assert_eq!(a.snapshot(cx)[0].state.value, "editor");
    });
    assert_eq!(page.value().as_deref(), Some("editor"));
}

#[gpui::test]
fn controller_preserves_the_initiating_event_and_search_value(cx: &mut TestAppContext) {
    let page = mount(cx, |root| {
        roles(root.on_value_change(|_,details,_,_|{
        assert_eq!(details.reason,ChangeReason::ListNavigation);
        assert_eq!(details.source,ChangeSource::Keyboard);
        assert!(matches!(&details.event,Some(crate::kernel::InputEvent::Key(e)) if e.keystroke.key=="down"));
    }))
    });
    page.cx.update(|window, cx| {
        let event = gpui::KeyDownEvent {
            keystroke: gpui::Keystroke::parse("down").unwrap(),
            is_held: false,
            prefer_character_input: false,
        };
        let options = SelectChangeOptions {
            reason: Some(SelectValueChangeReason::ListNavigation),
            event: Some(crate::kernel::InputEvent::Key(event)),
        };
        assert!(
            page.select
                .set_value(Some("editor".into()), options, window, cx)
        );
        assert!(page.select.set_query("ed", Default::default(), window, cx));
        assert_eq!(page.select.get_query(), "ed");
        assert!(!page.select.set_query("ed", Default::default(), window, cx));
    });
}

#[gpui::test]
fn late_select_restore_uses_first_key_and_reset_clears_pending_keys(cx: &mut TestAppContext) {
    use crate::agent::Control;
    use serde_json::json;
    let loaded = Rc::new(std::cell::Cell::new(false));
    let data = loaded.clone();
    let mut page = mount(cx, move |select| {
        let mut choices = vec![ListItem::new("apple", "Apple")];
        if data.get() {
            choices.push(ListItem::new("banana", "Banana"));
            choices.push(ListItem::new("cherry", "Cherry"));
        }
        select
            .items(choices)
            .default_value("apple")
            .child(trigger())
            .child(SelectContent::new().child(SelectList::new()))
    });
    let binding = page
        .cx
        .update(|window, cx| cx.new(|cx| SelectBinding::new("Fruit", &page.select, window, cx)));
    binding
        .update(page.cx, |view, cx| {
            view.restore(&json!(["banana", "apple"]), cx)
        })
        .unwrap();
    assert_eq!(page.value().as_deref(), Some("banana"));
    assert_eq!(page.take_log(), ["value banana restore"]);
    loaded.set(true);
    page.cx.update(|window, _| window.refresh());
    page.cx.run_until_parked();
    page.focus_trigger();
    page.press("down");
    assert_eq!(page.highlighted().as_deref(), Some("banana"));
    page.press("escape");
    loaded.set(false);
    page.cx.update(|window, _| window.refresh());
    page.cx.run_until_parked();
    binding
        .update(page.cx, |view, cx| view.restore(&json!("cherry"), cx))
        .unwrap();
    page.cx.update(|window, cx| page.select.reset(window, cx));
    loaded.set(true);
    page.cx.update(|window, _| window.refresh());
    page.cx.run_until_parked();
    assert_eq!(page.value().as_deref(), Some("apple"));
}

#[gpui::test]
fn canceled_restore_does_not_select_a_late_item(cx: &mut TestAppContext) {
    use crate::agent::Control;
    let page = mount(cx, |select| {
        roles(
            select
                .default_value("viewer")
                .on_value_change(|_, change, _, _| {
                    if change.reason == ChangeReason::Restore {
                        change.cancel();
                    }
                }),
        )
    });
    let binding = page
        .cx
        .update(|window, cx| cx.new(|cx| SelectBinding::new("Role", &page.select, window, cx)));
    assert!(
        binding
            .update(page.cx, |view, cx| view
                .restore(&serde_json::json!("later"), cx))
            .is_err()
    );
    assert_eq!(page.value().as_deref(), Some("viewer"));
}

#[gpui::test]
fn open_and_value_callbacks_run_in_interaction_order(cx: &mut TestAppContext) {
    let mut page = mount(cx, roles);
    page.focus_trigger();
    page.press("enter");
    page.press("end enter");
    assert_eq!(
        page.take_log(),
        [
            "open true trigger-press",
            "value admin item-press",
            "open false item-press"
        ]
    );
    assert!(page.trigger_is_focused());
}

#[gpui::test]
fn initial_option_focus_chooses_its_value_and_returns_to_trigger(cx: &mut TestAppContext) {
    let mut page = mount(cx, |select| {
        select.default_value("viewer").child(trigger()).child(
            SelectContent::new()
                .initial_focus(SelectInitialFocus::Item("editor".into()))
                .child(item("viewer", "Viewer"))
                .child(item("editor", "Editor"))
                .child(item("admin", "Admin")),
        )
    });
    page.focus_trigger();
    page.press("end");
    assert_eq!(page.highlighted().as_deref(), Some("editor"));
    assert_eq!(page.focused()["aria"]["label"], "Editor");
    page.press("enter");
    assert_eq!(page.value().as_deref(), Some("editor"));
    assert!(page.trigger_is_focused());
}

#[gpui::test]
fn acknowledged_select_preserves_navigation_and_touch_focus(cx: &mut TestAppContext) {
    for search in [false, true] {
        let mut page = mount(cx, move |select| {
            select.child(trigger()).child(
                SelectContent::new()
                    .when(search, |content| {
                        content.initial_focus(SelectInitialFocus::Search)
                    })
                    .child(SelectInput::new("Search fruit").h(px(24.)))
                    .child(item("pear", "Pear")),
            )
        });
        let select = page.select.0.instance().unwrap();
        let trigger = select.context.parts().first("trigger").unwrap();
        let at = trigger.bounds().expect("mounted trigger").center();
        crate::testing::tap(page.cx, at);
        page.cx.run_until_parked();
        assert!(page.select.is_open());
        let select = page.select.0.instance().unwrap();
        page.cx.update(|window, cx| {
            let field = select.field.borrow();
            let input = field.as_ref().unwrap().input.read(cx);
            assert_eq!(input.focus().is_focused(window), search);
            assert_eq!(
                select.focus_of("content", "", cx).is_focused(window),
                !search
            );
        });
        page.press("escape");
    }
}

#[gpui::test]
fn canceled_clear_and_agent_actions_keep_value_and_popup(cx: &mut TestAppContext) {
    use crate::agent::Control;
    let mut page = mount(cx, |select| {
        roles(
            select
                .default_value("viewer")
                .on_value_change(|_, change, _, _| change.cancel()),
        )
    });
    page.focus_trigger();
    page.press("enter");
    let binding = page
        .cx
        .update(|window, cx| cx.new(|cx| SelectBinding::new("Role", &page.select, window, cx)));
    binding.update(page.cx, |view, cx| {
        assert!(view.apply("clear", &[], cx).is_err());
        assert!(
            view.apply("setValue", &[serde_json::json!("editor")], cx)
                .is_err()
        );
    });
    assert!(page.select.is_open());
    assert_eq!(page.value().as_deref(), Some("viewer"));
}

#[gpui::test]
async fn refused_select_open_resolves_with_its_initiating_reason(cx: &mut TestAppContext) {
    let page = mount(cx, |select| {
        roles(select.on_open_change(|_, details, _, _| details.cancel()))
    });
    let result = page.cx.update(|window, cx| {
        page.select.open(
            ListOpenOptions {
                signal: None,
                reason: Some(SelectOpenChangeReason::TriggerPress),
                event: None,
            },
            window,
            cx,
        )
    });
    assert!(!page.select.is_open());
    assert_eq!(
        result.await,
        (ChangeReason::TriggerPress, ChangeSource::Programmatic)
    );
}

#[gpui::test]
async fn pending_select_open_reports_unmount_without_a_close_request(cx: &mut TestAppContext) {
    let select = SelectController::new();
    let controller = select.clone();
    let calls = Rc::new(RefCell::new(Vec::new()));
    let changes = calls.clone();
    let (view, cx) = cx.add_window_view(move |_, cx| Page {
        build: Box::new(move |_, _| {
            let changes = changes.clone();
            roles(Select::new().controller(&controller).on_open_change(
                move |open, details, _, _| {
                    changes.borrow_mut().push((open, details.reason));
                },
            ))
            .into_any_element()
        }),
        before: cx.focus_handle(),
        after: cx.focus_handle(),
    });
    crate::testing::settle(cx);
    let result = cx.update(|window, cx| select.open(Default::default(), window, cx));
    crate::testing::settle(cx);
    assert!(select.is_open());
    view.update(cx, |page, cx| {
        page.build = Box::new(|_, _| div().into_any_element());
        cx.notify();
    });
    crate::testing::settle(cx);
    assert!(!select.is_open());
    assert_eq!(
        result.await,
        (ChangeReason::Unmount, ChangeSource::Programmatic)
    );
    assert_eq!(
        calls.borrow().as_slice(),
        &[(true, ChangeReason::Imperative)]
    );
}

#[gpui::test]
fn virtual_select_switches_from_pointer_to_keyboard_and_keeps_the_trigger_name(
    cx: &mut TestAppContext,
) {
    let mut page = mount(cx, |select| {
        roles(select.virtual_focus(true).default_value("viewer"))
    });
    page.focus_trigger();
    assert!(page.focused()["aria"]["label"].is_null());
    page.click("select-trigger");
    assert!(page.select.is_open());
    assert!(
        !page
            .cx
            .update(|window, _| crate::kernel::is_focus_from_keyboard(window))
    );
    page.press("down");
    assert!(
        page.cx
            .update(|window, _| crate::kernel::is_focus_from_keyboard(window))
    );
    assert!(page.trigger_is_focused());
    assert_eq!(page.highlighted().as_deref(), Some("editor"));
    let tree = page.tree();
    assert!(nodes(&tree, "ListBox").next().unwrap()["aria"]["label"].is_null());
    page.press("escape");
    assert!(nodes(&page.tree(), "ListBox").next().is_none());
    assert_eq!(page.focused()["aria"]["value"], "Viewer");
}

#[gpui::test]
fn select_ranks_data_before_rendering_and_navigating(cx: &mut TestAppContext) {
    let mut page = mount(cx, |select| {
        select
            .items(["JavaScript", "Lava", "Java"].map(|name| ListItem::new(name, name)))
            .filter(ListFilter::Rank(Rc::new(|item, query| {
                let score = crate::text::fuzzy_score(&item.label, query);
                if score >= 0.6 { score } else { 0. }
            })))
            .child(trigger())
            .child(
                SelectContent::new()
                    .w(px(120.))
                    .child(SelectInput::new("Search"))
                    .child(SelectList::new()),
            )
    });
    page.focus_trigger();
    page.press("down j a v a");
    let rows = page.select.0.instance().unwrap().rows();
    assert_eq!(
        rows.iter()
            .map(|row| row.label.as_ref())
            .collect::<Vec<_>>(),
        ["Java", "JavaScript"]
    );
    assert_eq!(page.highlighted().as_deref(), Some("Java"));
    assert!(page.at("select-item-Java").y < page.at("select-item-JavaScript").y);
    page.press("down enter");
    assert_eq!(page.value().as_deref(), Some("JavaScript"));
}

#[gpui::test]
fn committing_marked_search_releases_the_filter_and_highlight(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler as _;
    let log = Rc::new(RefCell::new(Vec::new()));
    let heard = log.clone();
    let mut page = mount(cx, move |select| {
        let heard = heard.clone();
        select
            .on_query_change(move |query, details, _, _| {
                heard
                    .borrow_mut()
                    .push((query.to_string(), details.composing));
                if query == "no" {
                    details.cancel();
                }
            })
            .child(trigger())
            .child(
                SelectContent::new()
                    .w(px(120.))
                    .child(SelectInput::new("Search"))
                    .child(
                        SelectList::new()
                            .child(item("a", "Alpha"))
                            .child(item("b", "Beta")),
                    ),
            )
    });
    page.focus_trigger();
    page.press("down");
    let api = page.select.0.instance().unwrap();
    let editor = api.field.borrow().as_ref().unwrap().input.clone();
    editor.update_in(page.cx, |field, w, cx| {
        field.replace_and_mark_text_in_range(None, "B", None, w, cx)
    });
    page.cx.run_until_parked();
    assert_eq!(api.get_query(), "B");
    assert_eq!(page.highlighted().as_deref(), Some("a"));
    assert!(page.shows("select-item-a"));
    editor.update_in(page.cx, |field, w, cx| field.unmark_text(w, cx));
    page.cx.run_until_parked();
    assert_eq!(page.highlighted().as_deref(), Some("b"));
    assert!(!page.shows("select-item-a"));
    assert_eq!(
        *log.borrow(),
        [("B".to_string(), true), ("B".to_string(), false)]
    );
    editor.update_in(page.cx, |field, w, cx| {
        field.replace_text_in_range(Some(0..1), "no", w, cx)
    });
    page.cx.run_until_parked();
    assert_eq!(api.get_query(), "B");
    assert_eq!(page.highlighted().as_deref(), Some("b"));
}

#[gpui::test]
fn marked_text_keeps_empty_items_until_commit(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler as _;
    let mut page = mount(cx, |select| {
        select
            .items(["Alpha", "Beta", "Gamma"].map(|name| ListItem::new(name, name)))
            .empty_items([ListItem::new("Recent", "Recent")])
            .child(trigger())
            .child(
                SelectContent::new()
                    .w(px(120.))
                    .child(SelectInput::new("Search"))
                    .child(SelectList::new()),
            )
    });
    page.focus_trigger();
    page.press("down");
    let api = page.select.0.instance().unwrap();
    let editor = api.field.borrow().as_ref().unwrap().input.clone();
    editor.update_in(page.cx, |field, w, cx| {
        field.replace_and_mark_text_in_range(None, "が", None, w, cx)
    });
    page.cx.run_until_parked();
    assert_eq!(api.get_query(), "が");
    assert!(page.shows("select-item-Recent"));
    assert_eq!(api.rows().len(), 1);
    editor.update_in(page.cx, |field, w, cx| field.unmark_text(w, cx));
    page.cx.run_until_parked();
    assert!(!page.shows("select-item-Recent"));
    assert!(api.rows().is_empty());
}

#[gpui::test]
async fn select_abort_is_scoped_to_the_open_session_and_can_be_vetoed(cx: &mut TestAppContext) {
    use futures_channel::oneshot::channel;
    let veto = Rc::new(std::cell::Cell::new(true));
    let guard = veto.clone();
    let mut page = mount(cx, move |select| {
        let guard = guard.clone();
        roles(select.on_open_change(move |open, details, _, _| {
            if !open && guard.get() {
                details.cancel();
            }
        }))
    });
    let select = page.select.clone();
    let open = |cx: &mut VisualTestContext, signal| {
        cx.update(|w, cx| {
            select.open(
                ListOpenOptions {
                    signal: Some(signal),
                    ..Default::default()
                },
                w,
                cx,
            )
        })
    };
    let (send, rx) = channel();
    send.send(()).unwrap();
    let aborted = (ChangeReason::Imperative, ChangeSource::Programmatic);
    assert_eq!(open(page.cx, rx).await, aborted);
    assert!(!page.select.is_open());
    let (send, rx) = channel();
    let first = open(page.cx, rx);
    let (next, rx) = channel();
    let second = open(page.cx, rx);
    let (stale, rx) = channel();
    let third = open(page.cx, rx);
    send.send(()).unwrap();
    page.cx.run_until_parked();
    assert!(page.select.is_open());
    veto.set(false);
    next.send(()).unwrap();
    page.cx.run_until_parked();
    assert!(!page.select.is_open());
    assert_eq!(first.await, aborted);
    assert_eq!(second.await, aborted);
    assert_eq!(third.await, aborted);
    page.focus_trigger();
    page.press("down");
    let _ = stale.send(());
    page.cx.run_until_parked();
    assert!(page.select.is_open());
}

#[gpui::test]
fn select_writers_distinguish_no_ops_and_observe_the_lock(cx: &mut TestAppContext) {
    for locked in [false, true] {
        let page = mount(cx, move |select| roles(select.read_only(locked)));
        page.cx.update(|window, cx| {
            let api = page.select.0.instance().unwrap();
            let set = |window: &mut Window, cx: &mut App| {
                api.set_value(vec!["a".into()], Default::default(), window, cx)
            };
            assert_eq!(set(window, cx), !locked);
            assert!(!set(window, cx));
            assert_eq!(api.clear(Default::default(), window, cx), !locked);
            assert!(!api.clear(Default::default(), window, cx));
            assert!(api.set_query("x", Default::default(), window, cx));
            assert!(!api.set_query("x", Default::default(), window, cx));
            if locked {
                for reason in [
                    SelectValueChangeReason::Restore,
                    SelectValueChangeReason::Reset,
                ] {
                    assert_eq!(
                        api.set_value(
                            vec!["a".into()],
                            SelectChangeOptions {
                                reason: Some(reason),
                                event: None
                            },
                            window,
                            cx
                        ),
                        reason == SelectValueChangeReason::Reset
                    );
                }
            }
        });
    }
}

#[gpui::test]
fn select_resolves_focus_after_mount_and_again_when_closing(cx: &mut TestAppContext) {
    let initial = Rc::new(RefCell::new(None::<FocusHandle>));
    let target = initial.clone();
    let after = Rc::new(RefCell::new(None::<FocusHandle>));
    let final_target = after.clone();
    let mut page = mount(cx, move |select| {
        let first = target.clone();
        let last = final_target.clone();
        select.child(trigger()).child(
            SelectContent::new()
                .initial_focus(SelectInitialFocus::Resolve(SelectFocusResolver::new(
                    move |_, _| first.borrow().clone(),
                )))
                .final_focus(SelectFinalFocus::Resolve(SelectFocusResolver::new(
                    move |_, _| last.borrow().clone(),
                )))
                .child(item("a", "Alpha"))
                .child(item("b", "Beta")),
        )
    });
    let api = page.select.0.instance().unwrap();
    let handle = page.cx.update(|_, cx| api.focus_of("item", "b", cx));
    initial.replace(Some(handle.clone()));
    page.focus_trigger();
    page.press("down");
    page.cx
        .update(|window, _| assert!(handle.is_focused(window)));
    after.replace(Some(page.after.clone()));
    page.press("escape");
    page.cx
        .update(|window, _| assert!(page.after.is_focused(window)));
}

#[gpui::test]
fn interrupted_select_motion_reports_only_the_settled_direction(cx: &mut TestAppContext) {
    for reduced in [false, true] {
        cx.update(|cx| cx.set_reduce_motion(reduced));
        let log = Rc::new(RefCell::new(Vec::new()));
        let heard = log.clone();
        let mut page = mount(cx, move |select| {
            let heard = heard.clone();
            select
                .on_open_change_complete(move |open, _, _| heard.borrow_mut().push(open))
                .child(trigger())
                .child(
                    SelectContent::new()
                        .motion(crate::motion::PresenceMotion {
                            duration: Duration::from_millis(150),
                            ..Default::default()
                        })
                        .child(item("viewer", "Viewer")),
                )
        });
        page.focus_trigger();
        page.press("down");
        page.cx.executor().advance_clock(Duration::from_millis(75));
        page.cx.run_until_parked();
        assert_eq!(log.borrow().len(), usize::from(reduced));
        page.press("escape");
        assert_eq!(page.shows("select-content"), !reduced);
        page.press("down");
        page.cx.executor().advance_clock(Duration::from_millis(200));
        page.cx.run_until_parked();
        if reduced {
            assert_eq!(*log.borrow(), [true, false, true]);
        } else {
            assert_eq!(*log.borrow(), [true]);
        }
        page.press("escape");
        page.cx.executor().advance_clock(Duration::from_millis(200));
        page.cx.run_until_parked();
        assert!(!page.shows("select-content"));
        assert_eq!(log.borrow().last(), Some(&false));
    }
}

#[gpui::test]
fn pending_select_restore_keeps_the_latest_owner_write(cx: &mut TestAppContext) {
    use crate::agent::Control;

    #[derive(Clone, Copy, Debug)]
    enum Write {
        None,
        DuringRestore,
        SameKey,
        OtherValue,
        Destroy,
    }

    fn check<M: SelectMode<SharedString> + 'static>(
        cx: &mut TestAppContext,
        build: fn() -> Select<SharedString, M>,
        write: Write,
    ) {
        let select = SelectController::new();
        let controller = select.clone();
        let loaded = Rc::new(std::cell::Cell::new(false));
        let page = loaded.clone();
        let items = || [ListItem::new("One", "One"), ListItem::new("Two", "Two")];
        let (cx, ..) = mount_any(cx, move |_| {
            let owner = controller.clone();
            let root = build()
                .controller(&controller)
                .name("choice")
                .item_to_value(|value| match value.as_ref() {
                    "One" => "1".into(),
                    "Two" => "2".into(),
                    _ => value.clone(),
                })
                .on_value_change(move |_, details, window, cx| {
                    if matches!(write, Write::DuringRestore)
                        && details.reason == ChangeReason::Restore
                    {
                        assert!(owner.set_value(
                            M::read(&[Value::from("One")]),
                            Default::default(),
                            window,
                            cx
                        ));
                    }
                })
                .child(trigger())
                .child(SelectContent::new().child(SelectList::new()));
            if page.get() {
                root.items(items())
            } else {
                root
            }
        });
        let binding =
            cx.update(|window, cx| cx.new(|cx| SelectBinding::new("Item", &select, window, cx)));
        binding
            .update(cx, |view, cx| view.restore(&serde_json::json!(["2"]), cx))
            .unwrap();
        let api = select.0.instance().unwrap();
        if !matches!(write, Write::DuringRestore) {
            assert!(api.get_value()[0].is_restored_key());
        }
        if matches!(write, Write::SameKey | Write::OtherValue) {
            let value = if matches!(write, Write::SameKey) {
                "2"
            } else {
                "One"
            };
            cx.update(|window, cx| {
                assert!(select.set_value(
                    M::read(&[Value::from(value)]),
                    Default::default(),
                    window,
                    cx
                ));
            });
        }
        if matches!(write, Write::Destroy) {
            cx.update(|window, cx| {
                let mut options = (*api.options()).clone();
                options.items = Some(items().into_iter().map(Into::into).collect());
                api.set_options(options.clone());
                let queued = api.clone();
                window.defer(cx, move |window, cx| queued.laid_out(false, window, cx));
                api.destroy();
                api.set_options(options);
            });
            cx.run_until_parked();
        } else {
            loaded.set(true);
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
        }
        if !matches!(write, Write::Destroy) {
            let mut data = crate::foundation::forms::FormData::default();
            crate::foundation::forms::Control::entries(&*api, &mut data);
            let key = if matches!(write, Write::DuringRestore | Write::OtherValue) {
                "1"
            } else {
                "2"
            };
            assert_eq!(
                data.get_all("choice"),
                [&crate::forms::FormValue::Text(key.into())]
            );
        }
        let selection = api.get_value();
        assert_eq!(selection.len(), 1);
        let expected = match write {
            Write::None => "Two",
            Write::SameKey | Write::Destroy => "2",
            Write::OtherValue | Write::DuringRestore => "One",
        };
        assert_eq!(
            selection[0].get::<SharedString>().unwrap(),
            expected,
            "{write:?}"
        );
        assert_eq!(
            selection[0].is_restored_key(),
            matches!(write, Write::Destroy)
        );
    }

    for write in [
        Write::None,
        Write::DuringRestore,
        Write::SameKey,
        Write::OtherValue,
        Write::Destroy,
    ] {
        check(cx, Select::new, write);
        check(cx, || Select::new().multiple(), write);
    }
}

#[gpui::test]
fn saved_object_keys_resolve_in_order_as_select_pages_arrive(cx: &mut TestAppContext) {
    use crate::agent::Control;
    #[derive(Clone, Debug, PartialEq)]
    struct Choice(&'static str, &'static str);
    impl crate::kernel::ItemKey for Choice {
        fn item_key(&self) -> SharedString {
            self.0.into()
        }
    }
    for reset in [false, true] {
        let select = SelectController::<Choice>::new();
        let controller = select.clone();
        let loaded = Rc::new(std::cell::Cell::new(false));
        let page = loaded.clone();
        let (cx, ..) = mount_any(cx, move |_| {
            let option = if page.get() {
                Choice("2", "Second")
            } else {
                Choice("1", "First")
            };
            Select::of::<Choice>()
                .controller(&controller)
                .item_to_value(|v| v.0.into())
                .item_to_label(|v| v.1.into())
                .items([ListItem::new(option.clone(), option.1)])
                .child(trigger())
                .child(SelectContent::new().child(SelectList::new()))
        });
        let binding =
            cx.update(|window, cx| cx.new(|cx| SelectBinding::new("Item", &select, window, cx)));
        binding
            .update(cx, |view, cx| {
                view.restore(&serde_json::json!(["2", "1"]), cx)
            })
            .unwrap();
        assert_eq!(select.get_value(), None);
        assert_eq!(
            binding.read_with(cx, |view, _| view.inspect().value),
            serde_json::json!("2")
        );
        if reset {
            cx.update(|window, cx| select.reset(window, cx));
        }
        loaded.set(true);
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        assert_eq!(
            select.get_value(),
            (!reset).then_some(Choice("2", "Second"))
        );
    }

    for cancel in [false, true] {
        let select = SelectController::<Choice, Multiple>::new();
        let controller = select.clone();
        let loaded = Rc::new(std::cell::Cell::new(false));
        let page = loaded.clone();
        let (cx, ..) = mount_any(cx, move |_| {
            let option = if page.get() {
                Choice("2", "Second")
            } else {
                Choice("1", "First")
            };
            Select::of::<Choice>()
                .multiple()
                .controller(&controller)
                .name("choice")
                .item_to_value(|v| v.0.into())
                .item_to_label(|v| v.1.into())
                .items([ListItem::new(option.clone(), option.1)])
                .on_value_change(move |_, details, _, _| {
                    if cancel && details.reason == ChangeReason::Restore {
                        details.cancel();
                    }
                })
                .child(trigger())
                .child(SelectContent::new().child(SelectList::new()))
        });
        let binding =
            cx.update(|window, cx| cx.new(|cx| SelectBinding::new("Items", &select, window, cx)));
        let result = binding.update(cx, |view, cx| {
            view.restore(&serde_json::json!(["1", "2"]), cx)
        });
        assert_eq!(result.is_err(), cancel);
        if !cancel {
            assert_eq!(select.get_value(), [Choice("1", "First")]);
            assert_eq!(
                binding.read_with(cx, |view, _| view.inspect().value),
                serde_json::json!(["1", "2"])
            );
            let mut data = crate::foundation::forms::FormData::default();
            crate::foundation::forms::Control::entries(&*select.0.instance().unwrap(), &mut data);
            assert_eq!(
                data.get_all("choice")
                    .into_iter()
                    .map(|v| v.as_text().unwrap())
                    .collect::<Vec<_>>(),
                ["1", "2"]
            );
        }
        loaded.set(true);
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        if cancel {
            assert!(select.get_value().is_empty());
        } else {
            assert_eq!(
                select.get_value(),
                [Choice("1", "First"), Choice("2", "Second")]
            );
        }
    }
}

#[gpui::test]
fn scoped_select_items_hear_only_moved_highlights_and_changed_selections(cx: &mut TestAppContext) {
    use crate::kernel::{BaseSlotProps, subscribe};
    let controller = SelectController::<SharedString, Multiple>::new();
    let root = controller.clone();
    let (cx, ..) = mount_any(cx, move |_| {
        Select::new()
            .multiple()
            .controller(&root)
            .child(trigger())
            .child(
                SelectContent::new()
                    .child(item("apple", "Apple"))
                    .child(item("banana", "Banana"))
                    .child(item("grape", "Grape")),
            )
    });
    cx.update(|window, cx| controller.focus(window, cx));
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    let instance = controller.0.instance().unwrap();
    let heard = Rc::new(RefCell::new(Vec::new()));
    let _listeners = cx.update(|_, cx| {
        ["apple", "banana", "grape"].map(|key| {
            let part = instance
                .part::<SelectItemProps, SelectItemState>(
                    "item",
                    BaseSlotProps {
                        id: Some(key.into()),
                    },
                    Rc::new(SelectItemProps {
                        value: key.into(),
                        label: None,
                        disabled: false,
                        index: None,
                        agent_confirm: None,
                        projected: false,
                    }),
                    cx,
                )
                .unwrap();
            let heard = heard.clone();
            subscribe(&part, move |_| heard.borrow_mut().push(key))
        })
    });
    for (key, mut expected) in [
        ("enter", vec!["apple"]),
        ("down", vec!["apple", "banana"]),
        ("enter", vec!["banana"]),
        ("up", vec!["apple", "banana"]),
        ("enter", vec!["apple"]),
    ] {
        cx.simulate_keystrokes(key);
        cx.run_until_parked();
        let mut got = heard.take();
        got.sort_unstable();
        expected.sort_unstable();
        assert_eq!(got, expected, "{key}");
    }
    assert_eq!(controller.get_value(), ["banana"]);
}

#[gpui::test]
fn sheet_blocks_background_presses_but_tab_moves_on_from_the_trigger(cx: &mut TestAppContext) {
    let presses = Log::default();
    let heard = presses.clone();
    let mut page = mount(cx, move |select| {
        beside_a_button(select.presentation(SelectPresentation::Sheet), &heard)
    });
    page.click("select-trigger");
    page.click("button");
    assert!(presses.borrow().is_empty());
    if !page.select.is_open() {
        page.click("select-trigger");
    }
    page.press("tab");
    assert!(!page.select.is_open());
    assert!(page.cx.update(|window, _| page.after.is_focused(window)));
}

#[gpui::test]
fn select_option_subscriptions_follow_filtering_and_single_selection(cx: &mut TestAppContext) {
    use crate::kernel::{BaseSlotProps, subscribe};
    let mut page = mount(cx, |select| {
        select.child(trigger()).child(
            SelectContent::new()
                .child(SelectInput::new("Search"))
                .child(item("apple", "Apple"))
                .child(item("banana", "Banana"))
                .child(item("grape", "Grape").disabled(true))
                .child(item("mango", "Mango")),
        )
    });
    page.focus_trigger();
    page.press("down");
    let instance = page.select.0.instance().unwrap();
    let heard = Rc::new(RefCell::new(Vec::new()));
    let _listeners = page.cx.update(|_, cx| {
        ["apple", "banana", "grape", "mango"].map(|key| {
            let part = instance
                .part::<SelectItemProps, SelectItemState>(
                    "item",
                    BaseSlotProps {
                        id: Some(key.into()),
                    },
                    Rc::new(SelectItemProps {
                        value: key.into(),
                        label: None,
                        disabled: key == "grape",
                        index: None,
                        agent_confirm: None,
                        projected: false,
                    }),
                    cx,
                )
                .unwrap();
            let heard = heard.clone();
            subscribe(&part, move |_| heard.borrow_mut().push(key))
        })
    });

    {
        let _trigger = page.cx.update(|_, cx| {
            let part = instance
                .part::<SelectTriggerProps, SelectTriggerState>(
                    "trigger",
                    BaseSlotProps::default(),
                    Rc::default(),
                    cx,
                )
                .unwrap();
            let heard = heard.clone();
            subscribe(&part, move |_| heard.borrow_mut().push("trigger"))
        });
        for key in ["down", "up"] {
            page.press(key);
            let mut affected = heard.take();
            affected.sort_unstable();
            affected.dedup();
            assert_eq!(affected, ["apple", "banana", "trigger"]);
        }
    }
    let assert_changes = |expected: &[&str]| {
        let mut got = heard.take();
        got.sort_unstable();
        // Like expectNoMissedUpdates, count each affected part once per step.
        got.dedup();
        assert_eq!(got, expected);
    };
    for (query, expected) in [
        ("a", &[][..]),
        ("an", &["apple", "banana", "grape"][..]),
        ("p", &["apple", "banana", "grape", "mango"][..]),
        ("", &["banana", "mango"][..]),
    ] {
        page.cx.update(|window, cx| {
            assert!(page.select.set_query(query, Default::default(), window, cx))
        });
        page.cx.run_until_parked();
        assert_changes(expected);
    }
    for (value, expected) in [
        ("banana", &["banana"][..]),
        ("apple", &["apple", "banana"][..]),
    ] {
        page.cx.update(|window, cx| {
            assert!(
                page.select
                    .set_value(Some(value.into()), Default::default(), window, cx)
            )
        });
        page.cx.run_until_parked();
        assert_changes(expected);
    }
}

#[gpui::test]
fn select_disabled_while_open_returns_focus_to_the_next_stop(cx: &mut TestAppContext) {
    for virtual_focus in [false, true] {
        let disabled = Rc::new(std::cell::Cell::new(false));
        let options = disabled.clone();
        let mut page = mount(cx, move |select| {
            select
                .disabled(options.get())
                .virtual_focus(virtual_focus)
                .child(trigger())
                .child(SelectContent::new().child(item("apple", "Apple")))
        });
        page.focus_trigger();
        page.press("enter");
        assert!(page.select.is_open());
        disabled.set(true);
        page.cx.update(|window, _| window.refresh());
        crate::testing::settle(page.cx);
        assert!(page.select.is_open());

        page.press("escape");
        assert!(!page.select.is_open());
        let after = page.after.clone();
        page.cx
            .update(|window, _| assert!(after.is_focused(window)));
        assert_eq!(
            page.take_log(),
            ["open true trigger-press", "open false escape-key"]
        );
    }
}

#[gpui::test]
fn exiting_select_items_cannot_change_the_value(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_reduce_motion(false));
    let mut page = mount(cx, |select| {
        select.child(trigger()).child(
            SelectContent::new()
                .motion(crate::motion::PresenceMotion {
                    duration: Duration::from_millis(150),
                    ..Default::default()
                })
                .child(item("viewer", "Viewer"))
                .child(item("editor", "Editor")),
        )
    });
    page.focus_trigger();
    page.press("down");
    page.cx.executor().advance_clock(Duration::from_millis(200));
    page.cx.run_until_parked();
    page.press("escape");
    page.cx.executor().advance_clock(Duration::from_millis(75));
    page.cx.run_until_parked();
    assert!(page.shows("select-item-editor"));
    page.take_log();
    page.click("select-item-editor");
    assert_eq!(page.value(), None);
    assert!(page.take_log().is_empty());
}

#[gpui::test]
fn closing_select_from_initial_highlight_cancels_focus_and_open_completion(
    cx: &mut TestAppContext,
) {
    let controller = SelectController::new();
    let control = controller.clone();
    let (cx, _, _, events) = mount_any(cx, move |log| {
        let closer = control.clone();
        let completed = log.clone();
        let resolved = log.clone();
        Select::new()
            .controller(&control)
            .on_highlight(move |value, _, window, cx| {
                if value.is_some() {
                    closer.close(Default::default(), window, cx);
                }
            })
            .on_open_change_complete(move |open, _, _| {
                completed.borrow_mut().push(open.to_string())
            })
            .child(trigger())
            .child(
                SelectContent::new()
                    .initial_focus(SelectInitialFocus::Resolve(SelectFocusResolver::new(
                        move |_, _| {
                            resolved.borrow_mut().push("focus".into());
                            None
                        },
                    )))
                    .with_state(|content, state| {
                        content.when(state.open, |content| {
                            content.child(item("viewer", "Viewer"))
                        })
                    }),
            )
    });
    cx.update(|window, cx| controller.focus(window, cx));
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    assert!(!controller.is_open());
    assert_eq!(*events.borrow(), ["false"]);
}

#[gpui::test]
fn enabling_motion_preserves_a_visible_open_list(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    let mut page = mount(cx, |select| {
        select.child(trigger()).child(
            SelectContent::new()
                .motion(crate::motion::PresenceMotion {
                    duration: Duration::from_millis(150),
                    ..Default::default()
                })
                .child(item("a", "Alpha")),
        )
    });
    page.focus_trigger();
    page.press("down");
    let api = page.select.0.instance().unwrap();
    page.cx.update(|_, cx| {
        assert!(api.is_ready());
        assert_eq!(api.opacity(cx), None);
        cx.set_reduce_motion(false);
        assert_eq!(api.opacity(cx), Some(1.));
    });
}
