//! A stand-in for a game, to measure what recording costs: it keeps the GPU
//! fully busy in a borderless full screen window and reports frame times.
//!
//!     cargo run --release -p malve-windows --example gpuload -- 20 150
//!
//! The first number is the duration in seconds, the second the work per
//! pixel. Run it with Malve off and on and compare. Esc quits early.

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() -> windows::core::Result<()> {
    game::run()
}

#[cfg(windows)]
mod game {
    use std::time::{Duration, Instant};

    use windows::Win32::Foundation::{HMODULE, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
    use windows::Win32::Graphics::Direct3D::{
        D3D_DRIVER_TYPE_HARDWARE, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST, ID3DBlob,
    };
    use windows::Win32::Graphics::Direct3D11::*;
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC};
    use windows::Win32::Graphics::Dxgi::*;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::{Interface, PCSTR, Result, s, w};

    const SHADER: &str = "
cbuffer C : register(b0) { float time; float steps; float2 unused; };
float4 vs(uint i : SV_VertexID) : SV_Position {
    return float4((i << 1 & 2) * 2.0 - 1.0, (i & 2) * -2.0 + 1.0, 0, 1);
}
float4 ps(float4 p : SV_Position) : SV_Target {
    float2 z = p.xy * 0.004;
    float3 c = 0;
    [loop] for (int i = 0; i < (int)steps; i++) {
        z = float2(sin(z.y + time), cos(z.x - time)) + z * 0.9;
        c += float3(z, z.x * z.y) * 0.002;
    }
    return float4(frac(c), 1);
}";

    unsafe extern "system" fn procedure(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let escape = message == WM_KEYDOWN && wparam.0 == usize::from(VK_ESCAPE.0);
        if message == WM_DESTROY || escape {
            unsafe { PostQuitMessage(0) };
            return LRESULT(0);
        }
        unsafe { DefWindowProcW(window, message, wparam, lparam) }
    }

    fn compile(entry: PCSTR, target: PCSTR) -> Result<Vec<u8>> {
        let mut code: Option<ID3DBlob> = None;
        unsafe {
            D3DCompile(
                SHADER.as_ptr().cast(),
                SHADER.len(),
                None,
                None,
                None,
                entry,
                target,
                0,
                0,
                &mut code,
                None,
            )?;
        }
        let code = code.ok_or_else(windows::core::Error::empty)?;
        // SAFETY: the blob owns this many bytes.
        let bytes = unsafe {
            std::slice::from_raw_parts(code.GetBufferPointer().cast::<u8>(), code.GetBufferSize())
        };
        Ok(bytes.to_vec())
    }

    pub fn run() -> Result<()> {
        let mut args = std::env::args()
            .skip(1)
            .filter_map(|a| a.parse::<u32>().ok());
        let seconds = args.next().unwrap_or(20);
        let steps = args.next().unwrap_or(150);

        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let instance = GetModuleHandleW(None)?;
            let class = WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: instance.into(),
                lpszClassName: w!("MalveGpuLoad"),
                ..Default::default()
            };
            RegisterClassW(&class);
            let (width, height) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            let window = CreateWindowExW(
                Default::default(),
                class.lpszClassName,
                w!("Malve GPU load (Esc quits)"),
                WS_POPUP | WS_VISIBLE,
                0,
                0,
                width,
                height,
                None,
                None,
                Some(class.hInstance),
                None,
            )?;
            let _ = SetForegroundWindow(window);

            let mut device = None;
            let mut context = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
            let device: ID3D11Device = device.ok_or_else(windows::core::Error::empty)?;
            let context: ID3D11DeviceContext = context.ok_or_else(windows::core::Error::empty)?;

            let factory: IDXGIFactory2 = CreateDXGIFactory1()?;
            let description = DXGI_SWAP_CHAIN_DESC1 {
                Width: width as u32,
                Height: height as u32,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 3,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                Flags: DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING.0 as u32,
                ..Default::default()
            };
            let chain =
                factory.CreateSwapChainForHwnd(&device, window, &description, None, None)?;
            // Limit queued frames so frame times reflect GPU speed.
            device.cast::<IDXGIDevice1>()?.SetMaximumFrameLatency(2)?;

            let mut vertex = None;
            device.CreateVertexShader(
                &compile(s!("vs"), s!("vs_5_0"))?,
                None,
                Some(&mut vertex),
            )?;
            let mut pixel = None;
            device.CreatePixelShader(&compile(s!("ps"), s!("ps_5_0"))?, None, Some(&mut pixel))?;
            let buffer_description = D3D11_BUFFER_DESC {
                ByteWidth: 16,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                ..Default::default()
            };
            let mut constants = None;
            device.CreateBuffer(&buffer_description, None, Some(&mut constants))?;
            let constants = constants.ok_or_else(windows::core::Error::empty)?;
            let back: ID3D11Texture2D = chain.GetBuffer(0)?;
            let mut target = None;
            device.CreateRenderTargetView(&back, None, Some(&mut target))?;

            let viewport = D3D11_VIEWPORT {
                Width: width as f32,
                Height: height as f32,
                MaxDepth: 1.0,
                ..Default::default()
            };
            let start = Instant::now();
            // The first seconds are spent raising clocks and are not counted.
            let warmup = Duration::from_secs(3);
            let end = warmup + Duration::from_secs(u64::from(seconds));
            let mut previous = Instant::now();
            let mut frames = Vec::new();
            let mut message = MSG::default();

            'frame: while start.elapsed() < end {
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    if message.message == WM_QUIT {
                        break 'frame;
                    }
                    DispatchMessageW(&message);
                }
                let values = [start.elapsed().as_secs_f32(), steps as f32, 0.0, 0.0];
                context.UpdateSubresource(&constants, 0, None, values.as_ptr().cast(), 0, 0);
                context.OMSetRenderTargets(Some(std::slice::from_ref(&target)), None);
                context.RSSetViewports(Some(&[viewport]));
                context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                context.VSSetShader(vertex.as_ref(), None);
                context.PSSetShader(pixel.as_ref(), None);
                context.PSSetConstantBuffers(0, Some(&[Some(constants.clone())]));
                context.Draw(3, 0);
                chain.Present(0, DXGI_PRESENT_ALLOW_TEARING).ok()?;

                let now = Instant::now();
                if start.elapsed() > warmup {
                    frames.push(now - previous);
                }
                previous = now;
            }
            report(&mut frames);
            let _ = DestroyWindow(window);
        }
        Ok(())
    }

    fn report(frames: &mut [Duration]) {
        if frames.is_empty() {
            return println!("No frames were measured.");
        }
        frames.sort_unstable();
        let total: Duration = frames.iter().sum();
        let at = |share: f64| frames[((frames.len() - 1) as f64 * share) as usize];
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        println!(
            "avg {:.1} fps | frame time median {:.2} ms, 99% {:.2} ms, 99.9% {:.2} ms, max {:.2} ms",
            frames.len() as f64 / total.as_secs_f64(),
            ms(at(0.5)),
            ms(at(0.99)),
            ms(at(0.999)),
            ms(at(1.0)),
        );
    }
}
