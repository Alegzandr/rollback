//! The sound devices of the PC, and a capture of its sound that leaves Rollback out.

use std::{
    mem::ManuallyDrop,
    ptr,
    sync::{
        Once,
        atomic::{AtomicBool, Ordering},
        mpsc::{Sender, channel},
    },
    thread,
    time::Duration,
};

use anyhow::{Context, Result};
use windows::{
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Media::Audio::{
            AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
            AUDCLNT_STREAMFLAGS_LOOPBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, AUDIOCLIENT_ACTIVATION_PARAMS,
            AUDIOCLIENT_ACTIVATION_PARAMS_0, AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS, ActivateAudioInterfaceAsync, DEVICE_STATE_ACTIVE, EDataFlow,
            IActivateAudioInterfaceAsyncOperation, IActivateAudioInterfaceCompletionHandler,
            IActivateAudioInterfaceCompletionHandler_Impl, IAudioCaptureClient, IAudioClient, IMMDevice,
            IMMDeviceEnumerator, MMDeviceEnumerator, PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE,
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, WAVEFORMATEX, eCapture, eCommunications, eConsole, eRender,
        },
        System::{
            Com::{
                BLOB, CLSCTX_ALL, CoCreateInstance, CoIncrementMTAUsage, CoTaskMemFree, STGM_READ,
                StructuredStorage::{PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0},
            },
            Variant::VT_BLOB,
        },
    },
    core::{HRESULT, HSTRING, IUnknown, Interface, PWSTR, Ref, implement},
};

/// Of the sound handed over, 32-bit floats in stereo.
pub const SAMPLE_RATE: u32 = 48_000;
pub const CHANNELS: usize = 2;

const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;

/// In units of 100 nanoseconds: 200 ms, far more than the time between two reads.
const BUFFER: i64 = 2_000_000;

const READ_EVERY: Duration = Duration::from_millis(5);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Speakers and headphones, whose sound is recorded.
    Output,
    Microphone,
}

/// A device that is plugged and turned on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// Windows keeps it for the same device in the same socket.
    pub id: String,
    /// In the language of Windows.
    pub name: String,
    /// The one recorded when the settings follow Windows.
    pub is_default: bool,
}

fn enumerator() -> Result<IMMDeviceEnumerator> {
    static COM: Once = Once::new();
    COM.call_once(|| {
        // Every thread may then call COM, and nothing has to be undone.
        // SAFETY: takes nothing. Kept until the process ends.
        let _ = unsafe { CoIncrementMTAUsage() };
    });
    // SAFETY: a plain COM call, with the class that implements this interface.
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None::<&IUnknown>, CLSCTX_ALL) }.context("listing sound devices")
}

/// Takes the text and gives its memory back.
fn take(text: PWSTR) -> String {
    // SAFETY: Windows gave this text, which ends with a zero and is ours to free.
    unsafe {
        let copy = text.to_string().unwrap_or_default();
        CoTaskMemFree(Some(text.0.cast()));
        copy
    }
}

pub fn devices(kind: Kind) -> Result<Vec<Device>> {
    let (flow, role): (EDataFlow, _) = match kind {
        Kind::Output => (eRender, eConsole),
        // Like OBS.
        Kind::Microphone => (eCapture, eCommunications),
    };
    let enumerator = enumerator()?;
    // SAFETY: plain COM calls on interfaces that live through them.
    unsafe {
        // Fails when there is no device at all.
        let default = enumerator.GetDefaultAudioEndpoint(flow, role).and_then(|device| device.GetId()).map(take).ok();
        let list = enumerator.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
        let describe = |index| -> Result<Device> {
            let device: IMMDevice = list.Item(index)?;
            let id = take(device.GetId()?);
            let name = device.OpenPropertyStore(STGM_READ)?.GetValue(&PKEY_Device_FriendlyName)?.to_string();
            Ok(Device { is_default: Some(&id) == default.as_ref(), id, name })
        };
        // A device may leave during the listing.
        Ok((0..list.GetCount()?).filter_map(|index| describe(index).ok()).collect())
    }
}

/// Whether this device can be recorded now.
pub fn is_plugged(id: &str) -> bool {
    enumerator().is_ok_and(|enumerator| {
        // SAFETY: plain COM calls, and the text outlives them.
        unsafe { enumerator.GetDevice(&HSTRING::from(id)).and_then(|device| device.GetState()) }
            .is_ok_and(|state| state == DEVICE_STATE_ACTIVE)
    })
}

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Activated(Sender<()>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Activated_Impl {
    fn ActivateCompleted(&self, _: Ref<IActivateAudioInterfaceAsyncOperation>) -> windows::core::Result<()> {
        let _ = self.0.send(());
        Ok(())
    }
}

/// Everything the PC plays, on every device, except this process and those it started.
fn open_without_rollback() -> Result<IAudioClient> {
    // Also gets COM ready.
    enumerator()?;
    let mut parameters = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: std::process::id(),
                ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE,
            },
        },
    };
    let blob = BLOB { cbSize: size_of_val(&parameters) as u32, pBlobData: (&raw mut parameters).cast() };
    // Never dropped, as Windows would free the parameters, which are not its own.
    let variant = ManuallyDrop::new(PROPVARIANT {
        Anonymous: PROPVARIANT_0 {
            Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                vt: VT_BLOB,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: PROPVARIANT_0_0_0 { blob },
            }),
        },
    });
    let (sender, done) = channel();
    let handler: IActivateAudioInterfaceCompletionHandler = Activated(sender).into();
    // SAFETY: the parameters live until the operation is over.
    unsafe {
        let operation = ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&*variant),
            &handler,
        )?;
        done.recv()?;
        let (mut result, mut client) = (HRESULT(0), None);
        operation.GetActivateResult(&mut result, &mut client)?;
        result.ok()?;
        Ok(client.context("no audio client")?.cast()?)
    }
}

/// Hands over what the PC plays without Rollback, until `stop`. Each piece comes with its time in
/// nanoseconds, on the clock of OBS.
pub fn capture_without_rollback(stop: &AtomicBool, mut hear: impl FnMut(&[f32], u64)) -> Result<()> {
    let client = open_without_rollback().context("opening the capture")?;
    let frame = (CHANNELS * size_of::<f32>()) as u16;
    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_IEEE_FLOAT,
        nChannels: CHANNELS as u16,
        nSamplesPerSec: SAMPLE_RATE,
        nAvgBytesPerSec: SAMPLE_RATE * u32::from(frame),
        nBlockAlign: frame,
        wBitsPerSample: 32,
        cbSize: 0,
    };
    let flags =
        AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
    // SAFETY: the format is local. Each buffer is read whole, in the format asked for, before it
    // is given back.
    unsafe {
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, BUFFER, 0, &format, None)?;
        let capture: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        while !stop.load(Ordering::Relaxed) {
            while capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags, mut time) = (ptr::null_mut(), 0, 0, 0);
                capture.GetBuffer(&mut data, &mut frames, &mut flags, None, Some(&mut time))?;
                let count = frames as usize * CHANNELS;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                    hear(&vec![0.0; count], time * 100);
                } else {
                    hear(std::slice::from_raw_parts(data.cast(), count), time * 100);
                }
                capture.ReleaseBuffer(frames)?;
            }
            thread::sleep(READ_EVERY);
        }
        client.Stop()?;
    }
    Ok(())
}
