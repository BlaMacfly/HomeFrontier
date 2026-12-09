//! Intercepte Alt+F4 globalement : le jeu capte le premier plan, alors que le launcher
//! attend en arrière-plan et doit tout de même arrêter le jeu et les services.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc::Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use std::{fs::OpenOptions, io::Write, path::{Path, PathBuf}};

use crate::orchestrator::{Command, SharedRef, State};
use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, KBDLLHOOKSTRUCT, LLKHF_ALTDOWN, MSG, PeekMessageW,
    SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN,
    WM_SYSKEYUP,
};

struct HookState {
    shared: SharedRef,
    tx: Sender<Command>,
}

static HOOK_STATE: OnceLock<Mutex<Option<HookState>>> = OnceLock::new();
static ALT_F4_TRIGGERED: AtomicBool = AtomicBool::new(false);

fn log_status(shared: &SharedRef, log_path: &Path, message: impl AsRef<str>) {
    let line = format!("[{}] {}", crate::util::timestamp(), message.as_ref());
    if let Ok(mut state) = shared.lock() {
        state.log.push(line.clone());
    }
    if let Some(parent) = log_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(log_path) {
        let _ = writeln!(file, "{line}");
    }
}

unsafe extern "system" fn keyboard_proc(
    code: i32,
    message: windows_sys::Win32::Foundation::WPARAM,
    data: windows_sys::Win32::Foundation::LPARAM,
) -> windows_sys::Win32::Foundation::LRESULT {
    if code >= 0 {
        let msg = message as u32;
        let key = unsafe { &*(data as *const KBDLLHOOKSTRUCT) };
        if (msg == WM_SYSKEYUP || msg == WM_KEYUP) && key.vkCode == 0x73 {
            ALT_F4_TRIGGERED.store(false, Ordering::Relaxed);
        } else if (msg == WM_SYSKEYDOWN || msg == WM_KEYDOWN)
            && key.vkCode == 0x73
            && key.flags & LLKHF_ALTDOWN != 0
        {
            if let Some(lock) = HOOK_STATE.get() {
                if let Ok(state) = lock.lock() {
                    if let Some(state) = state.as_ref() {
                        let close_context = if let Ok(mut shared) = state.shared.lock() {
                            if matches!(shared.state.as_ref(), Some(State::Playing)) {
                                shared.shutdown_requested = true;
                                Some(shared.ui_context.clone())
                            } else {
                                None
                            }
                        } else {
                            None
                        };
                        if let Some(context) = close_context {
                            if let Some(context) = context {
                                context.send_viewport_cmd(eframe::egui::ViewportCommand::Close);
                            }
                            if !ALT_F4_TRIGGERED.swap(true, Ordering::Relaxed) {
                                let _ = state.tx.send(Command::Shutdown);
                            }
                            // Évite qu'un Alt+F4 intercepté par le jeu ne laisse le launcher ouvert.
                            return 1;
                        }
                    }
                }
            }
        }
    }
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, message, data) }
}

pub fn start(shared: SharedRef, tx: Sender<Command>, log_path: PathBuf) -> (Arc<AtomicBool>, JoinHandle<()>) {
    let running = Arc::new(AtomicBool::new(true));
    let keep_running = running.clone();
    let state = HOOK_STATE.get_or_init(|| Mutex::new(None));
    *state.lock().unwrap_or_else(|e| e.into_inner()) = Some(HookState { shared: shared.clone(), tx });
    let thread = thread::spawn(move || {
        // Pour un crochet global (thread_id = 0), Windows attend un module hôte. Le callback
        // WH_KEYBOARD_LL est rappelé dans le thread qui l'a installé; il n'est pas injecté dans le jeu.
        let module = unsafe { GetModuleHandleW(std::ptr::null()) };
        let hook = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), module, 0) };
        if hook.is_null() {
            let error = unsafe { GetLastError() };
            log_status(&shared, &log_path, format!("Interception globale d'Alt+F4 indisponible (erreur Windows {error})"));
            return;
        }
        log_status(&shared, &log_path, "Interception globale d'Alt+F4 installée");
        let mut message: MSG = unsafe { std::mem::zeroed() };
        while keep_running.load(Ordering::Relaxed) {
            while unsafe { PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, 1) } != 0 {
                unsafe { DispatchMessageW(&message) };
            }
            thread::sleep(Duration::from_millis(10));
        }
        unsafe { UnhookWindowsHookEx(hook) };
        ALT_F4_TRIGGERED.store(false, Ordering::Relaxed);
        if let Some(lock) = HOOK_STATE.get() {
            if let Ok(mut state) = lock.lock() {
                *state = None;
            }
        }
    });
    (running, thread)
}
