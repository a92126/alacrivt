//! M2 实机测试: GBM + EGL + GLES2 在真实 DRM 设备上的渲染验证。
//!
//! 该示例在真实硬件（如 KVM virtio-gpu）上执行与 headless 测试相同的
//! EGL 上下文创建 + glClear + 像素验证流程，并通过 `drmModeSetCrtc` 将
//! 渲染结果显示到屏幕上（可在 QEMU/VNC 窗口观察）。
//!
//! ## 用法
//! ```bash
//! cargo build --release -p alacritty_kms --example kms_egl_demo
//! sudo ./target/release/examples/kms_egl_demo
//! ```
//!
//! 该示例以 root 身份直接打开 `/dev/dri/card0`（libseat rootless 集成属 M6）。
//! 成功时输出 `=== M2 EGL+GBM TEST PASSED ===` 并写入 `/tmp/kms_egl_demo.ppm`
//! 供像素级验证；失败时打印具体步骤并返回非零退出码。

use std::os::unix::io::{AsFd, AsRawFd, FromRawFd, OwnedFd};

use alacritty_kms::egl::{EglDisplay, EglSurface, EglSurfaceConfig};
use alacritty_kms::gbm::{GbmDevice, GbmSurface};
use drm::control::Device as ControlDevice;
use khronos_egl as egl;

/// 简化日志记录器：将 log 记录输出到 stderr。
struct StderrLogger;

impl log::Log for StderrLogger {
    fn enabled(&self, _metadata: &log::Metadata) -> bool {
        true
    }

    fn log(&self, record: &log::Record) {
        eprintln!("{} [{}] {}", record.level(), record.target(), record.args());
    }

    fn flush(&self) {}
}

fn init_logger() {
    static LOGGER: StderrLogger = StderrLogger;
    log::set_logger(&LOGGER).ok();
    let level = std::env::var("RUST_LOG")
        .ok()
        .map(|s| match s.to_lowercase().as_str() {
            "trace" => log::LevelFilter::Trace,
            "debug" => log::LevelFilter::Debug,
            "warn" => log::LevelFilter::Warn,
            "error" => log::LevelFilter::Error,
            _ => log::LevelFilter::Info,
        })
        .unwrap_or(log::LevelFilter::Info);
    log::set_max_level(level);
}

/// 封装 DRM 设备 fd 并实现 `drm::control::Device` trait。
struct Card(OwnedFd);

impl AsFd for Card {
    fn as_fd(&self) -> std::os::unix::io::BorrowedFd<'_> {
        self.0.as_fd()
    }
}

impl drm::Device for Card {}
impl drm::control::Device for Card {}

fn main() {
    init_logger();

    if let Err(e) = run() {
        eprintln!("=== M2 EGL+GBM TEST FAILED: {e} ===");
        std::process::exit(1);
    }
    println!("=== M2 EGL+GBM TEST PASSED ===");
}

fn run() -> Result<(), String> {
    // 1. 打开 DRM 设备。
    log::info!("[1] Opening /dev/dri/card0");
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/dri/card0")
        .map_err(|e| format!("open /dev/dri/card0: {e}"))?;
    let card_fd: OwnedFd = file.into();
    let card = Card(card_fd);

    // 2. 枚举资源，找到 connected connector 和首选 mode。
    log::info!("[2] Enumerating connectors");
    let resources = card.resource_handles().map_err(|e| format!("resource_handles: {e}"))?;

    let mut selected_connector = None;
    let mut selected_mode = None;
    for &conn_handle in resources.connectors() {
        let info =
            card.get_connector(conn_handle, false).map_err(|e| format!("get_connector: {e}"))?;
        if info.state() == drm::control::connector::State::Connected {
            let mode = info
                .modes()
                .iter()
                .find(|m| m.mode_type().contains(drm::control::ModeTypeFlags::PREFERRED))
                .or_else(|| info.modes().first());
            if let Some(mode) = mode {
                let (w, h) = mode.size();
                log::info!("Selected connector {:?}, mode {w}x{h}", u32::from(conn_handle));
                selected_connector = Some(conn_handle);
                selected_mode = Some(*mode);
                break;
            }
        }
    }
    let conn_handle = selected_connector.ok_or("no connected connector with a mode")?;
    let mode = selected_mode.ok_or("no mode selected")?;

    // 3. 选择 CRTC（简化：第一个空闲 CRTC）。
    log::info!("[3] Selecting CRTC");
    let crtc_handle = resources.crtcs().first().copied().ok_or("no CRTC available")?;
    log::info!("Using CRTC {}", u32::from(crtc_handle));

    // 4. 创建 GBM device（复用 DRM fd）。
    log::info!("[4] Creating GBM device");
    let dup_fd = unsafe { libc::dup(card.as_fd().as_raw_fd()) };
    if dup_fd < 0 {
        return Err(format!("dup failed: {}", std::io::Error::last_os_error()));
    }
    // SAFETY: dup_fd is a valid, owned descriptor (checked >= 0 above).
    let gbm_fd: OwnedFd = unsafe { OwnedFd::from_raw_fd(dup_fd) };
    let gbm = GbmDevice::from_fd(gbm_fd).map_err(|e| format!("GBM device: {e}"))?;

    // 5. 创建 GBM surface，多格式回退以兼容 virtio-gpu。
    log::info!("[5] Creating GBM surface (format fallback)");
    let formats = [gbm::Format::Xrgb8888, gbm::Format::Argb8888, gbm::Format::Rgb565];
    let mut surface: Option<GbmSurface> = None;
    let mut chosen_format = 0u32;
    let mut chosen_format_enum = gbm::Format::Xrgb8888;
    let (width, height) = mode.size();
    for fmt in formats {
        log::debug!("  trying format {fmt:?}");
        match gbm.create_surface_with_format(width as u32, height as u32, fmt) {
            Ok(s) => {
                chosen_format = fmt as u32;
                chosen_format_enum = fmt;
                surface = Some(s);
                log::info!("  surface created with {fmt:?}");
                break;
            },
            Err(e) => {
                log::warn!("  {fmt:?} failed: {e}");
            },
        }
    }
    let surface = surface.ok_or("no GBM surface format worked")?;

    // 6. 创建 EGL display（从 GBM device 指针）。
    log::info!("[6] Creating EGL display from GBM device");
    let display = unsafe { EglDisplay::from_gbm_device(gbm.raw_device_ptr()) }
        .map_err(|e| format!("EGL display: {e}"))?;

    // 7. 选择 EGL config：匹配 GBM format 的 native visual id。
    log::info!("[7] Choosing EGL config matching format {chosen_format:#x}");
    let config_attribs = [
        egl::RED_SIZE,
        8,
        egl::GREEN_SIZE,
        8,
        egl::BLUE_SIZE,
        8,
        egl::SURFACE_TYPE,
        egl::WINDOW_BIT,
        egl::RENDERABLE_TYPE,
        egl::OPENGL_ES2_BIT,
        egl::NONE,
    ];
    let config = display
        .choose_config_matching(&config_attribs, chosen_format)
        .map_err(|e| format!("choose config: {e}"))?
        .ok_or("no matching EGL config")?;

    // 8. 创建 GLES2 context（context 是 Copy handle，先创建再让 surface 接管 display）。
    log::info!("[8] Creating GLES2 context");
    let context = display.create_context(config).map_err(|e| format!("EGL context: {e}"))?;

    // 9. 创建 EGL surface（从 GBM surface 指针，接管 display）。
    log::info!("[9] Creating EGL surface from GBM surface");
    let egl_surface_config = EglSurfaceConfig { width: width as u32, height: height as u32 };
    let egl_surface = unsafe {
        EglSurface::from_gbm_surface(
            display,
            config,
            surface.raw_surface_ptr(),
            &egl_surface_config,
        )
    }
    .map_err(|e| format!("EGL surface: {e}"))?;

    // 10. make current。
    log::info!("[10] eglMakeCurrent");
    egl_surface.make_current(&context.handle()).map_err(|e| format!("eglMakeCurrent: {e}"))?;

    // 11. 渲染：清屏为红色，验证像素（在 swap 之前读取 back buffer）。
    //
    // 使用红色 (255,0,0) 而非绿色，因为绿色在 RGB/BGR 两种通道序下对称，
    // 无法检测通道序错误；红色能明确验证 RGB 通道顺序是否正确。
    log::info!("[11] Rendering: clear to red + pixel verify");
    egl_surface.clear(1.0, 0.0, 0.0, 1.0).map_err(|e| format!("glClear: {e}"))?;

    // 读取中心像素验证颜色。
    let pixel = egl_surface
        .read_pixel(width as u32 / 2, height as u32 / 2)
        .map_err(|e| format!("glReadPixels: {e}"))?;
    log::info!("Center pixel after red clear: {pixel:?}");
    if pixel[0] < 200 {
        return Err(format!("expected red center pixel, got {pixel:?}"));
    }
    if pixel[1] > 50 || pixel[2] > 50 {
        return Err(format!("expected pure red (no green/blue), got {pixel:?}"));
    }

    // 12. 写入 PPM 供像素级验证。
    log::info!("[12] Writing /tmp/kms_egl_demo.ppm");
    let pixels = egl_surface
        .read_pixels(0, 0, width as u32, height as u32)
        .map_err(|e| format!("glReadPixels full: {e}"))?;
    write_ppm("/tmp/kms_egl_demo.ppm", width as u32, height as u32, &pixels)
        .map_err(|e| format!("write ppm: {e}"))?;

    // 13. 交换前后缓冲，使渲染结果进入 front buffer。
    log::info!("[13] eglSwapBuffers");
    egl_surface.swap_buffers().map_err(|e| format!("eglSwapBuffers: {e}"))?;

    // 14. 锁定 front buffer，创建 DRM framebuffer，SetCrtc 显示。
    log::info!("[14] Presenting to screen via drmModeSetCrtc");
    // SAFETY: 每帧一次 lock，此处调用后直接 page 到屏幕。
    let bo = unsafe { surface.lock_front_buffer_raw() }.map_err(|e| format!("lock front: {e}"))?;

    // 按实际选中的 GBM 格式映射 depth/bpp（add_framebuffer 使用 legacy AddFB）。
    let (depth, bpp) = match chosen_format_enum {
        gbm::Format::Rgb565 => (16, 16),
        gbm::Format::Argb8888 | gbm::Format::Xrgb8888 => (24, 32),
        other => {
            return Err(format!("unsupported chosen format for AddFB: {other:?}"));
        },
    };
    let fb_handle =
        card.add_framebuffer(&bo, depth, bpp).map_err(|e| format!("add_framebuffer: {e}"))?;

    // 在首次 set_crtc 之前捕获 CRTC 原始状态，供退出时恢复。
    let saved_crtc = card.get_crtc(crtc_handle).ok();

    card.set_crtc(crtc_handle, Some(fb_handle), (0, 0), &[conn_handle], Some(mode))
        .map_err(|e| format!("set_crtc: {e}"))?;
    log::info!("Displayed framebuffer {fb_handle:?} on crtc {}", u32::from(crtc_handle));

    // 15. 停留展示几秒，然后恢复 CRTC。
    log::info!("[15] Holding scanout for 5 seconds (observe the QEMU window)...");
    std::thread::sleep(std::time::Duration::from_secs(5));

    // 恢复原始 CRTC 状态（仅当它确实持有原始 framebuffer 时）。
    if let Some(saved) = &saved_crtc {
        if let Some(orig_fb) = saved.framebuffer() {
            let (x, y) = saved.position();
            let _ = card.set_crtc(crtc_handle, Some(orig_fb), (x, y), &[conn_handle], saved.mode());
        }
    }
    // 销毁我们自己创建的 framebuffer（此时 CRTC 已不再引用它）。
    let _ = card.destroy_framebuffer(fb_handle);

    Ok(())
}

/// 将 RGBA 像素写入 PPM（P6 二进制格式，丢弃 alpha）。
fn write_ppm(path: &str, width: u32, height: u32, pixels: &[[u8; 4]]) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::fs::File::create(path)?;
    writeln!(f, "P6")?;
    writeln!(f, "{width} {height}")?;
    writeln!(f, "255")?;
    let mut rgb = Vec::with_capacity((width * height * 3) as usize);
    for px in pixels {
        rgb.push(px[0]);
        rgb.push(px[1]);
        rgb.push(px[2]);
    }
    f.write_all(&rgb)?;
    Ok(())
}
