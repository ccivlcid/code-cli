# Plan Pipeline Mode 기획서

## 목적

`Shift+Tab`으로 Plan 권한 상태에 들어가는 순간 `Plan Pipeline Setup` UI를 즉시 띄운다. 사용자가 여기서 Plan 단계와 Development 단계의 provider/model을 각각 고르면, 이후 일반 프롬프트 입력은 자동으로 아래 순서로 실행된다.

```text
사용자 프롬프트
  -> Plan 단계: 선택된 Plan provider/model, read-only Plan 권한
  -> Development 단계: 선택된 Development provider/model, 기존 개발 권한 흐름
  -> 최종 결과 표시
```

이 기능은 기존 `/plan <task>`와 다르다.

| 항목 | 기존 `/plan` | Plan Pipeline Mode |
|---|---|---|
| 실행 방식 | 명령어 1회 실행 | 활성화 중 모든 일반 프롬프트에 자동 적용 |
| 구조 | sub-agent consensus 후 합성/실행 | Plan 모델 1회 -> Development 모델 1회 순차 실행 |
| 목적 | 큰 작업의 계획 합의 | 평소 작업을 Plan 모델과 Development 모델로 역할 분리 |
| 진입 | `/plan <task>` | `Shift+Tab`으로 Plan 진입 시 Setup UI |
| 지속성 | 해당 명령 1회 | 사용자가 비활성화할 때까지 지속 |

## Shift+Tab UX

`Shift+Tab`을 누르면 기존처럼 approval/permission 모드가 순환된다. 단, 모드가 `Plan`에 도달하거나 이미 `Plan` 상태에서 다시 `Shift+Tab`을 누르면 즉시 setup picker가 열린다.

```text
Plan Pipeline Setup

Plan provider         openai/api
Plan model            gpt-5.4
Development provider  anthropic/cli
Development model     claude-sonnet-4-6
Enable Plan Pipeline
Disable Plan Pipeline
```

각 항목을 선택하면 별도 picker로 이동한다.

- `Plan provider`: API/CLI provider 목록. CLI provider는 자체 도구를 실행할 수 있으므로 시작 전에 권한 승인 팝업을 띄운다.
- `Plan model`: 선택된 Plan provider/mode의 모델 목록.
- `Development provider`: API/CLI provider 목록.
- `Development model`: 선택된 개발 provider/mode의 모델 목록.
- `Enable Plan Pipeline`: 설정 저장 후 일반 프롬프트 자동 파이프라인 활성화.
- `Disable Plan Pipeline`: 자동 파이프라인 비활성화.

Plan/Development provider 또는 model을 하나라도 선택하면 Plan Pipeline은 자동 활성화된다. 사용자가 모델을 골랐는데도 `Enable`을 한 번 더 눌러야 하는 흐름은 피한다.

## 런타임 동작

일반 프롬프트만 pipeline 대상이다. `/plan`, `/model`, `/provider` 같은 slash command는 기존 명령 흐름을 그대로 사용한다.

Plan 단계는 강제로 `PermissionMode::Plan`을 사용한다. Native provider/API provider에서는 파일 수정, 쓰기성 bash, destructive command가 차단되어야 한다. Managed CLI provider는 read-only를 code-cli가 완전히 보장할 수 없으므로 실행 전에 승인 팝업을 띄운 뒤 승인된 경우에만 시작한다.

Development 단계는 Plan 결과를 포함한 내부 프롬프트로 자동 제출된다.

```text
User request:
<original user prompt>

Plan-stage output:
<plan model output>

Now implement the request...
```

개발 단계가 끝나면 code-cli는 pipeline 실행 전에 사용하던 provider/model/permission 상태로 복구한다. 따라서 `/provider`, `/model`의 전역 의미가 깨지지 않는다.

## 설정 저장 위치

사용자 전역 설정인 `~/.code-cli/config.toml`에 저장한다.

```toml
[workflow.plan_pipeline]
enabled = true
design_provider = "openai"           # UI label: Plan provider
design_provider_mode = "api"         # UI label: Plan provider mode
design_model = "gpt-5.4"             # UI label: Plan model
development_provider = "anthropic"
development_provider_mode = "cli"
development_model = "claude-sonnet-4-6"
auto_run_development = true
```

프로젝트별 override는 2차 단계로 미룬다. 처음부터 전역/프로젝트 설정을 섞으면 동작 예측이 어려워진다.

## 안전 정책

Plan provider가 CLI mode이면 권한 승인 팝업을 먼저 띄운다. 현재 core에는 managed CLI provider가 자체 도구를 실행할 수 있어 read-only를 완전히 보장하기 어렵기 때문이다.

Development provider는 CLI/API 모두 허용한다. Development 단계는 실제 변경을 수행해야 하므로 기존 code-cli permission/approval 흐름을 그대로 탄다.
