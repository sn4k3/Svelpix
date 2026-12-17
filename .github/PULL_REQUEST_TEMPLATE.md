## Summary

<!-- What does this change and why? -->

Linked issue: <!-- #123, or "none" -->

## Test evidence

<!-- Commands you ran and their results. -->

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace`
- [ ] Manual check (describe), if the desktop UI changed

## Preservation impact

<!-- Does this touch container parsing, metadata, HDR/gain maps, motion data or the output writer?
     If yes, list the regression tests that cover it. Write "none" otherwise. -->

## Dependencies and licensing

- [ ] No new dependencies, **or** `cargo deny check` passes and THIRD_PARTY_NOTICES.md is updated

## Localization

- [ ] No new user-visible strings, **or** keys were added to every shipped locale (`en`, `pt-PT`)

## Documentation

- [ ] README / docs / CHANGELOG (`Unreleased`) updated where behavior changed

By submitting this pull request, I agree that my contribution is licensed under the Apache License 2.0 (see CONTRIBUTING.md).
