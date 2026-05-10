# .code-cli/

code-cli가 자동 생성한 프로젝트별 설정 영역.

| 파일/디렉토리 | 용도 |
|---|---|
| `project.toml` | system_prompt, disabled_tools, aliases 등 프로젝트 설정 |
| `skills/<name>/SKILL.md` | 프로젝트 스킬 — 자동 매칭, `/<name>` 슬래시 expansion, hook 정의를 모두 담는 단일 단위 |

스킬 한 개에 다음을 모두 정의할 수 있다:
- 트리거 키워드(`triggers`)로 자동 매칭
- 슬래시 커맨드 — `/<skill-name>` 입력 시 body가 user 메시지로 expansion
- hooks — frontmatter `hooks` 섹션에 lifecycle 이벤트별 셸 커맨드 등록

원치 않으면 이 디렉토리를 삭제해도 된다 — code-cli는 다음 실행 시 다시 만들지 않는다.
.gitignore에 `.code-cli/settings.local.json` 같은 로컬 자료만 추가하는 것을 권장한다.
