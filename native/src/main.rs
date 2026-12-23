#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod engine;
mod library;
mod model;
mod migration;
mod monitor;
mod os;
mod proxy;
use model::{Journal, Package, Paths, Res, Settings};
use serde::Serialize;
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard,
    },
    time::{Duration, Instant},
};
use tauri::{
    menu::MenuBuilder,
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Emitter, Manager, State,
};
fn lock<T>(m: &Mutex<T>) -> Res<MutexGuard<'_, T>> {
    m.lock()
        .map_err(|_| "Операция была прервана; перезапустите панель".into())
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    auto_proxy: bool,
    close_to_tray: bool,
    start_minimized: bool,
    background_effect: String,
    background_motion: bool,
    background_strength: u8,
    monitor: Option<monitor::Sample>,
    transitions: Vec<monitor::Sample>,
    legacy_best_profile: Option<String>,
    legacy_history: Vec<migration::History>,
    busy: bool,
    warning: Option<String>,
    classic: bool,
    isolated: bool,
    service: os::Service,
    local_engine: engine::State,
    selected_profile: Option<String>,
    proxy: proxy::Status,
    package: Package,
    logs: Vec<model::Entry>,
}
struct Core {
    paths: Paths,
    prefs: Mutex<(Settings, Option<String>)>,
    owner: Mutex<proxy::Owner>,
    engine: Mutex<engine::Engine>,
    journal: Mutex<Journal>,
    busy: AtomicBool,
    monitor: Mutex<monitor::History>,
    shutdown: AtomicBool,
    cache: Mutex<Option<(Instant, Package)>>,
}
impl Core {
    fn new(paths: Paths) -> Self {
        let prefs = paths.load();
        let mut j = Journal::open(&paths.data);
        j.add("info", "Центр управления открыт");
        if let Some(w) = &prefs.1 {
            j.add("warn", w);
        }
        Self {
            paths,
            prefs: Mutex::new(prefs),
            owner: Mutex::new(proxy::Owner::default()),
            engine: Mutex::new(engine::Engine::default()),
            journal: Mutex::new(j),
            busy: AtomicBool::new(false),
            monitor: Mutex::new(monitor::History::default()),
            shutdown: AtomicBool::new(false),
            cache: Mutex::new(None),
        }
    }
    fn record(&self, level: &str, s: &str) {
        if let Ok(mut j) = self.journal.lock() {
            j.add(level, s);
        }
    }
    fn package(&self) -> Res<Option<PathBuf>> {
        Ok(self.paths.package(&lock(&self.prefs)?.0))
    }
    fn snapshot(&self) -> Res<Snapshot> {
        let (s, warning) = lock(&self.prefs)?.clone();
        let isolated = self.paths.fixture.is_some();
        let root = self.paths.package(&s);
        let mut cache = lock(&self.cache)?;
        let package = if let Some((at, p)) = &*cache {
            if at.elapsed() < Duration::from_secs(8) && p.path == root {
                p.clone()
            } else {
                model::inspect_package(root.as_deref())
            }
        } else {
            model::inspect_package(root.as_deref())
        };
        if cache
            .as_ref()
            .map(|(at, p)| at.elapsed() >= Duration::from_secs(8) || p.path != root)
            .unwrap_or(true)
        {
            *cache = Some((Instant::now(), package.clone()));
        }
        drop(cache);
        let service = if isolated { os::Service::test() } else { os::service() };
        let local_engine = lock(&self.engine)?.status(isolated);
        let proxy = lock(&self.owner)?.status(&self.paths.proxy_dir(), isolated);
        let (monitor, transitions) = {
            let mut monitor = lock(&self.monitor)?;
            monitor.record(model::ts(), service.kind, local_engine.kind, proxy.kind);
            (monitor.last(), monitor.rows())
        };
        Ok(Snapshot {
            auto_proxy: s.auto_proxy,
            close_to_tray: s.close_to_tray,
            start_minimized: s.start_minimized,
            background_effect: s.effective_background().to_owned(),
            background_motion: s.effective_background_motion(),
            background_strength: s.effective_background_strength(),
            monitor,
            transitions,
            legacy_best_profile: s.legacy_best_profile.clone(),
            legacy_history: s.legacy_history.clone(),
            busy: self.busy.load(Ordering::Acquire),
            warning,
            classic: self.paths.classic(&s).is_some(),
            isolated,
            service,
            selected_profile: s
                .selected_profile
                .filter(|name| package.profiles.contains(name))
                .or_else(|| package.profiles.first().cloned()),
            local_engine,
            proxy,
            package,
            logs: lock(&self.journal)?.rows(),
        })
    }
    fn edit(&self, mutate: impl FnOnce(&mut Settings)) -> Res<()> {
        let mut p = lock(&self.prefs)?;
        let mut next = p.0.clone();
        mutate(&mut next);
        self.paths.save(&next, &mut p.1)?;
        p.0 = next;
        Ok(())
    }
    fn boot(&self) {
        let enabled = self
            .prefs
            .lock()
            .map(|p| p.0.auto_proxy && p.1.is_none())
            .unwrap_or(false);
        if !enabled {
            return;
        }
        let result = self.act_inner("proxyStart");
        match result {
            Ok(m) => self.record("ok", &format!("Автозапуск: {m}")),
            Err(m) => self.record("warn", &format!("Автозапуск: {m}")),
        }
    }
    fn act(&self, a: &str) -> Res<String> {
        let r = self.act_inner(a);
        match &r {
            Ok(m) => self.record("ok", m),
            Err(m) => self.record("warn", m),
        }
        r
    }
    fn act_inner(&self, a: &str) -> Res<String> {
        if self
            .busy
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err("Другая операция ещё выполняется".into());
        }
        struct Guard<'a>(&'a AtomicBool);
        impl Drop for Guard<'_> {
            fn drop(&mut self) {
                self.0.store(false, Ordering::Release)
            }
        }
        let _g = Guard(&self.busy);
        let isolated = self.paths.fixture.is_some();
        let dir = self.paths.proxy_dir();
        match a {
            "proxyStart" => lock(&self.owner)?.start(&dir, isolated),
            "proxyStop" => lock(&self.owner)?.stop(),
            "proxyInstall" => {
                if isolated {
                    return Err("Изолированный просмотр: загрузка отключена".into());
                }
                let state = lock(&self.owner)?.status(&dir, false);
                if !matches!(state.kind, "missing" | "stopped") {
                    return Err("Сначала остановите прокси. Работающий процесс не обновлён.".into());
                }
                // Never overwrite another app's managed binary or leave its configuration behind.
                if dir != self.paths.data.join("tgws-proxy") {
                    return Err("Эта копия принадлежит классическому центру. Обновите её там, чтобы сохранить portable-настройки.".into());
                }
                proxy::install(&dir)
            }
            "telegram" => {
                if isolated {
                    return Err("Изолированный просмотр: Telegram не открывается".into());
                }
                let st = lock(&self.owner)?.status(&dir, false);
                if !matches!(st.kind, "running" | "external") {
                    return Err("Сначала запустите прокси".into());
                }
                let link = proxy::telegram_link(&dir)?;
                open::that_detached(link).map_err(|_| "Windows не нашла приложение Telegram")?;
                Ok("Ссылка передана Telegram".into())
            }
            "profileStart" => {
                let root = self.package()?.ok_or("Сначала выберите папку пакета")?;
                let p = model::inspect_package(Some(&root));
                let saved = lock(&self.prefs)?.0.selected_profile.clone();
                let name = saved
                    .filter(|s| p.profiles.contains(s))
                    .or_else(|| p.profiles.first().cloned())
                    .ok_or("Нет профиля для запуска")?;
                lock(&self.engine)?.start(&root, &name, isolated)
            }
            "profileStop" => lock(&self.engine)?.stop(),
            "serviceStart" | "serviceStop" => {
                if isolated {
                    return Err("Изолированный просмотр: службы Windows не меняются".into());
                }
                os::set_service(a == "serviceStart")
            }
            "classic" => {
                if isolated {
                    return Err(
                        "Открытие другой программы отключено в изолированном просмотре".into(),
                    );
                }
                let f = self
                    .paths
                    .classic(&lock(&self.prefs)?.0)
                    .ok_or("Укажите файл классической версии в настройках")?;
                std::process::Command::new(&f)
                    .current_dir(f.parent().ok_or("Некорректный путь")?)
                    .spawn()
                    .map_err(model::io)?;
                Ok("Классический центр открыт".into())
            }
            "release" | "proxyRelease" => {
                if isolated {
                    return Err("В изолированном просмотре внешние ссылки отключены".into());
                }
                open::that_detached(if a == "release" {
                    "https://github.com/thetunix/Zapret-Control/releases"
                } else {
                    proxy::RELEASES
                })
                .map_err(model::io)?;
                Ok("Открыта официальная страница релизов".into())
            }
            "choosePackage" => {
                let Some(mut dir) = rfd::FileDialog::new()
                    .set_title("Папка пакета Zapret")
                    .pick_folder()
                else {
                    return Ok("Выбор папки отменён".into());
                };
                if !dir.join("service.bat").is_file() && dir.join("zapret/service.bat").is_file() {
                    dir = dir.join("zapret");
                }
                if !dir.join("service.bat").is_file()
                    || model::inspect_package(Some(&dir)).profiles.is_empty()
                {
                    return Err("В выбранной папке нет service.bat и профилей general*.bat".into());
                }
                self.edit(|s| s.package = Some(dir))?;
                *lock(&self.cache)? = None;
                Ok("Папка пакета выбрана".into())
            }
            "chooseClassic" => {
                let Some(file) = rfd::FileDialog::new()
                    .set_title("Выберите Zapret Control Center.exe")
                    .add_filter("Zapret Control Center", &["exe"])
                    .pick_file()
                else {
                    return Ok("Выбор программы отменён".into());
                };
                if !file
                    .file_name()
                    .and_then(|s| s.to_str())
                    .map(|s| s.eq_ignore_ascii_case("Zapret Control Center.exe"))
                    .unwrap_or(false)
                {
                    return Err(
                        "Нужен существующий Zapret Control Center.exe, не установщик".into(),
                    );
                }
                self.edit(|s| s.classic = Some(file))?;
                *lock(&self.cache)? = None;
                Ok("Классический центр привязан".into())
            }
            "refresh" => {
                *lock(&self.cache)? = None;
                Ok("Локальное состояние обновлено".into())
            }
            _ => Err("Неизвестная команда".into()),
        }
    }
}
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Res<T> + Send + 'static) -> Res<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|_| "Фоновая операция прервана".to_string())?
}
#[tauri::command]
async fn snapshot(core: State<'_, Arc<Core>>) -> Res<Snapshot> {
    let c = core.inner().clone();
    blocking(move || c.snapshot()).await
}
#[tauri::command]
async fn action(name: String, core: State<'_, Arc<Core>>) -> Res<String> {
    let c = core.inner().clone();
    blocking(move || c.act(&name)).await
}
#[tauri::command]
async fn preference(name: String, value: bool, core: State<'_, Arc<Core>>) -> Res<()> {
    let c = core.inner().clone();
    blocking(move || {
        match name.as_str() {
            "autoProxy" => c.edit(|s| s.auto_proxy = value)?,
            "closeToTray" => c.edit(|s| s.close_to_tray = value)?,
            "startMinimized" => c.edit(|s| s.start_minimized = value)?,
            "backgroundMotion" => c.edit(|s| s.background_motion = Some(value))?,
            _ => return Err("Неизвестная настройка".into()),
        };
        c.record(
            "info",
            &format!(
                "{}: {}",
                if name == "autoProxy" {
                    "Автозапуск Telegram-прокси"
                } else {
                    if name == "startMinimized" { "Запускать в трее" } else if name == "backgroundMotion" { "Анимация фона" } else { "Сворачивать в трей" }
                },
                if value {
                    "включено"
                } else {
                    "выключено"
                }
            ),
        );
        Ok(())
    })
    .await
}
#[tauri::command]
async fn background_preference(effect: String, strength: u8, core: State<'_, Arc<Core>>) -> Res<()> {
    if !model::valid_background(&effect) || strength > 100 {
        return Err("Неизвестный фон или яркость вне диапазона".into());
    }
    let c = core.inner().clone();
    blocking(move || {
        c.edit(|s| {
            s.background_effect = Some(effect);
            s.background_strength = Some(strength);
        })?;
        Ok(())
    }).await
}
#[tauri::command]
async fn choose_profile(name: String, core: State<'_, Arc<Core>>) -> Res<()> {
    let c = core.inner().clone();
    blocking(move || {
        let r = c.package()?.ok_or("Сначала выберите пакет")?;
        if !engine::safe_profile(&name)
            || !model::inspect_package(Some(&r)).profiles.contains(&name)
        {
            return Err("Профиль не найден".into());
        }
        c.edit(|s| s.selected_profile = Some(name))?;
        Ok(())
    })
    .await
}
#[tauri::command]
async fn read_domains(core: State<'_, Arc<Core>>) -> Res<library::ListDocument> {
    let c = core.inner().clone();
    blocking(move || library::load(&c.package()?.ok_or("Сначала выберите папку пакета")?)).await
}
#[tauri::command]
async fn save_domains(text: String, revision: String, core: State<'_, Arc<Core>>) -> Res<String> {
    let c = core.inner().clone();
    blocking(move || {
        let r = library::save(
            &c.package()?.ok_or("Не выбран пакет")?,
            &text,
            &revision,
            &c.paths.data.join("backups"),
        );
        if let Ok(s) = &r {
            c.record("ok", s)
        }
        r
    })
    .await
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ProfileCheck { name: String, ok: bool, detail: String }
#[tauri::command]
async fn check_profiles(core: State<'_, Arc<Core>>) -> Res<Vec<ProfileCheck>> {
    let c = core.inner().clone();
    blocking(move || {
        let root = c.package()?.ok_or("Сначала выберите пакет")?;
        Ok(model::inspect_package(Some(&root)).profiles.into_iter().map(|name| {
            let (ok, detail) = match engine::parse(&root, &name) {
                Ok((_exe, args)) => (true, format!("Читается нативным загрузчиком · {} аргументов",args.len())),
                Err(e) => (false,e)
            };
            ProfileCheck { name, ok, detail }
        }).collect())
    }).await
}
#[tauri::command]
async fn preview_import(core: State<'_, Arc<Core>>) -> Res<Option<migration::ImportPreview>> {
    let c = core.inner().clone();
    blocking(move || migration::discover(&c.paths)).await
}
#[tauri::command]
async fn apply_import(revision: String, core: State<'_, Arc<Core>>) -> Res<()> {
    let c = core.inner().clone();
    blocking(move || {
        let mut prefs = lock(&c.prefs)?;
        if prefs.1.is_some() {
            return Err("Сначала восстановите текущие настройки отдельным изменением".into());
        }
        let next = migration::apply(&c.paths, &prefs.0, &revision)?;
        c.paths.save(&next, &mut prefs.1)?;
        prefs.0 = next;
        c.record("ok","Выбранные параметры классического центра импортированы");
        Ok(())
    }).await
}
#[tauri::command]
fn hide_center(app: tauri::AppHandle) -> Res<()> {
    app.get_webview_window("main").ok_or("Окно не найдено")?.hide().map_err(|e| e.to_string())?;
    let _ = app.emit("center-visibility", false);
    Ok(())
}
#[tauri::command]
fn quit_center(app: tauri::AppHandle) {
    app.exit(0)
}
fn show<R: tauri::Runtime>(a: &tauri::AppHandle<R>) {
    if let Some(w) = a.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = a.emit("center-visibility", true);
        let _ = w.set_focus();
    }
}
fn detect_classic_shortcut(paths: &mut Paths) {
    if paths.fixture.is_some() || paths.classic_candidates.iter().any(|p| p.is_file()) {
        return;
    }
    let Some(windir) = std::env::var_os("SystemRoot").map(PathBuf::from) else {
        return;
    };
    // Fixed script + fixed shortcut name: no user text is interpreted as code.
    use std::os::windows::process::CommandExt;
    let ps = windir.join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let script = r#"[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false);$p=Join-Path ([Environment]::GetFolderPath('Programs')) 'Zapret Control Center.lnk';if(Test-Path -LiteralPath $p){(New-Object -ComObject WScript.Shell).CreateShortcut($p).TargetPath}"#;
    if let Ok(o) = std::process::Command::new(ps)
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            script,
        ])
        .creation_flags(0x08000000)
        .output()
    {
        if o.status.success() {
            let s = String::from_utf8_lossy(&o.stdout);
            let p = PathBuf::from(s.trim());
            if p.is_absolute()
                && p.file_name()
                    .and_then(|s| s.to_str())
                    .map(|s| s.eq_ignore_ascii_case("Zapret Control Center.exe"))
                    .unwrap_or(false)
                && p.is_file()
            {
                paths.classic_candidates.push(p);
            }
        }
    }
}
fn main() {
    let isolated = std::env::args_os()
        .skip(1)
        .any(|s| s == "--isolated-preview");
    let mut b = tauri::Builder::default();
    if !isolated {
        b = b.plugin(tauri_plugin_single_instance::init(|app, _, _| show(app)));
    }
    // In isolated mode no production app data, services, downloads, proxy or external applications.
    b = b
        .setup(move |app| {
            if let Some(w) = app.get_webview_window("main") {
                if std::env::args_os()
                    .skip(1)
                    .any(|s| s == "--verify-offscreen")
                {
                    w.set_position(tauri::PhysicalPosition::new(-24000, -2000))?;
                }
                // Show after loading user preferences and creating a tray icon, below.
            }
            let mut paths = Paths::from_env(isolated).map_err(std::io::Error::other)?;
            detect_classic_shortcut(&mut paths);
            let core = Arc::new(Core::new(paths));
            app.manage(core.clone());
            let menu = MenuBuilder::new(app)
                .text("open", "Открыть центр")
                .separator()
                .text("exit", "Выйти")
                .build()?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().cloned().ok_or("Нет иконки")?)
                .tooltip("Zapret Control Center")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "open" => show(app),
                    "exit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if matches!(
                        event,
                        TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        }
                    ) {
                        show(tray.app_handle());
                    }
                })
                .build(app)?;
            let start_hidden = core.prefs.lock().map(|p| p.0.start_minimized && p.1.is_none()).unwrap_or(false);
            if !start_hidden {
                if let Some(window) = app.get_webview_window("main") { window.show()?; }
            }
            std::thread::spawn(move || {
                core.boot();
                while !core.shutdown.load(Ordering::Acquire) {
                    let _ = core.snapshot();
                    std::thread::sleep(monitor::INTERVAL);
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            snapshot,
            action,
            preference,
            background_preference,
            choose_profile,
            read_domains,
            save_domains,
            check_profiles,
            preview_import,
            apply_import,
            hide_center,
            quit_center
        ])
        .on_window_event(|w, e| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = e {
                if let Some(c) = w.try_state::<Arc<Core>>() {
                    if c.prefs.lock().map(|p| p.0.close_to_tray).unwrap_or(false) {
                        api.prevent_close();
                        if w.hide().is_ok() { let _ = w.emit("center-visibility", false); }
                    }
                }
            }
        });
    match b.build(tauri::generate_context!()) {
        Ok(app) => app.run(|h, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                if let Some(c) = h.try_state::<Arc<Core>>() {
                    c.shutdown.store(true, Ordering::Release);
                    if let Ok(mut p) = c.owner.lock() {
                        let _ = p.stop();
                    }
                    if let Ok(mut e) = c.engine.lock() {
                        let _ = e.stop();
                    }
                }
            }
        }),
        Err(e) => {
            rfd::MessageDialog::new()
                .set_title("Zapret Control Center")
                .set_description(format!("Не удалось открыть приложение: {e}"))
                .set_level(rfd::MessageLevel::Error)
                .show();
        }
    }
}
