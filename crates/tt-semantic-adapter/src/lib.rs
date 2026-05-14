use anyhow::Result;
use serde::Deserialize;
use std::path::{Path, PathBuf};
use tt_core::SymbolRef;

// ---------------------------------------------------------------------------
// SemanticProvider trait
// ---------------------------------------------------------------------------

/// Narrow interface for resolving file-to-symbol and symbol-to-impact mappings.
/// The core TimeTrace system never calls this directly — it is injected at the
/// CLI layer when `--semantic-index` is provided.
pub trait SemanticProvider {
    fn symbols_for_files(&self, files: &[PathBuf]) -> Result<Vec<SymbolRef>>;
    fn impacted_symbols(&self, symbols: &[SymbolRef]) -> Result<Vec<SymbolRef>>;
    fn symbol_fingerprint(&self, symbol: &SymbolRef) -> Result<Option<String>>;
}

// ---------------------------------------------------------------------------
// NoopSemanticProvider
// ---------------------------------------------------------------------------

/// Used when Semantic integration is disabled or unavailable.
/// Always returns empty results — never an error.
/// This is the SmartLearn Lesson 4 pattern: degrade cleanly.
pub struct NoopSemanticProvider;

impl SemanticProvider for NoopSemanticProvider {
    fn symbols_for_files(&self, _files: &[PathBuf]) -> Result<Vec<SymbolRef>> {
        Ok(vec![])
    }

    fn impacted_symbols(&self, _symbols: &[SymbolRef]) -> Result<Vec<SymbolRef>> {
        Ok(vec![])
    }

    fn symbol_fingerprint(&self, _symbol: &SymbolRef) -> Result<Option<String>> {
        Ok(None)
    }
}

// ---------------------------------------------------------------------------
// JsonSemanticProvider — reads a Semantic export index
// ---------------------------------------------------------------------------

pub struct JsonSemanticProvider {
    files: Vec<SemanticFile>,
}

impl JsonSemanticProvider {
    pub fn from_path(index_path: &Path) -> Result<Self> {
        let data = std::fs::read_to_string(index_path)
            .map_err(|e| anyhow::anyhow!("Cannot read Semantic index {}: {}", index_path.display(), e))?;

        let index: SemanticIndex = serde_json::from_str(&data)
            .map_err(|e| anyhow::anyhow!("Malformed Semantic index {}: {}", index_path.display(), e))?;

        Ok(Self { files: index.files })
    }
}

impl SemanticProvider for JsonSemanticProvider {
    fn symbols_for_files(&self, files: &[PathBuf]) -> Result<Vec<SymbolRef>> {
        let mut result = Vec::new();
        for sf in &self.files {
            if files.iter().any(|f| f == Path::new(&sf.path)) {
                for sym in &sf.symbols {
                    result.push(SymbolRef {
                        name: sym.name.clone(),
                        kind: Some(sym.kind.clone()),
                        file: Some(PathBuf::from(&sf.path)),
                        start_line: sym.start_line,
                        end_line: sym.end_line,
                        fingerprint: sym.fingerprint.clone(),
                    });
                }
            }
        }
        Ok(result)
    }

    fn impacted_symbols(&self, symbols: &[SymbolRef]) -> Result<Vec<SymbolRef>> {
        // Without a call-graph we can only return symbols in the same file as the input.
        // A richer implementation would use Semantic's impact analysis endpoint.
        let mut result = Vec::new();
        for sym in symbols {
            if let Some(file) = &sym.file {
                let mut co_located = self.symbols_for_files(&[file.clone()])?;
                co_located.retain(|s| s.name != sym.name);
                result.extend(co_located);
            }
        }
        result.dedup_by(|a, b| a.name == b.name);
        Ok(result)
    }

    fn symbol_fingerprint(&self, symbol: &SymbolRef) -> Result<Option<String>> {
        for sf in &self.files {
            for sym in &sf.symbols {
                if sym.name == symbol.name {
                    return Ok(sym.fingerprint.clone());
                }
            }
        }
        Ok(None)
    }
}

// ---------------------------------------------------------------------------
// Semantic index JSON format
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct SemanticIndex {
    files: Vec<SemanticFile>,
}

#[derive(Debug, Deserialize)]
struct SemanticFile {
    path: String,
    symbols: Vec<SemanticSymbol>,
}

#[derive(Debug, Deserialize)]
struct SemanticSymbol {
    name: String,
    kind: String,
    start_line: Option<u32>,
    end_line: Option<u32>,
    fingerprint: Option<String>,
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::NamedTempFile;

    #[test]
    fn noop_provider_returns_empty_never_errors() {
        let p = NoopSemanticProvider;
        assert!(p.symbols_for_files(&[PathBuf::from("any.rs")]).unwrap().is_empty());
        assert!(p.impacted_symbols(&[]).unwrap().is_empty());
        let sym = SymbolRef {
            name: "foo".to_string(),
            kind: None,
            file: None,
            start_line: None,
            end_line: None,
            fingerprint: None,
        };
        assert!(p.symbol_fingerprint(&sym).unwrap().is_none());
    }

    #[test]
    fn json_provider_maps_files_to_symbols() {
        let index_json = r#"
        {
          "files": [
            {
              "path": "src/lib.rs",
              "symbols": [
                {
                  "name": "my_fn",
                  "kind": "function",
                  "start_line": 10,
                  "end_line": 30,
                  "fingerprint": "sha256:abc123"
                }
              ]
            }
          ]
        }
        "#;

        let mut tmp = NamedTempFile::new().unwrap();
        tmp.write_all(index_json.as_bytes()).unwrap();

        let provider = JsonSemanticProvider::from_path(tmp.path()).unwrap();
        let syms = provider
            .symbols_for_files(&[PathBuf::from("src/lib.rs")])
            .unwrap();

        assert_eq!(syms.len(), 1);
        assert_eq!(syms[0].name, "my_fn");
        assert_eq!(syms[0].fingerprint.as_deref(), Some("sha256:abc123"));
    }

    #[test]
    fn json_provider_unknown_file_returns_empty() {
        let index_json = r#"{"files":[]}"#;
        let mut tmp = NamedTempFile::new().unwrap();
        tmp.write_all(index_json.as_bytes()).unwrap();
        let provider = JsonSemanticProvider::from_path(tmp.path()).unwrap();
        let syms = provider
            .symbols_for_files(&[PathBuf::from("nonexistent.rs")])
            .unwrap();
        assert!(syms.is_empty());
    }
}
