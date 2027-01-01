//! The icon next to the clock, and what Windows tells every program: sleep, a locked session,
//! the end of the day. It has its own thread, as an open menu blocks the one that shows it.

use std::{
    cell::RefCell,
    path::PathBuf,
    sync::{
        Arc, OnceLock, Weak,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, Sender, channel, sync_channel},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow};
use rollback_services::Services;
use windows::{
    Win32::{
        Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM},
        System::{
            LibraryLoader::GetModuleHandleW,
            Power::RegisterSuspendResumeNotification,
            RemoteDesktop::{NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification},
            Threading::GetCurrentThreadId,
        },
        UI::{
            Shell::{
                NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_SETVERSION, NIN_SELECT, NINF_KEY,
                NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
            },
            WindowsAndMessaging::{
                AppendMenuW, CreatePopupMenu, CreateWindowExW, DEVICE_NOTIFY_WINDOW_HANDLE, DefWindowProcW,
                DestroyMenu, DestroyWindow, DispatchMessageW, FindWindowW, GetMessageW, GetSystemMetrics, HICON,
                IMAGE_ICON, LR_SHARED, LoadImageW, MF_POPUP, MF_SEPARATOR, MF_STRING, MSG, PBT_APMRESUMEAUTOMATIC,
                PBT_APMSUSPEND, PostMessageW, PostQuitMessage, PostThreadMessageW, RegisterClassW,
                RegisterWindowMessageW, SM_CXSMICON, SM_CYSMICON, SetForegroundWindow, SetMenuDefaultItem,
                TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenuEx, WINDOW_EX_STYLE, WM_APP, WM_CLOSE,
                WM_CONTEXTMENU, WM_DESTROY, WM_ENDSESSION, WM_LBUTTONDBLCLK, WM_NULL, WM_POWERBROADCAST,
                WM_QUERYENDSESSION, WM_WTSSESSION_CHANGE, WNDCLASSW, WS_OVERLAPPED, WTS_SESSION_LOCK,
                WTS_SESSION_UNLOCK,
            },
        },
    },
    core::{HSTRING, PCWSTR, w},
};

use crate::{
    system,
    update::{self, Updater},
};

/// What the engine has to act on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Quit,
    Suspend,
    Resume,
    Lock,
    Unlock,
}

const CLASS: PCWSTR = w!("RollbackEngine");
const ICON_ID: u32 = 1;

/// From the icon.
const ICON_MESSAGE: u32 = WM_APP + 1;
/// From another `Rollback.exe`, started while this one runs.
const OPEN_MESSAGE: u32 = WM_APP + 2;
/// From `Tray::drop`.
const STOP_MESSAGE: u32 = WM_APP + 3;

const OPEN: usize = 1;
const UPDATE: usize = 2;
const QUIT: usize = 3;

/// Number that `build.rs` gives to the icon of the program.
const PROGRAM_ICON: PCWSTR = PCWSTR(1 as _);

/// Windows gives a program 5 seconds to finish when the session ends.
const END_TIMEOUT: Duration = Duration::from_millis(4500);

/// The engine finished its clips and may be closed.
static FINISHED: AtomicBool = AtomicBool::new(false);

/// Asked when the menu opens. Not kept alive from here: dropping them ends their work.
static SERVICES: OnceLock<Weak<Services>> = OnceLock::new();

struct State {
    events: Sender<Event>,
    /// The thread that reads them.
    reader: u32,
    clips: PathBuf,
    updater: Arc<Updater>,
    french: bool,
    /// Sent by the taskbar when it starts again, without its icons.
    taskbar_created: u32,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

pub struct Tray {
    window: isize,
    events: Receiver<Event>,
    thread: Option<JoinHandle<()>>,
}

impl Tray {
    /// Events wake up the thread that calls this. `clips`: the folder that "Open" shows while there is no interface.
    pub fn start(clips: PathBuf, updater: Arc<Updater>) -> Result<Self> {
        let (events, incoming) = channel();
        let (ready, window) = sync_channel(1);
        // SAFETY: no pointer involved.
        let reader = unsafe { GetCurrentThreadId() };
        let thread = thread::Builder::new().name("tray".into()).spawn(move || {
            let window = create_window(events, reader, clips, updater);
            let failed = window.is_err();
            let _ = ready.send(window.map(|window| window.0 as isize));
            if !failed {
                run_messages();
            }
        })?;
        let window = window.recv().map_err(|_| anyhow!("the tray thread stopped"))??;
        Ok(Self { window, events: incoming, thread: Some(thread) })
    }

    /// Once they run: the icon is there first.
    pub fn watch(services: &Arc<Services>) {
        let _ = SERVICES.set(Arc::downgrade(services));
    }

    pub fn next_event(&self) -> Option<Event> {
        self.events.try_recv().ok()
    }
}

impl Drop for Tray {
    /// Removes the icon. The engine must have finished its clips.
    fn drop(&mut self) {
        FINISHED.store(true, Ordering::Release);
        // SAFETY: posting to a window that is gone only fails.
        let _ = unsafe { PostMessageW(Some(HWND(self.window as _)), STOP_MESSAGE, WPARAM(0), LPARAM(0)) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Has the engine that already runs open the interface. False when it does not answer.
pub fn ask_running_engine_to_open() -> bool {
    // It may have just started.
    for _ in 0..50 {
        // SAFETY: the class name is a constant. The message carries nothing.
        unsafe {
            if let Ok(window) = FindWindowW(CLASS, None) {
                // This process has the right to come to the front, as the user just started it.
                system::share_foreground();
                return PostMessageW(Some(window), OPEN_MESSAGE, WPARAM(0), LPARAM(0)).is_ok();
            }
        }
        thread::sleep(Duration::from_millis(100));
    }
    false
}

/// A hidden window: messages meant for every program skip the "message-only" ones.
fn create_window(events: Sender<Event>, reader: u32, clips: PathBuf, updater: Arc<Updater>) -> Result<HWND> {
    // SAFETY: the class and the window belong to this thread, which runs their messages, and
    // the names are constants.
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(on_message),
            hInstance: instance.into(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(windows::core::Error::from_thread()).context("registering the tray window");
        }
        let taskbar_created = RegisterWindowMessageW(w!("TaskbarCreated"));
        let state = State { events, reader, clips, updater, french: system::speaks_french(), taskbar_created };
        STATE.set(Some(state));
        let window = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS,
            w!("Rollback"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .context("creating the tray window")?;

        if let Err(error) = WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION) {
            log::warn!("A locked session will not pause the capture: {error}");
        }
        // Without it, PCs with modern standby do not tell when they sleep.
        if let Err(error) = RegisterSuspendResumeNotification(HANDLE(window.0), DEVICE_NOTIFY_WINDOW_HANDLE) {
            log::warn!("Sleep may not be noticed in time: {error}");
        }
        add_icon(window);
        Ok(window)
    }
}

fn run_messages() {
    let mut message = MSG::default();
    // SAFETY: the message is local. The loop ends with WM_QUIT, or on an error, given as -1.
    unsafe {
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            DispatchMessageW(&message);
        }
    }
}

fn icon_data(window: HWND) -> NOTIFYICONDATAW {
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: ICON_ID,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP,
        uCallbackMessage: ICON_MESSAGE,
        ..Default::default()
    };
    for (to, from) in data.szTip.iter_mut().zip("Rollback".encode_utf16()) {
        *to = from;
    }
    data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
    data
}

/// In the size of the taskbar. Windows keeps it, so it is never freed.
fn program_icon() -> windows::core::Result<HICON> {
    // SAFETY: the number names an icon of this program, or none, which is an error.
    unsafe {
        let program = GetModuleHandleW(None)?;
        let (width, height) = (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON));
        let icon = LoadImageW(Some(program.into()), PROGRAM_ICON, IMAGE_ICON, width, height, LR_SHARED)?;
        Ok(HICON(icon.0))
    }
}

fn add_icon(window: HWND) {
    let mut data = icon_data(window);
    // SAFETY: the structure is local and declares its size.
    unsafe {
        data.hIcon = program_icon().unwrap_or_default();
        // The taskbar may not be there yet when Windows starts. It then calls for icons itself.
        if Shell_NotifyIconW(NIM_ADD, &data).as_bool() {
            let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
        } else {
            log::warn!("The taskbar does not take the icon yet");
        }
    }
}

fn send(event: Event) {
    STATE.with_borrow(|state| {
        if let Some(state) = state {
            let _ = state.events.send(event);
            // It waits for messages, this one only wakes it up.
            // SAFETY: no pointer involved. It fails if that thread is gone, or not waiting yet.
            let _ = unsafe { PostThreadMessageW(state.reader, WM_NULL, WPARAM(0), LPARAM(0)) };
        }
    });
}

fn open() {
    let clips = STATE.with_borrow(|state| state.as_ref().map(|state| state.clips.clone()));
    if let Some(clips) = clips {
        system::open_interface(Some(&clips));
    }
}

unsafe extern "system" fn on_message(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    const NIN_KEYSELECT: u32 = NIN_SELECT | NINF_KEY;
    match message {
        ICON_MESSAGE => match lparam.0 as u32 & 0xFFFF {
            WM_LBUTTONDBLCLK | NIN_KEYSELECT => open(),
            WM_CONTEXTMENU => show_menu(window, wparam),
            _ => {}
        },
        OPEN_MESSAGE => open(),
        WM_POWERBROADCAST => {
            match wparam.0 as u32 {
                PBT_APMSUSPEND => send(Event::Suspend),
                PBT_APMRESUMEAUTOMATIC => send(Event::Resume),
                _ => {}
            }
            return LRESULT(1);
        }
        WM_WTSSESSION_CHANGE => match wparam.0 as u32 {
            WTS_SESSION_LOCK => send(Event::Lock),
            WTS_SESSION_UNLOCK => send(Event::Unlock),
            _ => {}
        },
        WM_CLOSE => send(Event::Quit),
        WM_QUERYENDSESSION => return LRESULT(1),
        WM_ENDSESSION => {
            if wparam.0 != 0 {
                send(Event::Quit);
                // Windows may end the process as soon as this returns.
                let start = Instant::now();
                while !FINISHED.load(Ordering::Acquire) && start.elapsed() < END_TIMEOUT {
                    thread::sleep(Duration::from_millis(20));
                }
            }
        }
        // SAFETY: the window belongs to this thread.
        STOP_MESSAGE => unsafe {
            let _ = DestroyWindow(window);
        },
        // SAFETY: the structure is local and declares its size.
        WM_DESTROY => unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &icon_data(window));
            PostQuitMessage(0);
        },
        _ if STATE.with_borrow(|state| state.as_ref().is_some_and(|state| state.taskbar_created == message)) => {
            add_icon(window);
        }
        // SAFETY: the parameters are those Windows gave.
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}

fn show_menu(window: HWND, position: WPARAM) {
    let Some((french, updater)) =
        STATE.with_borrow(|state| state.as_ref().map(|state| (state.french, state.updater.clone())))
    else {
        return;
    };
    let [open_label, update_label, quit_label, stop_label] = if french {
        ["Ouvrir", "Mettre à jour", "Fermer", "Arrêter l’export et fermer"]
    } else {
        ["Open", "Update", "Quit", "Stop the export and quit"]
    };
    // Negative on a screen to the left of the primary one, or above it.
    let (x, y) = (position.0 as i16, (position.0 >> 16) as i16);
    // SAFETY: the menu is local and destroyed once. The labels are copied by Windows.
    let chosen = unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let _ = AppendMenuW(menu, MF_STRING, OPEN, &HSTRING::from(open_label));
        // Rollback looks for updates and downloads them by itself.
        if matches!(updater.state(), update::State::Ready(_)) {
            let _ = AppendMenuW(menu, MF_STRING, UPDATE, &HSTRING::from(update_label));
        }
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        // An export does not start again by itself: one more click, which says what is lost. Nothing else that
        // ends Rollback goes through here, so the end of the session and the updates never wait for it.
        let exporting = SERVICES.get().and_then(Weak::upgrade).is_some_and(|services| services.is_exporting());
        if exporting && let Ok(confirm) = CreatePopupMenu() {
            let _ = AppendMenuW(confirm, MF_STRING, QUIT, &HSTRING::from(stop_label));
            // Destroyed with the menu it is in.
            let _ = AppendMenuW(menu, MF_POPUP, confirm.0 as usize, &HSTRING::from(quit_label));
        } else {
            let _ = AppendMenuW(menu, MF_STRING, QUIT, &HSTRING::from(quit_label));
        }
        let _ = SetMenuDefaultItem(menu, OPEN as u32, 0);
        // Otherwise the menu would stay open after a click elsewhere, as Microsoft documents.
        let _ = SetForegroundWindow(window);
        let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
        let chosen = TrackPopupMenuEx(menu, flags.0, x.into(), y.into(), window, None);
        let _ = PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        chosen.0 as usize
    };
    match chosen {
        OPEN => open(),
        UPDATE => updater.request(),
        QUIT => send(Event::Quit),
        _ => {}
    }
}
