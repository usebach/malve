//! BGRA to NV12 with scaling, on the GPU's video processor. How quickly its
//! work runs next to a busy game depends on the priority set in `d3d`.

use std::mem::ManuallyDrop;

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_TEX2D_VPIV, D3D11_TEX2D_VPOV, D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
    D3D11_VIDEO_PROCESSOR_CONTENT_DESC, D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC,
    D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0, D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC,
    D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0, D3D11_VIDEO_PROCESSOR_STREAM,
    D3D11_VIDEO_USAGE_OPTIMAL_SPEED, D3D11_VPIV_DIMENSION_TEXTURE2D,
    D3D11_VPOV_DIMENSION_TEXTURE2D, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
    ID3D11VideoContext1, ID3D11VideoDevice, ID3D11VideoProcessor, ID3D11VideoProcessorEnumerator,
    ID3D11VideoProcessorInputView,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709, DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709,
};
use windows::core::{Interface, Result};

use crate::capture::Latest;

pub(crate) struct Converter {
    video: ID3D11VideoDevice,
    context: ID3D11VideoContext1,
    output: (u32, u32),
    /// Rebuilt whenever the source changes size.
    input: Option<Input>,
}

struct Input {
    texture: ID3D11Texture2D,
    enumerator: ID3D11VideoProcessorEnumerator,
    processor: ID3D11VideoProcessor,
    view: ID3D11VideoProcessorInputView,
}

impl Converter {
    pub fn new(
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        width: u32,
        height: u32,
    ) -> Result<Self> {
        Ok(Self {
            video: device.cast()?,
            context: context.cast()?,
            output: (width, height),
            input: None,
        })
    }

    /// Draws the frame into slice `slice` of an NV12 texture.
    pub fn convert(&mut self, frame: &Latest, target: &ID3D11Texture2D, slice: u32) -> Result<()> {
        if self
            .input
            .as_ref()
            .is_none_or(|i| i.texture != frame.texture)
        {
            self.input = Some(self.prepare(frame)?);
        }
        let input = self
            .input
            .as_ref()
            .ok_or_else(windows::core::Error::empty)?;

        let view_desc = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
            ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
            Anonymous: D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0 {
                Texture2D: D3D11_TEX2D_VPOV { MipSlice: slice },
            },
        };
        let mut view = None;
        unsafe {
            self.video.CreateVideoProcessorOutputView(
                target,
                &input.enumerator,
                &view_desc,
                Some(&mut view),
            )?;
        }
        let view = view.ok_or_else(windows::core::Error::empty)?;

        let mut streams = [D3D11_VIDEO_PROCESSOR_STREAM {
            Enable: true.into(),
            pInputSurface: ManuallyDrop::new(Some(input.view.clone())),
            ..Default::default()
        }];
        let result = unsafe {
            self.context
                .VideoProcessorBlt(&input.processor, &view, 0, &streams)
        };
        unsafe { ManuallyDrop::drop(&mut streams[0].pInputSurface) };
        result
    }

    fn prepare(&self, frame: &Latest) -> Result<Input> {
        let (width, height) = self.output;
        let content = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputWidth: frame.width,
            InputHeight: frame.height,
            OutputWidth: width,
            OutputHeight: height,
            Usage: D3D11_VIDEO_USAGE_OPTIMAL_SPEED,
            ..Default::default()
        };
        let enumerator = unsafe { self.video.CreateVideoProcessorEnumerator(&content)? };
        let processor = unsafe { self.video.CreateVideoProcessor(&enumerator, 0)? };
        let view_desc = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
            FourCC: 0,
            ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
            Anonymous: D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0 {
                Texture2D: D3D11_TEX2D_VPIV {
                    MipSlice: 0,
                    ArraySlice: 0,
                },
            },
        };
        let mut view = None;
        unsafe {
            self.video.CreateVideoProcessorInputView(
                &frame.texture,
                &enumerator,
                &view_desc,
                Some(&mut view),
            )?;
        }

        let full = rect(0, 0, width, height);
        let placed = letterbox((frame.width, frame.height), self.output);
        let context = &self.context;
        unsafe {
            // Drivers may otherwise add their own picture "enhancements".
            context.VideoProcessorSetStreamAutoProcessingMode(&processor, 0, false);
            context.VideoProcessorSetStreamColorSpace1(
                &processor,
                0,
                DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709,
            );
            context.VideoProcessorSetOutputColorSpace1(
                &processor,
                DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709,
            );
            context.VideoProcessorSetStreamDestRect(&processor, 0, true, Some(&placed));
            context.VideoProcessorSetOutputTargetRect(&processor, true, Some(&full));
        }
        Ok(Input {
            texture: frame.texture.clone(),
            enumerator,
            processor,
            view: view.ok_or_else(windows::core::Error::empty)?,
        })
    }
}

fn rect(left: u32, top: u32, width: u32, height: u32) -> RECT {
    RECT {
        left: left as i32,
        top: top as i32,
        right: (left + width) as i32,
        bottom: (top + height) as i32,
    }
}

/// Where the source lands in the output with its shape preserved. Matters
/// when a recorded window is resized after recording started.
fn letterbox((sw, sh): (u32, u32), (ow, oh): (u32, u32)) -> RECT {
    let (sw, sh) = (u64::from(sw.max(1)), u64::from(sh.max(1)));
    let (w, h) = if sw * u64::from(oh) >= sh * u64::from(ow) {
        (ow, (u64::from(ow) * sh / sw) as u32)
    } else {
        ((u64::from(oh) * sw / sh) as u32, oh)
    };
    rect(
        ow.saturating_sub(w) / 2,
        oh.saturating_sub(h) / 2,
        w.min(ow),
        h.min(oh),
    )
}
