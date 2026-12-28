//! Opt-in Windows session meters only. Never open a recording stream.
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};
use windows::{
    core::{Interface, PWSTR},
    Win32::{
        Foundation::CloseHandle,
        Media::Audio::{Endpoints::IAudioMeterInformation, *},
        System::{Com::*, Threading::*},
    },
};

pub struct Monitor {
    active: Arc<AtomicBool>,
    _stop: mpsc::Sender<()>,
}
impl Monitor {
    pub fn start() -> Self {
        let (stop, rx) = mpsc::channel();
        let active = Arc::new(AtomicBool::new(false));
        let flag = active.clone();
        let _ = std::thread::Builder::new()
            .name("discord-meter".into())
            .spawn(move || {
                // SAFETY: Dedicated MTA thread. All session interfaces are dropped here before uninitializing.
                unsafe {
                    if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
                        return;
                    }
                    {
                        let mut meters = vec![];
                        let mut last = None;
                        let mut tick = 0;
                        loop {
                            if tick == 0 {
                                meters = discover().unwrap_or_default();
                            }
                            tick = (tick + 1) % 16;
                            if meters
                                .iter()
                                .any(|meter| meter.GetPeakValue().unwrap_or(0.) > 0.025)
                            {
                                last = Some(Instant::now())
                            }
                            flag.store(
                                last.is_some_and(|t| t.elapsed() < Duration::from_millis(1150)),
                                Ordering::Relaxed,
                            );
                            if rx.recv_timeout(Duration::from_millis(90))
                                != Err(mpsc::RecvTimeoutError::Timeout)
                            {
                                break;
                            }
                        }
                    }
                    CoUninitialize();
                }
            });
        Self {
            active,
            _stop: stop,
        }
    }
    pub fn active(&self) -> bool {
        self.active.load(Ordering::Relaxed)
    }
}

fn discord(pid: u32) -> bool {
    // SAFETY: The handle is closed exactly once and the buffer length is in UTF-16 units.
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(handle);
        if ok.is_err() {
            return false;
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]).to_ascii_lowercase();
        matches!(
            path.rsplit(char::from(92)).next(),
            Some("discord.exe" | "discordptb.exe" | "discordcanary.exe")
        )
    }
}

fn discover() -> windows::core::Result<Vec<IAudioMeterInformation>> {
    // SAFETY: Called only on the initialized MTA thread. Use COM-owned, typed interfaces.
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let mut meters = vec![];
        for flow in [eCapture, eRender] {
            let endpoints = devices.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
            let mut in_call = false;
            for i in 0..endpoints.GetCount()? {
                let Ok(device) = endpoints.Item(i) else {
                    continue;
                };
                let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
                    continue;
                };
                let Ok(sessions) = manager.GetSessionEnumerator() else {
                    continue;
                };
                for n in 0..sessions.GetCount().unwrap_or(0) {
                    let Ok(session) = sessions.GetSession(n) else {
                        continue;
                    };
                    if session.GetState().ok() != Some(AudioSessionStateActive) {
                        continue;
                    }
                    let Ok(pid) = session
                        .cast::<IAudioSessionControl2>()
                        .and_then(|s| s.GetProcessId())
                    else {
                        continue;
                    };
                    if !discord(pid) {
                        continue;
                    }
                    in_call = true;
                    if let Ok(meter) = session.cast::<IAudioMeterInformation>() {
                        meters.push(meter);
                    }
                }
            }
            // Ignore notification sounds unless Discord has opened a live input session.
            if flow == eCapture && !in_call {
                break;
            }
        }
        Ok(meters)
    }
}
