use super::*;
use crate::{
    autocomplete::{Autocomplete, AutocompleteArrow, AutocompleteOptions},
    combobox::{Combobox, ComboboxArrowState, ComboboxOptions, ComboboxPresentation},
    kernel::{
        Attrs, PartContext, Primitive, PrimitiveContext, PrimitiveInstance, SlotDefinition,
        SlotFactory, Subscription, define_primitive,
    },
    popover::{Popover, PopoverArrow, PopoverOptions, PopoverPresentation},
    select::{Select, SelectApi, SelectArrow, SelectArrowState, SelectOptions, SelectPresentation},
    testing::mount,
    toast::{ToastDuration, ToastOptions, ToastRegion, ToastRegionOptions, create_toaster},
    tooltip::{Tooltip, TooltipArrow, TooltipOptions},
};
use gpui::{
    AppContext, Context, Div, Entity, Render, Role, TestAppContext, Window, div, prelude::*, px,
};
use std::rc::Rc;

struct ArrowExample {
    sheet: bool,
    popover: Popover,
    tooltip: Tooltip,
    combobox: Entity<Combobox>,
    autocomplete: Entity<Autocomplete>,
}

fn combo_arrow(state: ComboboxArrowState) -> Div {
    assert!(state.open);
    div().debug_selector(|| "combo-arrow".into()).size(px(12.))
}

impl Render for ArrowExample {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let select = Select::new()
            .default_open(true)
            .presentation(if self.sheet {
                SelectPresentation::Sheet
            } else {
                SelectPresentation::Popover
            })
            .child(SelectArrow::new().render(|props, state, _, _| {
                assert!(state.open);
                props.apply(div().debug_selector(|| "select-arrow".into()).size(px(12.)))
            }));
        let combo = COMBOBOX_ARROW(self.combobox.read(cx), combo_arrow);
        let autocomplete = AutocompleteArrow::bind(self.autocomplete.read(cx), cx, |state| {
            assert!(state.open);
            div()
                .debug_selector(|| "autocomplete-arrow".into())
                .size(px(12.))
        });
        let popover = PopoverArrow::bind(&self.popover, |state| {
            assert!(state.open);
            div()
                .debug_selector(|| "popover-arrow".into())
                .size(px(12.))
                .into_any_element()
        });
        let _: TooltipArrow = TOOLTIP_ARROW;
        let tooltip = TooltipArrow::bind(&self.tooltip, |state| {
            assert!(state.open);
            div()
                .debug_selector(|| "tooltip-arrow".into())
                .size(px(12.))
                .into_any_element()
        });
        div()
            .child(select)
            .child(combo)
            .child(autocomplete)
            .child(popover)
            .child(tooltip)
    }
}

#[gpui::test]
fn renderer_draws_arrows_only_in_anchor_positioned_presentations(cx: &mut TestAppContext) {
    for sheet in [false, true] {
        let mut view = mount(cx, |window, cx| {
            let list_presentation = Some(if sheet {
                ComboboxPresentation::Sheet
            } else {
                ComboboxPresentation::Popover
            });
            ArrowExample {
                sheet,
                popover: Popover::new(
                    PopoverOptions {
                        default_open: true,
                        presentation: Some(if sheet {
                            PopoverPresentation::Sheet
                        } else {
                            PopoverPresentation::Popover
                        }),
                        ..Default::default()
                    },
                    window,
                    cx,
                ),
                tooltip: Tooltip::new(
                    TooltipOptions {
                        default_open: true,
                        ..Default::default()
                    },
                    window,
                    cx,
                ),
                combobox: cx.new(|cx| {
                    Combobox::new(
                        ComboboxOptions::default()
                            .default_open(true)
                            .presentation(list_presentation),
                        cx,
                    )
                }),
                autocomplete: cx.new(|cx| {
                    Autocomplete::new(
                        AutocompleteOptions {
                            default_open: true,
                            presentation: list_presentation,
                            ..Default::default()
                        },
                        cx,
                    )
                }),
            }
        });
        view.context().update(|_, cx| {
            let mut options = SelectOptions::default();
            options.default_open = true;
            options.presentation = if sheet {
                SelectPresentation::Sheet
            } else {
                SelectPresentation::Popover
            };
            let instance = define_primitive::<SelectApi>().create("arrow-feature", options);
            instance.r#use(Rc::new(Feature {
                slots: SELECT_ARROW(SlotFactory::default()),
                extend: None,
            }));
            let part: crate::kernel::Part<SelectApi, (), SelectArrowState> = instance
                .part("arrow", BaseSlotProps::default(), Rc::new(()), cx)
                .unwrap();
            assert_eq!(present(&part), !sheet);
        });
        for selector in [
            "select-arrow",
            "combo-arrow",
            "autocomplete-arrow",
            "popover-arrow",
        ] {
            assert_eq!(view.part(selector).is_some(), !sheet, "{selector}");
        }
        assert!(view.part("tooltip-arrow").is_some());
    }
}

struct Panel;

impl Primitive for Panel {
    const NAME: &'static str = "panel";
    type Options = ();
    type State = bool;
    type Key = ();

    fn state(_: &()) -> bool {
        true
    }

    fn setup(_: &PrimitiveContext<Self>) -> Self {
        Self
    }

    fn slots() -> SlotFactory<Self> {
        SlotFactory::default().slot(
            SlotDefinition::new("body", |open, _: &PartContext<Self, ()>| *open)
                .role(Role::Group)
                .attrs(|_, _| Attrs {
                    label: Some("Filters".into()),
                    ..Default::default()
                })
                .present(|open, _| *open),
        )
    }
}

struct AdapterPanel {
    instance: Rc<PrimitiveInstance<Panel>>,
    binding: Option<Subscription>,
}

impl Render for AdapterPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let part = self
            .instance
            .part("body", BaseSlotProps::default(), Rc::new(()), cx)
            .unwrap();
        assert!(part_state(&part));
        assert!(present(&part));
        if self.binding.is_none() {
            self.binding = Some(bind(&part));
        }
        assert!(part.el().is_some());
        let attributes = attrs(&part);
        assert_eq!(attributes.role, Some(Role::Group));
        COMBOBOX_CHIPS(
            div().child(
                div()
                    .debug_selector(|| "renderer-panel".into())
                    .size(px(24.)),
            ),
        )
        .aria_label(attributes.label.unwrap())
    }
}

#[gpui::test]
fn renderer_binds_an_open_kernel_part_and_preserves_the_combobox_toolbar_label(
    cx: &mut TestAppContext,
) {
    let mut view = mount(cx, |_, _| AdapterPanel {
        instance: define_primitive::<Panel>().create("test", ()),
        binding: None,
    });
    assert!(view.part("renderer-panel").is_some());
    let tree = view.accessibility_tree().unwrap();
    assert!(
        tree["nodes"].as_object().unwrap().values().any(|node| {
            node["aria"]["role"] == "Toolbar" && node["aria"]["label"] == "Filters"
        }),
        "{tree}"
    );
}

#[gpui::test]
fn renderer_toaster_internals_share_the_live_region_queue(cx: &mut TestAppContext) {
    let queue: Toaster = create_toaster(Default::default());
    let internals = toaster_internals(&queue);
    assert!(!internals.has_placed_region());
    let mut toast = ToastOptions::new("Saved");
    toast.duration = Some(ToastDuration::Persistent);
    let id = queue.show(toast);
    let mut view = mount(cx, |w, cx| {
        ToastRegion::new(
            ToastRegionOptions {
                toaster: Some(queue.clone()),
                ..Default::default()
            },
            w,
            cx,
        )
    });
    assert!(internals.has_placed_region());
    assert_eq!(queue.toasts()[0].id, id);
    assert!(
        view.accessibility_tree()
            .unwrap()
            .to_string()
            .contains("Saved")
    );
    view.unmount();
    cx.update(|_| {});
    cx.run_until_parked();
    assert!(!internals.has_placed_region());
}
