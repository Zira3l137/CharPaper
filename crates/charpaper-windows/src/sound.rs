use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;

use tracing::debug;
use tracing::warn;
use windows::Win32::Foundation::S_OK;
use windows::Win32::Media::Audio::AudioSessionStateActive;
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::IAudioSessionControl;
use windows::Win32::Media::Audio::IAudioSessionControl2;
use windows::Win32::Media::Audio::IAudioSessionManager2;
use windows::Win32::Media::Audio::IMMDeviceEnumerator;
use windows::Win32::Media::Audio::ISimpleAudioVolume;
use windows::Win32::Media::Audio::MMDeviceEnumerator;
use windows::Win32::Media::Audio::eConsole;
use windows::Win32::Media::Audio::eRender;
use windows::Win32::System::Com::CLSCTX_ALL;
use windows::Win32::System::Com::COINIT_MULTITHREADED;
use windows::Win32::System::Com::CoCreateInstance;
use windows::Win32::System::Com::CoInitializeEx;
use windows::Win32::System::Com::CoUninitialize;
use windows::core::Interface;
use windows::core::Result;

const POLL: Duration = Duration::from_millis(500);
// A peak below this is silence: about -60 dB. A browser tab or a game in the background often
// keeps its stream open and feeds it nothing.
const SILENT: f32 = 0.001;

// Whether another app is making sound on the default speakers, which the app's own sound goes
// to. Asked on a thread of its own: the audio service can be slow to answer, and COM wants a
// thread to say up front how it will be used, which the main thread already did for winit.
pub(crate) struct OtherSound {
    heard: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}

impl OtherSound {
    pub fn start() -> Self {
        let (heard, stop) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let (thread_heard, thread_stop) = (heard.clone(), stop.clone());
        let spawned = thread::Builder::new()
            .name("other sound".into())
            .spawn(move || listen(&thread_heard, &thread_stop));
        if let Err(err) = spawned {
            warn!("cannot watch other apps' sound: {err}");
        }
        Self { heard, stop }
    }

    pub fn heard(&self) -> bool {
        self.heard.load(Ordering::Relaxed)
    }
}

impl Drop for OtherSound {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn listen(heard: &AtomicBool, stop: &AtomicBool) {
    // Every COM object made here must be gone before CoUninitialize, so they live in `poll`.
    // SAFETY: the reserved pointer is null and this worker uses the multithreaded apartment.
    let ready = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    if let Err(err) = ready.ok() {
        warn!("cannot watch other apps' sound: {err}");
        return;
    }
    poll(heard, stop);
    // SAFETY: poll has dropped its interfaces, and initialization succeeded on this thread.
    unsafe { CoUninitialize() };
}

fn poll(heard: &AtomicBool, stop: &AtomicBool) {
    let devices: IMMDeviceEnumerator =
        // SAFETY: this thread initialized COM and the enumerator CLSID is used without aggregation.
        match unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) } {
            Ok(devices) => devices,
            Err(err) => {
                warn!("cannot watch other apps' sound: {err}");
                return;
            }
        };
    let own = std::process::id();
    let mut failing = false;
    while !stop.load(Ordering::Relaxed) {
        // No speakers at all is an error too, and means nothing is heard.
        let playing = match others_playing(&devices, own) {
            Ok(playing) => {
                failing = false;
                playing
            }
            Err(err) => {
                if !failing {
                    debug!("cannot read the audio sessions: {err}");
                }
                failing = true;
                false
            }
        };
        heard.store(playing, Ordering::Relaxed);
        thread::sleep(POLL);
    }
}

// The default device is asked for each time, since it changes when headphones go in.
fn others_playing(devices: &IMMDeviceEnumerator, own: u32) -> Result<bool> {
    // SAFETY: poll keeps COM initialized and these interfaces stay in the same apartment.
    unsafe {
        let speakers = devices.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let manager: IAudioSessionManager2 = speakers.Activate(CLSCTX_ALL, None)?;
        let sessions = manager.GetSessionEnumerator()?;
        for index in 0..sessions.GetCount()? {
            // A session can end while the list is read; it is skipped then.
            if sessions.GetSession(index).is_ok_and(|session| is_heard(&session, own)) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

// Another app's, not Windows' own notification sounds, not muted or turned down to nothing
// in the volume mixer, and loud enough right now.
fn is_heard(session: &IAudioSessionControl, own: u32) -> bool {
    let heard = || -> Result<bool> {
        // SAFETY: the session stays alive in the current thread's COM apartment.
        unsafe {
            if session.GetState()? != AudioSessionStateActive {
                return Ok(false);
            }
            let about: IAudioSessionControl2 = session.cast()?;
            // S_FALSE, for not, counts as success too.
            if about.IsSystemSoundsSession() == S_OK || about.GetProcessId()? == own {
                return Ok(false);
            }
            let volume: ISimpleAudioVolume = session.cast()?;
            if volume.GetMute()?.as_bool() || volume.GetMasterVolume()? <= 0.0 {
                return Ok(false);
            }
            let meter: IAudioMeterInformation = session.cast()?;
            Ok(meter.GetPeakValue()? > SILENT)
        }
    };
    heard().unwrap_or(false)
}
