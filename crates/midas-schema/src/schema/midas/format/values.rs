//! Value, string, and expression rendering for the canonical `.midas` writer.

use serde_json::Value as Json;

use crate::schema::format::FIELD_ORDER;

/// Render an expression as bare zero-argument call sugar when possible.
/// `expr()` itself is excluded because that spelling is the string-form marker.
pub(super) fn render_expr(expr: &str) -> String {
  match zero_arg_function(expr) {
    Some(name) => format!("{name}()"),
    None => format!("expr({})", render_string(expr)),
  }
}

fn zero_arg_function(expr: &str) -> Option<&str> {
  let name = expr.strip_suffix("()")?;
  // These spellings take the boolean/string-marker branches before the call
  // branch in the parser, so emitting them as sugar would not round-trip.
  if matches!(name, "expr" | "true" | "false") {
    return None;
  }
  let mut chars = name.chars();
  let first = chars.next()?;
  if !(first.is_ascii_alphabetic() || first == '_') {
    return None;
  }
  if !chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_') {
    return None;
  }
  Some(name)
}

pub(super) fn ordered_fields(map: serde_json::Map<String, Json>) -> Vec<(String, Json)> {
  let mut entries = map
    .into_iter()
    .filter(|(key, value)| emit_field(key, value))
    .collect::<Vec<_>>();
  entries.sort_by_key(|(key, _)| {
    let rank = FIELD_ORDER
      .iter()
      .position(|candidate| candidate == key)
      .unwrap_or(FIELD_ORDER.len());
    (rank, key.clone())
  });
  entries
}

fn emit_field(key: &str, value: &Json) -> bool {
  match value {
    Json::Null => false,
    Json::Array(values) => !values.is_empty(),
    Json::Object(map) => !map.is_empty(),
    Json::Bool(false) if key == "create_default_schema" => false,
    _ => true,
  }
}

/// Replace fence-safe multi-line strings with `{"$sql": ...}` markers so the
/// renderer can align heredoc content with its surrounding indentation.
pub(super) fn wrap_multiline(value: Json) -> Json {
  match value {
    Json::String(text) if fence_eligible(&text) => {
      let mut map = serde_json::Map::new();
      map.insert("$sql".to_string(), Json::String(text));
      Json::Object(map)
    },
    Json::Array(values) => Json::Array(values.into_iter().map(wrap_multiline).collect()),
    Json::Object(map) => {
      // Keep `{"expr": "..."}` untouched so expressions keep their spelling.
      if map.len() == 1 && map.contains_key("expr") {
        return Json::Object(map);
      }
      Json::Object(
        map
          .into_iter()
          .map(|(key, value)| (key, wrap_multiline(value)))
          .collect(),
      )
    },
    other => other,
  }
}

fn fence_eligible(value: &str) -> bool {
  if !value.contains('\n') || value.starts_with('\n') || value.ends_with('\n') {
    return false;
  }
  value
    .split('\n')
    .all(|line| !line.ends_with(' ') && !line.ends_with('\t'))
}

fn render_fence(value: &str, indent: usize) -> String {
  let pad = " ".repeat(indent * 2 + 2);
  let mut out = String::from("sql`\n");
  for line in value.split('\n') {
    if !line.is_empty() {
      out.push_str(&pad);
    }
    out.push_str(line);
    out.push('\n');
  }
  out.push_str(&pad);
  out.push('`');
  out
}

pub(super) fn render_value(value: &Json, indent: usize) -> String {
  match value {
    Json::Null => "null".to_string(),
    Json::Bool(value) => value.to_string(),
    Json::Number(value) => value.to_string(),
    Json::String(value) => render_string(value),
    Json::Array(values) => {
      if values.is_empty() {
        return "[]".to_string();
      }
      if values.iter().all(simple) {
        let items = values
          .iter()
          .map(|value| render_value(value, indent + 1))
          .collect::<Vec<_>>();
        return format!("[{}]", items.join(", "));
      }
      let pad = " ".repeat((indent + 1) * 2);
      let close = " ".repeat(indent * 2);
      let items = values
        .iter()
        .map(|value| format!("{pad}{}", render_value(value, indent + 1)))
        .collect::<Vec<_>>();
      format!("[\n{},\n{close}]", items.join(",\n"))
    },
    Json::Object(map) => {
      if map.is_empty() {
        return "{}".to_string();
      }
      if map.len() == 1 {
        if let Some(Json::String(sql)) = map.get("$sql") {
          return render_fence(sql, indent);
        }
        if let Some(Json::String(expr)) = map.get("expr") {
          return render_expr(expr);
        }
      }
      let entries = ordered_fields(map.clone());
      if entries.iter().all(|(_, value)| simple(value)) {
        let items = entries
          .iter()
          .map(|(key, value)| format!("{} = {}", object_key(key), render_value(value, indent + 1)))
          .collect::<Vec<_>>();
        return format!("{{ {} }}", items.join(", "));
      }
      let pad = " ".repeat((indent + 1) * 2);
      let close = " ".repeat(indent * 2);
      let items = entries
        .iter()
        .map(|(key, value)| format!("{pad}{} = {}", object_key(key), render_value(value, indent + 1)))
        .collect::<Vec<_>>();
      format!("{{\n{},\n{close}}}", items.join(",\n"))
    },
  }
}

fn simple(value: &Json) -> bool {
  match value {
    Json::Null | Json::Bool(_) | Json::Number(_) => true,
    Json::String(value) => !value.contains('\n'),
    _ => false,
  }
}

pub(super) fn render_string(value: &str) -> String {
  if value.contains('\n') {
    // Attribute arguments live at two-space indentation, so the canonical
    // fence aligns content and the closing fence one level deeper.
    if fence_eligible(value) {
      return render_fence(value, 1);
    }
    if !value.contains("\"\"\"") {
      return format!("\"\"\"{value}\"\"\"");
    }
  }
  let mut out = String::with_capacity(value.len() + 2);
  out.push('"');
  for ch in value.chars() {
    match ch {
      '\\' => out.push_str("\\\\"),
      '"' => out.push_str("\\\""),
      '\n' => out.push_str("\\n"),
      '\r' => out.push_str("\\r"),
      '\t' => out.push_str("\\t"),
      '\0' => out.push_str("\\0"),
      other => out.push(other),
    }
  }
  out.push('"');
  out
}

pub(super) fn render_string_array(values: &[String]) -> String {
  let items = values
    .iter()
    .map(|value| render_string(value))
    .collect::<Vec<_>>();
  format!("[{}]", items.join(", "))
}

pub(super) fn name(value: &str) -> String {
  if is_ident(value) {
    value.to_string()
  } else {
    render_string(value)
  }
}

pub(super) fn object_key(value: &str) -> String {
  name(value)
}

fn is_ident(value: &str) -> bool {
  let mut chars = value.chars();
  match chars.next() {
    Some(first) if first.is_ascii_alphabetic() || first == '_' => {},
    _ => return false,
  }
  chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}
