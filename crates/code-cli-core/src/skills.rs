//! Skill 시스템 — `<dir>/.code-cli/skills/`에서 markdown 스킬을 로드한다.
//!
//! 두 위치를 스캔하며 같은 이름이면 프로젝트가 글로벌을 덮어쓴다:
//! - 글로벌: `~/.code-cli/skills/`
//! - 프로젝트: `<cwd>/.code-cli/skills/`
//!
//! 파일 형식 두 가지를 모두 지원:
//! - 평면: `<skills>/<name>.md`
//! - 디렉토리: `<skills>/<name>/SKILL.md`
//!
//! frontmatter는 YAML이며 `name`이 있어야 등록된다. body는 frontmatter 뒤의 markdown 그대로.

use crate::hooks::HookDefinition;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

/// Skill의 frontmatter 메타데이터.
#[derive(Debug, Clone, Deserialize)]
pub struct SkillMeta {
    /// 스킬 식별자. 슬래시 커맨드/매칭 키로 쓰인다.
    pub name: String,
    /// 한 줄 설명. 자동 매칭 시 user query와 비교된다.
    #[serde(default)]
    pub description: String,
    /// 자동 매칭 트리거 키워드.
    #[serde(default)]
    pub triggers: Vec<String>,
    /// 이 스킬이 활성화될 때 허용되는 도구 화이트리스트 (빈 = 제한 없음).
    #[serde(default)]
    pub tools: Vec<String>,
    /// 이 skill이 등록할 lifecycle hooks. 키는 이벤트 이름(snake_case),
    /// 값은 hook 정의 목록. 예: `post_tool_use: [{ command: "...", ... }]`.
    /// HookManager가 SkillRegistry에서 추출해 자체 etable에 합친다.
    #[serde(default)]
    pub hooks: HashMap<String, Vec<HookDefinition>>,
}

/// 메타데이터 + body + 출처 파일 경로.
#[derive(Debug, Clone)]
pub struct Skill {
    pub meta: SkillMeta,
    pub body: String,
    pub source_path: PathBuf,
}

impl Skill {
    /// 단일 파일을 읽어 Skill로 파싱. frontmatter 누락/형식 오류면 None을
    /// 반환하고 사유를 `tracing::warn`으로 로그한다.
    pub fn load(path: &Path) -> Option<Self> {
        let content = match std::fs::read_to_string(path) {
            Ok(c) => c,
            Err(e) => {
                tracing::warn!("Skill load: failed to read {}: {}", path.display(), e);
                return None;
            }
        };
        let Some((meta, body)) = parse_frontmatter(&content) else {
            tracing::warn!(
                "Skill load: missing or invalid frontmatter in {} — file ignored",
                path.display()
            );
            return None;
        };
        Some(Self {
            meta,
            body,
            source_path: path.to_path_buf(),
        })
    }
}

/// 등록된 스킬 모음. 이름으로 lookup.
#[derive(Debug, Default)]
pub struct SkillRegistry {
    skills: BTreeMap<String, Skill>,
}

impl SkillRegistry {
    /// 글로벌(`~/.code-cli/skills/`) → 프로젝트(`<project_dir>/.code-cli/skills/`) 순으로 로드.
    /// 같은 name이면 프로젝트가 글로벌을 덮어쓴다.
    pub fn load(project_dir: &Path) -> Self {
        let mut registry = Self::default();
        if let Some(home) = dirs::home_dir() {
            registry.scan_dir(&home.join(".code-cli").join("skills"));
        }
        registry.scan_dir(&project_dir.join(".code-cli").join("skills"));
        registry
    }

    /// 명시적 경로들에서만 스캔. 환경(`~/.code-cli/`)에 의존하지 않는 테스트 또는
    /// 임의 디렉토리만 로드하고 싶을 때 사용.
    pub fn load_paths<P: AsRef<Path>>(paths: &[P]) -> Self {
        let mut registry = Self::default();
        for p in paths {
            registry.scan_dir(p.as_ref());
        }
        registry
    }

    fn scan_dir(&mut self, dir: &Path) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut candidates = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() && path.extension().and_then(|s| s.to_str()) == Some("md") {
                candidates.push(path);
            } else if path.is_dir() {
                let skill_md = path.join("SKILL.md");
                if skill_md.exists() {
                    candidates.push(skill_md);
                }
            }
        }
        candidates.sort();
        for path in candidates {
            if let Some(skill) = Skill::load(&path) {
                self.skills.insert(skill.meta.name.clone(), skill);
            }
        }
    }

    pub fn get(&self, name: &str) -> Option<&Skill> {
        self.skills.get(name)
    }

    pub fn all(&self) -> impl Iterator<Item = &Skill> {
        self.skills.values()
    }

    pub fn len(&self) -> usize {
        self.skills.len()
    }

    pub fn is_empty(&self) -> bool {
        self.skills.is_empty()
    }

    /// 사용자 입력에 트리거 키워드가 포함된 스킬을 찾는다.
    /// 빈 query 또는 등록된 트리거가 없는 스킬은 제외.
    pub fn match_triggers<'a>(&'a self, query: &str) -> Vec<&'a Skill> {
        if query.is_empty() {
            return Vec::new();
        }
        let lower = query.to_lowercase();
        self.skills
            .values()
            .filter(|skill| {
                skill.meta.triggers.iter().any(|trigger| {
                    let t = trigger.trim().to_lowercase();
                    !t.is_empty() && lower.contains(&t)
                })
            })
            .collect()
    }
}

/// `---\n<yaml>\n---\n<body>` 형식 파싱. frontmatter가 없거나 깨지면 None.
fn parse_frontmatter(content: &str) -> Option<(SkillMeta, String)> {
    let trimmed = content.trim_start_matches('\u{feff}').trim_start();
    let after_first = trimmed.strip_prefix("---")?;
    // 첫 줄은 보통 비어있어야 함 (---\n)
    let after_first = after_first.strip_prefix('\n').unwrap_or(after_first);
    // 다음 `\n---` 까지가 frontmatter
    let end = after_first.find("\n---")?;
    let yaml = &after_first[..end];
    // `\n---` 뒤를 body로. 닫는 `---` 뒤의 개행도 제거.
    let body_start = end + 4;
    let body = after_first[body_start..]
        .strip_prefix('\n')
        .unwrap_or(&after_first[body_start..])
        .to_string();
    let meta: SkillMeta = serde_yaml::from_str(yaml).ok()?;
    if meta.name.trim().is_empty() {
        return None;
    }
    Some((meta, body))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn parses_frontmatter_with_body() {
        let raw = "---\nname: rust-test\ndescription: run cargo test\n---\n# body\nhello\n";
        let (meta, body) = parse_frontmatter(raw).unwrap();
        assert_eq!(meta.name, "rust-test");
        assert_eq!(meta.description, "run cargo test");
        assert!(body.contains("hello"));
    }

    #[test]
    fn rejects_missing_frontmatter() {
        let raw = "no frontmatter here\n";
        assert!(parse_frontmatter(raw).is_none());
    }

    #[test]
    fn rejects_empty_name() {
        let raw = "---\nname: \"\"\ndescription: x\n---\n";
        assert!(parse_frontmatter(raw).is_none());
    }

    #[test]
    fn loads_flat_md_files() {
        let tmp = TempDir::new().unwrap();
        let skills_dir = tmp.path().join(".code-cli").join("skills");
        std::fs::create_dir_all(&skills_dir).unwrap();
        std::fs::write(
            skills_dir.join("alpha.md"),
            "---\nname: alpha\ndescription: a\n---\nbody-a\n",
        )
        .unwrap();

        let registry = SkillRegistry::load_paths(&[&skills_dir]);
        let skill = registry.get("alpha").unwrap();
        assert_eq!(skill.meta.description, "a");
        assert!(skill.body.contains("body-a"));
    }

    #[test]
    fn loads_directory_form_with_skill_md() {
        let tmp = TempDir::new().unwrap();
        let skills_dir = tmp.path().join(".code-cli").join("skills");
        let skill_dir = skills_dir.join("beta");
        std::fs::create_dir_all(&skill_dir).unwrap();
        std::fs::write(
            skill_dir.join("SKILL.md"),
            "---\nname: beta\ntriggers:\n  - test\n  - cargo\n---\nbody-b\n",
        )
        .unwrap();

        let registry = SkillRegistry::load_paths(&[&skills_dir]);
        let skill = registry.get("beta").unwrap();
        assert_eq!(skill.meta.triggers, vec!["test", "cargo"]);
        assert!(skill.body.contains("body-b"));
    }

    #[test]
    fn match_triggers_finds_keyword_skills() {
        let tmp = TempDir::new().unwrap();
        let skills_dir = tmp.path().join(".code-cli").join("skills");
        std::fs::create_dir_all(&skills_dir).unwrap();
        std::fs::write(
            skills_dir.join("rust.md"),
            "---\nname: rust\ntriggers:\n  - cargo\n  - rustc\n---\nbody\n",
        )
        .unwrap();
        std::fs::write(
            skills_dir.join("ts.md"),
            "---\nname: ts\ntriggers:\n  - tsc\n  - eslint\n---\nbody\n",
        )
        .unwrap();

        let registry = SkillRegistry::load_paths(&[&skills_dir]);
        let matches = registry.match_triggers("please run cargo test");
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].meta.name, "rust");
    }

    #[test]
    fn skill_hooks_merge_into_hook_manager() {
        use crate::hooks::{HookEvent, HookManager};
        let tmp = TempDir::new().unwrap();
        let skills_dir = tmp.path().join(".code-cli").join("skills");
        std::fs::create_dir_all(&skills_dir).unwrap();
        std::fs::write(
            skills_dir.join("with_hooks.md"),
            "---\nname: with_hooks\nhooks:\n  post_tool_use:\n    - command: \"echo done\"\n      tool_filter: [\"Bash\"]\n---\nbody\n",
        )
        .unwrap();

        let registry = SkillRegistry::load_paths(&[&skills_dir]);
        let mut hooks = HookManager::default();
        hooks.merge_skill_hooks(&registry);
        assert_eq!(hooks.hook_count(), 1);
        assert!(hooks.has_hooks(HookEvent::PostToolUse));
    }

    #[test]
    fn match_triggers_ignores_empty_query() {
        let tmp = TempDir::new().unwrap();
        let skills_dir = tmp.path().join(".code-cli").join("skills");
        std::fs::create_dir_all(&skills_dir).unwrap();
        std::fs::write(
            skills_dir.join("a.md"),
            "---\nname: a\ntriggers:\n  - x\n---\nbody\n",
        )
        .unwrap();
        let registry = SkillRegistry::load_paths(&[&skills_dir]);
        assert!(registry.match_triggers("").is_empty());
    }

    #[test]
    fn ignores_files_without_frontmatter() {
        let tmp = TempDir::new().unwrap();
        let skills_dir = tmp.path().join(".code-cli").join("skills");
        std::fs::create_dir_all(&skills_dir).unwrap();
        std::fs::write(skills_dir.join("README.md"), "# just a readme\n").unwrap();
        std::fs::write(skills_dir.join("good.md"), "---\nname: good\n---\nbody\n").unwrap();

        let registry = SkillRegistry::load_paths(&[&skills_dir]);
        assert_eq!(registry.len(), 1);
        assert!(registry.get("good").is_some());
    }

    #[test]
    fn load_paths_layers_in_argument_order() {
        // 같은 name이면 뒤 path가 앞 path를 덮어써야 한다 (load()에서 프로젝트가
        // 글로벌을 덮어쓰는 동작을 보장하는 단위 테스트).
        let tmp = TempDir::new().unwrap();
        let global = tmp.path().join("global");
        let project = tmp.path().join("project");
        std::fs::create_dir_all(&global).unwrap();
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(
            global.join("dup.md"),
            "---\nname: dup\ndescription: from-global\n---\nA\n",
        )
        .unwrap();
        std::fs::write(
            project.join("dup.md"),
            "---\nname: dup\ndescription: from-project\n---\nB\n",
        )
        .unwrap();

        let registry = SkillRegistry::load_paths(&[&global, &project]);
        assert_eq!(registry.len(), 1);
        let dup = registry.get("dup").unwrap();
        assert_eq!(dup.meta.description, "from-project");
    }

    #[test]
    fn same_directory_name_collision_is_path_order_deterministic() {
        let tmp = TempDir::new().unwrap();
        let skills_dir = tmp.path().join("skills");
        let nested = skills_dir.join("z");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(
            skills_dir.join("a.md"),
            "---\nname: dup\ndescription: from-a\n---\nA\n",
        )
        .unwrap();
        std::fs::write(
            nested.join("SKILL.md"),
            "---\nname: dup\ndescription: from-z\n---\nZ\n",
        )
        .unwrap();

        let registry = SkillRegistry::load_paths(&[&skills_dir]);
        let dup = registry.get("dup").unwrap();
        assert_eq!(dup.meta.description, "from-z");
    }

    #[test]
    fn trigger_matches_are_sorted_by_skill_name() {
        let tmp = TempDir::new().unwrap();
        let skills_dir = tmp.path().join("skills");
        std::fs::create_dir_all(&skills_dir).unwrap();
        std::fs::write(
            skills_dir.join("z.md"),
            "---\nname: zeta\ntriggers:\n  - shared\n---\nZ\n",
        )
        .unwrap();
        std::fs::write(
            skills_dir.join("a.md"),
            "---\nname: alpha\ntriggers:\n  - shared\n---\nA\n",
        )
        .unwrap();

        let registry = SkillRegistry::load_paths(&[&skills_dir]);
        let names: Vec<_> = registry
            .match_triggers("shared trigger")
            .iter()
            .map(|skill| skill.meta.name.as_str())
            .collect();
        assert_eq!(names, vec!["alpha", "zeta"]);
    }
}
