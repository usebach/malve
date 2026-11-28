//! One recording: a single thread that wakes once per frame, takes the
//! newest captured picture and hands it to the encoder.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use malve_core::media::{CaptureEvent, CaptureOptions, CaptureSink, Codec, StreamInfo};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Media::MediaFoundation::{MF_VERSION, MFSTARTUP_LITE, MFStartup};
use windows::Win32::System::Com::{
    COINIT_MULTITHREADED, CoIncrementMTAUsage, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::Threading::{
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateWaitableTimerExW, GetCurrentThread, INFINITE,
    SetThreadPriority, SetWaitableTimer, THREAD_PRIORITY_ABOVE_NORMAL, TIMER_ALL_ACCESS,
    WaitForSingleObject,
};

use crate::capture::Capture;
use crate::convert::Converter;
use crate::encoder::Encoder;
use crate::{d3d, target};

/// Counters for judging how well recording keeps up.
#[derive(Debug, Default)]
pub struct Stats {
    /// Pictures that were new since the previous frame.
    pub fresh: AtomicU64,
    /// Frames given to the encoder.
    pub submitted: AtomicU64,
    /// Frames that came back compressed.
    pub encoded: AtomicU64,
    /// Frame slots that were missed because something was too slow.
    pub dropped: AtomicU64,
}

/// A running recording. Dropping it stops it.
pub struct Session {
    stop: Arc<AtomicBool>,
    stats: Arc<Stats>,
    info: StreamInfo,
    thread: Option<JoinHandle<Result<(), String>>>,
}

impl Session {
    /// Returns once capture and encoder are set up, or with the reason why
    /// they could not be.
    pub fn start(options: CaptureOptions, sink: CaptureSink) -> Result<Self, String> {
        let stop = Arc::new(AtomicBool::new(false));
        let stats = Arc::new(Stats::default());
        let (ready, started) = mpsc::channel();
        let thread = {
            let (stop, stats) = (stop.clone(), stats.clone());
            thread::Builder::new()
                .name("malve-capture".into())
                .spawn(move || run(&options, sink, &stop, &stats, &ready))
                .map_err(|e| format!("Could not start the capture thread: {e}"))?
        };
        match started.recv() {
            Ok(info) => Ok(Self {
                stop,
                stats,
                info,
                thread: Some(thread),
            }),
            Err(_) => Err(match thread.join() {
                Ok(Err(reason)) => reason,
                _ => "Recording stopped unexpectedly while starting.".into(),
            }),
        }
    }

    pub fn info(&self) -> StreamInfo {
        self.info
    }

    pub fn stats(&self) -> &Stats {
        &self.stats
    }

    /// True once recording has ended on its own.
    pub fn is_finished(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }

    /// Stops recording and reports why it had failed, if it had.
    pub fn stop(mut self) -> Result<(), String> {
        self.join()
    }

    fn join(&mut self) -> Result<(), String> {
        self.stop.store(true, Ordering::Relaxed);
        match self.thread.take() {
            Some(thread) => thread
                .join()
                .unwrap_or_else(|_| Err("The capture thread crashed.".into())),
            None => Ok(()),
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.join();
    }
}

/// COM for the lifetime of the capture thread. Media Foundation is started
/// once and stays: encoder drivers keep work on its queues for a while after
/// a recording ends, and shutting it down under them crashes.
struct Runtime;

impl Runtime {
    fn start() -> windows::core::Result<Self> {
        static PLATFORM: OnceLock<windows::core::Result<()>> = OnceLock::new();
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
        let platform = PLATFORM.get_or_init(|| unsafe {
            // Keeps the apartment alive between recordings.
            // Never given back, so the cookie is not kept.
            let _ = CoIncrementMTAUsage()?;
            MFStartup(MF_VERSION, MFSTARTUP_LITE)
        });
        if let Err(error) = platform {
            unsafe { CoUninitialize() };
            return Err(error.clone());
        }
        Ok(Self)
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}
/// A timer precise to well under a millisecond without raising the system
/// wide timer resolution, which would cost power.
struct Timer(HANDLE);

impl Timer {
    fn new() -> windows::core::Result<Self> {
        let handle = unsafe {
            CreateWaitableTimerExW(
                None,
                None,
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS.0,
            )?
        };
        Ok(Self(handle))
    }

    fn sleep(&self, duration: Duration) -> windows::core::Result<()> {
        if duration.is_zero() {
            return Ok(());
        }
        // Negative means relative, in units of 100 ns.
        let due = -((duration.as_nanos() / 100) as i64).max(1);
        unsafe {
            SetWaitableTimer(self.0, &due, 0, None, None, false)?;
            WaitForSingleObject(self.0, INFINITE);
        }
        Ok(())
    }
}

impl Drop for Timer {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// The recorded size: the source's own, or scaled down to the wanted height.
/// Encoders need even numbers, and H.264 hardware stops at 4096.
fn output_size(source: (u32, u32), height: Option<u32>, codec: Codec) -> (u32, u32) {
    let (mut w, mut h) = (u64::from(source.0.max(1)), u64::from(source.1.max(1)));
    if let Some(wanted) = height.map(u64::from)
        && wanted < h
    {
        w = w * wanted / h;
        h = wanted;
    }
    let max = match codec {
        Codec::H264 => 4096,
        Codec::Hevc => 8192,
    };
    if w > max {
        h = h * max / w;
        w = max;
    }
    if h > max {
        w = w * max / h;
        h = max;
    }
    // Hardware encoders also reject very small pictures.
    let even = |v: u64| (v.max(144) & !1) as u32;
    (even(w), even(h))
}

fn run(
    options: &CaptureOptions,
    mut sink: CaptureSink,
    stop: &AtomicBool,
    stats: &Stats,
    ready: &mpsc::Sender<StreamInfo>,
) -> Result<(), String> {
    let fail = |what: &str| {
        let what = what.to_string();
        move |e: windows::core::Error| format!("{what}: {}", e.message())
    };

    let _runtime = Runtime::start().map_err(fail("Could not start Media Foundation"))?;
    let target = target::resolve(&options.source)?;
    let (device, context) =
        d3d::create_device(&target.adapter).map_err(fail("Could not open the GPU"))?;
    let size = target
        .item
        .Size()
        .map_err(fail("Could not read the source size"))?;
    let (width, height) = output_size(
        (size.Width.max(0) as u32, size.Height.max(0) as u32),
        options.height,
        options.codec,
    );
    let info = StreamInfo {
        codec: options.codec,
        width,
        height,
        fps: options.fps,
        bitrate: options.bitrate(width, height),
        audio: None,
    };
    let gop = (options.keyframe_interval.as_secs_f64() * f64::from(options.fps))
        .round()
        .max(1.0) as u32;

    let mut encoder =
        Encoder::new(&device, &info, gop).map_err(fail("Could not start the hardware encoder"))?;
    let mut converter = Converter::new(&device, &context, width, height)
        .map_err(fail("Could not set up colour conversion"))?;
    let mut capture = Capture::start(&device, &context, &target.item, options.cursor)
        .map_err(fail("Could not start screen capture"))?;
    let timer = Timer::new().map_err(fail("Could not create a timer"))?;
    // Waking on time matters more than the little work done each time.
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL) };

    if !sink(CaptureEvent::Started(info)) {
        return Ok(());
    }
    let _ = ready.send(info);

    let fps = u64::from(options.fps);
    // Computed from the index each time, so rounding never accumulates.
    let at = |index: u64| Duration::from_nanos(index.saturating_mul(1_000_000_000) / fps);
    let frame_time = at(1);
    let start = Instant::now();
    let mut index = 0u64;
    let mut listening = true;

    while listening && !stop.load(Ordering::Relaxed) {
        timer
            .sleep(at(index).saturating_sub(start.elapsed()))
            .map_err(fail("The frame timer failed"))?;
        if capture.closed() {
            return Err("The window or display being recorded is gone.".into());
        }
        if capture.poll().map_err(fail("Screen capture failed"))? {
            stats.fresh.fetch_add(1, Ordering::Relaxed);
        }

        let mut deliver = |frame| {
            stats.encoded.fetch_add(1, Ordering::Relaxed);
            listening &= sink(CaptureEvent::Frame(frame));
        };
        encoder
            .pump(&mut deliver)
            .map_err(fail("The encoder failed"))?;

        // Before the first picture arrives there is nothing to record.
        if let Some(latest) = capture.latest() {
            // A GPU resting at low clocks can take a little longer than one
            // frame. This one then waits, until the next is due, instead of
            // being thrown away.
            let mut free = encoder.surface().map_err(fail("The encoder failed"))?;
            while free.is_none() && start.elapsed() < at(index + 1) {
                timer
                    .sleep(Duration::from_millis(1))
                    .map_err(fail("The frame timer failed"))?;
                encoder
                    .pump(&mut deliver)
                    .map_err(fail("The encoder failed"))?;
                free = encoder.surface().map_err(fail("The encoder failed"))?;
            }
            match free {
                Some(surface) => {
                    converter
                        .convert(latest, &surface.texture, surface.slice)
                        .map_err(fail("Colour conversion failed"))?;
                    encoder
                        .encode(surface, at(index), frame_time)
                        .map_err(fail("The encoder rejected a frame"))?;
                    stats.submitted.fetch_add(1, Ordering::Relaxed);
                }
                // The encoder asks for frames shortly after starting.
                None if stats.submitted.load(Ordering::Relaxed) > 0 => {
                    stats.dropped.fetch_add(1, Ordering::Relaxed);
                }
                None => {}
            }
        }

        // After a stall or sleep, skip ahead instead of rushing to catch up.
        let due = (start.elapsed().as_nanos() * u128::from(fps) / 1_000_000_000) as u64;
        if due > index + 1 {
            if capture.latest().is_some() {
                stats.dropped.fetch_add(due - index - 1, Ordering::Relaxed);
            }
            index = due;
        } else {
            index += 1;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_size_scales_down_only_and_stays_even() {
        let size = |source, height| output_size(source, height, Codec::H264);
        assert_eq!(size((2560, 1440), None), (2560, 1440));
        assert_eq!(size((2560, 1440), Some(1080)), (1920, 1080));
        assert_eq!(size((1280, 720), Some(1440)), (1280, 720));
        assert_eq!(size((1001, 563), None), (1000, 562));
        assert_eq!(size((5120, 1440), None), (4096, 1152));
        assert_eq!(size((10, 10), None), (144, 144));
    }
}
