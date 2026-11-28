use windows::Wdk::Graphics::Direct3D::{
    D3DKMT_SCHEDULINGPRIORITYCLASS_HIGH, D3DKMT_SCHEDULINGPRIORITYCLASS_REALTIME,
    D3DKMTSetProcessSchedulingPriorityClass,
};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_SDK_VERSION,
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Multithread,
};
use windows::Win32::Graphics::Dxgi::{IDXGIAdapter1, IDXGIDevice};
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::core::{Interface, Result};

/// A device on the GPU that drives the recorded source, shared by capture,
/// conversion and encoding so frames are never copied between GPUs.
pub(crate) fn create_device(
    adapter: &IDXGIAdapter1,
) -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    let mut device = None;
    let mut context = None;
    unsafe {
        D3D11CreateDevice(
            adapter,
            D3D_DRIVER_TYPE_UNKNOWN,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )?;
    }
    let device = device.ok_or_else(windows::core::Error::empty)?;
    let context = context.ok_or_else(windows::core::Error::empty)?;
    // The encoder uses the device from its own threads.
    let _ = unsafe {
        device
            .cast::<ID3D11Multithread>()?
            .SetMultithreadProtected(true)
    };
    raise_gpu_priority(&device);
    Ok((device, context))
}

/// A game that fills the GPU would otherwise make the little work recording
/// needs wait behind its own, and frames get lost. This is how Windows lets
/// recorders ask to go first; it does not touch the game.
///
/// Measured with the `gpuload` example on an RTX 3060 Ti: the "high" class
/// still lost about 45% of frames, "realtime" lost none and the load's frame
/// rate was the same with either.
fn raise_gpu_priority(device: &ID3D11Device) {
    let set =
        |class| unsafe { D3DKMTSetProcessSchedulingPriorityClass(GetCurrentProcess(), class) };
    // Windows may refuse "realtime"; recording still works with less.
    if set(D3DKMT_SCHEDULINGPRIORITYCLASS_REALTIME).is_err() {
        let _ = set(D3DKMT_SCHEDULINGPRIORITYCLASS_HIGH);
    }
    if let Ok(dxgi) = device.cast::<IDXGIDevice>() {
        let _ = unsafe { dxgi.SetGPUThreadPriority(7) };
    }
}
