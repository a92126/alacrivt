# issue_0803_m2 — M2 实机验证代码修复清单

> 来源：drm_0803_m2 分支 code review（M2 实机验证提交 b55351d0 / 3e44c7ad）
> 范围：本次评审中、中高严重度问题
> 验收节点：M4（winit KMS 后端集成）验收时须完成修复
> 状态：🕐 待修复

---

## 1. [中高] CRTC 恢复逻辑为 no-op，且销毁仍在绑定的 framebuffer

- **位置**：`alacritty_kms/examples/kms_egl_demo.rs:234, 243, 256`
- **问题**：`get_crtc()` 在 `set_crtc()` 之后才调用，读到的 `saved.framebuffer()` 是本例自身设置的 fb 而非原始控制台状态，恢复动作实际无效；随后 `destroy_framebuffer(fb_handle)` 销毁了 CRTC 仍在引用的 framebuffer，退出后显示可能黑屏/花屏。
- **影响**：示例清理逻辑错误；此语义正是 M6 VT 切换的核心逻辑（保存/恢复 CRTC 状态），会随示例被复用而放大。
- **建议修复方向**：在首次 `set_crtc` 之前捕获 CRTC 原始状态；恢复时仅在确实持有原始 fb 的情况下回写；确认 fb 不再被引用后再销毁。

## 2. [中] 格式回退与 `add_framebuffer` 硬编码 depth/bpp 不一致

- **位置**：`alacritty_kms/examples/kms_egl_demo.rs:128, 233`
- **问题**：`add_framebuffer(&bo, 24, 32)` 固定 depth=24/bpp=32；若回退选中 `Rgb565`（应 16/16）或 `Argb8888`（alpha 语义）参数错位，显示失败或颜色异常。
- **影响**：回退逻辑声称支持多种格式，实际仅 Xrgb8888 可用；掩盖真实格式协商问题。
- **建议修复方向**：按 `chosen_format` 映射 depth/bpp，或将 depth/bpp 交由 `GbmSurface` 携带。

## 3. [中] `libc::dup` 未检查返回值，可能构造非法 fd

- **位置**：`alacritty_kms/examples/kms_egl_demo.rs:123`
- **问题**：`dup()` 失败返回 -1，`OwnedFd::from_raw_fd(-1)` 构造非法 fd，后续全部 ioctl 以 EBADF 失败，属未定义行为边界隐患。
- **影响**：极端情况下（fd 耗尽）表现为难以诊断的失败。
- **建议修复方向**：校验 `dup` 结果 `>= 0`，否则返回错误。

---

## 关联历史问题（首轮 review，M4 验收一并核对）

- [P0] `GbmSurface::lock_front_buffer`（trait 方法）立即释放 BufferObject 锁 → 双缓冲撕裂（`gbm/surface.rs:102`）
- [P0] `receive_events` 阻塞读（fd 未设 O_NONBLOCK）→ M4 epoll 事件循环挂起（`kms/device.rs:256`）
- [P0] `DrmFramebuffer` Drop 不销毁 handle → DRM framebuffer 资源泄漏（`kms/framebuffer.rs:82`）
- [P0] trait `acquire_master()` 未同步 `is_master` 标志 → M6 VT 切换失效（`kms/device.rs:157`）
