//! Local, explicitly approved Lua plugins and managed keymap configuration.

use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const BEGIN: &str = "# BEGIN RUSTVIM MANAGED PLUGINS";
const END: &str = "# END RUSTVIM MANAGED PLUGINS";
static TEMP_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub name: String,
    pub revision: String,
    pub entry: PathBuf,
    #[serde(default)]
    pub keymaps: Vec<String>,
}

pub fn valid_name(name: &str) -> bool {
    name.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-' || c == b'_')
        && name.len() <= 64
}

impl Manifest {
    fn validate(&self) -> Result<()> {
        ensure!(valid_name(&self.name), "Invalid plugin name");
        ensure!(
            !self.revision.trim().is_empty() && self.revision.len() <= 128,
            "Invalid revision"
        );
        ensure!(
            !self.entry.as_os_str().is_empty()
                && self
                    .entry
                    .components()
                    .all(|c| matches!(c, Component::Normal(_)))
                && self.entry.extension().is_some_and(|e| e == "lua"),
            "Entry must be a relative .lua path"
        );
        for key in &self.keymaps {
            ensure!(
                !key.contains(['"', '\\', '\n', '\r', '#']),
                "Invalid keymap"
            );
            crate::tui::config::parse_keys(key).map_err(anyhow::Error::msg)?;
        }
        Ok(())
    }
}

pub fn data_dir() -> Result<PathBuf> {
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let base =
        std::env::var_os("HOME").map(|p| PathBuf::from(p).join("Library/Application Support"));
    #[cfg(all(not(windows), not(target_os = "macos")))]
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")));
    Ok(base
        .context("Cannot locate the editor data directory")?
        .join("rustvim/plugins"))
}

#[derive(Clone)]
pub struct Prepared {
    pub source: PathBuf,
    pub manifest: Manifest,
    script: Vec<u8>,
    pub update: bool,
}

pub enum Pending {
    Install(Prepared),
    Remove(String),
}

pub struct Manager {
    root: PathBuf,
    keymaps: PathBuf,
}

impl Manager {
    pub fn new(root: PathBuf, keymaps: PathBuf) -> Self {
        Self { root, keymaps }
    }

    pub fn list(&self) -> Result<Vec<Manifest>> {
        let entries = match std::fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        };
        let mut manifests = Vec::new();
        for entry in entries {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if !valid_name(&name) || !entry.file_type()?.is_dir() {
                continue;
            }
            let manifest = read_manifest(&entry.path().join("plugin.json"))?;
            ensure!(manifest.name == name, "Plugin directory name mismatch");
            manifests.push(manifest);
        }
        manifests.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(manifests)
    }

    pub fn prepare(&self, source: &Path, revision: &str, update: bool) -> Result<Prepared> {
        let source = source
            .canonicalize()
            .context("Local plugin source not found")?;
        let manifest = read_manifest(&source.join("plugin.json"))?;
        ensure!(
            manifest.revision == revision,
            "Revision does not match plugin.json"
        );
        let entry = source.join(&manifest.entry).canonicalize()?;
        ensure!(
            entry.starts_with(&source) && entry.is_file(),
            "Entry escapes plugin source"
        );
        let script = std::fs::read(&entry)?;
        ensure!(script.len() <= 1024 * 1024, "Plugin entry exceeds 1 MiB");
        let installed = self.list()?.iter().any(|m| m.name == manifest.name);
        ensure!(
            installed == update,
            if update {
                "Plugin is not installed"
            } else {
                "Plugin already installed; use update"
            }
        );
        let prepared = Prepared {
            source,
            manifest,
            script,
            update,
        };
        let mut manifests = self.list()?;
        manifests.retain(|m| m.name != prepared.manifest.name);
        manifests.push(prepared.manifest.clone());
        self.keymap_text(&manifests)?;
        Ok(prepared)
    }

    fn keymap_text(&self, manifests: &[Manifest]) -> Result<String> {
        let original = match std::fs::read_to_string(&self.keymaps) {
            Ok(s) => s,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e.into()),
        };
        let base = strip_managed(&original)?;
        let mut maps = crate::tui::config::Keymaps::parse(&base).map_err(anyhow::Error::msg)?;
        let mut result = base.trim_end().to_owned();
        if !result.is_empty() {
            result.push('\n');
        }
        result.push_str(BEGIN);
        result.push_str("\n[keys.normal]\n");
        let mut sorted = manifests.to_vec();
        sorted.sort_by(|a, b| a.name.cmp(&b.name));
        for manifest in sorted {
            for key in manifest.keymaps {
                let keys = crate::tui::config::parse_keys(&key).map_err(anyhow::Error::msg)?;
                ensure!(!maps.normal.conflicts(&keys), "Keymap conflict: {key}");
                let action = format!("plugin:{}", manifest.name);
                maps.normal
                    .bind_sequence(keys, &action)
                    .map_err(anyhow::Error::msg)?;
                result.push_str(&format!("\"{key}\" = \"{action}\"\n"));
            }
        }
        result.push_str(END);
        result.push('\n');
        crate::tui::config::Keymaps::parse(&result).map_err(anyhow::Error::msg)?;
        Ok(result)
    }

    pub fn approve(&self, pending: Pending) -> Result<()> {
        match pending {
            Pending::Install(prepared) => {
                let fresh = self.prepare(
                    &prepared.source,
                    &prepared.manifest.revision,
                    prepared.update,
                )?;
                ensure!(
                    fresh.manifest == prepared.manifest && fresh.script == prepared.script,
                    "Plugin source changed since approval was requested"
                );
                let mut manifests = self.list()?;
                manifests.retain(|m| m.name != prepared.manifest.name);
                manifests.push(prepared.manifest.clone());
                let keymap = self.keymap_text(&manifests)?;
                std::fs::create_dir_all(&self.root)?;
                let target = self.root.join(&prepared.manifest.name);
                let stage = self.root.join(format!(".stage-{}", unique()));
                let backup = self.root.join(format!(".backup-{}", unique()));
                let result = (|| -> Result<()> {
                    std::fs::create_dir(&stage)?;
                    let entry = stage.join(&prepared.manifest.entry);
                    if let Some(parent) = entry.parent() {
                        std::fs::create_dir_all(parent)?;
                    }
                    std::fs::write(entry, &prepared.script)?;
                    std::fs::write(
                        stage.join("plugin.json"),
                        serde_json::to_vec_pretty(&prepared.manifest)?,
                    )?;
                    if prepared.update {
                        std::fs::rename(&target, &backup)?;
                    }
                    if let Err(error) = std::fs::rename(&stage, &target) {
                        if prepared.update {
                            let _ = std::fs::rename(&backup, &target);
                        }
                        return Err(error.into());
                    }
                    if let Err(error) = atomic_write(&self.keymaps, keymap.as_bytes()) {
                        let _ = std::fs::remove_dir_all(&target);
                        if prepared.update {
                            let _ = std::fs::rename(&backup, &target);
                        }
                        return Err(error);
                    }
                    if prepared.update {
                        let _ = std::fs::remove_dir_all(&backup);
                    }
                    Ok(())
                })();
                let _ = std::fs::remove_dir_all(stage);
                result
            }
            Pending::Remove(name) => {
                ensure!(valid_name(&name), "Invalid plugin name");
                let mut manifests = self.list()?;
                let before = manifests.len();
                manifests.retain(|m| m.name != name);
                ensure!(before != manifests.len(), "Plugin is not installed");
                let keymap = self.keymap_text(&manifests)?;
                let target = self.root.join(name);
                let backup = self.root.join(format!(".backup-{}", unique()));
                std::fs::rename(&target, &backup)?;
                if let Err(error) = atomic_write(&self.keymaps, keymap.as_bytes()) {
                    let _ = std::fs::rename(&backup, &target);
                    return Err(error);
                }
                std::fs::remove_dir_all(backup)?;
                Ok(())
            }
        }
    }

    pub fn entry(&self, name: &str) -> Result<PathBuf> {
        ensure!(valid_name(name), "Invalid plugin name");
        ensure!(
            std::fs::symlink_metadata(self.root.join(name))?
                .file_type()
                .is_dir(),
            "Plugin directory must not be a symlink"
        );
        let manifest = read_manifest(&self.root.join(name).join("plugin.json"))?;
        ensure!(manifest.name == name, "Plugin name mismatch");
        let root = self.root.join(name).canonicalize()?;
        let path = root.join(manifest.entry).canonicalize()?;
        ensure!(path.starts_with(&root), "Entry escapes plugin directory");
        Ok(path)
    }
}

fn read_manifest(path: &Path) -> Result<Manifest> {
    let bytes = std::fs::read(path).with_context(|| format!("Reading {}", path.display()))?;
    ensure!(bytes.len() <= 64 * 1024, "Plugin manifest exceeds 64 KiB");
    let manifest: Manifest = serde_json::from_slice(&bytes).context("Invalid plugin.json")?;
    manifest.validate()?;
    Ok(manifest)
}

fn strip_managed(text: &str) -> Result<String> {
    match (text.find(BEGIN), text.find(END)) {
        (None, None) => Ok(text.to_owned()),
        (Some(a), Some(b))
            if a < b
                && text[a + BEGIN.len()..b].find(BEGIN).is_none()
                && !text[b + END.len()..].contains(END) =>
        {
            Ok(format!("{}{}", &text[..a], &text[b + END.len()..]))
        }
        _ => bail!("Malformed managed plugin keymap block"),
    }
}

fn unique() -> String {
    format!(
        "{}-{}",
        std::process::id(),
        TEMP_ID.fetch_add(1, Ordering::Relaxed)
    )
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let temp = parent.join(format!(".rustvim-keys-{}", unique()));
    let result = (|| -> Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temp, path)?;
        Ok(())
    })();
    let _ = std::fs::remove_file(temp);
    result
}

const LUA_API: &str = r#"
local buffer = io.read("*a") or ""
local function emit(kind, value)
  local hex = tostring(value):gsub(".", function(c) return string.format("%02x", string.byte(c)) end)
  io.stdout:write(kind, " ", hex, "\n")
  io.stdout:flush()
end
ferrivi = {
  get_buffer = function() return buffer end,
  get_cursor = function() return tonumber(os.getenv("RUSTVIM_ROW")), tonumber(os.getenv("RUSTVIM_COL")) end,
  message = function(s) emit("M", s) end,
  insert = function(s) emit("I", s) end
}
print = ferrivi.message
dofile(os.getenv("RUSTVIM_PLUGIN_ENTRY"))
"#;

#[derive(Debug)]
pub enum Effect {
    Message(String),
    Insert(String),
}

pub fn run(
    entry: PathBuf,
    text: String,
    row: usize,
    col: usize,
) -> std::sync::mpsc::Receiver<Result<Vec<Effect>, String>> {
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let result = (|| -> Result<Vec<Effect>> {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            runtime.block_on(async {
                use std::process::Stdio;
                use tokio::io::AsyncWriteExt;
                let program = std::env::var_os("RUSTVIM_LUA").unwrap_or_else(|| "luajit".into());
                let mut child = tokio::process::Command::new(program)
                    .arg("-e")
                    .arg(LUA_API)
                    .env("RUSTVIM_PLUGIN_ENTRY", entry)
                    .env("RUSTVIM_ROW", row.to_string())
                    .env("RUSTVIM_COL", col.to_string())
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .kill_on_drop(true)
                    .spawn()
                    .context("Starting Lua runtime (set RUSTVIM_LUA to its executable)")?;
                let mut stdin = child.stdin.take().context("Missing plugin stdin")?;
                let result = tokio::time::timeout(std::time::Duration::from_secs(10), async move {
                    stdin.write_all(text.as_bytes()).await?;
                    drop(stdin);
                    child.wait_with_output().await
                })
                .await
                .context("Plugin timed out")??;
                ensure!(
                    result.status.success(),
                    "Lua plugin failed: {}",
                    String::from_utf8_lossy(&result.stderr)
                );
                ensure!(
                    result.stdout.len() <= 1024 * 1024,
                    "Plugin output exceeds 1 MiB"
                );
                let mut effects = Vec::new();
                for line in std::str::from_utf8(&result.stdout)?.lines() {
                    let Some((kind, hex)) = line.split_once(' ') else {
                        continue;
                    };
                    if !matches!(kind, "M" | "I") {
                        continue;
                    }
                    ensure!(
                        hex.len() % 2 == 0 && hex.is_ascii(),
                        "Invalid plugin output"
                    );
                    let bytes = (0..hex.len())
                        .step_by(2)
                        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16))
                        .collect::<Result<Vec<_>, _>>()?;
                    let value = String::from_utf8(bytes)?;
                    effects.push(if kind == "M" {
                        Effect::Message(value)
                    } else {
                        Effect::Insert(value)
                    });
                }
                Ok(effects)
            })
        })()
        .map_err(|e| format!("{e:#}"));
        let _ = send.send(result);
    });
    receive
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(path: &Path, revision: &str, keys: &[&str], script: &str) {
        std::fs::create_dir_all(path).unwrap();
        let manifest = Manifest {
            name: "example".into(),
            revision: revision.into(),
            entry: "main.lua".into(),
            keymaps: keys.iter().map(|s| (*s).to_owned()).collect(),
        };
        std::fs::write(
            path.join("plugin.json"),
            serde_json::to_vec(&manifest).unwrap(),
        )
        .unwrap();
        std::fs::write(path.join("main.lua"), script).unwrap();
    }

    #[test]
    fn install_update_remove_preserves_user_keys() {
        let dir = tempfile::tempdir_in(".").unwrap();
        let source = dir.path().join("source");
        let root = dir.path().join("installed");
        let keys = dir.path().join("keymaps.toml");
        std::fs::write(&keys, "[keys.normal]\n\"space x\" = \"save\"\n").unwrap();
        let manager = Manager::new(root, keys.clone());
        fixture(&source, "v1", &["space z"], "ferrivi.message('one')");
        let prepared = manager.prepare(&source, "v1", false).unwrap();
        assert!(manager.list().unwrap().is_empty());
        manager.approve(Pending::Install(prepared)).unwrap();
        assert_eq!(manager.list().unwrap()[0].revision, "v1");
        let config = std::fs::read_to_string(&keys).unwrap();
        assert!(config.contains("space x") && config.contains("plugin:example"));
        let maps = crate::tui::config::Keymaps::parse(&config).unwrap();
        let strokes = crate::tui::config::parse_keys("space z").unwrap();
        assert_eq!(
            maps.normal.resolve_sequence(&strokes),
            Some(crate::tui::KeyAction::Plugin("example".into()))
        );
        fixture(&source, "v2", &["space y"], "ferrivi.message('two')");
        let prepared = manager.prepare(&source, "v2", true).unwrap();
        manager.approve(Pending::Install(prepared)).unwrap();
        assert_eq!(manager.list().unwrap()[0].revision, "v2");
        manager.approve(Pending::Remove("example".into())).unwrap();
        assert!(manager.list().unwrap().is_empty());
        let config = std::fs::read_to_string(keys).unwrap();
        assert!(config.contains("space x") && !config.contains("plugin:example"));
    }

    #[test]
    fn rejects_conflicts_changed_sources_and_unsafe_paths() {
        let dir = tempfile::tempdir_in(".").unwrap();
        let source = dir.path().join("source");
        let keys = dir.path().join("keymaps.toml");
        std::fs::write(&keys, "[keys.normal]\n\"space x\" = \"save\"\n").unwrap();
        let manager = Manager::new(dir.path().join("installed"), keys);
        fixture(&source, "v1", &["space x"], "print('one')");
        assert!(manager.prepare(&source, "v1", false).is_err());
        fixture(&source, "v1", &["space z"], "print('one')");
        assert!(manager.prepare(&source, "wrong", false).is_err());
        let prepared = manager.prepare(&source, "v1", false).unwrap();
        std::fs::write(source.join("main.lua"), "print('changed')").unwrap();
        assert!(manager.approve(Pending::Install(prepared)).is_err());
        assert!(manager.list().unwrap().is_empty());
        let manifest = Manifest {
            name: "example".into(),
            revision: "v1".into(),
            entry: "../escape.lua".into(),
            keymaps: vec![],
        };
        assert!(manifest.validate().is_err());
    }

    #[test]
    #[ignore = "Requires an installed LuaJIT runtime"]
    fn lua_api_runs_local_fixture() {
        let dir = tempfile::tempdir_in(".").unwrap();
        let entry = dir
            .path()
            .join("main.lua")
            .canonicalize()
            .unwrap_or_else(|_| dir.path().join("main.lua"));
        std::fs::write(
            &entry,
            "ferrivi.message(ferrivi.get_buffer()); ferrivi.insert('!')",
        )
        .unwrap();
        let effects = run(entry.canonicalize().unwrap(), "hello".into(), 0, 0)
            .recv_timeout(std::time::Duration::from_secs(15))
            .unwrap()
            .unwrap();
        assert!(matches!(&effects[0], Effect::Message(s) if s == "hello"));
        assert!(matches!(&effects[1], Effect::Insert(s) if s == "!"));
    }
}
