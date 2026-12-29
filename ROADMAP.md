# Native parity roadmap

UI SDK for GPUI is a developer preview. The goal is to carry the user-visible
behavior of [UI SDK at 21c25165](https://github.com/vercel-labs/ui/tree/21c25165af8272747d029c06a98a1269ea0db729)
into native Rust applications. The host supplies platform services such as
camera capture. The [port inventory](PORT.md) explains where to start and
which responsibilities belong to the host.

## Developer preview priorities

The next release focuses on applications that use the library today. We
prioritize failed builds, lost edits, actions on the wrong control, focus
and accessibility problems, and regressions in large lists. A candidate
should pass the [verification checks](README.md#coverage-and-verification)
and work in an application using the packaged crate. We document remaining
platform limits so adopters can evaluate them for their own users.

We track complete upstream parity separately. A difference in naming, an
extra Rust helper or a gap in the scenario index calls for investigation
when it affects an application or a compatibility claim.

## Original parity baseline

The initial inventory maps 55 components, 41 behaviors and 13 utilities.
The [scenario index](tests/behavior.tsv) links passing Rust assertions to
1,868 of 3,589 upstream test declarations. A link can cover only part of a
scenario. For example, a test can prove that Escape closes a panel while
leaving the focus destination unchecked.

Of the 1,721 declarations without links, an initial review classified 267.
It identified 111 that need evidence, 69 possible native differences to
reproduce and 87 browser-specific cases. The remaining 1,454 still need
classification. These are baseline evidence counts, not a feature percentage.

## Longer-term parity work

1. **Check each outcome.** Review the remaining declarations, partial links
   and parameter variants alongside public options and events. Record the
   matching assertion, the missing behavior or the reason a case only applies
   to a browser. Check the native equivalent of any accessibility behavior.
2. **Close confirmed gaps.** Start with actions that could change the wrong
   control, lose an edit or strand focus. Follow with overlays, form and picker
   events, virtualization, gestures, positioning, localization and shared
   calculations. Keep a regression test for each fix.
3. **Verify platform behavior.** Record screen-reader announcements in nested
   dialogs, touch after filtering and reordering, native text composition,
   and camera cancellation, submission and reset. Report the OS, backend,
   hardware and input method alongside the result. Scripted X11 runs and
   simulated GPUI events have a different scope from these checks.
4. **Publish the evidence.** Make the support notes reproducible for the
   pinned revision. Distinguish verified equivalence, deliberate native
   adaptations with tested host contracts, and cases that do not apply.
   Keep unverified behavior visible until those checks pass.

## Help with a specific interaction

Pick a control you use and try it with your own input method. A useful report
can be as small as “After filtering the list to zero results, Shift+Tab moved
focus behind the dialog.” Include the steps, expected destination, actual
destination and environment. See [Contributing](CONTRIBUTING.md) for the
reporting and verification guide.
