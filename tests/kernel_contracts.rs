//! Consumer checks for the pinned kernel's compile-only contracts.

#[path = "kernel_contracts/change_options.rs"]
mod change_options;

use gpui::{
    IntoElement, TestAppContext,
    accesskit::{Role, Toggled},
};
use gpui_ui_sdk::kernel::*;
use std::rc::Rc;

#[test]
fn string_reasons_carry_the_value_and_an_optional_native_event_through_a_veto() {
    let interaction = EventDetails {
        reason: "item-press",
        event: None,
        source: ChangeSource::Programmatic,
    };
    assert!(dispatch(
        "grid",
        interaction,
        |value, details: &mut ChangeDetails<&str, InputEvent>| {
            let event: &Option<InputEvent> = &details.event;
            assert!(event.is_none());
            assert_eq!(value, "grid");
            assert_eq!(details.reason, "item-press");
            assert_eq!(details.source, ChangeSource::Programmatic);
            assert!(!details.canceled());
            details.cancel();
            assert!(details.canceled());
        }
    ));
}

#[test]
fn tabs_controller_keeps_reading_the_live_selection_across_option_updates() {
    use gpui_ui_sdk::tabs::{TabsApi, TabsOptions, create_tabs_controller};

    let controller = create_tabs_controller();
    let options = TabsOptions {
        controller: Some(controller.clone()),
        default_value: Some(Some("a".into())),
        ..Default::default()
    };
    let tabs = define_primitive::<TabsApi>().create("t", options.clone());
    tabs.set_options(options.clone());
    assert_eq!(controller.get_value().as_deref(), Some("a"));
    tabs.set_options(TabsOptions {
        value: Some(Some("b".into())),
        ..options
    });
    assert_eq!(controller.get_value().as_deref(), Some("b"));
    drop(tabs);
    assert_eq!(controller.get_value(), None);
}

#[gpui::test]
fn source_of_native_events_distinguishes_keys_mouse_and_direct_touch(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(|_, _| EmptyView);
    cx.update(|window, _| {
        let key = InputEvent::Key(gpui::KeyDownEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
            is_held: false,
            prefer_character_input: false,
        });
        let mouse = InputEvent::MouseDown(gpui::MouseDownEvent {
            button: gpui::MouseButton::Left,
            position: Default::default(),
            modifiers: Default::default(),
            click_count: 1,
            first_mouse: false,
        });
        let touch = InputEvent::TouchDrag(gpui::TouchDragEvent {
            phase: gpui::TouchPhase::Ended,
            start_position: Default::default(),
            position: Default::default(),
        });
        assert_eq!(source_of(Some(&key), window), ChangeSource::Keyboard);
        assert_eq!(source_of(Some(&mouse), window), ChangeSource::Mouse);
        assert_eq!(source_of(Some(&touch), window), ChangeSource::Touch);
    });
}

#[test]
fn reason_vocabulary_keeps_native_link_collapse_and_automatic_details() {
    let mouse = gpui::MouseDownEvent {
        button: gpui::MouseButton::Left,
        position: gpui::Point::default(),
        modifiers: gpui::Modifiers::default(),
        click_count: 1,
        first_mouse: false,
    };
    let link = ReasonVocabulary::link_press(Some(InputEvent::MouseDown(mouse)));
    assert_eq!(link.reason, ChangeReason::LinkPress);
    assert_eq!(link.source, ChangeSource::Mouse);
    assert!(matches!(link.event, Some(InputEvent::MouseDown(event)) if event.click_count == 1));

    let collapse = ReasonVocabulary::collapse(Some(InputEvent::Key(gpui::KeyDownEvent {
        keystroke: gpui::Keystroke::parse("left").unwrap(),
        is_held: false,
        prefer_character_input: false,
    })));
    assert_eq!(collapse.reason, ChangeReason::Collapse);
    assert_eq!(collapse.source, ChangeSource::Keyboard);
    assert!(
        matches!(collapse.event, Some(InputEvent::Key(event)) if event.keystroke.key == "left")
    );

    for (details, reason) in [
        (ReasonVocabulary::timeout(), ChangeReason::Timeout),
        (ReasonVocabulary::resize(), ChangeReason::Resize),
    ] {
        let details: EventDetails<ChangeReason, ()> = details;
        assert_eq!(details.reason, reason);
        assert_eq!(details.source, ChangeSource::Programmatic);
        assert_eq!(details.event, None);
    }
    let blur = ReasonVocabulary::window_blur(None);
    assert_eq!(blur.reason, ChangeReason::WindowBlur);
    assert_eq!(blur.source, ChangeSource::Programmatic);
    assert!(blur.event.is_none());
}

#[test]
fn change_and_commit_keep_their_payload_reason_event_and_source() {
    #[derive(Debug, PartialEq, Eq)]
    enum OpenReason {
        TriggerPress,
    }
    #[derive(Debug, PartialEq, Eq)]
    enum ValueReason {
        Drag,
    }

    let open = create_change(Store::new(false, []), "open", |s| s, |s, next| *s = next);
    let event = gpui::KeyDownEvent {
        keystroke: gpui::Keystroke::parse("enter").unwrap(),
        is_held: false,
        prefer_character_input: false,
    };
    assert!(open.request(
        true,
        EventDetails {
            reason: OpenReason::TriggerPress,
            event: Some(event),
            source: ChangeSource::Keyboard,
        },
        |value: &bool, details: &mut ChangeDetails<OpenReason, gpui::KeyDownEvent>| {
            assert!(*value);
            assert_eq!(details.interaction.reason, OpenReason::TriggerPress);
            assert_eq!(
                details.interaction.event.as_ref().unwrap().keystroke.key,
                "enter"
            );
            assert_eq!(details.interaction.source, ChangeSource::Keyboard);
            assert_eq!(Cause::current().source, Some(ChangeSource::Keyboard));
        }
    ));
    assert!(open.get());

    let mut committed = None;
    let mut commit = create_commit(|value: &u32, details: &CommitDetails<ValueReason>| {
        assert_eq!(details.reason, ValueReason::Drag);
        assert_eq!(details.source, ChangeSource::Mouse);
        assert_eq!(Cause::current().source, Some(ChangeSource::Mouse));
        committed = Some(*value);
    });
    commit(
        &2,
        EventDetails {
            reason: ValueReason::Drag,
            event: None,
            source: ChangeSource::Mouse,
        },
    );
    drop(commit);
    assert_eq!(committed, Some(2));
}

#[derive(Default)]
struct ToggleOptions {
    default_pressed: bool,
    disabled: bool,
}

#[derive(Clone, PartialEq)]
struct ToggleState {
    pressed: bool,
    disabled: bool,
}

struct Toggle;

impl Primitive for Toggle {
    const NAME: &'static str = "contract-toggle";
    type Options = ToggleOptions;
    type State = ToggleState;
    type Key = &'static str;

    fn options() -> PropSchema {
        PropSchema::default()
            .with("defaultPressed", PropKind::Boolean)
            .with("disabled", PropKind::Boolean)
    }

    fn state(options: &ToggleOptions) -> ToggleState {
        ToggleState {
            pressed: options.default_pressed,
            disabled: options.disabled,
        }
    }

    fn setup(_: &PrimitiveContext<Self>) -> Self {
        Self
    }

    fn project(options: &ToggleOptions, _: &ToggleState) -> StatePatch<ToggleState, Self::Key> {
        let mut patch: StatePatch<ToggleState, Self::Key> = StatePatch::default();
        patch.set("disabled", |state| &mut state.disabled, options.disabled);
        patch
    }

    fn slots() -> SlotFactory<Self> {
        SlotFactory::default()
            .slot(
                SlotDefinition::new("root", |state, _: &PartContext<Self, ()>| state.pressed)
                    .role(Role::CheckBox)
                    .focusable(|state, _| {
                        if state.disabled {
                            Focusable::No
                        } else {
                            Focusable::Tab
                        }
                    })
                    .attrs(|state, _| Attrs {
                        disabled: state.disabled,
                        ..Attrs::default()
                    })
                    .live(live(|state: &ToggleState, _, attrs| {
                        attrs.toggled = Some(if state.pressed {
                            Toggled::True
                        } else {
                            Toggled::False
                        });
                    }))
                    .press(|part, _, _, _| {
                        let store = part.instance.context().store();
                        let state = store.get();
                        if !state.disabled {
                            let mut patch = StatePatch::<ToggleState, _>::default();
                            patch.set("pressed", |s| &mut s.pressed, !state.pressed);
                            store.set(patch, false);
                        }
                    }),
            )
            .slot(
                SlotDefinition::new("status", |_, _: &PartContext<Self, ()>| ())
                    .roles(&[Role::Group, Role::Splitter])
                    .attrs(|state, _| Attrs {
                        role: Some(if state.disabled {
                            Role::Splitter
                        } else {
                            Role::Group
                        }),
                        ..Attrs::default()
                    }),
            )
    }
}

struct EmptyView;

impl gpui::Render for EmptyView {
    fn render(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        gpui::Empty
    }
}

#[gpui::test]
fn listbox_projects_the_declared_native_roles(cx: &mut TestAppContext) {
    use gpui_ui_sdk::listbox::{ListboxApi, ListboxItemProps, ListboxItemState, ListboxState};

    cx.update(|cx| {
        let listbox = define_primitive::<ListboxApi>().create("roles", Default::default());
        let relation = Rc::new(());
        let root = listbox
            .part::<_, ListboxState>("root", Default::default(), relation.clone(), cx)
            .unwrap();
        let item = listbox
            .part::<_, ListboxItemState>(
                "item",
                Default::default(),
                Rc::new(ListboxItemProps {
                    value: "a".into(),
                    label: Some("Apple".into()),
                    disabled: false,
                    index: None,
                }),
                cx,
            )
            .unwrap();
        let separator = listbox
            .part::<_, ()>("separator", Default::default(), relation, cx)
            .unwrap();
        assert_eq!(part_attrs(&root).role, Some(Role::ListBox));
        assert_eq!(part_attrs(&item).role, Some(Role::ListBoxOption));
        assert_eq!(part_attrs(&item).selected, Some(false));
        let attrs = part_attrs(&separator);
        assert_eq!(attrs.role, None);
        assert!(attrs.hidden);
    });
}

#[gpui::test]
fn disabled_listbox_option_stays_out_of_native_tab_order(cx: &mut TestAppContext) {
    use gpui_ui_sdk::{
        button::Button,
        listbox::{Listbox, ListboxItem, ListboxSeparator},
        testing::mount,
    };

    struct View;
    impl gpui::Render for View {
        fn render(
            &mut self,
            _: &mut gpui::Window,
            _: &mut gpui::Context<Self>,
        ) -> impl IntoElement {
            use gpui::ParentElement as _;
            gpui::div()
                .child(Button::new().aria_label("Before").child("Before"))
                .child(
                    Listbox::with_options(Default::default())
                        .disabled(true)
                        .aria_label("Fruit")
                        .child(ListboxItem::new("a").child("Apple"))
                        .child(ListboxSeparator::with_props(()))
                        .child(ListboxItem::new("b").child("Banana")),
                )
                .child(Button::new().aria_label("After").child("After"))
        }
    }

    let mut view = mount(cx, |_, _| View);
    let tree = view.accessibility_tree().unwrap();
    let nodes = tree["nodes"].as_object().unwrap();
    assert!(
        !nodes
            .values()
            .any(|node| node["aria"]["role"] == "Splitter")
    );
    let options: Vec<_> = nodes
        .values()
        .filter(|node| node["aria"]["role"] == "ListBoxOption")
        .collect();
    assert_eq!(options.len(), 2);
    for option in options {
        assert_eq!(option["aria"]["selected"], false);
    }
    for label in ["Before", "After"] {
        view.keys("tab");
        let tree = view.accessibility_tree().unwrap();
        let focus = tree["gpui_focus"].as_str().unwrap();
        assert_eq!(tree["nodes"][focus]["aria"]["label"], label);
    }
}

#[gpui::test]
fn options_schema_and_slot_attributes_follow_typed_option_updates(cx: &mut TestAppContext) {
    let factory = define_primitive::<Toggle>();
    let schema = schema_of(&factory);
    for field in ["defaultPressed", "disabled", "debug"] {
        assert!(matches!(
            schema.options.fields.get(field),
            Some(PropSpec::Kind(PropKind::Boolean))
        ));
    }
    assert!(schema.slots.contains_key("root"));
    let instance = factory.create("toggle", ToggleOptions::default());
    let (_, cx) = cx.add_window_view(|_, _| EmptyView);
    cx.update(|window, app| {
        let root = instance
            .part::<(), bool>("root", BaseSlotProps::default(), Rc::new(()), app)
            .unwrap();
        assert_eq!(attrs(&root).role, Some(Role::CheckBox));
        let status = instance
            .part::<(), ()>("status", BaseSlotProps::default(), Rc::new(()), app)
            .unwrap();
        assert_eq!(attrs(&status).role, Some(Role::Group));
        assert_eq!(attrs(&root).toggled, Some(Toggled::False));
        press(&root).unwrap()(window, app);
        assert_eq!(attrs(&root).toggled, Some(Toggled::True));

        instance.set_options(ToggleOptions {
            disabled: true,
            ..ToggleOptions::default()
        });
        press(&root).unwrap()(window, app);
        assert!(attrs(&root).disabled);
        assert_eq!(attrs(&status).role, Some(Role::Splitter));
        assert_eq!(attrs(&root).toggled, Some(Toggled::True));

        let fresh = factory.create(
            "fresh",
            ToggleOptions {
                default_pressed: true,
                disabled: true,
            },
        );
        let fresh_root = fresh
            .part::<(), bool>("root", BaseSlotProps::default(), Rc::new(()), app)
            .unwrap();
        assert_eq!(attrs(&root), attrs(&fresh_root));
        instance.set_options(ToggleOptions::default());
        press(&root).unwrap()(window, app);
        assert!(!attrs(&root).disabled);
        assert_eq!(attrs(&status).role, Some(Role::Group));
        assert_eq!(attrs(&root).toggled, Some(Toggled::False));
    });
}

#[test]
fn nested_list_data_keeps_channel_specific_fields() {
    use gpui_ui_sdk::{
        command::{CommandData, CommandDataGroup, CommandDataItem, CommandEntry},
        lists::ListItem,
        menu::{MenuData, MenuEntry, MenuItem, MenuItemKind},
        trigger_menu::{
            TriggerAfter, TriggerMenuData, TriggerMenuDataEntry, TriggerMenuDataGroup,
            TriggerMenuDataItem,
        },
    };

    let mut copy = ListItem::new("copy", "Copy").disabled(true);
    copy.keywords.push("duplicate".into());
    let command = CommandDataItem {
        label: copy.label.clone(),
        keywords: copy.keywords.iter().map(ToString::to_string).collect(),
        disabled: copy.disabled,
        shortcut: Some("mod+c".into()),
        items: Some(vec!["Paste".into()]),
        ..CommandDataItem::new("copy")
    };
    let commands: CommandData = vec![
        command.clone().into(),
        CommandEntry::Group(CommandDataGroup {
            r#type: gpui_ui_sdk::lists::GroupType::Group,
            label: "Edit".into(),
            items: vec![command, CommandDataItem::new("Cut")],
        }),
        CommandEntry::Separator,
        "Undo".into(),
    ];
    let CommandEntry::Group(group) = &commands[1] else {
        panic!("expected Edit")
    };
    assert_eq!(group.items[0].keywords, ["duplicate"]);
    assert!(group.items[0].disabled);
    assert!(
        matches!(&group.items[0].items.as_deref().unwrap()[0], CommandEntry::Item(item) if item.label == "Paste")
    );

    let suggestion = TriggerMenuDataItem {
        after: TriggerAfter::Continue,
        disabled: copy.disabled,
        keywords: copy.keywords.clone(),
        ..TriggerMenuDataItem::new("copy", copy.label.clone())
    };
    let suggestions: TriggerMenuData = vec![
        TriggerMenuDataEntry::Item(suggestion.clone()),
        TriggerMenuDataEntry::Group(TriggerMenuDataGroup {
            r#type: Default::default(),
            label: Default::default(),
            items: vec![suggestion, TriggerMenuDataItem::new("Mention", "Mention")],
        }),
        TriggerMenuDataEntry::Separator,
        TriggerMenuDataEntry::Text("Emoji".into()),
    ];
    let TriggerMenuDataEntry::Group(group) = &suggestions[1] else {
        panic!("expected suggestions")
    };
    assert_eq!(group.items[0].after, TriggerAfter::Continue);
    assert_eq!(group.items[0].keywords, copy.keywords);

    let mut item = MenuItem::action("copy", copy.label);
    item.destructive = true;
    item.shortcut = Some("mod+c".into());
    let menu: MenuData = vec![
        MenuEntry::Item(MenuItem::action("Cut", "Cut")),
        MenuEntry::Item(item),
        MenuEntry::Item(MenuItem::submenu(
            "paste",
            "Paste as",
            vec![MenuEntry::Item(MenuItem::action("text", "Plain text"))],
        )),
    ];
    assert!(
        matches!(&menu[1], MenuEntry::Item(item) if item.destructive && item.shortcut.as_deref() == Some("mod+c"))
    );
    assert!(
        matches!(&menu[2], MenuEntry::Item(item) if matches!(&item.kind, MenuItemKind::Submenu(items) if items.len() == 1))
    );
}

// GPUI has no JavaScript realm. Check what a real host logger receives, without
// using the unit tests' event collector or installing an SDK-owned global.
#[gpui::test]
fn development_logger_can_list_changes_for_one_popup(cx: &mut TestAppContext) {
    use gpui::ParentElement as _;
    use gpui_ui_sdk::{
        button::Button,
        popups::{POPOVER_PRESET, PopupOpenOptions, create_popup},
        testing,
    };
    use serde_json::Value;
    use std::cell::Cell;
    use std::sync::Mutex;

    struct DevelopmentLog(Mutex<Vec<Value>>);
    impl log::Log for DevelopmentLog {
        fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
            metadata.target() == "ui-sdk.devtools@1"
        }
        fn log(&self, record: &log::Record<'_>) {
            if self.enabled(record.metadata()) {
                let event: Value = serde_json::from_str(&record.args().to_string()).unwrap();
                if matches!(event["component"].as_str(), Some("popover" | "button"))
                    && event["type"] == "change"
                {
                    self.0.lock().unwrap().push(event);
                }
            }
        }
        fn flush(&self) {}
    }

    static LOG: DevelopmentLog = DevelopmentLog(Mutex::new(Vec::new()));
    log::set_logger(&LOG).unwrap();
    log::set_max_level(log::LevelFilter::Debug);
    struct ButtonView(Rc<Cell<bool>>);
    impl gpui::Render for ButtonView {
        fn render(
            &mut self,
            _: &mut gpui::Window,
            _: &mut gpui::Context<Self>,
        ) -> impl IntoElement {
            let pressed = self.0.clone();
            Button::new()
                .debug(true)
                .on_click(move |_, window, cx| {
                    pressed.set(true);
                    window.spawn(cx, async |_| Ok::<(), String>(()))
                })
                .child("Save")
        }
    }
    let pressed = Rc::new(Cell::new(false));
    let mut view = testing::mount(cx, |_, _| ButtonView(pressed.clone()));
    view.context().update(|window, cx| {
        let first = create_popup::<(), ()>(POPOVER_PRESET, None, None);
        let second = create_popup::<(), ()>(POPOVER_PRESET, None, None);
        drop(first.open(PopupOpenOptions::default(), window, cx));
        drop(second.open(PopupOpenOptions::default(), window, cx));
    });
    view.keys("tab enter");
    view.settle();
    assert!(pressed.get());

    let events = LOG.0.lock().unwrap();
    if !cfg!(debug_assertions) {
        assert!(events.is_empty());
        return;
    }
    let popovers: Vec<_> = events
        .iter()
        .filter(|event| event["component"] == "popover")
        .collect();
    assert_eq!(popovers.len(), 2);
    let id = popovers[0]["id"].as_str().unwrap();
    let changes: Vec<_> = popovers.iter().filter(|event| event["id"] == id).collect();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0]["key"], "open");
    assert_eq!(changes[0]["value"], true);
    let button_pending: Vec<_> = events
        .iter()
        .filter(|event| event["component"] == "button" && event["key"] == "pending")
        .map(|event| event["value"].as_bool().unwrap())
        .collect();
    assert_eq!(button_pending, [true, false]);
}

#[test]
fn suggestion_schemas_distinguish_attributes_from_application_values() {
    use gpui_ui_sdk::{
        autocomplete::AutocompletePrimitive,
        combobox::{ComboboxAutoHighlight, ComboboxModal, ComboboxPrimitive},
        lists::{ListFilter, SearchFilter},
    };

    fn read<T: 'static>(schema: &PropSchema, key: &str, raw: Option<&str>) -> Option<T> {
        let PropSpec::Parse(parse) = schema.fields[key] else {
            panic!("missing attribute parser for {key}");
        };
        *parse(raw).downcast::<Option<T>>().unwrap()
    }

    let combo = ComboboxPrimitive::options();
    let auto = AutocompletePrimitive::options();
    for schema in [&combo, &auto] {
        for name in ["value", "defaultValue"] {
            assert!(
                matches!(schema.fields[name], PropSpec::Kind(PropKind::String)),
                "{name}"
            );
        }
        assert!(matches!(
            schema.fields["debug"],
            PropSpec::Kind(PropKind::Boolean)
        ));
        assert!(matches!(
            schema.fields["onValueChange"],
            PropSpec::Kind(PropKind::Callback)
        ));
        assert!(matches!(
            schema.fields["announcement"],
            PropSpec::Kind(PropKind::Value)
        ));
        for (raw, expected) in [
            (None, None),
            (Some("false"), Some(ComboboxModal::None)),
            (Some("pointer"), Some(ComboboxModal::Pointer)),
            (Some(""), Some(ComboboxModal::Full)),
            (Some("trap-focus"), Some(ComboboxModal::Full)),
        ] {
            assert_eq!(read(schema, "modal", raw), expected);
        }
    }
    for name in ["itemToValue", "itemToLabel", "isItemEqualToValue"] {
        assert!(
            matches!(combo.fields[name], PropSpec::Kind(PropKind::Value)),
            "{name}"
        );
    }
    for (raw, expected) in [
        (None, None),
        (Some("false"), Some(ComboboxAutoHighlight::Off)),
        (Some("always"), Some(ComboboxAutoHighlight::Always)),
        (Some("selected"), Some(ComboboxAutoHighlight::Selected)),
        (Some(""), Some(ComboboxAutoHighlight::OnQuery)),
        (Some("other"), Some(ComboboxAutoHighlight::OnQuery)),
    ] {
        assert_eq!(read(&combo, "autoHighlight", raw), expected);
    }
    assert!(matches!(
        auto.fields["autoHighlight"],
        PropSpec::Kind(PropKind::Boolean)
    ));
    let list = |raw| read::<ListFilter>(&combo, "filter", raw);
    let search = |raw| read::<SearchFilter>(&auto, "filter", raw);
    assert!(list(None).is_none() && search(None).is_none());
    assert!(matches!(
        list(Some("startsWith")),
        Some(ListFilter::StartsWith)
    ));
    assert!(matches!(list(Some("false")), Some(ListFilter::Off)));
    assert!(matches!(list(Some("fuzzy")), Some(ListFilter::Contains)));
    assert!(matches!(search(Some("fuzzy")), Some(SearchFilter::Fuzzy)));
    assert!(matches!(
        search(Some("startsWith")),
        Some(SearchFilter::List(ListFilter::StartsWith))
    ));
    assert!(matches!(
        search(Some("false")),
        Some(SearchFilter::List(ListFilter::Off))
    ));
    assert!(matches!(
        search(Some("unknown")),
        Some(SearchFilter::List(ListFilter::Contains))
    ));
}

#[test]
fn checkbox_group_registration_and_listener_guards_have_independent_lifetimes() {
    use gpui_ui_sdk::checkbox::{CheckboxApi, CheckboxGroupApi};
    use std::cell::RefCell;

    let group = define_primitive::<CheckboxGroupApi>().create("group", Default::default());
    let first = define_primitive::<CheckboxApi>().create("first", Default::default());
    let second = define_primitive::<CheckboxApi>().create("second", Default::default());
    let calls = Rc::new(RefCell::new(Vec::new()));
    let watch: Subscription = group.api().subscribe({
        let calls = calls.clone();
        move |live, delivered, keys: &[&'static str]| {
            calls.borrow_mut().push((live, delivered, keys.to_vec()));
        }
    });
    let _old: Subscription = group.api().register(&first);
    let current = group.api().register(&second);
    let ids: gpui::SharedString = group.api().child_ids();
    assert_eq!(ids.as_ref(), "second");
    drop(current);
    assert!(group.api().child_ids().is_empty());
    let membership = vec!["children", "enabled", "ids"];
    assert_eq!(
        calls.take(),
        [
            (false, false, membership.clone()),
            (true, false, vec!["ids"]),
            (false, false, membership),
        ]
    );
    drop(watch);
    let _new = group.api().register(&first);
    first.destroy();
    assert!(group.api().child_ids().is_empty());
    assert!(calls.borrow().is_empty());
}
