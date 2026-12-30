## UI SDK coverage

This inventory maps the public entry points of [vercel-labs/ui at 21c25165](https://github.com/vercel-labs/ui/tree/21c25165af8272747d029c06a98a1269ea0db729) to Rust.
It tracks the React component pages, core behavior pages and remaining public package
exports, including the public renderer entry. Controls expose unstyled parts.
The demo palette and styles live in `examples/demos`. A row
identifies a starting point, with no guarantee of identical options, events or interaction details.
Use the Rust documentation to follow the links. Enable the `test-support` feature for the testing helpers.

### Public routes

Use the component modules for controls and editors. Tree and Listbox re-export their
shared data types, including `tree::TreeCollectionNode` and `listbox::ListItem`.
Use the item’s `label` for Listbox typeahead. The former `item_to_label`
callback belongs to Select and Combobox. To customize list announcements,
supply a formatter on the control. The default formatter is internal.

Pass the loader first to `async_options::create_async_options`, followed by
`AsyncOptionsOptions` and the GPUI app context. Move the former `load` field
out of the options and return a future directly. A successful load returns
`lists::OptionsPage` or a vector converted with `.into()`. GPUI owns the task
and batches observer notifications. Dropping the subscription disconnects it.

For virtual scrolling, call `lists::create_virtualizer` with
`lists::VirtualizerOptions` and use `lists::VirtualAlign` to position a row.
The public geometry type for gestures is
`direct_manipulation::Point`. Keyboard navigation uses `focus::Orientation` and
`focus::GridNavigation`. Persistent automation controls live in `agent` and
use `forms::CheckedState` for the indeterminate checkbox value.

For Canvas connections, use `direct_manipulation::DraftKey<ConnectDraft>`
to read and write the draft in your state. Pass the full GPUI key event to
`Connect::key_down`. Pass a pointer sample and the original
`kernel::InputEvent` to `pointer_up`, or `None` for a geometry-only host.
The callback receives `canvas::ConnectChange` with the reason and optional
event. GPUI has no document pointer capture, so the host must keep routing
movement and release outside the board until the gesture ends.

For Page automation, use `page::create_agent` and register the GPUI entities
on `PageAgent::entity()`. The page owns its policy and reports public records.
Use `page::create_history` to record its changes. A standalone `agent::Agent`
can instead retain an in-process journal for synchronous native setters.
When migrating a query, use `from: Some(50)` with `within` to skip 50 items.
Leave `from` at `None` for a page-wide search. Core rejects even an explicit
zero offset without a list.

Closed-section searches use registered metadata and leave the original tab and
accordion state intact. Cancelling an action ends temporary option inspection
before the agent reports page values. A section deliberately revealed for a
known target stays open.

Replace `AgentButton::set_pending` with `with_async_action`. Return the
future for the work that blocks another press. `is_pending()` follows
that future until it completes.

For a single-line input, replace `InputController::new()` with
`input::create_input_controller()`. Use `Field::with_state` to read the
field’s presentation state. Set a name on the field or its control and
provide the accessible label through `FieldLabel`. The helpers that collect
field names, labels and state are internal.

Import `FileCapture`, `SelectedFile` and `InMemoryFile` from `file_input`.
Shared validation rules and submitted `FormValue` entries remain in `forms`.

Import `TextareaShortcut` and `TextareaSubmitDetails` from `input`. Both the
composed textarea and the standalone editor pass the text first and the
key event in `details.event`. Replace `details.value` with the first argument.
The standalone editor now emits `text::TextChanged(text)`. Use the composed
textarea’s render state for styling and Field for validation. To veto recall,
cancel `TextChangeReason::HistoryKey` in `on_value_change` in place of
`filter_history`. Arrow-key recall is available on `TextInput` and the
multiline editor. Password editors no longer accept history entries.

Import `create_overlays`, `OVERLAYS`, `Overlays` and `OverlayEntry` from
`overlays` or `page`. Both paths use the same registry definitions. Pass one
registry to the toast queue, confirm controller and view that renders them.
The window’s `OverlayHost` handles custom native surfaces separately.

For an anchored host surface, replace `overlays::Popover::build(title, placement, content)`
with `overlays::Popup::new(title, placement, content).close_on_focus_out(true)`.
For positioning alone, use `platform::position` in place of `overlays::popup`.
Pass anchor bounds to `Placement::new` or update them with `Popup::set_anchor`.
The former `Popup::at` had no effect on public surfaces.

Dialog, Alert Dialog, Drawer, Popover, Hover Card, Tooltip, Menu and Trigger
Menu controllers resolve with
`popups::PopupResultReason::Closed(reason)` or
`popups::PopupResultReason::Unmount`. The enum keeps the unmount outcome
out of close requests and preserves each component's allowed reasons in Rust.
Use the component's payload reason for `open` and its open change reason for
`close`, `toggle` and `set_open`. For example, use
`dialog::DialogOpenChangeReason::ClosePress` for a Dialog close button.
The mounted Alert Dialog shares Dialog's API. Its external controller has the
narrower `AlertDialogOpenChangeReason` type.

For these six popup components, call `configure` on the root. Replacing the
controller leaves pending results with the original root. A detached controller
returns `false` for changes, `None` for the payload and an unmount result for
`open`. Rust requires a typed result where a detached JavaScript method
returns `undefined`. Standalone `create_popup` still works without a root.
The `alert_dialog` module re-exports the shared controller, primitive and
confirmation helpers from `dialog`.

Trigger Menu uses `TriggerMenuData` for initial suggestions in `with_data`,
live replacements in `set_items` and results from `with_loader`. Wrap each
`TriggerMenuDataItem` in `TriggerMenuDataEntry::Item`, or use
`TriggerMenuDataEntry::Text` for a string. Replace `with_groups` with
`with_data` and build each group with `TriggerMenuGroup::entry`. The native
loader drops a superseded future to cancel the request. Replacing or detaching
an editor requests a close if the menu is open. Cancelling that close keeps
the original editor and its match. After a switch, the menu discards the old
match and ignores queued events from the previous editor.
The host owns the accessible properties of an external editor.

For controlled reorder and transfer lists, replace the `controlled` flag
and calls to `replace_order` or `replace_lists` with a `key` callback that
reads the owner’s current value. Return `false` from `set` to veto a move.
An accepted drop stays visible while the owner responds. Call `order()`
or `lists()` on a mutable controller each render to reconcile replies and
removals. Schedule a redraw at `pending_deadline()` to handle an unanswered
drop. This replaces manual `expire_pending` and `reject_pending` calls.
GPUI needs the mutable borrow to refresh the controller and return a
borrowed slice without cloning it again for the view.

Pass the focused item and its key event to `Transfer::keydown`. It handles
the former `ReorderKey`, `key` and `across` commands, including right-to-left
navigation. A handled key can leave the list unchanged at a boundary.
Use `focus_left_from(item)` on transfer and reorder handles so that blur
from another row cannot cancel the pickup.

For tree moves, supply owner rows through `TreeReorderOptions::key` and
validate or record each proposed change in `set`. Use `drop` for a pickup
or `r#move` for a direct move. These return whether the change went through.
Read the moved key, parent, sibling index and reason inside `set`. The
`draft` callback identifies the picked root, while `moving` includes its
descendants.

Read `DragPreview::el` for the current window-space bounds of the floating
copy. It becomes `None` on removal. Replace `preview.bounds()` with a match on
`preview.el`. To migrate `displacement` or `displacement_from`, subtract the
original or current source origin from the floating copy’s origin. The
`layer` callback receives those same bounds.

Pass `window, cx` after the destination when calling `Reorder::r#move`,
`Transfer::r#move` or `TreeReorder::r#move`. These methods use the native
focus tree before the change and after redraw. A bound row can restore a
replacement SDK control at the same position or take focus itself if that
control becomes disabled. For a custom GPUI row, track the part's focus
handle and wrap SDK children with `part.clone().wrap(children)` using
`parts::Provide`. Keep stable handles for plain GPUI controls because GPUI
does not expose their sibling order.

For a controlled draft, use `kernel::settle_draft` and call the returned stop
function on teardown. It observes the owner's value and clears the draft after
one second if the owner keeps the old value. This replaces manual polling with
`DraftSettlement` and the public `LATE_VALUE_WAIT` constant. Reorder and transfer
already track overlapping drops internally.

For per-part subscriptions, declare the fields with `SlotDefinition::selects`
and call `kernel::subscribe` on the part. The callback receives the changed
keys and delivery flags. For every write, use `Store::subscribe`. These paths
replace the Rust-only `Store::select`, `Store::select_keys` and
`Store::select_with_update` projection helpers.

Read options and state through `instance.context().options()` and
`instance.context().store()`. Replace `Store::update` with a `StatePatch` and
call `Store::set` once. Name each field in the patch so subscribers hear
which values changed. Pass `false` for a normal application write.

```rust
use gpui_ui_sdk::kernel::{StatePatch, Store};

let store = Store::new(false, []);
let mut patch = StatePatch::default();
patch.set("muted", |muted| muted, !store.get());
store.set(patch, false);
assert!(store.get());
```

Use `renderer::render_version` to read a primitive's render count and
`renderer::subscribe` for filtered part updates. To draw a change outside
the store, call `PrimitiveContext::notify` with the GPUI app context. This
redraws the owning views without sending a store event. The adapter handles
view attachment and props notifications. Observe kept instances through
`WithFeatures::watch` and release each instance's resources in its returned guard.
When attaching generic metadata, give the result of `factory.with_generic()`
the type `WithGeneric<P, Declaration>` where `Declaration` names a
`PrimitiveGeneric` specialization. The primitive and its slots still determine
the Rust types accepted by the component.

For custom roots, implement `parts::PartSpec` with `standalone` or use
`parts::use_instance` to retain an instance in a GPUI render. Supply typed
props to `PartElement::with_props` at construction. The built-in root hooks
and the intermediate `RenderedPart` are private. Use `instance.part` with
`renderer::attrs` and `renderer::part_state` for inspection. Use the element's
`render` callback to apply the mounted `PartProps` to a custom host.

Import `PanelBinding`, `bind_panel` and `supports_hidden_until_found` from
`motion`. The `drawer` module re-exports the sheet physics presets and type,
snap points, drivers, sides and keyframes.

Import the five gesture functions from `gesture` or `motion`. The old
`motion::gesture` path has been removed. Use `motion::VelocityOptions`
and `motion::SectorOptions` for the optional settings. Rust has no default
arguments, so `motion::rubber_band_with_coefficient` takes the optional
third argument explicitly. Sample a spring with `position(t)` and
`velocity(t)`. The sheet state machine, its effects, and Disclosure's
pending reason and focus helpers are internal to the SDK.

Remove `Input::auto_complete` calls. GPUI has no browser autofill service.
Hosts that support autofill can read `forms::InputHints::auto_complete`.

Custom controls receive the field's validation state in `kernel::Attrs::invalid`.
When constructing `Attrs` with an exhaustive struct literal, supply `invalid`
or use `..Default::default()`. Applying the part props sets AccessKit's invalid
state when the field exposes an error. Date and time input groups include
the field’s description and visible errors. `Field::invalid(false)` suppresses
the group's invalid state and keeps its help text. Application errors supplied through
`Field::invalid` and `FieldError` control presentation. The component’s own
validation determines whether the form submits.

### Components

| Upstream | Rust API |
| --- | --- |
| `accordion` | [`accordion::Accordion`] |
| `alert-dialog` | [`dialog::AlertDialog`] |
| `autocomplete` | [`autocomplete::Autocomplete`] |
| `avatar` | [`avatar::Avatar`] |
| `button` | [`button::Button`] |
| `calendar` | [`calendar::Calendar`] |
| `carousel` | [`carousel::Carousel`] |
| `checkbox` | [`checkbox::Checkbox`] |
| `collapsible` | [`collapsible::Collapsible`] |
| `color-picker` | [`color_picker::ColorPicker`] |
| `combobox` | [`combobox::Combobox`] |
| `command` | [`command::Command`] |
| `date-input` | [`date_input::DateInput`] |
| `date-picker` | [`date_picker::DatePicker`] |
| `dialog` | [`dialog::Dialog`] |
| `drawer` | [`drawer::Drawer`] |
| `field` | [`field::Field`] |
| `file-input` | [`file_input::FileInput`] |
| `hover-card` | [`hover_card::HoverCard`] |
| `image-cropper` | [`image_cropper::ImageCropper`] |
| `input` | [`input::Input`] |
| `label` | [`label::Label`] |
| `listbox` | [`listbox::Listbox`] |
| `menu` | [`menu::Menu`] |
| `menubar` | [`menubar::Menubar`] |
| `meter` | [`meter::Meter`] |
| `navigation-menu` | [`navigation_menu::NavigationMenu`] |
| `number-input` | [`number_input::NumberInput`] |
| `otp-input` | [`otp_input::OtpInput`] |
| `pagination` | [`pagination::Pagination`] |
| `password-input` | [`password_input::PasswordInput`] |
| `popover` | [`popover::Popover`] |
| `preferences` | [`preferences::Preference`] |
| `progress` | [`progress::Progress`] |
| `radio` | [`radio::RadioGroup`] |
| `rating` | [`rating::Rating`] |
| `resizable` | [`resizable::Resizable`] |
| `scroll-area` | [`scroll_area::ScrollArea`] |
| `segmented-control` | [`segmented_control::SegmentedControl`] |
| `select` | [`select::Select`] |
| `separator` | [`separator::Separator`] |
| `slider` | [`slider::Slider`] |
| `switch` | [`switch::Switch`] |
| `tabs` | [`tabs::Tabs`] |
| `textarea` | [`input::Textarea`] |
| `time-input` | [`date_input::TimeInput`] |
| `timeline` | [`timeline::Timeline`] |
| `toast` | [`toast::ToastRegion`] |
| `toggle` | [`toggle::Toggle`] |
| `token-input` | [`token_input::TokenInput`] |
| `toolbar` | [`toolbar::Toolbar`] |
| `tooltip` | [`tooltip::Tooltip`] |
| `tree` | [`tree::Tree`] |
| `trigger-menu` | [`trigger_menu::TriggerMenu`] |
| `waterfall` | [`waterfall::Waterfall`] |

### Behaviors

| Upstream | Rust API |
| --- | --- |
| `create-roving-focus` | [`focus::create_roving_focus`] |
| `spatial-move` | [`focus::spatial_move`] |
| `create-grid-focus` | [`focus::create_grid_focus`] |
| `create-typeahead` | [`text::create_typeahead`] |
| `create-focus-recovery` | [`focus::create_focus_recovery`] |
| `keep-focus` | [`focus::keep_focus`] |
| `input-hints` | [`forms::input_hints`] |
| `shortcuts` | [`shortcuts::Shortcuts`] |
| `create-selection` | [`selection::create_selection`] |
| `create-lasso` | [`selection::create_lasso`] |
| `create-cell-range` | [`selection::create_cell_range`] |
| `bind-drag` | [`drag_and_drop::bind_drag`] |
| `create-reorder` | [`drag_and_drop::create_reorder`] |
| `create-tree-reorder` | [`drag_and_drop::create_tree_reorder`] |
| `create-transfer` | [`drag_and_drop::create_transfer`] |
| `bind-drag-preview` | [`drag_and_drop::bind_drag_preview`] |
| `create-auto-scroll` | [`drag_and_drop::create_auto_scroll`] |
| `create-move` | [`direct_manipulation::create_move`] |
| `create-resize` | [`direct_manipulation::create_resize`] |
| `create-spans` | [`direct_manipulation::create_spans`] |
| `create-swipe-actions` | [`direct_manipulation::create_swipe_actions`] |
| `bind-hold` | [`direct_manipulation::bind_hold`] |
| `create-area` | [`direct_manipulation::create_area`] |
| `create-preview` | [`direct_manipulation::create_preview`] |
| `create-listbox` | [`lists::create_listbox`] |
| `create-virtualizer` | [`lists::create_virtualizer`] |
| `create-stick-to-bottom` | [`lists::create_stick_to_bottom`] |
| `bind-scroll-picker` | [`lists::bind_scroll_picker`] |
| `create-inline-edit` | [`lists::create_inline_edit`] |
| `create-tree-collection` | [`lists::create_tree_collection`] |
| `tree-checked-states` | [`lists::tree_checked_states`] |
| `bind-panel` | [`motion::bind_panel`] |
| `animate-in` | [`motion::animate_in`] |
| `gestures` | [`gesture`] |
| `create-popup` | [`popups::create_popup`] |
| `position` | [`platform::position`] |
| `bind-layer` | [`platform::bind_layer`] |
| `create-preference` | [`preferences::Preference`] |
| `create-color-scheme` | [`preferences::ColorScheme`] |
| `create-viewport` | [`canvas::create_viewport`] |
| `create-connect` | [`canvas::create_connect`] |

### Utilities

| Upstream | Rust API |
| --- | --- |
| `agent` | [`page::create_agent`] |
| `async-options` | [`async_options::AsyncOptions`] |
| `color` | [`color::Color`] |
| `date` | [`date`] |
| `gesture` | [`gesture`] |
| `history` | [`page::create_history`] |
| `image` | [`image::crop_image`] |
| `number` | [`number::NumberFormat`] |
| `observe` | [`page::observe`] |
| `overlays` | [`page::create_overlays`] |
| `primitive` | [`kernel::Primitive`] |
| `renderer` | [`renderer`] |
| `testing` | [`testing::mount`](#testing-support) |
| `text-match` | [`text::match_ranges`] |

### Known differences

- **Platform integration.** The host supplies the GPUI window, Tab traversal, safe-area and keyboard insets, and custom drag previews. The port uses AccessKit and GPUI styling. It has no DOM, CSS, server renderer, browser autofill or JavaScript framework bindings. Virtual lists can search unmounted rows with Ctrl/Cmd+F. They count one result per matching row.
- **Forms and files.** Files can come from the native picker, drops, a host camera callback or the clipboard. The native form retains local selections in `forms::FormValue::File` and in-memory contents in `forms::FormValue::FileBytes`. A submitted clipboard image remains readable after the field resets. MIME inference uses common file extensions. Implicit form submission needs a form owner. A textarea with its own submit handler can also handle a shortcut outside a form. The clipboard API does not supply HTML for mixed image and rich text decisions.
- **Images.** Use `crop_image` for bytes, a path or decoded pixels and `crop_image_url` for an HTTP or HTTPS request through the GPUI app. Image Cropper accepts both paths and HTTP URLs in `src`. The host supplies codecs and the Avatar resource cache. Browser image attributes, canvas filtering, ellipse antialiasing and exact encoded bytes can differ. GPUI supplies phased drag and pinch events. Forward the slider's event to `ImageCropperZoom::input` and `commit` to preserve the source of an adjustment.
- **Automation.** Hosts explicitly register views, section relationships and approval rules. There is no automatic browser discovery. Immediate actions and window tasks have different timing. Pending work can outlive the caller. An unacknowledged controlled update can time out. `seek_in` waits up to one second for each owner acknowledgment. Native history requires a visible original registration. Synchronous seek and selective undo require an idle queue and immediate acceptance. Observers report applied changes by default. Checkboxes, switches and sliders supply request timing and input details. Registered password and OTP kinds are redacted automatically. Other sensitive controls need an explicit access policy. A replacement view can reuse a retired ref. It cannot inherit a pending approval or an undo request from the original view.
- **Language and input.** Date parsing and display share 949 locale profiles. Hawaiian input also accepts Roman month names from Node’s short dates. Labels use midnight UTC and the five calendars whose months match the Gregorian grid. Named time zones use Jiff and its available time zone database. Number parsing learns symbols from the formatter, including regional currency and unit names. The generated profiles sample plural forms and range layouts. Unusual compound units, sparse date and time fields in ranges, and options beyond the Rust formatter types can differ from the host’s Intl. Caret behavior in mixed-direction text and platform IME composition need testing outside GPUI's simulated environment.
- **Interaction.** The host supplies relative deltas and lock-loss notifications for pointer lock. GPUI 0.3 omits physical mouse event timestamps. To avoid selecting an item that appears under a stationary click during a slow render, Menu requires at least 200 ms between dispatched events and more than four logical pixels of movement for the opening release to select or dismiss. Select accepts an opening drag of more than four logical pixels released off the trigger, even on a quick drag. A stationary hold leaves the list open. GPUI sets a minimum touch hold delay. The immediate touch handle consumes short taps. Use `DragBinding::touch_hold_handle` to allow clicks and scrolling before pickup. Drawer handles and sheet surfaces track native pointer gestures. Pass the scroll handle for a scrolling panel. Browser scroll snapping uses native GPUI gesture handling here. The OS owns edge navigation and GPUI has no Safari toolbar. A `Connect` gesture tracks one pointer. `CanvasViewport` can track several raw touch IDs or handle a GPUI pinch event. Route one representation of a gesture to avoid applying it twice. The desktop portal eyedropper requires a Linux portal or a host callback. Screen reader announcements, hardware gestures and camera capture still need device testing.
- **Component options.** A mapped control can expose fewer event hooks than its web counterpart. Resizable reports changes and commits separately. Popup triggers register their measured bounds with their controller. Applications using `OverlayHost` supply sibling trigger bounds themselves. Menu, Menubar and Select panels render alongside the dialog’s scrolling content, including submenus beyond its edge. Independently deferred descendants can still escape the modal’s accessibility subtree.

### Verification scope

The fixture compares 1,236 cases generated from the pinned TypeScript implementation. They cover dates and time zones, spring trajectories, sheet release targets, drag resistance, directional gestures, numeric grids, snapping and scales, color calculations, pagination, text matching, overlapping spans, and sequences of toggle, accordion, disclosure and checkbox changes. Native tests also exercise key, pointer, touch, clipboard, focus, accessibility and delayed owner updates. The scenario index links selected assertions to upstream tests. It does not establish full behavioral parity.
