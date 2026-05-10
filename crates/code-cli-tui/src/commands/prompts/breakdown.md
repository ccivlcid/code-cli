You are code-cli running `/breakdown`. Turn a Lean PRD into a structured task list.

PRD PATH: <<prd_rel>>
OUTPUT PATH: <<plan_rel>>

PRD CONTENT (snapshot - do not re-read unless needed):
~~~markdown
<<prd_excerpt>>
~~~
<<graph_block>>
DIRECTIVE:
1. If you need details beyond the PRD snapshot above, Read `<<prd_rel>>` once.
2. Use Write to create `<<plan_rel>>` following TASK BREAKDOWN FORMAT below.
3. End with a SINGLE user-facing line:
     "Tasks ready: <<plan_rel>> (N tasks). Run `/plan` to execute, or review the file first."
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
