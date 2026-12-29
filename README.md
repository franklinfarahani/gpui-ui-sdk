# UI SDK for GPUI

`gpui-ui-sdk` is an independent Rust port of [Vercel's UI SDK](https://github.com/vercel-labs/ui)
for [GPUI](https://github.com/zed-industries/gpui), the UI framework from Zed Industries.
Compose unstyled parts and supply their appearance in your GPUI view.
The parts handle keyboard navigation, selection and focus. The desktop
examples show how to share a palette across controls.

**Developer preview.** The API can change. Pin your app to a commit you've tested.

[Try Select](#run-the-desktop-example) · [Known differences](https://github.com/franklinfarahani/gpui-ui-sdk/blob/main/PORT.md#known-differences) · [Roadmap](https://github.com/franklinfarahani/gpui-ui-sdk/blob/main/ROADMAP.md) · [Contributing](https://github.com/franklinfarahani/gpui-ui-sdk/blob/main/CONTRIBUTING.md)

I used AI coding agents to write and review most of the code and tests.
The port doesn't yet match every UI SDK interaction. If a control behaves
differently in your app, [report the steps to reproduce it](https://github.com/franklinfarahani/gpui-ui-sdk/issues/new/choose).

## Run the desktop example

The desktop runner opens the same examples as the component guides.

You'll need Rust 1.100 or later and a GPUI desktop backend. The repository
pins Rust 1.100.1 through rustup. On Linux, use X11 or Wayland with a Vulkan
driver. On Ubuntu 24.04, install the build dependencies and Mesa for software
rendering.

```sh
sudo apt-get update
sudo apt-get install build-essential pkg-config libfontconfig1-dev libfreetype-dev \
  libwayland-dev libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev \
  libvulkan1 mesa-vulkan-drivers fonts-dejavu-core
```

Clone the repository and run the Select demo.

```sh
git clone https://github.com/franklinfarahani/gpui-ui-sdk.git
cd gpui-ui-sdk
cargo run --locked --example demos -- select/demo
```

Focus **Role** and press Down to open the list. Use the arrow keys to
highlight an option, then Enter to choose it or Escape to cancel.
Run `cargo run --locked --example demos` to list every available demo.

## Use it in your app

If your app and this repository share a parent directory, add these dependencies
to your app's `Cargo.toml`. Only the tool client example needs `serde_json`.

```toml
[dependencies]
gpui = "0.3"
gpui-ui-sdk = { path = "../gpui-ui-sdk" }
serde_json = "1"
```

For a Git dependency, replace `path` with
`git = "https://github.com/franklinfarahani/gpui-ui-sdk.git"` and
`rev = "<commit SHA>"` in the same table.

Keep a controller on the view and compose the picker in `render`. Pass the
choices to `items` so the agent can select a host before the popup first
opens. `SelectContent` renders those choices automatically. An app that
only needs a picker can omit the agent binding.

```rust
use gpui::{Context, Entity, Window, prelude::*};
use gpui_ui_sdk::lists::ListItem;
use gpui_ui_sdk::select::{
    Select, SelectBinding, SelectContent, SelectController,
    SelectLabel, SelectTrigger, SelectValue,
};

struct Assignment {
    picker: SelectController,
    host: Entity<SelectBinding>,
}

impl Assignment {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let picker = SelectController::new();
        let host = cx.new(|cx| SelectBinding::new("Host", &picker, window, cx));
        Self { picker, host }
    }
}

impl Render for Assignment {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Select::new()
            .controller(&self.picker)
            .items(["Ada", "Grace", "Margaret"].map(|name| ListItem::new(name, name)))
            .child(SelectLabel::new().child("Host"))
            .child(SelectTrigger::new().child(SelectValue::new().placeholder("Unassigned")))
            .child(SelectContent::new())
    }
}
```

Your app handles Tab and Shift+Tab when a control leaves them unhandled.
The demo runner calls `Window::focus_next` and `Window::focus_prev` for those keys.
The crate installs no global keybindings.

## Combine controls in a view

### Forms and pickers

Compose controls inside `form::Form`. Use `field::Field` for a label,
description, and validation messages. Controls join the enclosing form
automatically. For an external control, pass the form's ID to its `form`
option in the same window.

The form focuses the first invalid control on submission. Its `on_submit`
callback receives `form::FormData`, which retains repeated names, local
file selections, and clipboard bytes. Use `form::FormController` to submit
or reset from another part of the view. Reset restores configured defaults.

Enter in an Input requests implicit submission. For a multiline editor,
set `Textarea::submit_shortcut` to `TextareaShortcut::Enter` or
`TextareaShortcut::ModEnter`. A textarea's own `on_submit` callback
takes precedence over the form.

- Use `select::Select` for a choice from a popup. Supply `item_to_value` for
  stable keys and `item_to_label` for the text a user sees. The same callbacks
  work on `listbox::Listbox` and `combobox::Combobox`.
- Use `combobox::Combobox` to filter choices while typing. Use
  `autocomplete::Autocomplete` for free text with optional suggestions.
  Set `inline_complete` to preview the suffix of a matching suggestion.
  For controller writes, pass the reason type for that operation. For example,
  `set_query` takes `ComboboxQueryChangeReason` in its options, while
  `clear` takes `ComboboxValueChangeReason`. Use `Default::default()` for
  an imperative write without an input event. Change callbacks also carry the
  operation’s reason type. Match on its variants or use `details.reason.as_ref()`
  for the upstream spelling, such as `"item-press"`. For `open` on Select, Combobox
  or Autocomplete, pass `lists::ListOpenOptions` with an optional open reason,
  input event and cancellation signal.
- For commands that lead to another page, set `command::CommandDataItem::items`.
  The Command controller can push and pop pages and restore the previous query.
- In a segmented date or time editor, cancel a proposed edit in `on_value_change`.
  With `set_controlled_value`, your app decides when to display the new value.
- On Linux, enable `desktop-portal` and call `ColorPicker::with_portal_eyedropper`
  to sample a color on screen. Other hosts can supply an asynchronous picker
  with `ColorPicker::with_eyedropper`.

### Overlays and layout

Keep a `dialog::Dialog` or `drawer::Drawer` in the view and bind its parts
to the same root. Bind `DrawerContent` to a focus handle and supply the panel
layout. The window layer manages dismissal and focus return. Use
`set_parent` to connect roots created independently. Mount
`overlays::OverlayHost` for custom surfaces that use the host API.

For a split view, compose `resizable::Resizable` with panels and handles.
Use `on_layout_change` to reject a resize and `on_layout_commit` to save the
result. A `scroll_area::ScrollAreaViewport` shares its scroll handle with
nested SDK drag targets.

### Sliders and custom rendering

Compose `slider::Slider` with a control, track, indicator and one thumb per
value. For a range, pass `.default_value([20., 80.])` and give each thumb an
index. Use `on_value_change` for live feedback and `on_value_commit` for
completed edits. The application supplies its own layout and colors.

For a custom canvas, use `canvas::create_viewport` for pan and zoom and
`canvas::create_connect` for port connections. Supply measured bounds in
window coordinates. The `direct_manipulation` module provides moving,
resizing, press and hold, preview and swipe behavior.

## In-process automation and undo

For the Page API, call `page::create_agent` once per window. Register
controls on `page.entity()` so the page policy covers their actions.
Use `page::create_history` for its timeline. For a standalone host with
a bounded native journal, create an `agent::Agent` as shown below.
Both run inside your app and open no network listener. Register only
the views you want to expose. The registry holds weak references, so
your app must keep the views alive.

After the first render, register the host binding and select Ada. Use
`act` from outside the window update when the control can apply the change
immediately. Inside a window update, use `call_in` with the active window.

```rust
use gpui::{Context, Entity};
use gpui_ui_sdk::{select::SelectBinding, agent::{Access, Agent, Failure}, page::AgentStep};

fn assign(host: &Entity<SelectBinding>, cx: &mut Context<Agent>) -> Result<Agent, Failure> {
    let mut agent = Agent::new(64);
    let target = agent.track(host, Access::Interactive, cx);
    agent.act(&[AgentStep {
        r#ref: target,
        action: "setValue".into(),
        args: vec!["Ada".into()],
    }], cx)?;
    Ok(agent)
}
```

### Find a control and limit access

`PageAgent::snapshot` and `PageAgent::query` list up to 100 controls. A
snapshot keeps open controls in view. The `more` entry counts omissions,
and a snapshot's `closed` entry lists inactive sections in `state["closed"]`.
Use a query with `within` to inspect a control beyond the limit. Use
`track_in_row` to distinguish controls with the same label. A snapshot can
retain up to 50 previously visible public fields after they unmount. A control
with the same kind, name and row can reclaim its reference when it remounts.
Use `place` to identify a collapsed section. A closed query can still find
its controls. Call `remove` to revoke the reference and forget the saved
field before placing sensitive data in a previously public control.

Choose access per view. Both `bind` and `track` redact the kinds `password`,
`password-input` and `otp-input` regardless of ASCII case. For a custom kind,
set the access policy explicitly. Use `Access::Secret` or `track_password` for observation
without actions. Use `Access::Redacted` or `track_editable_password` to let an
agent edit a private field. An agent can see whether the field is filled and
whether a password is visible. It cannot compare guesses with `expect`, read
the value or inspect private choices. Supply public labels and section names.
Page staging can write an editable private field. Reverting reports the
failure and leaves the staged value in place when the old value was hidden.
Keep reports private because they include your proposed values.

Use `input::TextAgentBinding` for a mounted Input or Textarea and
`accordion::AccordionAgentBinding` for an Accordion. Give each binding the
controller used by the view and register the binding with `Agent::track`.

Use `Agent::with_overlay_host` and `place_in_layer` to restrict actions to the
active modal. Call `confirm_item` to require approval before an agent selects
or removes a particular option.

Use `call_in` for Select and Combobox writes that need to inspect options
mounted on open. This includes clearing a marked selection. Synchronous
calls refuse these writes when they cannot check the option marks. For
asynchronous Combobox options, supply `agent_choices_ready` so the agent
waits for the marks even if the user already opened the list.

For file inputs, register a `file_input::FileInputBinding` with the same
controller as the mounted root. The agent sees filenames and opaque keys.
Use the key from `query` to remove one of two files with the same name.
The agent can call `removeFile` or `clear`. Adding a file still requires the
native chooser or a file supplied by the app.

`Agent::place_behind` links a control to the tab or section that reveals it.
For example, `Email > Deploy failures` names the section and control separately.
Closed queries and hints in failed actions ask permission to inspect the
section and leave it closed. A write can open it through the parent's
setter. The result lists that change before the edit to the child.

### Run a sequence of actions

`page::AGENT_TOOLS` provides schemas for `snapshot`, `query` and `act`.
The following tool call selects Grace and checks the result. If a step fails,
the agent stops and keeps the changes it already made. An `expect` step
can open an enclosing section with approval. It checks the current public
value, item label or row text after the section opens. A failed check can
include that value or row in its error message.

```rust
use gpui::{App, Entity, Task, Window};
use gpui_ui_sdk::agent::Agent;
use serde_json::{Value, json};

fn choose_host(agent: &Entity<Agent>, window: &Window, cx: &mut App) -> Task<Value> {
    let input = json!({"steps": [
        {"ref":"Host", "action":"setValue", "args":["Grace"]},
        {"ref":"Host", "action":"expect", "args":["Grace"]}
    ]});
    agent.update(cx, |agent, cx| agent.call_in("act", &input, window, cx))
}
```

Await the returned task. The agent runs steps in order. Dropping the task
cancels the remaining steps. A control's owner has about one second to
acknowledge a change. If a button or menu action takes more than 15 seconds,
the agent reports it as pending. The action can still finish on its own.

Use `call_in_with_approval` to approve each write, including navigation steps.
Your callback receives the current target and requested step. Return
`std::future::ready(true)` to approve immediately or a future that waits for
a decision. The page and host share the shorter of their two timeouts.
Cancellation or timeout frees the queue.

### Observe changes and undo edits

Subscribe to `agent::Live` for intermediate values applied by the owner and
`agent::Change` for committed ones. With `agent::observe`, choose `Observation::Live` for every
slider update or `Observation::Committed` for the final value. Checkboxes
and switches report requests before the owner updates the value.
`Agent::subscribe` limits delivery to visible controls and disclosure changes.

You can observe a Select's visibility and search query without adding entries
to its selection history. To undo the agent's changes while keeping later
user edits, call `undo_source(Source::Agent, cx)`. It reports any controls
it couldn't restore.

Use `Agent::seek` to move through history synchronously. Use `seek_in` when the
owner must acknowledge a proposed value. For a controlled number, `seek`
rejects the restore without sending a proposal. Both routes require the
original control to be visible. Synchronous seek and selective undo also
require an idle window action queue.

Page history uses the approval policy passed to `page::create_agent`.
Start `History::seek` or `History::undo_source` inside the history entity's
update and await the returned task outside it. Both report skipped changes.
History asks separately before opening each enclosing section and waits up
to one second for a controlled owner to apply a change. During a seek, edits
branch from the requested position. If every write fails and there are no
intervening edits, the cursor returns to its previous position.
A new edit to the same property, even an unfinished draft, supersedes a
pending restore. An edit elsewhere leaves that restore eligible.

## Coverage and verification

The [port inventory](https://github.com/franklinfarahani/gpui-ui-sdk/blob/main/PORT.md)
maps 55 components, 41 behaviors and 14 utilities to Rust APIs. It also lists
known differences. The [behavior ledger](https://github.com/franklinfarahani/gpui-ui-sdk/blob/main/tests/behavior.tsv)
links Rust tests to individual scenarios in the [pinned UI SDK revision](https://github.com/vercel-labs/ui/tree/21c25165af8272747d029c06a98a1269ea0db729).
A passing test can cover just one assertion in a longer scenario.

Device tests remain open for touch, camera capture, screen-reader
announcements and native input methods.

### Run the Rust checks

```sh
cargo test --locked --all-features --all-targets
cargo test --locked --doc
cargo clippy --locked --all-features --all-targets -- -D warnings
cargo fmt --check
RUSTDOCFLAGS="-D warnings" cargo doc --locked --all-features --no-deps
cargo run --locked --example demos -- --smoke-test
cargo package --locked
```

The smoke test opens a native window and closes it on the second frame.
To test your own views, enable `test-support` in your development dependencies.
Use `testing::mount` to send input, record events and inspect the accessibility tree.

### Compare the port with UI SDK

The Rust tests use checked-in fixtures offline. To regenerate them, run the
following commands in the [source repository](https://github.com/franklinfarahani/gpui-ui-sdk)
with Python 3, Bun 1.4.5 and a local copy of UI SDK. Check the upstream commit
against the pinned revision first. Use the unfiltered test log only after a
successful run on the same source and tests.

```sh
UI=/path/to/vercel-labs-ui
git -C "$UI" rev-parse HEAD
mkdir -p target
cargo test --locked --all-features --all-targets > target/tests.log
python3 tools/check_catalog.py "$UI"
bun tools/reference.ts "$UI" | diff - tests/reference.jsonl
bun tools/date-lexicon.ts | diff - src/dates/lexicon.json
bun tools/date-intl.ts | cmp - src/date/intl.json
bun tools/date-fields.ts | cmp - src/date/utc-fields.json
bun tools/number-intl.ts | cmp - src/number/intl.json
node tools/locale-aliases.mjs | cmp - src/text/locale_aliases.rs
node tools/list-format.mjs | rustfmt --edition 2024 | cmp - src/lists/label_patterns.rs
bun tools/date-periods.ts | cmp - src/date_input/periods.json
bun tools/files-intl.ts | cmp - src/forms/files/intl.json
bun tools/text-fold.ts | cmp - src/text/folding.json
python3 tools/check_behavior.py "$UI" target/tests.log --unmapped > target/unmapped.tsv
```

The ledger checker verifies that each upstream declaration exists and that
the linked Rust test passed. Only the reference fixtures compare the results
of both implementations directly.

## Credits and license

Vercel and the [UI SDK contributors](https://github.com/vercel-labs/ui) designed
the original behaviors and reference cases. Zed Industries and its contributors
build [GPUI](https://gpui.rs/). Neither team maintains this port.
Several keyboard, focus and paste tests draw on examples from Longbridge's
[gpui-base](https://github.com/longbridge/gpui-kit/tree/9c586e3a6ee147841a75aed97a33dcc8f47a870f/crates/base).

The [Apache License 2.0](https://github.com/franklinfarahani/gpui-ui-sdk/blob/main/LICENSE) covers this port.
See [NOTICE](https://github.com/franklinfarahani/gpui-ui-sdk/blob/main/NOTICE)
for source revisions, copyright notices and Unicode data attribution.
