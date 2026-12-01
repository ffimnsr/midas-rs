//! Offline SQLx query metadata generated from the schema IR.
//!
//! Midas never opens a database for this path. Rust sources are scanned with
//! `syn`, SQL is parsed with `sqlparser`, and each `sqlx::query!` call is
//! resolved against the DSL schema before writing `.sqlx/query-<hash>.json`.

use std::fs;
use std::path::{
  Path,
  PathBuf,
};

use serde_json::Value;
use sha2::{
  Digest,
  Sha256,
};
use syn::parse::Parser as _;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned as _;
use syn::visit::Visit;
use syn::{
  Expr as SynExpr,
  ExprLit,
  Lit,
  Macro,
  Token,
};

use crate::schema::ir::Schema;
use crate::{
  Error,
  Result,
};

mod describe;
mod types;

use describe::describe;

/// Query macros understood by the scanner.
const QUERY_MACROS: &[&str] = &[
  "query",
  "query_as",
  "query_scalar",
  "query_unchecked",
  "query_as_unchecked",
  "query_scalar_unchecked",
];

/// A `sqlx::query!` site found in a Rust source file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuerySite {
  /// File that contains the call.
  pub file: PathBuf,
  /// 1-based line number.
  pub line: usize,
  /// SQL text passed to the macro.
  pub sql: String,
}

/// A generated `.sqlx` metadata file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedQuery {
  /// Source call site.
  pub source: PathBuf,
  /// Source line.
  pub line: usize,
  /// SQL text.
  pub sql: String,
  /// SQLx query hash.
  pub hash: String,
  /// Metadata JSON.
  pub data: Value,
}

impl PreparedQuery {
  /// Canonical `.sqlx` filename.
  pub fn filename(&self) -> String {
    format!("query-{}.json", self.hash)
  }

  /// Serialize with the same layout SQLx uses.
  pub fn to_bytes(&self) -> Result<Vec<u8>> {
    let mut bytes = serde_json::to_vec_pretty(&self.data)
      .map_err(|error| Error::Codegen(format!("failed to serialize query metadata: {error}")))?;
    bytes.push(b'\n');
    Ok(bytes)
  }
}

/// Result of scanning and resolving a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrepareReport {
  /// Resolved queries keyed by SQL hash.
  pub queries: Vec<PreparedQuery>,
  /// Non-fatal notes.
  pub warnings: Vec<String>,
}

/// Compute SQLx's query hash.
pub fn query_hash(sql: &str) -> String {
  hex::encode(Sha256::digest(sql.as_bytes()))
}

/// Scan one Rust file for query macro call sites.
pub fn scan_file(path: &Path) -> Result<Vec<QuerySite>> {
  let source = fs::read_to_string(path)?;
  let parsed = syn::parse_file(&source)
    .map_err(|error| Error::Codegen(format!("{}: {error}", path.to_string_lossy())))?;
  let mut visitor = MacroVisitor {
    file: path.to_path_buf(),
    sites: Vec::new(),
  };
  visitor.visit_file(&parsed);
  Ok(visitor.sites)
}

/// Recursively scan a directory for Rust sources, skipping build output.
pub fn scan_dir(root: &Path) -> Result<Vec<QuerySite>> {
  let mut sites = Vec::new();
  let mut stack = vec![root.to_path_buf()];
  while let Some(directory) = stack.pop() {
    let mut entries = fs::read_dir(&directory)?.collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by_key(|entry| entry.path());
    for entry in entries {
      let path = entry.path();
      if path.is_dir() {
        let name = path
          .file_name()
          .and_then(|name| name.to_str())
          .unwrap_or_default();
        if matches!(name, "target" | ".git" | ".sqlx" | "node_modules" | ".cargo") {
          continue;
        }
        stack.push(path);
      } else if path.extension().and_then(|extension| extension.to_str()) == Some("rs") {
        sites.extend(scan_file(&path)?);
      }
    }
  }
  sites.sort_by(|left, right| (&left.file, left.line).cmp(&(&right.file, right.line)));
  Ok(sites)
}

/// Resolve every query under `root` against `schema`.
pub fn prepare(schema: &Schema, root: &Path) -> Result<PrepareReport> {
  let sites = scan_dir(root)?;
  let mut queries = Vec::new();
  let warnings = Vec::new();
  for site in sites {
    let query = describe(schema, &site)
      .map_err(|error| Error::Codegen(format!("{}:{}: {error}", site.file.to_string_lossy(), site.line)))?;
    queries.push(query);
  }
  Ok(PrepareReport { queries, warnings })
}

/// Verify that `.sqlx` metadata matches the current sources.
pub fn check(schema: &Schema, root: &Path) -> Result<PrepareReport> {
  let report = prepare(schema, root)?;
  let directory = root.join(".sqlx");
  let mut expected = std::collections::BTreeMap::new();
  for query in &report.queries {
    expected.insert(query.filename(), query.data.clone());
  }

  let mut actual = std::collections::BTreeMap::new();
  if directory.is_dir() {
    for entry in fs::read_dir(&directory)? {
      let path = entry?.path();
      let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        continue;
      };
      if !name.starts_with("query-") || !name.ends_with(".json") {
        continue;
      }
      let text = fs::read_to_string(&path)?;
      let value: Value = serde_json::from_str(&text)
        .map_err(|error| Error::Codegen(format!("{}: invalid metadata: {error}", path.to_string_lossy())))?;
      actual.insert(name.to_string(), value);
    }
  }

  let mut stale = Vec::new();
  for (name, value) in &expected {
    match actual.get(name) {
      Some(existing) if existing == value => {},
      Some(_) => stale.push(format!("{name}: metadata differs from source")),
      None => stale.push(format!("{name}: missing metadata")),
    }
  }
  for name in actual.keys() {
    if !expected.contains_key(name) {
      stale.push(format!("{name}: no matching query in source"));
    }
  }
  if !stale.is_empty() {
    return Err(Error::Codegen(format!(
      "SQLx metadata is stale:\n  {}",
      stale.join("\n  ")
    )));
  }
  Ok(report)
}

/// Write prepared metadata into `directory`.
pub fn write(report: &PrepareReport, directory: &Path) -> Result<()> {
  fs::create_dir_all(directory)?;
  let expected = report
    .queries
    .iter()
    .map(PreparedQuery::filename)
    .collect::<std::collections::BTreeSet<_>>();
  for entry in fs::read_dir(directory)? {
    let path = entry?.path();
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
      continue;
    };
    if name.starts_with("query-") && name.ends_with(".json") && !expected.contains(name) {
      fs::remove_file(&path)?;
    }
  }
  for query in &report.queries {
    fs::write(directory.join(query.filename()), query.to_bytes()?)?;
  }
  Ok(())
}

struct MacroVisitor {
  file: PathBuf,
  sites: Vec<QuerySite>,
}

impl<'ast> Visit<'ast> for MacroVisitor {
  fn visit_macro(&mut self, mac: &'ast Macro) {
    let name = mac.path.segments.last().map(|segment| segment.ident.to_string());
    if let Some(name) = name.filter(|name| QUERY_MACROS.contains(&name.as_str())) {
      if let Some(sql) = sql_literal(&mac.tokens, &name) {
        self.sites.push(QuerySite {
          file: self.file.clone(),
          line: mac.span().start().line,
          sql,
        });
      }
    }
    syn::visit::visit_macro(self, mac);
  }
}

fn sql_literal(tokens: &proc_macro2::TokenStream, name: &str) -> Option<String> {
  let parser = Punctuated::<SynExpr, Token![,]>::parse_terminated;
  let expressions = parser.parse2(tokens.clone()).ok()?;
  let skip = usize::from(name.starts_with("query_as"));
  expressions.iter().skip(skip).find_map(|expression| {
    if let SynExpr::Lit(ExprLit {
      lit: Lit::Str(literal),
      ..
    }) = expression
    {
      Some(literal.value())
    } else {
      None
    }
  })
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn hash_matches_sqlx_sha256_contract() {
    assert_eq!(
      query_hash("select count(*) as count from users"),
      "abc4c60f0b40f1c1d3fef2367e41c1c6a1aaefd63759ec3fae14b73a306a1209"
    );
  }

  #[test]
  fn scanner_finds_query_macros_once() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("main.rs");
    fs::write(
      &path,
      "fn main() {\n  let _ = sqlx::query!(\"select 1\");\n  let _ = sqlx::query_as!(Row, \"select 2\");\n}\n",
    )
    .expect("write");
    let sites = scan_file(&path).expect("scan");
    assert_eq!(sites.len(), 2);
    assert_eq!(sites[0].sql, "select 1");
    assert_eq!(sites[1].sql, "select 2");
    assert_eq!(sites[0].line, 2);
  }
}
