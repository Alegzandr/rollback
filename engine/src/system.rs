//! What the engine asks of Windows, outside OBS.

use std::{ffi::c_void, io::Read, path::PathBuf};

use anyhow::{Context, Result, bail};
use windows::{
    Win32::{
        Graphics::{
            Dxgi::{CreateDXGIFactory1, IDXGIFactory1},
            Gdi::{
                DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW, GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY,
                MONITORINFOEXW, MonitorFromPoint,
            },
        },
        System::{Com::CoTaskMemFree, Console::GetConsoleProcessList, Diagnostics::Debug::MessageBeep},
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
            Shell::{FOLDERID_LocalAppData, FOLDERID_Videos, KF_FLAG_DEFAULT, SHGetKnownFolderPath},
            WindowsAndMessaging::{MB_ICONASTERISK, MB_ICONHAND, MB_OK},
        },
    },
    core::{GUID, PCWSTR},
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

fn wide_to_string(wide: &[u16]) -> String {
    let end = wide.iter().position(|&c| c == 0).unwrap_or(wide.len());
    String::from_utf16_lossy(&wide[..end])
}
