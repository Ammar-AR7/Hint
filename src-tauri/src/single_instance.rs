use std::time::Duration;

#[cfg(target_os = "windows")]
use std::io::Write;

pub const SINGLE_INSTANCE_MUTEX_NAME: &str = r"Local\HintDesktopSingleInstanceMutex";
pub const ACTIVATION_PIPE_NAME: &str = r"\\.\pipe\HintUiActivate";

pub struct SingleInstanceGuard {
    #[cfg(target_os = "windows")]
    handle: windows::Win32::Foundation::HANDLE,
}

#[cfg(target_os = "windows")]
unsafe impl Send for SingleInstanceGuard {}
#[cfg(target_os = "windows")]
unsafe impl Sync for SingleInstanceGuard {}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        #[cfg(target_os = "windows")]
        unsafe {
            if !self.handle.is_invalid() {
                let _ = windows::Win32::Foundation::CloseHandle(self.handle);
            }
        }
    }
}

pub enum SingleInstanceOutcome {
    Primary(SingleInstanceGuard),
    ActivatedExisting,
}

#[cfg(target_os = "windows")]
fn try_send_show_pipe(pipe_name: &str) -> bool {
    const ERROR_PIPE_BUSY_CODE: i32 = 231;

    for _ in 0..10 {
        match std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(pipe_name)
        {
            Ok(mut pipe) => {
                if pipe.write_all(b"SHOW\n").is_ok() {
                    let _ = pipe.flush();
                    return true;
                }
            }
            Err(err) => {
                let retryable = matches!(
                    err.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::WouldBlock
                ) || err.raw_os_error() == Some(ERROR_PIPE_BUSY_CODE);
                if !retryable {
                    break;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

#[cfg(target_os = "windows")]
fn focus_existing_hint_window() {
    use windows::core::w;
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE,
    };

    unsafe {
        if let Ok(hwnd) = FindWindowW(None, w!("Hint")) {
            if !hwnd.is_invalid() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(hwnd);
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn resolve_create_mutex_error(
    err_hresult: windows::core::HRESULT,
    pipe_name: &str,
    minimize_requested: bool,
) -> SingleInstanceOutcome {
    use windows::Win32::Foundation::ERROR_ACCESS_DENIED;

    let is_access_denied = err_hresult == ERROR_ACCESS_DENIED.to_hresult();
    let pipe_activated = if !minimize_requested {
        try_send_show_pipe(pipe_name)
    } else {
        false
    };

    if is_access_denied || pipe_activated {
        if !minimize_requested && !pipe_activated {
            focus_existing_hint_window();
        }
        SingleInstanceOutcome::ActivatedExisting
    } else {
        SingleInstanceOutcome::Primary(SingleInstanceGuard {
            handle: windows::Win32::Foundation::HANDLE::default(),
        })
    }
}

#[cfg(target_os = "windows")]
pub fn acquire_or_activate_with(
    mutex_name: &str,
    pipe_name: &str,
    minimize_requested: bool,
) -> SingleInstanceOutcome {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;

    let wide: Vec<u16> = mutex_name.encode_utf16().chain(std::iter::once(0)).collect();
    let create_res = unsafe { CreateMutexW(None, false, PCWSTR(wide.as_ptr())) };
    let last_err = unsafe { GetLastError() };

    match create_res {
        Ok(handle) => {
            if last_err == ERROR_ALREADY_EXISTS {
                unsafe {
                    let _ = CloseHandle(handle);
                }
                if !minimize_requested && !try_send_show_pipe(pipe_name) {
                    focus_existing_hint_window();
                }
                SingleInstanceOutcome::ActivatedExisting
            } else {
                SingleInstanceOutcome::Primary(SingleInstanceGuard { handle })
            }
        }
        Err(err) => resolve_create_mutex_error(err.code(), pipe_name, minimize_requested),
    }
}

#[cfg(not(target_os = "windows"))]
pub fn acquire_or_activate_with(
    _mutex_name: &str,
    _pipe_name: &str,
    _minimize_requested: bool,
) -> SingleInstanceOutcome {
    SingleInstanceOutcome::Primary(SingleInstanceGuard {})
}

pub fn acquire_or_activate(minimize_requested: bool) -> SingleInstanceOutcome {
    acquire_or_activate_with(
        SINGLE_INSTANCE_MUTEX_NAME,
        ACTIVATION_PIPE_NAME,
        minimize_requested,
    )
}

#[cfg(target_os = "windows")]
pub async fn run_activation_server<F>(pipe_name: String, on_activate: F)
where
    F: Fn() + Send + Sync + 'static,
{
    use std::sync::Arc;
    use tokio::io::AsyncReadExt;
    use tokio::net::windows::named_pipe::ServerOptions;

    let cb = Arc::new(on_activate);
    let mut first = true;

    loop {
        let server = if first {
            first = false;
            ServerOptions::new()
                .first_pipe_instance(true)
                .reject_remote_clients(true)
                .create(&pipe_name)
        } else {
            ServerOptions::new()
                .reject_remote_clients(true)
                .create(&pipe_name)
        };

        let mut pipe = match server {
            Ok(p) => p,
            Err(_) => {
                tokio::time::sleep(Duration::from_millis(200)).await;
                continue;
            }
        };

        if pipe.connect().await.is_err() {
            continue;
        }

        let cb_clone = cb.clone();
        tauri::async_runtime::spawn(async move {
            let mut buf = [0u8; 64];
            if let Ok(Ok(n)) =
                tokio::time::timeout(Duration::from_secs(2), pipe.read(&mut buf)).await
            {
                if n > 0 {
                    let msg = String::from_utf8_lossy(&buf[..n]);
                    if msg.trim().eq_ignore_ascii_case("SHOW") {
                        cb_clone();
                    }
                }
            }
        });
    }
}

#[cfg(target_os = "windows")]
pub fn spawn_activation_listener(app: tauri::AppHandle) {
    tauri::async_runtime::spawn(run_activation_server(
        ACTIVATION_PIPE_NAME.to_string(),
        move || {
            crate::window_mgr::show_main_window(&app);
        },
    ));
}

#[cfg(not(target_os = "windows"))]
pub fn spawn_activation_listener(_app: tauri::AppHandle) {}
