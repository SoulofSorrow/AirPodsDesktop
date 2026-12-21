---
date: 2026-12-21
type: docs
scope: docs
files: [docs/Testing.md, docs/README.md]
breaking: false
---
# Manual test plan and merge order

## Context

Three branches build on each other (`rust-rewrite`, `feat/remaining-features` #3,
`feat/proposed-features` #4). Their Windows parts are compile-checked only and need manual tests
before and after each merge.

## Change

- `docs/Testing.md`: merge order with rules (merge commits for stacked pull requests), preparation,
  where to get builds, test ids per phase (A rewrite, B #3, C #4, S smoke, R release), recovery,
  checklist.
- `docs/README.md`: index entries.

## Decisions

- Test ids per phase, so results can be quoted in pull requests.
- Release 0.8.0 as a pre-release first, so 0.7 users are not offered it before it was tried.

## Usage / Verification

Follow the checklist at the end of `docs/Testing.md`.

## Follow-ups

- Update the branch table when #3 and #4 are merged.
