//! App discovery for the associations picker: running apps (niri),
//! installed apps (.desktop files), and the deep-link CLI args.
//!
//! The binding key is always the app_id. For Flatpak entries the
//! desktop-file basename IS the app_id; for native entries the
//! basename is the desktop-entry id niri reports.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownApp {
    pub app_id: String,
    pub name: String,
}

/// Deep-link arguments: `billet --app <app_id> --profile <name>`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CliArgs {
    pub app: Option<String>,
    pub profile: Option<String>,
}

pub fn parse_cli_args(argv: &[String]) -> CliArgs {
    let mut out = CliArgs::default();
    let mut i = 0;
    while i < argv.len() {
        match argv[i].as_str() {
            "--app" => {
                if let Some(v) = argv.get(i + 1) {
                    out.app = Some(v.clone());
                    i += 1;
                }
            }
            "--profile" => {
                if let Some(v) = argv.get(i + 1) {
                    out.profile = Some(v.clone());
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    out
}

/// Extract app_ids from `niri msg --json windows` output, deduped
/// and sorted. Hand-rolled on purpose: the only field Billet needs
/// is `app_id`, and a full JSON dependency is not justified by it.
/// Degrades to an empty list on any shape it does not recognise.
pub fn parse_niri_windows_app_ids(json: &str) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    let needle = "\"app_id\"";
    let mut rest = json;
    while let Some(pos) = rest.find(needle) {
        let after = &rest[pos + needle.len()..];
        let Some(colon) = after.find(':') else { break };
        let after = after[colon + 1..].trim_start();
        if let Some(stripped) = after.strip_prefix('"') {
            // Collect the string literal, honouring backslash escapes
            // only enough to find the real closing quote.
            let mut id = String::new();
            let mut chars = stripped.chars();
            let mut consumed = 0usize;
            for c in chars.by_ref() {
                consumed += c.len_utf8();
                if c == '"' {
                    break;
                }
                id.push(c);
            }
            if !id.is_empty() && !ids.contains(&id) {
                ids.push(id);
            }
            rest = &stripped[consumed.min(stripped.len())..];
        } else {
            // null app_id: skip this occurrence.
            rest = after;
        }
    }
    ids.sort();
    ids
}

/// Running apps via niri IPC. Empty when niri is absent (Billet
/// degrades gracefully off-session).
pub fn running_apps() -> Vec<KnownApp> {
    let out = std::process::Command::new("niri")
        .args(["msg", "--json", "windows"])
        .output();
    let Ok(out) = out else { return Vec::new() };
    if !out.status.success() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let installed = installed_apps();
    parse_niri_windows_app_ids(&text)
        .into_iter()
        .map(|id| KnownApp {
            name: installed
                .iter()
                .find(|a| a.app_id == id)
                .map(|a| a.name.clone())
                .unwrap_or_else(|| id.clone()),
            app_id: id,
        })
        .collect()
}

/// Parse one .desktop file's contents: (app_id from the file name,
/// display name). Returns None for hidden / non-application entries.
pub fn parse_desktop_entry(path: &Path, contents: &str) -> Option<KnownApp> {
    let app_id = path.file_name()?.to_string_lossy().into_owned();
    let app_id = app_id.strip_suffix(".desktop")?.to_string();
    let mut name: Option<String> = None;
    let mut in_entry = false;
    for line in contents.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        if line == "Hidden=true" || line == "NoDisplay=true" {
            return None;
        }
        if let Some(v) = line.strip_prefix("Type=") {
            if v != "Application" {
                return None;
            }
        }
        if name.is_none() {
            if let Some(v) = line.strip_prefix("Name=") {
                name = Some(v.to_string());
            }
        }
    }
    Some(KnownApp {
        name: name.unwrap_or(app_id.clone()),
        app_id,
    })
}

pub fn desktop_dirs() -> Vec<PathBuf> {
    let home = std::env::var("HOME").unwrap_or_default();
    vec![
        PathBuf::from("/usr/share/applications"),
        PathBuf::from(format!("{home}/.local/share/applications")),
        PathBuf::from("/var/lib/flatpak/exports/share/applications"),
        PathBuf::from(format!("{home}/.local/share/flatpak/exports/share/applications")),
    ]
}

/// Installed apps from every desktop-file directory, deduped by
/// app_id (first directory wins), sorted by display name.
pub fn installed_apps() -> Vec<KnownApp> {
    let mut by_id: BTreeMap<String, KnownApp> = BTreeMap::new();
    for dir in desktop_dirs() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            if let Some(app) = parse_desktop_entry(&path, &text) {
                by_id.entry(app.app_id.clone()).or_insert(app);
            }
        }
    }
    let mut v: Vec<KnownApp> = by_id.into_values().collect();
    v.sort_by_key(|a| a.name.to_lowercase());
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_args_deep_link() {
        let a = parse_cli_args(&[
            "--app".into(),
            "com.spotify.Client".into(),
            "--profile".into(),
            "spotify".into(),
        ]);
        assert_eq!(a.app.as_deref(), Some("com.spotify.Client"));
        assert_eq!(a.profile.as_deref(), Some("spotify"));
        let plain = parse_cli_args(&[]);
        assert_eq!(plain, CliArgs::default());
        // A trailing flag with no value is ignored, not a panic.
        let dangling = parse_cli_args(&["--app".into()]);
        assert_eq!(dangling.app, None);
    }

    #[test]
    fn niri_windows_ids_deduped() {
        let json = r#"[{"id":1,"app_id":"org.blueak.iron","title":"x"},{"id":2,"app_id":"org.blueak.iron","title":"y"},{"id":3,"app_id":null,"title":"z"},{"id":4,"app_id":"com.spotify.Client","title":"s"}]"#;
        assert_eq!(
            parse_niri_windows_app_ids(json),
            ["com.spotify.Client", "org.blueak.iron"]
        );
        assert_eq!(parse_niri_windows_app_ids("not json").len(), 0);
        assert_eq!(parse_niri_windows_app_ids("").len(), 0);
    }

    #[test]
    fn desktop_entry_parsing() {
        let p = Path::new("/var/lib/flatpak/exports/share/applications/com.spotify.Client.desktop");
        let text = "[Desktop Entry]\nType=Application\nName=Spotify\nExec=flatpak run com.spotify.Client\n";
        let app = parse_desktop_entry(p, text).unwrap();
        assert_eq!(app.app_id, "com.spotify.Client");
        assert_eq!(app.name, "Spotify");
        // Localised Name= lines after the first must not win.
        let text2 = "[Desktop Entry]\nType=Application\nName=Iron\nName[de]=Iron\n";
        let app2 = parse_desktop_entry(Path::new("/x/org.blueak.iron.desktop"), text2).unwrap();
        assert_eq!(app2.name, "Iron");
        // Hidden and non-application entries are excluded.
        assert!(parse_desktop_entry(p, "[Desktop Entry]\nType=Application\nHidden=true\nName=X\n").is_none());
        assert!(parse_desktop_entry(p, "[Desktop Entry]\nType=Link\nName=X\n").is_none());
        // Keys outside [Desktop Entry] do not count.
        assert_eq!(
            parse_desktop_entry(p, "[Other]\nName=Wrong\n[Desktop Entry]\nType=Application\n")
                .unwrap()
                .name,
            "com.spotify.Client"
        );
    }
}
