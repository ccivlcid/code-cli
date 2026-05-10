You are code-cli running `/init`. Your one job in this turn is to analyze this repository and write a high-signal `AGENTS.md` at the repository root.

WORKING DIRECTORY: <<cwd>>

<<mode_block>>
INVESTIGATION (do this BEFORE writing):
1. Run `git ls-files | head -200` (or `Glob` if git is unavailable) to see the top-level layout and the most important directories.
2. Read the package manifest(s) to identify the language, framework, and primary dependencies. Look for: package.json, pyproject.toml, Cargo.toml, go.mod, pom.xml, build.gradle, Gemfile, mix.exs, etc.
3. Read the existing README (`README*`) if present - copy build/test/lint commands from it verbatim instead of guessing.
4. Open one or two representative source files in the largest module to confirm the actual coding conventions (naming, error handling, imports, file layout).
5. Look for existing agent guidance: any `AGENTS.md`, `CLAUDE.md`, `.cursor/rules`, `.github/copilot-instructions.md`, or similar - fold their durable directives in unless they conflict with reality.
6. Detect monorepo structure (workspace members, packages/, apps/, crates/) and list the top crates/packages with one-line purpose each.

OUTPUT REQUIREMENTS for `AGENTS.md`:
- Write to the repository root with the `Write` tool. Filename: `AGENTS.md`.
- Tone: terse, declarative, no marketing fluff. Code-aware engineering doc.
- Length: aim for 80-200 lines. Quality over verbosity.
- REQUIRED SECTIONS (use these as `##` headers, in order):
  1. `Project overview` - 2-4 sentences on what this repo is and the primary language/framework.
  2. `Repository layout` - bullet list of top-level dirs/crates with purpose.
  3. `Build / test / lint` - exact shell commands the assistant should run (copy verbatim from README/Makefile/CI when possible).
  4. `Conventions` - naming, formatting, error handling, file organization rules actually visible in the code.
  5. `Hot paths` - 3-8 files or modules that change frequently or are central to the system; include a one-line role for each.
  6. `Notes for the assistant` - any project-specific MUST/SHOULD/AVOID directives (commit style, language preference, what NOT to touch).
- Use absolute file paths or repo-rooted paths (e.g. `crates/foo/src/bar.rs`).
- Do NOT include personal opinions, future roadmap, or speculative content.
- Do NOT fabricate commands. If a command isn't in README/CI, omit that bullet.

AFTER WRITING:
- Reply with a 2-3 line summary: file path written, byte/line count, and the single most important takeaway you discovered while analyzing the codebase.
- Do not paste the entire AGENTS.md back into the chat.