use super::select_tests::{FixtureOption as PickerOption, Picker, SelectionChanged};
use super::*;
use crate::{
    forms::{Field, Form, FormControl, FormEntries, FormValue, Violation},
    listbox::{
        Listbox, ListboxActivation, ListboxChangeOptions, ListboxController, ListboxItem,
        ListboxOptions, ListboxValue, create_listbox_controller,
    },
    text::TextInput,
};
use gpui::{EntityInputHandler, VisualTestContext};

fn cities() -> Vec<PickerOption> {
    let mut closed = PickerOption::new("closed", "東京駅");
    closed.disabled = true;
    vec![
        PickerOption::new("east", "東口"),
        closed,
        PickerOption::new("tokyo", "東京"),
        PickerOption::new("kyoto", "京都"),
    ]
}

struct Editor {
    host: Entity<OverlayHost>,
    opener: FocusHandle,
    picker: Entity<Picker>,
    search: Rc<RefCell<Option<Entity<TextInput>>>>,
    _search: Subscription,
    filter: Entity<TextInput>,
    list: Entity<RouteList>,
    save: FocusHandle,
    submissions: Rc<RefCell<Vec<FormEntries>>>,
}

impl Editor {
    fn search(&self) -> Entity<TextInput> {
        self.search
            .borrow()
            .as_ref()
            .expect("mounted search field")
            .clone()
    }

    fn assert_save_focus(&self, cx: &mut VisualTestContext) {
        cx.update(|window, _| assert!(self.save.is_focused(window)));
        #[cfg(debug_assertions)]
        assert!(
            cx.debug_bounds("editor")
                .unwrap()
                .contains(&cx.debug_bounds("save").unwrap().center())
        );
    }
}

fn open_editor(cx: &mut TestAppContext) -> (Editor, &mut VisualTestContext) {
    let (host, cx) = cx.add_window_view(|window, cx| {
        let page = cx.new(|cx| Page {
            focus: cx.focus_handle(),
            presses: Rc::new(Cell::new(0)),
        });
        page.read(cx).focus.clone().focus(window, cx);
        OverlayHost::new(page, window, cx)
    });
    let submissions = Rc::new(RefCell::new(Vec::new()));
    let opener = cx.update(|window, cx| window.focused(cx).unwrap());
    let picker = cx.new(|cx| Picker::new("City", cities(), None, cx).searchable("Search cities"));
    let (filter, list, save) = cx.update(|window, cx| {
        let (filter, list) = route_filter(window, cx);
        let city = cx.new(|cx| Field::new("city", "City", picker.clone(), cx));
        let route = cx.new(|cx| Field::new("route", "Routes", list.clone(), cx));
        let mut form = Form::new();
        form.register(city.clone());
        form.register(route.clone());
        // Handle unconsumed Enter from both the dialog body and its sibling panel.
        let submitted = submissions.clone();
        let owner = host.clone();
        cx.observe_keystrokes(move |event, window, cx| {
            if event.keystroke.key == "enter" && owner.read(cx).top().is_some() {
                submitted
                    .borrow_mut()
                    .push(form.submit(window, cx).unwrap());
            }
        })
        .detach();
        let save = cx.focus_handle().tab_stop(true);
        let button = save.clone();
        let field = filter.clone();
        let dialog = Popup::centered("Editor", gpui::Role::Dialog, move |_, _| {
            div()
                .id("editor")
                .debug_selector(|| "editor".into())
                .w(px(280.))
                .child(
                    div()
                        .id("fields")
                        .debug_selector(|| "fields".into())
                        .max_h(px(250.))
                        .overflow_y_scroll()
                        .child(city.clone())
                        .child(
                            div()
                                .debug_selector(|| "route-filter".into())
                                .child(field.clone()),
                        )
                        .child(route.clone()),
                )
                .child(
                    div()
                        .debug_selector(|| "save".into())
                        .track_focus(&button)
                        .child("Save"),
                )
                .into_any_element()
        });
        host.update(cx, |host, cx| host.open(dialog, window, cx));
        (filter, list, save)
    });
    settle_dialog(cx);
    cx.update(|window, cx| assert!(picker.update(cx, |picker, cx| picker.is_focused(window, cx))));
    let search = Rc::new(RefCell::new(None));
    let observed = search.clone();
    let search_subscription = cx.update(|_, cx| {
        cx.observe_new::<TextInput>(move |_, _, cx| {
            *observed.borrow_mut() = Some(cx.entity());
        })
    });
    (
        Editor {
            host,
            opener,
            picker,
            search,
            _search: search_subscription,
            filter,
            list,
            save,
            submissions,
        },
        cx,
    )
}

fn routes() -> Vec<PickerOption> {
    let mut closed = PickerOption::new("closed", "North depot");
    closed.disabled = true;
    vec![
        PickerOption::new("old", "North terminal"),
        closed,
        PickerOption::new("park", "North park"),
        PickerOption::new("pier", "North pier"),
        PickerOption::new("south", "South pier"),
    ]
}

struct RouteList {
    focus: FocusHandle,
    controller: ListboxController,
    routes: Vec<PickerOption>,
    query: String,
    disabled: bool,
    changes: Rc<RefCell<Vec<usize>>>,
}

impl RouteList {
    fn visible_indices(&self) -> Vec<usize> {
        let query = crate::fold(&self.query);
        self.routes
            .iter()
            .enumerate()
            .filter_map(|(index, option)| {
                crate::fold(&option.label).contains(&query).then_some(index)
            })
            .collect()
    }

    fn set_options(&mut self, routes: Vec<PickerOption>, cx: &mut Context<Self>) {
        self.routes = routes;
        cx.notify();
    }

    fn option_focus_handle(&self, index: usize) -> Option<FocusHandle> {
        self.controller.item_focus(&self.routes.get(index)?.key)
    }

    fn option_key(&self, index: usize) -> Option<&str> {
        Some(&self.routes.get(index)?.key)
    }

    fn selected(&self) -> Option<SharedString> {
        let Some(ListboxValue::Single(Some(value))) = self.controller.get_value() else {
            return None;
        };
        value.get::<SharedString>().cloned()
    }
}

impl Focusable for RouteList {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.controller
            .root_focus()
            .unwrap_or_else(|| self.focus.clone())
    }
}

impl FormControl for RouteList {
    fn form_values(&self) -> Vec<FormValue> {
        if self.disabled {
            Vec::new()
        } else {
            self.selected().map(FormValue::Text).into_iter().collect()
        }
    }

    fn violations(&self) -> Vec<Violation> {
        Vec::new()
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        self.controller.clear(ListboxChangeOptions::default(), cx);
    }

    fn set_field_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        self.disabled = disabled;
        cx.notify();
    }
}

impl Render for RouteList {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let log = self.changes.clone();
        let keys = self
            .routes
            .iter()
            .map(|item| item.key.clone())
            .collect::<Vec<_>>();
        let options = ListboxOptions::default().on_value_change(move |value, _| {
            if let ListboxValue::Single(Some(value)) = value
                && let Some(key) = value.get::<SharedString>()
                && let Some(index) = keys.iter().position(|candidate| candidate == key.as_ref())
            {
                log.borrow_mut().push(index);
            }
        });
        Listbox::with_options(options)
            .id("native-route-list")
            .aria_label("Routes")
            .activation(ListboxActivation::Manual)
            .controller(self.controller.clone())
            .disabled(self.disabled)
            .children(self.visible_indices().into_iter().map(|index| {
                let row = &self.routes[index];
                ListboxItem::new(row.key.clone())
                    .disabled(row.disabled)
                    .w_full()
                    .h(px(32.))
                    .px_2()
                    .flex()
                    .items_center()
                    .child(row.label.clone())
            }))
    }
}

fn route_filter(window: &mut Window, cx: &mut App) -> (Entity<TextInput>, Entity<RouteList>) {
    let filter = cx.new(|cx| TextInput::new("Filter routes", window, cx));
    let list = cx.new(|cx| RouteList {
        focus: cx.focus_handle(),
        controller: create_listbox_controller(),
        routes: routes(),
        query: String::new(),
        disabled: false,
        changes: Rc::new(RefCell::new(Vec::new())),
    });
    let target = list.clone();
    cx.observe(&filter, move |field, cx| {
        let input = field.read(cx);
        if !input.is_composing() {
            let query = input.value().to_owned();
            target.update(cx, |list, cx| {
                list.query = query;
                cx.notify();
            });
        }
    })
    .detach();
    (filter, list)
}

fn mark(input: &Entity<TextInput>, text: &str, cx: &mut VisualTestContext) {
    input.update_in(cx, |field, window, cx| {
        assert!(field.focus_handle(cx).is_focused(window));
        field.replace_and_mark_text_in_range(None, text, None, window, cx);
    });
    cx.run_until_parked();
}

#[gpui::test]
fn candidate_enter_then_option_enter_then_save_are_separate_actions(cx: &mut TestAppContext) {
    let (editor, cx) = open_editor(cx);
    let mut choices = cx.events::<SelectionChanged, _>(&editor.picker);
    cx.simulate_keystrokes("enter");
    mark(&editor.search(), "とう", cx);
    editor.picker.update(cx, |picker, cx| {
        picker.set_options(cities().split_off(1), cx);
    });
    mark(&editor.search(), "東京", cx);
    assert!(
        editor
            .search()
            .read_with(cx, |input, _| input.is_composing())
    );

    // The candidate key arrives while marked. The IME then commits the text.
    cx.simulate_keystrokes("enter");
    assert!(choices.try_recv().is_err());
    assert!(editor.submissions.borrow().is_empty());
    editor.search().update_in(cx, |input, window, cx| {
        assert!(input.focus_handle(cx).is_focused(window));
        input.unmark_text(window, cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.update(|window, cx| {
        let picker = editor.picker.read(cx);
        assert!(picker.is_open());
        assert!(editor.search().focus_handle(cx).is_focused(window));
        assert_eq!(editor.search().read(cx).value(), "東京");
        assert_eq!(picker.query(), "東京");
        assert_eq!(picker.visible_indices(), &[0, 1]);
        assert_eq!(picker.highlighted(), Some(1));
        assert_eq!(picker.selected(), None);
    });
    cx.simulate_keystrokes("enter");
    assert_eq!(choices.try_recv().unwrap().0, Some(1));
    assert!(choices.try_recv().is_err());
    assert!(editor.submissions.borrow().is_empty());
    cx.update(|window, cx| {
        assert!(!editor.picker.read(cx).is_open());
        assert!(
            editor
                .picker
                .update(cx, |picker, cx| picker.is_focused(window, cx))
        );
    });
    cx.simulate_keystrokes("shift-tab");
    editor.assert_save_focus(cx);
    cx.simulate_keystrokes("enter");
    assert_eq!(
        *editor.submissions.borrow(),
        [vec![("city".into(), FormValue::Text("tokyo".into()))]]
    );
}

#[gpui::test]
fn cancelling_a_candidate_keeps_the_previous_filter_after_row_removal(cx: &mut TestAppContext) {
    let (editor, cx) = open_editor(cx);
    let mut choices = cx.events::<SelectionChanged, _>(&editor.picker);
    cx.simulate_keystrokes("enter");
    cx.simulate_keystrokes("東");
    mark(&editor.search(), "きょう", cx);
    editor.picker.update(cx, |picker, cx| {
        // Marked text is observable while the list still matches the earlier 東.
        assert_eq!(picker.query(), "東きょう");
        assert_eq!(picker.visible_indices(), [0, 1, 2]);
        assert_eq!(picker.highlighted(), Some(0));
        picker.set_options(cities().split_off(1), cx);
    });

    // Escape dismisses the candidate. The IME replaces its marked range with nothing.
    cx.simulate_keystrokes("escape");
    assert!(editor.picker.read_with(cx, |picker, _| picker.is_open()));
    editor.search().update_in(cx, |input, window, cx| {
        assert!(input.focus_handle(cx).is_focused(window));
        assert_eq!(input.marked_text_range(window, cx), Some(1..4));
        input.replace_text_in_range(None, "", window, cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.simulate_next_frame(cx));
    cx.update(|window, cx| {
        let input = editor.search().read(cx);
        assert!(input.focus_handle(cx).is_focused(window));
        assert!(!input.is_composing());
        assert_eq!(input.value(), "東");
        let picker = editor.picker.read(cx);
        assert_eq!(picker.query(), "東");
        assert_eq!(picker.visible_indices(), &[0, 1]);
        assert_eq!(picker.highlighted(), Some(1));
        assert_eq!(picker.selected(), None);
    });
    assert!(choices.try_recv().is_err());
    assert!(editor.submissions.borrow().is_empty());
}

#[gpui::test]
fn list_filter_candidate_enter_does_not_submit_and_list_enter_chooses_once(
    cx: &mut TestAppContext,
) {
    let (editor, cx) = open_editor(cx);
    let choices = editor.list.read_with(cx, |list, _| list.changes.clone());
    cx.simulate_keystrokes("tab n o r t h space");
    mark(&editor.filter, "p", cx);
    editor.list.update(cx, |list, cx| {
        assert_eq!(list.visible_indices(), &[0, 1, 2, 3]);
        list.set_options(routes().split_off(1), cx);
    });
    cx.simulate_keystrokes("enter");
    assert!(editor.submissions.borrow().is_empty());
    editor.filter.update_in(cx, |input, window, cx| {
        assert!(input.focus_handle(cx).is_focused(window));
        input.unmark_text(window, cx);
        assert_eq!(input.value(), "north p");
    });
    cx.run_until_parked();
    assert_eq!(
        editor
            .list
            .read_with(cx, |list, _| list.visible_indices().to_vec()),
        [1, 2]
    );
    cx.simulate_keystrokes("tab end");
    #[cfg(debug_assertions)]
    assert_visible_field("listbox-item-pier", cx);
    cx.update(|window, cx| {
        let list = editor.list.read(cx);
        assert!(list.option_focus_handle(2).unwrap().is_focused(window));
        assert_eq!(list.option_key(2), Some("pier"));
        assert!(list.selected().is_none());
    });
    assert!(choices.borrow().is_empty());
    cx.simulate_keystrokes("enter");
    assert_eq!(&*choices.borrow(), &[2]);
    assert!(editor.submissions.borrow().is_empty());
}

#[cfg(debug_assertions)]
fn assert_visible_field(selector: &'static str, cx: &mut VisualTestContext) {
    let position = cx.debug_bounds(selector).unwrap().center();
    assert!(
        cx.debug_bounds("fields").unwrap().contains(&position),
        "{selector}"
    );
}

#[cfg(debug_assertions)]
fn tap(selector: &'static str, cx: &mut VisualTestContext) {
    let position = cx.debug_bounds(selector).unwrap().center();
    crate::testing::tap(cx, position);
    cx.run_until_parked();
}

#[cfg(debug_assertions)]
#[gpui::test]
fn tapping_filtered_rows_after_reorder_submits_the_visible_keys(cx: &mut TestAppContext) {
    let (editor, cx) = open_editor(cx);
    let mut cities_changed = cx.events::<SelectionChanged, _>(&editor.picker);
    let routes_changed = editor.list.read_with(cx, |list, _| list.changes.clone());
    assert_visible_field("select-trigger", cx);
    tap("select-trigger", cx);
    cx.update(|window, cx| window.simulate_next_frame(cx));
    editor.search().update_in(cx, |input, window, cx| {
        input.focus_handle(cx).focus(window, cx)
    });
    cx.simulate_keystrokes("東 z");
    cx.update(|window, cx| {
        let picker = editor.picker.read(cx);
        assert!(editor.search().focus_handle(cx).is_focused(window));
        assert!(picker.visible_indices().is_empty());
        assert_eq!(picker.highlighted(), None);
    });
    cx.simulate_keystrokes("backspace");
    editor.picker.update(cx, |picker, cx| {
        assert_eq!(picker.visible_indices(), &[0, 1, 2]);
        let mut options = cities();
        options.swap(0, 2);
        picker.set_options(options, cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.simulate_next_frame(cx));
    tap("select-item-tokyo", cx);
    assert_eq!(
        cities_changed.try_recv().map(|change| change.0),
        Ok(Some(0)),
        "native Select after tap: open={}, query={:?}, highlighted={:?}, selected={:?}",
        editor.picker.read_with(cx, |picker, _| picker.is_open()),
        editor.picker.read_with(cx, |picker, _| picker.query()),
        editor
            .picker
            .read_with(cx, |picker, _| picker.highlighted()),
        editor.picker.read_with(cx, |picker, _| picker.selected()),
    );
    assert!(cities_changed.try_recv().is_err());
    cx.update(|window, cx| {
        assert!(
            editor
                .picker
                .update(cx, |picker, cx| picker.is_focused(window, cx))
        );
        let picker = editor.picker.read(cx);
        assert_eq!(
            picker.selected().and_then(|i| picker.option_key(i)),
            Some("tokyo")
        );
    });

    assert_visible_field("route-filter", cx);
    tap("route-filter", cx);
    cx.simulate_keystrokes("n o r t h z");
    cx.update(|window, cx| {
        assert!(editor.filter.focus_handle(cx).is_focused(window));
        assert!(editor.list.read(cx).visible_indices().is_empty());
    });
    cx.simulate_keystrokes("backspace");
    editor.list.update(cx, |list, cx| {
        assert_eq!(list.visible_indices(), &[0, 1, 2, 3]);
        let mut options = routes();
        options.swap(0, 3);
        list.set_options(options, cx);
    });
    cx.run_until_parked();
    assert_visible_field("listbox-item-pier", cx);
    tap("listbox-item-pier", cx);
    assert_eq!(&*routes_changed.borrow(), &[0]);
    cx.update(|window, cx| {
        let list = editor.list.read(cx);
        assert!(list.option_focus_handle(0).unwrap().is_focused(window));
        assert_eq!(list.option_key(0), Some("pier"));
    });
    assert!(editor.submissions.borrow().is_empty());
    cx.simulate_keystrokes("tab");
    editor.assert_save_focus(cx);
    cx.simulate_keystrokes("enter");
    assert_eq!(
        *editor.submissions.borrow(),
        [vec![
            ("city".into(), FormValue::Text("tokyo".into())),
            ("route".into(), FormValue::Text("pier".into())),
        ]]
    );
}

#[gpui::test]
fn search_reports_the_highlight_without_moving_focus_or_selecting(cx: &mut TestAppContext) {
    let (editor, cx) = open_editor(cx);
    cx.simulate_accessibility_activation();
    for (keys, label) in [("enter 東", "東口"), ("down", "東京")] {
        cx.simulate_keystrokes(keys);
        let json = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
        let tree: serde_json::Value = serde_json::from_str(&json).unwrap();
        let nodes = tree["nodes"].as_object().unwrap();
        let statuses: Vec<_> = nodes
            .values()
            .map(|node| &node["aria"])
            .filter(|aria| aria["role"] == "Status")
            .map(|aria| aria["label"].as_str().unwrap())
            .collect();
        assert_eq!(statuses, [label]);
        assert!(nodes.values().any(|node| {
            let aria = &node["aria"];
            aria["role"] == "ListBoxOption" && aria["label"] == label && aria["selected"] == false
        }));
        cx.update(|window, cx| assert!(editor.search().focus_handle(cx).is_focused(window)));
    }
}

#[gpui::test]
fn dialog_tabs_from_filtered_controls_and_escape_restores_each_opener(cx: &mut TestAppContext) {
    let (editor, cx) = open_editor(cx);
    cx.simulate_accessibility_activation();
    cx.simulate_keystrokes("enter 東");
    cx.update(|window, cx| assert!(editor.search().focus_handle(cx).is_focused(window)));
    cx.simulate_keystrokes("tab");
    cx.update(|window, cx| {
        assert!(!editor.picker.read(cx).is_open());
        assert!(editor.filter.focus_handle(cx).is_focused(window));
    });
    cx.simulate_keystrokes("n o r t h tab home");
    editor.list.update_in(cx, |list, window, cx| {
        assert!(list.option_focus_handle(0).unwrap().is_focused(window));
        list.set_options(routes().split_off(1), cx);
    });
    settle_dialog(cx);
    cx.update(|window, cx| assert!(editor.list.focus_handle(cx).is_focused(window)));
    cx.simulate_keystrokes("shift-tab");
    cx.update(|window, cx| assert!(editor.filter.focus_handle(cx).is_focused(window)));
    cx.simulate_keystrokes("shift-tab enter 東 shift-tab");
    assert!(!editor.picker.read_with(cx, |picker, _| picker.is_open()));
    editor.assert_save_focus(cx);
    cx.simulate_keystrokes("tab enter 東 escape");
    #[cfg(debug_assertions)]
    assert_visible_field("select-trigger", cx);
    cx.update(|window, cx| {
        assert!(!editor.picker.read(cx).is_open());
        assert!(
            editor
                .picker
                .update(cx, |picker, cx| picker.is_focused(window, cx))
        );
        assert!(editor.host.read(cx).top().is_some());
    });
    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| {
        assert_eq!(editor.host.read(cx).top(), None);
        assert!(editor.opener.is_focused(window));
    });
    assert!(editor.submissions.borrow().is_empty());
}

#[gpui::test]
fn cancelling_list_filter_composition_keeps_the_dialog_and_filter_focus(cx: &mut TestAppContext) {
    let (editor, cx) = open_editor(cx);
    let choices = editor.list.read_with(cx, |list, _| list.changes.clone());
    cx.simulate_keystrokes("tab n o r t h");
    mark(&editor.filter, " east", cx);
    editor
        .list
        .update(cx, |list, cx| list.set_options(routes().split_off(1), cx));
    cx.simulate_keystrokes("escape");
    editor.filter.update_in(cx, |input, window, cx| {
        assert!(input.focus_handle(cx).is_focused(window));
        assert!(input.is_composing());
        input.replace_text_in_range(None, "", window, cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        assert!(editor.host.read(cx).top().is_some());
        let filter = editor.filter.read(cx);
        assert!(filter.focus_handle(cx).is_focused(window));
        assert!(!filter.is_composing());
        assert_eq!(filter.value(), "north");
        assert_eq!(editor.list.read(cx).visible_indices(), &[0, 1, 2]);
    });
    assert!(choices.borrow().is_empty());
    assert!(editor.submissions.borrow().is_empty());
}
