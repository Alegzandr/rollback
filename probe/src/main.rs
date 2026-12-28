//! Two tones on the default device, one of them with a flag. What does a loopback hear?
use std::{f32::consts::TAU, thread, time::{Duration, Instant}, mem::ManuallyDrop, sync::mpsc};
use windows::{Win32::{Media::Audio::*, System::Com::{*, StructuredStorage::*}, System::Variant::VT_BLOB}, core::*};
const RATE: u32 = 48000;
fn format(channels: u16) -> WAVEFORMATEX {
    WAVEFORMATEX { wFormatTag: 3, nChannels: channels, nSamplesPerSec: RATE, nAvgBytesPerSec: RATE * 4 * channels as u32, nBlockAlign: 4 * channels, wBitsPerSample: 32, cbSize: 0 }
}
fn device() -> Result<IMMDevice> { unsafe {
    let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    e.GetDefaultAudioEndpoint(eRender, eConsole)
}}
fn tone(hz: f32, flags: u32, seconds: f32) -> Result<()> { unsafe {
    let c: IAudioClient = device()?.Activate(CLSCTX_ALL, None)?;
    c.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY | flags, 2_000_000, 0, &format(1), None)?;
    let r: IAudioRenderClient = c.GetService()?;
    let size = c.GetBufferSize()?; let mut n = 0u32; c.Start()?;
    let s = Instant::now();
    while s.elapsed().as_secs_f32() < seconds {
        let free = size - c.GetCurrentPadding()?;
        let b = r.GetBuffer(free)? as *mut f32;
        for i in 0..free { *b.add(i as usize) = 0.2 * (TAU * hz * ((n + i) % RATE) as f32 / RATE as f32).sin(); }
        n += free; r.ReleaseBuffer(free, 0)?; thread::sleep(Duration::from_millis(20));
    }
    c.Stop()
}}
#[allow(dead_code)]
fn hear(c: IAudioClient, flags: u32) -> Result<()> { unsafe {
    c.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY | flags, 2_000_000, 0, &format(1), None)?;
    let r: IAudioCaptureClient = c.GetService()?; c.Start()?;
    let mut all = Vec::new(); let s = Instant::now();
    while s.elapsed().as_secs_f32() < 5.0 {
        while r.GetNextPacketSize()? > 0 {
            let (mut p, mut n, mut f) = (std::ptr::null_mut(), 0, 0);
            r.GetBuffer(&mut p, &mut n, &mut f, None, None)?;
            for i in 0..n as usize { all.push(if f & 2 != 0 { 0.0 } else { *(p as *const f32).add(i) }); }
            r.ReleaseBuffer(n)?;
        }
        thread::sleep(Duration::from_millis(5));
    }
    // tone A alone 0-1.5, both 1.5-3.5, A alone
    for (k, part) in all.chunks(RATE as usize / 2).enumerate() {
        let level = |hz: f32| { let (mut a, mut b) = (0f32, 0f32); for (i, x) in part.iter().enumerate() { let t = TAU * hz * i as f32 / RATE as f32; a += x * t.cos(); b += x * t.sin(); } 2.0 * (a * a + b * b).sqrt() / part.len() as f32 };
        println!("  {:.1}s game {:.3} own {:.3}", k as f32 / 2.0, level(440.0), level(1000.0));
    }
    Ok(())
}}
#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Done(mpsc::Sender<()>);
impl IActivateAudioInterfaceCompletionHandler_Impl for Done_Impl {
    fn ActivateCompleted(&self, _: Ref<IActivateAudioInterfaceAsyncOperation>) -> Result<()> { let _ = self.0.send(()); Ok(()) }
}
fn excluding(pid: u32) -> Result<IAudioClient> { unsafe {
    let mut p = AUDIOCLIENT_ACTIVATION_PARAMS { ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK, Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 { ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS { TargetProcessId: pid, ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE } } };
    let v = ManuallyDrop::new(PROPVARIANT { Anonymous: PROPVARIANT_0 { Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 { vt: VT_BLOB, wReserved1: 0, wReserved2: 0, wReserved3: 0, Anonymous: PROPVARIANT_0_0_0 { blob: BLOB { cbSize: size_of_val(&p) as u32, pBlobData: (&raw mut p).cast() } } }) } });
    let (tx, rx) = mpsc::channel();
    let h: IActivateAudioInterfaceCompletionHandler = Done(tx).into();
    let op = ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &IAudioClient::IID, Some(&*v), &h)?;
    let _ = rx.recv();
    let (mut r, mut u) = (HRESULT(0), None); op.GetActivateResult(&mut r, &mut u)?; r.ok()?;
    u.unwrap().cast()
}}
fn onset(c: IAudioClient, from: Instant) -> Result<(f32, u64, Vec<f32>)> { unsafe {
    c.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, 2_000_000, 0, &format(1), None)?;
    let r: IAudioCaptureClient = c.GetService()?; c.Start()?;
    let ready = from.elapsed().as_secs_f32() * 1000.0;
    let (mut first, mut own) = (0, Vec::new()); let s = Instant::now(); let mut all = Vec::new();
    while s.elapsed().as_secs_f32() < 5.0 {
        while r.GetNextPacketSize()? > 0 {
            let (mut p, mut n, mut f, mut q) = (std::ptr::null_mut(), 0, 0, 0u64);
            r.GetBuffer(&mut p, &mut n, &mut f, None, Some(&mut q))?;
            for i in 0..n as usize { let x = if f & 2 != 0 { 0.0 } else { *(p as *const f32).add(i) }; if first == 0 && x.abs() > 0.02 { first = q + i as u64 * 10_000_000 / RATE as u64; } all.push(x); }
            r.ReleaseBuffer(n)?;
        }
        thread::sleep(Duration::from_millis(5));
    }
    for part in all.chunks(RATE as usize / 2) {
        let level = |hz: f32| { let (mut a, mut b) = (0f32, 0f32); for (i, x) in part.iter().enumerate() { let t = TAU * hz * i as f32 / RATE as f32; a += x * t.cos(); b += x * t.sin(); } 2.0 * (a * a + b * b).sqrt() / part.len() as f32 };
        own.push(level(440.0)); own.push(level(1000.0));
    }
    Ok((ready, first, own))
}}
fn main() -> Result<()> {
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) { Some("game") => return tone(440.0, 0, 4.0), Some("own") => { thread::sleep(Duration::from_secs(2)); return tone(1000.0, 0, 1.0) } _ => {} }
    for _ in 0..3 {
        let mut own = std::process::Command::new(&args[0]).arg("own").spawn().unwrap();
        let pid = own.id();
        let a = thread::spawn(move || { unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); } let t = Instant::now(); excluding(pid).and_then(|c| onset(c, t)) });
        let b = thread::spawn(move || { unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); } let t = Instant::now(); unsafe { device()?.Activate(CLSCTX_ALL, None) }.and_then(|c| onset(c, t)) });
        thread::sleep(Duration::from_secs(1));
        let mut game = std::process::Command::new(&args[0]).arg("game").spawn().unwrap();
        let (a, b) = (a.join().unwrap()?, b.join().unwrap()?);
        println!("exclusion ready {:.0} ms, device ready {:.0} ms, exclusion minus device {:.2} ms", a.0, b.0, (a.1 as f64 - b.1 as f64) / 1e4);
        println!("exclusion (game, own) {:.2?}\ndevice {:.2?}", a.2, b.2);
        let _ = own.wait(); let _ = game.wait();
    }
    Ok(())
}
