# Result review: Compact known-tools table and one-year retention

## Review level

- Level: deep
- Judges: result-reviewer-a, result-reviewer-b
- Security reviewer: yes — the table decides which tool is trusted
- Verdict: conforms-with-notes (all findings fixed afterwards)

## Specification comparison

| Requirement | Implemented | Verified | Notes |
| --- | --- | --- | --- |
| REQ-001 | yes | yes |  |
| REQ-002 | yes | yes |  |
| REQ-003 | yes | yes |  |
| REQ-004 | yes | yes |  |
| REQ-005 | yes | yes |  |
| REQ-006 | yes | yes |  |
| REQ-007 | yes | yes |  |
| REQ-008 | yes | yes |  |
| REQ-009 | yes | yes |  |
| REQ-010 | yes | yes | by reading; first real run on GitHub |

## Findings

| ID | Finding | Judge A | Judge B | Status | Resolution |
| --- | --- | --- | --- | --- | --- |
| H1 | No recorded evidence of REQ-001 and REQ-007 | yes | — | confirmed | recorded in verification.md |
| H2 | A source without `max`, or with branches of uneven length, breaks the rule (also found by security) | yes | — | confirmed | `loadVersions` refuses it, with test |
| H3 | A repeated entry could push out a legitimate version | yes | — | confirmed | refused, with test |
| H4 | The threat model gave the 7 days as a control of any PR (found by security) | — | — | confirmed | reworded in es/en |
| H5 | Weekly texts only spoke of new versions | yes | — | confirmed | reworded |
| H6 | The changelog suggested the app takes less space | yes | — | confirmed | sentence removed |
| H7 | Index cases without their own test | yes | — | confirmed | three cases added |
| H8 | The test of a wrong npm could pass for another error | — | yes | confirmed | it expects the exact message |
| H9 | The changelog presented the retirement as a guarantee and left out its effect | — | yes | confirmed | rewritten |
| H10 | Wrong count, contradictory checkbox and simulation without command in verification.md | — | yes | confirmed | corrected |
| H11 | Unused function, check that could not fail and exaggerated comment | — | yes | confirmed | removed or reworded |
