use crate::model::{atomic_write, io, read_bounded, Paths, Res, Settings};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{fs, path::{Path, PathBuf}};

const MAX_SETTINGS: u64 = 256 * 1024;
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct History {
    pub config: String,
    pub total: i64,
    pub ok: u32,
    pub checked_at: u64,
}
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
struct Legacy {
    selected_config: Option<String>,
    best_config: Option<String>,
    start_minimized: bool,
    strategy_history: Vec<History>,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    pub file_name: PathBuf,
    pub revision: String,
    pub selected_profile: Option<String>,
    pub best_profile: Option<String>,
    pub start_minimized: bool,
    pub history: Vec<History>,
}
fn profile(s: Option<String>) -> Option<String> { s.filter(|s| crate::engine::safe_profile(s)) }
pub fn parse(p: &Path) -> Res<ImportPreview> {
    let raw = read_bounded(p, MAX_SETTINGS)?;
    let legacy: Legacy = serde_json::from_slice(&raw).map_err(|_| "Неверный формат классических настроек")?;
    let mut history: Vec<_> = legacy.strategy_history.into_iter()
        .filter(|h| crate::engine::safe_profile(&h.config) && h.checked_at > 0 && h.checked_at < 5_000_000_000_000 && h.ok < 1_000_000)
        .take(60).collect();
    history.sort_by_key(|h| std::cmp::Reverse(h.checked_at));
    let mut seen = std::collections::BTreeSet::new();
    history.retain(|h| seen.insert(h.config.to_ascii_lowercase()));
    Ok(ImportPreview {
        file_name: p.to_owned(),
        revision: format!("{:x}", Sha256::digest(&raw)),
        selected_profile: profile(legacy.selected_config),
        best_profile: profile(legacy.best_config),
        start_minimized: legacy.start_minimized,
        history,
    })
}
pub fn discover(paths: &Paths) -> Res<Option<ImportPreview>> {
    let files: Vec<_> = paths.legacy.iter().map(|p| p.join("settings.json")).filter(|p| p.is_file()).collect();
    match files.as_slice() {
        [] => Ok(None),
        [p] => parse(p).map(Some),
        _ => Err("Найдено несколько классических профилей. Автоматический импорт не выполняется.".into()),
    }
}
pub fn apply(paths: &Paths, current: &Settings, expected: &str) -> Res<Settings> {
    let preview = discover(paths)?.ok_or("Классические настройки не найдены")?;
    if preview.revision != expected { return Err("Исходные настройки изменились. Обновите просмотр импорта.".into()); }
    let mut next = current.clone();
    if let Some(p) = preview.selected_profile { next.selected_profile = Some(p); }
    // Existing automation flags are never copied.
    next.start_minimized = preview.start_minimized;
    next.legacy_best_profile = preview.best_profile;
    next.legacy_history = preview.history;
    if paths.settings_path().is_file() {
        let bytes = read_bounded(&paths.settings_path(), MAX_SETTINGS)?;
        let backup_dir = paths.data.join("backups");
        fs::create_dir_all(&backup_dir).map_err(io)?;
        let backup = backup_dir.join(format!("before-import-{:x}.json", Sha256::digest(&bytes)));
        if !backup.exists() { atomic_write(&backup, &bytes)?; }
    }
    Ok(next)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn imports_known_values_without_enabling_automation() {
        let mut paths = Paths::from_env(true).unwrap();
        let base = paths.fixture.as_ref().unwrap().path().join("classic");
        fs::create_dir_all(&base).unwrap();
        let legacy = base.join("settings.json");
        let raw = br#"{"selectedConfig":"general (ALT).bat","bestConfig":"general.bat","startMinimized":true,"launchAtLogin":true,"autoStartZapret":true,"autoProxy":true,"autoUpdateZapret":true,"unknown":"secret","strategyHistory":[{"config":"general.bat","total":17,"ok":2,"checkedAt":1700000000000},{"config":"../general.bat","checkedAt":1700000000000}]}"#;
        fs::write(&legacy, raw).unwrap();
        paths.legacy.push(base);
        let before = br#"{"autoProxy":false,"closeToTray":true,"future":1}"#;
        atomic_write(&paths.settings_path(), before).unwrap();
        let (old, mut warning) = paths.load();
        let p = discover(&paths).unwrap().unwrap();
        let s = apply(&paths, &old, &p.revision).unwrap();
        assert_eq!(s.selected_profile.as_deref(), Some("general (ALT).bat"));
        assert!(s.start_minimized && s.close_to_tray && !s.auto_proxy);
        assert!(s.legacy_history.len() == 1 && s.legacy_history[0].ok == 2);
        paths.save(&s, &mut warning).unwrap();
        assert_eq!(fs::read(&legacy).unwrap(), raw);
        let backup = fs::read_dir(paths.data.join("backups")).unwrap().next().unwrap().unwrap().path();
        assert_eq!(fs::read(backup).unwrap(), before);
        assert!(apply(&paths, &s, "old revision").is_err());
    }
    #[test]
    fn ambiguous_and_invalid_import_does_not_change_native_state() {
        let mut paths = Paths::from_env(true).unwrap();
        let a = paths.fixture.as_ref().unwrap().path().join("a");
        let b = paths.fixture.as_ref().unwrap().path().join("b");
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&b).unwrap();
        fs::write(a.join("settings.json"), b"broken").unwrap();
        paths.legacy.push(a);
        assert!(discover(&paths).is_err());
        fs::write(b.join("settings.json"), b"{}").unwrap();
        paths.legacy.push(b);
        assert!(discover(&paths).is_err());
        assert!(!paths.settings_path().exists());
    }
}
