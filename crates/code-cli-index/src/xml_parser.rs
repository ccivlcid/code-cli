//! tree-sitter XML symbol + import extractor.
//!
//! Generic XML behaviour:
//! - Any element with an `id=` or `name=` attribute → `Fn` node keyed on
//!   that attribute. Lets RAG queries land on Spring beans, Maven goals,
//!   pom plugin configurations, etc.
//! - Attributes whose value matches a dotted Java-style identifier
//!   (`com.example.Foo`) on `class` / `type` / `parameterType` /
//!   `resultType` / `extends` / `import` → `ImportsFrom` edge.
//!
//! MyBatis-specific behaviour (auto-detected by `<mapper namespace="…">`):
//! - Module path is taken from `mapper.namespace` (`a.b.C` → `a::b::C`).
//! - `select` / `insert` / `update` / `delete` / `sql` with `id=` → `Fn`
//!   even when the id-attr rule above already covers them (kept identical
//!   semantics so dedup doesn't double-emit).
//! - `resultMap` with `id=` and `type=` → `TypeAlias` + `ImportsFrom` edge
//!   for the type's fully-qualified class.

use std::path::Path;

use tree_sitter::{Node, Parser, Tree};

use crate::path::to_canonical_rel_or_abs;
use crate::types::{CodeKind, CodeNode, Edge, NodeId, Relation, Visibility};

const TYPE_REF_ATTRS: &[&str] = &[
    "class",
    "type",
    "parameterType",
    "resultType",
    "extends",
    "import",
    "ofType",
    "javaType",
];

const MYBATIS_FN_TAGS: &[&str] = &["select", "insert", "update", "delete", "sql"];

pub fn parse_xml_file(path: &Path, root: &Path) -> (Vec<CodeNode>, Vec<Edge>) {
    let content = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(_) => return (Vec::new(), Vec::new()),
    };
    let rel = to_canonical_rel_or_abs(path, root);
    parse_xml_content(&content, &rel)
}

pub fn parse_xml_content(content: &str, rel_path: &str) -> (Vec<CodeNode>, Vec<Edge>) {
    let mut nodes: Vec<CodeNode> = Vec::new();
    let mut edges: Vec<Edge> = Vec::new();
    let mut seen: std::collections::HashSet<(String, String)> = std::collections::HashSet::new();

    let Some(tree) = parse_tree(content) else {
        return (nodes, edges);
    };
    let root = tree.root_node();

    let module = detect_mybatis_namespace(&root, content)
        .map(|ns| ns.replace('.', "::"))
        .unwrap_or_else(|| rel_to_module(rel_path));
    let file_id: NodeId = rel_path.to_string();

    walk(
        &root, content, &module, rel_path, &file_id, &mut nodes, &mut edges, &mut seen,
    );

    (nodes, edges)
}

fn parse_tree(content: &str) -> Option<Tree> {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_xml::LANGUAGE_XML.into())
        .ok()?;
    parser.parse(content, None)
}

fn detect_mybatis_namespace(root: &Node, content: &str) -> Option<String> {
    let mut found = None;
    visit_elements(root, &mut |elem| {
        if found.is_some() {
            return;
        }
        if tag_name(elem, content).as_deref() == Some("mapper")
            && let Some(ns) = attribute(elem, content, "namespace")
        {
            found = Some(ns);
        }
    });
    found
}

#[allow(clippy::too_many_arguments)]
fn walk(
    node: &Node,
    content: &str,
    module: &str,
    rel_path: &str,
    file_id: &NodeId,
    nodes: &mut Vec<CodeNode>,
    edges: &mut Vec<Edge>,
    seen: &mut std::collections::HashSet<(String, String)>,
) {
    visit_elements(node, &mut |elem| {
        handle_element(elem, content, module, rel_path, file_id, nodes, edges, seen);
    });
}

#[allow(clippy::too_many_arguments)]
fn handle_element(
    elem: &Node,
    content: &str,
    module: &str,
    rel_path: &str,
    file_id: &NodeId,
    nodes: &mut Vec<CodeNode>,
    edges: &mut Vec<Edge>,
    seen: &mut std::collections::HashSet<(String, String)>,
) {
    let Some(tag) = tag_name(elem, content) else {
        return;
    };

    // 1. Type-reference edges from class/type/parameterType/resultType/...
    for attr_name in TYPE_REF_ATTRS {
        if let Some(value) = attribute(elem, content, attr_name)
            && looks_like_dotted_identifier(&value)
        {
            push_import(edges, file_id, value);
        }
    }

    // 2. MyBatis resultMap → TypeAlias node keyed on id, even if generic
    //    id-attr emission below would already create a Fn for the same id.
    let is_mybatis_result_map = tag == "resultMap";
    if is_mybatis_result_map && let Some(id) = attribute(elem, content, "id") {
        push_node(
            &id,
            CodeKind::TypeAlias,
            elem,
            content,
            module,
            rel_path,
            nodes,
            seen,
        );
    }

    // 3. Element with id= or name= → Fn (catches Spring beans, MyBatis
    //    statements, generic XML config). Skip resultMap since it already
    //    emitted as TypeAlias above.
    if !is_mybatis_result_map {
        let id_or_name =
            attribute(elem, content, "id").or_else(|| attribute(elem, content, "name"));
        if let Some(symbol) = id_or_name {
            // Only treat as Fn if the tag is statement-like (MyBatis CRUD,
            // <sql>) or the element actually carries an id attribute. Plain
            // `name=` on a generic element is too noisy to index without a
            // hint.
            let is_mybatis_fn = MYBATIS_FN_TAGS.contains(&tag.as_str());
            let has_explicit_id = attribute(elem, content, "id").is_some();
            if is_mybatis_fn || has_explicit_id {
                push_node(
                    &symbol,
                    CodeKind::Fn,
                    elem,
                    content,
                    module,
                    rel_path,
                    nodes,
                    seen,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn push_node(
    name: &str,
    kind: CodeKind,
    node: &Node,
    content: &str,
    module: &str,
    rel_path: &str,
    nodes: &mut Vec<CodeNode>,
    seen: &mut std::collections::HashSet<(String, String)>,
) {
    if !seen.insert((name.to_string(), format!("{:?}", kind))) {
        return;
    }
    let line_no = node.start_position().row + 1;
    let line_start = line_start_for_byte(content, node.start_byte());
    let sig = first_line_at(content, line_start);
    nodes.push(CodeNode {
        id: format!("{}::{}", module, name),
        name: name.to_string(),
        parent_module: module.to_string(),
        kind,
        path: rel_path.to_string(),
        line: line_no,
        signature: sig,
        visibility: Visibility::Public,
        tags: Vec::new(),
        edges: Vec::new(),
    });
}

fn push_import(edges: &mut Vec<Edge>, file_id: &NodeId, target: String) {
    let edge = Edge {
        source: file_id.clone(),
        target,
        relation: Relation::ImportsFrom,
    };
    if !edges.contains(&edge) {
        edges.push(edge);
    }
}

// ── tree-sitter-xml helpers ───────────────────────────────────

/// Walks the tree, calling `f` for every element-shaped node (`element`,
/// `EmptyElemTag`/`STag`-wrapped, …). The grammar exposes elements as
/// `element` containing a `STag`/`ETag`/`content` triple, plus
/// `EmptyElemTag` for self-closing elements — visitor handles both shapes.
fn visit_elements(node: &Node, f: &mut dyn FnMut(&Node)) {
    if matches!(node.kind(), "element" | "EmptyElemTag") {
        f(node);
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        visit_elements(&child, f);
    }
}

/// Returns the tag name of an `element` (looks inside its `STag`) or of an
/// `EmptyElemTag` directly.
fn tag_name(node: &Node, content: &str) -> Option<String> {
    let target = if node.kind() == "element" {
        first_child_of_kind(node, &["STag", "EmptyElemTag"])?
    } else {
        *node
    };
    let name_node = first_child_of_kind(&target, &["Name"])?;
    content.get(name_node.byte_range()).map(str::to_string)
}

/// Returns an attribute value (without surrounding quotes) for the given
/// element, looking inside `STag` / `EmptyElemTag` for `Attribute` children.
fn attribute(node: &Node, content: &str, attr_name: &str) -> Option<String> {
    let target = if node.kind() == "element" {
        first_child_of_kind(node, &["STag", "EmptyElemTag"])?
    } else {
        *node
    };
    let mut cursor = target.walk();
    for child in target.children(&mut cursor) {
        if child.kind() != "Attribute" {
            continue;
        }
        let Some(name_node) = first_child_of_kind(&child, &["Name"]) else {
            continue;
        };
        let Some(name) = content.get(name_node.byte_range()) else {
            continue;
        };
        if name != attr_name {
            continue;
        }
        let value_node = first_child_of_kind(&child, &["AttValue"])?;
        let raw = content.get(value_node.byte_range())?;
        return Some(strip_quotes(raw).to_string());
    }
    None
}

fn first_child_of_kind<'a>(node: &Node<'a>, kinds: &[&str]) -> Option<Node<'a>> {
    let mut cursor = node.walk();
    node.children(&mut cursor)
        .find(|child| kinds.contains(&child.kind()))
}

fn strip_quotes(s: &str) -> &str {
    let s = s.trim();
    s.strip_prefix('"')
        .and_then(|t| t.strip_suffix('"'))
        .or_else(|| s.strip_prefix('\'').and_then(|t| t.strip_suffix('\'')))
        .unwrap_or(s)
}

fn looks_like_dotted_identifier(s: &str) -> bool {
    if !s.contains('.') {
        return false;
    }
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    s.chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
}

// ── plain helpers ─────────────────────────────────────────────

fn line_start_for_byte(content: &str, byte_pos: usize) -> usize {
    content
        .get(..byte_pos)
        .and_then(|s| s.rfind('\n').map(|p| p + 1))
        .unwrap_or(0)
}

fn first_line_at(content: &str, byte_pos: usize) -> String {
    content
        .get(byte_pos..)
        .and_then(|s| s.lines().next())
        .unwrap_or("")
        .trim()
        .to_string()
}

fn rel_to_module(rel: &str) -> String {
    let stem = rel.trim_end_matches(".xml").trim_end_matches(".XML");
    stem.replace('/', "::").replace('-', "_")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mybatis_mapper_namespace_drives_module() {
        let src = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE mapper PUBLIC "-//mybatis.org//DTD Mapper 3.0//EN" "http://mybatis.org/dtd/mybatis-3-mapper.dtd">
<mapper namespace="com.example.UserMapper">
  <select id="findById" parameterType="long" resultType="com.example.User">
    SELECT * FROM users WHERE id = #{id}
  </select>
  <insert id="insertUser" parameterType="com.example.User">
    INSERT INTO users(name) VALUES(#{name})
  </insert>
  <update id="updateUser">UPDATE users SET name = #{name} WHERE id = #{id}</update>
  <delete id="deleteUser">DELETE FROM users WHERE id = #{id}</delete>
  <sql id="commonColumns">id, name, created_at</sql>
  <resultMap id="userMap" type="com.example.User">
    <id property="id" column="id"/>
  </resultMap>
</mapper>
"#;
        let (nodes, edges) = parse_xml_content(src, "src/UserMapper.xml");
        let names: Vec<&str> = nodes.iter().map(|n| n.name.as_str()).collect();
        assert!(names.contains(&"findById"), "got: {:?}", names);
        assert!(names.contains(&"insertUser"));
        assert!(names.contains(&"updateUser"));
        assert!(names.contains(&"deleteUser"));
        assert!(names.contains(&"commonColumns"));
        assert!(names.contains(&"userMap"));

        let user_map = nodes.iter().find(|n| n.name == "userMap").unwrap();
        assert_eq!(user_map.kind, CodeKind::TypeAlias);
        assert!(
            user_map.parent_module.contains("com::example::UserMapper"),
            "module: {}",
            user_map.parent_module
        );

        let imports: Vec<&str> = edges
            .iter()
            .filter(|e| e.relation == Relation::ImportsFrom)
            .map(|e| e.target.as_str())
            .collect();
        assert!(
            imports.contains(&"com.example.User"),
            "got imports: {:?}",
            imports
        );
    }

    #[test]
    fn generic_xml_id_attribute_emits_fn() {
        let src = r#"<?xml version="1.0"?>
<beans>
  <bean id="userService" class="com.example.svc.UserService"/>
  <bean id="dataSource" class="org.apache.commons.dbcp2.BasicDataSource"/>
</beans>
"#;
        let (nodes, edges) = parse_xml_content(src, "src/applicationContext.xml");
        let names: Vec<&str> = nodes.iter().map(|n| n.name.as_str()).collect();
        assert!(names.contains(&"userService"));
        assert!(names.contains(&"dataSource"));

        let imports: Vec<&str> = edges
            .iter()
            .filter(|e| e.relation == Relation::ImportsFrom)
            .map(|e| e.target.as_str())
            .collect();
        assert!(imports.contains(&"com.example.svc.UserService"));
        assert!(imports.contains(&"org.apache.commons.dbcp2.BasicDataSource"));
    }

    #[test]
    fn skips_non_dotted_class_attributes() {
        // Plain attribute words like `class="primary"` (CSS / HTML-ish) must
        // not become import edges.
        let src = r#"<root>
  <div class="primary"/>
  <span class="bold-italic"/>
</root>
"#;
        let (_, edges) = parse_xml_content(src, "page.xml");
        let imports: Vec<&str> = edges
            .iter()
            .filter(|e| e.relation == Relation::ImportsFrom)
            .map(|e| e.target.as_str())
            .collect();
        assert!(
            imports.is_empty(),
            "expected no imports for non-dotted classes; got {:?}",
            imports
        );
    }

    #[test]
    fn empty_xml_returns_nothing() {
        let (nodes, edges) = parse_xml_content("", "x.xml");
        assert!(nodes.is_empty());
        assert!(edges.is_empty());
    }
}
