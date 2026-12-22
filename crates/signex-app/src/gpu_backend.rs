//! Picks the GPU backend before iced starts.
//!
//! On Windows the default backend choice can land on Vulkan, whose swapchain
//! stalls the UI thread for about two seconds on every maximize and restore on
//! some integrated GPUs. DX12 resizes without that stall, so it is preferred
//! when a hardware DX12 adapter exists. `WGPU_BACKEND` set by the user wins.
//! When the DX12 hardware opens no device, Vulkan is tried before the
//! software renderer (#2728, docs/HARDWARE_ACCELERATION.md).

/// The variable iced reads for its backend.
pub const BACKEND_ENV: &str = "WGPU_BACKEND";

/// The backend to request, if any: DX12 when the user chose none and the
/// machine has a hardware DX12 adapter.
pub fn preferred_backend(user_chose: bool, has_dx12_hardware: bool) -> Option<&'static str> {
    (!user_chose && has_dx12_hardware).then_some("dx12")
}

/// What the startup probe found for one backend.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackendProbe {
    /// No adapter other than a software one.
    NoHardware,
    /// A hardware adapter, but none of them opened a device.
    DeviceFailed,
    /// A hardware adapter opened a device.
    Ready,
}

/// The backend to request, if any. DX12 when its hardware adapter opens a
/// device. When it has hardware but no device opens, Vulkan is tried before
/// iced's default (which on Windows leaves Vulkan out and ends in the
/// software renderer). A machine with no DX12 hardware keeps the default.
/// `vulkan` is probed only when it is needed.
pub fn chosen_backend(
    user_chose: bool,
    dx12: BackendProbe,
    vulkan: impl FnOnce() -> BackendProbe,
) -> Option<&'static str> {
    preferred_backend(user_chose, dx12 == BackendProbe::Ready).or_else(|| {
        (!user_chose && dx12 == BackendProbe::DeviceFailed && vulkan() == BackendProbe::Ready)
            .then_some("vulkan")
    })
}

/// Call in `main` after logging starts and before iced starts, so the probe
/// is logged and iced reads the choice.
#[cfg(windows)]
pub fn prefer_dx12_on_windows() {
    use signex_gfx::wgpu::Backends;

    let user_chose = std::env::var_os(BACKEND_ENV).is_some();
    if user_chose {
        return;
    }
    let dx12 = timed_probe(Backends::DX12);
    let chosen = chosen_backend(user_chose, dx12, || {
        log::warn!("GPU backend probe: no DX12 device opened, trying Vulkan");
        timed_probe(Backends::VULKAN)
    });
    if let Some(backend) = chosen {
        // SAFETY: this function only exists on Windows, where the standard
        // library documents `set_var` as always sound, multi-threaded
        // included. That matters here: the value depends on the adapter
        // probe above, so it cannot be set before wgpu has run, and the probe
        // may have left driver threads behind.
        unsafe { std::env::set_var(BACKEND_ENV, backend) };
    }
}

/// Other platforms keep the default backend choice.
#[cfg(not(windows))]
pub fn prefer_dx12_on_windows() {}

/// The optional features iced's compositor requests when the adapter has
/// them (iced `wgpu/src/window/compositor.rs`, `Compositor::request`).
#[cfg(windows)]
fn iced_optional_features() -> signex_gfx::wgpu::Features {
    use signex_gfx::wgpu::Features;
    Features::SHADER_F16
        | Features::TEXTURE_FORMAT_16BIT_NORM
        | Features::TEXTURE_FORMAT_NV12
        | Features::TEXTURE_FORMAT_P010
        | Features::VULKAN_EXTERNAL_MEMORY_DMA_BUF
        | Features::VULKAN_EXTERNAL_MEMORY_FD
        | Features::VULKAN_EXTERNAL_MEMORY_WIN32
}

/// One limit set as iced's compositor requests it: fitted to the adapter's
/// texture resolution, with the descriptor heap capped at 2048 bindings.
#[cfg(any(windows, test))]
fn iced_limits(
    limits: signex_gfx::wgpu::Limits,
    adapter: signex_gfx::wgpu::Limits,
) -> signex_gfx::wgpu::Limits {
    signex_gfx::wgpu::Limits {
        max_non_sampler_bindings: 2048,
        ..limits.using_resolution(adapter)
    }
}

/// The probe, with its time logged so its startup cost can be measured.
#[cfg(windows)]
fn timed_probe(backends: signex_gfx::wgpu::Backends) -> BackendProbe {
    let started = std::time::Instant::now();
    let found = probe(backends);
    let took = started.elapsed();
    log::info!("GPU backend probe: {backends:?} {found:?} in {took:?}");
    found
}

/// Whether `backends` has a hardware adapter, and whether one opens a device
/// with the limits and optional features iced asks for (its default limits,
/// then the downlevel ones). Any hardware adapter counts: the probe does not
/// follow iced's own adapter choice. The window surface cannot be probed
/// here: there is no window yet.
#[cfg(windows)]
fn probe(backends: signex_gfx::wgpu::Backends) -> BackendProbe {
    use iced::futures::executor::block_on;
    use signex_gfx::wgpu;

    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let hardware: Vec<wgpu::Adapter> = block_on(instance.enumerate_adapters(backends))
        .into_iter()
        .filter(|adapter| adapter.get_info().device_type != wgpu::DeviceType::Cpu)
        .collect();
    if hardware.is_empty() {
        return BackendProbe::NoHardware;
    }
    let opens = |adapter: &wgpu::Adapter| {
        let required_features = adapter.features() & iced_optional_features();
        [wgpu::Limits::default(), wgpu::Limits::downlevel_defaults()]
            .into_iter()
            .any(|limits| {
                let desc = wgpu::DeviceDescriptor {
                    label: Some("signex backend probe"),
                    required_features,
                    required_limits: iced_limits(limits, adapter.limits()),
                    memory_hints: wgpu::MemoryHints::MemoryUsage,
                    ..wgpu::DeviceDescriptor::default()
                };
                block_on(adapter.request_device(&desc)).is_ok()
            })
    };
    if hardware.iter().any(opens) {
        BackendProbe::Ready
    } else {
        BackendProbe::DeviceFailed
    }
}

/// The tester switch for drawing schematic sheets on the graphics card before
/// a build does so by default (#199, docs/HARDWARE_ACCELERATION.md).
pub const SCHEMATIC_GPU_ENV: &str = "SIGNEX_SCHEMATIC_GPU";

/// Whether the tester switch is on. Read once, at launch.
pub fn schematic_gpu_switch() -> bool {
    is_switch_on(std::env::var_os(SCHEMATIC_GPU_ENV).as_deref())
}

/// Only exactly "1" is on.
fn is_switch_on(value: Option<&std::ffi::OsStr>) -> bool {
    value.is_some_and(|value| value == "1")
}

#[cfg(test)]
mod tests {
    use super::{BackendProbe, chosen_backend, iced_limits, is_switch_on, preferred_backend};

    /// The probe asks for iced's descriptor heap of 2048 bindings, not
    /// wgpu's default of a million, which a weak GPU may refuse.
    #[test]
    fn probe_limits_cap_the_descriptor_heap_as_iced_does() {
        use signex_gfx::wgpu::Limits;
        let adapter = Limits {
            max_texture_dimension_2d: 4096,
            ..Limits::default()
        };
        for limits in [Limits::default(), Limits::downlevel_defaults()] {
            let asked = iced_limits(limits, adapter.clone());
            assert_eq!(asked.max_non_sampler_bindings, 2048);
            assert_eq!(asked.max_texture_dimension_2d, 4096);
        }
    }

    #[test]
    fn only_exactly_1_turns_the_tester_switch_on() {
        assert!(is_switch_on(Some("1".as_ref())));
        for off in ["", "0", "2", "11", " 1", "1 ", "true", "on", "yes"] {
            assert!(!is_switch_on(Some(off.as_ref())), "{off:?}");
        }
        assert!(!is_switch_on(None));
    }

    #[test]
    fn dx12_is_preferred_only_with_hardware_and_no_user_choice() {
        assert_eq!(preferred_backend(false, true), Some("dx12"));
        assert_eq!(preferred_backend(false, false), None);
        assert_eq!(preferred_backend(true, true), None);
        assert_eq!(preferred_backend(true, false), None);
    }

    /// #2728: DX12 hardware that opens no device falls to Vulkan when a
    /// Vulkan device opens, before iced's default ends in the software
    /// renderer.
    #[test]
    fn a_dx12_device_failure_retries_vulkan() {
        use BackendProbe::{DeviceFailed, NoHardware, Ready};
        assert_eq!(
            chosen_backend(false, DeviceFailed, || Ready),
            Some("vulkan")
        );
        assert_eq!(chosen_backend(false, DeviceFailed, || DeviceFailed), None);
        assert_eq!(chosen_backend(false, DeviceFailed, || NoHardware), None);
    }

    /// DX12 that opens wins without probing Vulkan; no DX12 hardware keeps
    /// the default (the 2026-11-21 decision); the user's choice wins.
    #[test]
    fn vulkan_is_probed_only_after_a_dx12_device_failure() {
        use BackendProbe::{DeviceFailed, NoHardware, Ready};
        let unprobed = || -> BackendProbe { panic!("Vulkan probed") };
        assert_eq!(chosen_backend(false, Ready, unprobed), Some("dx12"));
        assert_eq!(chosen_backend(false, NoHardware, unprobed), None);
        for dx12 in [Ready, DeviceFailed, NoHardware] {
            assert_eq!(chosen_backend(true, dx12, unprobed), None, "{dx12:?}");
        }
    }
}
