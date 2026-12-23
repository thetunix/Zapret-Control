use crate::model::{atomic_write, io, read_bounded, Res};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};
#[derive(Serialize)]
pub struct ListDocument {
    pub text: String,
    pub revision: String,
}
fn hash(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}
fn file(root: &Path) -> Res<PathBuf> {
    let p = dunce::canonicalize(root).map_err(io)?;
    let d = p.join("lists");
    if fs::symlink_metadata(&d).map_err(io)?.file_attributes() & 0x400 != 0 || !d.is_dir() {
        return Err("Каталог списков должен быть обычной папкой внутри пакета".into());
    }
    let f = d.join("list-general-user.txt");
    if let Ok(m) = fs::symlink_metadata(&f) {
        if !m.is_file() || m.file_attributes() & 0x400 != 0 {
            return Err("Ссылки на внешние файлы не редактируются".into());
        }
    }
    Ok(f)
}
fn bytes(p: &Path) -> Res<Vec<u8>> {
    if p.exists() {
        read_bounded(p, 1024 * 1024)
    } else {
        Ok(Vec::new())
    }
}
pub fn load(root: &Path) -> Res<ListDocument> {
    let b = bytes(&file(root)?)?;
    let text = std::str::from_utf8(&b)
        .map_err(|_| "Список не в UTF-8. Исходный файл не изменён.")?
        .trim_start_matches('\u{feff}')
        .to_owned();
    Ok(ListDocument {
        text,
        revision: hash(&b),
    })
}
pub fn save(root: &Path, text: &str, expected: &str, backup_root: &Path) -> Res<String> {
    if text.len() > 1024 * 1024 || text.contains('\0') {
        return Err("Недопустимый размер или формат списка".into());
    }
    for (line_no, line) in text.lines().enumerate() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') || l.starts_with(';') {
            continue;
        }
        let domain = l
            .split('#')
            .next()
            .unwrap_or("")
            .trim()
            .trim_start_matches("*.")
            .trim_end_matches('.');
        if domain.is_empty()
            || domain.len() > 253
            || domain.split('.').any(|s| {
                s.is_empty()
                    || s.len() > 63
                    || s.starts_with('-')
                    || s.ends_with('-')
                    || !s
                        .chars()
                        .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
            })
        {
            return Err(format!(
                "Строка {}: укажите домен без URL, порта или пути",
                line_no + 1
            ));
        }
    }
    let f = file(root)?;
    let old = bytes(&f)?;
    let actual = hash(&old);
    if expected != actual {
        return Err(
            "Список уже изменён другим приложением. Загрузите его заново; ничего не записано."
                .into(),
        );
    }
    let mut body = text
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\n', "\r\n");
    if !body.is_empty() && !body.ends_with("\r\n") {
        body += "\r\n";
    }
    if !old.is_empty() {
        atomic_write(
            &backup_root.join(format!("list-general-user.{}.txt", &actual[..20])),
            &old,
        )?;
    }
    let mut out = if old.starts_with(&[0xef, 0xbb, 0xbf]) {
        vec![0xef, 0xbb, 0xbf]
    } else {
        Vec::new()
    };
    out.extend_from_slice(body.as_bytes());
    atomic_write(&f, &out)?;
    Ok("Список сохранён; предыдущая версия в резервных копиях".into())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_lost_update_or_external_change() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path().join("пакет");
        fs::create_dir_all(r.join("lists")).unwrap();
        let f = r.join("lists/list-general-user.txt");
        fs::write(&f, b"old.example\r\n").unwrap();
        let doc = load(&r).unwrap();
        fs::write(&f, b"external.example").unwrap();
        assert!(save(&r, "new.example", &doc.revision, d.path()).is_err());
        assert_eq!(fs::read(&f).unwrap(), b"external.example");
        let doc = load(&r).unwrap();
        assert!(save(&r, "https://wrong.test", &doc.revision, d.path()).is_err());
        save(&r, "новый.рф\n# note", &doc.revision, d.path()).unwrap();
        assert!(load(&r).unwrap().text.contains("новый.рф\r\n"));
    }
}
