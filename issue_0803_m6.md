# issue_0803_m6 — M6 系统集成与端到端遗留问题清单

> 来源：drm_0803_m6 分支 code review（M6 完成态，19 commits，实机 Radeon GPU 验证通过）
> 范围：M6 统一归档 — 遗留问题 + 已知限制
> 状态：🕐 待处理

---

## 1. [中高] SIGUSR1/SIGUSR2 信号处理器非 async-signal-safe

- **位置**：`winit_drm/src/platform_impl/linux/linux_kms/event_loop.rs` `vt_signal_handler`
- **问题**：信号处理器在信号上下文中执行 `global_session_state().lock()`（Mutex）、`Arc` clone，并调用 `SessionState::resume()/suspend()`（内部再锁 `present`/`device` 等 Mutex + DRM ioctl）。`Mutex::lock` 与 DRM ioctl 均非 async-signal-safe；信号恰在锁持有期间到达会死锁，Arc 引用计数在信号上下文亦不安全。
- **影响场景**：libseat 路径（主线程 `dispatch`）无此问题；**无 seat manager 的纯 console 场景**（SIGUSR 为 VT 切换主路径）风险真实存在。
- **建议修复方向**：信号处理器内仅 `write()` 到 self-pipe/eventfd（async-signal-safe），主循环读取后执行真正的 suspend/resume 逻辑。
- **修复节点**：后续改进（M6 后）

## 2. [中] autorepeat 配置仅启动时读取，config reload 不生效

- **位置**：`alacritty/src/main.rs` `EventLoopBuilderExtKms::with_autorepeat`；`winit_drm/src/platform/kms.rs`
- **问题**：`repeat_delay`/`repeat_interval` 在 EventLoop 构建时一次性传入，运行中 reload `alacritty.toml`（SIGHUP/config 监控）不会更新，需重启生效。
- **建议修复方向**：记录为已知限制；如需热更新，需在 winit 侧提供运行时 setter 或由事件循环定期读取。
- **修复节点**：后续改进（M6 后）

## 3. [中] `config::load` 提前至 `logging::initialize` 之前

- **位置**：`alacritty/src/main.rs`
- **问题**：为在事件循环构建前取得 autorepeat 参数，config 加载被移到 logger 初始化之前，其间 `log!` 消息（含 config 加载错误/路径日志）不落盘。
- **说明**：必要权衡（logger 初始化依赖 event_loop proxy，需先建事件循环），功能正确；需确认 config 加载错误在无 logger 时仍能反馈用户。
- **修复节点**：后续改进

## 4. [低] `UdevInterface.open_devices` 冗余 Mutex

- **位置**：`alacritty_kms/src/input/libinput.rs`
- **问题**：`open_restricted`/`close_restricted` 已是 `&mut self`，内部 `Mutex<HashMap>` 冗余（无害）。
- **修复节点**：顺带

## 5. [低] unsafe Send+Sync 断言累积

- **位置**：`alacritty_kms/src/seat/mod.rs`（`SeatSession`）、`alacritty_kms/src/input/seat.rs`（`Seat`）、`alacritty_kms/src/kms/device.rs`（`DrmDevice`）
- **问题**：均含文档化理由（单线程 + Arc<Mutex> 串行 / OwnedFd + 内核串行化 ioctl），可接受，但属 unsafe 断言叠加，后续若引入多线程需复审。
- **修复节点**：不设节点，记录跟踪

## 6. [低] M6 端到端集成测试未做（PLAN 延后项）

- **位置**：PLAN M6 TODO "vkms + llvmpipe 下启动 alacritty + PTY 注入 + GBM buffer 像素验证"
- **问题**：真实 GPU 全链路已验证（Radeon），但自动化 e2e（vkms+llvmpipe）像素验证未实现，标记"可延后"。
- **修复节点**：后续迭代补充

---

## 说明

- 已解决项（不归档）：issue_0803_m5 全部（#1 keypad 断言 / #2 PresentContext 双 P0 / #3 restore_crtc / #4 默认构建 warning / #5 互斥 / #6 autorepeat 配置化）；M6 libseat rootless、VT 切换双路径、suspend/resume、damage 同步、is_master AtomicBool。
- 验证现状：alacritty_kms 96 + winit kms 32 测试全绿；三后端 clippy 零 error；默认构建零 warning；`--features drm --release` 制品产出成功；实机 Radeon GPU VT 切换/画面恢复/键盘可用/EBUSY 修复全部通过。
