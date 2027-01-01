//! A tiny game for tests: asks for exclusive fullscreen, then keeps changing colour.
//! `cargo run --example fullscreen_game -- SECONDS [WIDTH HEIGHT]`
//! With a size, it first switches the screen to it, as games do, until it quits.
//! With `REFUSE_HOOKS=1`, Windows keeps foreign libraries out of it, as an anti-cheat would.
//! With `STILL=1`, it always shows the same picture.
//! With `HIDE=1`, its window is kept out of captures.

use std::time::{Duration, Instant};

use windows::{
    Win32::{
        Foundation::{HMODULE, HWND, LPARAM, LRESULT, WPARAM},
        Graphics::{
            Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP},
            Direct3D11::{
                D3D11_CREATE_DEVICE_FLAG, D3D11_SDK_VERSION, D3D11CreateDeviceAndSwapChain, ID3D11RenderTargetView,
                ID3D11Texture2D,
            },
            Dxgi::{
                Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_MODE_DESC, DXGI_SAMPLE_DESC},
                DXGI_PRESENT, DXGI_SWAP_CHAIN_DESC, DXGI_USAGE_RENDER_TARGET_OUTPUT,
            },
            Gdi::{CDS_FULLSCREEN, ChangeDisplaySettingsW, DEVMODEW, DM_PELSHEIGHT, DM_PELSWIDTH},
        },
        System::Threading::{ProcessSignaturePolicy, SetProcessMitigationPolicy},
        UI::Input::KeyboardAndMouse::{KEYBD_EVENT_FLAGS, keybd_event},
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DispatchMessageW, GetSystemMetrics, MSG, PM_REMOVE, PeekMessageW,
            RegisterClassW, SM_CXSCREEN, SM_CYSCREEN, SetForegroundWindow, SetWindowDisplayAffinity,
            WDA_EXCLUDEFROMCAPTURE, WINDOW_EX_STYLE, WNDCLASSW, WS_POPUP, WS_VISIBLE,
        },
    },
    core::{Result, w},
};

unsafe extern "system" fn window_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: forwards exactly what Windows passed.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

fn main() -> Result<()> {
    let numbers: Vec<u32> = std::env::args().skip(1).map(|text| text.parse().expect("a number")).collect();
    let seconds = numbers.first().copied().unwrap_or(30);

    // SAFETY: a single thread owns the window and the device, and every structure passed to
    // Windows is local and outlives the call.
    unsafe {
        if std::env::var_os("REFUSE_HOOKS").is_some() {
            // The first bit: only libraries signed by Microsoft.
            let policy = 1u32;
            SetProcessMitigationPolicy(ProcessSignaturePolicy, (&raw const policy).cast(), size_of_val(&policy))?;
        }
        if let [_, width, height] = numbers[..] {
            let mode = DEVMODEW {
                dmSize: size_of::<DEVMODEW>() as u16,
                dmFields: DM_PELSWIDTH | DM_PELSHEIGHT,
                dmPelsWidth: width,
                dmPelsHeight: height,
                ..Default::default()
            };
            println!("Switching to {width}x{height}: {:?}", ChangeDisplaySettingsW(Some(&mode), CDS_FULLSCREEN));
        }
        let (width, height) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let class = WNDCLASSW { lpfnWndProc: Some(window_proc), lpszClassName: w!("TestGame"), ..Default::default() };
        RegisterClassW(&class);
        let window = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("TestGame"),
            w!("Test game"),
            WS_POPUP | WS_VISIBLE,
            0,
            0,
            width,
            height,
            None,
            None,
            None,
            None,
        )?;
        if std::env::var_os("HIDE").is_some() {
            SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE)?;
        }
        // Windows only lets the program with the last input come to the front. This key is none.
        keybd_event(0, 0, KEYBD_EVENT_FLAGS(0), 0);
        let _ = SetForegroundWindow(window);

        let description = DXGI_SWAP_CHAIN_DESC {
            BufferDesc: DXGI_MODE_DESC {
                Width: width as u32,
                Height: height as u32,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                ..Default::default()
            },
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 1,
            OutputWindow: window,
            Windowed: true.into(),
            ..Default::default()
        };
        let (mut swap_chain, mut device, mut context) = (None, None, None);
        let mut created = Ok(());
        for driver in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
            created = D3D11CreateDeviceAndSwapChain(
                None,
                driver,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_FLAG(0),
                None,
                D3D11_SDK_VERSION,
                Some(&description),
                Some(&mut swap_chain),
                Some(&mut device),
                None,
                Some(&mut context),
            );
            if created.is_ok() {
                break;
            }
        }
        created?;
        let (Some(swap_chain), Some(device), Some(context)) = (swap_chain, device, context) else {
            panic!("no Direct3D device");
        };
        match swap_chain.SetFullscreenState(true, None) {
            Ok(()) => println!("Exclusive fullscreen"),
            Err(error) => println!("Borderless, exclusive fullscreen refused: {error}"),
        }

        let mut target: Option<ID3D11RenderTargetView> = None;
        {
            let buffer: ID3D11Texture2D = swap_chain.GetBuffer(0)?;
            device.CreateRenderTargetView(&buffer, None, Some(&mut target))?;
        }
        let target = target.expect("a render target");

        let still = std::env::var_os("STILL").is_some();
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(seconds.into()) {
            let mut message = MSG::default();
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&message);
            }
            let phase = if still { 0.5 } else { start.elapsed().as_secs_f32().fract() };
            context.ClearRenderTargetView(&target, &[0.3 + phase * 0.6, 0.6, 0.9 - phase * 0.6, 1.0]);
            swap_chain.Present(1, DXGI_PRESENT(0)).ok()?;
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = swap_chain.SetFullscreenState(false, None);
    }
    Ok(())
}
