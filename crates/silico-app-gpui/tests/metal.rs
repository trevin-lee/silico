//! The viewport drawn by Metal into the window's view, on macOS: the shell in a real window
//! of GPUI's (its own test platform shows no native view), on the fake kernel, its frames
//! drawn by the machine's GPU into the `CAMetalLayer` of the view GPUI shows beneath its
//! content (docs/design/gpui-port.md, section 3). AppKit's windows are made on the main
//! thread, which no test harness runs a test on, so this is a harness of its own: one test,
//! `the_viewport_draws_into_the_windows_view_on_metal`, listed and run as libtest's are (for
//! nextest), but only where `SILICO_METAL_WINDOW=1` (the app's macOS lane,
//! .github/workflows/app-macos.yml): elsewhere it lists none, and opens no window.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::Write as _;
use std::process::ExitCode;

mod common;

const NAME: &str = "the_viewport_draws_into_the_windows_view_on_metal";

/// libtest's options given their value as the next argument.
const TAKES_VALUE: [&str; 7] = [
    "--format",
    "--test-threads",
    "--skip",
    "--color",
    "--logfile",
    "--shuffle-seed",
    "-Z",
];

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let wanted = cfg!(target_os = "macos")
        && std::env::var_os("SILICO_METAL_WINDOW").is_some_and(|v| v == "1");
    let exact = args.iter().any(|a| a == "--exact");
    // The test's name filters (libtest's arguments but the options and their values) and
    // its skips (`--skip`'s values, `--skip NAME` or `--skip=NAME`), each matched as libtest
    // matches them: the name containing it, or equal to it with `--exact`.
    let mut filters = Vec::new();
    let mut skips = Vec::new();
    let mut given = args.iter().map(String::as_str);
    while let Some(arg) = given.next() {
        if arg == "--skip" {
            skips.extend(given.next());
        } else if let Some(skip) = arg.strip_prefix("--skip=") {
            skips.push(skip);
        } else if TAKES_VALUE.contains(&arg) {
            given.next();
        } else if !arg.starts_with('-') {
            filters.push(arg);
        }
    }
    let matches = |f: &&str| if exact { *f == NAME } else { NAME.contains(*f) };
    let chosen = (filters.is_empty() || filters.iter().any(matches)) && !skips.iter().any(matches);
    if args.iter().any(|a| a == "--list") {
        if wanted && chosen && !args.iter().any(|a| a == "--ignored") {
            let _ = writeln!(std::io::stdout(), "{NAME}: test");
        }
        return ExitCode::SUCCESS;
    }
    if !wanted || !chosen {
        let _ = writeln!(
            std::io::stdout(),
            "running 0 tests (the Metal window's test runs where SILICO_METAL_WINDOW=1, on macOS)"
        );
        return ExitCode::SUCCESS;
    }
    let _ = writeln!(std::io::stdout(), "running 1 test");
    #[cfg(target_os = "macos")]
    {
        window::run()
    }
    #[cfg(not(target_os = "macos"))]
    ExitCode::SUCCESS
}

#[cfg(target_os = "macos")]
mod window {
    use std::cell::RefCell;
    use std::io::Write as _;
    use std::process::ExitCode;
    use std::rc::Rc;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    use std::time::{Duration, Instant};

    use gpui::{
        AppContext as _, AsyncApp, Bounds, Entity, WindowBounds, WindowHandle, WindowOptions, px,
        size,
    };
    use silico_app_gpui::{Adapter, Shell, Start};
    use silico_core::kernel::Clients;
    use silico_core::views::NamedView;

    use super::NAME;
    use crate::common::fake::{BLOCK, sessions};

    /// How long any one wait may take: each takes a second or two, and a mutant that breaks
    /// one fails in this, under the macOS lane's mutants' limit for the whole test.
    const PATIENCE: Duration = Duration::from_secs(30);

    /// The app run on this (the main) thread, the window opened and its checks run; the
    /// process ended by them, passed or failed, as GPUI's app never returns.
    pub fn run() -> ExitCode {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("block.silico");
        std::fs::write(&path, BLOCK).unwrap();
        let sessions = sessions(dir.path(), &Arc::new(AtomicBool::new(false)));
        gpui_platform::application().run(move |cx| {
            gpui_core::init(cx);
            cx.text_system()
                .add_fonts(silico_app_gpui::fonts())
                .unwrap();
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(800.0), px(600.0)),
                    cx,
                ))),
                ..Default::default()
            };
            let made = Rc::new(RefCell::new(None));
            let keep = Rc::clone(&made);
            let start = Start {
                path: Some(path),
                view: NamedView::Top,
                adapter: Adapter::Metal,
                scale: None,
            };
            let opening = cx.open_window(options, move |window, cx| {
                let shell = cx.new(|cx| Shell::new(sessions, start, cx));
                *keep.borrow_mut() = Some(shell.clone());
                cx.new(|cx| gpui_core::Root::new(shell, window, cx))
            });
            cx.spawn(async move |cx| {
                let ended = match opening.await {
                    Ok(handle) => {
                        cx.update(|cx| cx.activate(true));
                        let shell = made.borrow().clone().unwrap();
                        checks(cx, &shell, handle).await
                    }
                    Err(e) => Err(format!("the window couldn't be opened: {e}")),
                };
                // The temporary directory goes with the process.
                let _ = &dir;
                match ended {
                    Ok(()) => {
                        let _ = writeln!(std::io::stdout(), "test {NAME} ... ok");
                        std::process::exit(0);
                    }
                    Err(why) => {
                        let _ = writeln!(std::io::stdout(), "test {NAME} ... FAILED");
                        let _ = writeln!(std::io::stderr(), "{why}");
                        std::process::exit(1);
                    }
                }
            })
            .detach();
        });
        let _ = writeln!(std::io::stderr(), "the app ended before its checks did");
        ExitCode::FAILURE
    }

    /// Frames asked for till `done`, or `what` said as the failure; and failed at once on the
    /// viewport's or the shell's fault.
    async fn until<P: Clients + 'static>(
        cx: &mut AsyncApp,
        shell: &Entity<Shell<P>>,
        what: &str,
        done: impl Fn(&Shell<P>) -> bool,
    ) -> Result<(), String> {
        let started = Instant::now();
        loop {
            let (fault, finished) = cx.update(|cx| {
                shell.update(cx, |_, cx| cx.notify());
                let s = shell.read(cx);
                (
                    s.viewport()
                        .fault()
                        .or_else(|| s.problem().map(str::to_owned)),
                    done(s),
                )
            });
            if let Some(fault) = fault {
                return Err(format!("waiting till {what}, the viewport failed: {fault}"));
            }
            if finished {
                return Ok(());
            }
            if started.elapsed() > PATIENCE {
                return Err(format!("waited {PATIENCE:?} till {what}"));
            }
            cx.background_executor()
                .timer(Duration::from_millis(16))
                .await;
        }
    }

    /// What the viewport's device says of the window's view: how many times its surface has
    /// been configured, and its size.
    fn surface<P: Clients + 'static>(
        cx: &mut AsyncApp,
        shell: &Entity<Shell<P>>,
    ) -> (u64, Option<[u32; 2]>, [u32; 2]) {
        cx.update(|cx| {
            let viewport = shell.read(cx).viewport();
            let gpu = viewport.gpu().unwrap();
            (gpu.configurations(), gpu.configured(), viewport.size())
        })
    }

    /// The checks: the view shown and drawn into, configured at the frame's size, and again
    /// only when its surface is outdated or the window resized.
    async fn checks<P: Clients + 'static, V: 'static>(
        cx: &mut AsyncApp,
        shell: &Entity<Shell<P>>,
        window: WindowHandle<V>,
    ) -> Result<(), String> {
        view_alone()?;
        // Metal's device, and the block drawn into the window's view, which is seen.
        until(cx, shell, "the viewport's device is ready", |s| {
            s.viewport().ready()
        })
        .await?;
        until(
            cx,
            shell,
            "the block is drawn into the window's view",
            |s| {
                let viewport = s.viewport();
                viewport.bodies() == 1
                    && viewport.showing()
                    && viewport.frames() > 0
                    && viewport
                        .gpu()
                        .is_some_and(|gpu| gpu.configured() == Some(viewport.size()))
                    && s.view_seen()
            },
        )
        .await?;
        let (once, at, size) = surface(cx, shell);
        if once == 0 || at != Some(size) {
            return Err(format!(
                "the surface was configured {once} times, at {at:?}, for a frame of {size:?}"
            ));
        }
        // Frames drawn with nothing changed but the model, read again three times (a frame is
        // drawn only when what it shows changes): the view isn't made or configured again.
        for _ in 0..3 {
            let (reads, frames) = cx.update(|cx| {
                let viewport = shell.read(cx).viewport();
                (viewport.reads(), viewport.frames())
            });
            cx.update(|cx| {
                shell.update(cx, |s, cx| {
                    s.viewport_mut().model_changed();
                    cx.notify();
                });
            });
            until(cx, shell, "the model is read and drawn again", |s| {
                s.viewport().reads() > reads && s.viewport().frames() > frames
            })
            .await?;
        }
        let (again, _, _) = surface(cx, shell);
        let still = cx.update(|cx| {
            let s = shell.read(cx);
            s.view_seen() && s.viewport().showing()
        });
        if again != once || !still {
            return Err(format!(
                "frames with nothing changed configured the surface {again} times (shown and \
                 drawn into: {still})"
            ));
        }
        // The pixels the window shows, read back from the view's drawable: the block lit, the
        // background at its corner.
        pixels(cx, shell).await?;
        // Its surface outdated: configured again, at the same size.
        let (now, _, _) = surface(cx, shell);
        cx.update(|cx| shell.update(cx, |s, _| s.viewport_mut().surface_outdated()));
        until(cx, shell, "the outdated surface is configured again", |s| {
            s.viewport()
                .gpu()
                .is_some_and(|gpu| gpu.configurations() == now + 1)
        })
        .await?;
        let (_, at, size) = surface(cx, shell);
        if at != Some(size) {
            return Err(format!(
                "configured again at {at:?}, for a frame of {size:?}"
            ));
        }
        // The window resized: configured at the new frame's size.
        let before = size;
        window
            .update(cx, |_, window, _| window.resize(size_of(640.0, 480.0)))
            .map_err(|e| format!("the window couldn't be resized: {e}"))?;
        until(
            cx,
            shell,
            "the resized frame's surface is configured",
            |s| {
                let viewport = s.viewport();
                viewport.size() != before
                    && viewport
                        .gpu()
                        .is_some_and(|gpu| gpu.configured() == Some(viewport.size()))
            },
        )
        .await?;
        let (after, _, _) = surface(cx, shell);
        if after < now + 2 {
            return Err(format!(
                "the surface was configured {after} times by the resize's end, {now} before \
                 the outdated surface and the resize"
            ));
        }
        // The device lost, as a GPU reset would lose it: said over the pane, the view hidden,
        // and the rest of the window going on.
        cx.update(|cx| shell.update(cx, |s, cx| s.lose_device(cx)));
        let started = Instant::now();
        loop {
            let (fault, seen) = cx.update(|cx| {
                shell.update(cx, |_, cx| cx.notify());
                let s = shell.read(cx);
                (s.viewport().fault(), s.view_seen())
            });
            if let Some(fault) = &fault
                && !seen
            {
                if fault != "The viewport's GPU device was lost: Destroyed" {
                    return Err(format!("the lost device was said as {fault:?}"));
                }
                break;
            }
            if started.elapsed() > PATIENCE {
                return Err(format!(
                    "waited {PATIENCE:?} till the lost device was said and its view hidden: \
                     {fault:?}, seen {seen}"
                ));
            }
            cx.background_executor()
                .timer(Duration::from_millis(16))
                .await;
        }
        Ok(())
    }

    /// A view made alone, in no window: not seen, and drawn into only once a surface is
    /// made on its layer.
    fn view_alone() -> Result<(), String> {
        let view = silico_surface::MetalView::new().map_err(|e| e.to_string())?;
        if view.surfaced() || view.visible() {
            return Err(format!(
                "a view in no window, with no surface, said surfaced {} and visible {}",
                view.surfaced(),
                view.visible()
            ));
        }
        // Its layer's pixels per point: each finite scale above 0 it's given, the rest left
        // out (not a number, infinite, 0, or below), a change after them taken.
        view.set_scale(2.5);
        for (given, want) in [
            (f64::NAN, 2.5),
            (f64::INFINITY, 2.5),
            (0.0, 2.5),
            (-1.0, 2.5),
            (3.0, 3.0),
        ] {
            view.set_scale(given);
            if view.scale() != want {
                return Err(format!(
                    "a view's scale, {given} given after those before it, is {}, not {want}",
                    view.scale()
                ));
            }
        }
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::METAL,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let _surface = view.surface(&instance).map_err(|e| e.to_string())?;
        if !view.surfaced() || view.visible() {
            return Err(format!(
                "a view in no window, a surface made on it, said surfaced {} and visible {}",
                view.surfaced(),
                view.visible()
            ));
        }
        Ok(())
    }

    /// The frame shown read back: the block's lit colour over a hundredth of it at least, the
    /// viewport's background at its corner.
    async fn pixels<P: Clients + 'static>(
        cx: &mut AsyncApp,
        shell: &Entity<Shell<P>>,
    ) -> Result<(), String> {
        cx.update(|cx| {
            shell.update(cx, |s, cx| {
                s.viewport_mut().capture_next_frame();
                cx.notify();
            });
        });
        until(cx, shell, "the frame shown is read back", |s| {
            s.viewport()
                .gpu()
                .is_some_and(|gpu| gpu.captured().is_some())
        })
        .await?;
        let (size, pixels) = cx.update(|cx| {
            let gpu = shell.read(cx).viewport().gpu().unwrap();
            let (size, pixels) = gpu.captured().unwrap();
            (size, pixels.to_vec())
        });
        let [width, height] = size;
        if pixels.len() != width as usize * height as usize * 4 {
            return Err(format!(
                "a frame of {width} × {height} read back as {} bytes",
                pixels.len()
            ));
        }
        // BGRA, sRGB: the pixel at (x, y) as RGB.
        let rgb = |x: u32, y: u32| {
            let at = (y as usize * width as usize + x as usize) * 4;
            [pixels[at + 2], pixels[at + 1], pixels[at]]
        };
        let corner = rgb(2, 2);
        let background = silico_app_gpui::gpu::BACKGROUND;
        if corner
            .iter()
            .zip(background)
            .any(|(&got, want)| got.abs_diff(want) > 1)
        {
            return Err(format!(
                "the frame's corner is {corner:02x?}, not the background {background:02x?}"
            ));
        }
        // The block as the fake kernel meshes it: one triangle across its box, its normals the
        // eye's way, and its edges along the box's diagonal, through the frame's centre (so the
        // centre is an edge's stroke, not the body). Its lit body colour (`theme::VIEWPORT_BODY`,
        // b9 c0 ca) is far brighter than the background, and no redder than it is blue, as the
        // body is: at least a hundredth of the frame is so lit.
        let lit = |[r, g, b]: [u8; 3]| {
            let floor = background[2] + 64;
            r > floor && g > floor && b > floor && r <= b
        };
        let total = width as usize * height as usize;
        let mut count = 0usize;
        let mut brightest = [0u8; 3];
        for y in 0..height {
            for x in 0..width {
                let pixel = rgb(x, y);
                if lit(pixel) {
                    count += 1;
                }
                if pixel.iter().map(|&c| u32::from(c)).sum::<u32>()
                    > brightest.iter().map(|&c| u32::from(c)).sum::<u32>()
                {
                    brightest = pixel;
                }
            }
        }
        if count * 100 < total {
            return Err(format!(
                "{count} of the frame's {total} pixels are the block's lit body colour (the \
                 brightest {brightest:?}, the centre {:?})",
                rgb(width / 2, height / 2)
            ));
        }
        Ok(())
    }

    fn size_of(width: f32, height: f32) -> gpui::Size<gpui::Pixels> {
        size(px(width), px(height))
    }
}
