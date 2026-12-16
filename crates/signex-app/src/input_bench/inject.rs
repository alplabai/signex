//! The system's own way to send mouse input, so that an event takes the same
//! way to the window as one from a real mouse.

use iced::Point;

use super::check::Picture;
use super::script::Action;

#[cfg(target_os = "linux")]
pub use x11::Pointer;

#[cfg(windows)]
pub use win32::Pointer;

#[cfg(not(any(target_os = "linux", windows)))]
pub use none::Pointer;

/// X11 only, also through Xwayland: Wayland lets no program move the pointer.
#[cfg(target_os = "linux")]
mod x11 {
    use x11rb::connection::Connection as _;
    use x11rb::protocol::xproto::{self, ConnectionExt as _};
    use x11rb::protocol::xtest::ConnectionExt as _;
    use x11rb::rust_connection::RustConnection;

    use super::{Action, Picture, Point};

    pub struct Pointer {
        connection: RustConnection,
        root: xproto::Window,
        window: xproto::Window,
        /// The window's corner on the screen.
        origin: (i16, i16),
        size: (u16, u16),
    }

    fn told(error: impl std::fmt::Display) -> String {
        format!("X11 does not take the input (is this Wayland?): {error}")
    }

    impl Pointer {
        pub fn new(window: u64) -> Result<Self, String> {
            let (connection, screen) = x11rb::connect(None).map_err(told)?;
            let root = connection.setup().roots[screen].root;
            let window = u32::try_from(window).map_err(told)?;
            let origin = connection
                .translate_coordinates(window, root, 0, 0)
                .map_err(told)?
                .reply()
                .map_err(told)?;
            let origin = (origin.dst_x, origin.dst_y);
            let size = connection.get_geometry(window).map_err(told)?;
            let size = size.reply().map_err(told)?;
            let size = (size.width, size.height);
            Ok(Self {
                connection,
                root,
                window,
                origin,
                size,
            })
        }

        pub fn send(&self, action: Action) -> Result<(), String> {
            let (x, y) = self.origin;
            match action {
                Action::Move(to) => {
                    let (x, y) = (x + to.x as i16, y + to.y as i16);
                    self.fake(xproto::MOTION_NOTIFY_EVENT, 0, x, y)
                }
                Action::Press => self.fake(xproto::BUTTON_PRESS_EVENT, 1, 0, 0),
                Action::Release => self.fake(xproto::BUTTON_RELEASE_EVENT, 1, 0, 0),
                Action::PressRight => self.fake(xproto::BUTTON_PRESS_EVENT, 3, 0, 0),
                Action::ReleaseRight => self.fake(xproto::BUTTON_RELEASE_EVENT, 3, 0, 0),
                Action::Scroll { up } => {
                    let button = if up { 4 } else { 5 };
                    self.fake(xproto::BUTTON_PRESS_EVENT, button, 0, 0)?;
                    self.fake(xproto::BUTTON_RELEASE_EVENT, button, 0, 0)
                }
            }
        }

        /// Whether what is sent still goes to our window where it was: it
        /// has the focus (or, without a window manager, the pointer), and it
        /// has not moved. A popup of another program that takes no focus is
        /// not seen; the pointer check of each step still stops on a move.
        pub fn still_ours(&self) -> Result<(), String> {
            let focus = self.connection.get_input_focus().map_err(told)?;
            let focus = focus.reply().map_err(told)?.focus;
            let no_focus = [x11rb::NONE, u32::from(xproto::InputFocus::POINTER_ROOT)];
            let in_front = if no_focus.contains(&focus) {
                let under = self.connection.query_pointer(self.root).map_err(told)?;
                let under = under.reply().map_err(told)?.child;
                self.holds(under, self.window)?
            } else {
                // The focus on our window, its frame, or a window in it.
                self.holds(focus, self.window)? || self.holds(self.window, focus)?
            };
            if !in_front {
                return Err("stopped: the window is not in front any more".into());
            }
            let origin = self
                .connection
                .translate_coordinates(self.window, self.root, 0, 0);
            let origin = origin.map_err(told)?.reply().map_err(told)?;
            if (origin.dst_x, origin.dst_y) != self.origin {
                return Err("stopped: the window moved".into());
            }
            Ok(())
        }

        /// Whether `outer` is `inner` or one of the windows that hold it.
        fn holds(&self, outer: xproto::Window, inner: xproto::Window) -> Result<bool, String> {
            let mut at = inner;
            while at != self.root && at != x11rb::NONE {
                if at == outer {
                    return Ok(true);
                }
                let tree = self.connection.query_tree(at).map_err(told)?;
                at = tree.reply().map_err(told)?.parent;
            }
            Ok(false)
        }

        /// Where the pointer is, in the window.
        pub fn place(&self) -> Result<Point, String> {
            let place = self.connection.query_pointer(self.root).map_err(told)?;
            let place = place.reply().map_err(told)?;
            let (x, y) = self.origin;
            Ok(Point::new(
                f32::from(place.root_x - x),
                f32::from(place.root_y - y),
            ))
        }

        /// The window as it is on the screen.
        pub fn picture(&self) -> Result<Picture, String> {
            let ((x, y), (width, height)) = (self.origin, self.size);
            let format = xproto::ImageFormat::Z_PIXMAP;
            let image = self
                .connection
                .get_image(format, self.root, x, y, width, height, u32::MAX)
                .map_err(told)?
                .reply()
                .map_err(told)?;
            let (width, height) = (u32::from(width), u32::from(height));
            if image.data.len() != (width * height * 4) as usize {
                return Err("the screen does not have 4 bytes for a pixel".into());
            }
            Ok(Picture {
                width,
                height,
                pixels: image.data,
            })
        }

        fn fake(&self, kind: u8, detail: u8, x: i16, y: i16) -> Result<(), String> {
            let sent = self
                .connection
                .xtest_fake_input(kind, detail, 0, self.root, x, y, 0);
            sent.map_err(told)?;
            self.connection.flush().map_err(told)
        }
    }
}

#[cfg(windows)]
mod win32 {
    use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::{self as gdi, ClientToScreen};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse as input;
    use windows_sys::Win32::UI::WindowsAndMessaging as screen;

    use super::{Action, Picture, Point};

    pub struct Pointer {
        /// The window, as a number, since the pointer lives on a thread of
        /// its own.
        window: usize,
        /// The window's corner on the desktop.
        origin: (i32, i32),
        /// The desktop over all screens: its corner and its size.
        desktop: (i32, i32, i32, i32),
    }

    impl Pointer {
        pub fn new(window: u64) -> Result<Self, String> {
            let mut origin = POINT { x: 0, y: 0 };
            let handle = window as usize;
            let window = handle as HWND;
            // SAFETY: a window that is gone makes the call fail; `origin` is
            // a live local.
            if unsafe { ClientToScreen(window, &mut origin) } == 0 {
                return Err("the window has no place on the screen".into());
            }
            // SAFETY: it only reads a setting of the system.
            let metric = |index| unsafe { screen::GetSystemMetrics(index) };
            let desktop = (
                metric(screen::SM_XVIRTUALSCREEN),
                metric(screen::SM_YVIRTUALSCREEN),
                metric(screen::SM_CXVIRTUALSCREEN).max(1),
                metric(screen::SM_CYVIRTUALSCREEN).max(1),
            );
            let origin = (origin.x, origin.y);
            Ok(Self {
                window: handle,
                origin,
                desktop,
            })
        }

        /// Whether what is sent still goes to our window where it was: in
        /// front, and not moved.
        pub fn still_ours(&self) -> Result<(), String> {
            // SAFETY: it only asks, and the handle is only compared.
            if unsafe { screen::GetForegroundWindow() as usize } != self.window {
                return Err("stopped: the window is not in front any more".into());
            }
            let mut origin = POINT { x: 0, y: 0 };
            // SAFETY: a window that is gone makes the call fail; `origin` is
            // a live local.
            if unsafe { ClientToScreen(self.window as HWND, &mut origin) } == 0
                || (origin.x, origin.y) != self.origin
            {
                return Err("stopped: the window moved".into());
            }
            Ok(())
        }

        /// Where the pointer is, in the window.
        pub fn place(&self) -> Result<Point, String> {
            let mut place = POINT { x: 0, y: 0 };
            // SAFETY: `place` is a live local.
            if unsafe { screen::GetCursorPos(&mut place) } == 0 {
                return Err("Windows does not say where the mouse is".into());
            }
            Ok(Point::new(
                (place.x - self.origin.0) as f32,
                (place.y - self.origin.1) as f32,
            ))
        }

        /// The window as it is on the screen.
        pub fn picture(&self) -> Result<Picture, String> {
            let failed = || String::from("Windows gives no picture of the screen");
            let mut inside = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            // SAFETY: a window that is gone makes the call fail; `inside` is
            // a live local.
            if unsafe { screen::GetClientRect(self.window as HWND, &mut inside) } == 0 {
                return Err(failed());
            }
            let (width, height) = (inside.right, inside.bottom);
            if width <= 0 || height <= 0 {
                return Err(failed());
            }
            let mut pixels = vec![0; width as usize * height as usize * 4];
            let mut info = gdi::BITMAPINFO {
                bmiHeader: gdi::BITMAPINFOHEADER {
                    biSize: size_of::<gdi::BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    // Negative: from the top down.
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: gdi::BI_RGB,
                    ..Default::default()
                },
                ..Default::default()
            };
            // SAFETY: each call fails on a handle that an earlier one did not
            // give. The bitmap is taken out again before it is read and
            // deleted, and `pixels` has 4 bytes for each pixel asked for.
            let lines = unsafe {
                let desktop = gdi::GetDC(std::ptr::null_mut());
                let memory = gdi::CreateCompatibleDC(desktop);
                let bitmap = gdi::CreateCompatibleBitmap(desktop, width, height);
                let before = gdi::SelectObject(memory, bitmap);
                let (x, y) = self.origin;
                let copied = gdi::BitBlt(memory, 0, 0, width, height, desktop, x, y, gdi::SRCCOPY);
                gdi::SelectObject(memory, before);
                let lines = if copied == 0 {
                    0
                } else {
                    let into = pixels.as_mut_ptr().cast();
                    let colors = gdi::DIB_RGB_COLORS;
                    gdi::GetDIBits(memory, bitmap, 0, height as u32, into, &mut info, colors)
                };
                gdi::DeleteObject(bitmap);
                gdi::DeleteDC(memory);
                gdi::ReleaseDC(std::ptr::null_mut(), desktop);
                lines
            };
            if lines != height {
                return Err(failed());
            }
            Ok(Picture {
                width: width as u32,
                height: height as u32,
                pixels,
            })
        }

        pub fn send(&self, action: Action) -> Result<(), String> {
            let (dx, dy, data, flags) = match action {
                Action::Move(to) => {
                    let (left, top, width, height) = self.desktop;
                    // The middle of the pixel, in 65536ths of the desktop.
                    let part = |at: i32, size: i32| {
                        ((i64::from(at) * 2 + 1) * 65536 / (i64::from(size) * 2)) as i32
                    };
                    (
                        part(self.origin.0 + to.x as i32 - left, width),
                        part(self.origin.1 + to.y as i32 - top, height),
                        0,
                        input::MOUSEEVENTF_MOVE
                            | input::MOUSEEVENTF_ABSOLUTE
                            | input::MOUSEEVENTF_VIRTUALDESK,
                    )
                }
                Action::Press => (0, 0, 0, input::MOUSEEVENTF_LEFTDOWN),
                Action::Release => (0, 0, 0, input::MOUSEEVENTF_LEFTUP),
                Action::PressRight => (0, 0, 0, input::MOUSEEVENTF_RIGHTDOWN),
                Action::ReleaseRight => (0, 0, 0, input::MOUSEEVENTF_RIGHTUP),
                Action::Scroll { up } => {
                    let notch = screen::WHEEL_DELTA as i32;
                    let notch = if up { notch } else { -notch };
                    (0, 0, notch as u32, input::MOUSEEVENTF_WHEEL)
                }
            };
            let event = input::INPUT {
                r#type: input::INPUT_MOUSE,
                Anonymous: input::INPUT_0 {
                    mi: input::MOUSEINPUT {
                        dx,
                        dy,
                        mouseData: data as _,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            };
            let size = size_of::<input::INPUT>() as i32;
            // SAFETY: one event of the size given, alive during the call.
            if unsafe { input::SendInput(1, &event, size) } == 1 {
                Ok(())
            } else {
                Err("Windows does not take the input".into())
            }
        }
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
mod none {
    use super::{Action, Picture, Point};

    pub struct Pointer;

    impl Pointer {
        pub fn new(_window: u64) -> Result<Self, String> {
            Err("the script runs on Linux (X11) and Windows; SIGNEX_BENCH_RECORD everywhere".into())
        }

        pub fn still_ours(&self) -> Result<(), String> {
            Err("no script on this system".into())
        }

        pub fn place(&self) -> Result<Point, String> {
            Ok(Point::ORIGIN)
        }

        pub fn picture(&self) -> Result<Picture, String> {
            Err("no picture of the screen on this system".into())
        }

        pub fn send(&self, _action: Action) -> Result<(), String> {
            Ok(())
        }
    }
}
