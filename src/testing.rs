//! Upstream: `testing` in `@ui-sdk/core`, `packages/core/src/testing.ts`.
//!
//! Not ported yet. Upstream `mount(primitive, options, markup)` renders a
//! primitive from markup. [`mount`] here takes a closure that builds a view.
//!
//! ```
//! # use gpui_ui_sdk::{testing::*, text::TextInput};
//! # let mut cx = gpui::TestAppContext::single();
//! let mounted = mount(&mut cx, |window, cx| TextInput::new("Name", window, cx));
//! ```
//!
//! Native GPUI test windows, input simulation, and accessibility assertions.

mod pattern;

pub use pattern::{Pattern, PatternNode, PatternSnapshot, check_pattern};

use gpui::{
    App, Context, Entity, EventEmitter, KeyUpEvent, Keystroke, Modifiers, MouseButton,
    OperatingSystem, Pixels, PlatformInput, Point, Render, Subscription, TestAppContext,
    VisualTestContext, Window,
};
use serde_json::Value;
use std::{cell::RefCell, error::Error, fmt, rc::Rc, time::Duration};
use unicode_segmentation::UnicodeSegmentation;

/// A collection of failed assertions from one check.
#[derive(Debug, PartialEq, Eq)]
pub struct CheckError {
    check: &'static str,
    problems: Vec<String>,
}

impl CheckError {
    /// Returns each failed assertion in the order it was checked.
    #[must_use]
    pub fn problems(&self) -> &[String] {
        &self.problems
    }

    fn finish(check: &'static str, problems: Vec<String>) -> Result<(), Self> {
        if problems.is_empty() {
            Ok(())
        } else {
            Err(Self { check, problems })
        }
    }
}

impl fmt::Display for CheckError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} found {} problem(s)", self.check, self.problems.len())?;
        for problem in &self.problems {
            write!(f, "\n- {problem}")?;
        }
        Ok(())
    }
}

impl Error for CheckError {}

/// An inspectable part projection, usable without a window.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PartSnapshot<A, S> {
    /// Attributes the part exposes to the renderer.
    pub attrs: A,
    /// Public state the part exposes to consumers.
    pub state: S,
    /// Whether the part should render.
    pub present: bool,
}

/// Reads a part's attributes without mounting it.
pub fn part_attrs<A, S>(part: &PartSnapshot<A, S>) -> &A {
    &part.attrs
}

/// Reads a part's public state without mounting it.
pub fn part_state<A, S>(part: &PartSnapshot<A, S>) -> &S {
    &part.state
}

/// Reports whether a part should render.
pub fn part_present<A, S>(part: &PartSnapshot<A, S>) -> bool {
    part.present
}

/// Compares two fresh, windowless render projections and returns the first.
///
/// Construct the widget inside the closure on each call. The check detects
/// differences in output across runs. Native Rust cannot intercept clock,
/// randomness, or options reads made inside an arbitrary closure.
///
/// # Errors
///
/// Returns a [`CheckError`] showing both outputs when the two renders differ.
#[doc(alias = "checkServer")]
pub fn check_server<T: PartialEq + fmt::Debug>(
    mut render: impl FnMut() -> T,
) -> Result<T, CheckError> {
    let first = render();
    let second = render();
    if first == second {
        Ok(first)
    } else {
        Err(CheckError {
            check: "check_server",
            problems: vec![format!("fresh renders differ: {first:?} versus {second:?}")],
        })
    }
}

/// Sets the keyboard conventions for this test app, including later mounts.
pub fn set_platform(cx: &mut TestAppContext, os: OperatingSystem) {
    let mut platform = cx.read(App::platform_info);
    platform.os = os;
    cx.set_platform_info(platform);
}

/// Records emitted GPUI events in their dispatch order until the log is dropped.
#[derive(Debug)]
pub struct EventLog<E> {
    events: Rc<RefCell<Vec<E>>>,
    _subscription: Subscription,
}

impl<E> EventLog<E> {
    /// Returns a copy of all recorded events.
    #[must_use]
    pub fn events(&self) -> Vec<E>
    where
        E: Clone,
    {
        self.events.borrow().clone()
    }

    /// Takes the recorded events and resumes recording into an empty log.
    #[must_use]
    pub fn take(&self) -> Vec<E> {
        std::mem::take(&mut *self.events.borrow_mut())
    }
}

/// A GPUI test window and its root view. Dropping the mount closes the window.
pub struct Mounted<V: Render + 'static> {
    root: Entity<V>,
    cx: VisualTestContext,
}

impl<V: Render + 'static> std::fmt::Debug for Mounted<V> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Mounted").finish_non_exhaustive()
    }
}

/// Builds a root view in a fresh GPUI test window and draws it.
///
/// # Panics
///
/// Only when GPUI fails to return the root of the window it just opened.
pub fn mount<V: Render + 'static>(
    cx: &mut TestAppContext,
    build: impl FnOnce(&mut Window, &mut Context<V>) -> V,
) -> Mounted<V> {
    let handle = cx.add_window(build);
    let root = handle.root(cx).expect("mounted root must exist");
    let cx = VisualTestContext::from_window(handle.into(), cx);
    let mut mounted = Mounted { root, cx };
    mounted.settle();
    mounted
}

fn redraw(cx: &mut VisualTestContext) {
    cx.update(|window, app| window.draw(app).clear(app));
}

#[cfg(all(
    test,
    debug_assertions,
    any(not(sdk_focus), sdk_focus = "listbox", sdk_focus = "overlays")
))]
pub(crate) fn tap(cx: &mut VisualTestContext, position: Point<Pixels>) {
    for phase in [gpui::TouchPhase::Started, gpui::TouchPhase::Ended] {
        cx.simulate_event(gpui::TouchEvent {
            id: gpui::TouchId(1),
            phase,
            position,
            ..Default::default()
        });
    }
}

/// Runs ready work and advances the test clock through two frame intervals.
pub fn settle(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    for _ in 0..2 {
        cx.executor().advance_clock(Duration::from_millis(17));
        cx.run_until_parked();
        cx.update(|window, app| window.simulate_next_frame(app));
        redraw(cx);
        cx.run_until_parked();
    }
}

impl<V: Render + 'static> Mounted<V> {
    /// Returns the root entity for subscriptions and direct API access.
    #[must_use]
    pub fn root(&self) -> &Entity<V> {
        &self.root
    }

    /// Returns the window context for advanced GPUI testing and subscriptions.
    pub fn context(&mut self) -> &mut VisualTestContext {
        &mut self.cx
    }

    /// Records a native root event, such as an accepted change or announcement.
    pub fn record<E: Clone + 'static>(&mut self) -> EventLog<E>
    where
        V: EventEmitter<E>,
    {
        let events = Rc::new(RefCell::new(Vec::new()));
        let output = Rc::clone(&events);
        let subscription = self.cx.update(|_, app| {
            app.subscribe(&self.root, move |_, event: &E, _| {
                output.borrow_mut().push(event.clone());
            })
        });
        EventLog {
            events,
            _subscription: subscription,
        }
    }

    /// Reads the current root view with access to focus and app state.
    pub fn read<R>(&mut self, read: impl FnOnce(&V, &Window, &App) -> R) -> R {
        self.cx
            .update(|window, app| read(self.root.read(app), window, app))
    }

    /// Enable accessibility, settle a frame and inspect GPUI's native debug tree.
    /// The JSON format is owned by the GPUI version under test.
    ///
    /// # Panics
    ///
    /// Panics when GPUI returns a tree that isn't valid JSON.
    pub fn accessibility_tree(&mut self) -> Option<Value> {
        if !self.cx.update(|window, _| window.is_a11y_active()) {
            self.cx.simulate_accessibility_activation();
        }
        self.settle();
        self.cx
            .update(|window, _| window.debug_a11y_tree_json())
            .map(|json| serde_json::from_str(&json).expect("GPUI returned malformed tree JSON"))
    }

    /// Finds the center of a part tagged with a GPUI debug selector.
    pub fn part(&mut self, selector: &'static str) -> Option<Point<Pixels>> {
        self.cx.debug_bounds(selector).map(|bounds| bounds.center())
    }

    /// Dispatches a space-delimited sequence in GPUI notation, such as `shift-tab enter`.
    ///
    /// # Panics
    ///
    /// Panics when a key isn't valid GPUI keystroke notation.
    pub fn keys(&mut self, keys: &str) {
        for key in keys.split_whitespace() {
            let os = self.cx.read(App::platform_info).os;
            let stroke = Keystroke::parse_with_os(key, os).expect("invalid GPUI key");
            self.dispatch_key(stroke, true);
        }
    }

    /// Types text into the focused view, preserving spaces and Unicode graphemes.
    pub fn type_text(&mut self, text: &str) {
        for grapheme in text.graphemes(true) {
            let key = match grapheme {
                " " => "space",
                "\n" | "\r\n" => "enter",
                "\t" => "tab",
                key => key,
            };
            self.dispatch_key(
                Keystroke {
                    modifiers: Modifiers::default(),
                    key: key.to_owned(),
                    key_char: Some(grapheme.to_owned()),
                },
                false,
            );
        }
    }

    fn dispatch_key(&mut self, stroke: Keystroke, navigate: bool) {
        self.cx.update(|window, app| {
            let previous = window.focused(app);
            let handled = window.dispatch_keystroke(stroke.clone(), app);
            if navigate
                && stroke.key == "tab"
                && !(Modifiers {
                    shift: false,
                    ..stroke.modifiers
                })
                .modified()
                && !handled
                && previous == window.focused(app)
            {
                if stroke.modifiers.shift {
                    window.focus_prev(app);
                } else {
                    window.focus_next(app);
                }
            }
            window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke: stroke }), app);
        });
        self.cx.run_until_parked();
        redraw(&mut self.cx);
    }

    /// Moves the pointer to the target position.
    pub fn hover(&mut self, position: Point<Pixels>) {
        self.cx
            .simulate_mouse_move(position, None, Modifiers::default());
        redraw(&mut self.cx);
    }

    /// Moves to a target and clicks it with the primary pointer button.
    pub fn click(&mut self, position: Point<Pixels>, modifiers: Modifiers) {
        self.hover(position);
        self.cx.simulate_click(position, modifiers);
        redraw(&mut self.cx);
    }

    /// Drags the primary pointer between two window positions.
    pub fn drag(&mut self, from: Point<Pixels>, to: Point<Pixels>, modifiers: Modifiers) {
        self.hover(from);
        self.cx
            .simulate_mouse_down(from, MouseButton::Left, modifiers);
        for step in 1..=4 {
            let fraction = step as f32 / 4.;
            let next = from + (to - from) * fraction;
            self.cx
                .simulate_mouse_move(next, MouseButton::Left, modifiers);
            redraw(&mut self.cx);
        }
        self.cx.simulate_mouse_up(to, MouseButton::Left, modifiers);
        redraw(&mut self.cx);
    }

    /// Runs scheduled work in the mounted window.
    pub fn settle(&mut self) {
        settle(&mut self.cx);
    }

    /// Closes the window and releases its root view.
    pub fn unmount(self) {}
}

impl<V: Render + 'static> Drop for Mounted<V> {
    fn drop(&mut self) {
        self.cx.update(|window, _| window.remove_window());
        self.cx.run_until_parked();
    }
}

/// The reading direction supplied to the view factory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// Left-to-right reading order.
    Ltr,
    /// Right-to-left reading order.
    Rtl,
}

/// Observable focus and public state for a directional check.
#[derive(Clone, Debug, PartialEq)]
pub struct DirectionOutcome {
    /// The logical identity of the focused part, if any.
    pub focus: Option<String>,
    /// The widget's public state.
    pub state: Value,
}

fn normalize_state(value: &mut Value, direction: Direction) {
    match value {
        Value::Object(fields) => {
            fields.remove("id");
            for (key, value) in fields {
                if direction == Direction::Rtl && matches!(key.as_str(), "direction" | "side") {
                    match value.as_str() {
                        Some("left") => *value = Value::String("right".into()),
                        Some("right") => *value = Value::String("left".into()),
                        _ => {}
                    }
                }
                normalize_state(value, direction);
            }
        }
        Value::Array(values) => {
            for value in values {
                normalize_state(value, direction);
            }
        }
        Value::String(text) => {
            if let Some(suffix) = text.strip_prefix("mount-") {
                let digits = suffix.bytes().take_while(u8::is_ascii_digit).count();
                if digits > 0 {
                    text.replace_range(5..6 + digits, "");
                }
            }
        }
        _ => {}
    }
}

/// Checks that horizontal arrows swap behavior under right-to-left reading order.
///
/// Builds a fresh view for each arrow and direction, then presses Tab and the
/// arrow. Unhandled Tab events use GPUI's native tab stops.
///
/// # Errors
///
/// Returns a [`CheckError`] listing each problem: Tab focuses nothing, Right
/// changes nothing in left-to-right order, or mirrored arrows end with
/// different focus or state.
#[doc(alias = "checkDirection")]
pub fn check_direction<V: Render + 'static>(
    cx: &mut TestAppContext,
    build: impl Fn(Direction, &mut Window, &mut Context<V>) -> V,
    snapshot: impl Fn(&V, &Window, &App) -> DirectionOutcome,
) -> Result<(), CheckError> {
    let mut press = |direction, arrow| {
        let mut view = mount(cx, |window, cx| build(direction, window, cx));
        view.keys("tab");
        let mut start = view.read(&snapshot);
        view.keys(arrow);
        let mut end = view.read(&snapshot);
        normalize_state(&mut start.state, direction);
        normalize_state(&mut end.state, direction);
        (start, end)
    };

    let mut problems = Vec::new();
    for (forward, mirrored) in [("right", "left"), ("left", "right")] {
        let (ltr_start, ltr_end) = press(Direction::Ltr, forward);
        let (rtl_start, rtl_end) = press(Direction::Rtl, mirrored);
        if ltr_start.focus.is_none() || rtl_start.focus.is_none() {
            problems.push("Tab must focus a part in each direction".into());
        }
        if forward == "right" && ltr_end == ltr_start {
            problems.push("Right changes neither focus nor state in left-to-right order".into());
        }
        if ltr_end.focus != rtl_end.focus {
            problems.push(format!(
                "{forward} in LTR focuses {:?}, but {mirrored} in RTL focuses {:?}",
                ltr_end.focus, rtl_end.focus,
            ));
        }
        if ltr_end.state != rtl_end.state {
            problems.push(format!(
                "{forward} in LTR leaves state {}, but {mirrored} in RTL leaves state {}",
                ltr_end.state, rtl_end.state,
            ));
        }
    }
    CheckError::finish("check_direction", problems)
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "testing")))]
mod tests {
    use super::*;
    use gpui::{
        FocusHandle, Focusable, InteractiveElement, IntoElement, KeyDownEvent, MouseMoveEvent,
        Orientation, ParentElement, Role, StatefulInteractiveElement, Styled, Toggled, div, point,
        prelude::FluentBuilder, px,
    };
    use serde_json::json;

    struct Fixture {
        focus: FocusHandle,
        checked: bool,
        direction: Direction,
        reversed: bool,
        position: i32,
        text: String,
        moves: Vec<Point<Pixels>>,
    }

    impl EventEmitter<bool> for Fixture {}

    impl Fixture {
        fn new(cx: &mut Context<Self>, direction: Direction, reversed: bool) -> Self {
            Self {
                focus: cx.focus_handle().tab_stop(true),
                checked: false,
                direction,
                reversed,
                position: 0,
                text: String::new(),
                moves: Vec::new(),
            }
        }

        fn pattern(&self, _: &Window, _: &App) -> PatternSnapshot {
            let mut node = PatternNode::new("checkbox", Role::CheckBox);
            node.name = "Include archived".into();
            node.focus = Some(self.focus.clone());
            node.tab_stop = true;
            node.toggled = Some(if self.checked {
                Toggled::True
            } else {
                Toggled::False
            });
            PatternSnapshot {
                nodes: vec![node],
                ..Default::default()
            }
        }

        fn outcome(&self, window: &Window, _: &App) -> DirectionOutcome {
            DirectionOutcome {
                focus: self.focus.is_focused(window).then(|| "checkbox".into()),
                state: json!({ "position": self.position }),
            }
        }
    }

    impl Render for Fixture {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(
                div()
                    .id("checkbox")
                    .debug_selector(|| "checkbox".into())
                    .w(px(120.))
                    .h(px(100.))
                    .track_focus(&self.focus)
                    .role(Role::CheckBox)
                    .aria_label("Include archived")
                    .aria_toggled(if self.checked {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.checked = !this.checked;
                        cx.emit(this.checked);
                        this.focus.focus(window, cx);
                        cx.notify();
                    }))
                    .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                        match event.keystroke.key.as_str() {
                            "left" | "right" => {
                                let right = event.keystroke.key == "right";
                                let rtl = this.reversed && this.direction == Direction::Rtl;
                                this.position += if right ^ rtl { 1 } else { -1 };
                            }
                            _ => {
                                if let Some(text) = &event.keystroke.key_char {
                                    this.text.push_str(text);
                                }
                            }
                        }
                        cx.notify();
                    }))
                    .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, _| {
                        if event.pressed_button == Some(MouseButton::Left) {
                            this.moves.push(event.position);
                        }
                    })),
            )
        }
    }

    #[gpui::test]
    fn settle_runs_a_frame_requested_after_input(cx: &mut TestAppContext) {
        struct FrameFixture(FocusHandle, bool);

        impl Render for FrameFixture {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                div()
                    .id("frame")
                    .track_focus(&self.0)
                    .on_key_down(cx.listener(|_, _: &KeyDownEvent, window, cx| {
                        cx.on_next_frame(window, |this, _, cx| {
                            this.1 = true;
                            cx.notify();
                        });
                    }))
            }
        }

        let mut view = mount(cx, |_, cx| {
            FrameFixture(cx.focus_handle().tab_stop(true), false)
        });
        view.keys("tab");
        assert!(!view.read(|fixture, _, _| fixture.1));
        view.keys("enter");
        assert!(!view.read(|fixture, _, _| fixture.1));
        view.settle();
        assert!(view.read(|fixture, _, _| fixture.1));
    }

    #[gpui::test]
    fn reads_rendered_accessibility_nodes(cx: &mut TestAppContext) {
        let mut view = mount(cx, |_, cx| Fixture::new(cx, Direction::Ltr, true));
        let checkbox = |view: &mut Mounted<Fixture>| {
            let tree = view.accessibility_tree().unwrap();
            tree["nodes"]
                .as_object()
                .unwrap()
                .values()
                .find(|node| node["aria"]["role"] == "CheckBox")
                .expect("rendered checkbox")["aria"]
                .clone()
        };
        let before = checkbox(&mut view);
        assert_eq!(before["label"], "Include archived");
        assert_eq!(before["toggled"], "False");
        let part = view.part("checkbox").unwrap();
        view.click(part, Modifiers::default());
        assert_eq!(checkbox(&mut view)["toggled"], "True");
    }

    #[gpui::test]
    fn native_click_typing_drag_and_teardown(cx: &mut TestAppContext) {
        let mut view = mount(cx, |_, cx| Fixture::new(cx, Direction::Ltr, true));
        let events = view.record::<bool>();
        let part = view.part("checkbox").expect("checkbox layout");
        view.click(part, Modifiers::default());
        assert!(view.read(|view, _, _| view.checked));
        assert_eq!(events.take(), [true]);
        view.type_text("a é 🧑‍💻");
        assert_eq!(view.read(|view, _, _| view.text.clone()), "a é 🧑‍💻");

        let to = point(px(90.), px(70.));
        view.drag(part, to, Modifiers::default());
        assert_eq!(view.read(|view, _, _| view.moves.last().copied()), Some(to));
        assert!(view.read(|view, _, _| view.moves.len()) > 1);
        view.unmount();
        assert!(cx.read(|app| app.windows().is_empty()));
    }

    #[gpui::test]
    fn reports_accessibility_failures_and_restores_toggle_and_focus(cx: &mut TestAppContext) {
        let mut view = mount(cx, |_, cx| Fixture::new(cx, Direction::Ltr, true));
        check_pattern(&mut view, Pattern::Checkbox, Fixture::pattern).unwrap();
        assert!(!view.read(|view, _, _| view.checked));
        assert!(view.read(|_, window, app| window.focused(app).is_none()));

        let error = check_pattern(&mut view, Pattern::Checkbox, |view, window, cx| {
            let mut snapshot = view.pattern(window, cx);
            snapshot.nodes[0].name.clear();
            snapshot.nodes[0].controls.push("missing".into());
            snapshot
        })
        .unwrap_err();
        assert_eq!(error.problems().len(), 2);
        assert!(error.to_string().contains("needs an accessible name"));
        assert!(error.to_string().contains("invalid reference"));
    }

    #[gpui::test]
    fn compares_both_arrows_on_fresh_mounts(cx: &mut TestAppContext) {
        check_direction(
            cx,
            |dir, _, cx| Fixture::new(cx, dir, true),
            Fixture::outcome,
        )
        .unwrap();
        let error = check_direction(
            cx,
            |dir, _, cx| Fixture::new(cx, dir, false),
            Fixture::outcome,
        )
        .unwrap_err();
        assert_eq!(error.problems().len(), 2);
        assert!(error.to_string().contains("right in LTR"));
    }

    struct ListFixture {
        focus: FocusHandle,
        current: usize,
        home: bool,
        end: bool,
        arrows: bool,
        hidden_middle: bool,
    }

    impl ListFixture {
        fn snapshot(&self, _: &Window, _: &App) -> PatternSnapshot {
            let mut root = PatternNode::new("options", Role::ListBox);
            root.name = "Options".into();
            root.focus = Some(self.focus.clone());
            root.tab_stop = true;
            root.active_descendant = Some(self.current.to_string());
            let mut nodes = vec![root];
            nodes.extend((0..3).map(|index| {
                let mut node = PatternNode::new(index.to_string(), Role::ListBoxOption);
                node.visible = !self.hidden_middle || index != 1;
                node.name = format!("Option {index}");
                node.parent = Some("options".into());
                node.selected = Some(self.current == index);
                node
            }));
            PatternSnapshot {
                nodes,
                orientation: Orientation::Vertical,
                ..Default::default()
            }
        }
    }

    impl Render for ListFixture {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .id("listbox")
                .role(Role::ListBox)
                .aria_label("Options")
                .track_focus(&self.focus)
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    this.current = match event.keystroke.key.as_str() {
                        "down" if this.arrows => ((this.current + 1)..=2)
                            .find(|&index| !this.hidden_middle || index != 1)
                            .unwrap_or(this.current),
                        "up" if this.arrows => (0..this.current)
                            .rev()
                            .find(|&index| !this.hidden_middle || index != 1)
                            .unwrap_or(this.current),
                        "home" if this.home => 0,
                        "end" if this.end => 2,
                        _ => this.current,
                    };
                    cx.notify();
                }))
                .children(
                    (0..3)
                        .filter(|&index| !self.hidden_middle || index != 1)
                        .map(|index| {
                            div()
                                .id(index)
                                .role(Role::ListBoxOption)
                                .child(format!("Option {index}"))
                        }),
                )
        }
    }

    #[gpui::test]
    fn listbox_checks_active_descendant_navigation_and_endpoints(cx: &mut TestAppContext) {
        for (home, end, expected) in [
            (true, true, None),
            (true, false, Some("on end")),
            (false, true, Some("on home")),
        ] {
            let mut view = mount(cx, |_, cx| ListFixture {
                focus: cx.focus_handle().tab_stop(true),
                current: 0,
                home,
                end,
                arrows: true,
                hidden_middle: false,
            });
            let result = check_pattern(&mut view, Pattern::Listbox, ListFixture::snapshot);
            if let Some(diagnostic) = expected {
                assert!(result.unwrap_err().to_string().contains(diagnostic));
            } else {
                result.unwrap();
            }
        }
    }

    #[gpui::test]
    fn listbox_skips_an_unrendered_option_and_a_hidden_group(cx: &mut TestAppContext) {
        for hidden_group in [false, true] {
            let mut view = mount(cx, |_, cx| ListFixture {
                focus: cx.focus_handle().tab_stop(true),
                current: 0,
                home: true,
                end: true,
                arrows: true,
                hidden_middle: true,
            });
            check_pattern(&mut view, Pattern::Listbox, |list, window, app| {
                let mut snapshot = list.snapshot(window, app);
                if hidden_group {
                    let mut group = PatternNode::new("group", Role::Group);
                    group.parent = Some("options".into());
                    group.visible = false;
                    snapshot.nodes[2].visible = true;
                    snapshot.nodes[2].parent = Some("group".into());
                    snapshot.nodes.push(group);
                }
                snapshot
            })
            .unwrap();
            let tree = view.accessibility_tree().unwrap();
            let options = tree["nodes"]
                .as_object()
                .unwrap()
                .values()
                .filter(|node| node["aria"]["role"] == "ListBoxOption")
                .count();
            assert_eq!(options, 2);
            view.keys("tab down");
            assert_eq!(view.read(|list, _, _| list.current), 2);
        }
    }

    #[gpui::test]
    fn reports_listbox_arrow_that_leaves_virtual_focus_in_place(cx: &mut TestAppContext) {
        let mut view = mount(cx, |_, cx| ListFixture {
            focus: cx.focus_handle().tab_stop(true),
            current: 0,
            home: true,
            end: true,
            arrows: false,
            hidden_middle: false,
        });
        let error = check_pattern(&mut view, Pattern::Listbox, ListFixture::snapshot).unwrap_err();
        assert_eq!(
            error.problems(),
            ["options did not move to 1 on down; focus stayed on 0"]
        );
    }

    #[gpui::test]
    fn reports_all_missing_listbox_semantics_together(cx: &mut TestAppContext) {
        let mut view = mount(cx, |_, cx| ListFixture {
            focus: cx.focus_handle().tab_stop(true),
            current: 0,
            home: true,
            end: true,
            arrows: true,
            hidden_middle: false,
        });
        let error = check_pattern(&mut view, Pattern::Listbox, |list, window, app| {
            let mut snapshot = list.snapshot(window, app);
            snapshot.nodes[0].name.clear();
            snapshot.nodes[1].selected = None;
            snapshot.nodes[1].tab_stop = true;
            snapshot
        })
        .unwrap_err();
        assert!(
            error
                .problems()
                .iter()
                .any(|problem| problem.contains("needs an accessible name"))
        );
        assert!(
            error
                .problems()
                .iter()
                .any(|problem| problem.contains("needs a selected state"))
        );
        assert!(
            error
                .problems()
                .iter()
                .any(|problem| problem.contains("needs exactly one tab stop"))
        );
    }

    #[derive(Clone, Copy)]
    enum RadioBehavior {
        ReadOnly,
        ChecksNext,
        ClearsChecked,
        DropsFocus,
    }

    struct RadioFixture {
        handles: [FocusHandle; 2],
        checked: Option<usize>,
        behavior: RadioBehavior,
    }

    impl RadioFixture {
        fn snapshot(&self, _: &Window, _: &App) -> PatternSnapshot {
            let mut group = PatternNode::new("size", Role::RadioGroup);
            group.name = "Size".into();
            group.read_only = true;
            let mut nodes = vec![group];
            for (index, label) in ["Small", "Medium"].into_iter().enumerate() {
                let mut radio = PatternNode::new(label, Role::RadioButton);
                radio.name = label.into();
                radio.parent = Some("size".into());
                radio.focus = Some(self.handles[index].clone());
                radio.tab_stop = index == 0;
                radio.toggled = Some((self.checked == Some(index)).into());
                nodes.push(radio);
            }
            PatternSnapshot {
                nodes,
                ..Default::default()
            }
        }
    }

    impl Render for RadioFixture {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .id("size")
                .role(Role::RadioGroup)
                .aria_label("Size")
                .children(
                    ["Small", "Medium"]
                        .into_iter()
                        .enumerate()
                        .map(|(index, label)| {
                            div()
                                .id(index)
                                .track_focus(&self.handles[index])
                                .role(Role::RadioButton)
                                .aria_toggled((self.checked == Some(index)).into())
                                .child(label)
                                .on_key_down(cx.listener(
                                    move |this, event: &KeyDownEvent, window, cx| {
                                        if !matches!(
                                            event.keystroke.key.as_str(),
                                            "down" | "up" | "right" | "left"
                                        ) {
                                            return;
                                        }
                                        let target = 1 - index;
                                        match this.behavior {
                                            RadioBehavior::ReadOnly => {}
                                            RadioBehavior::ChecksNext => {
                                                this.checked = Some(target)
                                            }
                                            RadioBehavior::ClearsChecked => this.checked = None,
                                            RadioBehavior::DropsFocus => {
                                                window.blur(cx);
                                                return;
                                            }
                                        }
                                        this.handles[target].focus(window, cx);
                                        cx.notify();
                                    },
                                ))
                        }),
                )
        }
    }

    #[gpui::test]
    fn radio_arrows_check_read_only_state_and_retained_focus(cx: &mut TestAppContext) {
        for (behavior, diagnostic) in [
            (RadioBehavior::ReadOnly, None),
            (
                RadioBehavior::ChecksNext,
                Some("Medium did not stay unchecked on down"),
            ),
            (
                RadioBehavior::ClearsChecked,
                Some("Small did not stay checked on down"),
            ),
            (
                RadioBehavior::DropsFocus,
                Some("size lost accessible focus on down"),
            ),
        ] {
            let mut view = mount(cx, |_, cx| RadioFixture {
                handles: [cx.focus_handle().tab_stop(true), cx.focus_handle()],
                behavior,
                checked: Some(0),
            });
            view.keys("tab");
            let result = check_pattern(&mut view, Pattern::RadioGroup, RadioFixture::snapshot);
            if let Some(diagnostic) = diagnostic {
                assert!(result.unwrap_err().to_string().contains(diagnostic));
            } else {
                result.unwrap();
                assert_eq!(view.read(|radio, _, _| radio.checked), Some(0));
            }
            assert!(view.read(|radio, window, _| radio.handles[0].is_focused(window)));
        }
    }

    #[gpui::test]
    fn checks_switch_read_only_against_native_keyboard_events(cx: &mut TestAppContext) {
        use crate::checks::{CheckedChange, Switch, ToggleOptions};

        for read_only in [true, false] {
            let mut view = mount(cx, |_, cx| {
                Switch::new(
                    "Wi-Fi",
                    ToggleOptions {
                        default_checked: Some(true),
                        read_only,
                        ..Default::default()
                    },
                    cx,
                )
            });
            let events = view.record::<CheckedChange<bool>>();
            view.keys("tab");
            assert!(view.read(|switch, window, app| switch.focus_handle(app).is_focused(window)));
            let result = check_pattern(&mut view, Pattern::Switch, |switch, _, app| {
                let mut node = PatternNode::new("wifi", Role::Switch);
                node.name = "Wi-Fi".into();
                node.focus = Some(switch.focus_handle(app));
                node.toggled = Some(switch.checked().into());
                node.read_only = true;
                PatternSnapshot {
                    nodes: vec![node],
                    ..Default::default()
                }
            });
            if read_only {
                result.unwrap();
                assert!(events.events().is_empty());
            } else {
                let error = result.unwrap_err();
                assert_eq!(error.problems().len(), 1);
                assert!(
                    error
                        .to_string()
                        .contains("changed its checked state on Space")
                );
                assert_eq!(events.events().len(), 1);
            }
            assert!(view.read(|switch, window, app| switch.focus_handle(app).is_focused(window)));
            assert_eq!(view.read(|switch, _, _| switch.checked()), read_only);
        }
    }

    #[gpui::test]
    fn mixed_native_checkbox_space_checks_then_clears(cx: &mut TestAppContext) {
        use crate::checks::{CheckState, Checkbox, ToggleOptions};
        let mut view = mount(cx, |_, cx| {
            Checkbox::new(
                "Accept",
                ToggleOptions {
                    default_checked: Some(CheckState::Mixed),
                    ..Default::default()
                },
                cx,
            )
        });
        check_pattern(&mut view, Pattern::Checkbox, |checkbox, _, app| {
            let mut node = PatternNode::new("accept", Role::CheckBox);
            node.name = "Accept".into();
            node.focus = Some(checkbox.focus_handle(app));
            node.toggled = Some(match checkbox.checked() {
                CheckState::Mixed => Toggled::Mixed,
                CheckState::Checked => Toggled::True,
                CheckState::Unchecked => Toggled::False,
            });
            PatternSnapshot {
                nodes: vec![node],
                ..Default::default()
            }
        })
        .unwrap();
        assert_eq!(
            view.read(|checkbox, _, _| checkbox.checked()),
            CheckState::Checked
        );
        view.keys("tab space");
        assert_eq!(
            view.read(|checkbox, _, _| checkbox.checked()),
            CheckState::Unchecked
        );
    }

    #[gpui::test]
    fn native_tabs_restore_selection_with_direction_and_manual_activation(cx: &mut TestAppContext) {
        use crate::{
            choice::{ChoiceChanged, ChoiceGroup, ChoiceStyle},
            navigation::{Item, Orientation as Axis, RovingFocus},
        };
        for (rtl, native_rtl, manual, start) in [
            (false, false, false, 0),
            (true, true, false, 1),
            (false, false, true, 0),
            (true, false, false, 0),
        ] {
            let mut view = mount(cx, |_, cx| {
                let mut tabs = ChoiceGroup::new(
                    "Settings",
                    ["Account", "Password", "Billing"]
                        .into_iter()
                        .map(Item::new)
                        .collect(),
                    ChoiceStyle::Tabs,
                    start,
                    cx,
                )
                .manual(manual)
                .navigation(RovingFocus {
                    orientation: if manual {
                        Axis::Vertical
                    } else {
                        Axis::Horizontal
                    },
                    wrap: true,
                    rtl: native_rtl,
                });
                for index in 0..3 {
                    tabs.set_panel(
                        index,
                        move || div().child(format!("Panel {index}")).into_any_element(),
                        cx,
                    );
                }
                tabs
            });
            view.keys("tab");
            let original_focus = view.read(|_, window, cx| window.focused(cx)).unwrap();
            let events = view.record::<ChoiceChanged>();
            let result = check_pattern(&mut view, Pattern::Tabs, |tabs, window, app| {
                let mut root = PatternNode::new("tabs", Role::TabList);
                root.name = "Settings".into();
                let mut nodes = vec![root];
                for index in 0..3 {
                    let selected = tabs.selected() == Some(index);
                    let mut tab = PatternNode::new(format!("tab-{index}"), Role::Tab);
                    tab.name = ["Account", "Password", "Billing"][index].into();
                    tab.parent = Some("tabs".into());
                    tab.controls.push(format!("panel-{index}"));
                    tab.selected = Some(selected);
                    tab.tab_stop = selected;
                    if tabs.focused_index() == Some(index) {
                        tab.focus = window.focused(app);
                    }
                    let mut panel = PatternNode::new(format!("panel-{index}"), Role::TabPanel);
                    panel.visible = selected;
                    nodes.extend([tab, panel]);
                }
                PatternSnapshot {
                    nodes,
                    orientation: if manual {
                        Orientation::Vertical
                    } else {
                        Orientation::Horizontal
                    },
                    direction: if rtl { Direction::Rtl } else { Direction::Ltr },
                }
            });
            if rtl != native_rtl {
                assert!(
                    result
                        .unwrap_err()
                        .to_string()
                        .contains("did not move to tab-1 on left")
                );
                continue;
            }
            result.unwrap();
            let changes = events.take();
            assert_eq!(changes.first(), Some(&ChoiceChanged((start + 1) % 3)));
            assert_eq!(changes.last(), Some(&ChoiceChanged(start)));
            assert!(view.read(|_, window, _| original_focus.is_focused(window)));
            assert_eq!(view.read(|tabs, _, _| tabs.selected()), Some(start));
        }
    }

    #[gpui::test]
    fn reports_slider_value_change_on_read_only_arrow(cx: &mut TestAppContext) {
        use crate::{
            controls::Number,
            slider::{Slider, ValueChanged},
        };
        let mut view = mount(cx, |_, cx| {
            Slider::new("Volume", Number::new(0., 100., 1.).unwrap(), 30., cx)
        });
        let events = view.record::<ValueChanged>();
        let error = check_pattern(&mut view, Pattern::Slider, |slider, _, app| {
            let mut node = PatternNode::new("volume", Role::Slider);
            node.name = "Volume".into();
            node.focus = Some(slider.focus_handle(app));
            node.range = Some((0., 100., slider.value()));
            node.read_only = true;
            PatternSnapshot {
                nodes: vec![node],
                ..Default::default()
            }
        })
        .unwrap_err();
        assert_eq!(error.problems().len(), 1);
        assert!(
            error
                .to_string()
                .contains("changed its value from 30 to 31 on right")
        );
        assert_eq!(events.take(), [ValueChanged(31.)]);
    }

    fn check_slider_range(cx: &mut TestAppContext, max: f64, step: f64, start: f64) {
        use crate::{
            controls::Number,
            slider::{Slider, ValueChanged},
        };

        let range = Number::new(0., max, step).unwrap();
        let mut view = mount(cx, |_, cx| Slider::new("Volume", range, start, cx));
        let events = view.record::<ValueChanged>();
        assert!(events.events().is_empty());
        check_pattern(&mut view, Pattern::Slider, |slider, _, app| {
            let mut thumb = PatternNode::new("slider", Role::Slider);
            thumb.name = "Volume".into();
            thumb.focus = Some(slider.focus_handle(app));
            thumb.range = Some((0., max, slider.value()));
            PatternSnapshot {
                nodes: vec![thumb],
                ..Default::default()
            }
        })
        .unwrap();

        let values = events.take();
        assert_eq!(values.first(), Some(&ValueChanged(start + step)));
        assert_eq!(values.last(), Some(&ValueChanged(start)));
        assert!(
            values
                .windows(2)
                .any(|pair| pair == [ValueChanged(max), ValueChanged(0.)])
        );
        let tree = view.accessibility_tree().unwrap();
        let slider = tree["nodes"]
            .as_object()
            .unwrap()
            .values()
            .find(|node| node["aria"]["role"] == "Slider")
            .expect("rendered slider");
        assert_eq!(slider["aria"]["numeric_value"], start);
        assert!(events.events().is_empty());
    }

    #[gpui::test]
    fn restores_native_slider_across_hundreds_of_steps(cx: &mut TestAppContext) {
        check_slider_range(cx, 1000., 1., 500.);
    }

    #[gpui::test]
    fn restores_native_slider_with_fractional_steps(cx: &mut TestAppContext) {
        check_slider_range(cx, 1., 0.1, 0.5);
    }

    #[gpui::test]
    fn native_slider_stops_at_last_reachable_step(cx: &mut TestAppContext) {
        use crate::{controls::Number, slider::Slider};

        let range = Number::new(0., 10., 3.).unwrap();
        let mut view = mount(cx, |_, cx| Slider::new("Volume", range, 6., cx));
        view.keys("tab right right");
        assert_eq!(view.read(|slider, _, _| slider.value()), 9.);
        view.keys("end");
        assert_eq!(view.read(|slider, _, _| slider.value()), 9.);
        check_pattern(&mut view, Pattern::Slider, |slider, _, app| {
            let mut node = PatternNode::new("slider", Role::Slider);
            node.name = "Volume".into();
            node.focus = Some(slider.focus_handle(app));
            node.range = Some((0., 10., slider.value()));
            PatternSnapshot {
                nodes: vec![node],
                ..Default::default()
            }
        })
        .unwrap();
        assert_eq!(view.read(|slider, _, _| slider.value()), 9.);
    }

    #[gpui::test]
    fn tab_moves_from_an_outer_control_into_native_tabs(cx: &mut TestAppContext) {
        use crate::{
            choice::{ChoiceGroup, ChoiceStyle},
            navigation::Item,
        };

        use gpui::AppContext;

        struct TabsPage(FocusHandle, Entity<ChoiceGroup>);

        impl Render for TabsPage {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div()
                    .child(div().id("before").track_focus(&self.0))
                    .child(self.1.clone())
            }
        }

        let mut view = mount(cx, |window, cx| {
            let before = cx.focus_handle().tab_stop(true);
            before.focus(window, cx);
            let tabs = cx.new(|cx| {
                ChoiceGroup::new(
                    "Settings",
                    vec![Item::new("Account")],
                    ChoiceStyle::Tabs,
                    0,
                    cx,
                )
            });
            TabsPage(before, tabs)
        });
        assert!(view.read(|page, window, _| page.0.is_focused(window)));
        view.keys("tab");
        assert!(
            view.read(|page, window, app| page.1.read(app).focus_handle(app).is_focused(window))
        );
    }

    #[gpui::test]
    fn dispatches_native_tabs_with_keyboard_and_mouse_change_details(cx: &mut TestAppContext) {
        use crate::{
            choice::{ChoiceGroup, ChoiceStyle},
            kernel::{ChangeReason, ChangeSource},
            navigation::Item,
        };
        let changes = Rc::new(RefCell::new(Vec::new()));
        let record = changes.clone();
        let mut view = mount(cx, |_, cx| {
            let mut tabs = ChoiceGroup::new(
                "Settings",
                ["Account", "Password"].into_iter().map(Item::new).collect(),
                ChoiceStyle::Tabs,
                0,
                cx,
            )
            .on_value_change(move |value, details| {
                record.borrow_mut().push((
                    value,
                    details.interaction.reason,
                    details.interaction.source,
                ));
            });
            for (index, selector) in ["account-panel", "password-panel"].into_iter().enumerate() {
                tabs.set_panel(
                    index,
                    move || {
                        div()
                            .id(selector)
                            .debug_selector(move || selector.into())
                            .child(selector)
                            .into_any_element()
                    },
                    cx,
                );
            }
            tabs
        });
        view.keys("tab");
        assert_eq!(view.read(|tabs, _, _| tabs.focused_index()), Some(0));
        view.keys("right");
        assert_eq!(view.read(|tabs, _, _| tabs.selected()), Some(1));
        assert_eq!(
            changes.borrow().last(),
            Some(&(
                Some(1),
                ChangeReason::ListNavigation,
                ChangeSource::Keyboard
            ))
        );
        assert!(view.part("password-panel").is_some());
        assert!(view.part("account-panel").is_none());

        let width = view.read(|_, window, _| window.viewport_size().width);
        view.click(point(width / 4., px(16.)), Modifiers::default());
        assert_eq!(view.read(|tabs, _, _| tabs.selected()), Some(0));
        assert_eq!(
            changes.borrow().last(),
            Some(&(Some(0), ChangeReason::ItemPress, ChangeSource::Mouse))
        );
    }

    #[gpui::test]
    fn native_listbox_checks_single_and_multiple_selection_and_typeahead(cx: &mut TestAppContext) {
        use crate::{
            listbox::{ListBox, ListChanged},
            navigation::{Item, SelectionMode},
        };
        let labels = ["Apple", "Apricot", "Banana"];
        for mode in [SelectionMode::Single, SelectionMode::Multiple] {
            let mut view = mount(cx, |_, cx| {
                ListBox::new(
                    "Fruit",
                    labels.into_iter().map(Item::new).collect(),
                    mode,
                    cx,
                )
                .with_default_selection(&[0])
            });
            let events = view.record::<ListChanged>();
            if mode == SelectionMode::Multiple {
                view.keys("tab b space");
                assert_eq!(view.read(|v, _, _| v.selected().to_vec()), [0, 2]);
                view.keys("space");
                assert_eq!(view.read(|v, _, _| v.selected().to_vec()), [0]);
                continue;
            }
            let result = check_pattern(&mut view, Pattern::Listbox, |list, _, app| {
                let current = list.selected().first().copied().unwrap_or(0);
                let mut root = PatternNode::new("fruit", Role::ListBox);
                root.name = "Fruit".into();
                root.focus = Some(list.focus_handle(app));
                root.tab_stop = true;
                root.active_descendant = Some(current.to_string());
                let nodes = std::iter::once(root)
                    .chain(labels.iter().enumerate().map(|(index, label)| {
                        let mut part = PatternNode::new(index.to_string(), Role::ListBoxOption);
                        part.focus = list.option_focus_handle(index).cloned();
                        part.name = (*label).into();
                        part.parent = Some("fruit".into());
                        part.selected = Some(list.selected().contains(&index));
                        part
                    }))
                    .collect();
                PatternSnapshot {
                    nodes,
                    orientation: Orientation::Vertical,
                    ..Default::default()
                }
            });
            result.unwrap();
            assert_eq!(view.read(|v, _, _| v.selected().to_vec()), [0]);
            assert!(events.events().contains(&ListChanged(vec![2])));
        }
    }

    #[gpui::test]
    fn diagnoses_composite_navigation_into_hidden_subtree_and_missing_typeahead(
        cx: &mut TestAppContext,
    ) {
        let mut view = mount(cx, |_, cx| ListFixture {
            focus: cx.focus_handle().tab_stop(true),
            current: 0,
            home: true,
            end: true,
            arrows: true,
            hidden_middle: false,
        });
        let hidden = check_pattern(&mut view, Pattern::Listbox, |list, w, a| {
            let mut snapshot = list.snapshot(w, a);
            let mut group = PatternNode::new("hidden", Role::Group);
            group.parent = Some("options".into());
            group.visible = false;
            snapshot.nodes[2].parent = Some("hidden".into());
            snapshot.nodes.push(group);
            snapshot
        })
        .unwrap_err();
        assert!(hidden.to_string().contains("lost accessible focus on down"));

        let typeahead = check_pattern(&mut view, Pattern::Listbox, |list, w, a| {
            let mut snapshot = list.snapshot(w, a);
            snapshot.nodes[3].name = "Zebra".into();
            snapshot
        })
        .unwrap_err();
        assert!(
            typeahead
                .to_string()
                .contains("typing 'z' should move focus to 2")
        );
    }

    #[gpui::test]
    fn checks_native_toolbar_roving_focus_and_direction(cx: &mut TestAppContext) {
        use crate::{
            basic::{GroupItem, Toolbar},
            navigation::RovingFocus,
        };

        let labels = ["Bold", "Italic", "Underline"];
        let mut view = mount(cx, |_, cx| {
            Toolbar::new(
                "Format",
                labels.map(|name| GroupItem::new(name, name)).into(),
                cx,
            )
        });
        view.keys("tab");
        let first = view.read(|_, window, app| window.focused(app).unwrap());
        view.keys("right");
        let second = view.read(|_, window, app| window.focused(app).unwrap());
        view.keys("right");
        let third = view.read(|_, window, app| window.focused(app).unwrap());
        assert_ne!(first, second);
        assert_ne!(second, third);
        view.keys("home");
        let handles = [first, second, third];
        check_pattern(&mut view, Pattern::Toolbar, |_, _, _| {
            let mut root = PatternNode::new("toolbar", Role::Toolbar);
            root.name = "Format".into();
            let nodes = std::iter::once(root)
                .chain(labels.into_iter().zip(&handles).enumerate().map(
                    |(index, (label, handle))| {
                        let mut part = PatternNode::new(label, Role::Button);
                        part.name = label.into();
                        part.parent = Some("toolbar".into());
                        part.focus = Some(handle.clone());
                        part.tab_stop = index == 0;
                        part
                    },
                ))
                .collect();
            PatternSnapshot {
                nodes,
                ..Default::default()
            }
        })
        .unwrap();
        drop(view);

        let generation = std::cell::Cell::new(0);
        let entry = std::cell::RefCell::new(None);
        check_direction(
            cx,
            |direction, _, cx| {
                generation.set(generation.get() + 1);
                let mut toolbar = Toolbar::new(
                    "Format",
                    labels.map(|name| GroupItem::new(name, name)).into(),
                    cx,
                );
                toolbar.set_navigation(
                    RovingFocus {
                        rtl: direction == Direction::Rtl,
                        orientation: crate::navigation::Orientation::Horizontal,
                        ..RovingFocus::default()
                    },
                    cx,
                );
                entry.replace(Some(toolbar.focus_handle(cx)));
                toolbar
            },
            |_, window, app| {
                let focused = window.focused(app);
                DirectionOutcome {
                    focus: focused.as_ref().map(|handle| {
                        if Some(handle) == entry.borrow().as_ref() {
                            "entry"
                        } else {
                            "command"
                        }
                        .into()
                    }),
                    state: json!({ "tabStop": format!("mount-{}-format", generation.get()) }),
                }
            },
        )
        .unwrap();
    }

    #[gpui::test]
    fn reports_unnamed_native_accordion_trigger(cx: &mut TestAppContext) {
        use crate::{
            basic::{Accordion, AccordionItem},
            controls::AccordionMode,
        };

        let mut view = mount(cx, |_, cx| {
            Accordion::new(
                "Shipping",
                vec![AccordionItem::new("shipping", "", |_, _| {
                    div().child("Ships in a day.")
                })],
                AccordionMode::Multiple,
                cx,
            )
        });
        let error = check_pattern(&mut view, Pattern::Accordion, |accordion, _, app| {
            let mut trigger = PatternNode::new("shipping", Role::Button);
            trigger.focus = Some(accordion.focus_handle(app));
            trigger.controls.push("panel".into());
            let open = !accordion.open_items().is_empty();
            trigger.expanded = Some(open);
            let mut panel = PatternNode::new("panel", Role::Group);
            panel.visible = open;
            PatternSnapshot {
                nodes: vec![trigger, panel],
                ..Default::default()
            }
        })
        .unwrap_err();
        assert_eq!(
            error.problems(),
            ["shipping (Button) needs an accessible name"]
        );
        assert!(view.read(|accordion, _, _| accordion.open_items().is_empty()));
    }

    #[gpui::test]
    fn compares_alignment_values_and_generated_state_ids(cx: &mut TestAppContext) {
        let next_id = std::cell::Cell::new(0);
        check_direction(cx, |dir, _, cx| {
            next_id.set(next_id.get() + 1);
            Fixture::new(cx, dir, true)
        }, |view, window, _| DirectionOutcome {
            focus: view.focus.is_focused(window).then(|| "alignment".into()),
            state: json!({
                "tabStop": format!("mount-{}-alignment", next_id.get()),
                "align": if view.position > 0 { "right" } else if view.position < 0 { "left" } else { "center" }
            }),
        }).unwrap();
        let error = check_direction(cx, |dir, _, cx| Fixture::new(cx, dir, false), |view, window, _| {
            DirectionOutcome {
                focus: view.focus.is_focused(window).then(|| "alignment".into()),
                state: json!({"align": if view.position > 0 { "right" } else if view.position < 0 { "left" } else { "center" }}),
            }
        }).unwrap_err();
        assert!(error.to_string().contains(
            r#"leaves state {"align":"right"}, but left in RTL leaves state {"align":"left"}"#
        ));
        assert!(cx.read(|app| app.windows().is_empty()));
    }

    #[gpui::test]
    fn checks_native_tree_branches_typeahead_and_hidden_descendants(cx: &mut TestAppContext) {
        use crate::{
            collections::{Tree as Model, TreeNode},
            tree_view::{Tree, TreeEvent, TreeOptions},
        };

        let parts = [
            ("src", "Source", None, true),
            ("index", "Index", Some("src"), false),
            ("docs", "Docs", None, false),
            ("readme", "Readme", None, false),
        ];
        for rtl in [false, true] {
            let mut view = mount(cx, |_, cx| {
                let model = Model::new(parts.map(|(key, label, parent, branch)| TreeNode {
                    key: key.into(),
                    parent: parent.map(Into::into),
                    branch,
                    disabled: false,
                    data: label.into(),
                }))
                .unwrap();
                Tree::new(
                    "Files",
                    model,
                    TreeOptions {
                        rtl,
                        ..Default::default()
                    },
                    cx,
                )
            });
            let log = view.record::<TreeEvent>();
            let project = |tree: &Tree, _: &Window, app: &App| {
                let mut root = PatternNode::new("tree", Role::Tree);
                root.name = "Files".into();
                root.active_descendant = tree.highlighted().map(ToString::to_string);
                root.focus = Some(tree.focus_handle(app));
                root.tab_stop = true;
                let open = tree.expanded().iter().any(|key| key.as_ref() == "src");
                let mut group = PatternNode::new("src-children", Role::Group);
                group.parent = Some("src".into());
                group.visible = open;
                let mut nodes = vec![root, group];
                nodes.extend(parts.map(|(key, label, parent, branch)| {
                    let mut item = PatternNode::new(key, Role::TreeItem);
                    item.name = label.into();
                    item.parent = Some(
                        if parent.is_some() {
                            "src-children"
                        } else {
                            "tree"
                        }
                        .into(),
                    );
                    item.expanded = branch.then_some(open);
                    item
                }));
                PatternSnapshot {
                    nodes,
                    orientation: Orientation::Vertical,
                    direction: if rtl { Direction::Rtl } else { Direction::Ltr },
                }
            };
            check_pattern(&mut view, Pattern::Tree, project).unwrap();
            let events = log.events();
            assert!(events.contains(&TreeEvent::Expanded(vec!["src".into()])));
            assert!(events.contains(&TreeEvent::Highlighted("index".into())));
            assert!(view.read(|tree, _, _| tree.expanded().is_empty()));

            let error = check_pattern(&mut view, Pattern::Tree, |tree, window, app| {
                let mut projection = project(tree, window, app);
                projection.nodes[2].expanded = None;
                projection
            })
            .unwrap_err();
            assert!(
                error
                    .to_string()
                    .contains("src has child items but no expanded state")
            );
        }
    }

    struct PlaylistFixture {
        reorder: Rc<RefCell<crate::dnd::Reorder>>,
        drag: crate::dnd::DragBinding,
        first: FocusHandle,
        direction: Direction,
    }

    impl Render for PlaylistFixture {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(self.drag.listener()).children(
                ["Intro", "Verse", "Chorus"].into_iter().map(|label| {
                    let row = div()
                        .id(label)
                        .debug_selector(move || label.into())
                        .w(px(120.))
                        .h(px(32.))
                        .child(label);
                    match label {
                        "Intro" => row.track_focus(&self.first).on_key_down(cx.listener(
                            |this, event, window, cx| {
                                this.reorder
                                    .borrow_mut()
                                    .key_down(event, "Intro", this.direction == Direction::Rtl, 3)
                                    .apply(window, cx);
                            },
                        )),
                        "Chorus" => self.drag.handle(row),
                        _ => row,
                    }
                }),
            )
        }
    }

    #[gpui::test]
    fn reorders_playlist_with_native_keyboard_and_pointer_dispatch(cx: &mut TestAppContext) {
        use crate::{
            dnd::{
                BindDragOptions, DragEnd, MoveReason, ReorderOptions, ReorderOrientation,
                bind_drag, create_reorder, reorder_message,
            },
            layout::ReorderInput,
        };
        use gpui::{Bounds, size};

        let labels = ["Intro", "Verse", "Chorus"];
        for (pointer, orientation, direction, keys) in [
            (
                false,
                ReorderOrientation::Vertical,
                Direction::Ltr,
                "tab space down space",
            ),
            (
                false,
                ReorderOrientation::Horizontal,
                Direction::Ltr,
                "tab space right space",
            ),
            (
                false,
                ReorderOrientation::Horizontal,
                Direction::Rtl,
                "tab space left space",
            ),
            (true, ReorderOrientation::Vertical, Direction::Ltr, ""),
        ] {
            let changes = Rc::new(RefCell::new(Vec::new()));
            let announced = Rc::new(RefCell::new(Vec::new()));
            let record_change = changes.clone();
            let record_announcement = announced.clone();
            let reorder = Rc::new(RefCell::new(create_reorder(
                labels.map(String::from).into(),
                ReorderOptions {
                    orientation,
                    set: Some(Box::new(move |order, reason| {
                        record_change.borrow_mut().push((order.to_vec(), reason));
                        true
                    })),
                    announce: Some(Box::new(move |message| {
                        record_announcement
                            .borrow_mut()
                            .push(reorder_message(&message));
                    })),
                    ..Default::default()
                },
            )));
            let start = reorder.clone();
            let step = reorder.clone();
            let end = reorder.clone();
            let drag = bind_drag(
                BindDragOptions {
                    threshold: px(6.),
                    cancel_on_escape: true,
                },
                move |_, _, _| start.borrow_mut().grab("Chorus", ReorderInput::Pointer),
                move |sample, _, _| {
                    let bounds = labels.into_iter().enumerate().map(|(index, label)| {
                        (
                            label,
                            Bounds::new(
                                point(px(0.), px(32. * index as f32)),
                                size(px(120.), px(32.)),
                            ),
                        )
                    });
                    step.borrow_mut()
                        .pointer_position(sample.event.position, false, bounds);
                },
                move |reason, _, _| match reason {
                    DragEnd::Released(_) => {
                        end.borrow_mut().drop();
                    }
                    DragEnd::Canceled(_) => {
                        end.borrow_mut().cancel();
                    }
                },
            );
            let mut view = mount(cx, |_, cx| PlaylistFixture {
                reorder: reorder.clone(),
                drag,
                first: cx.focus_handle().tab_stop(true),
                direction,
            });
            let expected = if pointer {
                let from = view.part("Chorus").unwrap();
                let to = view.part("Intro").unwrap();
                view.drag(from, to, Modifiers::default());
                (["Chorus", "Intro", "Verse"], MoveReason::Drag)
            } else {
                view.keys(keys);
                assert_eq!(
                    announced.borrow().last().unwrap(),
                    "Dropped Intro at position 2 of 3."
                );
                (["Verse", "Intro", "Chorus"], MoveReason::MoveKey)
            };
            assert_eq!(reorder.borrow().committed(), expected.0);
            assert_eq!(
                *changes.borrow(),
                [(expected.0.map(String::from).to_vec(), expected.1)]
            );
        }
    }

    #[gpui::test]
    fn checks_native_dialog_and_alert_dialog_focus_and_escape(cx: &mut TestAppContext) {
        use crate::overlays::{AlertDialog, Dialog, Modality, OverlayHost};

        for (pattern, role, modality) in [
            (Pattern::Dialog, Role::Dialog, Modality::Modal),
            (Pattern::Dialog, Role::Dialog, Modality::NonModal),
            (Pattern::Dialog, Role::Dialog, Modality::TrapFocus),
            (Pattern::AlertDialog, Role::AlertDialog, Modality::Modal),
        ] {
            let mut view = mount(cx, OverlayHost::empty);
            let host = view.root().clone();
            let (layer, handles) = view.context().update(|window, app| {
                let handles = [
                    app.focus_handle().tab_stop(true),
                    app.focus_handle().tab_stop(true),
                ];
                let buttons = handles.clone();
                let body =
                    move |_: &mut Window, _: &mut Context<crate::overlays::Popup>| {
                        div()
                            .children(buttons.iter().zip(["Cancel", "Save"]).map(
                                |(handle, label)| {
                                    div()
                                        .id(label)
                                        .role(Role::Button)
                                        .aria_label(label)
                                        .track_focus(handle)
                                },
                            ))
                            .into_any_element()
                    };
                let popup = if role == Role::AlertDialog {
                    AlertDialog::build("Settings", body)
                } else {
                    Dialog::build("Settings", body).modality(modality)
                }
                .focus_targets(Some(handles[0].clone()), None);
                let layer = host.update(app, |host, cx| host.open(popup, window, cx).0);
                (layer, handles)
            });
            view.settle();
            let tree = view.accessibility_tree().unwrap();
            assert!(tree["nodes"].as_object().unwrap().values().any(|node| {
                node["aria"]["role"] == format!("{role:?}") && node["aria"]["label"] == "Settings"
            }));
            check_pattern(&mut view, pattern, |host, _, _| {
                let mut dialog = PatternNode::new("dialog", role);
                dialog.name = "Settings".into();
                dialog.visible = host.top() == Some(layer);
                dialog.modal = modality == Modality::Modal;
                let nodes = std::iter::once(dialog)
                    .chain(
                        handles
                            .iter()
                            .zip(["Cancel", "Save"])
                            .map(|(handle, label)| {
                                let mut button = PatternNode::new(label, Role::Button);
                                button.name = label.into();
                                button.parent = Some("dialog".into());
                                button.focus = Some(handle.clone());
                                button.tab_stop = true;
                                button
                            }),
                    )
                    .collect();
                PatternSnapshot {
                    nodes,
                    ..Default::default()
                }
            })
            .unwrap();
            assert!(view.read(|host, _, _| host.top().is_none()));
        }
    }

    #[gpui::test]
    fn dialog_probes_tab_boundaries_and_reports_stalled_focus(cx: &mut TestAppContext) {
        struct DialogFixture {
            open: bool,
            stall: bool,
            modal: bool,
            handles: [FocusHandle; 3],
        }

        impl Render for DialogFixture {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                div()
                    .child(
                        div()
                            .id("outside")
                            .role(Role::Button)
                            .aria_label("After")
                            .track_focus(&self.handles[2]),
                    )
                    .when(self.open, |root| {
                        root.child(
                            div()
                                .id("box")
                                .role(Role::Dialog)
                                .aria_label("Box")
                                .on_key_down(cx.listener(
                                    |this, event: &KeyDownEvent, window, cx| {
                                        match event.keystroke.key.as_str() {
                                            "tab" if this.stall => {
                                                window.prevent_default();
                                                cx.stop_propagation();
                                            }
                                            "escape" => {
                                                this.open = false;
                                                cx.notify();
                                            }
                                            _ => {}
                                        }
                                    },
                                ))
                                .children(["one", "two"].into_iter().zip(&self.handles).map(
                                    |(id, handle)| {
                                        div()
                                            .id(id)
                                            .role(Role::Button)
                                            .aria_label(id)
                                            .track_focus(handle)
                                    },
                                )),
                        )
                    })
            }
        }

        for (modal, stall, expected) in [
            (
                true,
                true,
                vec![
                    "box kept focus on one on tab",
                    "box kept focus on one on shift-tab",
                ],
            ),
            (
                true,
                false,
                vec![
                    "box lost modal focus on tab",
                    "box lost modal focus on shift-tab",
                ],
            ),
            (false, false, vec![]),
        ] {
            let mut view = mount(cx, |window, cx| {
                let handles = std::array::from_fn(|_| cx.focus_handle().tab_stop(true));
                handles[0].focus(window, cx);
                DialogFixture {
                    open: true,
                    stall,
                    modal,
                    handles,
                }
            });
            let result = check_pattern(&mut view, Pattern::Dialog, |fixture, _, _| {
                let mut dialog = PatternNode::new("box", Role::Dialog);
                dialog.name = "Box".into();
                dialog.modal = fixture.modal;
                dialog.visible = fixture.open;
                let nodes = std::iter::once(dialog)
                    .chain(
                        ["one", "two", "outside"]
                            .into_iter()
                            .zip(&fixture.handles)
                            .map(|(id, handle)| {
                                let mut part = PatternNode::new(id, Role::Button);
                                part.name = id.into();
                                part.focus = Some(handle.clone());
                                part.tab_stop = true;
                                part.parent = (id != "outside").then(|| "box".into());
                                part
                            }),
                    )
                    .collect();
                PatternSnapshot {
                    nodes,
                    ..Default::default()
                }
            });
            if expected.is_empty() {
                result.unwrap();
            } else {
                assert_eq!(result.unwrap_err().problems(), expected);
            }
            assert!(!view.read(|fixture, _, _| fixture.open));
        }
    }

    #[gpui::test]
    fn checks_native_disclosure_enter_space_and_accessible_name(cx: &mut TestAppContext) {
        use crate::basic::{Collapsible, CollapsibleChanged};

        for name in ["Details", ""] {
            let mut view = mount(cx, |_, cx| Collapsible::new(name, false, |_, _| div(), cx));
            let events = view.record::<CollapsibleChanged>();
            let outcome = check_pattern(&mut view, Pattern::Disclosure, |disclosure, _, app| {
                let mut trigger = PatternNode::new("details", Role::DisclosureTriangle);
                trigger.name = name.into();
                trigger.expanded = Some(disclosure.is_open());
                trigger.controls.push("details-panel".into());
                trigger.focus = Some(disclosure.focus_handle(app));
                let mut panel = PatternNode::new("details-panel", Role::Group);
                panel.visible = disclosure.is_open();
                PatternSnapshot {
                    nodes: vec![trigger, panel],
                    ..Default::default()
                }
            });
            if name.is_empty() {
                assert_eq!(
                    outcome.unwrap_err().problems(),
                    ["details (DisclosureTriangle) needs an accessible name"]
                );
            } else {
                outcome.unwrap();
            }
            assert_eq!(
                events.events(),
                [true, false, true, false].map(CollapsibleChanged)
            );
            assert!(!view.read(|disclosure, _, _| disclosure.is_open()));
        }
    }

    #[gpui::test]
    fn checks_native_menu_keyboard_open_escape_reopen_and_activation(cx: &mut TestAppContext) {
        use crate::menus::{Menu, MenuEntry, MenuItem, MenuOpenChanged, MenuSelection, MenuSource};
        let labels = ["Copy", "Delete", "Export"];
        let mut view = mount(cx, |window, cx| {
            Menu::new(
                "Actions",
                labels
                    .into_iter()
                    .map(|label| MenuEntry::Item(MenuItem::action(label, label)))
                    .collect(),
                window,
                cx,
            )
        });
        let opening = view.record::<MenuOpenChanged>();
        let selected = view.record::<MenuSelection>();
        view.keys("tab enter");
        assert_eq!(opening.events(), [MenuOpenChanged(Some("Actions".into()))]);
        check_pattern(&mut view, Pattern::Menu, |menu, _, app| {
            let open = menu.value().is_some();
            let mut trigger = PatternNode::new("trigger", Role::Button);
            trigger.name = "Actions".into();
            trigger.expanded = Some(open);
            trigger.controls.push("menu".into());
            trigger.focus = (!open).then(|| menu.focus_handle(app));
            trigger.tab_stop = true;
            let mut popup = PatternNode::new("menu", Role::Menu);
            popup.visible = open;
            popup.focus = open.then(|| menu.focus_handle(app));
            popup.active_descendant = menu.highlighted().map(|item| item.value.to_string());
            let mut nodes = vec![trigger, popup];
            nodes.extend(labels.iter().map(|label| {
                let mut item = PatternNode::new(*label, Role::MenuItem);
                item.name = (*label).into();
                item.parent = Some("menu".into());
                item
            }));
            PatternSnapshot {
                nodes,
                orientation: Orientation::Vertical,
                ..Default::default()
            }
        })
        .unwrap();
        assert_eq!(selected.events().len(), 1);
        assert_eq!(selected.events()[0].source, MenuSource::Keyboard);
        assert_eq!(selected.events()[0].path.last().unwrap().as_ref(), "Copy");
        assert!(view.read(|menu, _, _| menu.value().is_some()));
    }

    struct ComboFixture {
        focus: FocusHandle,
        open: bool,
        active: Option<usize>,
        controls_popup: bool,
        close_popup: bool,
    }

    impl ComboFixture {
        fn snapshot(&self, _: &Window, _: &App) -> PatternSnapshot {
            let mut control = PatternNode::new("input", Role::EditableComboBox);
            control.name = "Fruit".into();
            control.expanded = Some(self.open);
            control.focus = Some(self.focus.clone());
            control.tab_stop = true;
            if self.controls_popup {
                control.controls.push("popup".into());
            }
            control.active_descendant = self.active.map(|index| format!("fruit-{index}"));
            let mut popup = PatternNode::new("popup", Role::ListBox);
            popup.visible = self.open;
            popup.name = "Suggestions".into();
            let mut nodes = vec![control, popup];
            nodes.extend(["Apple", "Banana", "Cherry"].into_iter().enumerate().map(
                |(index, label)| {
                    let mut part = PatternNode::new(format!("fruit-{index}"), Role::ListBoxOption);
                    part.name = label.into();
                    part.parent = Some("popup".into());
                    part.selected = Some(false);
                    part
                },
            ));
            PatternSnapshot {
                nodes,
                orientation: Orientation::Vertical,
                ..Default::default()
            }
        }
    }

    impl Render for ComboFixture {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .child(
                    div()
                        .id("input")
                        .role(Role::EditableComboBox)
                        .aria_label("Fruit")
                        .aria_expanded(self.open)
                        .track_focus(&self.focus)
                        .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                            match event.keystroke.key.as_str() {
                                "down" => {
                                    this.open = true;
                                    this.active =
                                        Some(this.active.map_or(0, |index| (index + 1).min(2)));
                                }
                                "up" if this.open => {
                                    this.active = this.active.map(|index| index.saturating_sub(1))
                                }
                                "home" | "a" if this.open => this.active = Some(0),
                                "b" if this.open => this.active = Some(1),
                                "end" | "c" if this.open => this.active = Some(2),
                                "escape" if this.close_popup => {
                                    this.open = false;
                                    this.active = None;
                                }
                                _ => return,
                            }
                            cx.notify();
                        })),
                )
                .when(self.open, |root| {
                    root.child(
                        div()
                            .id("popup")
                            .role(Role::ListBox)
                            .aria_label("Suggestions")
                            .children(["Apple", "Banana", "Cherry"].map(|name| {
                                div()
                                    .id(name)
                                    .role(Role::ListBoxOption)
                                    .aria_label(name)
                                    .aria_selected(false)
                            })),
                    )
                })
        }
    }

    #[gpui::test]
    fn checks_open_listbox_with_only_its_combobox_as_tab_stop(cx: &mut TestAppContext) {
        let mut view = mount(cx, |_, cx| ComboFixture {
            focus: cx.focus_handle().tab_stop(true),
            open: true,
            active: Some(0),
            controls_popup: true,
            close_popup: true,
        });
        check_pattern(&mut view, Pattern::Listbox, ComboFixture::snapshot).unwrap();
        assert_eq!(view.read(|combo, _, _| combo.active), Some(0));
    }

    #[gpui::test]
    fn checks_controlled_combobox_popup_and_restores_initial_open_state(cx: &mut TestAppContext) {
        for (open, owns, closes, expected) in [
            (false, true, true, None),
            (true, true, true, None),
            (false, false, true, Some("controlled popup")),
            (false, true, false, Some("remains open after Escape")),
        ] {
            let mut view = mount(cx, |_, cx| ComboFixture {
                focus: cx.focus_handle().tab_stop(true),
                open,
                active: open.then_some(0),
                controls_popup: owns,
                close_popup: closes,
            });
            let result = check_pattern(&mut view, Pattern::Combobox, ComboFixture::snapshot);
            if let Some(expected) = expected {
                assert!(result.unwrap_err().to_string().contains(expected));
            } else {
                result.unwrap();
                assert_eq!(view.read(|v, _, _| v.open), open);
                assert!(view.read(|_, w, a| w.focused(a).is_none()));
            }
        }
    }

    #[test]
    fn windowless_part_reads_and_fresh_render_comparison() {
        let render = || PartSnapshot {
            attrs: Role::Button,
            state: true,
            present: true,
        };
        let part = check_server(render).unwrap();
        assert_eq!(part_attrs(&part), &Role::Button);
        assert!(part_state(&part));
        assert!(part_present(&part));
        let mut renders = 0;
        assert!(
            check_server(|| {
                renders += 1;
                renders
            })
            .is_err()
        );
    }
}
