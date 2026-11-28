//! Finding and configuring the hardware encoder.

use malve_core::media::{Codec, StreamInfo};
use windows::Win32::Graphics::Direct3D11::{D3D11_BIND_RENDER_TARGET, ID3D11Device};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Variant::VARIANT;
use windows::core::{GUID, Interface, Result};

use super::Encoder;

pub(super) fn create(device: &ID3D11Device, info: &StreamInfo, gop: u32) -> Result<Encoder> {
    let subtype = match info.codec {
        Codec::H264 => MFVideoFormat_H264,
        Codec::Hevc => MFVideoFormat_HEVC,
    };
    let transform = find(device, subtype)?;

    let attributes = unsafe { transform.GetAttributes()? };
    unsafe { attributes.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1)? };

    let mut token = 0;
    let mut manager = None;
    unsafe { MFCreateDXGIDeviceManager(&mut token, &mut manager)? };
    let manager = manager.ok_or_else(windows::core::Error::empty)?;
    unsafe {
        manager.ResetDevice(device, token)?;
        transform.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, manager.as_raw() as usize)?;
    }

    // Transforms with a single fixed stream do not implement this.
    let mut inputs = [0];
    let mut outputs = [0];
    let _ = unsafe { transform.GetStreamIDs(&mut inputs, &mut outputs) };
    let (input_stream, output_stream) = (inputs[0], outputs[0]);

    configure(&transform, info, gop);

    let output = media_type(info, subtype)?;
    let profile = match info.codec {
        Codec::H264 => eAVEncH264VProfile_High.0,
        Codec::Hevc => eAVEncH265VProfile_Main_420_8.0,
    };
    unsafe {
        output.SetUINT32(&MF_MT_AVG_BITRATE, info.bitrate)?;
        output.SetUINT32(&MF_MT_MPEG2_PROFILE, profile as u32)?;
        output.SetUINT32(&MF_MT_MAX_KEYFRAME_SPACING, gop)?;
        transform.SetOutputType(output_stream, &output, 0)?;
    }
    let input = media_type(info, MFVideoFormat_NV12)?;
    unsafe { transform.SetInputType(input_stream, &input, 0)? };

    let allocator = allocator(&manager, &input)?;
    unsafe {
        transform.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
        transform.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
    }
    Ok(Encoder {
        events: transform.cast()?,
        transform,
        allocator,
        input_stream,
        output_stream,
        wanted: 0,
        sequence_header: Vec::new(),
    })
}

/// The best hardware encoder on the same GPU as the device.
fn find(device: &ID3D11Device, subtype: GUID) -> Result<IMFTransform> {
    let adapter = unsafe { device.cast::<IDXGIDevice>()?.GetAdapter()? };
    let luid = unsafe { adapter.GetDesc()? }.AdapterLuid;
    let mut luid_bytes = [0u8; 8];
    luid_bytes[..4].copy_from_slice(&luid.LowPart.to_le_bytes());
    luid_bytes[4..].copy_from_slice(&luid.HighPart.to_le_bytes());

    let mut attributes = None;
    unsafe { MFCreateAttributes(&mut attributes, 1)? };
    let attributes = attributes.ok_or_else(windows::core::Error::empty)?;
    unsafe { attributes.SetBlob(&MFT_ENUM_ADAPTER_LUID, &luid_bytes)? };

    let input = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: MFVideoFormat_NV12,
    };
    let output = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: subtype,
    };
    let mut list: *mut Option<IMFActivate> = std::ptr::null_mut();
    let mut count = 0;
    unsafe {
        MFTEnum2(
            MFT_CATEGORY_VIDEO_ENCODER,
            MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SORTANDFILTER,
            Some(&input),
            Some(&output),
            &attributes,
            &mut list,
            &mut count,
        )?;
    }
    let mut found = None;
    for index in 0..count as usize {
        // SAFETY: MFTEnum2 returned `count` entries; each is taken once.
        let activate = unsafe { std::ptr::read(list.add(index)) };
        if found.is_none()
            && let Some(activate) = activate
        {
            found = unsafe { activate.ActivateObject::<IMFTransform>() }.ok();
        }
    }
    unsafe { CoTaskMemFree(Some(list.cast())) };
    found.ok_or_else(|| {
        windows::core::Error::new(
            MF_E_TOPO_CODEC_NOT_FOUND,
            "This GPU has no hardware encoder for the chosen codec",
        )
    })
}

/// Rate control and structure. Vendors differ in what they accept, so each
/// setting is optional; the media type already carries the essentials.
fn configure(transform: &IMFTransform, info: &StreamInfo, gop: u32) {
    let Ok(api) = transform.cast::<ICodecAPI>() else {
        return;
    };
    let set = |key: &GUID, value: u32| {
        let value = VARIANT::from(value);
        let _ = unsafe { api.SetValue(key, &value) };
    };
    set(
        &CODECAPI_AVEncCommonRateControlMode,
        eAVEncCommonRateControlMode_PeakConstrainedVBR.0 as u32,
    );
    set(&CODECAPI_AVEncCommonMeanBitRate, info.bitrate);
    set(
        &CODECAPI_AVEncCommonMaxBitRate,
        info.bitrate.saturating_add(info.bitrate / 2),
    );
    set(&CODECAPI_AVEncMPVGOPSize, gop);
    // Without B frames, frames come out in the order they went in.
    set(&CODECAPI_AVEncMPVDefaultBPictureCount, 0);
}

fn media_type(info: &StreamInfo, subtype: GUID) -> Result<IMFMediaType> {
    let pair = |high: u32, low: u32| u64::from(high) << 32 | u64::from(low);
    let media = unsafe { MFCreateMediaType()? };
    unsafe {
        media.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        media.SetGUID(&MF_MT_SUBTYPE, &subtype)?;
        media.SetUINT64(&MF_MT_FRAME_SIZE, pair(info.width, info.height))?;
        media.SetUINT64(&MF_MT_FRAME_RATE, pair(info.fps, 1))?;
        media.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
        media.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        media.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
        media.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
        media.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
        media.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
    }
    Ok(media)
}

pub(super) fn renegotiate(transform: &IMFTransform, stream: u32) -> Result<()> {
    unsafe {
        let media = transform.GetOutputAvailableType(stream, 0)?;
        transform.SetOutputType(stream, &media, 0)
    }
}

/// A small pool of NV12 textures. A texture returns to the pool once the
/// encoder releases it, so one is never overwritten while being read.
fn allocator(
    manager: &IMFDXGIDeviceManager,
    media: &IMFMediaType,
) -> Result<IMFVideoSampleAllocatorEx> {
    let mut raw = std::ptr::null_mut();
    unsafe { MFCreateVideoSampleAllocatorEx(&IMFVideoSampleAllocatorEx::IID, &mut raw)? };
    // SAFETY: the call returned an owned reference of the requested type.
    let allocator = unsafe { IMFVideoSampleAllocatorEx::from_raw(raw) };
    let mut attributes = None;
    unsafe { MFCreateAttributes(&mut attributes, 1)? };
    let attributes = attributes.ok_or_else(windows::core::Error::empty)?;
    unsafe {
        attributes.SetUINT32(&MF_SA_D3D11_BINDFLAGS, D3D11_BIND_RENDER_TARGET.0 as u32)?;
        allocator.SetDirectXManager(manager)?;
        allocator.InitializeSampleAllocatorEx(4, 12, &attributes, media)?;
    }
    Ok(allocator)
}
