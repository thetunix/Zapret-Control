use crate::{
    model::{atomic_write, io, read_bounded, Res},
    os::{self, Found},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::os::windows::process::CommandExt;
use std::{
    fs,
    io::{Read, Write},
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
pub const EXE: &str = "TgWsProxy_windows.exe";
const API: &str = "https://api.github.com/repos/Flowseal/tg-ws-proxy/releases/latest";
pub const RELEASES: &str = "https://github.com/Flowseal/tg-ws-proxy/releases";
const LIMIT: u64 = 128 * 1024 * 1024;
#[derive(Serialize, Debug, Clone)]
pub struct Status {
    pub kind: &'static str,
    pub installed: bool,
    pub version: Option<String>,
    pub detail: String,
}
#[derive(Default)]
pub struct Owner {
    child: Option<Child>,
}
impl Owner {
    fn reap(&mut self) -> Res<bool> {
        if let Some(c) = self.child.as_mut() {
            match c.try_wait().map_err(io)? {
                None => return Ok(true),
                Some(_) => self.child = None,
            }
        }
        Ok(false)
    }
    pub fn status(&mut self, dir: &Path, isolate: bool) -> Status {
        let exe = dir.join(EXE);
        let installed = exe.is_file();
        let version = read_bounded(&dir.join("release.json"), 32 * 1024)
            .ok()
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
            .and_then(|v| {
                v.get("version")?
                    .as_str()
                    .map(|s| s.chars().take(60).collect())
            });
        let (k, d) = match self.reap() {
            Err(_) => ("unknown", "Не удалось проверить свой процесс"),
            Ok(true) => ("running", "Запущен этим центром"),
            Ok(false) => {
                if !installed {
                    ("missing", "Компонент не установлен")
                } else {
                    match if isolate {
                        Found::None
                    } else {
                        os::find_process(&exe)
                    } {
                        Found::None => ("stopped", "Готов к запуску"),
                        Found::Same => ("external", "Уже запущен отдельно"),
                        Found::Other => ("external", "Запущена другая копия прокси"),
                        Found::Unknown => (
                            "unknown",
                            "Не удалось подтвердить, что порт свободен от другого экземпляра",
                        ),
                    }
                }
            }
        };
        Status {
            kind: k,
            installed,
            version,
            detail: d.into(),
        }
    }
    pub fn start(&mut self, dir: &Path, isolate: bool) -> Res<String> {
        if isolate {
            return Err("Изолированный просмотр: запуск реального прокси отключён".into());
        }
        let s = self.status(dir, false);
        match s.kind {
            "running" | "external" => {
                return Ok("Прокси уже запущен: второй экземпляр не создавался".into())
            }
            "stopped" => {}
            _ => return Err(s.detail),
        }
        self.spawn(&dir.join(EXE), &["--portable"])?;
        Ok("Прокси запущен".into())
    }
    fn spawn(&mut self, exe: &Path, args: &[&str]) -> Res<()> {
        if self.reap()? {
            return Ok(());
        }
        let c = Command::new(exe)
            .args(args)
            .current_dir(exe.parent().ok_or("Нет папки компонента")?)
            .creation_flags(0x08000000)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(io)?;
        self.child = Some(c);
        std::thread::sleep(Duration::from_millis(180));
        if self.reap()? {
            Ok(())
        } else {
            Err(
                "Компонент завершился сразу после запуска. Проверьте журнал самого TG WS Proxy."
                    .into(),
            )
        }
    }
    pub fn stop(&mut self) -> Res<String> {
        if !self.reap()? {
            return Err(
                "Нет процесса, запущенного этим центром. Чужой процесс не останавливаем.".into(),
            );
        }
        let c = self.child.as_mut().unwrap();
        os::request_close(c.id());
        let until = Instant::now() + Duration::from_millis(1400);
        while c.try_wait().map_err(io)?.is_none() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(70));
        }
        if c.try_wait().map_err(io)?.is_none() {
            c.kill().map_err(io)?;
        }
        c.wait().map_err(io)?;
        self.child = None;
        Ok("Свой процесс прокси остановлен".into())
    }
}
impl Drop for Owner {
    fn drop(&mut self) {
        if self.child.is_some() {
            let _ = self.stop();
        }
    }
}
#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    digest: Option<String>,
}
fn verified_asset(release: Release) -> Res<(String, String, String)> {
    let a = release
        .assets
        .into_iter()
        .find(|a| a.name == EXE)
        .ok_or("Не найдена официальная сборка Windows x64")?;
    let t = &release.tag_name;
    if t.len() > 64
        || t.is_empty()
        || !t
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c))
    {
        return Err("Неизвестный тег релиза".into());
    }
    let expected = format!("https://github.com/Flowseal/tg-ws-proxy/releases/download/{t}/{EXE}");
    if a.browser_download_url != expected {
        return Err("Неофициальная ссылка на компонент".into());
    }
    let digest = a
        .digest
        .and_then(|s| s.strip_prefix("sha256:").map(str::to_owned))
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("У релиза нет проверяемой SHA-256; установка отменена")?;
    Ok((expected, digest.to_ascii_lowercase(), release.tag_name))
}
fn verify_and_stage<R: Read>(
    dir: &Path,
    mut input: R,
    expected: &str,
    max: u64,
) -> Res<tempfile::NamedTempFile> {
    let mut part = tempfile::NamedTempFile::new_in(dir).map_err(io)?;
    let mut hasher = Sha256::new();
    let mut b = [0u8; 65536];
    let mut total = 0;
    loop {
        let n = input.read(&mut b).map_err(io)?;
        if n == 0 {
            break;
        }
        total += n as u64;
        if total > max {
            return Err("Размер загрузки превысил лимит".into());
        }
        hasher.update(&b[..n]);
        part.write_all(&b[..n]).map_err(io)?;
    }
    if total == 0 || format!("{:x}", hasher.finalize()) != expected {
        return Err("SHA-256 не совпадает. Предыдущий файл не изменён.".into());
    }
    part.as_file().sync_all().map_err(io)?;
    Ok(part)
}
pub fn install(dir: &Path) -> Res<String> {
    fs::create_dir_all(dir).map_err(io)?;
    let client = reqwest::blocking::Client::builder()
        .user_agent("Zapret-Control-Center/0.4-preview")
        .timeout(Duration::from_secs(120))
        .connect_timeout(Duration::from_secs(8))
        .redirect(reqwest::redirect::Policy::custom(|a| {
            let u = a.url();
            let h = u.host_str().unwrap_or("");
            let allowed = matches!(
                h,
                "github.com"
                    | "api.github.com"
                    | "release-assets.githubusercontent.com"
                    | "objects.githubusercontent.com"
                    | "github-releases.githubusercontent.com"
            );
            if a.previous().len() < 5 && u.scheme() == "https" && allowed {
                a.follow()
            } else {
                a.error("Недопустимый адрес перенаправления")
            }
        }))
        .build()
        .map_err(|e| e.to_string())?;
    let api = client
        .get(API)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("GitHub не ответил: {}", e.without_url()))?;
    let mut json = vec![];
    api.take(2 * 1024 * 1024 + 1)
        .read_to_end(&mut json)
        .map_err(io)?;
    if json.len() > 2 * 1024 * 1024 {
        return Err("Слишком большой ответ GitHub".into());
    }
    let (url, digest, version) = verified_asset(
        serde_json::from_slice(&json).map_err(|_| "Неверный формат ответа GitHub")?,
    )?;
    let data = client
        .get(url)
        .send()
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("Не удалось получить файл: {}", e.without_url()))?;
    let tmp = verify_and_stage(dir, data, &digest, LIMIT)?;
    // Replacement is atomic (MoveFileExW/REPLACE_EXISTING); failure leaves old bytes intact.
    tmp.persist(dir.join(EXE)).map_err(|e| io(e.error))?;
    atomic_write(
        &dir.join("release.json"),
        &serde_json::to_vec_pretty(&serde_json::json!({"version":version,"sha256":digest}))
            .map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("EXE установлен и проверен, но версия не записана: {e}"))?;
    Ok(format!("TG WS Proxy {version} установлен и проверен"))
}
pub fn telegram_link(dir: &Path) -> Res<String> {
    let cfg: serde_json::Value = serde_json::from_slice(
        &read_bounded(&dir.join("TgWsProxy_data/config.json"), 128 * 1024)
            .map_err(|_| "Прокси ещё не создал конфиг. Сначала запустите его.")?,
    )
    .map_err(|_| "Неверный формат настроек прокси")?;
    let host = cfg["host"].as_str().unwrap_or("127.0.0.1");
    let host = match host {
        "0.0.0.0" | "::" | "localhost" => "127.0.0.1",
        other => other,
    };
    let ip = host
        .parse::<std::net::IpAddr>()
        .map_err(|_| "Некорректный адрес")?;
    let port = cfg["port"]
        .as_u64()
        .or_else(|| cfg["port"].as_str()?.parse().ok())
        .filter(|p| (1..=65535).contains(p))
        .ok_or("Некорректный порт")?;
    let secret = cfg["secret"]
        .as_str()
        .filter(|s| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("Секрет TG WS Proxy не настроен")?;
    let mut url = reqwest::Url::parse("tg://proxy").unwrap();
    url.query_pairs_mut()
        .append_pair("server", &ip.to_string())
        .append_pair("port", &port.to_string())
        .append_pair("secret", &format!("dd{secret}"));
    Ok(url.to_string())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bad_digest_leaves_prior_bytes() {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join(EXE), b"original").unwrap();
        assert!(verify_and_stage(d.path(), &b"bad"[..], &"0".repeat(64), 100).is_err());
        assert_eq!(fs::read(d.path().join(EXE)).unwrap(), b"original");
        assert_eq!(fs::read_dir(d.path()).unwrap().count(), 1);
    }
    #[test]
    fn valid_digest_and_size() {
        let d = tempfile::tempdir().unwrap();
        let sum = format!("{:x}", Sha256::digest(b"fixture"));
        assert!(verify_and_stage(d.path(), &b"fixture"[..], &sum, 6).is_err());
        let f = verify_and_stage(d.path(), &b"fixture"[..], &sum, 7).unwrap();
        assert_eq!(fs::read(f.path()).unwrap(), b"fixture")
    }
    #[test]
    fn needs_exact_official_asset_and_digest() {
        let mk = |url: &str, dig: Option<String>| Release {
            tag_name: "v1.2".into(),
            assets: vec![Asset {
                name: EXE.into(),
                browser_download_url: url.into(),
                digest: dig,
            }],
        };
        let url = format!("https://github.com/Flowseal/tg-ws-proxy/releases/download/v1.2/{EXE}");
        let dig = Some(format!("sha256:{}", "a".repeat(64)));
        assert!(verified_asset(mk(&url, dig.clone())).is_ok());
        assert!(verified_asset(mk(&url, None)).is_err());
        assert!(verified_asset(mk("https://example.org/a", dig)).is_err());
    }
    #[test]
    fn custom_protocol_does_not_log_secret() {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir(d.path().join("TgWsProxy_data")).unwrap();
        let f = d.path().join("TgWsProxy_data/config.json");
        fs::write(
            &f,
            br#"{"port":"1080","host":"0.0.0.0","secret":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}"#,
        )
        .unwrap();
        let u = telegram_link(d.path()).unwrap();
        assert!(u.starts_with("tg://proxy?server=127.0.0.1&port=1080&secret=dd"));
        fs::write(f, br#"{"port":123456}"#).unwrap();
        assert!(telegram_link(d.path()).is_err());
    }
    #[test]
    #[ignore = "harmless subprocess used by owner-lifecycle integration test"]
    fn sleeping_child() {
        std::thread::sleep(Duration::from_secs(40));
    }
    #[test]
    fn owned_process_external_process_and_duplicate_start() {
        let d = tempfile::tempdir().unwrap();
        let e = d.path().join(EXE);
        fs::copy(std::env::current_exe().unwrap(), &e).unwrap();
        let args = ["--exact", "proxy::tests::sleeping_child", "--ignored"];
        let mut owner = Owner::default();
        owner.spawn(&e, &args).unwrap();
        let pid = owner.child.as_ref().unwrap().id();
        assert_eq!(os::find_process(&e), Found::Same);
        assert_eq!(owner.status(d.path(), false).kind, "running");
        owner.spawn(&e, &args).unwrap();
        assert_eq!(owner.child.as_ref().unwrap().id(), pid);
        let mut observer = Owner::default();
        assert_eq!(observer.status(d.path(), false).kind, "external");
        assert!(observer.stop().is_err());
        assert_eq!(owner.status(d.path(), false).kind, "running");
        owner.stop().unwrap();
        assert_eq!(os::find_process(&e), Found::None);
    }
}
