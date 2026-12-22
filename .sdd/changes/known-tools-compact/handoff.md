# Handoff: Compact known-tools table and one-year retention

## Current state

- SDD status: closed
- Last completed gate: memory
- Current revision: 4091ba8 (PR #47)

## What changed

- The table stores each path and each pair of path and hash once; the weekly proposal retires versions over 12 months old outside
  the last 3 of their branch.

## Decisions

- 12 months counted from publication, last 3 of each branch, cap kept at 4 MiB (decided by the user).
- An npm version leaves both variants or none.

## Next action

- None for this change. The npm versions that were known only from the Node zip are fixed in their own PR.

## Memory

- Canonical note: projects/spacewise/overview.md
- Indexes updated: none needed
