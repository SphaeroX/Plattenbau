//! Guards German typography in user-facing messages: no double-encoded UTF-8.

use std::path::{Path, PathBuf};

use plattenbau_core::source::{BlurayProtectionReason, SourceError, bluray_protected_message};

/// Typical leftovers of UTF-8 read as Windows-1252 and saved again.
fn mojibake_markers() -> [String; 4] {
    [
        "\u{00e2}\u{20ac}".to_string(), // quotes and dashes
        "\u{00c3}\u{00a4}".to_string(), // a umlaut
        "\u{00c3}\u{00bc}".to_string(), // u umlaut
        "\u{00c3}\u{00b6}".to_string(), // o umlaut
    ]
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, out);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| ["rs", "ts", "svelte", "md", "css", "html"].contains(&e))
        {
            out.push(path);
        }
    }
}

#[test]
fn sources_and_docs_contain_no_double_encoded_text() {
    let mut files = Vec::new();
    for dir in ["core/src", "src-tauri/src", "src", "docs"] {
        collect(Path::new(dir), &mut files);
    }
    assert!(files.len() > 20, "nur {} Dateien gefunden", files.len());
    let markers = mojibake_markers();
    let mut hits = Vec::new();
    for file in files {
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        for (n, line) in text.lines().enumerate() {
            if markers.iter().any(|m| line.contains(m.as_str())) {
                hits.push(format!("{}:{}", file.display(), n + 1));
            }
        }
    }
    assert!(hits.is_empty(), "Zeichensalat in: {hits:#?}");
}

#[test]
fn path_errors_quote_the_path_with_german_quotes() {
    let missing = SourceError::NotFound(PathBuf::from("X:\\nix")).to_string();
    assert_eq!(missing, "Der Pfad „X:\\nix“ existiert nicht.");
    let unsupported = SourceError::Unsupported("X:\\leer".into()).to_string();
    assert!(
        unsupported.ends_with("gefunden in „X:\\leer“."),
        "{unsupported}"
    );
}

#[test]
fn bluray_messages_use_a_real_dash() {
    for reason in [
        BlurayProtectionReason::AacsUnavailable,
        BlurayProtectionReason::BusEncryption,
    ] {
        let text = bluray_protected_message(Some("abc"), &reason);
        assert!(text.contains(" – "), "{text}");
    }
}
