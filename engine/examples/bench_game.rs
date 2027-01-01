//! A game for measures: a detailed moving scene, always the same, that times itself. No PresentMon,
//! so nothing looks into another program, and no administrator rights.
//! `cargo run --release --example bench_game -- RECORD [OPTIONS]`
//!
//!   --exclusive         true exclusive fullscreen, otherwise a borderless window
//!   --size WIDTHxHEIGHT switches the screen to it, as games do, until it quits
//!   --load STEPS        work of the graphics card for each pixel
//!   --work ROUNDS       work of the processor for each frame
//!   --cap FPS           limits the frame rate
//!   --hdr               shows patches of known brightness in HDR instead of the scene
//!
//! It quits with Escape, or when its standard input closes. RECORD then receives three 64-bit floats
//! for each frame, in seconds of the performance counter: its start, the end of its Present, and when
//! the graphics card finished it. For exclusive fullscreen without the optimizations of Windows,
//! start it with `__COMPAT_LAYER=DISABLEDXMAXIMIZEDWINDOWEDMODE`.
//!
//! The top left corner holds the time in milliseconds, 24 squares of 40 pixels from the highest bit, so
//! that each picture of a clip tells when it was drawn.

use std::{
    io::{Read, Write},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{CloseHandle, HMODULE, HWND, LPARAM, LRESULT, WPARAM},
        Graphics::{
            Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST, Fxc::D3DCompile},
            Direct3D11::*,
            Dxgi::{Common::*, *},
            Gdi::{CDS_FULLSCREEN, ChangeDisplaySettingsW, DEVMODEW, DM_PELSHEIGHT, DM_PELSWIDTH},
        },
        System::{
            Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
            Power::{ES_CONTINUOUS, ES_DISPLAY_REQUIRED, SetThreadExecutionState},
            Threading::{CreateEventW, WaitForSingleObject},
        },
        UI::{
            HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
            Input::KeyboardAndMouse::{KEYBD_EVENT_FLAGS, VK_ESCAPE, keybd_event},
            WindowsAndMessaging::*,
        },
    },
    core::{Interface, PCSTR, Result, s, w},
};

const SHADER: &str = r#"
cbuffer Frame : register(b0) { float2 size; float time; uint stamp; uint load; uint hdr; float2 unused; };

float4 vertex(uint id : SV_VertexID) : SV_Position {
    return float4(id == 2 ? 3 : -1, id == 1 ? 3 : -1, 0, 1);
}

float hash(float2 p) {
    uint2 q = uint2(int2(p)) * uint2(1597334673u, 3812015801u);
    return float((q.x ^ q.y) * 1597334673u) / 4294967295.0;
}

float noise(float2 p) {
    float2 i = floor(p), f = frac(p);
    f = f * f * (3 - 2 * f);
    return lerp(lerp(hash(i), hash(i + float2(1, 0)), f.x), lerp(hash(i + float2(0, 1)), hash(i + 1), f.x), f.y);
}

float ground(float2 p) {
    return noise(p * 0.35) * 2.2 + noise(p * 1.1) * 0.7 + noise(p * 3.7) * 0.15;
}

float4 pixel(float4 position : SV_Position) : SV_Target {
    if (position.y < 40 && position.x < 960) {
        uint bit = 23 - uint(position.x / 40);
        float lit = (stamp >> bit) & 1;
        return float4(lit.xxx, 1);
    }
    if (hdr) {
        // 1 is 80 nits. Whites of 100, 200, 400 and 800 nits, then the primary colors at 200.
        static const float3 patches[8] = {
            float3(1.25, 1.25, 1.25), float3(2.5, 2.5, 2.5), float3(5, 5, 5), float3(10, 10, 10),
            float3(2.5, 0, 0), float3(0, 2.5, 0), float3(0, 0, 2.5), float3(0, 0, 0)
        };
        return float4(patches[min(7, uint(position.x * 8 / size.x))], 1);
    }
    // A flight over hills, with quick turns like a player's. It loops every 10 seconds.
    float loop = time * 0.6283185;
    float yaw = sin(loop) * 0.9 + sin(loop * 7) * 0.25;
    float3 eye = float3(sin(loop) * 12, 3.6, cos(loop) * 12);
    float2 view = (position.xy * 2 - size) / size.y * float2(1, -1);
    float3 ray = normalize(float3(view, 1.3));
    ray.xz = float2(ray.x * cos(yaw) + ray.z * sin(yaw), ray.z * cos(yaw) - ray.x * sin(yaw));
    float distance = 0.1;
    float3 at = eye;
    [loop] for (uint i = 0; i < load; i++) {
        at = eye + ray * distance;
        distance += clamp((at.y - ground(at.xz)) * 0.35, 0.004, 1.5);
    }
    float2 near = float2(0.02, 0);
    float height = ground(at.xz);
    float3 normal = normalize(float3(height - ground(at.xz + near.xy), 0.02, height - ground(at.xz + near.yx)));
    float light = 0.25 + 0.75 * saturate(dot(normal, normalize(float3(0.5, 0.8, -0.3))));
    float grain = noise(at.xz * 23) * 0.5 + noise(at.xz * 71) * 0.5;
    float3 earth = lerp(float3(0.20, 0.34, 0.12), float3(0.55, 0.43, 0.30), saturate(height * 0.45)) * (0.5 + grain);
    float3 sky = lerp(float3(0.75, 0.83, 0.92), float3(0.25, 0.45, 0.80), saturate(ray.y * 2));
    float3 color = lerp(earth * light, sky, smoothstep(14, 32, distance));
    // Shots and sparks.
    float2 cell = floor(position.xy / 90);
    float spark = step(0.985, hash(cell + floor(time * 20) * 17));
    color += spark * float3(1.0, 0.6, 0.2) * saturate(1 - length(frac(position.xy / 90) - 0.5) * 2.5);
    return float4(saturate(color), 1);
}
"#;

#[repr(C)]
struct Frame {
    size: [f32; 2],
    time: f32,
    stamp: u32,
    load: u32,
    hdr: u32,
    unused: [f32; 2],
}

static QUIT: AtomicBool = AtomicBool::new(false);

extern "system" fn window_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_CLOSE => QUIT.store(true, Ordering::Relaxed),
        WM_KEYDOWN if wparam.0 == VK_ESCAPE.0 as usize => QUIT.store(true, Ordering::Relaxed),
        WM_SETCURSOR => unsafe {
            SetCursor(None);
        },
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}

fn seconds() -> f64 {
    let (mut count, mut frequency) = (0, 0);
    unsafe {
        let _ = QueryPerformanceCounter(&mut count);
        let _ = QueryPerformanceFrequency(&mut frequency);
    }
    count as f64 / frequency as f64
}

fn compile(entry: PCSTR, target: PCSTR) -> Result<Vec<u8>> {
    let (mut code, mut errors) = (None, None);
    unsafe {
        let compiled = D3DCompile(
            SHADER.as_ptr().cast(),
            SHADER.len(),
            None,
            None,
            None,
            entry,
            target,
            0,
            0,
            &mut code,
            Some(&mut errors),
        );
        if let (Err(_), Some(errors)) = (&compiled, errors) {
            let text = std::slice::from_raw_parts(errors.GetBufferPointer().cast::<u8>(), errors.GetBufferSize());
            eprintln!("{}", String::from_utf8_lossy(text));
        }
        compiled?;
        let code = code.expect("a compiled shader");
        Ok(std::slice::from_raw_parts(code.GetBufferPointer().cast::<u8>(), code.GetBufferSize()).to_vec())
    }
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |name: &str| args.iter().position(|arg| arg == name).and_then(|at| args.get(at + 1));
    let number = |name: &str, default: u32| value(name).map_or(default, |text| text.parse().expect("a number"));
    let record = args.first().expect("the file of the record").clone();
    let exclusive = args.iter().any(|arg| arg == "--exclusive");
    let hdr = args.iter().any(|arg| arg == "--hdr");
    let (load, work, cap) = (number("--load", 60), number("--work", 0), number("--cap", 0));

    thread::spawn(|| {
        let _ = std::io::stdin().read_to_end(&mut Vec::new());
        QUIT.store(true, Ordering::Relaxed);
    });

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED);
        if let Some(size) = value("--size") {
            let (width, height) = size.split_once('x').expect("WIDTHxHEIGHT");
            let mode = DEVMODEW {
                dmSize: size_of::<DEVMODEW>() as u16,
                dmFields: DM_PELSWIDTH | DM_PELSHEIGHT,
                dmPelsWidth: width.parse().expect("a width"),
                dmPelsHeight: height.parse().expect("a height"),
                ..Default::default()
            };
            println!("Switching to {size}: {:?}", ChangeDisplaySettingsW(Some(&mode), CDS_FULLSCREEN));
        }
        let (width, height) = (GetSystemMetrics(SM_CXSCREEN) as u32, GetSystemMetrics(SM_CYSCREEN) as u32);
        let class = WNDCLASSW { lpfnWndProc: Some(window_proc), lpszClassName: w!("BenchGame"), ..Default::default() };
        RegisterClassW(&class);
        let window = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("BenchGame"),
            w!("Bench game"),
            WS_POPUP | WS_VISIBLE,
            0,
            0,
            width as i32,
            height as i32,
            None,
            None,
            None,
            None,
        )?;
        // Windows only lets the program with the last input come to the front. This key is none.
        keybd_event(0, 0, KEYBD_EVENT_FLAGS(0), 0);
        let _ = SetForegroundWindow(window);

        let (mut device, mut context) = (None, None);
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_FLAG(0),
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )?;
        let device: ID3D11Device5 = device.expect("a device").cast()?;
        let context: ID3D11DeviceContext4 = context.expect("a context").cast()?;
        let dxgi: IDXGIDevice1 = device.cast()?;
        // One frame in advance at most, as games that care about latency do.
        dxgi.SetMaximumFrameLatency(1)?;
        let factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
        let description = DXGI_SWAP_CHAIN_DESC1 {
            Width: width,
            Height: height,
            Format: if hdr { DXGI_FORMAT_R16G16B16A16_FLOAT } else { DXGI_FORMAT_R8G8B8A8_UNORM },
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: if exclusive { 1 } else { 3 },
            // The old way of presenting is the one that takes the screen away from captures.
            SwapEffect: if exclusive { DXGI_SWAP_EFFECT_DISCARD } else { DXGI_SWAP_EFFECT_FLIP_DISCARD },
            Flags: if exclusive { 0 } else { DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING.0 as u32 },
            ..Default::default()
        };
        let swap_chain = factory.CreateSwapChainForHwnd(&device, window, &description, None, None)?;
        if hdr {
            swap_chain.cast::<IDXGISwapChain3>()?.SetColorSpace1(DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709)?;
        }
        if exclusive {
            swap_chain.SetFullscreenState(true, None)?;
        }
        println!("{width}x{height}, {}", if exclusive { "exclusive fullscreen" } else { "borderless" });

        let (code, mut vertex, mut pixel) = (compile(s!("vertex"), s!("vs_5_0"))?, None, None);
        device.CreateVertexShader(&code, None, Some(&mut vertex))?;
        device.CreatePixelShader(&compile(s!("pixel"), s!("ps_5_0"))?, None, Some(&mut pixel))?;
        let constants = D3D11_BUFFER_DESC {
            ByteWidth: size_of::<Frame>() as u32,
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
            ..Default::default()
        };
        let mut buffer = None;
        device.CreateBuffer(&constants, None, Some(&mut buffer))?;
        let buffer = buffer.expect("a buffer");

        // Another thread waits for the end of each frame on the graphics card.
        let mut fence: Option<ID3D11Fence> = None;
        device.CreateFence(0, D3D11_FENCE_FLAG_NONE, &mut fence)?;
        let fence = fence.expect("a fence");
        let (frames, started) = mpsc::channel::<(u64, f64, f64)>();
        let waited = fence.clone();
        let waiting = thread::spawn(move || {
            let event = CreateEventW(None, false, false, None).expect("an event");
            let mut rows = Vec::with_capacity(1 << 20);
            for (number, start, presented) in started {
                if waited.GetCompletedValue() < number {
                    waited.SetEventOnCompletion(number, event).expect("a notice");
                    WaitForSingleObject(event, 1000);
                }
                rows.push([start, presented, seconds()]);
            }
            let _ = CloseHandle(event);
            rows
        });

        let mut target: Option<ID3D11RenderTargetView> = None;
        let mut memory: Vec<u32> = (0..1 << 18).collect();
        let mut number = 0u64;
        let mut next = Instant::now();
        let view = D3D11_VIEWPORT { Width: width as f32, Height: height as f32, MaxDepth: 1.0, ..Default::default() };
        while !QUIT.load(Ordering::Relaxed) {
            if cap > 0 {
                next += Duration::from_secs_f64(1.0 / f64::from(cap));
                while Instant::now() < next {
                    std::hint::spin_loop();
                }
            }
            let start = seconds();
            let mut message = MSG::default();
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&message);
            }
            // What a game computes: jumps all over its memory.
            let mut at = number as usize;
            for round in 0..work {
                at = (at * 1_664_525 + 1_013_904_223) & (memory.len() - 1);
                memory[at] = memory[at].wrapping_add(round);
            }
            if target.is_none() {
                let back: ID3D11Texture2D = swap_chain.GetBuffer(0)?;
                device.CreateRenderTargetView(&back, None, Some(&mut target))?;
            }
            let frame = Frame {
                size: [width as f32, height as f32],
                time: (start % 10.0) as f32,
                stamp: (start * 1000.0) as u64 as u32 & 0xFF_FFFF,
                load,
                hdr: hdr.into(),
                unused: [0.0; 2],
            };
            context.UpdateSubresource(&buffer, 0, None, (&raw const frame).cast(), 0, 0);
            context.OMSetRenderTargets(Some(&[target.clone()]), None);
            context.RSSetViewports(Some(&[view]));
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.VSSetShader(vertex.as_ref(), None);
            context.PSSetShader(pixel.as_ref(), None);
            context.PSSetConstantBuffers(0, Some(&[Some(buffer.clone())]));
            context.Draw(3, 0);
            number += 1;
            context.Signal(&fence, number)?;
            let flags = if exclusive { DXGI_PRESENT(0) } else { DXGI_PRESENT_ALLOW_TEARING };
            swap_chain.Present(0, flags).ok()?;
            let _ = frames.send((number, start, seconds()));
        }
        if exclusive {
            let mut still = Default::default();
            let _ = swap_chain.GetFullscreenState(Some(&mut still), None);
            println!("Exclusive until the end: {}", still.as_bool());
            let _ = swap_chain.SetFullscreenState(false, None);
        }
        drop(frames);
        let rows = waiting.join().expect("the record");
        let bytes: Vec<u8> = rows.iter().flatten().flat_map(|value| value.to_le_bytes()).collect();
        std::fs::File::create(&record).and_then(|mut file| file.write_all(&bytes)).expect("a record written");
        println!("{} frames", rows.len());
    }
    Ok(())
}
