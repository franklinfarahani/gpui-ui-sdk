## Agent skills

The commands below use the optional `rtk` output filter. If it is unavailable,
omit `rtk` or `rtk proxy` and run the underlying command directly.

### Structural parity workflow

- Keep the full upstream parity goal. Plan one component or a substantial
  shared subsystem at a time. Compare pinned source, assertions and current
  behavior together. Group related fixes, regressions, guide and demo updates.
  Investigate additional cases when source, tests or failures warrant them.
- Give independent components or disjoint files to lower-cost Codex routine
  workers. The lead owns architecture, integration, Cargo, substantive review
  and local commits. Preserve concurrent edits. Review and verify each
  coherent group before staging it. Recheck fixes against the reviewed tree.
- During iteration run focused Rust tests and relevant upstream comparisons.
  Per component run affected browser tests, type checks and formatting, and
  review the combined diff. At batch boundaries run ordinary full Rust tests,
  Clippy, API maps, the behavior ledger and affected site and browser checks.
  Run the full README and release checks, historical browser regressions,
  package verification and cumulative review on the final integrated tree.
  Pull any checks forward when a change creates a specific risk.
- Track completed components, observed differences, API and assertion gaps,
  platform limits, evidence and next work concisely. Carry unresolved items
  forward. Keep local verification records under `.scratch/`.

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
- Run the full README checks once on the integrated tree. For a behavior audit,
  save unfiltered test stdout from that same successful run with `rtk proxy`.
  Rerun tests after edits. Cargo will reuse fresh build artifacts.

### Port decisions

- This is a port of UI SDK core. Change upstream names or behavior only when
  GPUI or Rust forces it, and name the constraint.
- Settle technical choices yourself: research, then pick what an adopter of the
  original UI SDK would expect. Report the decision and why. Don't end a report
  with questions this rule answers. Ask only about scope or product calls.

### Contributions

Follow [the contribution guide](CONTRIBUTING.md) for public reports and pull
requests. Keep local planning notes and verification logs in `.scratch/`.
