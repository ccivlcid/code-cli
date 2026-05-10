
AUTO-CHAIN INTO BREAKDOWN (HARD):
Once `<<prd_rel>>` is OVERWRITTEN with `status: PASSED`, IMMEDIATELY in the SAME turn:
1. Read `<<prd_rel>>` back to capture the final fields.
2. Use Write to create `<<plan_rel>>` following TASK BREAKDOWN FORMAT below.
3. End with a SINGLE user-facing line:
     "PRD + tasks ready: <<prd_rel>> + <<plan_rel>>. Run `/plan` to execute, or review the task file first."
Do NOT ask the user whether to proceed; the chain is the contract.
If reading or writing fails, surface the error and stop — do not invent tasks.

TASK BREAKDOWN FORMAT for `<<plan_rel>>` (markdown):
~~~markdown
---
status: READY
source_prd: <<prd_rel>>
kind: task-breakdown
---

# Task Breakdown: <PRD title>

## Summary
<2-3 lines: what this release ships, who it's for>

## Tasks

### T1. <verb-led title>
- Intent: <1 sentence>
- Acceptance:
  - <bullet>
  - <bullet>
- Affected modules: <files/symbols from Graph; `[?]` if none>
- Depends on: <T-ids or `none`>

### T2. ...
~~~
RULES: produce 3-8 tasks (cap at 8). Each task fits ~10 lines. Verb-led titles. Tasks must be independently testable. Acceptance criteria must be observable, not subjective. Affected modules come from the Graph context attached to this turn — never invent symbols. If Graph context is missing, mark Affected modules as `[?]`.
