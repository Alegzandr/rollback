//! Embeds the services behind the interface, and tells them what only Windows and the engine know.

use std::path::Path;

use anyhow::{Context, Result, ensure};
use rollback_services::{Host, Options, Services, SoundDevice, SoundDevices, pipe_name};
use windows::{
    Win32::{
        Foundation::{E_ABORT, MAX_PATH},
        Storage::FileSystem::{GetDiskFreeSpaceExW, GetVolumeInformationW, GetVolumePathNameW},
        System::{
            Com::{CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize},
            ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX},
            Threading::GetCurrentProcess,
        },
        UI::Shell::{
            FOF_ALLOWUNDO, FOF_NO_UI, FOFX_EARLYFAILURE, FOFX_RECYCLEONDELETE, FileOperation, IFileOperation,
            IFileOperationProgressSink, IFileOperationProgressSink_Impl, IShellItem, SHCreateItemFromParsingName,
            TSF_DELETE_RECYCLE_IF_POSSIBLE,
        },
    },
    core::{HRESULT, HSTRING, PCWSTR, Ref, implement},
};

use crate::{
    audio::{self, Kind},
    capture::buffered_in_memory,
    config::Config,
    sound,
    status::Status,
    system,
};

/// `None` when they cannot start: recording matters more.
pub fn start(data_dir: &Path, clips: &Path) -> Option<Services> {
    let result = system::program_dir().and_then(|programs| {
        let user = std::env::var("USERNAME").context("no user name")?;
        let options = Options {
            data_dir: data_dir.to_owned(),
            default_folder: clips.to_owned(),
            ffmpeg: programs.join("ffmpeg.exe"),
            pipe: pipe_name(&user),
        };
        Services::start(options, Windows)
    });
    result.inspect_err(|error| log::error!("The interface will not work: {error:#}")).ok()
}

/// What the interface shows, or what heavy work waits for.
pub fn status_for_interface(status: &Status) -> rollback_services::Status {
    let (screen, format, estimates) = (&status.screen, &status.format, &status.estimates);
    rollback_services::Status {
        measured: estimates.measured,
        buffer_seconds: status.buffered.as_secs_f64(),
        buffer_bytes: status.buffered_bytes,
        max_bytes: status.limits.bytes,
        memory_bytes: status.memory_room,
        disk_bytes: status.disk_room,
        disk_refused: status.disk_refused,
        clip_rate: estimates.clip_rate,
        busy_rate: estimates.busy_rate,
        screen_width: screen.width,
        screen_height: screen.height,
        max_fps: status.max_rate,
        width: format.width,
        height: format.height,
        fps: format.rate.per_second(),
        codec: status.encoder.codec.name().into(),
        shortcut: status.shortcut_works,
        paused: status.paused || !status.recording,
        game_in_front: status.fullscreen_program,
    }
}

struct Windows;

impl Host for Windows {
    fn check_settings(&self, text: &str) -> Result<()> {
        Config::parse(text).map(drop)
    }

    fn space(&self, folder: &Path) -> Result<(u64, u64)> {
        let (mut free, mut total) = (0, 0);
        // SAFETY: the path is NUL-terminated and the results are local.
        unsafe { GetDiskFreeSpaceExW(&HSTRING::from(folder), Some(&mut free), Some(&mut total), None) }
            .with_context(|| format!("reading the space of {}", folder.display()))?;
        Ok((free, total))
    }

    fn same_disk(&self, a: &Path, b: &Path) -> bool {
        volume(a).is_some_and(|volume_of_a| volume(b) == Some(volume_of_a))
    }

    fn disk(&self, path: &Path) -> Option<u32> {
        let mut serial = 0;
        // SAFETY: the path is NUL-terminated, and the result is local.
        unsafe { GetVolumeInformationW(&HSTRING::from(volume(path)?), None, Some(&mut serial), None, None, None) }
            .ok()?;
        Some(serial)
    }

    fn recycle(&self, file: &Path) -> Result<()> {
        recycle(file).with_context(|| format!("sending {} to the recycle bin", file.display()))
    }

    fn engine_memory(&self) -> u64 {
        let mut counters = PROCESS_MEMORY_COUNTERS_EX::default();
        let size = size_of_val(&counters) as u32;
        // SAFETY: the structure is local and passed with its size, which tells Windows its version.
        let read = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut counters).cast(), size) };
        if read.is_err() {
            return 0;
        }
        (counters.PrivateUsage as u64).saturating_sub(buffered_in_memory())
    }

    fn sound_devices(&self) -> Result<SoundDevices> {
        let list = |kind| -> Result<Vec<SoundDevice>> {
            let device =
                |device: audio::Device| SoundDevice { id: device.id, name: device.name, is_default: device.is_default };
            Ok(audio::devices(kind)?.into_iter().map(device).collect())
        };
        Ok(SoundDevices { outputs: list(Kind::Output)?, microphones: list(Kind::Microphone)? })
    }

    fn preview_alert(&self, volume: u32) {
        sound::preview(volume);
    }

    fn starts_with_windows(&self) -> bool {
        system::starts_with_windows()
    }

    fn start_with_windows(&self, start: bool) -> Result<()> {
        system::start_with_windows(start)
    }
}

/// Where the disk of a path is mounted, such as `C:\`. The path may not exist.
fn volume(path: &Path) -> Option<String> {
    let mut root = [0u16; MAX_PATH as usize];
    // SAFETY: the path is NUL-terminated, and the buffer is local and passed with its length.
    unsafe { GetVolumePathNameW(&HSTRING::from(path), &mut root) }.ok()?;
    let end = root.iter().position(|&c| c == 0)?;
    Some(String::from_utf16_lossy(&root[..end]).to_lowercase())
}

/// Windows deletes for good what the recycle bin cannot take: a file larger than the bin, or on
/// some network drives. It says so just before, which is when this refuses.
fn recycle(file: &Path) -> Result<()> {
    let _com = Com::start()?;
    let sink: IFileOperationProgressSink = OnlyToTheBin.into();
    // SAFETY: COM is started on this thread, and outlives everything here.
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(file), None)?;
        let operation: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        operation.SetOperationFlags(FOF_ALLOWUNDO | FOF_NO_UI | FOFX_EARLYFAILURE | FOFX_RECYCLEONDELETE)?;
        operation.DeleteItem(&item, &sink)?;
        operation.PerformOperations()?;
        ensure!(!operation.GetAnyOperationsAborted()?.as_bool(), "the recycle bin cannot take it");
    }
    ensure!(!file.exists(), "Windows left it in place");
    Ok(())
}

/// COM on this thread, as long as it lives.
struct Com;

impl Com {
    fn start() -> Result<Self> {
        // SAFETY: undone once, when dropped, on the same thread.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok().context("starting COM")?;
        Ok(Self)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: only made after a successful start.
        unsafe { CoUninitialize() };
    }
}

type Item<'a> = Ref<'a, IShellItem>;
type Done = windows::core::Result<()>;

#[implement(IFileOperationProgressSink)]
struct OnlyToTheBin;

impl IFileOperationProgressSink_Impl for OnlyToTheBin_Impl {
    fn PreDeleteItem(&self, flags: u32, _: Item) -> Done {
        if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 { Err(E_ABORT.into()) } else { Ok(()) }
    }

    fn StartOperations(&self) -> Done {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> Done {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Item, _: &PCWSTR) -> Done {
        Ok(())
    }
    fn PostRenameItem(&self, _: u32, _: Item, _: &PCWSTR, _: HRESULT, _: Item) -> Done {
        Ok(())
    }
    fn PreMoveItem(&self, _: u32, _: Item, _: Item, _: &PCWSTR) -> Done {
        Ok(())
    }
    fn PostMoveItem(&self, _: u32, _: Item, _: Item, _: &PCWSTR, _: HRESULT, _: Item) -> Done {
        Ok(())
    }
    fn PreCopyItem(&self, _: u32, _: Item, _: Item, _: &PCWSTR) -> Done {
        Ok(())
    }
    fn PostCopyItem(&self, _: u32, _: Item, _: Item, _: &PCWSTR, _: HRESULT, _: Item) -> Done {
        Ok(())
    }
    fn PostDeleteItem(&self, _: u32, _: Item, _: HRESULT, _: Item) -> Done {
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Item, _: &PCWSTR) -> Done {
        Ok(())
    }
    fn PostNewItem(&self, _: u32, _: Item, _: &PCWSTR, _: &PCWSTR, _: u32, _: HRESULT, _: Item) -> Done {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> Done {
        Ok(())
    }
    fn ResetTimer(&self) -> Done {
        Ok(())
    }
    fn PauseTimer(&self) -> Done {
        Ok(())
    }
    fn ResumeTimer(&self) -> Done {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_goes_to_the_bin() {
        let file = std::env::temp_dir().join(format!("rollback-recycle-{}.mp4", std::process::id()));
        std::fs::write(&file, "a clip").unwrap();
        Windows.recycle(&file).unwrap();
        assert!(!file.exists());
        assert!(Windows.recycle(&file).is_err());
    }

    #[test]
    fn disks_are_told_apart() {
        let here = std::env::temp_dir();
        assert!(Windows.same_disk(&here, &here.join("not").join("there yet")));
        assert!(!Windows.same_disk(&here, Path::new(r"\\localhost\share")));
        assert!(Windows.disk(&here).is_some());
        assert_eq!(Windows.disk(&here), Windows.disk(&here.join("not").join("there yet")));
        assert_eq!(Windows.disk(Path::new(r"B:\Rollback")), None);
        let (free, total) = Windows.space(&here).unwrap();
        assert!(0 < free && free < total);
    }

    #[test]
    fn the_engine_reads_what_the_interface_writes() {
        assert!(Windows.check_settings("max_space = 100\nfps = 60\nbuffer_on_disk = true").is_ok());
        assert!(Windows.check_settings("max_space = \"auto\"").is_ok());
        assert!(Windows.check_settings("max_space = 0").is_err());
        assert!(Windows.check_settings("shortcut = \"F99\"").is_err());
    }
}
