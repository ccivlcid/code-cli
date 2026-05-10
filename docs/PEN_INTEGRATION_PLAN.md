# pen-pwa 네이티브 통합 기획서

## 목적

pen-pwa의 디자인 편집 기능을 code-cli 바이너리에 **first-class 기능으로 흡수**한다. 사용자는 별도 플러그인 설치 없이 code-cli TUI에서 슬래시 커맨드로 디자인 작업을 시작할 수 있다.

```text
사용자
  → code-cli TUI
  → /pen-edit "공지사항 화면"
  → 브라우저 자동 오픈, 캔버스 로드
  → 모델이 .jsx를 점진적으로 채움
  → Ctrl+S → 프로젝트의 .jsx 파일에 저장
```

이 기획은 **마켓플레이스 플러그인 경로를 사용하지 않는다**. pen-pwa의 editor-server를 Rust로 포팅하고 브라우저 PWA 자산은 vendoring해서 단일 code-cli 바이너리에 포함시킨다.

## 비교: 마켓플레이스 경로 vs 네이티브 통합

| 항목 | 마켓플레이스 경로 (불채택) | 네이티브 통합 (이 기획) |
|---|---|---|
| 설치 단계 | `cargo install code-cli` + `/plugin marketplace add` + `/plugin install pen-pwa` | `cargo install code-cli` 한 줄 |
| 외부 런타임 | Node 18+ 필수, npm/bun 의존 | 없음 (또는 JSX preprocessing만 옵션) |
| 통신 모델 | Rust → 외부 Node 프로세스(HTTP) | Rust 내부 in-process 호출 |
| 슬래시 커맨드 | `/pen-edit`은 외부 플러그인 스킬 | `/pen-edit`은 code-cli core 커맨드 |
| 권한 / 훅 | 외부 프로세스 안에서만 적용 | code-cli `Pre/PostToolUse` 훅에 자연 통합 |
| 배포 | code-cli + 별도 플러그인 안내 | code-cli 단일 바이너리 |
| 코드 위치 | pen-pwa 별도 레포 의존 | code-cli 워크스페이스에 vendored |

## 슬래시 커맨드 (사용자 표면)

| 커맨드 | 역할 | 산출물 |
|---|---|---|
| `/pen-edit <도메인 설명>` | 디자인 생성/편집 (스마트 기본: 필요 시 브라우저 오픈) | `docs/specs/images/{domain}/{domain}.jsx` (Ctrl+S 시점에 갱신) |
| `/pen-edit-open <도메인 설명>` | 같음, 단 config/ENV 무시하고 무조건 브라우저 오픈 시도 | 위와 동일 |
| `/pen-edit-no-open <도메인 설명>` | 같음, 단 절대 브라우저 안 엶. URL만 시스템 메시지로 표시 | 위와 동일 |
| `/pen-inspect <file.fig>` | `.fig` 파일 구조/스타일 분석 (오프라인, 브라우저 불필요) | 분석 보고서 (시스템 메시지) |
| `/pen-export` | 현재 캔버스 자산 내보내기 | `.pen`(바이너리 스냅샷) + `.png` + `.css` |
| `/pen-monitor` | editor-server SSE 이벤트 실시간 표시 | 실시간 로그 (TUI) |

브라우저 오픈 정책의 상세 우선순위는 [Phase 4](#phase-4--tui-슬래시-커맨드-1주) 참고.

자연어 트리거(슬래시 없이) 예시 — `/interview`처럼 키워드 매칭으로 모델이 알아서 `Pen` 툴 호출:

- "사원 관리 화면 디자인해줘" → `/pen-edit` 워크플로우
- "이 피그마 파일 분석해줘" → `/pen-inspect`
- "디자인 내보내줘" → `/pen-export`

## 아키텍처

```text
사용자 (TUI)
  │  /pen-edit "공지사항"
  ▼
code-cli-tui::commands::pen_edit
  │  HiddenSubmit { 시스템 프롬프트(워크플로우 + admin/business 룰 + 백엔드 금지) }
  ▼
code-cli-core::Engine 턴 루프
  │  tool_use: Pen { action, args }
  ▼
code-cli-tools::pen::Pen                 ◀── orchestration.rs 권한 preflight
  │  Engine 내장 PenServerHandle에 in-process 호출
  ▼
code-cli-pen-server (axum + tokio-tungstenite, 127.0.0.1:9515)
  │  GET  /health                   - 연결 상태 + 토큰
  │  POST /rpc                      - Bearer 인증, 디자인 RPC
  │  POST /ai/open-jsx              - .jsx 바인딩
  │  POST /ai/save-jsx              - 캔버스 → .jsx 저장
  │  GET  /events                   - SSE (ai:prompt, ai:response)
  │  WS   /                         - 브라우저 양방향 채널
  │  GET  /*                        - rust-embed로 PWA 정적 자산
  ▼
브라우저 PWA (사용자 기본 브라우저, 자동 오픈)
```

### 의존성 방향 (CLAUDE.md 준수)

```text
code-cli-pen-server  (leaf)
       ↑
   code-cli-tools  ←  code-cli-core (Engine이 Arc<PenServerHandle> 소유, OnceCell)
                       ↑
                  code-cli-tui, code-cli-server
```

`code-cli-pen-server`는 **leaf crate**. `code-cli-server`(REST API용 axum)와는 별개로 두어 라우트 충돌 / 책임 혼재를 막는다. `code-cli-core::Engine`이 `code-cli-pen-server`를 lazy 소유(`OnceCell`)하여 첫 `/pen-edit` 호출 시점에만 기동한다.

## 핵심 설계 결정

### F1. 프론트엔드 자산 처리

빌드 산출물 vendoring — `crates/code-cli-pen-server/assets/` 디렉터리에 pen-pwa의 `dist/` + `public/`을 복사해서 git에 commit한다. 갱신은 `scripts/sync-pen-assets.ps1`이 담당.

근거:
- git submodule은 빌드 가정(bun + Node + canvaskit-wasm)이 code-cli 빌드 환경에 강제됨 — 거부.
- CI에서 npm pack 다운로드는 사내 SSL 인터셉트 환경에서 깨짐 — 거부.
- 빌드 결과물 commit이 가장 단순. 자산 크기는 ~10-15MB 추정 (canvaskit.wasm 7MB 포함).

### F2. editor-server 포팅 범위

HTTP + WebSocket + SSE + 라우트는 **풀 포팅(Rust)**. JSX preprocessing은 **브라우저 측에서 처리**하도록 클라이언트에 위임.

근거:
- pen-pwa의 `preprocessRpc`는 실패 시 raw passthrough로 동작하도록 이미 설계됨 (`server.ts:157`). 즉, 서버가 preprocessing을 안 해도 브라우저가 raw JSX를 받을 수 있는 구조.
- Phase 0에서 이 가정을 실제로 검증해야 함. 검증 실패 시 Node 사이드카(JSX preprocessing 전용 작은 Node 프로세스) 옵션으로 fallback.

### F3. pen-pwa 레포 관계

별도 레포 유지 + vendored 결과물만 sync. pen-pwa은 디자인 toolchain 팀이 독립적으로 진화하고, code-cli는 vendored 자산만 갱신한다.

근거:
- 두 제품의 릴리즈 사이클 분리.
- code-cli가 pen-pwa의 코드 일부만 사용함 (frontend dist + 일부 hooks 로직).
- 흡수 후 archive 옵션은 pen-pwa 사용자를 lock-out시킴.

### F4. 바이너리 크기 vs 사용성

자산 모두 binary embed (`rust-embed`). 첫 실행 시 download 옵션은 거부.

근거:
- "단일 바이너리 → 즉시 작동"이 이 통합의 핵심 가치.
- canvaskit.wasm 7MB + dist ~3-5MB → release binary 약 25-30MB 예상 (현재 ~15MB 추정에서 +10-15MB).
- 사내망/오프라인 환경에서도 동작해야 한다는 사용 시나리오와 부합.

## 단계별 계획

### Phase 0 — Discovery (3-4일)

- [ ] pen-pwa 레포 빌드 검증 (`bun run build`로 dist 생성 가능한지)
- [ ] dist 트리 크기 측정 (canvaskit.wasm, JS bundle, public)
- [ ] **F2 검증**: 브라우저가 raw JSX(서버 preprocessing 없음)를 처리 가능한지 — 실패 시 Node 사이드카 fallback 결정
- [ ] RPC 명령 카탈로그 추출 (`render`, `set_fill`, `describe`, `batch_update`, `move`, `resize`, ...)
- [ ] WebSocket 메시지 스키마 문서화 (`type: register|event|response`, `id`, `payload`)
- [ ] 본 기획서 커밋

### Phase 1 — `code-cli-pen-server` crate (2주)

신규 leaf crate. pen-pwa editor-server의 Rust 포팅.

```text
crates/code-cli-pen-server/
├── src/
│   ├── lib.rs              # PenServer 구조체, 빌더, run() 진입점
│   ├── http.rs             # axum 라우트 등록
│   ├── ws.rs               # browser ↔ server WebSocket (axum ws extractor)
│   ├── rpc.rs              # /rpc dispatch + Bearer 토큰 검증
│   ├── sse.rs              # /events broadcast (code-cli-server SSE 패턴 차용)
│   ├── ai_jsx.rs           # /ai/open-jsx, /ai/save-jsx (.jsx 검증, 널바이트 거부)
│   ├── assets.rs           # rust-embed로 PWA 정적 자산 서빙
│   └── session.rs          # 토큰 lifecycle, browserWs state 관리
├── assets/                 # vendored: scripts/sync-pen-assets로 채움 (Phase 1에선 빈 placeholder)
├── tests/
│   ├── http_routes.rs      # /health, /rpc 401, /ai/open-jsx 검증
│   ├── ws_handshake.rs     # WebSocket register/response 시나리오
│   └── token_lifecycle.rs  # 브라우저 disconnect → token invalidation
└── Cargo.toml              # axum, tokio, tokio-tungstenite, rust-embed, serde_json, uuid
```

완료 기준:
- `cargo test -p code-cli-pen-server` 전 라우트 통과
- 수동 검증: 외부 pen-pwa 브라우저 PWA를 `127.0.0.1:9515`에 붙여 RPC 호출 성공

### Phase 2 — 프론트엔드 자산 임베딩 (1주)

```text
scripts/sync-pen-assets.ps1
   1. pen-pwa 레포 경로 받기 (인자 또는 ENV)
   2. cd $pen-pwa; bun install; bun run build
   3. cp -r dist/* crates/code-cli-pen-server/assets/
   4. (옵션) cp -r packages/editor-server/public/* assets/public/
   5. crates/code-cli-pen-server/assets/MANIFEST.toml 갱신 (pen-pwa 버전, 체크섬)
```

`rust-embed`로 컴파일 타임에 binary에 포함:

```rust
#[derive(rust_embed::RustEmbed)]
#[folder = "assets/"]
struct PenAssets;
```

`assets/` 디렉터리는 git에 commit. `.gitignore`로 임시 빌드 산출물(`assets/.bun-cache/` 등)은 제외.

완료 기준:
- 단일 `cargo build --release` → 단독 binary 실행만으로 브라우저에서 PWA 로드 + RPC 작동
- 외부 의존성 0 (Node 미설치 환경에서도 동작)

### Phase 3 — Engine 통합 + Pen 툴 (1주)

`code-cli-core::Engine`에 `pen_server: OnceCell<Arc<PenServerHandle>>` 추가. 첫 `/pen-edit` 호출 시 lazy init.

`crates/code-cli-tools/src/pen.rs` 신규 — `Pen` 툴 구현.

```rust
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum PenAction {
    Health,
    OpenJsx { path: PathBuf, project_root: Option<PathBuf> },
    SaveJsx { content: String, path: Option<PathBuf> },
    Rpc { command: String, args: serde_json::Value },
}
```

`Pen` 툴은 `Engine`의 `PenServerHandle`을 통해 in-process 호출. 외부 브라우저는 여전히 9515으로 통신하지만 RPC 자체는 같은 프로세스 안에서 처리.

`src/main.rs::build_tool_registry`에 `Pen` 등록.

완료 기준:
- 모델이 `Pen{Rpc{"render", ...}}` 호출 시 브라우저 캔버스에 즉시 반영
- code-cli 권한 시스템(`Pre/PostToolUse` 훅)이 모든 Pen 호출에 적용

### Phase 4 — TUI 슬래시 커맨드 (1주)

```text
crates/code-cli-tui/src/commands/pen_edit.rs       # /pen-edit, /pen-edit-open, /pen-edit-no-open (~300 LoC)
crates/code-cli-tui/src/commands/pen_inspect.rs    # /pen-inspect
crates/code-cli-tui/src/commands/pen_export.rs     # /pen-export
crates/code-cli-tui/src/commands/pen_monitor.rs    # /pen-monitor
```

#### `/pen-edit` 변형 (3개)

`/pen-edit` 자체는 한 워크플로우지만 **브라우저 오픈 정책**만 다른 3가지 진입점을 제공한다. 플래그(`--no-open`) 대신 별도 슬래시 커맨드로 두는 이유:

- 기존 코드베이스의 `/interview`, `/plan` 패턴(positional only, 플래그 없음)과 일관
- 커맨드 팔레트에서 `/pen-edit-` 입력 시 자동완성으로 세 변형이 모두 노출 → 발견 가능성 ↑
- 슬래시 핸들러 시그니처가 단순 (`fn cmd(app, arg)`) — 플래그 파서 불필요

| 커맨드 | 역할 | config/ENV 영향 |
|---|---|---|
| `/pen-edit <설명>` | 스마트 기본. 4단계 우선순위로 오픈 여부 결정 | 따름 |
| `/pen-edit-open <설명>` | 강제 오픈. config/ENV/headless 감지 모두 무시. 단 `/health == ok`이면 reuse (새 탭 강제로 띄우지 않음) | 무시 |
| `/pen-edit-no-open <설명>` | 절대 안 엶. URL만 시스템 메시지로 표시 | 무시 |

#### 오픈 결정 우선순위 (`/pen-edit` 기본 동작)

```text
1. /health == "ok" (브라우저 이미 연결)        → SkipConnected
2. ENV: CODE_CLI_PEN_NO_OPEN=1                  → SkipEnv
3. config: [pen] auto_open_browser = false     → SkipConfig
4. headless 감지 (DISPLAY/WAYLAND_DISPLAY 없음
   또는 SSH_CONNECTION 설정됨)                  → SkipHeadless
5. 그 외                                        → Open
```

`/pen-edit-open`은 1번만 거치고(reuse를 위해) 2~4를 건너뜀. `/pen-edit-no-open`은 모든 단계를 건너뛰고 즉시 SkipExplicit.

#### 구현 스케치

```rust
// crates/code-cli-tui/src/commands/pen_edit.rs
enum OpenMode { Auto, Open, NoOpen }

enum OpenDecision {
    Open,
    SkipConnected,
    SkipEnv,
    SkipConfig,
    SkipHeadless,
    SkipExplicit,
}

fn resolve_open_decision(
    mode: OpenMode,
    health: &HealthSnapshot,
    config: &PenConfig,
) -> OpenDecision {
    if matches!(mode, OpenMode::NoOpen) {
        return OpenDecision::SkipExplicit;
    }
    if health.status == "ok" {
        return OpenDecision::SkipConnected;
    }
    if matches!(mode, OpenMode::Open) {
        return OpenDecision::Open;
    }
    if std::env::var("CODE_CLI_PEN_NO_OPEN").is_ok() {
        return OpenDecision::SkipEnv;
    }
    if !config.auto_open_browser {
        return OpenDecision::SkipConfig;
    }
    if is_headless() {
        return OpenDecision::SkipHeadless;
    }
    OpenDecision::Open
}

pub(super) fn cmd_pen_edit(app: &mut App, arg: &str) {
    run(app, arg, OpenMode::Auto);
}
pub(super) fn cmd_pen_edit_open(app: &mut App, arg: &str) {
    run(app, arg, OpenMode::Open);
}
pub(super) fn cmd_pen_edit_no_open(app: &mut App, arg: &str) {
    run(app, arg, OpenMode::NoOpen);
}

fn run(app: &mut App, arg: &str, mode: OpenMode) {
    // ... ensure_pen_server, health probe, resolve_open_decision,
    //     conditional webbrowser::open, HiddenSubmit
}
```

각 결정 분기마다 시스템 메시지에 **이유 표시** — 사용자가 "왜 안 열렸지?"를 즉시 디버깅 가능:

```text
○ /pen-edit (admin) → docs/specs/images/notice/notice.jsx
○ pen-server  http://127.0.0.1:9515  (browser already connected — reusing)
```

```text
○ /pen-edit (admin) → docs/specs/images/notice/notice.jsx
○ pen-server  http://127.0.0.1:9515  (skipped: CODE_CLI_PEN_NO_OPEN=1)
○ waiting for browser connection… (Ctrl+C to cancel)
```

```text
○ /pen-edit-no-open (admin) → docs/specs/images/notice/notice.jsx
○ pen-server  http://127.0.0.1:9515  (manual: open this URL in any browser)
```

#### `is_headless()` 감지 로직

```rust
fn is_headless() -> bool {
    // SSH 세션
    if std::env::var("SSH_CONNECTION").is_ok() || std::env::var("SSH_TTY").is_ok() {
        return true;
    }
    // Linux/Wayland: GUI 미설정
    #[cfg(target_os = "linux")]
    {
        let has_x11 = std::env::var("DISPLAY").is_ok();
        let has_wayland = std::env::var("WAYLAND_DISPLAY").is_ok();
        if !has_x11 && !has_wayland {
            return true;
        }
    }
    // Windows: 콘솔 세션이 아니면 headless로 간주
    #[cfg(target_os = "windows")]
    {
        if let Ok(name) = std::env::var("SESSIONNAME") {
            if !name.eq_ignore_ascii_case("Console") {
                return true;
            }
        }
    }
    false
}
```

#### config 키

```toml
[pen]
auto_open_browser = true                    # /pen-edit 기본 동작
browser_command   = ""                      # 빈 값 → OS 기본 (webbrowser crate)
                                            # 채우면 해당 명령으로 실행
                                            # 예: "msedge", "chromium --new-window"
http_port         = 9515
http_timeout_ms   = 30000
```

`/pen-edit-open`은 `auto_open_browser = false`여도 무조건 시도. `browser_command`가 비어있으면 OS 기본 브라우저, 채워져 있으면 해당 명령(보안: 셸 인터프리테이션 없이 `Command::new(arg0).args(...)` 직접 실행).

#### 워크플로우 시스템 프롬프트 (3 변형 공통)

```text
You are code-cli running /pen-edit. Conduct a design session that:
1. Writes the initial .jsx stub at docs/specs/images/{domain}/{domain}.jsx
2. Calls Pen{OpenJsx{path}} to bind the file to the dashboard
3. Iteratively adds sections via Pen{Rpc{"render", {parent_id, jsx}}}, Pen{Rpc{"set_fill", ...}}, Pen{Rpc{"batch_update", ...}}
4. Waits for user Ctrl+S in the browser → dashboard auto-saves to the bound .jsx

CRITICAL:
- Frontend design only. NEVER generate Java, SQL, JSP, or any backend code.
- Screen type (admin vs business) shapes the .jsx stub:
  - Admin: input 32px, radius 3px, border #d3d3d3, popup radius 0px
  - Business: input 39px, radius 0px, border #ccc, popup radius 7px
- Domain inference rules: 공지사항·사용자관리·메뉴관리 → admin;
  대시보드·포털·워크플로우 → business. Ask once if unclear.
- Prefer Pen{Rpc{"batch_update", ...}} over many individual property changes.
```

`i18n` 키 추가 — 한국어 메시지 (`pen.usage`, `pen.error.no_browser`, `pen.error.port_busy`, ...).

완료 기준:
- 신규 클론에서 `cargo install code-cli` 후 `/pen-edit "공지사항"` 한 줄로 브라우저 자동 오픈 + `.jsx` 생성 + 캔버스 렌더 시작
- `/pen-edit-no-open "공지사항"` 시 브라우저 안 열리고 URL만 시스템 메시지에 노출
- `/pen-edit-open "공지사항"` 시 `auto_open_browser = false`여도 브라우저 시도, 단 이미 연결돼 있으면 reuse
- `resolve_open_decision`의 6가지 분기(Open / SkipConnected / SkipEnv / SkipConfig / SkipHeadless / SkipExplicit)에 대한 단위 테스트
- 키워드 트리거("디자인해줘", "화면 만들어줘")로도 모델이 자연스럽게 Pen 툴 호출

### Phase 5 — Polish & 릴리즈 (1주)

- 에러 UX: 브라우저 미연결 / 토큰 만료 / 포트 9515 충돌 → 각각 명확한 actionable 메시지
- 브랜드 validator (옵션): admin/business 사이즈 규격, design system 팔레트 준수 → `pen.rs::validate_brand_compliance`
- `docs/PEN.md` 사용자 가이드
- `CLAUDE.md` 업데이트:
  - Workspace layout 표에 `code-cli-pen-server` 추가
  - High-risk areas에 `crates/code-cli-pen-server/src/ws.rs`(WS lifecycle) 추가
  - RPC 스키마 sync 가이드 (pen-pwa 새 버전 들어올 때)
- `scripts/quality-check.ps1`에 pen-server 테스트 + 자산 매니페스트 체크섬 검증 포함
- E2E: 실제 브라우저(playwright headless 또는 Rust WS 클라이언트 mock)로 자동화 테스트 (선택)

## 위험 + 대응

| 위험 | 가능성 | 영향 | 대응 |
|---|---|---|---|
| canvaskit.wasm 7MB가 binary에 박힘 | 확실 | 中 | 받아들임. 안 되면 F4를 "첫 실행 시 download"로 변경 |
| pen-pwa 프론트엔드 버전 추적 누락 | 中 | 中 | `assets/MANIFEST.toml`에 버전·체크섬, sync 스크립트가 검증, CI에서 stale 체크 |
| F2-c(브라우저 측 JSX preprocessing) 동작 안 함 | 中 | 高 | Phase 0에서 먼저 검증, 안 되면 Node 사이드카 fallback (Phase 1 일정 +1주) |
| Yoga layout 의존성 (yoga-layout-wasm) | 低 | 低 | 브라우저 측만 사용, Rust 측 영향 없음 |
| 포트 9515 충돌 | 高 | 低 | 점유 PID 종료 후 재바인드 옵션, 실패 시 사용자에게 안내 |
| 토큰 lifecycle 버그 (브라우저 닫힘) | 高 | 中 | `Pen{Health}` 모든 RPC 전 검증, `no_app` 시 1회 자동 재시도 |
| WebSocket 다중 연결 | 中 | 中 | pen-pwa 동작 모방 — 새 연결 시 기존 ws close, pending 모두 reject |
| 한국어 docs/규칙 | 低 | 低 | i18n 키 한국어/영어 병행, tool description은 영어 우선 |
| pen-pwa 레포 sync 누락 | 中 | 中 | `assets/MANIFEST.toml` 체크섬 검증을 CI에 추가 |
| `.jsx` 경로 traversal | 低 | 高 | 서버 측에서 이미 검증(`validateJsxPath`), Rust 포팅 시 동일 검증 + 널바이트 거부 + 절대경로 정규화 |
| Engine OnceCell 동시성 (멀티 세션) | 低 | 中 | `Arc<PenServerHandle>`로 공유, 세션마다 독립 토큰 발급 |

## 파일·LoC 추정

| 영역 | 파일 | 추정 LoC |
|---|---|---|
| 신규 crate | `crates/code-cli-pen-server/src/*.rs` | ~1,500 |
| 통합 테스트 | `crates/code-cli-pen-server/tests/*.rs` | ~400 |
| Pen 툴 | `crates/code-cli-tools/src/pen.rs` + tests | ~500 |
| Engine 통합 | `crates/code-cli-core/src/engine/*.rs` 수정 | ~150 |
| TUI 커맨드 (pen_edit 3변형 + 3개) | `crates/code-cli-tui/src/commands/pen_*.rs` | ~750 |
| Config | `crates/code-cli-core/src/config.rs` (`[pen]` 섹션) | ~50 |
| 빌드 스크립트 | `scripts/sync-pen-assets.ps1` | ~80 |
| 자산 (commit) | `crates/code-cli-pen-server/assets/**` | binary, ~10-15MB |
| 문서 | `docs/PEN.md`, `docs/PEN_INTEGRATION_PLAN.md` | ~400 lines |
| **총 Rust LoC** | | **~3,400** |

**기간**: 6주
- Phase 0 (0.5주) — Discovery
- Phase 1 (2주) — `code-cli-pen-server`
- Phase 2 (1주) — 자산 임베딩
- Phase 3 (1주) — Engine 통합 + Pen 툴
- Phase 4 (1주) — TUI 커맨드
- Phase 5 (0.5주) — Polish

## 사용자 시점 흐름

### 설치

```text
cargo install code-cli
# 끝.
```

### 첫 사용 (기본: 자동 오픈)

```text
$ code-cli
> /pen-edit "공지사항 화면"

(code-cli 내부)
1. Engine.pen_server lazy init → axum on 127.0.0.1:9515
2. resolve_open_decision(Auto, health, config) = Open
3. webbrowser::open("http://127.0.0.1:9515")
4. 시스템 메시지:
     ○ /pen-edit (admin) → docs/specs/images/notice/notice.jsx
     ○ pen-server  http://127.0.0.1:9515  (opening default browser…)
5. HiddenSubmit { 워크플로우 프롬프트 }

(브라우저)
6. PWA 로드, WebSocket 연결, 토큰 등록
7. Pen{OpenJsx{".../notice.jsx"}} → 빈 캔버스에 stub 바인딩
8. Pen{Rpc{"render", {...}}} 반복 → 헤더, 검색, 툴바, 테이블, 버튼 순으로 렌더
9. 사용자 Ctrl+S → 캔버스 직렬화 → /ai/save-jsx → notice.jsx 갱신

(완료)
docs/specs/images/notice/
  ├─ notice.jsx  ◀ git diffable
  ├─ notice.css  (있을 시)
  └─ notice.png  (있을 시)
```

### 수동 오픈 (`/pen-edit-no-open` 또는 headless 환경)

```text
$ code-cli
> /pen-edit-no-open "공지사항 화면"

○ /pen-edit-no-open (admin) → docs/specs/images/notice/notice.jsx
○ pen-server  http://127.0.0.1:9515  (manual: open this URL in any browser)
○ waiting for browser connection… (Ctrl+C to cancel)

(사용자가 브라우저에서 URL 오픈 후)
○ browser connected — starting workflow
... (이하 동일)
```

SSH 원격 세션:

```text
$ ssh -L 9515:localhost:9515 user@server
$ code-cli
> /pen-edit "공지사항 화면"

○ /pen-edit (admin) → docs/specs/images/notice/notice.jsx
○ pen-server  http://127.0.0.1:9515  (skipped: headless session)
○ open this URL in your local browser:
    http://127.0.0.1:9515  (already port-forwarded)
○ waiting for browser connection…
```

### Config OFF인 사용자가 1회만 자동 오픈

```text
# ~/.code-cli/config.toml
# [pen]
# auto_open_browser = false

> /pen-edit-open "공지사항"

○ /pen-edit-open (admin) → docs/specs/images/notice/notice.jsx
○ pen-server  http://127.0.0.1:9515  (forced open, ignoring config)
... (자동 오픈 + 워크플로우)
```

### 재편집

```text
> /pen-edit "공지사항 디자인 수정"

(브라우저 이미 떠 있음)
○ /pen-edit (admin) → docs/specs/images/notice/notice.jsx
○ pen-server  http://127.0.0.1:9515  (browser already connected — reusing)
→ 기존 docs/specs/images/notice/notice.jsx 재바인딩 후 이어서 작업
```

## 다음 액션

1. 본 기획서 커밋 (`docs/PEN_INTEGRATION_PLAN.md`)
2. Phase 0 검증 시작:
   - pen-pwa 빌드 (`bun run build`) 가능 환경 확보
   - F2-c(브라우저 측 raw JSX 처리) 검증
   - RPC 카탈로그 + WS 스키마 추출
3. 검증 통과 시 Phase 1 PR 시작 (`crates/code-cli-pen-server` 스캐폴드)
