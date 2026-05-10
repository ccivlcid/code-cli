# Pen Dashboard — Rust 리팩토링 마이그레이션 기획서

## 목적

pen-pwa의 TS/Vue/canvaskit PWA를 **Rust로 다시 작성**한다. 결과물은:
- code-cli-cli 워크스페이스 안에 100% 거주
- bun / Node / TS 의존성 없음
- 단일 `cargo build`로 dashboard 포함 모든 산출물 생성
- pen-pwa 레포 archive

이 문서는 다음 세션에서 작업을 시작할 수 있도록 **결정 사항·아키텍처·단계**를 정리한다. 코드 변경은 포함하지 않는다.

## 포팅 대상 인벤토리

pen-pwa 레포에서 가져와 Rust로 재작성할 범위:

| 컴포넌트 | 원본 위치 | 책임 | Rust 포팅 난이도 |
|---|---|---|---|
| Dashboard UI | `src/` (Vue 라우터·컴포넌트) | 캔버스 표시, 도구 패널, 인스펙터, 저장 버튼 | **High** — 새 UI framework로 처음 작성 |
| 디자인 모델 | `packages/core` | 노드 트리, 레이아웃 계산, JSX 평가 | **High** — Yoga·canvaskit 의존 |
| Vue 컴포넌트 | `packages/vue` | 재사용 UI (버튼, 입력, 패널) | **Medium** — 선택한 Rust UI framework로 재작성 |
| `.fig` / `.pen` 파서 | `packages/cli` (citty) | Figma 파일 분석, 바이너리 export | **Medium** — fzstd·fflate은 Rust 동등물 존재 |
| editor-server | `packages/editor-server` | 이미 `code-cli-pen-server` (Rust)로 포팅 완료 | **Done** |
| codex-plugin | `packages/codex-plugin` | 외부 Codex CLI 통합 | **Drop** — code-cli가 대체 |
| desktop wrapper | `desktop/` (Tauri?) | 데스크톱 앱 빌드 | **Drop or Replace** — 6장 참조 |
| 마켓플레이스 메타 | `agents/`, `skills/`, `hooks/`, `rules/` | Claude Code 플러그인 메타 | **Drop** — code-cli 슬래시 커맨드로 대체 |
| 데모·문서 | `packages/demos`, `packages/docs` | 마케팅·튜토리얼 | **Optional** — 가져오면 `docs/`에 머지 |

## 결정 필요 (다음 세션 시작 전)

### D1. UI 모델 — 네이티브 GUI vs WASM 프론트엔드

| 옵션 | 설명 | 장점 | 단점 |
|---|---|---|---|
| **R1. Native Rust GUI** | 별도 윈도우 (egui/iced/slint/gpui) | 단일 실행 파일, 브라우저 불필요, 모든 의존 Rust로 통일 | 브라우저 UX 손실 (CSS 미리보기, F12, devtools), 디자인-구현 격차 |
| **R2. Rust → WASM** | 브라우저 PWA 유지, 프론트엔드 코드만 Rust로 (yew/leptos/dioxus-web) | 브라우저 UX 유지, code-cli-pen-server가 그대로 호스팅, 구현 측 디자인-실제 매칭 정확 | wasm 번들 큼 (~2-5MB), wasm32 빌드 타깃 필요, framework 생태 작음 |
| **R3. 하이브리드** | TUI에서 일부 + 가벼운 GUI에서 캔버스 | 점진 마이그레이션 | UX 분리, 사용자 학습 부담 |

**권장**: **R2 (Rust → WASM)**.
- 디자인 도구는 본질적으로 "구현 결과를 보면서 편집"하는 작업. 브라우저가 UA(User Agent)이므로 디자인이 실제 사용자 환경에서 어떻게 보일지 직접 확인 가능.
- pen-pwa 사용자가 이미 PWA UX에 익숙.
- pen-server가 정적 자산만 서빙하면 됨 — 이미 있는 인프라(rust-embed) 그대로 활용.
- 단점은 wasm 번들 크기지만 단일 binary 흐름은 유지됨.

### D2. UI Framework (R2 선택 시)

| Framework | 모델 | 디자인 도구 적합성 | 성숙도 |
|---|---|---|---|
| **leptos** | reactive signals, fine-grained | 좋음 (드래그-드롭, 인스펙터 적합) | 1.0+ stable |
| **dioxus** | React-like, hooks | 좋음 (React 경험자 친숙) | 0.6+ stable |
| **yew** | React-like, classic | 보통 (가장 초기, 가장 성숙) | 0.21+ |
| **sycamore** | reactive, signals | 작은 생태 | 0.9 |

**권장**: **leptos** — fine-grained reactivity가 캔버스 인스펙터 같은 다수 작은 위젯 효율적, server fn으로 future server-side 렌더 옵션도 열려 있음.

### D3. 캔버스 렌더링 엔진

캔버스에 디자인을 그리는 방법:

| 옵션 | 설명 | 장점 | 단점 |
|---|---|---|---|
| **HTML5 Canvas 2D API** | 브라우저 native, JS interop으로 호출 | 가장 가벼움, 모든 브라우저 지원 | 고급 기능(필터, blur) 일부 약함 |
| **WebGL via vello (wgpu/wasm)** | GPU 2D 렌더링 (Rust 네이티브) | Skia급 품질, GPU 가속, Rust ecosystem | 번들 큼, WebGL 의존 |
| **canvaskit-wasm 유지** | 기존 Skia wasm 활용 | 픽셀 호환, 기존 코드 재사용 가능 | "Rust 통일" 목표에 반함 (~7MB wasm) |
| **WebGPU via vello** | 차세대 GPU API | 미래 지향 | 브라우저 지원 부분적 (Chrome/Edge OK, Safari·Firefox 부족) |

**권장 (단계적)**:
- **Phase 초기**: HTML5 Canvas 2D — 가장 단순, 빠른 MVP
- **Phase 후기**: vello + WebGL — 고급 디자인 효과 필요 시 도입

### D4. 레이아웃 엔진

pen-pwa은 Yoga(Facebook flexbox 엔진)를 wasm 빌드로 사용. Rust에는 **taffy**가 있다 — Yoga와 호환되는 순수 Rust flexbox 엔진. wasm 타깃 지원.

**결정**: **taffy 채택**. Yoga 호환 모드로 기존 `.jsx` 디자인의 레이아웃 계산이 동일하게 작동하도록.

### D5. 디자인 소스 포맷

pen-pwa은 `.jsx` (React-like JSX)를 디자인 소스로 사용. 이는 JS 런타임으로 평가됨. Rust 환경에서는?

| 옵션 | 설명 |
|---|---|
| **A. `.jsx` 유지 + Rust JSX 파서** | swc-rust(swc) 또는 자체 파서로 `.jsx` 파싱, Rust IR로 컨버트, taffy 레이아웃·canvas로 렌더 |
| **B. 새 포맷 도입** | `.pen-ron` (RON) / `.pen-toml` / 자체 DSL — Rust 친화적, 마이그레이션 필요 |
| **C. JSON IR** | `.jsx`를 빌드 시점에 JSON IR로 컴파일 (pen-pwa의 `editor-server` `preprocessRpc`가 이미 비슷한 일을 함) |

**권장**: **A (`.jsx` 유지)** — git-diffable, 사용자 친숙. swc-rust로 파싱 가능. 다만 JSX 평가는 단순화 (full JS runtime 아님 — JSX 표현식 + props 정도만 지원).

대안적으로 **C** (JSX → JSON IR 컴파일)도 합리적: 빌드 시점에 컴파일, 런타임은 JSON만. 단순한 wasm 번들. 사용자는 여전히 `.jsx`로 작성.

### D6. 빌드 파이프라인

`cargo build`만으로 모든 것이 빌드되어야 한다는 원칙. wasm 빌드 통합 방법:

| 옵션 | 설명 |
|---|---|
| **A. `wasm-pack` + `build.rs`** | code-cli-pen-server `build.rs`가 wasm crate를 wasm-pack로 빌드 → 산출물 임베딩 |
| **B. `trunk` (CLI)** | trunk가 wasm 앱 + HTML/CSS을 한 번에 빌드. 별도 단계로 실행 후 dist만 cargo build에 vendoring |
| **C. cargo workspace + 수동 wasm-bindgen** | 워크스페이스 멤버 crate 하나가 cdylib + wasm32 target. 빌드 스크립트로 산출물 묶기 |

**권장**: **B (trunk + 별도 단계)** — 빌드 의존성 분리, `cargo install code-cli`가 깨지지 않음. release CI가 두 단계를 묶어서 배포. 개발자는 `scripts/build-dashboard.ps1` 같은 단일 스크립트로 일괄 빌드.

### D7. 기존 pen-pwa 데이터 마이그레이션

기존 `.jsx`/`.pen` 파일은?

| 자산 | 마이그레이션 |
|---|---|
| `.jsx` 디자인 소스 | swc-rust로 파싱 시 호환되도록 작성. 기존 파일 그대로 동작해야 함. |
| `.pen` 바이너리 스냅샷 | fflate 압축 + JSON. Rust의 flate2 / serde_json으로 그대로 읽기/쓰기 가능. |
| `.fig` Figma 파일 | fzstd → flate2, 자체 파서 필요 (`packages/cli` 포팅). |
| 사용자 디자인 토큰 / 팔레트 | JSON/CSS — 그대로 |

원칙: 기존 사용자 자산은 손상 없이 새 Rust dashboard에서도 열려야 한다.

## 디렉터리 구조 (제안)

```
code-cli-cli/
├── crates/
│   ├── code-cli-core/                  (기존)
│   ├── code-cli-tools/                  (기존)
│   ├── code-cli-tui/                    (기존)
│   ├── code-cli-pen-server/             (Rust HTTP/WS — 기존)
│   │   └── src/assets.rs          (NEW: rust-embed로 dashboard wasm 임베딩)
│   ├── code-cli-pen-core/               (NEW: 디자인 모델, taffy 레이아웃, JSX 파서, .pen/.fig I/O)
│   └── code-cli-pen-dashboard/          (NEW: leptos 앱, wasm32 타깃, dashboard UI 코드)
├── scripts/
│   ├── build-dashboard.ps1        (NEW: trunk build → dist → assets)
│   └── (기존)
├── docs/
│   ├── PEN.md                      (갱신 — Rust 통합 후)
│   ├── PEN_INTEGRATION_PLAN.md    (Phase 2 완료 처리)
│   ├── PEN_RUST_REFACTOR_PLAN.md  (이 문서)
│   └── (기존)
├── Cargo.toml                       (workspace에 code-cli-pen-core, code-cli-pen-dashboard 추가)
└── (기존)
```

## 단계별 계획

### Phase R1 — 기반 crate (1주)

새 crate 2개:
- `code-cli-pen-core` — 디자인 모델: 노드 트리, taffy 레이아웃 통합, `.jsx` 파서 stub, `.pen` I/O
- `code-cli-pen-dashboard` — leptos 앱 스캐폴드: 빈 캔버스 + 헤더만

빈 PWA를 code-cli-pen-server에서 서빙 가능 상태로.

### Phase R2 — 캔버스 + 노드 렌더링 (1-2주)

- HTML5 Canvas 2D를 leptos 컴포넌트로 wrap
- 사각형/텍스트/이미지 노드 렌더링
- `.jsx` 단순한 파일을 로드해서 캔버스에 그리기 가능

### Phase R3 — 인터랙션 (2-3주)

- 노드 선택, 드래그, 리사이즈
- 인스펙터 패널 (속성 편집)
- Ctrl+S로 `.jsx` 저장 (`Pen.save_jsx` 호출)
- 로드 (`Pen.open_jsx` 응답 처리)

### Phase R4 — RPC 호환 (1주)

- WebSocket 연결, `register` 메시지로 토큰 등록
- code-cli가 보내는 `Pen.rpc` 명령을 dashboard에서 처리:
  - `tool` (render, set_fill, batch_update, ...)
- `ai:prompt`/`ai:response` 이벤트 발행

### Phase R5 — 기존 기능 패리티 (3-4주)

- pen-pwa의 모든 디자인 도구 (선, 다각형, 그룹화, ...)
- 컴포넌트 라이브러리
- 디자인 토큰
- `.fig` import (`/pen-inspect` 가능해짐)
- `.pen` export (`/pen-export` 가능해짐)

### Phase R6 — 폴리시 (1-2주)

- 키보드 단축키
- Undo/redo
- 다국어 (i18n)
- `docs/PEN.md` 갱신
- pen-pwa 레포 archive

**총 추정**: 9-13주 (1명 풀타임 기준)

## 위험과 대응

| 위험 | 가능성 | 영향 | 대응 |
|---|---|---|---|
| wasm 번들 크기 폭증 (~5MB+) | 高 | 中 | trunk + wasm-opt, 코드 스플리팅, 점진 로딩 |
| `.jsx` 파서 호환성 미달 | 中 | 高 | swc-rust 활용, 회귀 테스트로 기존 디자인 100% 로드 검증 |
| 캔버스 성능 (큰 디자인에서 jank) | 中 | 中 | Phase R2까지는 Canvas 2D, 필요 시 Phase R5에서 vello/wgpu 교체 |
| pen-pwa 핵심 알고리즘 (레이아웃, 효과 합성) 누락 | 中 | 高 | 마이그레이션 시 기존 코드 라인-by-라인 리뷰, 누락 기능 목록화 |
| leptos 생태 미성숙 | 低 | 中 | 핵심 부분은 웹 표준 API 직접 사용, framework 의존 최소화 |
| 빌드 파이프라인 복잡 (cargo + trunk) | 中 | 中 | scripts/build-dashboard.ps1로 일괄 wrapping, CI에서 강제 |
| 사용자가 기존 pen-pwa PWA 계속 사용 가능해야 함 (전환 기간) | 中 | 中 | code-cli-pen-server는 `.jsx` 와이어 형식 그대로 → 외부 PWA도 계속 동작 |
| 데스크톱 앱 (Tauri) 대체 | 低 | 低 | code-cli TUI에서 직접 launch + 브라우저로 충분, Tauri 별도 안 함 |

## 다음 세션 시작 체크리스트

다음 세션에서 코드 작업 시작 전 확인:

- [ ] D1~D7 결정 확정
- [ ] `Cargo.toml` workspace에 `code-cli-pen-core`, `code-cli-pen-dashboard` 추가
- [ ] `crates/code-cli-pen-dashboard`에 leptos 스캐폴드 (`cargo init --lib --target wasm32-unknown-unknown`)
- [ ] `scripts/build-dashboard.ps1` 초안: trunk build 실행
- [ ] pen-pwa 레포 read-only access 확보 (코드 참조용)
- [ ] swc-rust 또는 직접 JSX 파서 선택
- [ ] taffy crate 추가 (workspace deps)
- [ ] Phase R1 시작

## 미해결 질문 (다음 세션에서 답해야)

1. **`.jsx` 파싱 깊이** — 단순 JSX (props/children/literals)만 지원? 아니면 표현식·함수·import도? (pen-pwa이 사용하는 범위 조사 필요)
2. **canvaskit 대체 — Skia급 효과 (blur, shadow, gradient mesh) 필요?** 필요하면 vello/skia-safe 채택, 아니면 Canvas 2D로 충분.
3. **인터랙션 UX** — 기존 pen-pwa과 픽셀 호환 vs 새 UX 도입? 기존 사용자 학습 비용 vs 개선 기회.
4. **점진 마이그레이션 vs Big Bang** — 기존 PWA를 일정 기간 유지하면서 Rust 빌드를 옵트인으로 시작하는 게 가능한가? (Phase R1~R3 동안)
5. **테스트 전략** — 기존 Playwright 테스트 그대로 사용 가능 (PWA의 외부 동작은 같음)? 아니면 wasm-bindgen-test로 단위 테스트 위주?

---

## 요약

- 목표: pen-pwa 의존 완전 제거, dashboard PWA를 Rust(WASM)로 다시 작성
- 권장 스택: leptos + Canvas 2D(초기) + taffy 레이아웃 + swc-rust 또는 자체 JSX 파서
- 새 crate 2개: `code-cli-pen-core` (디자인 모델), `code-cli-pen-dashboard` (leptos UI)
- 빌드: `cargo build` + 별도 `scripts/build-dashboard.ps1` (trunk)
- 일정: 9-13주 (단계 R1~R6)
- 다음 세션: D1~D7 결정 후 Phase R1부터 시작
