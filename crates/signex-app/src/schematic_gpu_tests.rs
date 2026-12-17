//! The truth table of the GPU-or-CPU decision for sheets, and its status
//! lines (#199). No test reads the build flag's value or the environment.

use super::*;

pub(crate) fn report(device: GraphicsDevice) -> Graphics {
    Graphics {
        backend: "DirectX 12".to_owned(),
        api: Some(Api::DirectX12),
        adapter: "NVIDIA GeForce RTX 4060".to_owned(),
        device,
        fallback: None,
    }
}

/// The software renderer took over from the hardware one.
pub(crate) fn fallen_back() -> Graphics {
    Graphics {
        backend: "vello-cpu".to_owned(),
        api: None,
        adapter: "CPU".to_owned(),
        device: GraphicsDevice::Software,
        fallback: Some("no suitable adapter".to_owned()),
    }
}

/// `device`, drawing through OpenGL.
pub(crate) fn on_opengl(device: GraphicsDevice) -> Graphics {
    Graphics {
        backend: "OpenGL".to_owned(),
        api: Some(Api::OpenGL),
        adapter: "Intel(R) HD Graphics 4000".to_owned(),
        ..report(device)
    }
}

const HARDWARE: [GraphicsDevice; 4] = [
    GraphicsDevice::Discrete,
    GraphicsDevice::Integrated,
    GraphicsDevice::Virtual,
    GraphicsDevice::Unknown,
];

/// Every report a run can hold: none yet, each device on DirectX 12 and on
/// OpenGL, and a fallback on each.
fn every_report() -> Vec<Option<Graphics>> {
    let devices = || HARDWARE.into_iter().chain([GraphicsDevice::Software]);
    let reports = || devices().map(report).chain(devices().map(on_opengl));
    let failed = reports().map(|report| Graphics {
        fallback: Some("failed".to_owned()),
        ..report
    });
    std::iter::once(None)
        .chain(reports().chain(failed).map(Some))
        .collect()
}

#[test]
fn sheets_draw_on_the_gpu_only_when_every_condition_holds() {
    for flag in [false, true] {
        for switch in [false, true] {
            for preference in [false, true] {
                for report in every_report() {
                    let is_hardware = report.as_ref().is_some_and(|r| {
                        r.fallback.is_none()
                            && r.device != GraphicsDevice::Software
                            && r.api != Some(Api::OpenGL)
                    });
                    assert_eq!(
                        decide(flag, switch, preference, report.as_ref()).is_on_gpu(),
                        (flag || switch) && preference && is_hardware,
                        "flag {flag}, switch {switch}, preference {preference}, {report:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn neither_the_build_nor_the_switch_is_not_offered_whatever_else_holds() {
    for preference in [false, true] {
        for report in every_report() {
            assert_eq!(
                decide(false, false, preference, report.as_ref()),
                SheetDrawing::NotOffered
            );
        }
    }
}

#[test]
fn the_reason_names_what_keeps_sheets_on_the_cpu() {
    let software = report(GraphicsDevice::Software);
    let fallen = fallen_back();
    for (flag, switch) in [(true, false), (false, true), (true, true)] {
        let decide = |preference, report| decide(flag, switch, preference, report);
        assert_eq!(decide(false, Some(&fallen)), SheetDrawing::Off);
        assert_eq!(decide(false, None), SheetDrawing::Off);
        assert_eq!(decide(true, None), SheetDrawing::Checking);
        assert_eq!(decide(true, Some(&fallen)), SheetDrawing::NoHardware);
        assert_eq!(
            decide(true, Some(&software)),
            SheetDrawing::SoftwareDriver(&software)
        );
    }
}

/// A card that draws through OpenGL keeps sheets on the CPU and is named; a
/// software driver on OpenGL is still named as a software driver.
#[test]
fn an_opengl_card_keeps_sheets_on_the_cpu() {
    for device in HARDWARE {
        let gl = on_opengl(device);
        assert_eq!(
            decide(true, false, true, Some(&gl)),
            SheetDrawing::OpenGlOnly(&gl)
        );
    }
    let software = on_opengl(GraphicsDevice::Software);
    assert_eq!(
        decide(true, false, true, Some(&software)),
        SheetDrawing::SoftwareDriver(&software)
    );
    for api in [Api::DirectX12, Api::Vulkan, Api::Metal] {
        let card = Graphics {
            api: Some(api),
            ..report(GraphicsDevice::Integrated)
        };
        assert!(decide(true, false, true, Some(&card)).is_on_gpu(), "{api}");
    }
}

/// A fallback counts even on a device that reads as hardware.
#[test]
fn a_fallback_wins_over_a_hardware_device() {
    for device in HARDWARE {
        let failed = Graphics {
            fallback: Some("failed".to_owned()),
            ..report(device)
        };
        assert_eq!(
            decide(true, false, true, Some(&failed)),
            SheetDrawing::NoHardware
        );
    }
}

#[test]
fn only_a_machine_reason_is_said_in_messages() {
    let i18n = I18n::en_us();
    let hardware = report(GraphicsDevice::Discrete);
    let gl = on_opengl(GraphicsDevice::Integrated);
    let software = Graphics {
        adapter: "llvmpipe".to_owned(),
        ..report(GraphicsDevice::Software)
    };
    for (drawing, expected) in [
        (SheetDrawing::NotOffered, None),
        (SheetDrawing::Off, None),
        (SheetDrawing::Checking, None),
        (
            SheetDrawing::NoHardware,
            Some("Hardware acceleration: not in use, no compatible graphics card was found."),
        ),
        (
            SheetDrawing::SoftwareDriver(&software),
            Some("Hardware acceleration: not in use, llvmpipe is a software graphics driver."),
        ),
        (
            SheetDrawing::OpenGlOnly(&gl),
            Some("Hardware acceleration: not in use, drawing through OpenGL is not supported."),
        ),
        (SheetDrawing::OnGpu(&hardware), None),
    ] {
        let said = drawing
            .message_line(&i18n)
            .map(|line| line.into_string().replace(['\u{2068}', '\u{2069}'], ""));
        assert_eq!(said.as_deref(), expected, "{drawing:?}");
    }
}

#[test]
fn each_state_has_its_status_line() {
    let i18n = I18n::en_us();
    let line = |drawing: SheetDrawing<'_>| {
        drawing
            .status_line(&i18n)
            .map(|line| line.into_string().replace(['\u{2068}', '\u{2069}'], ""))
    };
    let hardware = report(GraphicsDevice::Discrete);
    let gl = on_opengl(GraphicsDevice::Integrated);
    let software = Graphics {
        adapter: "llvmpipe".to_owned(),
        ..report(GraphicsDevice::Software)
    };
    for (drawing, expected) in [
        (SheetDrawing::NotOffered, None),
        (SheetDrawing::Off, Some("Off")),
        (SheetDrawing::Checking, Some("Checking the graphics card…")),
        (
            SheetDrawing::NoHardware,
            Some("Not in use: no compatible graphics card was found."),
        ),
        (
            SheetDrawing::SoftwareDriver(&software),
            Some("Not in use: llvmpipe is a software graphics driver."),
        ),
        (
            SheetDrawing::OpenGlOnly(&gl),
            Some("Not in use: drawing through OpenGL is not supported."),
        ),
        (
            SheetDrawing::OnGpu(&hardware),
            Some("Using NVIDIA GeForce RTX 4060 (DirectX 12)"),
        ),
    ] {
        assert_eq!(line(drawing).as_deref(), expected);
    }
}

/// Even a build that offers the GPU path does not ask about the graphics card
/// without a window.
#[test]
fn a_headless_run_never_asks_whatever_the_build() {
    for flag in [false, true] {
        for report in every_report() {
            assert!(!should_probe(flag, None, report.as_ref()), "flag {flag}");
        }
    }
}

#[test]
fn a_window_asks_where_the_gpu_path_is_offered_until_it_is_answered() {
    for flag in [false, true] {
        for switch in [false, true] {
            for report in every_report() {
                assert_eq!(
                    should_probe(flag, Some(switch), report.as_ref()),
                    (flag || switch) && report.is_none(),
                    "flag {flag}, switch {switch}, {report:?}"
                );
            }
        }
    }
}

/// The 3D view has no CPU drawing: only the software renderer, which drops
/// shaders, keeps its scene out (#3711).
#[test]
fn the_3d_view_draws_its_scene_unless_the_renderer_drops_shaders() {
    assert!(SchematicGpu::new(true).draws_3d(), "no report yet");
    for (graphics, draws) in [
        (report(GraphicsDevice::Discrete), true),
        (report(GraphicsDevice::Software), true),
        (on_opengl(GraphicsDevice::Integrated), true),
        (fallen_back(), false),
    ] {
        for saved in [false, true] {
            let mut gpu = SchematicGpu::new(saved);
            gpu.keep_report(graphics.clone());
            assert_eq!(gpu.draws_3d(), draws, "{graphics:?}");
        }
    }
}

#[test]
fn the_first_report_stands() {
    let mut gpu = SchematicGpu::new(true);
    gpu.launch(true);
    assert!(gpu.should_probe(false));
    assert!(gpu.keep_report(report(GraphicsDevice::Software)));
    assert!(!gpu.should_probe(true), "already answered");

    assert!(!gpu.keep_report(report(GraphicsDevice::Discrete)));
    assert!(!gpu.drawing().is_on_gpu(), "the first report stands");
}
