//! Upstream `components/input/input.ts`. `Textarea::new().auto_resize(true)`
//! grows with wrapped text. GPUI needs a persistent entity for composition,
//! undo, caret position and the native input handler.
use super::*;
use gpui::Focusable;

/// Which key submits a textarea with a configured submit callback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextareaShortcut {
    /// Plain Enter submits. Shift+Enter inserts a newline.
    Enter,
    /// Command+Enter on macOS, Control+Enter on other platforms.
    ModEnter,
}

/// The key press that submitted the textarea. The callback receives the value separately.
#[derive(Clone, Debug)]
pub struct TextareaSubmitDetails {
    /// The triggering keystroke.
    pub event: gpui::KeyDownEvent,
}

/// Properties passed to the textarea's native control.
pub type TextareaProps = InputProps;
/// State exposed to the textarea renderer.
pub type TextareaState = InputState;
type Submit = Rc<dyn Fn(&str, &TextareaSubmitDetails, &mut Window, &mut App)>;

/// The multiline text field's options.
#[derive(Default, Clone)]
pub struct TextareaOptions {
    /// Initial uncontrolled text.
    #[doc(alias = "defaultValue")]
    pub default_value: Option<SharedString>,
    /// Owner-supplied text.
    pub value: Option<SharedString>,
    /// Requests changes before committing them.
    #[doc(alias = "onValueChange")]
    pub on_value_change: Option<OnChange>,
    /// Receives the text and the shortcut that submitted it.
    #[doc(alias = "onSubmit")]
    pub on_submit: Option<Submit>,
    /// Shortcut to submit instead of inserting a line break.
    #[doc(alias = "submitShortcut")]
    pub submit_shortcut: Option<TextareaShortcut>,
    /// Grow and shrink with wrapped lines.
    #[doc(alias = "autoResize")]
    pub auto_resize: bool,
    /// External handle.
    pub controller: Option<TextareaController>,
    /// Enable diagnostics.
    pub debug: bool,
    /// Native root properties.
    pub props: TextareaProps,
    /// Name for form submission.
    pub name: Option<SharedString>,
    /// Placeholder while empty.
    pub placeholder: SharedString,
}

impl std::fmt::Debug for TextareaOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TextareaOptions")
            .field("props", &self.props)
            .field("auto_resize", &self.auto_resize)
            .finish_non_exhaustive()
    }
}

/// A multiline input's actions.
#[derive(Debug)]
pub struct TextareaApi {
    context: PrimitiveContext<Self>,
    value: Change<InputStore, (), SharedString>,
    editor: RefCell<Option<(Entity<editor::Textarea>, Subscription)>>,
    observed_edit: Cell<u64>,
    field: RefCell<FieldProps>,
}
/// Definition of the multiline primitive.
pub type TextareaPrimitive = TextareaApi;
impl TextareaApi {
    /// Options accepted by the primitive.
    #[must_use]
    pub fn options() -> crate::kernel::PropSchema {
        use crate::kernel::PropKind::*;
        InputApi::options()
            .with("autoResize", Boolean)
            .with("onSubmit", Callback)
            .with("submitShortcut", String)
    }
    /// Multiline control slot.
    #[must_use]
    pub fn slots() -> crate::kernel::SlotFactory<Self> {
        crate::kernel::SlotFactory::default().slot(TextareaPart::slot())
    }
    /// Current committed value.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> SharedString {
        self.value.get()
    }
    /// Requests a new value.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        value: impl Into<SharedString>,
        options: InputChangeOptions,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.request(value.into(), input_interaction(options), window, cx)
    }
    fn request(
        &self,
        value: SharedString,
        interaction: Interaction,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let options = self.context.options();
        let previous = self.value.get();
        let (reason, source) = (interaction.reason, interaction.source);
        let accepted = self
            .value
            .request(value.clone(), interaction, |next, details| {
                if let Some(handler) = &options.on_value_change {
                    handler(next, details, window, cx);
                }
            });
        if accepted && let Some(controller) = &options.controller {
            controller.1.report(
                &controller.0,
                self,
                Some((&previous, &value)),
                reason.into(),
                source,
                cx,
            );
        }
        self.context.notify(cx);
        accepted
    }
    /// Clears the text.
    pub fn clear(&self, options: InputChangeOptions, window: &mut Window, cx: &mut App) -> bool {
        self.set_value("", options, window, cx)
    }
    /// Moves focus into the editor.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if let Some((editor, _)) = &*self.editor.borrow() {
            editor.focus_handle(cx).focus(window, cx);
        }
    }
    fn state_for_part(&self) -> TextareaState {
        let options = self.context.options();
        TextareaState {
            filled: !self.get_value().is_empty(),
            disabled: options.props.disabled || self.field.borrow().disabled,
            read_only: options.props.read_only,
            required: options.props.required,
        }
    }
}
impl Primitive for TextareaApi {
    const NAME: &'static str = "textarea";
    type State = InputStore;
    type Options = TextareaOptions;
    type Key = ();
    fn options() -> crate::kernel::PropSchema {
        Self::options()
    }
    fn slots() -> crate::kernel::SlotFactory<Self> {
        Self::slots()
    }
    fn controller(o: &Self::Options) -> Option<Controller<Self>> {
        o.controller.as_ref().map(|c| c.0.clone())
    }
    fn controlled(o: &Self::Options, mut visit: impl FnMut(&'static str, bool, bool)) {
        visit("value", o.value.is_some(), o.default_value.is_some());
    }

    fn state(o: &Self::Options) -> InputStore {
        let value = o
            .value
            .clone()
            .or_else(|| o.default_value.clone())
            .unwrap_or_default();
        InputStore {
            initial: value.clone(),
            value,
        }
    }
    fn setup(context: &PrimitiveContext<Self>) -> Self {
        let value = create_change(
            context.store().clone(),
            (),
            |s| &s.value,
            |s, v| s.value = v,
        );
        value.sync(context.options().value.clone());
        Self {
            context: context.clone(),
            value,
            editor: RefCell::default(),
            observed_edit: Cell::default(),
            field: RefCell::default(),
        }
    }
    fn sync(&self, _: &Self::Options, context: &PrimitiveContext<Self>) {
        self.value.sync(context.options().value.clone());
    }
}

impl Control for PrimitiveInstance<TextareaApi> {
    fn part(&self) -> Option<Rc<crate::kernel::PartHandle>> {
        self.context().parts().get("root", "")
    }
    fn disabled(&self) -> bool {
        self.state_for_part().disabled
    }
    fn required(&self) -> bool {
        self.state_for_part().required
    }
    fn validates(&self) -> bool {
        !self.disabled() && !self.state_for_part().read_only
    }
    fn validity(&self) -> Validity {
        if self.required() && self.get_value().is_empty() {
            Validity::missing(Missing::Text)
        } else {
            Validity::default()
        }
    }
    fn entries(&self, data: &mut FormData) {
        if let Some(name) = self
            .options()
            .name
            .clone()
            .or_else(|| self.field.borrow().name.clone())
        {
            data.append(name, self.get_value());
        }
    }
    fn focus(&self, window: &mut Window, cx: &mut App) {
        self.api().focus(window, cx);
    }
    fn is_focused(&self, window: &Window, cx: &App) -> bool {
        self.editor
            .borrow()
            .as_ref()
            .is_some_and(|(e, _)| e.focus_handle(cx).is_focused(window))
    }
    fn reset(&self, window: &mut Window, cx: &mut App) {
        let options = self.options();
        if options.value.is_some() && options.default_value.is_none() {
            return;
        }
        let initial = options
            .default_value
            .clone()
            .unwrap_or_else(|| self.get().initial);
        self.request(
            initial.clone(),
            how(InputValueChangeReason::Reset, None),
            window,
            cx,
        );
        // An unchanged default can be a recalled entry. Only discard the
        // draft if the reset actually left the editor at its default.
        if options.value.is_none()
            && self.get_value() == initial
            && let Some((editor, _)) = self.editor.borrow().as_ref()
        {
            editor.update(cx, |editor, _| editor.reset_recall());
        }
    }
}

/// The multiline control's root slot.
#[derive(Debug)]
pub struct TextareaPart;
impl PartSpec for TextareaPart {
    type Primitive = TextareaApi;
    type Props = ();
    type State = TextareaState;
    fn provide(part: &PartContext<TextareaApi, ()>) -> Scope {
        crate::parts::FieldSurroundings::register(&part.around, &part.handle);
        part.around.clone()
    }
    fn slot() -> SlotDefinition<TextareaApi, (), TextareaState> {
        SlotDefinition::new("root", |_, p: &PartContext<TextareaApi, ()>| {
            p.instance.state_for_part()
        })
    }
    fn children(p: &PartContext<TextareaApi, ()>, _: &TextareaState) -> Option<AnyElement> {
        p.instance
            .editor
            .borrow()
            .as_ref()
            .map(|(e, _)| e.clone().into_any_element())
    }
}
impl RootPart for TextareaPart {
    fn rendered(
        api: &Rc<PrimitiveInstance<TextareaApi>>,
        scope: &Scope,
        window: &mut Window,
        cx: &mut App,
    ) {
        let around = Around::find(scope, None, None);
        let mut field = around.props();
        if let Some(label) = scope.find::<crate::parts::RootLabel>() {
            field.label = Some(label.0.clone());
        }
        api.field.replace(field.clone());
        around.join(api.clone());
        let o = api.options();
        let options = editor::TextareaOptions {
            label: field.label.unwrap_or_default(),
            description: field.description.unwrap_or_default(),
            invalid: field.invalid,
            placeholder: o.placeholder.clone(),
            disabled: api.disabled(),
            required: api.required(),
            read_only: o.props.read_only,
            auto_resize: o.auto_resize,
            submit_shortcut: o.submit_shortcut,
            ..Default::default()
        };
        if api.editor.borrow().is_none() {
            let editor = cx.new(|cx| editor::Textarea::new(options.clone(), cx));
            let weak = Rc::downgrade(api);
            let changes = window.observe(&editor, cx, move |editor, window, cx| {
                if let Some(api) = weak.upgrade() {
                    let editor = editor.read(cx);
                    api.observed_edit.set(editor.edit_revision());
                    let text = editor.committed_value();
                    if text != api.get_value().as_ref() {
                        api.request(
                            text.to_owned().into(),
                            super::editor_interaction(editor.user_edit()),
                            window,
                            cx,
                        );
                    }
                }
            });
            api.editor.replace(Some((editor, changes)));
        }
        let submit: Option<editor::Submit> = if let Some(handler) = o.on_submit.clone() {
            // A controller can update the store before the next editor render.
            let weak = Rc::downgrade(api);
            Some(Box::new(move |_, details, window, cx| {
                if let Some(api) = weak.upgrade() {
                    handler(&api.get_value(), details, window, cx);
                }
            }))
        } else {
            around.form().map(|form| {
                let weak = Rc::downgrade(&form);
                Box::new(
                    move |_: &str,
                          _: &TextareaSubmitDetails,
                          w: &mut Window,
                          c: &mut gpui::Context<editor::Textarea>| {
                        if let Some(form) = weak.upgrade() {
                            // Validation can focus this editor. Let its key listener
                            // release the entity before the form reads it again.
                            w.defer(c, move |w, c| form.request_submit(w, c));
                        }
                    },
                ) as editor::Submit
            })
        };
        if let Some((editor, _)) = &*api.editor.borrow() {
            editor.update(cx, |e, cx| {
                e.set_options(options, window, cx);
                e.form = around
                    .form()
                    .map(|owner| crate::text::FormSubmission(Rc::downgrade(&owner)));
                e.set_submit(submit);
                // A GPUI draw may precede delivery of the native edit.
                if api.observed_edit.get() == e.edit_revision()
                    && e.committed_value() != api.get_value().as_ref()
                {
                    e.set_controlled_value(Some(&api.get_value()), window, cx);
                    e.set_controlled_value(None, window, cx);
                }
            });
        }
    }
}
/// A multiline field with native editing and submission shortcuts.
pub type Textarea = Root<TextareaPart>;
impl Textarea {
    /// Names this control for form submission.
    #[must_use]
    pub fn name(self, value: impl Into<SharedString>) -> Self {
        self.set(|o| o.name = Some(value.into()))
    }
    /// Text to show while the editor is empty.
    #[must_use]
    pub fn placeholder(self, value: impl Into<SharedString>) -> Self {
        self.set(|o| o.placeholder = value.into())
    }
    /// Enables diagnostics.
    #[must_use]
    pub fn debug(self, value: bool) -> Self {
        self.set(|o| o.debug = value)
    }
    /// Disables the control.
    #[must_use]
    pub fn disabled(self, value: bool) -> Self {
        self.set(|o| o.props.disabled = value)
    }
    /// Requires a value for submission.
    #[must_use]
    pub fn required(self, value: bool) -> Self {
        self.set(|o| o.props.required = value)
    }
    /// Prevents edits while preserving focus and selection.
    #[must_use]
    #[doc(alias = "readOnly")]
    pub fn read_only(self, value: bool) -> Self {
        self.set(|o| o.props.read_only = value)
    }
    /// Makes a multiline field.
    #[must_use]
    #[track_caller]
    #[expect(clippy::new_without_default, reason = "the caller's place is its ID")]
    pub fn new() -> Self {
        Self::make(Default::default())
    }
    /// Supplies all options at once.
    #[must_use]
    pub fn with_options(self, o: TextareaOptions) -> Self {
        self.set(|current| *current = o)
    }
    /// Sets the initial text.
    #[must_use]
    #[doc(alias = "defaultValue")]
    pub fn default_value(self, value: impl Into<SharedString>) -> Self {
        self.set(|o| o.default_value = Some(value.into()))
    }
    /// Controls the text.
    #[must_use]
    pub fn value(self, value: impl Into<SharedString>) -> Self {
        self.set(|o| o.value = Some(value.into()))
    }
    /// Sets the text change listener.
    #[must_use]
    #[doc(alias = "onValueChange")]
    pub fn on_value_change(
        self,
        handler: impl Fn(&SharedString, &mut InputDetails, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.set(|o| o.on_value_change = Some(Rc::new(handler)))
    }
    /// Submits on the configured shortcut.
    #[must_use]
    #[doc(alias = "onSubmit")]
    pub fn on_submit(
        self,
        handler: impl Fn(&str, &TextareaSubmitDetails, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.set(|o| o.on_submit = Some(Rc::new(handler)))
    }
    /// Chooses the submit shortcut.
    #[must_use]
    #[doc(alias = "submitShortcut")]
    pub fn submit_shortcut(self, shortcut: TextareaShortcut) -> Self {
        self.set(|o| o.submit_shortcut = Some(shortcut))
    }
    /// Grows with the text.
    #[must_use]
    #[doc(alias = "autoResize")]
    pub fn auto_resize(self, enabled: bool) -> Self {
        self.set(|o| o.auto_resize = enabled)
    }
    /// Connects an external controller.
    #[must_use]
    pub fn controller(self, controller: &TextareaController) -> Self {
        self.set(|o| o.controller = Some(controller.clone()))
    }
}
/// External handle for a multiline editor.
#[derive(Default, Clone, Debug)]
pub struct TextareaController(Controller<TextareaApi>, pub(super) super::TextRequests);
impl TextareaController {
    pub(super) fn agent_state(&self) -> Option<(SharedString, InputState, Option<SharedString>)> {
        let api = self.0.instance()?;
        Some((
            api.get_value(),
            api.state_for_part(),
            Some(api.options().placeholder.clone()),
        ))
    }

    /// Reads the current text.
    #[must_use]
    #[doc(alias = "getValue")]
    pub fn get_value(&self) -> SharedString {
        self.0
            .instance()
            .map(|api| api.get_value())
            .unwrap_or_default()
    }
    /// Proposes new text.
    #[doc(alias = "setValue")]
    pub fn set_value(
        &self,
        value: impl Into<SharedString>,
        options: InputChangeOptions,
        w: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.0
            .instance()
            .is_some_and(|api| api.set_value(value, options, w, cx))
    }
    /// Requests an empty value.
    pub fn clear(&self, options: InputChangeOptions, w: &mut Window, cx: &mut App) -> bool {
        self.set_value("", options, w, cx)
    }
    /// Focuses the editor.
    pub fn focus(&self, w: &mut Window, cx: &mut App) {
        if let Some(api) = self.0.instance() {
            api.focus(w, cx);
        }
    }
}
