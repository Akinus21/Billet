//! Store: the Tongs CLI front-end.
//!
//! Billet never edits profile files or `tongs.toml` directly. Every
//! read and write goes through the `tongs` verbs (the proven pattern:
//! Noctalia panels shell to tongs; the daemon notices the file
//! changes on its 200 ms tick and re-resolves). This module owns the
//! verb argument construction and the TSV / key=value parsers, all of
//! it pure and unit-tested; `run` is the only function that spawns a
//! process.

use std::process::Command;

/// Internal daemon mechanisms (niello-osk / niello-panel /
/// niello-capture): never user-facing, never offered for editing.
pub const INTERNAL_PROFILES: [&str; 3] = ["niello-osk", "niello-panel", "niello-capture"];

pub fn is_internal_name(name: &str) -> bool {
    INTERNAL_PROFILES.contains(&name)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    /// game | tuned | generic (as printed by tongs)
    pub class: String,
    pub label: String,
    /// shipped | user | modified
    pub origin: String,
    pub internal: bool,
}

impl Profile {
    pub fn class_badge(&self) -> &'static str {
        match self.class.as_str() {
            "game" => "Game",
            "tuned" => "Tuned",
            _ => "Generic",
        }
    }
    pub fn is_modified(&self) -> bool {
        self.origin == "modified"
    }
    /// "Yours" group: user-created profiles and user copies that
    /// shadow a shipped profile. Everything else is "Shipped".
    pub fn is_yours(&self) -> bool {
        self.origin == "user" || self.origin == "modified"
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Association {
    pub app_id: String,
    pub profile: String,
    /// yours | shipped
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindRow {
    pub control: String,
    pub display: String,
    pub group: String,
    pub reserved: bool,
    /// The binding spec string ("none" / "" when unbound as printed).
    pub spec: String,
    pub label: String,
    /// button | trigger | axisdir | axis
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Action {
    pub spec: String,
    pub label: String,
    pub category: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Resolution {
    pub app_id: String,
    pub profile: Option<String>,
    pub class: Option<String>,
    pub why: Option<String>,
    pub label: Option<String>,
    pub transparent: bool,
}

// ── Parsers ─────────────────────────────────────────────────────

/// `tongs profiles list`: name TAB class TAB label TAB origin TAB internal
pub fn parse_profiles(tsv: &str) -> Vec<Profile> {
    tsv.lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| {
            let mut f = l.split('\t');
            Some(Profile {
                name: f.next()?.to_string(),
                class: f.next().unwrap_or("generic").to_string(),
                label: f.next().unwrap_or("").to_string(),
                origin: f.next().unwrap_or("shipped").to_string(),
                internal: f.next().map(|v| v.trim() == "1").unwrap_or(false),
            })
        })
        .collect()
}

/// The user-facing profile list: internal daemon mechanisms are
/// filtered OUT (the switcher does the same).
pub fn user_profiles(tsv: &str) -> Vec<Profile> {
    parse_profiles(tsv)
        .into_iter()
        .filter(|p| !p.internal && !is_internal_name(&p.name))
        .collect()
}

/// `tongs profiles associations`: app_id TAB profile TAB source
pub fn parse_associations(tsv: &str) -> Vec<Association> {
    tsv.lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| {
            let mut f = l.split('\t');
            Some(Association {
                app_id: f.next()?.to_string(),
                profile: f.next()?.to_string(),
                source: f.next().unwrap_or("yours").to_string(),
            })
        })
        .collect()
}

/// `tongs binds list [--profile <name>]`: control TAB display TAB
/// group TAB reserved TAB spec TAB label TAB kind
pub fn parse_binds(tsv: &str) -> Vec<BindRow> {
    tsv.lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| {
            let mut f = l.split('\t');
            Some(BindRow {
                control: f.next()?.to_string(),
                display: f.next().unwrap_or("").to_string(),
                group: f.next().unwrap_or("").to_string(),
                reserved: f.next().map(|v| v.trim() == "1").unwrap_or(false),
                spec: f.next().unwrap_or("").to_string(),
                label: f.next().unwrap_or("").to_string(),
                kind: f.next().unwrap_or("").to_string(),
            })
        })
        .collect()
}

/// `tongs binds actions`: spec TAB label TAB category
pub fn parse_actions(tsv: &str) -> Vec<Action> {
    tsv.lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| {
            let mut f = l.split('\t');
            Some(Action {
                spec: f.next()?.to_string(),
                label: f.next().unwrap_or("").to_string(),
                category: f.next().unwrap_or("").to_string(),
            })
        })
        .collect()
}

/// `tongs profiles resolve <app_id>`: key=value lines, or
/// `transparent=1` for shell surfaces that never re-resolve.
pub fn parse_resolve(out: &str) -> Resolution {
    let mut r = Resolution::default();
    for line in out.lines() {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        match k.trim() {
            "app_id" => r.app_id = v.trim().to_string(),
            "profile" => r.profile = Some(v.trim().to_string()),
            "class" => r.class = Some(v.trim().to_string()),
            "why" => r.why = Some(v.trim().to_string()),
            "label" => r.label = Some(v.trim().to_string()),
            "transparent" => r.transparent = v.trim() == "1",
            _ => {}
        }
    }
    r
}

// ── Verb argument construction ──────────────────────────────────

pub fn args_profiles_list() -> Vec<String> {
    vec!["profiles".into(), "list".into()]
}
#[allow(dead_code)] // part of the verb surface; used by diagnostics
pub fn args_profiles_show(name: &str) -> Vec<String> {
    vec!["profiles".into(), "show".into(), name.into()]
}
pub fn args_profiles_copy(src: &str, dst: &str) -> Vec<String> {
    vec!["profiles".into(), "copy".into(), src.into(), dst.into()]
}
pub fn args_profiles_create(name: &str) -> Vec<String> {
    vec!["profiles".into(), "create".into(), name.into()]
}
pub fn args_profiles_delete(name: &str, force: bool) -> Vec<String> {
    let mut a = vec!["profiles".into(), "delete".into(), name.into()];
    if force {
        a.push("--force".into());
    }
    a
}
pub fn args_profiles_rename(old: &str, new: &str) -> Vec<String> {
    vec!["profiles".into(), "rename".into(), old.into(), new.into()]
}
pub fn args_associations() -> Vec<String> {
    vec!["profiles".into(), "associations".into()]
}
pub fn args_associate(app_id: &str, profile: &str) -> Vec<String> {
    vec![
        "profiles".into(),
        "associate".into(),
        app_id.into(),
        profile.into(),
    ]
}
pub fn args_unassociate(app_id: &str) -> Vec<String> {
    vec!["profiles".into(), "unassociate".into(), app_id.into()]
}
pub fn args_resolve(app_id: &str) -> Vec<String> {
    vec!["profiles".into(), "resolve".into(), app_id.into()]
}
#[allow(dead_code)] // part of the verb surface; Billet itself is not the switcher
pub fn args_switch_now(profile: Option<&str>) -> Vec<String> {
    let mut a = vec!["profiles".into(), "switch-now".into()];
    if let Some(p) = profile {
        a.push(p.into());
    }
    a
}
pub fn args_create_for_app(app_id: &str, name: Option<&str>) -> Vec<String> {
    let mut a = vec!["profiles".into(), "create-for-app".into(), app_id.into()];
    if let Some(n) = name {
        a.push("--name".into());
        a.push(n.into());
    }
    a
}
pub fn args_binds_list(profile: Option<&str>) -> Vec<String> {
    let mut a = vec!["binds".into(), "list".into()];
    if let Some(p) = profile {
        a.push("--profile".into());
        a.push(p.into());
    }
    a
}
pub fn args_binds_set(control: &str, spec: &str, profile: Option<&str>) -> Vec<String> {
    let mut a = vec![
        "binds".into(),
        "set".into(),
        control.into(),
        spec.into(),
    ];
    if let Some(p) = profile {
        a.push("--profile".into());
        a.push(p.into());
    }
    a
}
pub fn args_binds_actions() -> Vec<String> {
    vec!["binds".into(), "actions".into()]
}
pub fn args_binds_capture() -> Vec<String> {
    vec!["binds".into(), "capture".into()]
}

// ── Running the CLI ─────────────────────────────────────────────

/// The tongs binary: `BILLET_TONGS` overrides for testing.
pub fn tongs_bin() -> String {
    std::env::var("BILLET_TONGS").unwrap_or_else(|_| "tongs".to_string())
}

pub fn run(args: &[String]) -> Result<String, String> {
    let out = Command::new(tongs_bin())
        .args(args)
        .output()
        .map_err(|e| format!("cannot run {}: {e}", tongs_bin()))?;
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    if out.status.success() {
        Ok(stdout)
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let msg = if !stderr.is_empty() {
            stderr
        } else {
            stdout.trim().to_string()
        };
        Err(if msg.is_empty() {
            format!("tongs {} failed", args.join(" "))
        } else {
            msg
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROFILES: &str = "niello-shell\tgeneric\tGeneric Desktop\tmodified\t0\n\
        niello-game\tgame\tPassthrough\tshipped\t0\n\
        niello-keys\ttuned\tIron\tshipped\t0\n\
        spotify\ttuned\tSpotify\tuser\t0\n\
        niello-osk\ttuned\tOSK\tshipped\t1\n\
        niello-panel\ttuned\tPanel\tshipped\t1\n";

    #[test]
    fn profiles_parse_and_internal_filter() {
        let all = parse_profiles(PROFILES);
        assert_eq!(all.len(), 6);
        assert_eq!(all[0].name, "niello-shell");
        assert_eq!(all[0].class_badge(), "Generic");
        assert!(all[0].is_modified());
        assert!(all[0].is_yours());
        assert_eq!(all[1].class_badge(), "Game");
        assert!(!all[1].is_yours());
        let user = user_profiles(PROFILES);
        assert_eq!(user.len(), 4);
        assert!(user.iter().all(|p| !p.internal));
        assert!(user.iter().all(|p| !is_internal_name(&p.name)));
    }

    #[test]
    fn profiles_parse_tolerates_short_rows() {
        let v = parse_profiles("lonely\n");
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].class, "generic");
        assert_eq!(parse_profiles("").len(), 0);
        assert_eq!(parse_profiles("\n\n").len(), 0);
    }

    #[test]
    fn associations_parse() {
        let v = parse_associations(
            "org.blueak.iron\tniello-keys\tshipped\ncom.spotify.Client\tspotify\tyours\n",
        );
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].app_id, "org.blueak.iron");
        assert_eq!(v[0].source, "shipped");
        assert_eq!(v[1].profile, "spotify");
        assert_eq!(v[1].source, "yours");
    }

    #[test]
    fn binds_parse() {
        let v = parse_binds(
            "south\tA\tFace\t0\tkeyboard:KeyEnter\tEnter\tbutton\n\
             guide\tGuide\tSystem\t1\tdbus:ui_guide\tGuide\tbutton\n\
             right_stick\tRight Stick\tSticks\t0\t\t\taxis\n",
        );
        assert_eq!(v.len(), 3);
        assert_eq!(v[0].control, "south");
        assert_eq!(v[0].spec, "keyboard:KeyEnter");
        assert!(!v[0].reserved);
        assert!(v[1].reserved);
        assert_eq!(v[2].kind, "axis");
        assert_eq!(v[2].spec, "");
    }

    #[test]
    fn actions_parse_and_categories() {
        let v = parse_actions(
            "keyboard:KeyEnter\tEnter\tKeyboard\nniri:FocusColumnLeft\tFocus column left\tNiri\n",
        );
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].category, "Keyboard");
        assert_eq!(v[1].spec, "niri:FocusColumnLeft");
    }

    #[test]
    fn resolve_parse() {
        let r = parse_resolve(
            "app_id=com.spotify.Client\nprofile=niello-shell\nclass=generic\nwhy=fallback\nlabel=Generic Desktop\n",
        );
        assert_eq!(r.profile.as_deref(), Some("niello-shell"));
        assert_eq!(r.why.as_deref(), Some("fallback"));
        assert!(!r.transparent);
        let t = parse_resolve("app_id=xdg-desktop-portal-gtk\ntransparent=1\n");
        assert!(t.transparent);
        assert_eq!(t.profile, None);
    }

    #[test]
    fn verb_args() {
        assert_eq!(args_profiles_list(), ["profiles", "list"]);
        assert_eq!(
            args_profiles_delete("mine", false),
            ["profiles", "delete", "mine"]
        );
        assert_eq!(
            args_profiles_delete("mine", true),
            ["profiles", "delete", "mine", "--force"]
        );
        assert_eq!(
            args_profiles_copy("a", "b"),
            ["profiles", "copy", "a", "b"]
        );
        assert_eq!(
            args_profiles_rename("a", "b"),
            ["profiles", "rename", "a", "b"]
        );
        assert_eq!(
            args_associate("com.spotify.Client", "spotify"),
            ["profiles", "associate", "com.spotify.Client", "spotify"]
        );
        assert_eq!(
            args_unassociate("com.spotify.Client"),
            ["profiles", "unassociate", "com.spotify.Client"]
        );
        assert_eq!(
            args_binds_set("south", "keyboard:KeyEnter", Some("spotify")),
            ["binds", "set", "south", "keyboard:KeyEnter", "--profile", "spotify"]
        );
        assert_eq!(
            args_binds_set("south", "none", None),
            ["binds", "set", "south", "none"]
        );
        assert_eq!(
            args_binds_list(Some("niello-keys")),
            ["binds", "list", "--profile", "niello-keys"]
        );
        assert_eq!(args_switch_now(None), ["profiles", "switch-now"]);
        assert_eq!(
            args_switch_now(Some("spotify")),
            ["profiles", "switch-now", "spotify"]
        );
        assert_eq!(
            args_create_for_app("com.spotify.Client", Some("Spotify")),
            ["profiles", "create-for-app", "com.spotify.Client", "--name", "Spotify"]
        );
        assert_eq!(args_binds_actions(), ["binds", "actions"]);
        assert_eq!(args_binds_capture(), ["binds", "capture"]);
    }

    #[test]
    fn chord_spec_is_one_argument() {
        // Chords are '+'-joined inside ONE spec argument; the verb
        // builder must never split them.
        let a = args_binds_set(
            "left_bumper",
            "keyboard:KeyLeftCtrl+keyboard:KeyLeft",
            Some("spotify"),
        );
        assert_eq!(a[3], "keyboard:KeyLeftCtrl+keyboard:KeyLeft");
    }
}
