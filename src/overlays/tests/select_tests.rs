use super::*;
use gpui::VisualTestContext;
#[cfg(debug_assertions)]
use gpui::{ScrollDelta, ScrollSource, TouchPhase};
use serde_json::Value;

use crate::{
    lists::{ListData, ListEntry, ListItem},
    select::{
        Multiple, Select, SelectContent, SelectController, SelectDetails, SelectGroup,
        SelectGroupLabel, SelectInput, SelectItem, SelectLabel, SelectList, SelectSelectAll,
        SelectStatus, SelectTrigger, SelectValue,
    },
};

#[derive(Clone)]
pub(super) struct FixtureOption {
    pub key: SharedString,
    pub label: SharedString,
    pub disabled: bool,
}

impl FixtureOption {
    pub(super) fn new(key: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            disabled: false,
        }
    }
}

#[derive(Debug, Clone)]
pub(super) struct SelectionChanged(pub Option<usize>);
type OptionLog = Rc<RefCell<Option<SharedString>>>;
type OpenHandler = Rc<dyn Fn(bool, &mut SelectDetails, &mut App)>;

pub(super) struct Picker {
    label: SharedString,
    options: Vec<FixtureOption>,
    controller: SelectController,
    multi_controller: SelectController<SharedString, Multiple>,
    multiple: bool,
    search: Option<SharedString>,
    select_all: bool,
    grouped: bool,
    disabled: bool,
    initial: Option<SharedString>,
    open: Option<bool>,
    on_open: Option<OpenHandler>,
    highlighted: OptionLog,
    fallback: FocusHandle,
}

impl EventEmitter<SelectionChanged> for Picker {}

impl Picker {
    pub(super) fn new(
        label: impl Into<SharedString>,
        options: Vec<FixtureOption>,
        selected: Option<usize>,
        cx: &mut Context<Self>,
    ) -> Self {
        let initial = selected
            .and_then(|i| options.get(i))
            .map(|row| row.key.clone());
        Self {
            label: label.into(),
            options,
            controller: SelectController::new(),
            multi_controller: SelectController::new(),
            multiple: false,
            search: None,
            select_all: false,
            grouped: false,
            disabled: false,
            initial,
            open: None,
            on_open: None,
            highlighted: Default::default(),
            fallback: cx.focus_handle(),
        }
    }

    pub(super) fn searchable(mut self, label: impl Into<SharedString>) -> Self {
        self.search = Some(label.into());
        self
    }

    pub(super) fn query(&self) -> SharedString {
        if self.multiple {
            self.multi_controller.get_query()
        } else {
            self.controller.get_query()
        }
    }

    pub(super) fn is_open(&self) -> bool {
        if self.multiple {
            self.multi_controller.is_open()
        } else {
            self.controller.is_open()
        }
    }

    pub(super) fn focus(&self, window: &mut Window, cx: &mut App) {
        if self.multiple {
            self.multi_controller.focus(window, cx);
        } else {
            self.controller.focus(window, cx);
        }
    }

    pub(super) fn is_focused(&self, window: &Window, cx: &mut App) -> bool {
        if self.multiple {
            self.multi_controller.trigger_focused(window, cx)
        } else {
            self.controller.trigger_focused(window, cx)
        }
    }

    fn row_focus(&self, label: &str) -> FocusHandle {
        let focus = if self.multiple {
            self.multi_controller.row_focus_for_test(label)
        } else {
            self.controller.row_focus_for_test(label)
        };
        focus.unwrap_or_else(|| panic!("mounted Select row {label}"))
    }

    pub(super) fn selected(&self) -> Option<usize> {
        let key = self.controller.get_value()?;
        self.options.iter().position(|option| option.key == key)
    }

    pub(super) fn highlighted(&self) -> Option<usize> {
        let key = self.highlighted.borrow();
        self.options
            .iter()
            .position(|option| Some(&option.key) == key.as_ref())
    }

    pub(super) fn visible_indices(&self) -> Vec<usize> {
        let keys = if self.multiple {
            self.multi_controller.option_keys_for_test()
        } else {
            self.controller.option_keys_for_test()
        };
        keys.iter()
            .filter_map(|key| self.options.iter().position(|option| &option.key == key))
            .collect()
    }

    pub(super) fn option_key(&self, index: usize) -> Option<&str> {
        Some(&self.options.get(index)?.key)
    }

    fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        self.disabled = disabled;
        cx.notify();
    }

    pub(super) fn set_options(&mut self, options: Vec<FixtureOption>, cx: &mut Context<Self>) {
        self.options = options;
        cx.notify();
    }

    fn set_open(&mut self, open: bool, _: &mut Window, cx: &mut Context<Self>) {
        self.open = Some(open);
        cx.notify();
    }

    fn configure<M: 'static>(&self, root: Select<SharedString, M>) -> Select<SharedString, M> {
        let rows = self
            .options
            .iter()
            .map(|option| ListItem {
                value: option.key.clone().into(),
                label: option.label.clone(),
                keywords: Vec::new(),
                disabled: option.disabled,
            })
            .collect::<Vec<_>>();
        let data: ListData = if self.grouped {
            vec![ListEntry::Group {
                label: "Seasonal".into(),
                items: rows,
            }]
            .into()
        } else {
            rows.into_iter()
                .map(ListEntry::Item)
                .collect::<Vec<_>>()
                .into()
        };
        let requests = self.on_open.clone();
        let heard = self.highlighted.clone();
        let mut root = root
            .items(data.iter().cloned())
            .disabled(self.disabled)
            .placeholder(self.label.clone())
            .on_open_change(move |open, details, _, cx| {
                if let Some(requests) = &requests {
                    requests(open, details, cx);
                }
            })
            .on_highlight(move |value, _, _, _| {
                heard.replace(value.and_then(|value| value.get::<SharedString>()).cloned());
            });
        if let Some(open) = self.open {
            root = root.open(open);
        }
        let all = self.select_all;
        let grouped = self.grouped;
        let list = SelectList::new().with_state(move |list, state| {
            let item = |entry: &ListItem| {
                SelectItem::new(entry.value.clone())
                    .disabled(entry.disabled)
                    .min_w(px(148.))
                    .h(px(30.))
                    .child(entry.label.clone())
            };
            let mut list = list;
            if let Some(entries) = &state.items {
                for entry in entries.iter() {
                    match entry {
                        ListEntry::Item(entry) => list = list.child(item(entry)),
                        ListEntry::Group { label, items } => {
                            let group = SelectGroup::new()
                                .child(SelectGroupLabel::new().child(label.clone()))
                                .when(grouped && all, |group| {
                                    group.child(
                                        SelectSelectAll::new()
                                            .h(px(28.))
                                            .child("Select all in Seasonal"),
                                    )
                                })
                                .children(items.iter().map(item));
                            list = list.child(group);
                        }
                        ListEntry::Separator => {}
                    }
                }
            }
            list
        });
        let input = self.search.clone();
        let status_key = self.highlighted.clone();
        let status_options = self.options.clone();
        let trigger_label = self.label.clone();
        let content_label = self.label.clone();
        root.child(
            SelectLabel::new()
                .h(px(0.))
                .overflow_hidden()
                .child(trigger_label),
        )
        .child(
            SelectTrigger::new()
                .w_full()
                .h(px(36.))
                .debug_selector(|| "select-trigger".into())
                .child(SelectValue::new()),
        )
        .child(
            SelectContent::new()
                .aria_label(content_label)
                .min_w(px(160.))
                .py_1()
                .max_h(px(176.))
                .when_some(input, |content, label| {
                    content.child(
                        SelectInput::new(label)
                            .h(px(28.))
                            .debug_selector(|| "picker-search".into()),
                    )
                })
                .when(all, |content| {
                    content.child(SelectSelectAll::new().h(px(28.)).child("Select all"))
                })
                .child(list)
                .when(self.search.is_some(), |content| {
                    content.child(SelectStatus::new().with_state(move |status, _| {
                        let key = status_key.borrow();
                        let label = status_options
                            .iter()
                            .find(|row| Some(&row.key) == key.as_ref())
                            .map(|row| row.label.clone())
                            .unwrap_or_default();
                        status.aria_label(label)
                    }))
                }),
        )
    }
}

impl Render for Picker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.multiple {
            self.configure(Select::new().multiple().controller(&self.multi_controller))
                .into_any_element()
        } else {
            let owner = cx.weak_entity();
            self.configure(
                Select::new()
                    .controller(&self.controller)
                    .default_value(self.initial.clone())
                    .on_value_change(move |value, _, _, cx| {
                        _ = owner.update(cx, |picker, cx| {
                            let index = value.as_ref().and_then(|value| {
                                picker
                                    .options
                                    .iter()
                                    .position(|option| &option.key == value)
                            });
                            cx.emit(SelectionChanged(index));
                        });
                    }),
            )
            .into_any_element()
        }
    }
}

impl Focusable for Picker {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.fallback.clone()
    }
}

impl crate::forms::FormControl for Picker {
    fn form_values(&self) -> Vec<crate::forms::FormValue> {
        self.controller
            .get_value()
            .filter(|_| !self.disabled)
            .map(crate::forms::FormValue::Text)
            .into_iter()
            .collect()
    }
    fn violations(&self) -> Vec<crate::forms::Violation> {
        Vec::new()
    }
    fn reset(&mut self, _: &mut Context<Self>) {}
    fn set_field_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        self.disabled = disabled;
        cx.notify();
    }
    fn on_label_press(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus(window, cx);
    }
}

fn fruit(_: &mut Window, cx: &mut Context<Picker>) -> Picker {
    Picker::new(
        "Fruit",
        vec![
            FixtureOption::new("pear", "Pear"),
            FixtureOption::new("plum", "Plum"),
        ],
        None,
        cx,
    )
}

fn assert_fruit_tree(cx: &mut VisualTestContext, value: &str, options: &[&str]) -> Value {
    fn visit<'a>(
        tree: &'a Value,
        id: &str,
        editor: bool,
        list: bool,
        values: &mut Vec<&'a str>,
        rows: &mut Vec<&'a str>,
    ) {
        let node = &tree["nodes"][id];
        let aria = &node["aria"];
        let label = aria["label"].as_str().unwrap_or_default();
        let role = aria["role"].as_str().unwrap_or_default();
        let editor = editor || (role == "Dialog" && label == "Editor");
        let list = list || (role == "ListBox" && label == "Fruit");
        match role {
            "ComboBox" if label == "Fruit" => {
                assert!(editor, "Fruit trigger is outside Editor");
                values.push(
                    aria["value"]
                        .as_str()
                        .or_else(|| aria["placeholder"].as_str())
                        .unwrap(),
                );
            }
            "ListBox" => assert!(editor && list, "Fruit list is outside Editor: {tree}"),
            "ListBoxOption" => {
                assert!(editor && list);
                if !label.starts_with("Select all") {
                    rows.push(label);
                }
            }
            _ => {}
        }
        for child in node["children"].as_array().into_iter().flatten() {
            visit(tree, child.as_str().unwrap(), editor, list, values, rows);
        }
    }
    let json = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
    let tree: Value = serde_json::from_str(&json).unwrap();
    let (mut values, mut rows) = (Vec::new(), Vec::new());
    visit(
        &tree,
        tree["root"].as_str().unwrap(),
        false,
        false,
        &mut values,
        &mut rows,
    );
    assert_eq!(values, [value]);
    assert_eq!(rows, options);
    tree
}

fn assert_focused_label(tree: &Value, label: &str) {
    let focused = tree["gpui_focus"]
        .as_str()
        .unwrap_or_else(|| panic!("expected focus on {label} in {tree}"));
    assert_eq!(tree["nodes"][focused]["aria"]["label"], label, "{tree}");
}

#[cfg(debug_assertions)]
#[gpui::test]
fn scrollable_dialog_select_options_belong_to_editor_and_receive_clicks_outside(
    cx: &mut TestAppContext,
) {
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    cx.update(|window, _| window.activate_window());
    let background = cx.update(|_, cx| {
        let page = cx.new(|cx| {
            Picker::new(
                "Background",
                vec![
                    FixtureOption::new("red", "Red"),
                    FixtureOption::new("blue", "Blue"),
                ],
                Some(1),
                cx,
            )
        });
        host.update(cx, |host, cx| host.set_page(page.clone(), cx));
        page
    });
    let changes = Rc::new(RefCell::new(Vec::new()));
    let (id, dialog, picker) = cx.update(|window, cx| {
        let picker = cx.new(|cx| fruit(window, cx));
        let observed = changes.clone();
        cx.subscribe(&picker, move |_, change: &SelectionChanged, _| {
            observed.borrow_mut().push(change.0)
        })
        .detach();
        let child = picker.clone();
        let (id, dialog) = host.update(cx, |host, cx| {
            host.open(
                Popup::centered("Editor", gpui::Role::Dialog, move |_, _| {
                    div()
                        .id("scroll")
                        .overflow_y_scroll()
                        .w(px(200.))
                        .h(px(80.))
                        .child(div().h(px(100.)))
                        .child(div().debug_selector(|| "fruit".into()).child(child.clone()))
                        .into_any_element()
                }),
                window,
                cx,
            )
        });
        (id, dialog, picker)
    });
    cx.simulate_accessibility_activation();
    let bounds = dialog.read_with(cx, |d, _| d.mounted.as_ref().unwrap().bounds.get().unwrap());
    let before = cx.debug_bounds("fruit").unwrap().top();
    cx.simulate_event(ScrollEvent {
        position: bounds.center(),
        delta: ScrollDelta::Pixels(point(px(0.), px(-100.))),
        modifiers: Modifiers::default(),
        touch_phase: TouchPhase::Moved,
        source: ScrollSource::Pointer,
    });
    cx.run_until_parked();
    let trigger = cx.debug_bounds("fruit").unwrap();
    assert!(trigger.top() < before);
    assert_fruit_tree(cx, "Fruit", &[]);
    cx.simulate_click(trigger.center(), Modifiers::default());
    assert_fruit_tree(cx, "Fruit", &["Pear", "Plum"]);
    let row = cx.debug_bounds("select-item-pear").unwrap();
    cx.simulate_click(
        point(row.center().x, row.top() - px(2.)),
        Modifiers::default(),
    );
    assert!(picker.read_with(cx, |s, _| s.is_open()));
    cx.simulate_keystrokes("escape");
    assert_eq!(host.read_with(cx, |h, _| h.top()), Some(id));
    assert_fruit_tree(cx, "Fruit", &[]);
    cx.update(|window, cx| assert!(picker.update(cx, |picker, cx| picker.is_focused(window, cx))));
    cx.simulate_click(trigger.center(), Modifiers::default());
    assert_fruit_tree(cx, "Fruit", &["Pear", "Plum"]);
    let pear = cx.debug_bounds("select-item-pear").unwrap().center();
    let plum = cx.debug_bounds("select-item-plum").unwrap();
    let viewport = cx.update(|window, _| window.viewport_size());
    assert!(pear.y > trigger.bottom() && !bounds.contains(&pear));
    assert!(plum.bottom() <= viewport.height && plum.right() <= viewport.width);
    cx.simulate_click(pear, Modifiers::default());
    assert_eq!(*changes.borrow(), [Some(0)]);
    assert_eq!(picker.read_with(cx, |s, _| s.selected()), Some(0));
    assert_eq!(background.read_with(cx, |s, _| s.selected()), Some(1));
    assert_eq!(host.read_with(cx, |h, _| h.top()), Some(id));
    assert_fruit_tree(cx, "Pear", &[]);
}

fn open_picker_dialog(
    host: &Entity<OverlayHost>,
    picker: &Entity<Picker>,
    modality: Modality,
    cx: &mut VisualTestContext,
) {
    cx.update(|window, cx| {
        let control = picker.clone();
        host.update(cx, |host, cx| {
            host.open(
                Popup::centered("Editor", gpui::Role::Dialog, move |_, _| {
                    div().w(px(200.)).child(control.clone()).into_any_element()
                })
                .modality(modality),
                window,
                cx,
            );
        });
    });
    settle_dialog(cx);
    if modality != Modality::Modal {
        picker.update_in(cx, |picker, window, cx| picker.focus(window, cx));
    }
}

#[gpui::test]
fn only_searchable_select_wraps_to_its_trigger_when_search_closes(cx: &mut TestAppContext) {
    for modality in [Modality::Modal, Modality::NonModal] {
        let (host, cx) = cx.add_window_view(OverlayHost::empty);
        cx.update(|window, _| window.activate_window());
        let picker =
            cx.update(|window, cx| cx.new(|cx| fruit(window, cx).searchable("Search fruit")));
        open_picker_dialog(&host, &picker, modality, cx);
        for key in ["tab", "shift-tab"] {
            cx.simulate_keystrokes("enter p l");
            assert_eq!(picker.read_with(cx, |s, _| s.query().to_owned()), "pl");
            cx.simulate_keystrokes(key);
            cx.update(|window, cx| {
                assert!(
                    picker.update(cx, |picker, cx| picker.is_focused(window, cx)),
                    "{modality:?} {key}"
                )
            });
            assert!(!picker.read_with(cx, |s, _| s.is_open()));
        }
    }
}

fn open_between_neighbors(
    host: &Entity<OverlayHost>,
    picker: &Entity<Picker>,
    cx: &mut VisualTestContext,
) -> (FocusHandle, FocusHandle) {
    let neighbors = cx.update(|window, cx| {
        let before = cx.focus_handle().tab_stop(true);
        let after = cx.focus_handle().tab_stop(true);
        let controls = (before.clone(), picker.clone(), after.clone());
        host.update(cx, |host, cx| {
            host.open(
                Popup::centered("Editor", gpui::Role::Dialog, move |_, _| {
                    div()
                        .w(px(200.))
                        .child(div().track_focus(&controls.0).child("Before"))
                        .child(controls.1.clone())
                        .child(div().track_focus(&controls.2).child("After"))
                        .into_any_element()
                }),
                window,
                cx,
            );
        });
        (before, after)
    });
    settle_dialog(cx);
    neighbors
}

#[gpui::test]
fn dialog_tabs_from_search_and_select_all_follow_the_trigger_after_filtering(
    cx: &mut TestAppContext,
) {
    let (host, cx) = cx.add_window_view(OverlayHost::empty);
    cx.update(|window, _| window.activate_window());
    let picker = cx.update(|window, cx| {
        cx.new(|cx| {
            let mut picker = fruit(window, cx);
            picker.multiple = true;
            picker.select_all = true;
            picker
        })
    });
    let (before, after) = open_between_neighbors(&host, &picker, cx);
    cx.simulate_accessibility_activation();
    for (key, target) in [("tab", &after), ("shift-tab", &before)] {
        picker.update_in(cx, |picker, window, cx| picker.focus(window, cx));
        cx.simulate_keystrokes("enter");
        picker.update_in(cx, |picker, window, cx| {
            picker.row_focus("Select all").focus(window, cx)
        });
        let tree = assert_fruit_tree(cx, "Fruit", &["Pear", "Plum"]);
        assert_focused_label(&tree, "Select all");
        cx.simulate_keystrokes(key);
        cx.update(|window, _| assert!(target.is_focused(window), "{key} from Select all"));
        assert!(!picker.read_with(cx, |s, _| s.is_open()));
    }
    picker.update(cx, |s, cx| {
        s.select_all = false;
        s.search = Some("Search fruit".into());
        cx.notify();
    });
    for (key, target) in [("tab", &after), ("shift-tab", &before)] {
        picker.update_in(cx, |picker, window, cx| picker.focus(window, cx));
        cx.simulate_keystrokes("enter p l");
        assert_fruit_tree(cx, "Fruit", &["Plum"]);
        cx.simulate_keystrokes(key);
        cx.update(|window, _| assert!(target.is_focused(window), "{key} from search"));
        assert!(!picker.read_with(cx, |s, _| s.is_open()));
    }
    picker.update(cx, |s, cx| {
        s.select_all = true;
        s.grouped = true;
        cx.notify();
    });
    for (key, target) in [("tab", &after), ("shift-tab", &before)] {
        picker.update_in(cx, |picker, window, cx| picker.focus(window, cx));
        let keys = if key == "shift-tab" {
            "enter p l u"
        } else {
            "enter p l"
        };
        cx.simulate_keystrokes(keys);
        for label in ["Select all", "Select all in Seasonal"] {
            picker.update_in(cx, |picker, window, cx| {
                picker.row_focus(label).focus(window, cx)
            });
            let tree = assert_fruit_tree(cx, "Fruit", &["Plum"]);
            assert_focused_label(&tree, label);
        }
        if key == "shift-tab" {
            assert_eq!(picker.read_with(cx, |s, _| s.query()), "plu");
        }
        cx.simulate_keystrokes(key);
        cx.update(|window, _| assert!(target.is_focused(window), "{key} from panel"));
        assert!(!picker.read_with(cx, |s, _| s.is_open()));
    }
}

#[gpui::test]
fn escape_restores_select_then_dialog_openers_after_reopening(cx: &mut TestAppContext) {
    let (host, cx) = cx.add_window_view(|window, cx| {
        let page = cx.new(|cx| Page {
            focus: cx.focus_handle(),
            presses: Rc::new(Cell::new(0)),
        });
        page.read(cx).focus.clone().focus(window, cx);
        OverlayHost::new(page, window, cx)
    });
    cx.update(|window, _| window.activate_window());
    let (original, parent, opener, picker) = cx.update(|window, cx| {
        let original = window.focused(cx).unwrap();
        let opener = cx.focus_handle().tab_stop(true);
        let button = opener.clone();
        let parent = host.update(cx, |host, cx| {
            host.open(
                Popup::centered("Settings", gpui::Role::Dialog, move |_, _| {
                    div().track_focus(&button).child("Edit").into_any_element()
                }),
                window,
                cx,
            )
            .0
        });
        (original, parent, opener, cx.new(|cx| fruit(window, cx)))
    });
    settle_dialog(cx);
    cx.simulate_accessibility_activation();
    for _ in 0..2 {
        let child = cx.update(|window, cx| {
            assert!(opener.is_focused(window));
            let control = picker.clone();
            host.update(cx, |host, cx| {
                host.open_child(
                    parent,
                    Popup::centered("Editor", gpui::Role::Dialog, move |_, _| {
                        div().w(px(200.)).child(control.clone()).into_any_element()
                    }),
                    window,
                    cx,
                )
                .unwrap()
                .0
            })
        });
        settle_dialog(cx);
        cx.update(|window, cx| {
            assert!(picker.update(cx, |picker, cx| picker.is_focused(window, cx)))
        });
        cx.simulate_keystrokes("tab");
        cx.update(|window, cx| {
            assert!(picker.update(cx, |picker, cx| picker.is_focused(window, cx)))
        });
        cx.simulate_keystrokes("shift-tab");
        cx.update(|window, cx| {
            assert!(picker.update(cx, |picker, cx| picker.is_focused(window, cx)))
        });
        for key in ["tab", "shift-tab"] {
            cx.simulate_keystrokes("enter");
            assert_fruit_tree(cx, "Fruit", &["Pear", "Plum"]);
            cx.simulate_keystrokes(key);
            assert_fruit_tree(cx, "Fruit", &[]);
            cx.update(|window, cx| {
                assert!(
                    picker.update(cx, |picker, cx| picker.is_focused(window, cx)),
                    "{key}"
                )
            });
        }
        cx.simulate_keystrokes("enter down");
        let tree = assert_fruit_tree(cx, "Fruit", &["Pear", "Plum"]);
        assert_focused_label(&tree, "Plum");
        cx.simulate_keystrokes("escape");
        assert_eq!(host.read_with(cx, |h, _| h.top()), Some(child));
        assert_fruit_tree(cx, "Fruit", &[]);
        cx.update(|window, cx| {
            assert!(picker.update(cx, |picker, cx| picker.is_focused(window, cx)))
        });
        cx.simulate_keystrokes("escape");
        assert_eq!(host.read_with(cx, |h, _| h.top()), Some(parent));
        cx.update(|window, _| assert!(opener.is_focused(window)));
    }
    cx.simulate_keystrokes("escape");
    assert_eq!(host.read_with(cx, |h, _| h.top()), None);
    cx.update(|window, _| assert!(original.is_focused(window)));
}

struct BackgroundStops(Vec<FocusHandle>);

impl Render for BackgroundStops {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().children(
            self.0
                .iter()
                .map(|stop| div().track_focus(stop).child("Page")),
        )
    }
}

#[gpui::test]
fn dialog_tabs_wrap_from_open_selects_with_many_background_stops(cx: &mut TestAppContext) {
    let (host, cx) = cx.add_window_view(|window, cx| {
        let page = cx.new(|cx| {
            BackgroundStops((0..128).map(|_| cx.focus_handle().tab_stop(true)).collect())
        });
        page.read(cx).0[0].clone().focus(window, cx);
        OverlayHost::new(page, window, cx)
    });
    cx.update(|window, _| window.activate_window());
    let (first, last) = cx.update(|window, cx| {
        let first = cx.new(|cx| fruit(window, cx));
        let last =
            cx.new(|cx| Picker::new("Colour", vec![FixtureOption::new("red", "Red")], None, cx));
        let controls = [first.clone(), last.clone()];
        host.update(cx, |host, cx| {
            host.open(
                Popup::centered("Editor", gpui::Role::Dialog, move |_, _| {
                    div()
                        .w(px(200.))
                        .children(controls.clone())
                        .into_any_element()
                }),
                window,
                cx,
            );
        });
        (first, last)
    });
    settle_dialog(cx);
    for (key, target) in [
        ("tab", &last),
        ("tab", &first),
        ("shift-tab", &last),
        ("shift-tab", &first),
    ] {
        cx.simulate_keystrokes(key);
        cx.update(|window, cx| {
            assert!(
                target.update(cx, |picker, cx| picker.is_focused(window, cx)),
                "{key}"
            )
        });
    }
    for (from, key, target) in [(&first, "shift-tab", &last), (&last, "tab", &first)] {
        cx.simulate_keystrokes("enter");
        assert!(from.read_with(cx, |s, _| s.is_open()));
        cx.simulate_keystrokes(key);
        cx.update(|window, cx| {
            assert!(!from.read(cx).is_open());
            assert!(
                target.update(cx, |picker, cx| picker.is_focused(window, cx)),
                "{key} from open Select"
            );
        });
    }

    cx.simulate_keystrokes("enter down");
    assert!(first.read_with(cx, |s, _| s.is_open()));
    last.update_in(cx, |picker, window, cx| picker.focus(window, cx));
    settle_dialog(cx);
    cx.update(|window, cx| assert!(last.update(cx, |picker, cx| picker.is_focused(window, cx))));
    assert!(
        !first.read_with(cx, |s, _| s.is_open()),
        "moving focus to a different control must dismiss Fruit"
    );
    cx.simulate_keystrokes("escape");
    let empty = cx.update(|window, cx| {
        first.update(cx, |picker, cx| picker.set_disabled(true, cx));
        host.update(cx, |host, cx| {
            host.open(
                Popup::centered("Unavailable", gpui::Role::Dialog, move |_, _| {
                    div().w(px(200.)).child(first.clone()).into_any_element()
                }),
                window,
                cx,
            )
            .1
        })
    });
    settle_dialog(cx);
    for key in ["tab", "tab", "shift-tab", "shift-tab"] {
        cx.simulate_keystrokes(key);
        cx.update(|window, cx| {
            assert!(
                empty.read(cx).focus_handle(cx).is_focused(window),
                "{key} with no enabled controls"
            )
        });
    }
}

#[gpui::test]
fn forward_tab_skips_the_closing_panel_in_non_trapping_dialogs(cx: &mut TestAppContext) {
    for modality in [Modality::NonModal, Modality::Pointer] {
        for (search, select_all) in [(false, false), (true, false), (false, true), (true, true)] {
            let page_stop = cx.update(|cx| cx.focus_handle().tab_stop(true));
            let (host, cx) = cx.add_window_view(|window, cx| {
                let page = cx.new(|_| BackgroundStops(vec![page_stop.clone()]));
                OverlayHost::new(page, window, cx)
            });
            cx.update(|window, _| window.activate_window());
            let picker = cx.update(|window, cx| {
                cx.new(|cx| {
                    let mut picker = fruit(window, cx);
                    picker.multiple = select_all;
                    if search {
                        picker.search = Some("Search fruit".into());
                    }
                    picker.select_all = select_all;
                    picker
                })
            });
            open_picker_dialog(&host, &picker, modality, cx);
            cx.simulate_keystrokes("enter");
            if select_all {
                picker.update_in(cx, |picker, window, cx| {
                    picker.row_focus("Select all").focus(window, cx)
                });
            }
            assert!(picker.read_with(cx, |s, _| s.is_open()));
            cx.simulate_keystrokes("tab");
            settle_dialog(cx);
            assert!(!picker.read_with(cx, |s, _| s.is_open()));
            cx.update(|window, _| {
                assert!(
                    page_stop.is_focused(window),
                    "{modality:?} search={search} all={select_all}"
                )
            });
        }
    }
}

#[gpui::test]
fn tab_from_controlled_search_requests_close_once_before_owner_acknowledgement(
    cx: &mut TestAppContext,
) {
    use crate::kernel::ChangeSource;
    for veto in [false, true] {
        let (host, cx) = cx.add_window_view(OverlayHost::empty);
        cx.update(|window, _| window.activate_window());
        let closes = Rc::new(RefCell::new(Vec::new()));
        let picker = cx.update(|window, cx| {
            let requests = closes.clone();
            cx.new(|cx| {
                let mut picker = fruit(window, cx);
                picker.open = Some(false);
                picker.on_open = Some(Rc::new(move |open, details, _| {
                    if !open {
                        requests.borrow_mut().push(details.interaction.source);
                        if veto {
                            details.cancel();
                        }
                    }
                }));
                picker.search = Some("Search fruit".into());
                picker
            })
        });
        let (before, after) = open_between_neighbors(&host, &picker, cx);
        for (key, target) in [("tab", &after), ("shift-tab", &before)] {
            picker.update_in(cx, |picker, window, cx| picker.focus(window, cx));
            picker.update_in(cx, |s, window, cx| s.set_open(true, window, cx));
            settle_dialog(cx);
            cx.simulate_keystrokes("p l");
            assert_eq!(picker.read_with(cx, |s, _| s.query().to_owned()), "pl");
            cx.simulate_keystrokes(key);
            settle_dialog(cx);
            assert_eq!(closes.take(), [ChangeSource::Keyboard], "{key} veto={veto}");
            assert!(picker.read_with(cx, |s, _| s.is_open()));
            cx.update(|window, _| assert!(target.is_focused(window)));
            picker.update_in(cx, |s, window, cx| s.set_open(false, window, cx));
            cx.update(|window, _| assert!(target.is_focused(window)));
        }
    }
}
