//! What the engine asks of Windows, outside OBS.

use std::{ffi::c_void, io::Read, path::PathBuf};

use anyhow::{Context, Result, bail};
use windows::{
    Win32::{
        Devices::Display::{
            DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_PREFERRED_MODE,
            DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_SCALING_ASPECTRATIOCENTEREDMAX,
            DISPLAYCONFIG_SCALING_CENTERED, DISPLAYCONFIG_SCALING_IDENTITY, DISPLAYCONFIG_SCALING_STRETCHED,
            DISPLAYCONFIG_SOURCE_DEVICE_NAME, DISPLAYCONFIG_TARGET_PREFERRED_MODE, DisplayConfigGetDeviceInfo,
            GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
        },
        Foundation::{CloseHandle, RECT},
        Graphics::{
            Dxgi::{CreateDXGIFactory1, IDXGIFactory1},
            Gdi::{
                DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW, GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY,
                MONITORINFO, MONITORINFOEXW, MonitorFromPoint,
            },
        },
        System::{
            Com::CoTaskMemFree,
            Console::GetConsoleProcessList,
            Diagnostics::Debug::MessageBeep,
            Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW},
            Threading::{
                OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
            },
        },
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
            Shell::{FOLDERID_LocalAppData, FOLDERID_Videos, KF_FLAG_DEFAULT, SHGetKnownFolderPath},
            WindowsAndMessaging::{
                GetClassNameW, GetForegroundWindow, GetSystemMetrics, GetWindowRect, GetWindowTextW,
                GetWindowThreadProcessId, MB_ICONASTERISK, MB_ICONHAND, MB_OK, SM_CMONITORS,
            },
        },
    },
    core::{GUID, PCWSTR, PWSTR, w},
};

pub struct Screen {
    /// Windows name, such as `\\.\DISPLAY1`. OBS's display capture accepts it.
    pub device: String,
    /// Real size, in pixels.
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
    /// DXGI index of the GPU driving the screen, the same index OBS expects.
    pub adapter_index: u32,
    pub adapter_name: String,
}

/// How the image reaches the monitor. A 4:3 game stretched to a 16:9 screen shows up here.
pub struct Scaling {
    /// Scaling applied by the GPU. A monitor that stretches on its own is reported as `identity`.
    pub kind: &'static str,
    /// The monitor's best mode, which gives its real shape.
    pub native_width: u32,
    pub native_height: u32,
}

/// A program covering the primary screen, and what OBS needs to find its window.
pub struct App {
    pub process_id: u32,
    pub title: String,
    pub class: String,
    pub executable: String,
}

pub enum Sound {
    Start,
    Success,
    Failure,
}

pub fn play(sound: Sound) {
    let kind = match sound {
        Sound::Start => MB_OK,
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
    let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };

    // SAFETY: both structures are local and declare their size, and szDevice is NUL-terminated
    // once GetMonitorInfoW succeeds.
    unsafe {
        let monitor = MonitorFromPoint(Default::default(), MONITOR_DEFAULTTOPRIMARY);
        if !GetMonitorInfoW(monitor, &mut info.monitorInfo).as_bool() {
            bail!("no primary screen");
        }
        if !EnumDisplaySettingsW(PCWSTR(info.szDevice.as_ptr()), ENUM_CURRENT_SETTINGS, &mut mode).as_bool() {
            bail!("could not read the primary screen's display mode");
        }
    }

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

/// Reads what Windows reports about scaling for a screen such as `\\.\DISPLAY1`.
pub fn scaling_for(device: &str) -> Result<Scaling> {
    let (mut path_count, mut mode_count) = (0, 0);
    // SAFETY: the vectors hold exactly the counts passed to Windows, which updates both counts,
    // and each request header declares the type and size of the structure it starts.
    unsafe {
        GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count).ok()?;
        let mut paths = vec![Default::default(); path_count as usize];
        let mut modes = vec![Default::default(); mode_count as usize];
        QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut path_count,
            paths.as_mut_ptr(),
            &mut mode_count,
            modes.as_mut_ptr(),
            None,
        )
        .ok()?;

        for path in &paths[..path_count as usize] {
            let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                    size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                    adapterId: path.sourceInfo.adapterId,
                    id: path.sourceInfo.id,
                },
                ..Default::default()
            };
            if DisplayConfigGetDeviceInfo((&raw mut source).cast()) != 0
                || wide_to_string(&source.viewGdiDeviceName) != device
            {
                continue;
            }
            let mut preferred = DISPLAYCONFIG_TARGET_PREFERRED_MODE {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_PREFERRED_MODE,
                    size: size_of::<DISPLAYCONFIG_TARGET_PREFERRED_MODE>() as u32,
                    adapterId: path.targetInfo.adapterId,
                    id: path.targetInfo.id,
                },
                ..Default::default()
            };
            let status = DisplayConfigGetDeviceInfo((&raw mut preferred).cast());
            if status != 0 {
                bail!("the monitor's native mode is unknown (error {status})");
            }
            return Ok(Scaling {
                kind: match path.targetInfo.scaling {
                    DISPLAYCONFIG_SCALING_IDENTITY => "identity",
                    DISPLAYCONFIG_SCALING_CENTERED => "centered",
                    DISPLAYCONFIG_SCALING_STRETCHED => "stretched",
                    DISPLAYCONFIG_SCALING_ASPECTRATIOCENTEREDMAX => "aspect ratio kept",
                    _ => "custom",
                },
                native_width: preferred.width,
                native_height: preferred.height,
            });
        }
    }
    bail!("{device} is not an active display path")
}

/// The foreground program, if it covers the whole primary screen. Only asks Windows for names:
/// the program's memory is never opened.
pub fn fullscreen_app() -> Option<App> {
    let (mut title, mut class, mut path) = ([0u16; 512], [0u16; 256], [0u16; 1024]);
    let mut rect = RECT::default();
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let mut process_id = 0;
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
        let covers = rect.left <= screen.left
            && rect.top <= screen.top
            && rect.right >= screen.right
            && rect.bottom >= screen.bottom;
        GetWindowThreadProcessId(window, Some(&mut process_id));
        if !covers || process_id == 0 || process_id == std::process::id() {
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
    let executable = path.rsplit('\\').next().unwrap_or(&path).to_owned();
    // The desktop also covers the screen.
    (!executable.eq_ignore_ascii_case("explorer.exe")).then(|| App {
        process_id,
        title: wide_to_string(&title),
        class: wide_to_string(&class),
        executable,
    })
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
