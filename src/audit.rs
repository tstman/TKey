//! Source-level anti-cheat / hardware-safety audit (test only).
//!
//! TahaKey is a *pure hardware* tool. These tests walk every `.rs` file under
//! `src/`, strip comments and string literals, and fail the build if code ever
//! starts calling global input hooks, input injection, remote-process APIs, or
//! the firmware `SET_RESET` command. They cannot be bypassed by documentation
//! strings, so the check keeps working as the code base grows.

#![cfg(test)]

use std::fs;
use std::path::{Path, PathBuf};

/// Tokens are assembled at runtime so this file never matches itself.
fn forbidden_tokens() -> Vec<String> {
    [
        ("SetWindows", "HookEx"),
        ("Send", "Input"),
        ("CreateRemote", "Thread"),
        ("WriteProcess", "Memory"),
        ("ReadProcess", "Memory"),
        ("VirtualAlloc", "Ex"),
        ("SetWinEvent", "Hook"),
        ("keybd", "_event"),
        ("mouse", "_event"),
        ("ViGEm", "Bus"),
        ("ViGEm", "Client"),
        ("vigem", "_alloc"),
        ("vigem", "_connect"),
    ]
    .iter()
    .map(|(a, b)| format!("{a}{b}"))
    .collect()
}

/// Removes `//` and `/* */` comments plus normal / raw string literals so only
/// executable code remains.
fn strip_comments_and_strings(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if c == '/' && next == Some('/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c == '/' && next == Some('*') {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            i += 2;
            continue;
        }
        // Raw string: r"..." / r#"..."#
        if c == 'r' && (next == Some('"') || next == Some('#')) {
            let mut j = i + 1;
            let mut hashes = 0;
            while j < chars.len() && chars[j] == '#' {
                hashes += 1;
                j += 1;
            }
            if j < chars.len() && chars[j] == '"' {
                j += 1;
                'raw: while j < chars.len() {
                    if chars[j] == '"' {
                        let mut k = 0;
                        while k < hashes && j + 1 + k < chars.len() && chars[j + 1 + k] == '#' {
                            k += 1;
                        }
                        if k == hashes {
                            j += 1 + hashes;
                            break 'raw;
                        }
                    }
                    j += 1;
                }
                i = j;
                out.push(' ');
                continue;
            }
        }
        if c == '"' {
            i += 1;
            while i < chars.len() && chars[i] != '"' {
                if chars[i] == '\\' {
                    i += 1;
                }
                i += 1;
            }
            i += 1;
            out.push(' ');
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rs_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn source_files() -> Vec<PathBuf> {
    let mut files = Vec::new();
    collect_rs_files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
    files
}

#[test]
fn source_has_no_hooks_injection_or_remote_process_apis() {
    let forbidden = forbidden_tokens();
    let mut violations = Vec::new();
    for file in source_files() {
        if file.file_name().is_some_and(|n| n == "audit.rs") {
            continue;
        }
        let Ok(text) = fs::read_to_string(&file) else {
            continue;
        };
        let code = strip_comments_and_strings(&text);
        for token in &forbidden {
            if code.contains(token.as_str()) {
                violations.push(format!("{}: uses {token}", file.display()));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "pure-hardware policy violated:\n{}",
        violations.join("\n")
    );
}

#[test]
fn set_reset_is_defined_but_never_sent() {
    let needle = format!("{}{}", "SET_", "RESET");
    let mut uses = Vec::new();
    for file in source_files() {
        if file.file_name().is_some_and(|n| n == "audit.rs") {
            continue;
        }
        let Ok(text) = fs::read_to_string(&file) else {
            continue;
        };
        for (n, line) in strip_comments_and_strings(&text).lines().enumerate() {
            if line.contains(&needle) && !line.trim_start().starts_with("pub const") {
                uses.push(format!("{}:{}: {}", file.display(), n + 1, line.trim()));
            }
        }
    }
    assert!(
        uses.is_empty(),
        "firmware reset command must never be referenced:\n{}",
        uses.join("\n")
    );
}

#[test]
fn stripper_ignores_comments_and_strings_but_keeps_code() {
    let hook = format!("{}{}", "SetWindows", "HookExW");
    let src = format!(
        "// {hook}\nlet a = \"{hook}\";\nlet b = r#\"{hook}\"#;\n/* {hook} */\nlet c = {hook}(1);"
    );
    let code = strip_comments_and_strings(&src);
    assert_eq!(code.matches(&hook).count(), 1, "only real code must remain: {code}");
}
