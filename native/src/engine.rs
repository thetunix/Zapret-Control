//! Launches an existing user-selected package, without executing a batch interpreter,
//! rewriting network strategies or touching system service configuration.
use crate::{
    model::{io, read_bounded, Res},
    os::{self, Found},
};
use serde::Serialize;
use std::{
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
pub fn safe_profile(s: &str) -> bool {
    let l = s.to_ascii_lowercase();
    s.len() <= 255
        && !s.contains(['\\', '/', ':', '\0'])
        && l.starts_with("general")
        && l.ends_with(".bat")
}
fn split(source: &str) -> Res<Vec<String>> {
    let mut a = vec![];
    let mut s = String::new();
    let mut quoted = false;
    let mut formed = false;
    let mut it = source.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' => {
                quoted = !quoted;
                formed = true
            }
            '^' if matches!(it.peek(), Some('!') | Some('"')) => {
                s.push(it.next().unwrap());
                formed = true;
            }
            c if c.is_whitespace() && !quoted => {
                if formed {
                    a.push(std::mem::take(&mut s));
                    formed = false;
                }
            }
            _ => {
                s.push(c);
                formed = true;
            }
        }
    }
    if quoted {
        return Err("В профиле не закрыты кавычки".into());
    }
    if formed {
        a.push(s)
    }
    Ok(a)
}
fn swap_ascii(hay: &str, needle: &str, repl: &str) -> String {
    let lowered = hay.to_ascii_lowercase();
    let find = needle.to_ascii_lowercase();
    let mut out = String::new();
    let mut pos = 0;
    while let Some(i) = lowered[pos..].find(&find) {
        out.push_str(&hay[pos..pos + i]);
        out.push_str(repl);
        pos += i + find.len();
    }
    out.push_str(&hay[pos..]);
    out
}
fn game(root: &Path) -> (&'static str, &'static str, &'static str) {
    let val = read_bounded(&root.join("utils/game_filter.enabled"), 1024)
        .ok()
        .map(|b| String::from_utf8_lossy(&b).trim().to_ascii_lowercase())
        .unwrap_or_default();
    match val.trim_start_matches("mode=") {
        "all" => ("1024-65535", "1024-65535", "1024-65535"),
        "tcp" => ("1024-65535", "1024-65535", "12"),
        "udp" => ("1024-65535", "12", "1024-65535"),
        _ => ("12", "12", "12"),
    }
}
pub fn parse(root: &Path, name: &str) -> Res<(PathBuf, Vec<String>)> {
    if !safe_profile(name) {
        return Err("Выберите general*.bat из корня пакета".into());
    }
    let file = root.join(name);
    if !file.is_file()
        || dunce::canonicalize(file.parent().ok_or("Недопустимый путь")?).map_err(io)?
            != dunce::canonicalize(root).map_err(io)?
    {
        return Err("Профиль не найден".into());
    }
    let target = dunce::canonicalize(&file).map_err(io)?;
    if target.parent() != Some(dunce::canonicalize(root).map_err(io)?.as_path()) {
        return Err("Внешние ссылки на профили не запускаются".into());
    }
    let b = read_bounded(&file, 256 * 1024)?;
    let src = String::from_utf8_lossy(&b);
    let mut lines = src.lines();
    let mut tokens = None;
    while let Some(l) = lines.next() {
        let l = l.trim().trim_start_matches('@');
        let low = l.to_ascii_lowercase();
        if !(low.starts_with("start ") || low.starts_with("start\t"))
            || !(low.contains("winws.exe") || low.contains("winws2.exe"))
        {
            continue;
        }
        let mut cmd = String::from(l);
        while cmd.trim_end().ends_with('^') {
            let next = lines.next().ok_or("Оборванная строка профиля")?.trim();
            cmd.truncate(cmd.trim_end().len() - 1);
            cmd.push(' ');
            cmd.push_str(next);
        }
        tokens = Some(split(&cmd)?);
        break;
    }
    let ts = tokens.ok_or("В профиле нет поддерживаемого запуска winws")?;
    let (idx, engine) = ts
        .iter()
        .enumerate()
        .find_map(|(i, arg)| {
            let l = arg.replace('/', "\\").to_ascii_lowercase();
            for n in ["winws.exe", "winws2.exe"] {
                for prefix in ["", "%bin%", "%~dp0bin\\", "%~dp0exe\\"] {
                    if l == format!("{prefix}{n}") {
                        return Some((i, n));
                    }
                }
            }
            None
        })
        .ok_or("Неподдерживаемый путь к движку в профиле. Откройте его в классическом центре.")?;
    let bin = ["bin", "exe", ""]
        .iter()
        .map(|d| root.join(d).join(engine))
        .find(|x| x.is_file())
        .ok_or(format!("Для профиля требуется {engine}"))?;
    let rootpath = dunce::canonicalize(root).map_err(io)?;
    let image = dunce::canonicalize(&bin).map_err(io)?;
    if !image.starts_with(&rootpath) {
        return Err("Движок не принадлежит выбранному пакету".into());
    }
    let slash = |p: &Path| format!("{}\\", p.to_string_lossy().trim_end_matches(['\\', '/']));
    let (g, t, u) = game(root);
    let subs = [
        ("%~dp0", slash(&rootpath)),
        ("%BIN%", slash(image.parent().unwrap())),
        ("%LISTS%", slash(&rootpath.join("lists"))),
        ("%LUA%", slash(&rootpath.join("lua"))),
        ("%GameFilter%", g.into()),
        ("%GameFilterTCP%", t.into()),
        ("%GameFilterUDP%", u.into()),
    ];
    let mut args = vec![];
    for v in &ts[idx + 1..] {
        if v.contains('\0') || matches!(v.as_str(), "|" | "||" | "&" | "&&" | ">" | ">>") {
            return Err("Командные цепочки не выполняются".into());
        }
        let mut a = v.clone();
        for (k, v) in &subs {
            a = swap_ascii(&a, k, v);
        }
        if a.contains('%') {
            return Err(
                "Для динамических переменных этого профиля нужен классический центр.".into(),
            );
        }
        args.push(a);
    }
    if args.is_empty() {
        return Err("В профиле нет настроек движка".into());
    }
    Ok((image, args))
}
#[derive(Default)]
pub struct Engine {
    child: Option<Child>,
    name: Option<String>,
}
#[derive(Serialize, Clone, Debug)]
pub struct State {
    pub kind: &'static str,
    pub profile: Option<String>,
}
impl Engine {
    fn reap(&mut self) -> Res<bool> {
        if let Some(c) = &mut self.child {
            if c.try_wait().map_err(io)?.is_none() {
                return Ok(true);
            }
            self.child = None;
            self.name = None;
        }
        Ok(false)
    }
    pub fn status(&mut self, isolated: bool) -> State {
        let kind = match self.reap() {
            Ok(true) => "running",
            Err(_) => "unknown",
            _ => {
                if isolated {
                    "stopped"
                } else {
                    let states = [
                        os::find_process(Path::new("winws.exe")),
                        os::find_process(Path::new("winws2.exe")),
                    ];
                    if states
                        .iter()
                        .any(|s| matches!(s, Found::Same | Found::Other))
                    {
                        "external"
                    } else if states.contains(&Found::Unknown) {
                        "unknown"
                    } else {
                        "stopped"
                    }
                }
            }
        };
        State {
            kind,
            profile: self.name.clone(),
        }
    }
    pub fn start(&mut self, root: &Path, name: &str, isolated: bool) -> Res<String> {
        if isolated {
            return Err("Изолированный просмотр: движок не запускается".into());
        }
        if self.status(false).kind != "stopped" {
            return Err("Другой экземпляр уже работает либо недоступна проверка процессов".into());
        }
        if !matches!(os::service().kind, "missing" | "stopped") {
            return Err(
                "Сначала проверьте состояние службы zapret; она может управлять другим процессом."
                    .into(),
            );
        }
        let (exe, args) = parse(root, name)?;
        let bin = exe.parent().unwrap();
        for dep in ["WinDivert.dll", "WinDivert64.sys"] {
            if !bin.join(dep).is_file() {
                return Err(format!("В пакете не найден {dep}. Движок не запущен."));
            }
        }
        if exe.file_name().unwrap().eq_ignore_ascii_case("winws2.exe")
            && !bin.join("cygwin1.dll").exists()
        {
            return Err("Неполный пакет: нет cygwin1.dll".into());
        }
        let c=Command::new(&exe).args(args).current_dir(bin).creation_flags(0x08000000).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e|if e.raw_os_error()==Some(740){"Движок требует прав администратора. Используйте установленную службу либо запустите центр от администратора.".into()}else{io(e)})?;
        self.child = Some(c);
        self.name = Some(name.into());
        std::thread::sleep(Duration::from_millis(450));
        if !self.reap()? {
            return Err("Движок завершился при запуске. Проверьте драйвер, права и диагностические сообщения классического центра.".into());
        }
        Ok(format!("Профиль {name} запущен"))
    }
    pub fn stop(&mut self) -> Res<String> {
        if !self.reap()? {
            return Err("Чужие процессы не останавливаем".into());
        }
        let c = self.child.as_mut().unwrap();
        os::request_close(c.id());
        let until = Instant::now() + Duration::from_millis(800);
        while c.try_wait().map_err(io)?.is_none() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(60))
        }
        if c.try_wait().map_err(io)?.is_none() {
            c.kill().map_err(io)?
        }
        c.wait().map_err(io)?;
        self.child = None;
        self.name = None;
        Ok("Свой процесс движка остановлен".into())
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        if self.child.is_some() {
            let _ = self.stop();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn arbitrary_shell_is_never_run() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("пакет с пробелами");
        fs::create_dir_all(p.join("bin")).unwrap();
        fs::write(p.join("bin/winws.exe"), b"inert fixture").unwrap();
        fs::write(p.join("general.bat"),"@echo off\nrem winws.exe\nstart \"label\" /min \"%BIN%winws.exe\" --list=\"%LISTS%test.txt\" ^\r\n --transparent --number=%GameFilterTCP%").unwrap();
        let (_, a) = parse(&p, "general.bat").unwrap();
        assert_eq!(a.len(), 3);
        assert!(a[0].ends_with("пакет с пробелами\\lists\\test.txt"));
        assert_eq!(a[2], "--number=12");
        assert!(parse(&p, "../escape.bat").is_err());
    }
    #[test]
    fn reject_unknown_tokens_and_unclosed_quotes() {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir(d.path().join("bin")).unwrap();
        fs::write(d.path().join("bin/winws.exe"), b"fixture").unwrap();
        fs::write(
            d.path().join("general.bat"),
            "start \"\" \"%BIN%winws.exe\" %missing%",
        )
        .unwrap();
        assert!(parse(d.path(), "general.bat").is_err());
        assert!(split("bad \"open").is_err());
    }
    #[test]
    fn packaged_profiles_parse_without_executing_them() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("zapret");
        let d = tempfile::tempdir().unwrap();
        fs::create_dir(d.path().join("bin")).unwrap();
        fs::write(d.path().join("bin/winws.exe"), b"not an executable").unwrap();
        let mut count = 0;
        for f in fs::read_dir(root).unwrap().flatten() {
            let name = f.file_name().to_string_lossy().to_string();
            if safe_profile(&name) {
                fs::copy(f.path(), d.path().join(&name)).unwrap();
                parse(d.path(), &name).unwrap_or_else(|e| panic!("{name}: {e}"));
                count += 1;
            }
        }
        assert!(count >= 15);
    }
}
