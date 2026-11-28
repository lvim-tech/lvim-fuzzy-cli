//! Search modes: named presets (source command, preview, scope, title, ...).
//!
//! Every mode — built in or defined in the config — starts as a subcommand
//! (`lvim-fuzzy git-log`), from `--mode NAME`, from `lvim-fuzzy mode` (a list
//! of all modes), or from the in-finder mode menu (F2), which switches in place
//! and keeps the query.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mode {
    pub name: String,
    pub description: String,
    pub title: String,
    /// The source command; None = the built-in directory walker.
    pub command: Option<String>,
    /// Re-run the command with the query (`{q}`) on every change (live grep).
    pub live: bool,
    /// Run the command once with the starting query as its pattern, then
    /// filter the results (grep-filter).
    pub pattern: bool,
    /// Preview command (shell, fzf placeholders).
    pub preview: Option<String>,
    /// `file[:line[:col]]` template for the Neovim / built-in file preview.
    pub target: Option<String>,
    pub scope: Option<String>,
    /// Programs the mode needs; a mode whose programs are missing is listed
    /// but not started.
    pub requires: Vec<String>,
    /// Extra options (fzf syntax), applied before the user's own.
    pub options: Vec<String>,
    /// What the `open` action does with an item of this mode (bound to enter by
    /// default, to any key in [keys]): `--bind` action syntax (`become(...)`,
    /// `execute(...)`, `accept`) or a plain command (= `become(command)`).
    /// None = a file in the editor, else print.
    pub open: Option<String>,
    pub builtin: bool,
}

/// Names that are not modes (subcommands of their own).
pub const RESERVED: &[&str] = &["mode", "modes", "config", "doctor", "help", "version"];

/// An `open` value as a --bind action: a plain shell command becomes
/// `become(command)`.
pub fn open_action(e: &str) -> String {
    let e = e.trim();
    let is_action = crate::keys::parse_binds(&format!("x:{e}")).is_ok_and(|b| {
        b.iter().all(|(_, acts)| {
            acts.iter().all(|a| {
                crate::keys::ACTIONS
                    .iter()
                    .any(|n| n.trim_end_matches('(') == a.name)
            })
        })
    });
    if is_action {
        e.to_string()
    } else {
        format!("become({e})")
    }
}

/// The modes the plugin `lvim-fuzzy-plugin-modes` serves (asked once, at the first use), and why there are none when it does not answer.
static BUILTIN: std::sync::OnceLock<(Vec<Mode>, Option<String>)> = std::sync::OnceLock::new();

/// A mode from the plugin's JSON.
fn mode_of(v: &serde_json::Value) -> Option<Mode> {
    let text = |k: &str| v.get(k).and_then(|x| x.as_str()).map(str::to_string);
    let list = |k: &str| -> Vec<String> { v.get(k).and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default() };
    let name = text("name")?;
    Some(Mode {
        title: text("title").unwrap_or_else(|| name.clone()),
        description: text("description").unwrap_or_default(),
        command: text("command"),
        live: v.get("live").and_then(|x| x.as_bool()).unwrap_or(false),
        pattern: v.get("pattern").and_then(|x| x.as_bool()).unwrap_or(false),
        preview: text("preview"),
        target: text("target"),
        scope: text("scope"),
        requires: list("requires"),
        options: list("options"),
        open: text("open"),
        builtin: true,
        name,
    })
}

/// In the tests: the plugin's own `plugin.toml` beside this repository stands in for the installed plugin (None: it is not there).
#[cfg(test)]
pub(crate) fn sibling_modes() -> Option<Vec<Mode>> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../lvim-fuzzy-plugin-modes/plugin.toml");
    let t: toml::Table = toml::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
    let cfg = serde_json::to_value(t.get("config")?.clone()).ok()?;
    let mut list = Vec::new();
    for n in cfg["order"].as_array()? {
        let name = n.as_str()?;
        let mut m = cfg["modes"][name].clone();
        m["name"] = name.into();
        list.push(mode_of(&m)?);
    }
    Some(list)
}

#[cfg(test)]
fn load_builtin() -> (Vec<Mode>, Option<String>) {
    (sibling_modes().unwrap_or_default(), None)
}

/// The cache of the modes plugin's answer: `$XDG_CACHE_HOME/lvim-fuzzy/modes.json` (`~/.cache/…`). The answer depends on the modes plugin's
/// `plugin.toml`, the shared override file and this program's version, and the key is their sizes and modification times (and those of the
/// plugin directories, so an installed or removed plugin counts): a match means the plugin is not started at all. `LVIM_FUZZY_NO_CACHE=1`
/// turns it off.
#[cfg_attr(test, allow(dead_code))]
fn cache_file() -> Option<std::path::PathBuf> {
    if std::env::var_os("LVIM_FUZZY_NO_CACHE").is_some_and(|v| !v.is_empty() && v != "0") {
        return None;
    }
    let base = std::env::var_os("XDG_CACHE_HOME")
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".cache")))?;
    Some(base.join("lvim-fuzzy").join("modes.json"))
}

/// The key of the cache: what the plugin's answer is made from.
pub(crate) fn cache_key(roots: &[std::path::PathBuf]) -> String {
    let stat = |p: &std::path::Path| match std::fs::metadata(p) {
        Ok(m) => format!("{}:{}", m.len(), m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos())),
        Err(_) => "-".to_string(),
    };
    let mut key = format!("v{}", env!("CARGO_PKG_VERSION"));
    for r in roots {
        key.push_str(&format!("|{}={}", r.display(), stat(r)));
        // every plugin of the root: a manifest changed, or a plugin that serves modes appeared
        let mut names: Vec<_> = std::fs::read_dir(r).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
        names.sort();
        for p in names {
            if p.is_dir() {
                key.push_str(&format!(";{}", stat(&p.join("plugin.toml"))));
            } else if p.extension().is_some_and(|e| e == "toml") {
                key.push_str(&format!(";{}={}", p.display(), stat(&p)));
            }
        }
    }
    key
}

#[cfg_attr(test, allow(dead_code))]
fn read_cache(key: &str) -> Option<Vec<Mode>> {
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(cache_file()?).ok()?).ok()?;
    if v.get("key")?.as_str()? != key {
        return None;
    }
    Some(v.get("modes")?.as_array()?.iter().filter_map(mode_of).collect())
}

/// For `doctor`: the cache file and whether its key is the current one (None: the cache is off).
pub(crate) fn cache_status() -> Option<(std::path::PathBuf, bool)> {
    let path = cache_file()?;
    let key = cache_key(&crate::plugin_roots());
    let current = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).is_some_and(|v| v.get("key").and_then(|k| k.as_str()) == Some(key.as_str()));
    Some((path, current))
}

#[cfg_attr(test, allow(dead_code))]
fn write_cache(key: &str, list: &[serde_json::Value]) {
    let Some(p) = cache_file() else { return };
    let _ = p.parent().map(std::fs::create_dir_all);
    let tmp = p.with_extension(format!("tmp{}", std::process::id()));
    if std::fs::write(&tmp, serde_json::json!({"key": key, "modes": list}).to_string()).is_ok() {
        let _ = std::fs::rename(&tmp, &p);
    }
}

#[cfg(not(test))]
fn load_builtin() -> (Vec<Mode>, Option<String>) {
    let roots = crate::plugin_roots();
    let key = cache_key(&roots);
    if let Some(list) = read_cache(&key).filter(|l| !l.is_empty()) {
        return (list, None);
    }
    let (wake, _rx) = std::sync::mpsc::channel();
    let mut c = lvim_fuzzy_plugin::Modes::load(&roots, "lvim-fuzzy-cli", &toml::Table::new(), wake);
    let answer = c.ask(std::time::Duration::from_secs(5));
    c.stop();
    match answer {
        Ok(list) => {
            write_cache(&key, &list);
            (list.iter().filter_map(mode_of).collect(), None)
        }
        Err(e) => (Vec::new(), Some(e)),
    }
}

/// Every mode the plugin serves (the ones that are not the user's own), in its order. None when it is not installed.
pub fn builtin() -> Vec<Mode> {
    BUILTIN.get_or_init(load_builtin).0.clone()
}

/// Why `builtin()` is empty: the plugin is not there, or did not answer.
pub fn builtin_error() -> Option<String> {
    BUILTIN.get_or_init(load_builtin).1.clone()
}

/// Whether `prog` is on the PATH.
pub fn on_path(prog: &str) -> bool {
    if prog.contains('/') {
        return std::path::Path::new(prog).is_file();
    }
    std::env::var_os("PATH")
        .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(prog).is_file()))
}

impl Mode {
    /// The programs the mode needs that are missing.
    pub fn missing(&self) -> Vec<String> {
        self.requires
            .iter()
            .filter(|r| !on_path(r))
            .cloned()
            .collect()
    }

    /// The options that set the finder up for this mode (fzf syntax).
    /// `query` is the starting query (the grep pattern for `pattern` modes).
    pub fn args(&self, query: &str) -> Vec<String> {
        let mut a = vec![
            format!("--title={}", self.title),
            format!("--mode-name={}", self.name),
        ];
        if let Some(cmd) = &self.command {
            if self.live {
                a.push("--disabled".into());
                a.push(format!("--bind=start:reload:{cmd}"));
                a.push(format!("--bind=change:reload:{cmd}"));
                if !query.is_empty() {
                    a.push(format!("--query={query}"));
                }
            } else if self.pattern {
                // run once with the starting query, then filter from an empty query
                let q = crate::placeholder::quote(query);
                a.push(format!("--command={}", cmd.replace("{q}", &q)));
                // what found the lines: marked in them, as the filter narrows
                if !query.is_empty() {
                    a.push(format!("--grep-pattern={query}"));
                }
            } else {
                a.push(format!("--command={cmd}"));
                if !query.is_empty() {
                    a.push(format!("--query={query}"));
                }
            }
        } else if !query.is_empty() {
            a.push(format!("--query={query}"));
        }
        if let Some(p) = &self.preview {
            a.push(format!("--preview={p}"));
        }
        if let Some(t) = &self.target {
            a.push(format!("--target={t}"));
        }
        if let Some(sc) = &self.scope {
            a.push(format!("--scope={sc}"));
        }
        if let Some(e) = &self.open {
            a.push(format!("--open={}", open_action(e)));
        }
        a.extend(self.options.iter().cloned());
        a
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plugin_modes() -> Option<Vec<Mode>> {
        super::sibling_modes()
    }

    #[test]
    fn open_values() {
        assert_eq!(open_action("execute(less {})"), "execute(less {})");
        assert_eq!(open_action("accept"), "accept");
        assert_eq!(
            open_action("zellij attach {1}"),
            "become(zellij attach {1})"
        );
        let z = Mode { name: "z".into(), title: "Z".into(), open: Some("zellij attach {1}".into()), ..Mode::default() };
        assert!(
            z.args("").iter().any(|a| a.starts_with("--open=become(")),
            "{:?}",
            z.args("")
        );
    }

    #[test]
    fn a_mode_comes_from_the_plugin_json() {
        let m = mode_of(&serde_json::json!({"name": "x", "title": "X", "command": "echo", "live": true, "requires": ["rg"], "options": ["--ansi"]})).unwrap();
        assert!(m.builtin && m.live && !m.pattern);
        assert_eq!((m.command.as_deref(), m.requires, m.options), (Some("echo"), vec!["rg".to_string()], vec!["--ansi".to_string()]));
        assert!(mode_of(&serde_json::json!({"title": "no name"})).is_none());
    }

    #[test]
    fn the_plugins_modes_are_unique_and_parse() {
        let Some(all) = plugin_modes() else { return };
        let mut names: Vec<&str> = all.iter().map(|m| m.name.as_str()).collect();
        names.sort();
        let n = names.len();
        names.dedup();
        assert_eq!(n, names.len(), "duplicate mode names");
        assert!(n >= 30, "only {n} modes");
        for md in &all {
            assert!(!RESERVED.contains(&md.name.as_str()));
            let args = md.args("x");
            crate::options::Options::parse(&args)
                .unwrap_or_else(|e| panic!("mode {}: {e}", md.name));
        }
    }

    #[test]
    fn pattern_modes_bake_the_query_into_the_command() {
        let Some(all) = plugin_modes() else { return };
        let g = all.into_iter().find(|m| m.name == "grep-filter").unwrap();
        let a = g.args("health");
        assert!(
            a.iter()
                .any(|x| x.starts_with("--command=") && x.contains("'health'"))
        );
        assert!(!a.iter().any(|x| x.starts_with("--query=")));
    }
}

#[cfg(test)]
mod cache_tests {
    use super::*;

    /// The key follows the files the answer is made of: a changed manifest or an added plugin gives another key.
    #[test]
    fn the_cache_key_follows_the_plugin_files() {
        let d = lvim_fuzzy_plugin::testutil::TempDir::new("lfz-modes-key", "t");
        let p = d.join("lvim-fuzzy-plugin-modes");
        std::fs::create_dir_all(&p).unwrap();
        std::fs::write(p.join("plugin.toml"), "modes = true\n").unwrap();
        let roots = vec![d.clone()];
        let k1 = cache_key(&roots);
        assert_eq!(k1, cache_key(&roots), "the same files, the same key");
        std::fs::write(p.join("plugin.toml"), "modes = true\n# more\n").unwrap();
        let k2 = cache_key(&roots);
        assert_ne!(k1, k2, "a changed manifest");
        std::fs::write(d.join("lvim-fuzzy-plugin-modes.toml"), "[modes.x]\n").unwrap();
        assert_ne!(k2, cache_key(&roots), "an override file appeared");
        let _ = std::fs::remove_dir_all(&d);
    }
}
