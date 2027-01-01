//! What the engine asks of Windows, outside OBS.

use std::{
    cell::RefCell,
    ffi::c_void,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};
use windows::{
    Win32::{
        Devices::Display::{
            DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL, DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
            DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO,
            DISPLAYCONFIG_SDR_WHITE_LEVEL, DISPLAYCONFIG_SOURCE_DEVICE_NAME, DisplayConfigGetDeviceInfo,
            GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
        },
        Foundation::{
            CloseHandle, ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, GetLastError, HANDLE, HWND, RECT,
        },
        Globalization::GetUserDefaultUILanguage,
        Graphics::{
            Dxgi::{
                Common::DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020, CreateDXGIFactory1, IDXGIFactory1, IDXGIOutput6,
            },
            Gdi::{
                DEVMODEW, ENUM_CURRENT_SETTINGS, ENUM_DISPLAY_SETTINGS_MODE, ENUM_REGISTRY_SETTINGS,
                EnumDisplaySettingsW, GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MONITORINFOEXW,
                MonitorFromPoint, MonitorFromWindow,
            },
        },
        Storage::FileSystem::GetDiskFreeSpaceExW,
        System::{
            Com::CoTaskMemFree,
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
            },
            Registry::{
                HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, REG_BINARY, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ,
                RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
            },
            SystemInformation::{GetTickCount, GlobalMemoryStatusEx, MEMORYSTATUSEX},
            Threading::{
                CreateMutexW, GetCurrentProcess, GetCurrentThread, GetExitCodeProcess, OpenEventW, OpenProcess,
                PROCESS_NAME_WIN32, PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
                PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION, PROCESS_POWER_THROTTLING_STATE,
                PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, ProcessPowerThrottling,
                QueryFullProcessImageNameW, SYNCHRONIZATION_SYNCHRONIZE, SetProcessInformation, SetThreadPriority,
                THREAD_PRIORITY_ABOVE_NORMAL, TerminateProcess, WaitForSingleObject,
            },
        },
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
            Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
            Shell::{
                FOLDERID_LocalAppData, FOLDERID_Videos, KF_FLAG_DEFAULT, QUNS_ACCEPTS_NOTIFICATIONS, QUNS_BUSY,
                QUNS_NOT_PRESENT, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHGetKnownFolderPath,
                SHQueryUserNotificationState, ShellExecuteW,
            },
            WindowsAndMessaging::{
                ASFW_ANY, AllowSetForegroundWindow, GWL_STYLE, GetClassNameW, GetForegroundWindow, GetSystemMetrics,
                GetWindowDisplayAffinity, GetWindowLongW, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId,
                SM_CMONITORS, SW_SHOWNORMAL, WDA_NONE, WS_CAPTION,
            },
        },
    },
    core::{GUID, HSTRING, Interface, PCWSTR, PWSTR, w},
};

use crate::args::BACKGROUND;

/// OBS's own, when Windows does not tell.
pub const DEFAULT_SDR_WHITE_NITS: u32 = 300;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hdr {
    /// Brightness of white in ordinary programs, which the user sets in Windows.
    pub sdr_white_nits: u32,
}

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
    /// `None` while Windows shows this screen in SDR.
    pub hdr: Option<Hdr>,
}

/// A program, and what OBS needs to find its window.
pub struct App {
    pub process_id: u32,
    pub title: String,
    pub class: String,
    pub executable: String,
    /// Whether its window covers the whole primary screen.
    pub covers_screen: bool,
    /// Whether it has a title bar, drawn by Windows or by the program, like any window that is only maximized.
    pub title_bar: bool,
    /// Whether it asks Windows to keep its window out of captures, which then show what is behind.
    pub hidden: bool,
}

/// They cover the screen too: for a film, a shared screen, a screenshot or the lock screen.
const NOT_GAMES: [&str; 35] = [
    "chrome",
    "msedge",
    "firefox",
    "brave",
    "opera",
    "vivaldi",
    "arc",
    "vlc",
    "mpv",
    "mpc-hc64",
    "mpc-be64",
    "PotPlayerMini64",
    "Microsoft.Media.Player",
    "POWERPNT",
    "librewolf",
    "waterfox",
    "zen",
    "mpc-hc",
    "mpc-be",
    "PotPlayer",
    "smplayer",
    "kodi",
    "Plex",
    "Plex HTPC",
    "stremio",
    "Discord",
    "obs64",
    "SnippingTool",
    "ScreenClippingHost",
    "ShareX",
    "Greenshot",
    "Lightshot",
    "flameshot",
    "LockApp",
    "LogonUI",
];

impl App {
    /// The taskbar, the desktop and the file explorer.
    pub fn is_shell(&self) -> bool {
        self.executable.eq_ignore_ascii_case("explorer.exe")
    }

    /// A guess: Windows does not tell games from other programs.
    pub fn is_game(&self) -> bool {
        let (name, extension) = self.executable.rsplit_once('.').unwrap_or((&self.executable, ""));
        self.covers_screen
            && !self.title_bar
            // A screen saver.
            && !extension.eq_ignore_ascii_case("scr")
            && !NOT_GAMES.iter().any(|other| name.eq_ignore_ascii_case(other))
    }
}

pub fn enable_dpi_awareness() {
    // SAFETY: the constant is a documented pseudo-handle.
    if let Err(error) = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) } {
        log::warn!("Could not opt out of Windows scaling, the detected resolution may be wrong: {error}");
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
    let (adapter_index, adapter_name, hdr) = adapter_and_hdr(&device)?;
    Ok(Screen {
        device,
        width: mode.dmPelsWidth,
        height: mode.dmPelsHeight,
        refresh_hz: mode.dmDisplayFrequency,
        adapter_index,
        adapter_name,
        hdr,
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

/// What DXGI said of a screen.
struct KnownScreen {
    factory: IDXGIFactory1,
    device: String,
    adapter_index: u32,
    adapter_name: String,
    hdr: Option<Hdr>,
}

thread_local! {
    static KNOWN_SCREEN: RefCell<Option<KnownScreen>> = const { RefCell::new(None) };
    /// The window in front, its process and the path of its program.
    static KNOWN_APP: RefCell<Option<(isize, u32, String)>> = const { RefCell::new(None) };
}

/// The GPU that drives a screen, by index and name, and its HDR. Asking the drivers again every
/// second, in the middle of a game, would be a waste: Windows tells when the answer may change.
fn adapter_and_hdr(device: &str) -> Result<(u32, String, Option<Hdr>)> {
    KNOWN_SCREEN.with_borrow_mut(|known| {
        // SAFETY: the factory is kept alive by its reference.
        let still =
            known.take().filter(|known| known.device == device && unsafe { known.factory.IsCurrent() }.as_bool());
        let mut screen = match still {
            Some(screen) => screen,
            None => {
                // SAFETY: no pointer involved.
                let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.context("DXGI unavailable")?;
                let Some((adapter_index, adapter_name, is_hdr)) = adapter_for(&factory, device)? else {
                    log::warn!("No GPU reports {device}, using the first one");
                    return Ok((0, "unknown GPU".into(), None));
                };
                let hdr = is_hdr.then(|| read_hdr(device));
                KnownScreen { factory, device: device.into(), adapter_index, adapter_name, hdr }
            }
        };
        // Set by the user on the desktop, not within a game. Windows does not tell when it changes.
        if screen.hdr.is_some() && !something_covers_screen() {
            screen.hdr = Some(read_hdr(device));
        }
        let answer = (screen.adapter_index, screen.adapter_name.clone(), screen.hdr);
        *known = Some(screen);
        Ok(answer)
    })
}

fn read_hdr(device: &str) -> Hdr {
    Hdr { sdr_white_nits: sdr_white_nits(device).unwrap_or(DEFAULT_SDR_WHITE_NITS) }
}

/// With two GPUs, DXGI duplication only works on the one driving the screen.
/// Also tells whether Windows shows the screen in HDR.
fn adapter_for(factory: &IDXGIFactory1, device: &str) -> Result<Option<(u32, String, bool)>> {
    // SAFETY: COM interfaces are reference-counted by the windows crate, no raw pointer is kept.
    unsafe {
        for index in 0.. {
            let Ok(adapter) = factory.EnumAdapters1(index) else { break };
            for output_index in 0.. {
                let Ok(output) = adapter.EnumOutputs(output_index) else { break };
                if wide_to_string(&output.GetDesc()?.DeviceName) == device {
                    let color_space = output.cast::<IDXGIOutput6>().and_then(|output| output.GetDesc1());
                    let hdr = color_space.is_ok_and(|d| d.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020);
                    return Ok(Some((index, wide_to_string(&adapter.GetDesc1()?.Description), hdr)));
                }
            }
        }
    }
    Ok(None)
}

fn sdr_white_nits(device: &str) -> Option<u32> {
    let (mut path_count, mut mode_count) = (0, 0);
    // SAFETY: the arrays are as long as Windows is told, and each request declares its own size
    // and type in its header, as Windows requires.
    unsafe {
        let sizes = GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count);
        if sizes != ERROR_SUCCESS {
            return None;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
        let (paths_out, modes_out) = (paths.as_mut_ptr(), modes.as_mut_ptr());
        let found =
            QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut path_count, paths_out, &mut mode_count, modes_out, None);
        if found != ERROR_SUCCESS {
            return None;
        }
        paths.iter().take(path_count as usize).find_map(|path| {
            let mut name = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                    size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                    adapterId: path.sourceInfo.adapterId,
                    id: path.sourceInfo.id,
                },
                ..Default::default()
            };
            if DisplayConfigGetDeviceInfo(&mut name.header) != 0 || wide_to_string(&name.viewGdiDeviceName) != device {
                return None;
            }
            let mut level = DISPLAYCONFIG_SDR_WHITE_LEVEL {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL,
                    size: size_of::<DISPLAYCONFIG_SDR_WHITE_LEVEL>() as u32,
                    adapterId: path.targetInfo.adapterId,
                    id: path.targetInfo.id,
                },
                ..Default::default()
            };
            // In thousandths of 80 nits.
            (DisplayConfigGetDeviceInfo(&mut level.header) == 0).then(|| level.SDRWhiteLevel * 80 / 1000)
        })
    }
}

/// Whether Windows says that a program took the whole screen for itself.
pub fn is_exclusive() -> bool {
    // SAFETY: no pointer involved.
    unsafe { SHQueryUserNotificationState() }.is_ok_and(|state| state == QUNS_RUNNING_D3D_FULL_SCREEN)
}

/// How Windows sees the program in front, to hold back notifications.
pub fn notification_state() -> &'static str {
    // SAFETY: no pointer involved.
    match unsafe { SHQueryUserNotificationState() } {
        Ok(QUNS_RUNNING_D3D_FULL_SCREEN) => "exclusive fullscreen",
        Ok(QUNS_BUSY) => "busy",
        Ok(QUNS_PRESENTATION_MODE) => "presentation",
        Ok(QUNS_ACCEPTS_NOTIFICATIONS) => "ordinary",
        _ => "something else",
    }
}

/// The program in front. Only asks Windows for names: the program's memory is never opened.
pub fn foreground_app() -> Option<App> {
    let (mut title, mut class) = ([0u16; 512], [0u16; 256]);
    let mut rect = RECT::default();
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let mut process_id = 0;
    let covers_screen;
    let mut affinity = 0;
    let title_bar;
    let path;
    // SAFETY: every buffer is local and passed with its length.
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
        title_bar = GetWindowLongW(window, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0;
        // Reads what Windows knows of the window. A failure leaves it at zero, for "not hidden".
        let _ = GetWindowDisplayAffinity(window, &mut affinity);
        GetWindowTextW(window, &mut title);
        GetClassNameW(window, &mut class);
        path = program_of(window, process_id)?;
    }
    Some(App {
        process_id,
        title: wide_to_string(&title),
        class: wide_to_string(&class),
        executable: path.rsplit('\\').next().unwrap_or(&path).to_owned(),
        covers_screen,
        title_bar,
        hidden: affinity != WDA_NONE.0,
    })
}

/// The path of the program behind the window in front. Asked once per window, as this runs ten times
/// per second.
fn program_of(window: HWND, process_id: u32) -> Option<String> {
    KNOWN_APP.with_borrow_mut(|known| {
        if let Some((known_window, known_id, path)) = known
            && (*known_window, *known_id) == (window.0 as isize, process_id)
        {
            return Some(path.clone());
        }
        let path = path_of(process_id)?;
        *known = Some((window.0 as isize, process_id, path.clone()));
        Some(path)
    })
}

/// The file that a process runs.
fn path_of(process_id: u32) -> Option<String> {
    let mut path = [0u16; 1024];
    let mut length = path.len() as u32;
    // SAFETY: the buffer is local and passed with its length, and the handle is closed once.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id).ok()?;
        let named = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length);
        let _ = CloseHandle(process);
        named.ok()?;
    }
    Some(wide_to_string(&path))
}

/// The program in front, if it covers the primary screen.
pub fn fullscreen_app() -> Option<App> {
    foreground_app().filter(|app| app.covers_screen && !app.is_shell())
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

/// Whether a program loaded OBS's hook, which then creates an event in its name. Does not open
/// the program.
pub fn has_obs_hook(process_id: u32) -> bool {
    let name = HSTRING::from(format!("CaptureHook_Restart{process_id}"));
    // SAFETY: the name outlives the call, and the handle is closed once.
    match unsafe { OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, false, &name) } {
        Ok(event) => {
            let _ = unsafe { CloseHandle(event) };
            true
        }
        // Any other error means that it is there.
        Err(error) => error.code() != ERROR_FILE_NOT_FOUND.to_hresult(),
    }
}

/// Whether a program with this file name is running.
pub fn is_running(name: &str) -> bool {
    any_process(|process| wide_to_string(&process.szExeFile).eq_ignore_ascii_case(name))
}

/// Whether this process is still there. Does not open it.
pub fn is_alive(process_id: u32) -> bool {
    any_process(|process| process.th32ProcessID == process_id)
}

fn any_process(mut fits: impl FnMut(&PROCESSENTRY32W) -> bool) -> bool {
    let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    // SAFETY: the structure is local and declares its size, and the handle is closed exactly once.
    unsafe {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return false };
        let mut found = false;
        let mut more = Process32FirstW(list, &mut entry).is_ok();
        while more && !found {
            found = fits(&entry);
            more = Process32NextW(list, &mut entry).is_ok();
        }
        let _ = CloseHandle(list);
        found
    }
}

/// Whether someone ended this process, from the task manager for example. It did not crash, and did not end by
/// itself. Only known while another program holds it, and waits for its very end.
pub fn ended_by_hand(process_id: u32) -> bool {
    const LAST_MOMENTS_MS: u32 = 5000;
    let mut code = 0;
    // SAFETY: the result is local, and the handle is closed once.
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, false, process_id)
        else {
            return false;
        };
        let _ = WaitForSingleObject(process, LAST_MOMENTS_MS);
        let known = GetExitCodeProcess(process, &mut code).is_ok();
        let _ = CloseHandle(process);
        // The task manager and `taskkill` give 1, PowerShell gives -1. A crash gives its own code.
        known && matches!(code, 1 | u32::MAX)
    }
}

/// The folder of `Rollback.exe`.
pub fn program_dir() -> Result<PathBuf> {
    let program = std::env::current_exe().context("finding this program")?;
    Ok(program.parent().context("no parent folder")?.to_owned())
}

/// The programs that start with Windows.
const STARTUP: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
/// Which of them the user turned off, in the task manager or in the settings of Windows.
const STARTUP_CHOICES: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");
const STARTUP_NAME: PCWSTR = w!("Rollback");

/// Puts the engine in the list of programs that start with Windows. A choice made by the user
/// stays: it is kept elsewhere.
pub fn join_startup() -> Result<()> {
    let program = std::env::current_exe().context("finding this program")?;
    let command = HSTRING::from(format!("\"{}\" {BACKGROUND}", program.display()));
    // With the final zero.
    let bytes = size_of::<u16>() * (command.len() + 1);
    // SAFETY: the text ends with a zero, is passed with its size in bytes and outlives the call.
    unsafe {
        RegSetKeyValueW(HKEY_CURRENT_USER, STARTUP, STARTUP_NAME, REG_SZ.0, Some(command.as_ptr().cast()), bytes as u32)
    }
    .ok()
    .context("joining the startup list")
}

/// For the uninstall: leaves nothing behind, so that a new installation starts afresh.
pub fn leave_startup() {
    for key in [STARTUP, STARTUP_CHOICES] {
        // SAFETY: both names are constants. Absent, there is nothing to do.
        let _ = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, STARTUP_NAME) };
    }
}

/// Whether Windows starts the engine, as its task manager would say.
pub fn starts_with_windows() -> bool {
    // SAFETY: both names are constants, and only the presence of the value is asked.
    let listed =
        unsafe { RegGetValueW(HKEY_CURRENT_USER, STARTUP, STARTUP_NAME, RRF_RT_REG_SZ, None, None, None) }.is_ok();
    let mut choice = [0u8; 12];
    let mut size = choice.len() as u32;
    // SAFETY: the buffer is local and passed with its size.
    let chosen = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            STARTUP_CHOICES,
            STARTUP_NAME,
            RRF_RT_REG_BINARY,
            None,
            Some(choice.as_mut_ptr().cast()),
            Some(&mut size),
        )
    }
    .is_ok();
    // An odd first byte means off. Without a choice, it is on.
    listed && !(chosen && choice[0] % 2 == 1)
}

/// The same switch as the one of the task manager, so that both always agree.
pub fn start_with_windows(start: bool) -> Result<()> {
    if start {
        join_startup()?;
    }
    let mut choice = [0u8; 12];
    choice[0] = if start { 2 } else { 3 };
    // SAFETY: the bytes are local and passed with their size.
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            STARTUP_CHOICES,
            STARTUP_NAME,
            REG_BINARY.0,
            Some(choice.as_ptr().cast()),
            choice.len() as u32,
        )
    }
    .ok()
    .context("changing the startup list")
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

/// Windows slows down programs without a visible window, and gives them coarse timers. OBS paces
/// its frames with a timer.
pub fn stay_fast_in_background() {
    let stop_throttling = |mask| {
        let state = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: mask,
            StateMask: 0,
        };
        let size = size_of_val(&state) as u32;
        // SAFETY: the structure is local and passed with its size.
        unsafe { SetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, (&raw const state).cast(), size) }
    };
    let speed = PROCESS_POWER_THROTTLING_EXECUTION_SPEED;
    // Windows 10 never gives coarse timers that way. If it refuses to hear of them, the speed is
    // asked for alone.
    let result =
        stop_throttling(speed | PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION).or_else(|_| stop_throttling(speed));
    if let Err(error) = result {
        log::warn!("Windows may slow the capture down: {error}");
    }
}

/// Lets this thread run before the ordinary ones, a game's included. Only for short work.
pub fn hurry_this_thread() {
    // SAFETY: the handle names the current thread and needs no closing.
    if let Err(error) = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL) } {
        log::warn!("Pictures may come late on a busy PC: {error}");
    }
}

/// The app follows the language of Windows: French, or English for any other.
pub fn speaks_french() -> bool {
    const PRIMARY_LANGUAGE: u16 = 0x3FF;
    const FRENCH: u16 = 0x0C;
    // SAFETY: no pointer involved.
    unsafe { GetUserDefaultUILanguage() & PRIMARY_LANGUAGE == FRENCH }
}

/// Lets a program that this one starts, or talks to, come to the front.
pub fn share_foreground() {
    // SAFETY: no pointer involved. Without the right to share, nothing happens.
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
}

/// The interface that comes with this engine.
fn interface() -> Result<PathBuf> {
    Ok(program_dir()?.join("ui").join("Rollback-UI.exe"))
}

/// Returns once no interface runs. It was asked to end: past `patience`, it is not given the choice.
pub fn end_interface(patience: Duration) {
    let Ok(program) = interface() else { return };
    let start = Instant::now();
    loop {
        let left = processes_of(&program);
        if left.is_empty() {
            return;
        }
        if start.elapsed() >= patience {
            log::warn!("The interface does not end by itself");
            for process_id in left {
                // SAFETY: the handle is closed once. Files are not its business, so nothing is cut short.
                unsafe {
                    let Ok(process) = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, process_id) else {
                        continue;
                    };
                    let _ = TerminateProcess(process, 0);
                    let _ = WaitForSingleObject(process, 500);
                    let _ = CloseHandle(process);
                }
            }
            return;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

/// Another copy of Rollback may run under the same name, for another user for example.
fn processes_of(program: &Path) -> Vec<u32> {
    let name = program.file_name().unwrap_or_default().to_string_lossy();
    let mut found = Vec::new();
    any_process(|process| {
        if wide_to_string(&process.szExeFile).eq_ignore_ascii_case(&name) {
            found.push(process.th32ProcessID);
        }
        false
    });
    let program = program.to_string_lossy();
    found.retain(|process| path_of(*process).is_some_and(|path| path.eq_ignore_ascii_case(&program)));
    found
}

/// Starts the interface, or brings it to the front when it runs. Without it, shows `instead`.
pub fn open_interface(instead: Option<&Path>) {
    let target = match interface() {
        Ok(program) if program.exists() => program,
        _ => match instead {
            Some(folder) => folder.to_owned(),
            None => return,
        },
    };
    log::info!("Opening {}", target.display());
    share_foreground();
    // SAFETY: the path is NUL-terminated and lives through the call.
    let result =
        unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(target.as_path()), None, None, SW_SHOWNORMAL) };
    // Documented as an error code up to 32.
    if result.0 as usize <= 32 {
        log::error!("Could not open {}: error {}", target.display(), result.0 as usize);
    }
}

/// Held by the only engine of this session.
pub struct Instance(HANDLE);

impl Instance {
    /// `None` when another engine runs.
    pub fn claim() -> Result<Option<Self>> {
        // SAFETY: the name is a constant, and the handle is closed once.
        unsafe {
            let mutex = CreateMutexW(None, false, w!("Local\\RollbackEngine")).context("looking for another engine")?;
            let taken = GetLastError() == ERROR_ALREADY_EXISTS;
            let instance = Self(mutex);
            Ok((!taken).then_some(instance))
        }
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        // SAFETY: the handle is ours and closed once.
        let _ = unsafe { CloseHandle(self.0) };
    }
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

#[cfg(test)]
mod tests {
    use std::{
        os::windows::io::AsRawHandle,
        process::{Command, Stdio},
    };

    use super::*;

    #[test]
    fn the_startup_choice_stays() {
        leave_startup();
        assert!(!starts_with_windows());
        join_startup().unwrap();
        assert!(starts_with_windows());
        start_with_windows(false).unwrap();
        // As a new installation over this one would do.
        join_startup().unwrap();
        assert!(!starts_with_windows());
        start_with_windows(true).unwrap();
        assert!(starts_with_windows());
        leave_startup();
        assert!(!starts_with_windows());
    }

    #[test]
    fn a_process_ended_by_hand_is_not_a_crash() {
        // Held by `child` after its end, as the interface holds the engine.
        let end = |code: u32| {
            let mut command = Command::new("cmd");
            let mut child = command.args(["/c", "pause"]).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
            // SAFETY: the handle is open.
            unsafe { TerminateProcess(HANDLE(child.as_raw_handle()), code) }.unwrap();
            child.wait().unwrap();
            ended_by_hand(child.id())
        };
        assert!(end(1));
        assert!(end(u32::MAX));
        for crash in [0, 3, 101, 0xC000_0005, 0xC000_0409] {
            assert!(!end(crash), "{crash:x}");
        }
    }
}
