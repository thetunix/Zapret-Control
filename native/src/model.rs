use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, VecDeque},
    env,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use tempfile::{NamedTempFile, TempDir};
pub type Res<T> = Result<T, String>;
pub fn io(e: std::io::Error) -> String {
    e.to_string()
}
pub fn read_bounded(p: &Path, cap: u64) -> Res<Vec<u8>> {
    let f = File::open(p).map_err(io)?;
    let mut data = Vec::new();
    f.take(cap + 1).read_to_end(&mut data).map_err(io)?;
    if data.len() as u64 > cap {
        Err("Файл слишком большой".into())
    } else {
        Ok(data)
    }
}
pub fn atomic_write(path: &Path, data: &[u8]) -> Res<()> {
    let dir = path.parent().ok_or("Нет каталога для файла")?;
    fs::create_dir_all(dir).map_err(io)?;
    let mut t = NamedTempFile::new_in(dir).map_err(io)?;
    t.write_all(data)
        .and_then(|_| t.as_file().sync_all())
        .map_err(io)?;
    t.persist(path).map_err(|e| io(e.error))?;
    Ok(())
}
pub fn ts() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub auto_proxy: bool,
    pub selected_profile: Option<String>,
    pub close_to_tray: bool,
    pub start_minimized: bool,
    pub background_effect: Option<String>,
    pub background_motion: Option<bool>,
    pub background_strength: Option<u8>,
    pub legacy_best_profile: Option<String>,
    pub legacy_history: Vec<crate::migration::History>,
    pub package: Option<PathBuf>,
    pub classic: Option<PathBuf>,
    #[serde(flatten)]
    extra: BTreeMap<String, serde_json::Value>,
}
impl Settings {
    pub fn effective_background(&self) -> &str {
        self.background_effect.as_deref().filter(|v| valid_background(v)).unwrap_or("ambient")
    }
    pub fn effective_background_motion(&self) -> bool { self.background_motion.unwrap_or(true) }
    pub fn effective_background_strength(&self) -> u8 { self.background_strength.unwrap_or(70).min(100) }
}
pub fn valid_background(value: &str) -> bool {
    matches!(value, "off" | "ambient" | "oceanic" | "stripe")
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Entry {
    pub at: u64,
    pub level: String,
    pub text: String,
}
pub struct Paths {
    pub data: PathBuf,
    pub legacy: Vec<PathBuf>,
    pub classic_candidates: Vec<PathBuf>,
    pub fixture: Option<TempDir>,
}
impl Paths {
    pub fn from_env(isolated: bool) -> Res<Self> {
        if isolated {
            let t = tempfile::Builder::new()
                .prefix("zapret-ui-test-")
                .tempdir()
                .map_err(io)?;
            return Ok(Self {
                data: t.path().join("data"),
                legacy: vec![],
                classic_candidates: vec![],
                fixture: Some(t),
            });
        }
        let local = PathBuf::from(env::var_os("LOCALAPPDATA").ok_or("Не задан LOCALAPPDATA")?);
        let roaming = PathBuf::from(env::var_os("APPDATA").ok_or("Не задан APPDATA")?);
        let mut bases = vec![local.join("Programs")];
        for k in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(s) = env::var_os(k) {
                bases.push(s.into());
            }
        }
        let mut candidates = vec![];
        for b in bases {
            for dir in ["Zapret Control Center", "zapret-control-center"] {
                candidates.push(b.join(dir).join("Zapret Control Center.exe"));
            }
        }
        Ok(Self {
            data: local.join("Tunix").join("ZapretControlPreview"),
            legacy: vec![
                roaming.join("zapret-control-center"),
                roaming.join("Zapret Control Center"),
            ],
            classic_candidates: candidates,
            fixture: None,
        })
    }
    pub fn settings_path(&self) -> PathBuf {
        self.data.join("settings.json")
    }
    pub fn load(&self) -> (Settings, Option<String>) {
        let file = self.settings_path();
        if !file.exists() {
            return (Settings::default(), None);
        }
        match read_bounded(&file, 256 * 1024)
            .and_then(|s| serde_json::from_slice::<Settings>(&s).map_err(|e| e.to_string()))
        {
            Ok(p) => (p, None),
            Err(e) => (
                Settings::default(),
                Some(format!(
                    "Настройки не прочитаны: {e}. Автозапуск выключен; исходный файл сохранён."
                )),
            ),
        }
    }
    pub fn save(&self, s: &Settings, invalid: &mut Option<String>) -> Res<()> {
        if invalid.is_some() {
            // The very first explicit edit after a bad load saves the original bytes separately.
            let mut out = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(self.data.join(format!("settings.invalid.{}.json", ts())))
                .map_err(io)?;
            let raw = read_bounded(&self.settings_path(), 4 * 1024 * 1024)?;
            out.write_all(&raw)
                .and_then(|_| out.sync_all())
                .map_err(io)?;
        }
        atomic_write(
            &self.settings_path(),
            &serde_json::to_vec_pretty(s).map_err(|e| e.to_string())?,
        )?;
        *invalid = None;
        Ok(())
    }
    pub fn classic(&self, s: &Settings) -> Option<PathBuf> {
        s.classic
            .iter()
            .chain(self.classic_candidates.iter())
            .find(|p| p.is_file())
            .cloned()
    }
    pub fn package(&self, s: &Settings) -> Option<PathBuf> {
        if let Some(p) = &s.package {
            return Some(p.clone());
        }
        if let Some(p) = self.classic(s) {
            if let Some(dir) = p.parent() {
                let q = dir.join("zapret");
                if q.is_dir() {
                    return Some(q);
                }
            }
        }
        if self.fixture.is_none() {
            if let Ok(p) = env::current_exe() {
                if let Some(dir) = p.parent() {
                    let q = dir.join("zapret");
                    if q.is_dir() {
                        return Some(q);
                    }
                }
            }
        }
        None
    }
    pub fn proxy_dir(&self) -> PathBuf {
        let own = self.data.join("tgws-proxy");
        if own.join(crate::proxy::EXE).is_file() {
            return own;
        }
        self.legacy
            .iter()
            .map(|p| p.join("tgws-proxy"))
            .find(|p| p.join(crate::proxy::EXE).is_file())
            .unwrap_or(own)
    }
}
pub struct Journal {
    entries: VecDeque<Entry>,
    dir: PathBuf,
}
impl Journal {
    pub fn open(dir: &Path) -> Self {
        let p = dir.join("events.jsonl");
        let text = read_bounded(&p, 384 * 1024).ok().unwrap_or_default();
        let mut rows: Vec<_> = String::from_utf8_lossy(&text)
            .lines()
            .rev()
            .filter_map(|s| serde_json::from_str::<Entry>(s).ok())
            .take(160)
            .collect();
        rows.reverse();
        Self {
            entries: rows.into(),
            dir: dir.into(),
        }
    }
    pub fn add(&mut self, level: &str, msg: &str) {
        let clean = msg
            .lines()
            .next()
            .unwrap_or("")
            .chars()
            .take(400)
            .collect::<String>();
        let e = Entry {
            at: ts(),
            level: level.into(),
            text: clean,
        };
        self.entries.push_back(e.clone());
        while self.entries.len() > 160 {
            self.entries.pop_front();
        }
        let _ = fs::create_dir_all(&self.dir);
        let path = self.dir.join("events.jsonl");
        if fs::metadata(&path)
            .map(|m| m.len() > 256 * 1024)
            .unwrap_or(false)
        {
            let mut bytes = vec![];
            for row in &self.entries {
                if serde_json::to_writer(&mut bytes, row).is_ok() {
                    bytes.push(b'\n');
                }
            }
            let _ = atomic_write(&path, &bytes);
            return;
        }
        if let Ok(mut f) = OpenOptions::new().append(true).create(true).open(path) {
            if let Ok(mut b) = serde_json::to_vec(&e) {
                b.push(b'\n');
                let _ = f.write_all(&b);
            }
        }
    }
    pub fn rows(&self) -> Vec<Entry> {
        self.entries.iter().rev().cloned().collect()
    }
}
#[derive(Serialize, Clone, Debug)]
pub struct Check {
    pub name: String,
    pub ok: bool,
    pub note: String,
}
#[derive(Serialize, Clone, Default, Debug)]
pub struct Package {
    pub path: Option<PathBuf>,
    pub engine: Option<String>,
    pub profiles: Vec<String>,
    pub checks: Vec<Check>,
}
pub fn inspect_package(dir: Option<&Path>) -> Package {
    let Some(dir) = dir else {
        return Package::default();
    };
    let mut p = Package {
        path: Some(dir.to_owned()),
        ..Package::default()
    };
    let c = |name: &str, ok: bool, note: &str| Check {
        name: name.into(),
        ok,
        note: note.into(),
    };
    p.engine = [
        "bin/winws2.exe",
        "exe/winws2.exe",
        "winws2.exe",
        "bin/winws.exe",
        "exe/winws.exe",
        "winws.exe",
    ]
    .iter()
    .find(|f| dir.join(f).is_file())
    .map(|s| s.to_string());
    if let Ok(e) = fs::read_dir(dir) {
        for row in e.flatten().take(4096) {
            let n = row.file_name().to_string_lossy().to_string();
            let l = n.to_lowercase();
            if l.starts_with("general")
                && l.ends_with(".bat")
                && row.file_type().map(|t| t.is_file()).unwrap_or(false)
            {
                p.profiles.push(n);
            }
        }
    }
    p.profiles
        .sort_by_key(|s| (s.to_lowercase() != "general.bat", s.to_lowercase()));
    p.checks.push(c(
        "Движок",
        p.engine.is_some(),
        p.engine
            .as_deref()
            .unwrap_or("winws.exe или winws2.exe не найден"),
    ));
    p.checks.push(c(
        "Профили",
        !p.profiles.is_empty(),
        &format!("Найдено: {}", p.profiles.len()),
    ));
    p.checks
        .push(c("Каталог списков", dir.join("lists").is_dir(), "lists"));
    p.checks.push(c(
        "Пакет службы",
        dir.join("service.bat").is_file(),
        "service.bat",
    ));
    p
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn off_by_default() {
        let p = Paths::from_env(true).unwrap();
        assert!(!p.load().0.auto_proxy);
        assert!(!p.data.exists());
    }
    #[test]
    fn background_settings_persist_and_validate() {
        let p = Paths::from_env(true).unwrap();
        let (mut s, mut warning) = p.load();
        assert_eq!(s.effective_background(), "ambient");
        assert_eq!(s.effective_background_strength(), 70);
        assert!(s.effective_background_motion());
        s.background_effect = Some("oceanic".into());
        s.background_motion = Some(false);
        s.background_strength = Some(85);
        p.save(&s, &mut warning).unwrap();
        let (copy, _) = p.load();
        assert_eq!(copy.effective_background(), "oceanic");
        assert_eq!(copy.effective_background_strength(), 85);
        assert!(!copy.effective_background_motion());
        assert!(!valid_background("unknown"));
        s.background_effect = Some("unknown".into());
        s.background_strength = Some(255);
        assert_eq!(s.effective_background(), "ambient");
        assert_eq!(s.effective_background_strength(), 100);
    }
    #[test]
    fn settings_are_atomic_keep_future_keys() {
        let p = Paths::from_env(true).unwrap();
        atomic_write(&p.settings_path(), br#"{"future":42}"#).unwrap();
        let (mut s, mut w) = p.load();
        s.auto_proxy = true;
        p.save(&s, &mut w).unwrap();
        let (t, _) = p.load();
        assert!(t.auto_proxy);
        assert_eq!(t.extra["future"], 42);
    }
    #[test]
    fn corrupt_stays_until_explicit_save() {
        let p = Paths::from_env(true).unwrap();
        atomic_write(&p.settings_path(), b"{broken").unwrap();
        let (s, mut w) = p.load();
        assert!(!s.auto_proxy && w.is_some());
        assert_eq!(fs::read(p.settings_path()).unwrap(), b"{broken");
        p.save(&s, &mut w).unwrap();
        assert!(fs::read_dir(&p.data).unwrap().flatten().any(|e| e
            .file_name()
            .to_string_lossy()
            .starts_with("settings.invalid.")));
    }
    #[test]
    fn package_cyrillic_missing() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("Подборка с пробелами");
        fs::create_dir_all(p.join("bin")).unwrap();
        fs::write(p.join("general (ALT).bat"), b"").unwrap();
        fs::write(p.join("bin/winws2.exe"), b"").unwrap();
        let pkg = inspect_package(Some(&p));
        assert_eq!(pkg.profiles.len(), 1);
        assert_eq!(pkg.engine.as_deref(), Some("bin/winws2.exe"));
        assert!(pkg.checks.iter().any(|c| !c.ok));
    }
    #[test]
    fn bounded_reads() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("f");
        fs::write(&f, b"12345").unwrap();
        assert!(read_bounded(&f, 4).is_err());
    }
}
