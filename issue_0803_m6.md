# issue_0803_m6 — M6 系统集成与端到端遗留问题清单

> 来源：drm_0803_m6 分支 code review（M6 完成态，19 commits，实机 Radeon GPU 验证通过）
> 范围：M6 统一归档 — 遗留问题 + 已知限制
> 状态：🕐 待处理 → ✅ 已修复（#1-#5），#6 脚本就绪

---

## 1. [中高] SIGUSR1/SIGUSR2 信号处理器非 async-signal-safe

- **位置**：`winit_drm/src/platform_impl/linux/linux_kms/event_loop.rs` `vt_signal_handler`
- **问题**：信号处理器在信号上下文中执行 `global_session_state().lock()`（Mutex）、`Arc` clone，并调用 `SessionState::resume()/suspend()`（内部再锁 `present`/`device` 等 Mutex + DRM ioctl）。`Mutex::lock` 与 DRM ioctl 均非 async-signal-safe；信号恰在锁持有期间到达会死锁，Arc 引用计数在信号上下文亦不安全。
- **修复（已完成）**：✅ handler 改为仅 `write()` 字节到 self-pipe（`pipe2(O_NONBLOCK|O_CLOEXEC)`，1=SIGUSR1/resume、2=SIGUSR2/suspend），EventLoop 持 pipe 读端，`poll_once` 的 `drain_vt_signal` 读字节后执行真正的 suspend/resume。

## 2. [中] autorepeat 配置仅启动时读取，config reload 不生效

- **位置**：`alacritty/src/main.rs` `EventLoopBuilderExtKms::with_autorepeat`；`winit_drm/src/platform/kms.rs`
- **问题**：`repeat_delay`/`repeat_interval` 在 EventLoop 构建时一次性传入，运行中 reload `alacritty.toml`（SIGHUP/config 监控）不会更新，需重启生效。
- **修复（已完成）**：✅ `AutorepeatConfig` 全局（AtomicU64 delay/interval），EventLoop poll 时读最新值；`ActiveEventLoopExtKms::set_autorepeat` / `WindowExtKms::set_autorepeat` 运行时更新；alacritty config reload 时经 `window.set_autorepeat` 应用。

## 3. [中] `config::load` 提前至 `logging::initialize` 之前

- **位置**：`alacritty/src/main.rs`
- **问题**：为在事件循环构建前取得 autorepeat 参数，config 加载被移到 logger 初始化之前，其间 `log!` 消息（含 config 加载错误/路径日志）不落盘。
- **处理（已完成确认）**：✅ `log_config_path` 移到 `logging::initialize` 之后（路径日志保留）；config 加载错误（`load_from` 的 `error!`）在 logger 前丢失是 `config::load` 用 `.ok()` 吞错的 alacritty 原有行为，非回归。功能正确，权衡确认。

## 4. [低] `UdevInterface.open_devices` 冗余 Mutex

- **位置**：`alacritty_kms/src/input/libinput.rs`
- **问题**：`open_restricted`/`close_restricted` 已是 `&mut self`，内部 `Mutex<HashMap>` 冗余（无害）。
- **修复（已完成）**：✅ 改为直接 `HashMap` 字段。

## 5. [低] unsafe Send+Sync 断言累积

- **位置**：`alacritty_kms/src/seat/mod.rs`（`SeatSession`）、`alacritty_kms/src/input/seat.rs`（`Seat`）、`alacritty_kms/src/kms/device.rs`（`DrmDevice`）
- **问题**：均含文档化理由（单线程 + Arc<Mutex> 串行 / OwnedFd + 内核串行化 ioctl），可接受，但属 unsafe 断言叠加，后续若引入多线程需复审。
- **处理（已完成记录）**：✅ 不设节点，代码注释已文档化理由，issue 记录跟踪。

## 6. [低] M6 端到端集成测试未做（PLAN 延后项）

- **位置**：PLAN M6 TODO "vkms + llvmpipe 下启动 alacritty + PTY 注入 + GBM buffer 像素验证"
- **问题**：真实 GPU 全链路已验证（Radeon），但自动化 e2e（vkms+llvmpipe）像素验证未实现。
- **处理（脚本就绪）**：✅ `scripts/kms_e2e_test.sh`（可选，探测 vkms 模块，有则跑：LIBGL_ALWAYS_SOFTWARE=1 + llvmpipe 启动 alacritty DRM + kms_egl_demo PPM 像素验证；无则跳过）。需 vkms 内核模块环境才能运行。

## 7. [低] VT 切走时无 `Focused(false)` 事件（KMS Focused 事件处理不完整）

- **位置**：`winit_drm/src/platform_impl/linux/linux_kms/event_loop.rs`（`focused_sent` 一次性派发）+ `SessionState::suspend/resume`
- **问题**：M4 后端创建起从未派发 `Focused`；`a7a59b4f` 补了启动时一次性 `Focused(true)`（修复空心光标），但 **VT 切走（suspend）时未派发 `Focused(false)`，切回（resume）也未再派发 `Focused(true)`**。X11/Wayland 在失焦/重获焦点时都会派发，alacritty 据此切换 `terminal.is_focused`。
- **影响**：切到其他 VT 时 alacritty 仍认为聚焦（光标继续闪烁绘制）；切回时若 `focused_sent` 已 true 则不再重复派发 `Focused(true)`（无碍，因从未失焦标记）。属视觉/状态一致性增强，非功能故障。
- **建议修复方向**：`SessionState::suspend` 时经事件循环派发 `Focused(false)`，`resume` 时派发 `Focused(true)`（复用 `redraw_requested` 之类的跨线程信号，或直接在主循环 reconcile 处派发）。
- **修复节点**：后续迭代（低优先级增强项）。

---

## 说明

- 已解决项（不归档）：issue_0803_m5 全部；M6 libseat rootless、VT 切换双路径、suspend/resume、damage 同步、is_master AtomicBool；M6 review #1-#5。
- 验证现状：alacritty_kms 37 + winit kms 32 测试全绿；三后端 clippy 零 error；默认构建零 warning；`--features drm --release` 制品产出成功；实机 Radeon GPU VT 切换/画面恢复/键盘可用/EBUSY 修复全部通过。
