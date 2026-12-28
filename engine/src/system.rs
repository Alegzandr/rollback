//! What the engine asks of Windows, outside OBS.

use std::{
    ffi::c_void,
    io::Read,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};

use anyhow::{Context, Result, ensure};
use windows::{
    Win32::{
        Foundation::{CloseHandle, RECT},
        Graphics::{
            Dxgi::{CreateDXGIFactory1, IDXGIFactory1},
            Gdi::{
                DEVMODEW, ENUM_CURRENT_SETTINGS, ENUM_DISPLAY_SETTINGS_MODE, ENUM_REGISTRY_SETTINGS,
                EnumDisplaySettingsW, GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MONITORINFOEXW,
                MonitorFromPoint, MonitorFromWindow,
            },
        },
        Storage::FileSystem::GetDiskFreeSpaceExW,
        System::{
            Com::CoTaskMemFree,
            Console::{CTRL_CLOSE_EVENT, GetConsoleProcessList, SetConsoleCtrlHandler},
            Diagnostics::{
                Debug::MessageBeep,
                ToolHelp::{
                    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
                },
            },
            Registry::{
                HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW,
                RegSetKeyValueW,
            },
            SystemInformation::{GetTickCount, GlobalMemoryStatusEx, MEMORYSTATUSEX},
            Threading::{
                OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
            },
        },
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
            Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
            Shell::{
                FOLDERID_LocalAppData, FOLDERID_Videos, KF_FLAG_DEFAULT, QUNS_NOT_PRESENT,
                QUNS_RUNNING_D3D_FULL_SCREEN, SHGetKnownFolderPath, SHQueryUserNotificationState,
            },
            WindowsAndMessaging::{
                GetClassNameW, GetForegroundWindow, GetSystemMetrics, GetWindowRect, GetWindowTextW,
                GetWindowThreadProcessId, MB_ICONASTERISK, MB_ICONHAND, SM_CMONITORS,
            },
        },
    },
    core::{BOOL, GUID, HSTRING, PCWSTR, PWSTR, w},
};

use crate::args::BACKGROUND;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Screen {
    /// Windows name, such as `\\.\DISPLAY1`. OBS's display capture accepts it.
    pub device: String,
    /// Size of the desktop, in pixels. A game may switch the screen to another one meanwhile.
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
    /// DXGI index of the GPU driving the screen, the same index OBS expects.
    pub adapter_index: u32,
    pub adapter_name: String,
}

/// A program, and what OBS needs to find its window.
pub struct App {
    pub process_id: u32,
    pub title: String,
    pub class: String,
    pub executable: String,
    /// Whether its window covers the whole primary screen.
    pub covers_screen: bool,
}

impl App {
    /// The taskbar, the desktop and the file explorer.
    pub fn is_shell(&self) -> bool {
        self.executable.eq_ignore_ascii_case("explorer.exe")
    }
}

pub enum Sound {
    Success,
    Failure,
}

pub fn play(sound: Sound) {
    let kind = match sound {
        Sound::Success => MB_ICONASTERISK,
        Sound::Failure => MB_ICONHAND,
    };
    // SAFETY: no pointer involved.
    if let Err(error) = unsafe { MessageBeep(kind) } {
        log::warn!("Could not play a sound: {error}");
    }
}

pub fn enable_dpi_awareness() {
    // SAFETY: the constant is a documented pseudo-handle.
    if let Err(error) = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) } {
        log::warn!("Could not opt out of Windows scaling, the detected resolution may be wrong: {error}");
    }
}

/// When double-clicked, the engine owns its console, which would close before anyone reads it.
pub fn pause_if_own_console() {
    let mut processes = [0u32; 2];
    // SAFETY: the array outlives the call and the slice carries its length.
    if unsafe { GetConsoleProcessList(&mut processes) } == 1 {
        println!("Press Enter to close.");
        let _ = std::io::stdin().read(&mut [0u8]);
    }
}

pub fn videos_dir() -> Result<PathBuf> {
    known_folder(&FOLDERID_Videos).context("Videos folder not found")
}

pub fn local_app_data() -> Result<PathBuf> {
    known_folder(&FOLDERID_LocalAppData).context("local AppData folder not found")
}

fn known_folder(id: &GUID) -> Result<PathBuf> {
    // SAFETY: on success Windows returns a NUL-terminated string, which we free exactly once,
    // after copying it.
    unsafe {
        let raw = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None)?;
        let path = raw.to_string();
        CoTaskMemFree(Some(raw.0 as *const c_void));
        Ok(PathBuf::from(path?))
    }
}

pub fn primary_screen() -> Result<Screen> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: the structure is local and declares its size.
    let found = unsafe {
        let monitor = MonitorFromPoint(Default::default(), MONITOR_DEFAULTTOPRIMARY);
        GetMonitorInfoW(monitor, &mut info.monitorInfo).as_bool()
    };
    ensure!(found, "no primary screen");
    // A game switches the screen temporarily, while Windows keeps the user's choice.
    let mode = display_mode(&info.szDevice, ENUM_REGISTRY_SETTINGS)
        .or_else(|| display_mode(&info.szDevice, ENUM_CURRENT_SETTINGS))
        .context("could not read the primary screen's display mode")?;

    let device = wide_to_string(&info.szDevice);
    let (adapter_index, adapter_name) = adapter_for(&device)?.unwrap_or_else(|| {
        log::warn!("No GPU reports {device}, using the first one");
        (0, "unknown GPU".into())
    });
    Ok(Screen {
        device,
        width: mode.dmPelsWidth,
        height: mode.dmPelsHeight,
        refresh_hz: mode.dmDisplayFrequency,
        adapter_index,
        adapter_name,
    })
}

/// The current size of a screen, which a game may have changed.
pub fn current_size(screen: &Screen) -> Option<(u32, u32)> {
    let name: Vec<u16> = screen.device.encode_utf16().chain([0]).collect();
    display_mode(&name, ENUM_CURRENT_SETTINGS).map(|mode| (mode.dmPelsWidth, mode.dmPelsHeight))
}

/// `name` ends with a zero.
fn display_mode(name: &[u16], which: ENUM_DISPLAY_SETTINGS_MODE) -> Option<DEVMODEW> {
    let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    // SAFETY: the name is NUL-terminated, and the structure is local and declares its size.
    let found = unsafe { EnumDisplaySettingsW(PCWSTR(name.as_ptr()), which, &mut mode) }.as_bool();
    (found && mode.dmPelsWidth > 0 && mode.dmPelsHeight > 0).then_some(mode)
}

/// With two GPUs, DXGI duplication only works on the one driving the screen.
fn adapter_for(device: &str) -> Result<Option<(u32, String)>> {
    // SAFETY: COM interfaces are reference-counted by the windows crate, no raw pointer is kept.
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().context("DXGI unavailable")?;
        for index in 0.. {
            let Ok(adapter) = factory.EnumAdapters1(index) else { break };
            for output_index in 0.. {
                let Ok(output) = adapter.EnumOutputs(output_index) else { break };
                if wide_to_string(&output.GetDesc()?.DeviceName) == device {
                    return Ok(Some((index, wide_to_string(&adapter.GetDesc1()?.Description))));
                }
            }
        }
    }
    Ok(None)
}

/// The program in front. Only asks Windows for names: the program's memory is never opened.
pub fn foreground_app() -> Option<App> {
    let (mut title, mut class, mut path) = ([0u16; 512], [0u16; 256], [0u16; 1024]);
    let mut rect = RECT::default();
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let mut process_id = 0;
    let covers_screen;
    // SAFETY: every buffer is local and passed with its length, and the process handle is
    // closed exactly once.
    unsafe {
        let window = GetForegroundWindow();
        let monitor = MonitorFromPoint(Default::default(), MONITOR_DEFAULTTOPRIMARY);
        if window.is_invalid() || !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return None;
        }
        GetWindowRect(window, &mut rect).ok()?;
        let screen = info.rcMonitor;
        covers_screen = rect.left <= screen.left
            && rect.top <= screen.top
            && rect.right >= screen.right
            && rect.bottom >= screen.bottom;
        GetWindowThreadProcessId(window, Some(&mut process_id));
        if process_id == 0 || process_id == std::process::id() {
            return None;
        }
        GetWindowTextW(window, &mut title);
        GetClassNameW(window, &mut class);

        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id).ok()?;
        let mut length = path.len() as u32;
        let named = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length);
        let _ = CloseHandle(process);
        named.ok()?;
    }
    let path = wide_to_string(&path);
    Some(App {
        process_id,
        title: wide_to_string(&title),
        class: wide_to_string(&class),
        executable: path.rsplit('\\').next().unwrap_or(&path).to_owned(),
        covers_screen,
    })
}

/// Whether a game or a film is in front, over a whole screen. Never opens its program, which a
/// protected game may refuse.
pub fn something_covers_screen() -> bool {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let (mut rect, mut class) = (RECT::default(), [0u16; 256]);
    // SAFETY: every structure is local, declares its size and outlives the call.
    unsafe {
        match SHQueryUserNotificationState() {
            Ok(QUNS_RUNNING_D3D_FULL_SCREEN) => return true,
            // The session is locked, behind a window that covers the screen too.
            Ok(QUNS_NOT_PRESENT) => return false,
            _ => {}
        }
        let window = GetForegroundWindow();
        if window.is_invalid()
            || GetWindowRect(window, &mut rect).is_err()
            || !GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTOPRIMARY), &mut info).as_bool()
        {
            return false;
        }
        GetClassNameW(window, &mut class);
    }
    let desktop = matches!(wide_to_string(&class).as_str(), "Progman" | "WorkerW");
    let screen = info.rcMonitor;
    !desktop
        && rect.left <= screen.left
        && rect.top <= screen.top
        && rect.right >= screen.right
        && rect.bottom >= screen.bottom
}

/// Since the last key or mouse move. Windows does not count the controllers.
pub fn untouched_for() -> Duration {
    let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, ..Default::default() };
    // SAFETY: the structure is local and declares its size.
    let (known, now) = unsafe { (GetLastInputInfo(&mut last).as_bool(), GetTickCount()) };
    // Both counters start again from zero every 49 days.
    if known { Duration::from_millis(now.wrapping_sub(last.dwTime).into()) } else { Duration::ZERO }
}

/// Whether a program with this file name is running.
pub fn is_running(name: &str) -> bool {
    let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    // SAFETY: the structure is local and declares its size, and the handle is closed exactly once.
    unsafe {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return false };
        let mut found = false;
        let mut more = Process32FirstW(list, &mut entry).is_ok();
        while more && !found {
            found = wide_to_string(&entry.szExeFile).eq_ignore_ascii_case(name);
            more = Process32NextW(list, &mut entry).is_ok();
        }
        let _ = CloseHandle(list);
        found
    }
}

/// The folder of `Rollback.exe`.
pub fn program_dir() -> Result<PathBuf> {
    let program = std::env::current_exe().context("finding this program")?;
    Ok(program.parent().context("no parent folder")?.to_owned())
}

/// Starts the engine with Windows, or no longer does. The user can also turn it off in the
/// settings of Windows, which are kept elsewhere.
pub fn start_with_windows(start: bool) -> Result<()> {
    let key = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
    let name = w!("Rollback");
    if !start {
        // SAFETY: both names are constants.
        return unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, name) }.ok().context("leaving the startup list");
    }
    let program = std::env::current_exe().context("finding this program")?;
    let command = HSTRING::from(format!("\"{}\" {BACKGROUND}", program.display()));
    // With the final zero.
    let bytes = size_of::<u16>() * (command.len() + 1);
    // SAFETY: the text ends with a zero, is passed with its size in bytes and outlives the call.
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key, name, REG_SZ.0, Some(command.as_ptr().cast()), bytes as u32) }
        .ok()
        .context("joining the startup list")
}

/// Memory of the PC, in bytes.
pub fn total_memory() -> Result<u64> {
    let mut status = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: the structure is local and declares its size.
    unsafe { GlobalMemoryStatusEx(&mut status) }.context("reading the size of the memory")?;
    Ok(status.ullTotalPhys)
}

/// Bytes this user can still write in an existing folder.
pub fn free_space(folder: &Path) -> Result<u64> {
    let mut free = 0;
    // SAFETY: the path is NUL-terminated and the result is local.
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(folder), Some(&mut free), None, None) }
        .with_context(|| format!("reading the free space of {}", folder.display()))?;
    Ok(free)
}

static QUIT: AtomicBool = AtomicBool::new(false);

/// Has Ctrl+C and the closing of the console end the engine properly.
pub fn catch_quit() {
    // SAFETY: the handler is a plain function that lives as long as the process.
    if let Err(error) = unsafe { SetConsoleCtrlHandler(Some(on_console_event), true) } {
        log::warn!("Closing the console will stop Rollback at once: {error}");
    }
}

pub fn quit_requested() -> bool {
    QUIT.load(Ordering::Relaxed)
}

/// Called by Windows on its own thread.
unsafe extern "system" fn on_console_event(event: u32) -> BOOL {
    QUIT.store(true, Ordering::Relaxed);
    if event == CTRL_CLOSE_EVENT {
        // Windows ends the process when this returns, or after 5 seconds. The main thread is
        // quicker, unless a clip is being written.
        thread::sleep(Duration::from_secs(5));
    }
    true.into()
}

pub fn monitor_count() -> i32 {
    // SAFETY: no pointer involved.
    unsafe { GetSystemMetrics(SM_CMONITORS) }
}

/// Windows changed how it shows fullscreen games in build 26100 (24H2).
pub fn windows_build() -> String {
    let mut build = [0u16; 16];
    let mut size = size_of_val(&build) as u32;
    // SAFETY: the buffer is local and passed with its size in bytes.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"),
            w!("CurrentBuildNumber"),
            RRF_RT_REG_SZ,
            None,
            Some(build.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if status.is_ok() { wide_to_string(&build) } else { "unknown".into() }
}

fn wide_to_string(wide: &[u16]) -> String {
    let end = wide.iter().position(|&c| c == 0).unwrap_or(wide.len());
    String::from_utf16_lossy(&wide[..end])
}
