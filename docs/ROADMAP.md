# code-cli 코딩 에이전트 CLI 강화 로드맵

> 본 문서는 경쟁사(Claude Code, Cursor, Codex CLI, Gemini CLI, Aider 등) 대비 분석 결과를 바탕으로 도출한 **CLI 제품 기능 강화 백로그**입니다.
>
> **범위**: code-cli CLI 자체 기능 한정
> **제외**: 인프라(사내 LLM 운영·멀티테넌시), IDE 통합, Google Enterprise 배포, 시민개발자 Web UI

## 상태 정의

| 상태 | 의미 |
|---|---|
| 🟦 기반 있음 / 제품화 필요 | 코어 인프라는 있으나 사용자-facing UX·완성도 미흡 |
| 🟨 기반 있음 / 노출·고도화 필요 | 동작은 하나 발견·접근성·기능 폭이 부족 |
| 🟥 미착수 | 코드 자체가 없음 |

## 우선순위 가이드

| 우선순위 | 자원 비중 | 의미 |
|---|---|---|
| 🔴 P0 | 60% | 신뢰·안전·정확도 직결 (경쟁사 핵심) |
| 🟡 P1 | 30% | 우리만의 차별화 자산 심화 |
| 🟢 P2 | 10% | 일상 UX 격차 해소 |

## 진행 현황 보드

| ID | 우선순위 | 제목 | 상태 | 의존성 |
|---|---|---|---|---|
| R-003 | 🔴 P0 | `/undo` 노출 강화 (가시성 부분) | 🟢 완료 (3-A·3-B) | - |
| R-011 | ⚪ DEFER | git auto-commit + dirty worktree 보호 (R-003에서 분리) | 🟥 미착수 (보류) | - |
| R-002 | 🔴 P0 | Plan Mode 완성 (승인·실행·거절 루프) | 🟨 진행 중 (2-B·2-C 완료) | - |
| R-001 | 🔴 P0 | Subagents 역할 카탈로그·자동 라우팅 | 🟨 진행 중 (1-A·1-B·1-D 완료) | - |
| R-005 | 🟡 P1 | `/prd`→`/breakdown`→`/implement` 닫기 | 🟨 진행 중 (5-A·5-B 완료) | R-003 |
| R-004 | 🟡 P1 | `/pen-edit` 디자인 흐름 고도화 | 🟨 노출·고도화 필요 | - |
| R-006 | 🟡 P1 | 멀티 벤더 자동 라우팅·비교 모드 | 🟨 노출·고도화 필요 | R-001 |
| R-007 | 🟢 P2 | 이미지 입력 — Ctrl+V 통합 / 미리보기 보강 | 🟨 진행 중 (7-A 완료) | - |
| R-008 | 🟢 P2 | 백그라운드 태스크 — `/jobs` UI + 완료 알림 | 🟨 진행 중 (8-A·8-B 완료) | - |
| R-009 | 🟢 P2 | `/` 명령어 인라인 힌트·자동완성 | 🟨 진행 중 (9-A·9-C 완료) | - |
| R-010 | 🟢 P2 | 긴 세션 압축 품질 — 가시화·정책·테스트 | 🟨 진행 중 (10-A 완료) | - |

> **권장 1차 스프린트 순서**: ~~R-003~~ ✅ → **R-002 → R-001 → R-005 → R-004**
> (R-003 가시성 부분 완료 / git 작업은 R-011로 분리·보류)

---

## 🔴 P0 — 최우선

### R-003 | 자동 커밋 + 되돌리기 (`/undo` 노출 강화 + git auto-commit 옵션)

**카테고리**: 신뢰성·안전성
**상태**: 🟨 노출·고도화 필요
**의존성**: 없음

**현황 (검증된 코드)**
- ✅ `/undo` (`crates/code-cli-tui/src/commands/undo.rs:20`) — edit_journal 기반 직전 편집 롤백
- ✅ `/undo-turn` (`undo.rs:60`) — 한 턴 전체 롤백
- ✅ `/checkpoints` (`undo.rs:129`) — 턴 단위 편집 그룹 목록
- ✅ `/changes` (`commands/changes.rs:9`) — AI 파일 변경 오버레이
- ✅ `code_cli_tools::edit_journal::{pop_last, apply_undo, pop_last_turn}` — workspace 단위 journal
- ⚠️ CLI-provider mode에서는 외부 CLI 내부 편집이 journal 우회 (`undo.rs:11-12` 코멘트로 사용자 경고)

**남은 작업**
1. **사용자 가시성 강화** — 현재 `/undo`·`/checkpoints` 존재를 사용자가 잘 모름
   - 첫 작업 직후 자동 안내 ("이 편집은 `/undo`로 되돌릴 수 있습니다")
   - TUI 우측 상단에 최근 편집 카운트 배지
2. **git auto-commit 옵션** (별도 신규 기능)
   - `auto_commit` 설정 추가 (off / per-tool / per-turn)
   - 커밋 메시지 자동 생성 (작업 의도 요약)
   - dirty worktree 충돌 보호
3. **CLI-provider mode 한계 보완**
   - 외부 CLI 편집을 journal에 반영할 수 있는 fs-watcher 기반 보강 검토

**완료 기준**
- 사용자가 `/undo` 존재를 작업 직후 인지 가능
- git auto-commit 옵션 ON 시 작업 단위 커밋 생성·롤백 동작
- 회귀 테스트

**진행 기록**
- ✅ **3-A | 첫 편집 직후 `/undo` 안내 메시지** (2026-05-10 완료)
  - `app.rs:753` `undo_hint_shown: bool` 플래그
  - `lib.rs:397`, `render/mod.rs:400` 초기화
  - `i18n.rs` `msg.undo.first_hint` 키 (en/ko)
  - `stream/tool_lifecycle.rs` `maybe_show_undo_hint()` + `should_show_undo_hint()` + 4 단위 테스트
  - 첫 Edit/Write/AstEdit 성공 시 1회 시스템 메시지 노출 (실패·재호출 시 무시)
  - `cargo test -p code-cli-tui --lib stream::tool_lifecycle` 20/20 통과, clippy 무경고
- ✅ **3-B | TUI 상태바 `undo:N` 배지** (2026-05-10 완료)
  - `app.rs:758` `undo_pending_count: u32` 캐시 필드
  - `commands/undo.rs` `pub(crate) fn refresh_undo_pending_count(app)` — 디스크에서 카운트 재계산
  - `commands/mod.rs` `pub(crate) use undo::refresh_undo_pending_count`로 재노출
  - `lib.rs` 시작 시 / `actions/session_actions.rs` 세션 resume 시 / `commands/undo.rs` cmd_undo·cmd_undo_turn 후 / `stream/tool_lifecycle.rs` Edit/Write/AstEdit 성공 후 5개 지점에서 호출
  - `render/status.rs` `undo_pending_segment()` — 우선순위 2(narrow에서 model보다 일찍 드롭됨)로 추가, count==0이면 숨김
  - 단위 테스트 2개 (hidden_when_zero, renders_count_when_positive)
  - `cargo test -p code-cli-tui --lib` 508/508 통과, clippy 무경고, fmt OK
- ⏸️ 3-C / 3-D | git auto-commit + dirty worktree 보호 → **R-011로 분리, 보류**
- ⬜ 3-E | (선택) CLI-provider mode fs-watcher 보강 — 우선순위 낮음, 필요 시 별도 착수

---

### R-002 | Plan Mode 완성 (승인·실행·거절 루프)

**카테고리**: 신뢰성·안전성
**상태**: 🟦 제품화 필요
**의존성**: 없음

**현황 (검증된 코드)**
- ✅ `/plan` (`commands/approve.rs:22-60`) — read-only 3-perspective consensus 흐름
- ✅ `PermissionMode::Plan` (`approve.rs:106`) + 모드 라우팅 (`mod.rs:438`) — 쓰기 강제 차단
- ✅ `consensus_workflow` + swarm 라우팅 (`approve.rs:57-60`)

**남은 작업**
1. **계획 산출물 UI** — 단계별 / 영향 분석 / 위험 표시 형태로 가독성 강화
2. **승인 후 실행 흐름** — 합의된 계획을 자동 실행 모드로 전환 (현재는 표시까지만)
3. **수정 / 거절 루프** — 사용자 피드백을 받아 계획 재작성 → 재승인 사이클
4. **`/approve plan`과 `/plan`의 사용자 멘탈 모델 정리** (현재 둘 다 존재해 혼동 가능)

**완료 기준**
- 계획 → 승인 → 자동 실행이 한 명령어 흐름으로 완성
- 거절 시 수정 루프 동작
- 회귀 테스트

**진행 기록**
- ✅ **2-B | `/plan --review` 옵션 + `/run` / `/cancel-plan` 승인 게이트** (2026-05-10 완료)
  - `app.rs` `consensus_review_mode: bool` + `pending_consensus_synthesis: Option<String>` 필드
  - `lib.rs`, `render/mod.rs` 초기화
  - `commands/approve.rs` `parse_plan_args()` (leading/trailing `--review` 지원), `cmd_plan` review 분기, 신규 `cmd_run` / `cmd_cancel_plan`
  - `commands/mod.rs` `/run`, `/cancel-plan` 3곳 등록 (SLASH_COMMANDS / is_known_command / dispatch)
  - `actions/polling.rs` Plan workflow + review_mode 일 때 auto-submit 차단 → pending 저장 + `Plan ready for approval` 알림
  - `i18n.rs` 5개 메시지 키 + 2개 cmd 키 (en/ko)
  - 단위 테스트 5개 (parse_plan_args 변형들)
  - **백워드 호환**: `--review` 없으면 기존 auto-execute 유지
  - `cargo test -p code-cli-tui --lib` **513/513 통과** (508 기존 + 5 신규), clippy 무경고, fmt OK
- ✅ **2-C | `/replan <피드백>` 재계획 루프** (2026-05-10 완료)
  - `app.rs` `pending_consensus_task: Option<String>` 추가 — pending synthesis와 함께 원본 task 보관
  - `lib.rs`, `render/mod.rs` 초기화
  - `actions/polling.rs` review_gate 시 task도 함께 저장
  - `commands/approve.rs` 신규 `cmd_replan(arg)` + `build_replan_task()` 헬퍼
    - 빈 피드백·pending 없음 등 가드 포함, 합쳐서 `cmd_plan("--review {combined}")` 자기-호출
    - `cmd_run`/`cmd_cancel_plan`도 `pending_consensus_task` 정리
  - `commands/mod.rs` `/replan` 3곳 등록
  - `i18n.rs` `cmd.replan` + 3개 msg.replan.* 키 (en/ko) + cmd_desc 매핑
  - 단위 테스트 2개 (`build_replan_task` 동작 + `parse_plan_args` 라운드트립)
  - **흐름 닫힘**: `/plan --review` → `/run` (실행) / `/cancel-plan` (폐기) / `/replan <feedback>` (재계획)
  - `cargo test -p code-cli-tui --lib` **515/515 통과** (513 → 515), clippy 무경고, fmt OK
- ⬜ 2-A | 계획 산출물 표시 UI 강화 (단계별 / 영향 분석 / 위험 표시) (다음 후보)
- ⬜ 2-D | `/approve plan` vs `/plan --review` 멘탈 모델 정리 문서화

---

### R-001 | Subagents 역할 카탈로그·자동 라우팅

**카테고리**: 핵심 아키텍처
**상태**: 🟦 제품화 필요
**의존성**: 없음

**현황 (검증된 코드)**
- ✅ `AgentTool` (`crates/code-cli-core/src/agent_tool.rs:70-98`) — sub-agent 실행, sub-registry, 무한 재귀 방지
- ✅ `AgentRuntime` (`agent_tool.rs:16-68`) — provider/model/hooks 동적 갱신, hook 상속
- ✅ `crates/code-cli-core/src/swarm.rs` — multi-agent 오케스트레이션 인프라
- ✅ `commands/swarm.rs` — 사용자 진입점

**남은 작업**
1. **시드 에이전트 4종 정의 및 카탈로그화**
   - `code-reviewer` — 코드 리뷰 / 위험 패턴 탐지
   - `debugger` — 버그 재현 / 근본 원인 분석
   - `planner` — 작업 계획 수립
   - `executor` — 단순 실행 / 빠른 편집
2. **자동 위임 라우팅 로직** — 작업 종류 → 에이전트 매핑 정책
3. **`/agents` 명령어** — 카탈로그 조회·선택
4. **에이전트별 모델 자동 배정** (planner=Opus, executor=Haiku 등)
5. **결과 통합·요약 흐름**

**완료 기준**
- 4종 시드 에이전트 카탈로그화 + `/agents` 명령어
- 자동 위임 라우팅 동작
- 단위 테스트, 회귀 테스트

**진행 기록**
- ✅ **1-A | 4종 시드 역할 카탈로그 + AgentTool `role` 파라미터** (2026-05-10 완료)
  - `agent_tool.rs` `AgentRoleSpec` 구조체 + `AGENT_ROLES` 상수 카탈로그 (`code-reviewer` / `debugger` / `planner` / `executor`)
  - 각 역할마다 `name`, `summary`, `system_prompt`, `model_hint`
  - `pub fn role_spec(name)` — 카탈로그 조회
  - `fn build_system_prompt(role, cwd)` — 역할 시스템 프롬프트 합성
  - `AgentTool::input_schema()` 에 `role` enum 파라미터 추가 (4개 시드 이름 + 역할별 설명 자동 주입)
  - `AgentTool::description()` 업데이트 — 4개 역할 명시
  - `AgentTool::call()` — `input["role"]` 조회 후 `build_system_prompt()` 사용
  - **백워드 호환**: `role` 미지정 시 기존 generic sub-agent 프롬프트 유지
  - 단위 테스트 5개 (role_spec 미지정/지정 케이스, 시드 카탈로그 검증, build_system_prompt 동작 2케이스)
  - `cargo test -p code-cli-core --lib agent_tool` **11/11 통과**, clippy 무경고, fmt OK, 워크스페이스 빌드 OK
- ✅ **1-B | `/agents` 슬래시 커맨드 — 카탈로그 조회** (2026-05-10 완료)
  - 신규 파일 `commands/agents.rs` `cmd_agents()` — `AGENT_ROLES` 순회 + 헤더/푸터로 한 패널 출력
  - `commands/mod.rs` `mod agents;` + SLASH_COMMANDS / is_known_command / dispatch 3곳 등록
  - `i18n.rs` cmd_desc 매핑(`agents` → `cmd.agents`) + 3개 키 (`cmd.agents`, `msg.agents.header`, `msg.agents.footer`) en/ko 모두
  - 단위 테스트 1개 (catalog 누락 검출)
  - 사용자가 TUI에서 `/agents` 입력하면 4개 시드 역할의 이름·요약·model_hint 즉시 확인 + 사용 예시 노출
  - `cargo test -p code-cli-tui --lib` **516/516 통과** (515 → 516), clippy 무경고, fmt OK
- ✅ **1-D | 역할별 모델 자동 배정** (2026-05-10 완료)
  - `agent_tool.rs` `ModelSize { Light, Standard, Heavy }` enum 추가
  - 4개 시드 역할에 `model_size` 필드: code-reviewer=Standard, debugger=Heavy, planner=Heavy, executor=Light
  - `pub fn select_model_for_size(parent_model, size)` — 부모 모델 family 자동 감지(claude/gpt/gemini), 사이즈별 변형 매핑
    - Anthropic: Heavy=claude-opus-4-7, Standard=claude-sonnet-4-6, Light=claude-haiku-4-5
    - OpenAI: Heavy=gpt-5.4, Standard=gpt-5.2, Light=gpt-5.4-nano
    - Gemini: Heavy=gemini-3.1-pro-preview, Standard=gemini-3-flash-preview, Light=gemini-3.1-flash-lite-preview
    - 알 수 없는 family(custom/local/Cursor "auto") → 부모 모델 그대로 유지
  - `AgentTool::call()` 모델 선택 우선순위: 1) 명시 `model` 입력 → 2) role.model_size 매핑 → 3) 부모 모델
  - 단위 테스트 6개 (3개 family × 사이즈 매핑, 알 수 없는 family 보존, role 사이즈 매핑 통합 호출 2개)
  - **백워드 호환**: `model` 명시 시 항상 우선, role 없으면 기존 동작
  - `cargo test -p code-cli-core --lib` **178/178 통과**, clippy 무경고, fmt OK
- ⬜ 1-C | 작업 종류 → 역할 자동 위임 라우팅 정책 (다음 후보)
- ⬜ 1-E | sub-agent 결과 통합·요약 흐름

---

## 🟡 P1 — 차별화 자산 심화

### R-005 | `/prd` → `/breakdown` → `/implement` 닫기

**카테고리**: 스펙 기반 개발
**상태**: 🟦 제품화 필요
**의존성**: R-003 (자동 커밋 메타데이터 활용)

**현황 (검증된 코드)**
- ✅ `/prd` (`commands/prd.rs:30`) — Lean 1-page PRD 자동 생성, Graph 컨텍스트 grounding
- ✅ `/breakdown` (`commands/breakdown.rs`) — PRD → sub-task 분해, `/plan` 실행 안내까지
- ✅ `commands/plan_pipeline.rs` — Plan→Implement 파이프라인 인프라 존재 (`plan` / `implement` 라벨, 활성화 게이트)
- ⚠️ `plan_pipeline.rs:53` `"Plan Pipeline is not enabled yet"` — 활성화·완성이 미진

**남은 작업**
1. **Plan Pipeline 활성화·완성** — 이미 깔려 있는 인프라를 사용자에게 노출
2. **`/implement <task>`** — 분해된 sub-task의 실제 구현 트리거 (plan_pipeline 위에)
3. **`/status <prd>`** — PRD별 진행 상황 한 눈에
4. **sub-task ↔ 커밋 ↔ PR 자동 링크 메타데이터** (R-003 자동 커밋이 들어오면 자연 연계)
5. **진행 상황 표시 UI** (TUI / 헤드리스 양쪽)

**완료 기준**
- `/implement`, `/status` 동작
- PRD ↔ task ↔ 커밋 트레이스 가능
- Plan Pipeline 활성화 안내 자연스러운 흐름

**진행 기록**
- ✅ **5-A | `/status [slug]` 슬래시 커맨드** (2026-05-10 완료)
  - 신규 파일 `commands/status.rs` (~165 라인)
    - `cmd_status(arg)` — 인자 없으면 plan 목록, 있으면 해당 plan 상세
    - `parse_tasks(contents)` — `### T<n>. <title>` 헤더 + 두 칸 들여쓰기 acceptance 불릿 카운트
    - `resolve_plan_path(cwd, slug_or_path)` — 슬러그/경로 자동 판별
    - `collect_plan_files`, `slug_from_plan_path`, `display_relative` 헬퍼
  - `commands/mod.rs` `mod status;` + 3곳 등록 (SLASH_COMMANDS / is_known_command / dispatch)
  - `i18n.rs` `cmd.status` (en/ko) + cmd_desc 매핑
  - 단위 테스트 8개 (parse_tasks 4가지 케이스, is_task_id, slug 추출, 경로 판별 2개)
  - 사용 흐름:
    - `/status` → 모든 `.code-cli/plans/*-tasks.md` 목록 + 각 task 카운트
    - `/status billing` → `billing-tasks.md` 의 task ID/제목/acceptance criteria 수
    - `/status docs/custom-tasks.md` → 임의 경로도 지원
  - `cargo test -p code-cli-tui --lib` **524/524 통과** (516 → 524, +8 신규), clippy 무경고, fmt OK
- ✅ **5-B | `/implement <slug> [task_id]` 슬래시 커맨드** (2026-05-10 완료)
  - `commands/status.rs` 가시성 조정 — `resolve_plan_path` `pub(crate)`, 신규 `pub(crate) fn extract_task_block(contents, task_id) -> Option<String>` (다음 `###`/`##` heading 전까지 캡처)
  - 신규 파일 `commands/implement.rs` (~155 라인)
    - `cmd_implement(arg)` — 인자 파싱, plan 파일 읽기, task block 추출, prompt 빌드, `PendingAction::AliasSubmit` 큐잉
    - `parse_implement_args(arg)` — `<slug>` 또는 `<slug> <task_id>` 파싱 (extra 토큰 무시)
    - `build_implement_prompt(plan_label, task_block)` — task 본문 + acceptance/Affected modules 규칙 임베드
  - `commands/mod.rs` `mod implement;` + 3곳 등록 (SLASH_COMMANDS / is_known_command / dispatch)
  - `i18n.rs` `cmd.implement` + `msg.implement.usage` + `msg.implement.starting` (en/ko) + cmd_desc 매핑
  - 단위 테스트 9개 (parse_implement_args 5종, build_implement_prompt 1종, status에 extract_task_block 3종)
  - 사용 흐름:
    - `/implement billing` → 첫 번째 task 자동 선택 후 구현 턴 큐잉
    - `/implement billing T2` → 명시한 T2 구현
    - `/implement docs/custom-tasks.md T3` → 임의 경로 + task_id
    - prompt: "Implement the task below..." + task block + 4개 규칙 (acceptance 충족, Affected modules 한정, refactor 금지, 변경 요약)
  - `cargo test -p code-cli-tui --lib` **533/533 통과** (524 → 533, +9 신규), clippy 무경고, fmt OK
- ⬜ 5-C | sub-task ↔ 커밋 ↔ PR 자동 링크 메타데이터 (다음 후보)
- ⬜ 5-D | Plan Pipeline 활성화·완성 (큰 작업, plan_pipeline.rs 위에)

---

### R-004 | `/pen-edit` 디자인 흐름 고도화

**카테고리**: 디자인-투-코드 (우리 고유 자산)
**상태**: 🟨 노출·고도화 필요
**의존성**: 없음

**현황**
- ✅ `/pen-edit` 슬래시 커맨드 + pen-pwa 캔버스 연동 (산출물 `.jsx + .css + .png` 자동 저장)
- ✅ 도메인별 폴더 / 화면 종류별 파일 자동 분리
- ✅ 화면 타입(Admin / Business) 사용자 확인 + 충돌 시 덮어쓰기/새 파일/취소 선택

**남은 작업**
1. **기존 화면 수정 모드** — 현재는 신규 생성 위주
2. **모바일 / 데스크톱 반응형 변형** 자동 생성
3. **디자인 시스템·컴포넌트 라이브러리 인식** (재사용 우선)
4. **다중 프레임워크 export** (React / Vue / Svelte 등)
5. (선택) Figma 등 외부 디자인 도구 import

**완료 기준**
- 수정 모드 + 컴포넌트 재사용 인식 동작
- 회귀 테스트

---

### R-006 | 멀티 벤더 자동 라우팅·비교 모드

**카테고리**: 벤더 중립 활용도
**상태**: 🟨 노출·고도화 필요
**의존성**: R-001 (Subagents가 라우팅 인프라 제공 가능)

**현황 (검증된 코드)**
- ✅ `/model <name>` 세션 중 즉시 전환 (`commands/model.rs:66`)
- ✅ Anthropic / OpenAI / Gemini / Cursor / Custom 모델 카탈로그 (`model.rs:5-63`)
- ✅ `model_discovery.rs` — provider 동적 모델 목록

**남은 작업**
1. **작업 종류별 자동 라우팅 정책** (계획=Opus, 단순 편집=Haiku, 코드 생성=Codex 등)
2. **모델 비교 모드** — 같은 작업 두 모델 동시 실행 → 결과 비교
3. **세션 컨텍스트가 모델 전환 후에도 유지되는지 회귀 테스트**

**완료 기준**
- 자동 라우팅 정책 동작
- 비교 모드 시범 동작
- 컨텍스트 회귀 테스트 통과

---

## 🟢 P2 — UX 격차 해소

### R-007 | 이미지 입력 — 드래그·미리보기 보강

**카테고리**: 멀티모달
**상태**: 🟨 노출·고도화 필요
**의존성**: 없음

**현황 (검증된 코드)**
- ✅ `/paste` (`commands/paste.rs:19`) — 클립보드 이미지 → PNG → `~/.code-cli/.tmp/` → `@<path>` 멘션
- ✅ 멘션 파이프라인을 통해 다음 user 메시지에 자동 첨부

**남은 작업**
1. ~~파일 드래그 입력~~ — ✅ 사실상 동작 (터미널 paste 자동 변환), 7-A 안내 추가됨
2. 인라인 **이미지 미리보기·관리 UI** (첨부된 것 확인·삭제)
3. (선택) Win/Mac/Linux 플랫폼별 클립보드 호환성 점검

**완료 기준**: 드래그 + 미리보기 + 관리 흐름 동작

**진행 기록**
- ✅ **7-A | Ctrl+V 빈 paste → 이미지 자동 캡처 fallback** (2026-05-10 완료)
  - `commands/paste.rs` 리팩터 — `try_paste_clipboard_image(app) -> PasteOutcome` 헬퍼 분리, `cmd_paste`도 동일 헬퍼 사용
  - `commands/mod.rs` `pub(crate) use paste::try_paste_clipboard_image;` 재노출
  - `event/mod.rs::handle_paste_event` — 빈 paste 시 `try_image_paste_fallback()` 호출 (모든 모달 가드 동일 적용)
  - 사용자 흐름: **Ctrl+V** 누르면
    - 클립보드에 텍스트 있음 → 기존 텍스트 paste (변경 없음)
    - 클립보드에 이미지만 있음 → 자동 캡처 + `@<path>` 멘션 삽입 (`/paste`와 동일)
    - 클립보드 비어 있음 → 무동작 (silent)
  - `/paste --help` + `cmd.paste` 설명에 "Ctrl+V도 동작" 안내 추가 (en/ko)
  - **백워드 호환**: `/paste` 슬래시 커맨드는 그대로 동작
  - `cargo test -p code-cli-tui --lib` **533/533 통과** (회귀 없음), clippy 무경고, fmt OK
- ⬜ 7-B | 인라인 미리보기·관리 UI (첨부 카운트 배지 + `/attached` 목록·제거)
- ⬜ 7-C | (선택) 플랫폼별 클립보드 호환성 회귀 테스트

---

### R-008 | 백그라운드 태스크 — `/jobs` UI + 완료 알림

**카테고리**: 작업 흐름
**상태**: 🟨 노출·고도화 필요
**의존성**: 없음

**현황**
- ✅ 내부 백그라운드 인프라 (Bash `run_in_background` 등)
- ✅ `commands/cron.rs` — 스케줄링 베이스
- ⚠️ 사용자-facing 작업 관리 UI 부재

**남은 작업**
1. ~~`/jobs` 명령어~~ — ✅ 8-A에서 완료
2. **완료 시 TUI 알림** (배너 / 토스트)
3. (선택) OS 네이티브 알림

**완료 기준**: 백그라운드 작업 추적·알림 동작

**진행 기록**
- ✅ **8-A | `/jobs` 슬래시 커맨드 — 진행 중 작업 스냅샷** (2026-05-10 완료)
  - 신규 파일 `commands/jobs.rs` (~165 라인)
    - `cmd_jobs(app)` — 인디케이터 8개 검사 후 활성 항목만 렌더
    - 인디케이터: streaming(turn elapsed + active tool), background label, pen-edit prep, swarm(tasks complete/failed), consensus(kind/stage/agents), ralph loop, plan pipeline stage, pending consensus synthesis
    - `format_short_duration()` — `Ns` / `NmNs` / `NhNm` 자동 포맷
  - `commands/mod.rs` `mod jobs;` + 3곳 등록 (SLASH_COMMANDS / is_known_command / dispatch)
  - `i18n.rs` `cmd.jobs` + `msg.jobs.header` + `msg.jobs.none` (en/ko) + cmd_desc 매핑
  - 단위 테스트 3개 (format_short_duration의 초/분/시 분기)
  - 사용 흐름:
    - `/jobs` (활성 작업 있음) → "Active jobs:" + 각 인디케이터 한 줄씩
    - `/jobs` (idle) → "No background activity in flight."
  - **존재하는 인프라 노출만** — 새 백그라운드 시스템 추가 X, App 인디케이터 8개를 단일 뷰로 통합
  - `cargo test -p code-cli-tui --lib` **536/536 통과** (533 → 536, +3 신규), clippy 무경고, fmt OK
- ✅ **8-B | 백그라운드 완료 시 자동 TUI 토스트** (2026-05-10 완료)
  - `app/turn.rs::finish_background()` — 라벨 take + 자동 토스트 (이미 toast가 설정된 callsite는 보존)
  - `format_completion_toast(prev_label)` 헬퍼 — `.` / `\u{2026}` / 공백 trim, `✓` 프리픽스, 빈 라벨은 None
  - 자동 토스트가 활성화되는 흐름: Compaction 완료, Swarm 완료/실패, ralph 종료 등 (general_label 가진 모든 BG 완료)
  - 보존되는 흐름: McpDone (이미 "settings saved" 토스트 설정), 기타 명시적 토스트 callsite
  - 단위 테스트 4개 (트레일링 dots/ellipsis trim, dots 없는 라벨 통과, 빈/공백 라벨 None, 유니코드 ellipsis)
  - **회귀 보호**: `self.toast.is_none()` 체크로 기존 명시적 토스트 우선
  - `cargo test -p code-cli-tui --lib` **540/540 통과** (536 → 540, +4 신규), clippy 무경고, fmt OK
- ⬜ 8-C | (선택) OS 네이티브 알림

---

### R-009 | `/` 명령어 인라인 힌트·자동완성

**카테고리**: UX
**상태**: 🟨 노출·고도화 필요
**의존성**: 없음

**현황**
- ✅ 명령 팔레트 / 명령 목록 (`commands/mod.rs`)
- ⚠️ 인라인 힌트·파라미터 도움말 부족

**남은 작업**
1. 입력 중 실시간 명령어 / **파라미터 힌트**
2. ~~`/help <명령어>` 즉시 사용 예시 출력~~ — ✅ 9-A에서 완료
3. 최근 / 자주 쓴 명령어 우선 노출
4. ~~모호한 입력 시 후보 자동 제안~~ — ✅ 9-A에서 부분 완료 (`/help <오타>`)

**완료 기준**: 인라인 힌트 + `/help` 보강 동작

**진행 기록**
- ✅ **9-A | `/help <command>` 상세 + did-you-mean 제안** (2026-05-10 완료)
  - `commands/session.rs` `cmd_help(app, arg)` — 인자 추가, 빈 인자 → 전체 목록 (기존 동작 보존), 인자 있음 → 상세 또는 제안
  - 신규 헬퍼: `render_help_for`, `format_command_detail`, `suggest_similar`
  - `commands/mod.rs` SLASH_COMMANDS의 `/help` `has_args: true` 변경, dispatch에 `arg` 전달
  - 동작:
    - `/help` → 기존 전체 목록 (변경 없음)
    - `/help implement` → "/implement\n  Implement a task...\n  Args: required"
    - `/help impl` → 매칭 X → "Unknown command: /impl. Did you mean: /implement?"
    - `/help xyz` → "Unknown command: /xyz. Run /help for the full list."
  - did-you-mean: 양방향 substring 매칭 (`name.contains(q)` OR `q.contains(name)`)으로 오타·약어 둘 다 잡음, 최대 5개
  - 단위 테스트 6개 (substring/typo/cap/empty/detail-args/detail-no-args)
  - **백워드 호환**: 인자 없는 `/help` 동작 100% 보존
  - `cargo test -p code-cli-tui --lib` **546/546 통과** (540 → 546, +6 신규), clippy 무경고, fmt OK
- ⬜ 9-B | 입력 중 실시간 명령어 / 파라미터 인라인 힌트 (다음 후보)
- ✅ **9-C | 인라인 `/` 메뉴에 favorites/recents 우선 정렬** (2026-05-10 완료)
  - `command_palette/command_palette_rank` 가시성 `pub(crate)` — Ctrl+P 팔레트와 인라인 메뉴 둘 다 동일 랭크 사용
  - `commands/mod.rs::update_menu` — 필터 후 `(favorite_pos, recent_pos)` 기반 rank 계산 → stable sort
  - **랭크 우선순위**: favorites(0~) → recents(100+pos) → 그 외(1000+idx)
  - 인라인 메뉴에서도 자주 쓴 명령어가 자동으로 위로 올라감
  - 기존 `command_palette_items()` (Ctrl+P) 동작 변경 없음 — 같은 함수를 공유
  - 단위 테스트 1개 (favorites → recents → 나머지 순서 검증)
  - `cargo test -p code-cli-tui --lib` **547/547 통과** (546 → 547, +1 신규), clippy 무경고, fmt OK

---

### R-010 | 긴 세션 압축 품질 — 가시화·정책·테스트

**카테고리**: 신뢰성
**상태**: 🟨 노출·고도화 필요
**의존성**: 없음

**현황 (검증된 코드)**
- ✅ `crates/code-cli-core/src/context_package.rs` — `ContextPackageEstimate` 기반 압축 인프라
- ⚠️ 압축 품질의 사용자 가시성·결정 보존 정책 부족

**남은 작업**
1. **압축 시 사용자 결정·핵심 결과 우선 보존** 정책 명시화
2. **압축 전 미리보기** / 압축 후 사용자 가시성
3. ~~**압축 회귀 테스트 강화** (1시간+ 세션 시뮬레이션)~~ — ✅ 10-A에서 완료

**완료 기준**: 1시간+ 세션에서 결정 사항 누락 없음 (회귀 테스트 통과)

**진행 기록**
- ✅ **10-A | 장기 세션 압축 회귀 테스트 강화** (2026-05-10 완료)
  - `compaction.rs` 신규 `FixedSummaryProvider` 헬퍼 — 결정적 요약 텍스트 반환, end-to-end 압축 경로 시뮬레이션 가능
  - 신규 테스트 2개:
    - `compact_messages_preserves_recent_pairs_verbatim_in_long_session` — 100쌍(200메시지) → keep_recent=6 압축 → User-summary + Assistant-ack + 12 verbatim recent (=14 메시지) 형태 검증, recent tail 바이트 단위 일치 검증
    - `compact_messages_is_a_noop_when_input_already_fits_keep_window` — 입력이 keep_recent 안에 들어맞으면 무변환 통과
  - 기존 테스트 9개 + 신규 2개 = compaction.rs 11개 테스트
  - **잡힌 회귀 위험**: 잘못된 split point로 인한 메시지 누락/중복, summary preamble 형태 변경 (단일 User → User+Assistant ack), 짧은 입력에서 불필요한 압축 호출
  - `cargo test -p code-cli-core --lib` **180/180 통과** (178 → 180, +2 신규), clippy 무경고, fmt OK
- ⬜ 10-B | 압축 시 사용자 결정·핵심 결과 우선 보존 정책 (다음 후보, 큰 작업)
- ⬜ 10-C | 압축 전 미리보기 UI

---

## 권장 착수 순서 (1차 스프린트)

이미 베이스가 있는 것부터 **노출·완성**하는 순서가 ROI 최고:

1. ~~**R-003**~~ ✅ — `/undo` 노출 강화 (3-A 안내 메시지 + 3-B 상태바 배지) — **2026-05-10 완료**
2. **R-002** — Plan Mode 승인·실행·거절 루프 완성 (consensus 위에 올리기) ← **다음**
3. **R-001** — Subagents 역할 카탈로그·자동 라우팅 (AgentTool/swarm 위에 올리기)
4. **R-005** — `/implement` 닫기 (plan_pipeline 활성화)
5. **R-004** — `/pen-edit` 고도화 (수정 모드 우선)

## 후속 검토 픽스 (Code-review medium 4건, 2026-05-10 완료)

코드 리뷰에서 잡힌 medium 위험 4건을 후속 패스로 처리. 행동 변경 없음 (안전성·UX 정밀도만 개선).

- **Fix 1: `/implement`·`/status` 경로 traversal 가드** — `resolve_plan_path` 시그니처 `PathBuf` → `Result<PathBuf, String>`. bare slug는 ASCII alphanumeric+`-`+`_`만 허용, path-like는 절대 경로(/, \, drive letter)와 `..` 세그먼트 거부. 호출자(`status.rs::render_detail`, `implement.rs::cmd_implement`) 업데이트. 5개 신규 테스트.
- **Fix 2: `parse_tasks` / `extract_task_block` fenced-code 회피** — 두 함수 모두 ` ``` ` 라인을 토글로 인식, fence 내부의 `### T1.` 헤더는 task로 카운트하지 않음. extract_task_block은 fence 내부 라인을 캡처에 포함(요약 본문에 sample 보존). 2개 신규 테스트.
- **Fix 3: `select_model_for_size` substring 매처 정밀화** — `is_anthropic_alias` 헬퍼 자체 드롭. 모든 family를 family prefix로만 매칭(`claude` substring, `gpt-` prefix, `gemini` substring). bare alias(`opus`, `codex`, `flash` 등)는 어느 family에도 매칭 안 됨 → 사용자 정의 모델명(`opus-finetune-internal`) 안전 보존. 대칭성 + 단순성.
- **Fix 4: `/jobs` Debug 포맷 → 명시적 label** — `format!("{:?}", ...)` 제거, `consensus_kind_label`/`consensus_stage_label`/`plan_pipeline_stage_label` 명시적 match arm 헬퍼 추가 (lowercase 라벨). 3개 신규 테스트.

검증: `cargo test --workspace` **1202/1202** (이전 1192 → 1202, +10 신규), clippy 무경고, fmt OK, release build OK.

---

## 보류 작업 (Deferred)

### R-011 | git auto-commit + dirty worktree 보호

**우선순위**: ⚪ DEFER (사용자 요청으로 보류)
**상태**: 🟥 미착수
**원래 출처**: R-003 sub-task 3-C / 3-D

**남은 작업**
1. 옵션으로 자동 커밋 ON/OFF (`auto_commit` 설정 — off / per-tool / per-turn)
2. 도구 호출 또는 턴 단위 커밋 생성
3. 커밋 메시지 자동 생성 (작업 의도 요약)
4. dirty worktree 충돌 보호

**보류 이유**: 가시성 작업(3-A·3-B)으로 사용자 신뢰 회복 효과는 이미 달성됨. git 통합은 별도 설계·테스트가 필요해 다른 P0 항목이 끝난 뒤 재평가.

## 출처 / 검증 메모

- 본 문서의 **현황** 섹션은 모두 코드베이스 직접 검증 (파일:라인 인용)
- 검증 시점: 2026-05-10
- 비교 대상: Claude Code, Cursor, Codex CLI, Gemini CLI, Aider, Cline / Roo Code
- 핵심 포지셔닝: **"국내 대기업·공공의 폐쇄망에서 사내 모델·도구·정책을 그대로 쓰면서 글로벌 LLM도 동일하게 골라 쓰는 한국형 코딩 에이전트 플랫폼"**
