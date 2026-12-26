# Contributing to UI SDK for GPUI

Small, reproducible examples are especially useful during the developer preview.
You can report a problem without writing a fix.

## Report a problem

Search existing issues first. Use **Bug report** for unexpected native behavior
or **Parity difference** to compare a specific interaction with the
[pinned UI SDK](https://github.com/vercel-labs/ui/tree/21c25165af8272747d029c06a98a1269ea0db729).
Check the [known differences](PORT.md#known-differences) for behavior supplied by the host.

Include the crate version or commit, operating system, desktop backend, input
method and the smallest sequence that shows the problem. For example, say which
control had focus before Escape, which panel closed and where focus landed.
Use invented data. Remove private text, file paths and credentials from examples,
screenshots and logs.

For a possible security issue, use **Report a vulnerability** on the repository's
**Security** tab if available. Otherwise, ask the maintainers for a private
reporting channel without disclosing the issue in public.

## Make a change

1. Branch from `main`. For a public API change, describe the use case and
   compatibility impact in an issue before investing in a large patch.
2. Follow the [setup instructions](README.md) and try Select with
   `cargo run --locked --example demos -- select/demo`. It needs a working desktop backend.
3. Add a regression test that demonstrates the failure, then fix the behavior.
   For a documentation change, check the instructions from a reader's perspective.
4. Keep the pull request focused. Describe the before and after behavior, the
   checks you ran and any platform checks you could not perform.

## Work on the documentation site

Follow the [site setup and checks](apps/web/README.md) to work on the
reference guides. The site runs independently of the Rust toolchain.

## Choose the right evidence

- **Interactions.** Mount the control in a GPUI test window. Assert observable
  results such as focus, accessible names, event counts or submitted values.
  [Select tests](tests/select.rs) and [agent tests](tests/agent.rs) show examples.
- **Shared calculations.** Compare identical inputs with the pinned TypeScript
  implementation. Follow the [reference checks](README.md#coverage-and-verification)
  when changing the fixtures or behavior ledger. Link only the assertions a
  passing Rust test actually exercises. Describe any remaining differences.
- **Platform behavior.** For a screen reader, native input method, clipboard,
  camera or touch interaction, record the host and the observed result. Identify
  scripted or simulated input separately.

Run these checks from the repository root for Rust changes.

```sh
cargo fmt --check
cargo test --locked --all-features --all-targets
cargo test --locked --doc
cargo clippy --locked --all-features --all-targets -- -D warnings
```

The [README](README.md#coverage-and-verification) also covers documentation,
packaging and the desktop smoke test. The normal Rust tests use checked-in
fixtures and do not require a separate upstream checkout.
