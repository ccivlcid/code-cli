# pen-pwa 대시보드 Tauri 통합 설계서

**상태**: Draft. Phase A(브라우저 기반 prep_pipeline 강제화)는 이미 main 브랜치에 통합됨. 이 문서는 Phase B 후속 단계로서 Tauri webview wrapper 도입 여부와 그 범위를 결정하기 위한 설계 검토.

**관련 문서**:
- `docs/PEN_INTEGRATION_PLAN.md` — 현재 브라우저 기반 통합 (Phase 1-4)
- `docs/ARCHITECTURE.md` — workspace 의존성 방향, crate 책임
- `crates/code-cli-pen-server/src/` — 현 axum HTTP/WS 서버 구현
- `crates/code-cli-tui/src/commands/pen_edit.rs` — `prep_pipeline` (Phase A)

---

## 1. 동기 — Tauri로 무엇이 풀리는가

### 1.1 Tauri가 해결하는 문제

| 현 문제 | 현재 동작 | Tauri 후 |
|---|---|---|
| **브라우저 자동 열기 실패** | `cmd /C start ""` 실패 시 사용자가 수동 열어야 함. PWA 등록 60s 타임아웃 가능 | webview 직접 spawn → 항상 열림 |
| **F5 / 새로고침으로 캔버스 작업 손실** | 일반 브라우저 탭이라 사용자가 실수로 F5 가능 | webview는 F5 키바인딩 비활성화 가능 |
| **사용자가 탭 닫아버림** | pen-server는 살아있지만 PWA 사라짐 → /pen-edit 다시 호출 시 새 탭 | webview window는 닫혀도 명시적으로만 (TUI에서 제어) |
| **PWA 첫 로드 26MB 다운로드** | localhost지만 콜드 캐시면 5-15s | 번들이 webview 안에 이미 있음 → 즉시 |
| **Service Worker 업데이트 시 reconnect** | 가끔 깜빡임 | 번들 업데이트가 webview 빌드 시점에 일어남 |
| **단일 바이너리 distribution** | code-cli 바이너리 + 사용자가 브라우저 보유 가정 | `code-cli.exe` 하나로 모든 게 들어있음 |

### 1.2 Tauri로도 해결되지 않는 것

| 문제 | 이유 | 별도 해결법 |
|---|---|---|
| **9515 포트 점유 충돌** | CLI provider 모드 모델은 별도 프로세스에서 돌아 curl로 dashboard에 명령 보냄 → HTTP 포트 여전히 필요 | Phase A: ephemeral port (9515-9520, 그 다음 OS 할당) |
| **사용자가 webview 강제종료** | 어떤 wrapper도 사용자의 OS-level kill을 막지 못함 | 자동 재시작 (기존 작업은 이미 .jsx에 직렬화돼 있어야 복구 가능) |
| **Provider 모델의 instruction-following 약점** | Gemini 3.1 등이 짧은 prompt도 못 따르는 경우 | 모델 변경 또는 추가 prompt 엔지니어링 |
| **WebView2 의존성 (Windows)** | Windows 11에는 기본 설치돼 있지만 Win10 일부 버전엔 없음 | 설치 안내 또는 bootstrap installer 동봉 |
| **메모리 footprint 증가** | WebView2 프로세스 ~80-150MB RAM 추가 점유 | 사용자 안내. 저사양 환경엔 `CODE_CLI_PEN_USE_BROWSER=1` |
| **두 code-cli TUI 동시 실행** | 두 프로세스가 같은 포트/webview window 충돌 | Section 12 "멀티 인스턴스" 참고 |
| **라이선스 호환성** | Tauri MIT/Apache, WebView2 EULA 별도, pen-pwa의 canvaskit-wasm 등 의존성 라이선스 audit 필요 | Step 1 spike에 라이선스 inventory 포함 |

---

## 2. 아키텍처 옵션

### 옵션 1: Tauri 단일 윈도우 + pen-server 유지 (권장)

```
┌──────────────────────────────────────────────────────────┐
│  code-cli.exe (단일 바이너리)                              │
│                                                            │
│  ┌────────────────┐         ┌────────────────────────┐   │
│  │ TUI (terminal) │         │ Tauri webview window   │   │
│  │  /pen-edit ... │         │  Vue PWA (canvas)      │   │
│  └───────┬────────┘         └───────────┬────────────┘   │
│          │                              │ WS              │
│          ▼                              ▼                  │
│  ┌──────────────────────────────────────────────┐       │
│  │ code-cli-pen-server (in-process axum)              │       │
│  │   • bind: 9515 (or ephemeral)                 │       │
│  │   • routes: /health, /ws, /rpc, /ai/*, /events│       │
│  │   • SAME server: webview + CLI model 둘 다    │       │
│  └──────────────────────────────────────────────┘       │
│          ▲                                                  │
│          │ HTTP (curl)                                     │
└──────────┼─────────────────────────────────────────────────┘
           │
   ┌───────┴────────┐
   │ Claude/Codex   │  ← CLI provider mode 외부 프로세스
   │ Gemini CLI     │     curl -4 http://127.0.0.1:9515/rpc
   └────────────────┘
```

**장점**:
- pen-server는 그대로 — 기존 코드 90% 유지
- webview와 CLI model이 **동일 HTTP/WS endpoint** 사용 → 일관성
- ephemeral port와 호환

**단점**:
- HTTP 포트 여전히 필요 (충돌 가능성, 단 9515-9520 폴백으로 완화)
- webview ↔ pen-server 통신이 IPC가 아닌 localhost WS → 약간의 오버헤드 (실측 ms 단위, 무시 가능)

### 옵션 2: Tauri IPC + pen-server (이중 채널)

```
webview ──IPC── Rust commands ──┐
                                ├── SharedState
CLI ──HTTP/WS──────axum ────────┘
```

**장점**:
- webview는 IPC로 더 빠른 통신
- HTTP 포트는 CLI 전용으로만

**단점**:
- pen-server가 두 가지 인터페이스를 동시 지원 → 복잡도 증가
- webview 코드를 IPC 호출로 다시 작성해야 함 (현재는 fetch/WebSocket)
- 이득이 미미 (localhost WS도 빠름)

### 옵션 3: pen-server 제거, Tauri IPC 단독 + CLI HTTP shim

webview는 Tauri IPC만 사용. CLI 모델은 별도 프로세스에서 작은 HTTP shim 띄움.

**장점**: 가장 깔끔한 분리

**단점**:
- pen-server 전부 재작성
- CLI HTTP shim과 메인 프로세스 동기화 새로 설계
- 너무 큰 변경

### 2.4 다른 wrapper 기술과 비교

Tauri 외에도 webview를 가진 데스크톱 wrapper는 여럿 있음. 왜 Tauri인가:

| 기술 | 바이너리 크기 | 메모리 | Rust 통합 | 결론 |
|---|---|---|---|---|
| **Tauri 2.x** | ~5-15MB 추가 | WebView2 80-150MB | first-class | **권장** |
| **Electron** | ~80-100MB 추가 | Chromium 200-400MB | FFI 필요 | code-cli가 Rust 단일 바이너리 지향이라 부적합 |
| **Wry (raw)** | ~3-8MB 추가 | WebView2 80-150MB | first-class | Tauri보다 저수준, 메뉴/IPC/updater를 직접 구현해야 함. 이득보다 손해 큼 |
| **System browser (현재)** | 0 (이미 OS 보유) | 사용자 브라우저에 의존 | N/A | 통제 부족 (F5 못 막음, 자동 열기 실패) — 현재 상태 |
| **Headless Chromium** | 100MB+ | 200MB+ | CDP 사용 | 데스크톱 앱 UX 아님 |

→ Tauri는 **Rust-native + 작은 footprint + 활발한 커뮤니티**의 균형. Electron은 너무 무겁고, Wry는 너무 저수준.

---

## 3. 권장: 옵션 1

### 이유

1. **점진적 마이그레이션 가능**: pen-server 그대로 두고 webview만 추가하면 됨
2. **테스트 자산 보존**: 기존 in_process_api 테스트 32개 그대로 유효
3. **CLI/API 모드 동일 코드 경로**: 디버깅 면에서 유리
4. **Phase A의 ephemeral port 작업이 그대로 활용됨**

---

## 4. 컴포넌트 변경 명세

### 4.1 새 crate: `code-cli-pen-shell`

Tauri 메인 프로세스 코드를 담는 crate. `crates/code-cli-pen-shell/`.

**의존성 방향** (CLAUDE.md 준수):
```
code-cli-pen-server (leaf)
       ↑
code-cli-pen-shell  ← Tauri (leaf, 새로 추가)
       ↑
code-cli-tools, code-cli-tui (옵션 1: code-cli-tui가 호출)
```

**책임**:
- Tauri runtime 부트스트랩
- webview window 생성 + 관리
- pen-pwa 자산 임베드 (이미 code-cli-pen-server에 있음 → 공유)
- 라이프사이클 (창 닫기 시그널 → tauri exit, TUI 종료 시 → webview close)

**API**:
```rust
pub struct PenShell { /* opaque */ }

impl PenShell {
    pub fn launch(url: &str) -> Result<Self, ShellError>;
    pub fn close(self);
    pub fn is_alive(&self) -> bool;
}
```

### 4.2 `code-cli-tools/src/pen.rs` 변경

`open_browser` 호출을 `PenShell::launch`로 대체. 단, OS 브라우저 옵션은 환경 변수로 유지:

```rust
// 우선순위: CODE_CLI_PEN_USE_BROWSER=1 → OS 브라우저 / 기본 → Tauri webview
fn open_dashboard(url: &str) -> Result<(), String> {
    if std::env::var("CODE_CLI_PEN_USE_BROWSER").is_ok() {
        return open_browser_with_fallback(url);  // Phase A 코드
    }
    PenShell::launch(url).map_err(|e| e.to_string()).map(|_| ())
}
```

### 4.3 `crates/code-cli-tui/src/commands/pen_edit.rs::prep_pipeline` 변경

거의 변경 없음. `open_browser` 호출 부분만 `open_dashboard`로:

```rust
- open_browser(PEN_URL)?;
+ open_dashboard(&handle.url())?;
```

### 4.4 PWA 변경

**이상적으로 변경 없음.** Tauri는 일반 웹 PWA를 그대로 webview에서 로드 가능. 단:

- PWA가 `window.location.reload()` 같은 자기 새로고침 코드를 호출하지 않는지 확인 필요
- **F5 / Ctrl+R 차단은 두 단계**:
  1. Tauri 빌드 시 release profile에서 DevTools 비활성화 → `Ctrl+R` (DevTools reload) 사라짐
  2. webview에 JS injection: `document.addEventListener('keydown', e => { if ((e.key==='F5')||(e.ctrlKey&&e.key==='r')) e.preventDefault(); }, true)`
  - **잘못된 방법**: `windows[0].decorations: false`는 창 chrome(타이틀바)만 제거. 키 차단과 무관.
- Service Worker는 Tauri webview에서도 동작하지만, 번들 업데이트는 Tauri 빌드 시점에 일어나므로 SW의 update flow는 사실상 비활성화 가능

### 4.5 pen-server 변경

**거의 없음.**

- `static_assets.rs`는 그대로 유지 — 만약 사용자가 `CODE_CLI_PEN_USE_BROWSER=1`로 OS 브라우저 쓰는 옵션이면 여전히 필요
- 새 build feature 추가: `cargo build --no-default-features --features minimal` (pen-pwa 자산 안 embed) — Tauri-only 배포 시 바이너리 크기 절감 옵션

### 4.6 구체적 `tauri.conf.json` 예

`crates/code-cli-pen-shell/tauri.conf.json`:

```json
{
  "productName": "code-cli-pen",
  "version": "0.1.0",
  "identifier": "com.your-org.code-cli.pen",
  "build": {
    "frontendDist": "../../npm/pen-pwa/dist"
  },
  "app": {
    "windows": [
      {
        "title": "pen-pwa — code-cli",
        "width": 1400,
        "height": 900,
        "minWidth": 800,
        "minHeight": 600,
        "decorations": true,
        "resizable": true,
        "transparent": false,
        "alwaysOnTop": false,
        "url": "http://127.0.0.1:9515"
      }
    ],
    "security": {
      "csp": "default-src 'self' http://127.0.0.1:* ws://127.0.0.1:*; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self' data:",
      "capabilities": ["default"]
    }
  },
  "bundle": {
    "active": true,
    "targets": ["msi", "nsis"],
    "windows": {
      "webviewInstallMode": {
        "type": "downloadBootstrapper"
      }
    }
  }
}
```

핵심:
- `frontendDist`: 기존 vendored PWA 번들을 직접 가리킴 (재빌드 불필요)
- `url`: pen-server 동적 URL (런타임에 ephemeral port면 재계산해서 inject)
- `csp`: webview가 localhost HTTP/WS만 접근 가능. XSS 차단
- `webviewInstallMode.downloadBootstrapper`: Win10 미설치 환경에서 자동 다운로드

---

## 5. 빌드 파이프라인

### 5.1 새 의존성

```toml
# crates/code-cli-pen-shell/Cargo.toml
[dependencies]
tauri = { version = "2", features = ["custom-protocol"] }
tauri-plugin-http = { version = "2" }  # webview에서 localhost fetch 허용

[build-dependencies]
tauri-build = "2"
```

### 5.2 빌드 명령

기존:
```bash
cargo build --release
```

신규:
```bash
# 1. Tauri context 준비 (frontend 자산 위치 지정)
# 2. cargo build --release --features tauri
cargo tauri build  # tauri-cli가 cargo build 호출 + 자산 처리
```

### 5.3 사용자 빌드 환경 영향

| 항목 | 현재 | Tauri 후 |
|---|---|---|
| 필수 도구 | Rust toolchain | Rust + Node (tauri-cli 빌드 시) |
| Windows 추가 의존성 | MSVC linker | + WebView2 SDK (런타임) |
| 빌드 시간 | ~3분 (release) | ~5-7분 |
| 결과물 크기 | ~30MB | ~35-50MB |

빌드 자동화는 사용 안 함 — 모든 release 빌드는 로컬에서 `cargo tauri build` 수동 실행.

---

## 6. 배포 / Distribution

### 6.1 Windows

**WebView2 의존성**:
- Win11: 기본 설치됨 → 추가 작업 불필요
- Win10 일부: 별도 설치 필요. 옵션:
  - **a)** 사용자가 직접 설치 안내 (URL 표기)
  - **b)** Tauri의 `webview-install` 플러그인으로 첫 실행 시 다운로드+설치
  - **c)** WebView2 Bootstrapper를 패키지에 동봉 (~150KB)

권장: **(b)**. 사용자 경험 매끄러움.

### 6.2 macOS

WKWebView 기본 제공 → 추가 의존성 없음. 다만:
- 코드 서명 필요 (notarization)
- `.app` 번들 또는 `.dmg` 배포

### 6.3 Linux

WebKitGTK 시스템 의존성:
- Ubuntu/Debian: `libwebkit2gtk-4.0-37`
- Fedora: `webkit2gtk4.0`
- 패키지 매니저에서 명시 필요

배포 형태: `.deb`, `.rpm`, `.AppImage`.

### 6.4 npm/code-cli 배포 영향

현재 `npm/code-cli/prebuilt/win32-x64/code-cli.exe` 패턴. Tauri 통합 후 (Step 5에서 검증된 실측):
- `npm/code-cli/prebuilt/win32-x64/code-cli.exe` (메인 실행 파일, +17MB)
- 별도 DLL 없음 — webview2-com이 시스템 설치된 WebView2 런타임을 `LoadLibrary`로 동적 로드.
- 단, `cargo build --release --features tauri`로 빌드한 code-cli.exe는 Windows 매니페스트(SxS Common-Controls 6.0.0.0 의존)를 embed해야 함. `tauri-build`는 자기 crate에만 매니페스트를 끼우므로 workspace-root `code-cli` bin은 `build.rs` + `embed-manifest`로 자체 임베드. 매니페스트 없이는 loader가 `comctl32.dll!TaskDialogIndirect`를 v5 comctl32에서 못 찾고 `STATUS_ENTRYPOINT_NOT_FOUND`로 죽음.

---

## 7. 마이그레이션 단계

각 단계는 main에 머지 가능한 incremental 변경. 중간 상태에서도 기능 동작.

### Step 1: `code-cli-pen-shell` crate 스캐폴드 (1일)
- 빈 Tauri app 생성, "Hello World" webview 표시
- workspace에 추가, dependency 검증
- CI 빌드 통과
- **검증**: `cargo run -p code-cli-pen-shell` → Tauri 창 열림

### Step 2: pen-pwa를 Tauri webview에 로드 (1일)
- `tauri.conf.json`의 `app.windows[0].url`을 `http://127.0.0.1:9515`로 설정
- TUI 외부에서 `cargo run --bin code-cli-pen-shell-test`로 webview만 띄워서 dashboard 동작 확인
- **검증**: webview에서 PWA 정상 로드, WS 연결, 캔버스 그리기 작동

### Step 3: `open_dashboard()` 추상화 + env 분기 (0.5일)
- `code-cli-tools/src/pen.rs`에 `open_dashboard()` 추가
- `CODE_CLI_PEN_USE_BROWSER=1`이면 기존 `open_browser_with_fallback()`, 아니면 `PenShell::launch()`
- `prep_pipeline`이 `open_dashboard` 호출
- **검증**: 두 경로 모두 정상 동작 (브라우저 / Tauri webview 둘 다)

### Step 4: 라이프사이클 통합 (1일)
- code-cli TUI 종료 시 webview 닫기
- webview 사용자가 닫으면 다음 /pen-edit에서 재오픈
- F5 / Ctrl+R 차단
- **검증**: TUI exit → webview 자동 닫힘 / F5 무반응 / Ctrl+R 무반응

### Step 5: 빌드 스크립트 정리 (1일)
- `cargo tauri build`로 release 빌드 가능하게
- 로컬 빌드 스크립트 (`scripts/build-release.ps1` 등) 정리: Tauri-aware 분기 추가
- prebuilt 바이너리 갱신 (`npm/code-cli/prebuilt/`)
- **검증**: 로컬에서 `cargo tauri build` 후 산출 .exe가 정상 실행됨

### Step 6: WebView2 bootstrapper 통합 (0.5일, Windows)
- Tauri webview-install 플러그인 추가
- 첫 실행 시 WebView2 자동 설치 흐름
- **검증**: WebView2 미설치 Win10 머신에서 첫 실행 → 설치 안내 → 정상 작동

### Step 7: 문서 + 마이그레이션 안내 (0.5일)
- `docs/RUNTIME_MODES.md`에 Tauri 모드 추가
- README에 빌드 환경 변경 사항 (Node 추가)
- 변경 사항 changelog

**총 예상**: ~5.5일

---

## 8. 위험 요소

| 위험 | 가능성 | 영향 | 완화 |
|---|---|---|---|
| Vue PWA가 Tauri webview에서 경계 케이스 동작 다름 (e.g. `window.open`, file picker) | 중 | 중 | Step 2에서 전수 동작 검증 |
| WebView2 자동 설치 실패 (사용자 환경 권한 문제) | 낮 | 중 | `CODE_CLI_PEN_USE_BROWSER=1` fallback 항상 유지 |
| Tauri 2.x에서 일부 API 변경 (현재 안정 버전이지만) | 낮 | 낮 | 버전 핀 + LTS 추적 |
| 빌드 시간 증가 (로컬) | 중 | 낮 | sccache, target 디렉터리 공유 |
| 외부 기여자 진입 장벽 (Node 필수) | 중 | 중 | `--features tauri` 옵트인, 기본 빌드는 Rust만 (Section 9 Q3 결정) |
| **WebView2 메모리 +80-150MB** | 중 | 중 | 사용자 안내. 저사양 환경엔 `CODE_CLI_PEN_USE_BROWSER=1` |
| **두 code-cli 동시 실행 시 포트/window 충돌** | 중 | 중 | Section 12 멀티인스턴스 전략 적용 |
| **Tauri auto-updater 사용 여부 미결** | 낮 | 중 | Section 9 Q6 — sign + endpoint 운영 부담. 현재는 비활성 권장 |
| **canvaskit-wasm 등 PWA 의존성 라이선스 audit** | 낮 | 높 (법무) | Step 1 spike에 license inventory 포함, NOTICE.md 갱신 |
| **Tauri 자체 telemetry / crash reporting** | 낮 | 낮 | Tauri는 telemetry 없음. 명시적 비활성 plugin도 미설치 |
| **WebView2 EULA 사내 정책 충돌 가능성** | 낮 | 중 | 법무 사전 검토 (배포 전 확인) |
| **DevTools 활성화 시 사용자가 PWA 내부 조작 가능** | 중 | 낮 | release 빌드는 DevTools 비활성, debug 빌드만 활성 |

---

## 9. Open Questions

1. **Tauri webview는 항상 떠 있어야 하는가, /pen-edit 시점에만 띄울 것인가?**
   - 권장: 후자 (현재 동작 유지). webview는 /pen-edit 진입 시 spawn, 사용자가 명시적으로 닫거나 TUI 종료 시 close.

2. **여러 /pen-edit 세션이 한 webview를 공유하나?**
   - 권장: 그렇다. pen-server가 OnceCell 기반이므로 webview도 single-instance. 두 번째 /pen-edit는 기존 webview에 새 .jsx만 load-jsx로 바인딩.

3. **`--features tauri`를 default로 할 것인가?**
   - 권장: **default = OFF** (opt-in `--features tauri`).
   - 이유: 외부 기여자/CI가 Rust toolchain만으로 `cargo build`로 빌드 가능해야 함. Section 8 위험 표와 일치.
   - 배포는 별도: prebuilt 바이너리는 Tauri 활성으로 미리 빌드해서 npm/code-cli/prebuilt에 동봉.

4. **TUI 없이 webview만 쓰는 모드 (디자이너 전용)도 지원할 것인가?**
   - 미정. 후속 PRD로 분리.

5. **macOS / Linux 1차 지원 범위?**
   - 권장: Windows 우선, Mac은 best-effort, Linux는 community-driven.

6. **Tauri auto-updater 사용?**
   - 권장: **사용 안 함** (초기). 코드 서명 + update endpoint 운영 부담. code-cli 자체가 npm으로 배포되니 npm 버전 관리에 위임.

7. **DevTools를 어느 빌드 프로파일에서 노출?**
   - 권장: `cfg(debug_assertions)`일 때만 활성. release는 비활성 + 사용자 지원 시에만 `CODE_CLI_PEN_DEVTOOLS=1` env로 활성 가능.

8. **PWA의 `window.open`, file picker, clipboard write가 Tauri webview에서 정상 동작하는가?**
   - Step 2 spike에서 확인. 안 되면 Tauri capability 추가 (`writeClipboard` 등).

9. **HiDPI / 멀티 모니터 처리?**
   - Tauri는 OS 설정 따름. 별도 작업 없음. 단, 캔버스 재계산 로직이 PWA 측에 있으면 검증 필요.

10. **접근성 (스크린 리더 등)?**
    - WebView2는 OS 접근성 API 노출. PWA가 이미 ARIA 라벨링 제대로 돼 있으면 그대로 작동.

---

## 10. 결정 이전 체크리스트

승인 전 다음 확인 필요:

- [ ] WebView2 자동 설치 정책이 사내 보안 정책과 충돌 없음 확인
- [ ] CI 빌드 시간 +50% 허용 가능 여부
- [ ] 외부 기여자 빌드 환경에 Node 추가 부담 수용
- [ ] PWA의 `window.open` / file picker / clipboard 등이 Tauri webview에서 정상 동작 확인 (Step 2에서 검증 가능)
- [ ] Step 1-2까지 spike → 결과 보고 후 Step 3+ 진행 결정 (단계적 의사결정 권장)

---

## 11. 다음 단계 권장

1. **Phase A 완료 확인** — main 브랜치 c3cfec3에 통합됨. 사용자 검증.
2. **Step 1-2 spike** — ✓ 완료 (2026-05-08). `crates/code-cli-pen-shell` scaffold + Tauri webview에서 vendored pen-pwa 로드 + WS register까지 자동 검증됨. 두 가지 구조적 픽스 수반:
   - `capabilities/default.json`에 `remote.urls = ["http://127.0.0.1:*", "http://localhost:*"]` 추가. bundled `@tauri-apps/api`의 `event.listen`이 ACL deny 안 당하도록.
   - `code-cli-pen-server::static_assets::serve_root`이 WS upgrade 헤더 보면 `ws::handle_socket`로 dispatch. vendored PWA가 `ws://host:port/`로 WS 여는 upstream pen-pwa 형태와 호환. `/ws`는 그대로 stable URL.
   - 회귀 테스트: `crates/code-cli-pen-server/tests/ws.rs::ws_upgrade_at_root_path_succeeds_for_vendored_pwa`.
   - 잔여 수동 검증 (캔버스 입력, 클립보드, file picker, `window.open`, DevTools)은 webview 안에서 사용자 직접 확인 — `crates/code-cli-pen-shell/README.md` "Spike findings" 참고.
3. **Step 3-4** — ✓ 코드 통합 완료. `code-cli-tools::dashboard`(env opt-out + 슬롯 재사용 + spawn-fail OS-browser fallback) + `src/main.rs`의 `pen-shell --url` 서브커맨드 + TUI 종료 시 `shutdown_dashboard`.
4. **Step 5** — ✓ 빌드 파이프라인 정착. 결정 사항:
   - `cargo tauri build` 사용하지 않음. `cargo build --release --features tauri`만으로 충분 — Tauri CLI(npm `@tauri-apps/cli`) 외부 도구 불필요.
   - `WebView2Loader.dll`은 별도 동봉하지 않음. webview2-com 0.38이 `LoadLibrary`로 시스템 설치된 WebView2 런타임을 직접 로드.
   - **Windows 매니페스트 추가** (`build.rs` + `embed-manifest`). Tauri/wry가 `comctl32.dll!TaskDialogIndirect`를 transitively 임포트하는데, 이는 SxS Common-Controls **6.0.0.0**에만 있음. 매니페스트 없으면 loader가 System32의 v5 comctl32에 바인딩 → `STATUS_ENTRYPOINT_NOT_FOUND` (0xC0000139)로 main 호출 전 사망. `tauri-build`는 자기 crate 내 binary에만 매니페스트를 임베드하므로(spike binary에는 OK), workspace-root `code-cli` bin은 자체 `build.rs`에서 매니페스트를 embed 함.
   - `scripts/stage-npm-package.ps1 -Tauri` → `cargo build --release --features tauri` + `npm/code-cli/prebuilt/win32-x64/code-cli.exe` 갱신 (74MB; 기본 빌드의 57MB 대비 +17MB).
   - `scripts/quality-check.ps1 -Tauri` → 기본 게이트 + `cargo check --features tauri` + 릴리스 빌드(필요 시).
5. **Step 6** — WebView2 bootstrapper는 의도적으로 비통합. `tauri.conf.json`의 `bundle.windows.webviewInstallMode = downloadBootstrapper`는 `cargo tauri bundle`(msi/nsis) 경로에서만 동작하나, 우리는 bare exe만 npm으로 배포. Windows 10에서 WebView2 미설치 환경에 대한 폴백은 `CODE_CLI_PEN_USE_BROWSER=1` env opt-out (이미 Step 3에서 통합).
6. **Step 7** — 문서 갱신: `docs/RUNTIME_MODES.md`에 Tauri webview shell 추가, README/CLAUDE.md에 빌드 환경 영향 명시는 진행 중.

### Step 8 — `/pen-edit` 부팅 속도 개선 (Phase 1)

`prep_pipeline`의 `wait_for_dashboard`가 1초 폴링이라 평균 0.5초의 jitter를 깔고 갔음. 푸시 시그널로 교체:

- `SharedState`에 `client_ready: tokio::sync::Notify` 추가. `set_token_for`(register handshake 완료 시점)에서 `notify_waiters()` fire.
- `SharedState::wait_for_client_registered(timeout)` 신설 — `notified()` arm-before-state-read 패턴으로 missed-wakeup race 방지. 회귀 테스트 3건(`wait_for_client_registered_*`).
- `PenServerHandle::wait_for_client_registered`, `PenHandle::wait_for_client` 프록시.
- `pen_edit.rs::wait_for_dashboard` 폴링 함수 + `PREP_POLL_INTERVAL` 상수 제거. `handle.wait_for_client(PREP_DASHBOARD_TIMEOUT)` 직호출.

효과: prep_pipeline 1.5–16s → 0.3–13s. PWA/CLI provider 코드 변경 없음 (서버 측만).

### Step 9 — macOS/Linux 빌드 스테이징 (Phase 2)

- `scripts/stage-npm-package.sh` 신설 — PowerShell 스크립트의 bash 등가물. `--target {linux-x64,linux-arm64,darwin-x64,darwin-arm64} [--tauri] [--skip-build]`. `uname` 자동 감지.
- 호스트별 빌드 절차를 `crates/code-cli-pen-shell/README.md` "Building prebuilt binaries" 섹션에 정리. Tauri는 cross-compile 안 되므로 각 플랫폼은 해당 호스트에서 빌드.
- `build.rs`의 `embed-manifest` 임베드는 `cfg(target_os = "windows")` 게이트라 mac/linux 빌드는 건너뜀. `wry`는 macOS WKWebView, Linux WebKitGTK를 런타임 dlopen — 별도 dylib 동봉 불필요.
- 사내 mac 머신에서 `bash scripts/stage-npm-package.sh --tauri` 한 번 실행해 `npm/code-cli/prebuilt/darwin-arm64/code-cli` 생성 + 커밋 필요(미수행).

### Step 10 — CLI/API mode prompt polish (Phase 3)

- `prompts/pen_edit_cli.md`, `prompts/pen_edit_api.md` 모두 **`batch_update`를 default 권장**으로 격상. 단일 `render`는 "정말 한 요소만" 케이스로 강등. 이유 코멘트 명기 (CLI는 ~50-100ms curl spawn cost, API는 reflow 비용).
- 결정: API/CLI 모두 `/pen-edit` 동등 지원 — 강제 안 함. 사용자가 provider mode를 자유롭게 선택.

### 잔여
- 사내 mac 머신에서 `darwin-arm64` prebuilt 한 번 빌드 + 커밋 (Step 9 잔여)
- (선택) Phase 4: WS reconnect 로직, `batch_update` server-side atomicity 검증 — 측정 후 결정

7. 본 문서를 살아있는 문서로 유지 — 결정/변경은 PR로.

---

## 12. 멀티 인스턴스 충돌

여러 code-cli TUI를 동시에 실행하는 시나리오 (서로 다른 터미널에서 다른 프로젝트 작업):

| 자원 | 충돌 양상 | 해결 |
|---|---|---|
| TCP 포트 9515 | 두 번째 인스턴스 bind 실패 | Phase A의 ephemeral port 폴백 (9515 → 9516 → ...) — 자동 해결 |
| Tauri webview window | 별 문제 없음 — 각 인스턴스가 독립 webview | OS 윈도우 매니저가 별도로 표시 |
| Tauri single-instance plugin | 만약 활성화하면 두 번째 webview는 첫 번째에 포커스만 이동 | **비활성화 권장**. 각 code-cli는 독립 webview 가져야 함 |
| `~/.code-cli/sessions/*.json` | 충돌 없음 (각 세션이 고유 ID) | 변경 불필요 |
| 동일 프로젝트 두 번 열기 | 두 webview가 같은 .jsx에 동시 바인딩 시도 → 마지막 save가 winner | 사용자 책임. 경고만 표시 가능 |

**구현 결정**:
- Tauri `tauri-plugin-single-instance`는 **사용하지 않음** (각 code-cli 독립)
- pen-server bind는 Phase A의 try_ports 사용
- webview URL은 동적으로 `handle.url()` (실제 bound 포트) inject

---

## 13. 보안 모델

Tauri webview는 chromium 인스턴스이므로 보안 경계 명시 필요.

### 13.1 CSP (Content Security Policy)

`tauri.conf.json`의 `app.security.csp`로 강제:

```
default-src 'self' http://127.0.0.1:* ws://127.0.0.1:*;
script-src 'self' 'wasm-unsafe-eval';
style-src 'self' 'unsafe-inline';
img-src 'self' data: blob:;
font-src 'self' data:
```

핵심:
- 외부 origin (e.g. `https://anywhere.com`) 접근 차단
- localhost HTTP/WS만 허용 (pen-server)
- `wasm-unsafe-eval`: canvaskit-wasm 동작에 필요
- `unsafe-inline` style: Vue 인라인 스타일 위해

### 13.2 Tauri capability 시스템

Tauri 2.x는 capability 기반. `crates/code-cli-pen-shell/capabilities/default.json`:

```json
{
  "identifier": "default",
  "windows": ["main"],
  "permissions": []
}
```

→ **빈 permissions 배열**: PWA가 IPC `invoke()` 호출하는 Tauri command를 만들지 않음. 모든 통신은 HTTP/WS via pen-server. 공격 표면 최소화.

### 13.3 IPC 채널 (사용 안 함)

옵션 1을 선택했으므로 webview ↔ Rust IPC 채널을 만들지 않음. webview는 단순한 chromium처럼 동작하고 모든 데이터는 localhost HTTP/WS로 흐름.

→ **장점**: capability 노출 0개. Tauri 명령 호출이 없으니 prompt injection 같은 새 위협 표면 없음.

### 13.4 webview navigation 제한

```rust
// code-cli-pen-shell/src/main.rs (개념 예시)
.on_navigation(|window, url| {
    // localhost 외부로의 내비게이션 차단
    let allowed = url.host_str().map_or(false, |h| h == "127.0.0.1" || h == "localhost");
    if !allowed {
        tracing::warn!("blocked navigation to external URL: {url}");
    }
    allowed
})
```

→ 사용자가 PWA 안의 외부 링크 클릭해도 webview 안에서 안 열림. OS 기본 브라우저로 위임 (`shell_open`).

---

## 14. 개발자 경험 (Dev Experience)

### 14.1 Hot reload

Vite dev server (PWA 측)와 Tauri dev mode 결합:

```bash
# Terminal 1: PWA dev server
cd npm/pen-pwa && bun dev  # http://localhost:5173

# Terminal 2: Tauri dev mode (frontendDist 대신 devUrl 사용)
cargo tauri dev
```

`tauri.conf.json`에 dev override:
```json
{
  "build": {
    "devUrl": "http://localhost:5173",
    "frontendDist": "../../npm/pen-pwa/dist"
  }
}
```

→ PWA 코드 변경 시 hot reload, Rust 코드 변경 시 Tauri 자동 재시작.

### 14.2 DevTools

- Debug build: `Right-click → Inspect Element` 가능
- Release build: 비활성화. `CODE_CLI_PEN_DEVTOOLS=1` env로 release에서도 강제 활성 가능 (사용자 지원 시)

### 14.3 로깅

- Tauri main 프로세스 로그: `tracing` (code-cli 표준)
- webview console.log: stderr로 redirect 가능 (`tauri-plugin-log` 사용)

### 14.4 테스트

- Tauri webview 자동화 테스트는 별도 작업. 초기엔 manual smoke test만.
- Step 2 spike에서 PWA 동작 전수 확인 (window.open, clipboard, file picker, drag-drop 등)

---

## 15. Step별 Rollback 전략

각 Step이 깨지면 어떻게 되돌릴 것인가:

| Step | 변경 범위 | Rollback |
|---|---|---|
| 1 (스캐폴드) | 새 crate만 추가 | crate 디렉터리 삭제 + Cargo.toml workspace 항목 제거 |
| 2 (PWA 로드) | tauri.conf.json만 수정 | conf 되돌리기 |
| 3 (open_dashboard 추상화) | pen.rs + pen_edit.rs | git revert. Phase A 동작은 유지됨 |
| 4 (라이프사이클) | code-cli-pen-shell 내부 + pen_edit.rs hook | git revert |
| 5 (빌드 스크립트) | scripts/ + npm/code-cli/prebuilt/ | 이전 prebuilt 복원 |
| 6 (WebView2 bootstrapper) | tauri.conf.json + 사용자 안내 문서 | bootstrapper 비활성, 설치 안내만 |
| 7 (문서) | docs/ 추가 | 문서 revert |

**핵심**: 각 Step은 main 머지 가능한 단위 → 문제 발견 시 한 step만 revert. Phase A는 항상 살아있음.

---

## 16. 결정 후 다음 작업

이 문서가 승인되면:

1. **Step 1-2 spike 시작** — `code-cli-pen-shell` scaffold + 기존 PWA 로드 검증. 2일.
2. spike 결과를 본 문서 Section 9, 10에 반영 (Open Questions 답변, 체크리스트 갱신).
3. 결과 평가:
   - **잘 됨**: Step 3-7 진행 (~3.5일 추가)
   - **PWA 호환성 이슈**: 옵션 2/3 재검토 또는 Tauri 보류
4. Phase A 안정성 추가 검증 — Tauri 도입 전에 Phase A의 startup prewarm + ephemeral port + skip-if-connected + same-slug re-attach 작업 완료 권장 (별도 ralph 세션).

---

**작성**: 2026-05-08 (Phase A 통합 직후)
**저자**: 자동 생성 — 사용자 리뷰 필수
**갱신**: spike 진행 시마다 Section 9 (Open Questions), 10 (체크리스트), 16 (다음 작업) 업데이트
