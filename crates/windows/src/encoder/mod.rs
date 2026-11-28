//! The GPU's hardware encoder as a Media Foundation transform.
//!
//! NVIDIA, AMD and Intel all ship one with their driver, so this single path
//! covers them. Hardware transforms are asynchronous: they send events when
//! they want a frame and when they have one ready.

mod setup;

use std::time::Duration;

use malve_core::media::{EncodedFrame, StreamInfo};
use windows::Win32::Graphics::Direct3D11::{ID3D11Device, ID3D11Texture2D};
use windows::Win32::Media::MediaFoundation::{
    IMFDXGIBuffer, IMFMediaEventGenerator, IMFSample, IMFTransform, IMFVideoSampleAllocatorEx,
    METransformHaveOutput, METransformNeedInput, MF_E_NO_EVENTS_AVAILABLE,
    MF_E_SAMPLEALLOCATOR_EMPTY, MF_E_TRANSFORM_STREAM_CHANGE, MF_EVENT_FLAG_NO_WAIT,
    MF_MT_MPEG_SEQUENCE_HEADER, MFSampleExtension_CleanPoint, MFT_MESSAGE_NOTIFY_END_OF_STREAM,
    MFT_OUTPUT_DATA_BUFFER,
};
use windows::core::{Interface, Result};

pub(crate) struct Encoder {
    transform: IMFTransform,
    events: IMFMediaEventGenerator,
    allocator: IMFVideoSampleAllocatorEx,
    input_stream: u32,
    output_stream: u32,
    /// Frames the transform has asked for and not been given yet.
    wanted: u32,
    sequence_header: Vec<u8>,
}

/// A free NV12 surface to draw the next frame into.
pub(crate) struct Surface {
    sample: IMFSample,
    pub texture: ID3D11Texture2D,
    pub slice: u32,
}

impl Encoder {
    pub fn new(device: &ID3D11Device, info: &StreamInfo, gop: u32) -> Result<Self> {
        setup::create(device, info, gop)
    }

    /// Handles pending events, passing finished frames to `output`.
    pub fn pump(&mut self, output: &mut impl FnMut(EncodedFrame)) -> Result<()> {
        loop {
            let event = match unsafe { self.events.GetEvent(MF_EVENT_FLAG_NO_WAIT) } {
                Ok(event) => event,
                Err(e) if e.code() == MF_E_NO_EVENTS_AVAILABLE => return Ok(()),
                Err(e) => return Err(e),
            };
            unsafe { event.GetStatus()?.ok()? };
            let kind = unsafe { event.GetType()? };
            if kind == METransformNeedInput.0 as u32 {
                self.wanted += 1;
            } else if kind == METransformHaveOutput.0 as u32
                && let Some(frame) = self.take_output()?
            {
                output(frame);
            }
        }
    }

    /// A surface for the next frame, or `None` while the encoder is busy.
    pub fn surface(&mut self) -> Result<Option<Surface>> {
        if self.wanted == 0 {
            return Ok(None);
        }
        let sample = match unsafe { self.allocator.AllocateSample() } {
            Ok(sample) => sample,
            Err(e) if e.code() == MF_E_SAMPLEALLOCATOR_EMPTY => return Ok(None),
            Err(e) => return Err(e),
        };
        let buffer: IMFDXGIBuffer = unsafe { sample.GetBufferByIndex(0)? }.cast()?;
        let mut raw = std::ptr::null_mut();
        unsafe { buffer.GetResource(&ID3D11Texture2D::IID, &mut raw)? };
        // SAFETY: GetResource returned an owned reference of this type.
        let texture = unsafe { ID3D11Texture2D::from_raw(raw) };
        let slice = unsafe { buffer.GetSubresourceIndex()? };
        Ok(Some(Surface {
            sample,
            texture,
            slice,
        }))
    }

    pub fn encode(&mut self, surface: Surface, pts: Duration, duration: Duration) -> Result<()> {
        let hundred_nanos = |d: Duration| (d.as_nanos() / 100) as i64;
        unsafe {
            surface.sample.SetSampleTime(hundred_nanos(pts))?;
            surface.sample.SetSampleDuration(hundred_nanos(duration))?;
            self.transform
                .ProcessInput(self.input_stream, &surface.sample, 0)?;
        }
        self.wanted -= 1;
        Ok(())
    }

    fn take_output(&mut self) -> Result<Option<EncodedFrame>> {
        let mut buffers = [MFT_OUTPUT_DATA_BUFFER {
            dwStreamID: self.output_stream,
            ..Default::default()
        }];
        let mut status = 0;
        let result = unsafe { self.transform.ProcessOutput(0, &mut buffers, &mut status) };
        // Both fields are ours to release, whatever the result was.
        let sample = std::mem::ManuallyDrop::into_inner(std::mem::take(&mut buffers[0].pSample));
        drop(std::mem::ManuallyDrop::into_inner(std::mem::take(
            &mut buffers[0].pEvents,
        )));
        match result {
            Ok(()) => {}
            Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                setup::renegotiate(&self.transform, self.output_stream)?;
                self.sequence_header.clear();
                return Ok(None);
            }
            Err(e) => return Err(e),
        }
        let Some(sample) = sample else {
            return Ok(None);
        };

        let keyframe =
            unsafe { sample.GetUINT32(&MFSampleExtension_CleanPoint) }.is_ok_and(|v| v != 0);
        let pts = unsafe { sample.GetSampleTime()? }.max(0) as u64;
        let mut data = Vec::new();
        if keyframe {
            self.read_sequence_header()?;
            data.extend_from_slice(&self.sequence_header);
        }
        let buffer = unsafe { sample.ConvertToContiguousBuffer()? };
        let mut start = std::ptr::null_mut();
        let mut length = 0;
        unsafe {
            buffer.Lock(&mut start, None, Some(&mut length))?;
            // SAFETY: Lock guarantees `length` readable bytes until Unlock.
            data.extend_from_slice(std::slice::from_raw_parts(start, length as usize));
            buffer.Unlock()?;
        }
        Ok(Some(EncodedFrame {
            pts: Duration::from_nanos(pts.saturating_mul(100)),
            keyframe,
            data,
        }))
    }

    /// Some encoders put the parameter sets here instead of in the stream.
    fn read_sequence_header(&mut self) -> Result<()> {
        if !self.sequence_header.is_empty() {
            return Ok(());
        }
        let current = unsafe { self.transform.GetOutputCurrentType(self.output_stream)? };
        if let Ok(size) = unsafe { current.GetBlobSize(&MF_MT_MPEG_SEQUENCE_HEADER) } {
            self.sequence_header = vec![0; size as usize];
            unsafe {
                current.GetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut self.sequence_header, None)?;
            }
        }
        Ok(())
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        unsafe {
            let _ = self
                .transform
                .ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0);
            // Releases the driver's encoder session right away.
            if let Ok(shutdown) = self
                .transform
                .cast::<windows::Win32::Media::MediaFoundation::IMFShutdown>()
            {
                let _ = shutdown.Shutdown();
            }
        }
    }
}
