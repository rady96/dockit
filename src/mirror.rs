//! Live picture of the phone's screen, from Android's own `screenrecord`. View only, and nothing
//! is installed or saved on either side.

use crate::{Ui, backup::Job, wireless::command};
use openh264::{decoder::Decoder, formats::YUVSource, nal_units};
use serde_json::json;
use std::{
    io::Read,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        Arc, Condvar, Mutex,
        mpsc::{RecvTimeoutError, channel},
    },
    time::Duration,
};

/// 480 pixels wide, twice the size of the preview, in the shape of the phone's screen.
/// Older Android versions stop a recording after three minutes, so every version restarts then.
const SCRIPT: &str = "s=$(wm size | tail -n 1); s=${s##* }; w=${s%x*}; h=${s#*x}; \
exec screenrecord --output-format=h264 --bit-rate 4M --time-limit 180 --size 480x$(((480*h/w+8)/16*16)) - 2>/dev/null";
const START: [u8; 4] = [0, 0, 0, 1];

/// Only the newest picture waits for the window, so a slow window cannot fall behind.
static PICTURE: Mutex<Option<Vec<u8>>> = Mutex::new(None);
static ARRIVED: Condvar = Condvar::new();

/// Waits for the next picture: width and height as u32, then its Y, U and V planes.
/// Empty when nothing changed on the phone for a while.
pub fn next_picture() -> Vec<u8> {
    let wait = Duration::from_millis(500);
    let picture = ARRIVED
        .wait_timeout_while(PICTURE.lock().unwrap(), wait, |p| p.is_none())
        .unwrap();
    { picture }.0.take().unwrap_or_default()
}

static CURRENT: Mutex<Option<Arc<Job>>> = Mutex::new(None);

/// For when the app closes. Otherwise a still screen keeps the phone recording for minutes.
pub fn stop() {
    if let Some(job) = CURRENT.lock().unwrap().take() {
        job.stop();
    }
}

/// Runs until dropped.
pub struct Mirror {
    pub serial: String,
    job: Arc<Job>,
}

impl Drop for Mirror {
    fn drop(&mut self) {
        self.job.stop();
    }
}

impl Mirror {
    pub fn start(ui: Ui, adb: PathBuf, serial: String) -> Self {
        let job = Arc::new(Job::default());
        *CURRENT.lock().unwrap() = Some(job.clone());
        let mirror = Self {
            serial: serial.clone(),
            job: job.clone(),
        };
        std::thread::spawn(move || {
            while !job.stopped() {
                if !stream(&ui, &adb, &serial, &job) && !job.stopped() {
                    let note =
                        json!({ "screen_live": false, "screen_note": "Screen not available" });
                    ui.set_if(|| !job.stopped(), note);
                    std::thread::sleep(Duration::from_secs(3));
                }
            }
        });
        mirror
    }
}

/// Shows one recording until it ends. False when it had no picture at all.
fn stream(ui: &Ui, adb: &Path, serial: &str, job: &Arc<Job>) -> bool {
    let child = command(adb)
        .args(["-s", serial, "exec-out", SCRIPT])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let (Ok(mut child), Ok(mut decoder)) = (child, Decoder::new()) else {
        return false;
    };
    let mut out = child.stdout.take().expect("piped");
    if job.hold(child).is_err() {
        return false;
    }
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let mut buffer = vec![0; 64 * 1024];
        while let Ok(n @ 1..) = out.read(&mut buffer) {
            if tx.send(buffer[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    *PICTURE.lock().unwrap() = None;
    let mut packets = Packets::default();
    let mut any = false;
    loop {
        let ready = match rx.recv_timeout(Duration::from_millis(60)) {
            Ok(data) => packets.add(&data),
            Err(RecvTimeoutError::Timeout) => Some(packets.rest()),
            Err(RecvTimeoutError::Disconnected) => None,
        };
        let Some(ready) = ready else { break };
        for unit in nal_units(&ready) {
            // A damaged picture is skipped, the next one repairs it.
            let Ok(Some(picture)) = decoder.decode(unit) else {
                continue;
            };
            *PICTURE.lock().unwrap() = Some(pack(&picture));
            ARRIVED.notify_one();
            if !any {
                any = true;
                ui.set_if(|| !job.stopped(), json!({ "screen_live": true }));
            }
        }
    }
    job.release();
    any
}

/// The decoder pads its rows, the window wants them without gaps.
fn pack(picture: &impl YUVSource) -> Vec<u8> {
    let (w, h) = picture.dimensions();
    let (y, u, v) = picture.strides();
    let mut out = Vec::with_capacity(8 + w * h * 3 / 2);
    out.extend((w as u32).to_le_bytes());
    out.extend((h as u32).to_le_bytes());
    for (plane, stride, w, h) in [
        (picture.y(), y, w, h),
        (picture.u(), u, w / 2, h / 2),
        (picture.v(), v, w / 2, h / 2),
    ] {
        plane
            .chunks(stride)
            .take(h)
            .for_each(|row| out.extend(&row[..w]));
    }
    out
}

/// Cuts the video into whole packets. A packet normally ends where the next one starts, but a
/// still screen sends no next one, so a short silence ends it too.
#[derive(Default)]
struct Packets {
    data: Vec<u8>,
    cut_by_silence: bool,
}

impl Packets {
    /// None when a silence was only a slow connection, and the video has to start again.
    fn add(&mut self, data: &[u8]) -> Option<Vec<u8>> {
        self.data.extend_from_slice(data);
        if self.cut_by_silence {
            if self.data.len() < START.len() {
                return Some(vec![]);
            }
            if !self.data.starts_with(&START) {
                return None;
            }
            self.cut_by_silence = false;
        }
        let end = self
            .data
            .windows(START.len())
            .rposition(|w| w == START)
            .unwrap_or(0);
        Some(self.data.drain(..end).collect())
    }

    fn rest(&mut self) -> Vec<u8> {
        if self.data.len() <= START.len() {
            return vec![];
        }
        self.cut_by_silence = true;
        std::mem::take(&mut self.data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packets_end_at_the_next_one_or_after_a_silence() {
        let mut p = Packets::default();
        assert!(p.add(&[0, 0, 0, 1, 7, 7, 0, 0]).unwrap().is_empty());
        assert_eq!(p.add(&[0, 1, 8]).unwrap(), [0, 0, 0, 1, 7, 7]);
        assert_eq!(p.rest(), [0, 0, 0, 1, 8]);
        assert!(p.rest().is_empty());
        assert!(p.add(&[0, 0]).unwrap().is_empty());
        assert!(p.add(&[0, 1, 9]).unwrap().is_empty());
        p.rest();
        assert_eq!(p.add(&[5, 5, 5, 5]), None);
    }

    #[test]
    fn every_picture_shows_at_once_even_when_nothing_follows() {
        use openh264::{encoder::Encoder, formats::YUVBuffer};
        let (mut encoder, mut decoder, mut packets) = (
            Encoder::new().unwrap(),
            Decoder::new().unwrap(),
            Packets::default(),
        );
        for light in [40u8, 120, 200, 90] {
            let mut yuv = vec![light; 64 * 64];
            yuv.resize(64 * 64 * 3 / 2, 128);
            let video = encoder
                .encode(&YUVBuffer::from_vec(yuv, 64, 64))
                .unwrap()
                .to_vec();
            let mut ready = vec![];
            for part in video.chunks(7) {
                ready.extend(packets.add(part).unwrap());
            }
            ready.extend(packets.rest());
            let mut seen = None;
            for unit in nal_units(&ready) {
                if let Some(picture) = decoder.decode(unit).unwrap() {
                    let packed = pack(&picture);
                    assert_eq!(packed.len(), 8 + 64 * 64 * 3 / 2);
                    seen = Some(packed[8 + 64 * 64 - 1]);
                }
            }
            assert!(
                seen.is_some_and(|y| y.abs_diff(light) < 8),
                "{light} became {seen:?}"
            );
        }
    }
}
