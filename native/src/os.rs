use crate::model::Res;
use serde::Serialize;
use std::{
    ffi::OsString,
    io,
    mem::{size_of, zeroed},
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    ptr::null,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM},
    System::{
        Diagnostics::ToolHelp::*,
        Services::*,
        Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION},
    },
    UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, PostMessageW, WM_CLOSE},
};
struct H(HANDLE);
impl Drop for H {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
struct Sc(SC_HANDLE);
impl Drop for Sc {
    fn drop(&mut self) {
        unsafe {
            CloseServiceHandle(self.0);
        }
    }
}
#[derive(Clone, Debug, Serialize)]
pub struct Service {
    pub kind: &'static str,
    pub detail: String,
}
impl Service {
    pub fn test() -> Self {
        Self {
            kind: "missing",
            detail: "Тестовый профиль: служба Windows не опрашивается".into(),
        }
    }
}
fn canon(p: &Path) -> String {
    dunce::canonicalize(p)
        .unwrap_or_else(|_| p.to_owned())
        .to_string_lossy()
        .to_lowercase()
}
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Found {
    None,
    Same,
    Other,
    Unknown,
}
pub fn find_process(exe: &Path) -> Found {
    unsafe {
        let Some(name) = exe.file_name().and_then(|s| s.to_str()) else {
            return Found::Unknown;
        };
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return Found::Unknown;
        }
        let snap = H(snap);
        let mut entry: PROCESSENTRY32W = zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap.0, &mut entry) == 0 {
            return Found::Unknown;
        }
        let want = canon(exe);
        let mut found = Found::None;
        loop {
            let n = entry
                .szExeFile
                .iter()
                .position(|u| *u == 0)
                .unwrap_or(entry.szExeFile.len());
            if String::from_utf16_lossy(&entry.szExeFile[..n]).eq_ignore_ascii_case(name) {
                let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, entry.th32ProcessID);
                if h.is_null() {
                    found = Found::Unknown;
                } else {
                    let h = H(h);
                    let mut b = vec![0u16; 32768];
                    let mut len = b.len() as u32;
                    if QueryFullProcessImageNameW(h.0, 0, b.as_mut_ptr(), &mut len) == 0 {
                        found = Found::Unknown;
                    } else {
                        let path = PathBuf::from(OsString::from_wide(&b[..len as usize]));
                        if canon(&path) == want {
                            return Found::Same;
                        }
                        if found != Found::Unknown {
                            found = Found::Other;
                        }
                    }
                }
            }
            if Process32NextW(snap.0, &mut entry) == 0 {
                if GetLastError() != 18 {
                    return Found::Unknown;
                }
                break;
            }
        }
        found
    }
}
pub fn request_close(pid: u32) {
    unsafe extern "system" fn cb(h: HWND, p: LPARAM) -> i32 {
        let mut target = 0;
        unsafe {
            GetWindowThreadProcessId(h, &mut target);
            if target == p as u32 {
                PostMessageW(h, WM_CLOSE, 0, 0);
            }
        }
        1
    }
    unsafe {
        EnumWindows(Some(cb), pid as LPARAM);
    }
}
fn open_service(access: u32) -> Result<Sc, i32> {
    unsafe {
        let mgr = OpenSCManagerW(null(), null(), SC_MANAGER_CONNECT);
        if mgr.is_null() {
            return Err(io::Error::last_os_error().raw_os_error().unwrap_or(-1));
        }
        let mgr = Sc(mgr);
        let name = "zapret\0".encode_utf16().collect::<Vec<_>>();
        let raw = OpenServiceW(mgr.0, name.as_ptr(), access);
        if raw.is_null() {
            Err(io::Error::last_os_error().raw_os_error().unwrap_or(-1))
        } else {
            Ok(Sc(raw))
        }
    }
}
fn query(s: &Sc) -> Result<u32, i32> {
    unsafe {
        let mut b: SERVICE_STATUS_PROCESS = zeroed();
        let mut n = 0;
        if QueryServiceStatusEx(
            s.0,
            SC_STATUS_PROCESS_INFO,
            &mut b as *mut _ as *mut u8,
            size_of::<SERVICE_STATUS_PROCESS>() as u32,
            &mut n,
        ) == 0
        {
            return Err(io::Error::last_os_error().raw_os_error().unwrap_or(-1));
        }
        Ok(b.dwCurrentState)
    }
}
fn message(code: i32) -> String {
    match code{5=>"Недостаточно прав для управления службой. Используйте обычный запрос UAC в классическом центре.".into(),1060=>"Служба zapret не установлена.".into(),1058=>"Служба отключена в Windows.".into(),_=>format!("Ошибка Windows {code}: {}",io::Error::from_raw_os_error(code))}
}
pub fn service() -> Service {
    match open_service(SERVICE_QUERY_STATUS).and_then(|s| query(&s)) {
        Ok(SERVICE_RUNNING) => Service {
            kind: "running",
            detail: "Служба zapret запущена".into(),
        },
        Ok(SERVICE_STOPPED) => Service {
            kind: "stopped",
            detail: "Служба установлена и остановлена".into(),
        },
        Ok(_) => Service {
            kind: "pending",
            detail: "Меняется состояние службы".into(),
        },
        Err(c) => Service {
            kind: match c {
                1060 => "missing",
                5 => "denied",
                _ => "unknown",
            },
            detail: message(c),
        },
    }
}
pub fn set_service(start: bool) -> Res<String> {
    let s = open_service(SERVICE_QUERY_STATUS | if start { SERVICE_START } else { SERVICE_STOP })
        .map_err(message)?;
    let goal = if start {
        SERVICE_RUNNING
    } else {
        SERVICE_STOPPED
    };
    if query(&s).map_err(message)? == goal {
        return Ok("Служба уже в нужном состоянии".into());
    }
    let ok = unsafe {
        if start {
            StartServiceW(s.0, 0, null())
        } else {
            let mut status = zeroed();
            ControlService(s.0, SERVICE_CONTROL_STOP, &mut status)
        }
    };
    if ok == 0 {
        let c = io::Error::last_os_error().raw_os_error().unwrap_or(-1);
        if !(start && c == 1056 || !start && c == 1062) {
            return Err(message(c));
        }
    }
    let until = Instant::now() + Duration::from_secs(8);
    loop {
        let state = query(&s).map_err(message)?;
        if state == goal {
            return Ok(if start {
                "Служба запущена"
            } else {
                "Служба остановлена"
            }
            .into());
        }
        if start && state == SERVICE_STOPPED {
            return Err(
                "Служба остановилась при запуске. Проверьте конфигурацию в классическом центре."
                    .into(),
            );
        }
        if Instant::now() >= until {
            return Err("Windows не подтвердила состояние за 8 с. Обновите статус.".into());
        }
        std::thread::sleep(Duration::from_millis(150));
    }
}
