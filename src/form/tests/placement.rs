use super::*;
use gpui::{AppContext, Focusable};

type BuildWrapper = fn(&mut Wrapper, &mut Window, &mut Context<Wrapper>) -> AnyElement;

struct Wrapper {
    build: BuildWrapper,
    empty: bool,
    renders: usize,
    editor: Option<gpui::FocusHandle>,
}

impl Render for Wrapper {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.renders += 1;
        (self.build)(self, window, cx)
    }
}

fn color_fixture(
    wrapper: &mut Wrapper,
    window: &mut Window,
    cx: &mut Context<Wrapper>,
) -> gpui::AnyElement {
    use crate::color_picker::{ColorPicker, ColorPickerInput, ColorPickerOptions};

    let root = window.use_state(cx, |_, cx| {
        ColorPicker::from_options(
            ColorPickerOptions {
                name: Some("item".into()),
                default_value: (!wrapper.empty).then(|| "#f97316".into()),
                required: true,
                ..Default::default()
            },
            cx,
        )
    });
    ColorPicker::bind(&root, |root, window, cx| {
        ColorPickerInput::bind(root, window, cx).aria_label("Fixture color")
    })
}

fn date_fixture(
    wrapper: &mut Wrapper,
    window: &mut Window,
    cx: &mut Context<Wrapper>,
) -> gpui::AnyElement {
    use crate::date_picker::{DatePicker, DatePickerInput, DatePickerOptions, DatePickerValue};

    let root = window
        .use_state(cx, |window, cx| {
            std::rc::Rc::new(DatePicker::new(
                DatePickerOptions {
                    name: Some("item".into()),
                    default_value: Some(if wrapper.empty {
                        DatePickerValue::None
                    } else {
                        DatePickerValue::Single("2026-10-16".into())
                    }),
                    required: true,
                    ..Default::default()
                },
                window,
                cx,
            ))
        })
        .read(cx)
        .clone();
    let input = DatePickerInput::bind(
        &root,
        "fixture-date",
        Default::default(),
        window,
        cx,
        |input, _| input.aria_label("Fixture date"),
    );
    root.bind("fixture-date-root", input)
}

fn combo_fixture(
    wrapper: &mut Wrapper,
    window: &mut Window,
    cx: &mut Context<Wrapper>,
) -> AnyElement {
    use crate::{
        combobox::{Combobox, ComboboxOptions, ComboboxSelection},
        lists::ListItem,
    };

    let root = window.use_state(cx, |_, cx| {
        let mut options = ComboboxOptions::default()
            .name(Some("item".into()))
            .required(true)
            .items(vec![ListItem::new("middle", "Middle").into()].into());
        options.label = Some("Combobox fixture".into());
        if !wrapper.empty {
            options.default_value = Some(ComboboxSelection::Single(Some("middle".into())));
        }
        Combobox::new(options, cx)
    });
    Combobox::bind(&root)
}

fn token_fixture(
    wrapper: &mut Wrapper,
    window: &mut Window,
    cx: &mut Context<Wrapper>,
) -> AnyElement {
    use crate::token_input::{TokenInput, TokenInputEditor, TokenInputOptions, TokenSegment};

    let root = window.use_state(cx, |window, cx| {
        TokenInput::bind(
            "Token fixture",
            TokenInputOptions {
                default_value: if wrapper.empty {
                    Vec::new()
                } else {
                    vec![TokenSegment::Text("middle".into())]
                },
                name: Some("item".into()),
                required: true,
                ..Default::default()
            },
            Default::default(),
            window,
            cx,
        )
    });
    wrapper.editor = Some(root.read(cx).focus_handle(cx));
    TokenInputEditor(root).into_any_element()
}

struct Rows {
    control: gpui::Entity<Wrapper>,
    form: FormController,
    log: Log,
    first: bool,
    invalid: bool,
}

impl Render for Rows {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let before = Input::new()
            .id("before")
            .name("item")
            .aria_label("Before")
            .required(true)
            .default_value(if self.invalid { "" } else { "before" })
            .into_any_element();
        let wrapped = self
            .control
            .clone()
            .cached(gpui::StyleRefinement::default().w(px(240.)).h(px(50.)))
            .into_any_element();
        Form::new()
            .controller(&self.form)
            .on_submit(submitted(&self.log))
            .flex()
            .flex_col()
            .children(if self.first {
                [wrapped, before]
            } else {
                [before, wrapped]
            })
            .child(Input::new().id("after").name("item").default_value("after"))
    }
}

#[track_caller]
fn check_order(
    cx: &mut TestAppContext,
    build: BuildWrapper,
    value: &str,
    invalid_label: Option<&str>,
) {
    let form = FormController::new();
    let log = Log::default();
    let empty = invalid_label.is_some();
    let control = cx.new(|_| Wrapper {
        build,
        empty,
        renders: 0,
        editor: None,
    });
    let mut page = crate::testing::mount(cx, |_, _| Rows {
        control: control.clone(),
        form: form.clone(),
        log: log.clone(),
        first: false,
        invalid: empty,
    });
    page.settle();
    for (first, redraw) in [(false, false), (false, true), (true, false), (true, true)] {
        let root = page.root().clone();
        if first && !redraw {
            root.update(page.context(), |rows, cx| {
                rows.first = true;
                cx.notify();
            });
            page.settle();
        }
        if redraw {
            let count = page.read(|_, _, cx| control.read(cx).renders);
            control.update(page.context(), |_, cx| cx.notify());
            page.settle();
            assert!(page.read(|_, _, cx| control.read(cx).renders) > count);
        }
        page.context().update(|window, cx| form.submit(window, cx));
        page.settle();
        if let Some(label) = invalid_label {
            assert!(log.borrow().is_empty());
            if first && let Some(editor) = page.read(|_, _, cx| control.read(cx).editor.clone()) {
                page.read(|_, window, _| assert!(editor.is_focused(window)));
            } else {
                let tree = page.accessibility_tree().unwrap();
                let focus = tree["gpui_focus"]
                    .as_str()
                    .expect("first invalid control focused");
                assert_eq!(
                    tree["nodes"][focus]["aria"]["label"],
                    if first { label } else { "Before" }
                );
            }
            page.context().update(|window, cx| window.blur(cx));
        } else {
            let (a, b) = if first {
                (value, "before")
            } else {
                ("before", value)
            };
            assert_eq!(
                log.take(),
                [format!("submitted item={a}&item={b}&item=after")]
            );
        }
    }
}

#[gpui::test]
fn cached_combobox_follows_form_order(cx: &mut TestAppContext) {
    check_order(cx, combo_fixture, "middle", None);
    check_order(cx, combo_fixture, "", Some("Combobox fixture"));
}

#[gpui::test]
fn cached_token_input_follows_form_order(cx: &mut TestAppContext) {
    check_order(cx, token_fixture, "middle", None);
    check_order(cx, token_fixture, "", Some("Token fixture"));
}

#[gpui::test]
fn cached_date_picker_follows_form_order(cx: &mut TestAppContext) {
    check_order(cx, date_fixture, "2026-10-16", None);
    check_order(cx, date_fixture, "", Some("Fixture date"));
}

#[gpui::test]
fn cached_color_picker_follows_form_order(cx: &mut TestAppContext) {
    check_order(cx, color_fixture, "#f97316", None);
}
