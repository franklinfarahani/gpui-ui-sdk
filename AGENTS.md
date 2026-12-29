## Agent skills

The commands below use the optional `rtk` output filter. If it is unavailable,
omit `rtk` or `rtk proxy` and run the underlying command directly.

### Developer preview and release readiness

- Prioritize a usable native library. Start with a failing release check,
  an adopter-visible defect or a representative consumer. Define the expected
  behavior, affected consumers and completion checks before editing. Compare
  the pinned implementation and assertions for that behavior. Group fixes
  with their regressions and affected guides or examples.
- Keep structural parity as a separate backlog. Defer unrelated API inventory,
  removal of useful Rust conveniences, cosmetic demo differences and exhaustive
  assertion bookkeeping. Promote a finding when it affects correctness,
  compatibility, accessibility, safety or a release check. Record known gaps
  honestly. A passing name map alone cannot establish behavioral parity.
- Give independent components or disjoint files to lower-cost Codex routine
  workers. The lead owns architecture, integration, Cargo, substantive review
  and local commits. Preserve concurrent edits. Review and verify each
  coherent group before staging it. Recheck fixes against the reviewed tree.
- Get fast feedback first. Run focused Rust tests, relevant pin comparisons
  and affected consumer checks. For visual changes, check mounted geometry
  and inspect the affected browser case at narrow and wide widths early.
  Review the combined patch, including docs and generated outputs, before the
  expensive run. Fix findings and repeat the affected checks.
- Verify one stable candidate. Keep source, built assets and expected example
  snippets in sync during browser checks. Overlap independent work when safe.
  Reuse evidence only when the relevant sources, features, toolchain, pin
  and artifacts still match. Rebuild uncertain inputs. Preserve required
  checks, failure propagation, performance budgets and coverage baselines.
- Run the full README and release checks on the integrated candidate. Include
  ordinary Rust tests, Clippy, formatting, docs, API maps, fixtures, behavior
  ledger, native production diagnostics, representative downstream usage,
  site and browser regressions, native smoke and package verification. Check
  revision-dependent links and package contents against the committed tree.
  Record tested revisions, timings, retries, CI status and unresolved host
  limits under `.scratch/`. Stop at the agreed outcome and report blockers.
  Release preparation does not authorize publication or pushing.

### Builds and parallel work

- Keep independent edits in one checkout when file ownership allows it. Have one
  integrator batch tests after each group of edits. Cargo serializes builds in the
  same build directory. More simultaneous Cargo processes can just queue up.
- From the repository root, use `rtk tools/agent-cargo check --locked --lib` for
  type checks. For unit test iteration, run `rtk tools/agent-cargo focus forms select`
  with the relevant top-level module names. This compiles only their unit tests
  with all features. Batch related modules and keep the same selection across edits.
  For integration tests use `rtk tools/agent-cargo test --locked --all-features --test agent`.
- New unit test modules should use the surrounding module's `sdk_focus` guard.
  Ordinary Cargo runs include every module. Always use those for final verification.
- In a disposable worktree running the suite once, use
  `rtk tools/agent-cargo test-once --locked --all-features --all-targets` to skip
  saving SDK incremental state. Use regular `test` for repeated builds.
- In linked Git worktrees the helper shares dependency builds with the main
  checkout and gives each worktree distinct SDK fingerprints. Reuse a small
  number of worktrees. Each still costs a test binary and incremental state.
  Custom Cargo directories or workspace wrappers in the environment take
  precedence. Avoid pointing different checkouts at one bare `CARGO_TARGET_DIR`.
- Keep worker notes, evidence and temporary source under `.scratch/`. Don't
  clone the source into `target/`, replay captured rustc arguments, or create a
  second verification target. Keep Cargo's incremental cache across edits.
- Save unfiltered test stdout with `rtk proxy` for the behavior ledger from
  the same successful full run. Use fresh Cargo artifact paths for compile
  probes and consume them before changing build configurations. Metadata
  checks cover types. Use linked builds for executable and package checks.

### Port decisions

- This is a port of UI SDK core. Change upstream names or behavior only when
  GPUI or Rust forces it, and name the constraint.
- Settle technical choices yourself: research, then pick what an adopter of the
  original UI SDK would expect. Report the decision and why. Don't end a report
  with questions this rule answers. Ask only about scope or product calls.

### Contributions

Follow [the contribution guide](CONTRIBUTING.md) for public reports and pull
requests. Keep local planning notes and verification logs in `.scratch/`.
