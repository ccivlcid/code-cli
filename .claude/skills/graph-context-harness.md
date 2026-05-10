---
name: graph-context-harness
description: Graph-based context harness design — 3-layer knowledge graph (DevWiki, code-ref, source) for structured AI context routing. Reference when designing knowledge systems or improving context efficiency.
trigger: manual
---

# Graph 기반 컨텍스트 하네스

> 교육 문서 원본: `docs/devwiki_graph_education_guide.md`

## 핵심 개념

AI가 프로젝트 지식을 **그래프(노드+엣지)** 로 구조화해서 탐색하는 방식.
기존 파일 순회 방식(운 기반)을 **규칙 기반 정밀 탐색**으로 대체한다.

## 3층 그래프 구조

### 1. DevWiki 그래프 (`devwiki-graph.json`)
- **역할**: 정책, 설계, 업무 흐름, 패턴 설명
- **질문**: **왜** 이렇게 해야 하는가
- **문서 예시**: `auth-policy.md`, `session-policy.md`, `pattern-controller.md`

### 2. 참고 코드 그래프 (`code-ref-graph.json`)
- **역할**: 구현 예시 템플릿, 코드 지식 문서
- **질문**: **어떤 형태**로 구현해야 하는가
- **문서 예시**: `ref-login-controller.md`, `ref-sso-service.md`
- **신규 프로젝트에서 핵심**: 실제 코드 없을 때 미래 표준 코드를 문서로 정의

### 3. 소스코드 그래프 (`source-graph.json`)
- **역할**: 실제 호출 관계, 의존 구조, 수정 포인트
- **질문**: **실제로 어떻게** 구현되어 있는가
- **생성 방식**: 개발 완료 후 훅으로 자동 생성

## graph.json 노드 구조

```json
{
  "id": "auth-policy",
  "path": "07_devwiki/auth-policy.md",
  "type": "policy_doc",
  "tags": ["auth", "sso", "session"],
  "priority": "high",
  "edges": [
    { "target": "ref-login-controller", "relation": "implements" },
    { "target": "session-policy", "relation": "depends_on" }
  ]
}
```

## 문서 타입 분류

| 타입 | 역할 |
|------|------|
| `policy_doc` | 정책 (왜 이렇게 해야 하는가) |
| `pattern_doc` | 패턴 (어떤 구조를 따르는가) |
| `code_reference` | 코드 참고 문서 (구현 예시) |
| `template_code` | 코드 템플릿 (미래 코드의 표준) |
| `example_impl` | 구현 예시 (실제 동작 코드) |

## RAG와의 차이

| 구분 | RAG | Graph 방식 |
|------|-----|-----------|
| 검색 원리 | 벡터 유사도 (통계적) | 태그 + 관계 (규칙 기반) |
| 검색 단위 | 문서 조각 (chunk) | 문서 전체 (의미 단위) |
| 인프라 | 벡터 DB + 임베딩 모델 | JSON 파일만 |
| 예측 가능성 | 낮음 | 높음 |
| 문서 관계 | 불가 | 엣지로 명시 |
| 적합 규모 | 수백~수천 개 | 수십~수백 개 |

둘은 경쟁이 아닌 보완 관계. 1차는 그래프로 범위 축소, 2차는 RAG로 세부 검색 가능.

## 워크플로

```
개발 초기:  CLAUDE.md → 스펙 → 패턴 → DevWiki 그래프 → 참고 코드 그래프 → 코드 생성
개발 중반:  위 + 훅으로 생성된 source-graph.json 활용
성숙 단계:  3개 그래프 모두 라우팅 → 정책 + 예시 + 실제 코드 패턴 참조
```

## code-cli 적용 방향

code-cli는 이미 유사한 구조를 부분적으로 사용 중:
- `CLAUDE.md` = 정책/설계 문서
- `.claude/skills/*.md` = 패턴/규칙 문서
- 원본 소스 (`/c/project/src/`) = 참고 코드 그래프 역할

향후 확장:
- `graph.json` 기반 자동 문서 라우팅 도구 구현
- 개발 후 훅으로 소스코드 그래프 자동 생성
- DevWiki 검색 슬래시 커맨드 (`/wiki-search`)
