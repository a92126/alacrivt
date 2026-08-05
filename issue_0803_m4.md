# issue_0803_m4 — M4 winit KMS 后端遗留问题清单

> 来源：drm_0803_m4 分支 code review（M4 完成态提交 200fd690，实机测试已通过）
> 范围：M4 统一归档 — 遗留问题 + 架构决策
> 状态：🕐 待修复 → ✅ M5 已全部处理（#2 渲染延后项，PLAN 已记录）

---

## 1. [中] clippy(kms) 45 errors — 双 xkb 并存未门控

- **位置**：`winit_drm/src/platform_impl/linux/common/xkb/`（~1700 行）+ `winit_drm/src/platform_impl/linux/mod.rs`（x11/wayland-only 项）
- **问题**：`winit_drm/src/lib.rs:182` 有 `#![cfg_attr(clippy, deny(warnings))]`。kms-only 构建下 winit 自带 `common/xkb`（供 x11/wayland 用）被无条件编译但完全未使用，连同 `linux/mod.rs` 中 `ApplicationName::new`/`native_identifier`/`is_wayland`/`min_timeout`/`Misc` 变体等，共触发 45 个 dead_code/unused_import lint，导致 clippy 硬失败。linux_kms 自身代码零 clippy 错误。
- **决策（已定）**：使用 **`cfg(any(x11_platform, wayland_platform))` 门控**隔离 winit 自带 `common/xkb` 及 `linux/mod.rs` 中仅 x11/wayland 使用的项，消灭 kms 下的 dead_code。备选方案（kms 复用 winit 自身 xkb）已否决，kms 继续使用 alacritty_kms 的 xkb。
- **修复（M5 已完成）**：✅ 提交 93dedb78
  - 提取 `common/scancode.rs` 共享模块（scancode<->PhysicalKey，KMS 复用，不依赖 xkbcommon）
  - `common/xkb` 门控 `cfg(any(x11_platform, wayland_platform))`
  - `linux/mod.rs` is_wayland/native_identifier/min_timeout 门控；Misc/present/NonNull 加 allow；reset_dead_keys 适配 kms
  - 结果：kms/x11/wayland 三后端 clippy 全零 error

## 2. [中] `RedrawRequested` 无翻转来源（已列延后项）

- **位置**：`winit_drm/src/platform_impl/linux/linux_kms/event_loop.rs` `drm_events_pending`
- **问题**：`drm_events_pending` 依赖已提交的 page flip，但当前链路无任何地方提交 flip（无 `swap_buffers→lock_front_buffer→page_flip`/set_crtc），因此 `RedrawRequested` 实际永不触发，`kms_m4_test` 对应分支为死路径。
- **修复（M5 部分完成）**：✅ 提交 ca4c6f11 接入渲染→翻转链路（PresentContext + KmsWindowExt::present，alacritty swap_buffers 后触发 page flip）。实机验证待 M5 收尾。

## 3. [中] `pump_events(None)` 语义不符

- **位置**：`winit_drm/src/platform_impl/linux/linux_kms/event_loop.rs:184-209`
- **问题**：timeout=None 时仅轮一次即返回 `PumpStatus::Continue`；winit 语义为"阻塞等待至少一个事件"。M5 以 `run_on_demand` 为主不致命，但作为公共 API 语义应修正。
- **修复（M5 已完成）**：✅ `poll_once` 返回 bool，`pump_events(None)` 阻塞直到收到至少一个事件

## 4. [中] `AsFd` 返回 -1 占位 / `owned_display_handle` 返回 dangling

- **位置**：`winit_drm/src/platform_impl/linux/linux_kms/event_loop.rs:387`、`:501`
- **问题**：`AsFd` 无 fd 时 `BorrowedFd::borrow_raw(-1)` 占位，若喂给 poll/epoll 会失败；`owned_display_handle` 无 shared state 时返回 `NonNull::dangling()`，下游创建 display 即 UB。
- **修复（M5 已完成）**：✅ AsFd 改返回 DRM fd（page flip 可读性，更有用）；`owned_display_handle` 无 shared state 时明确 panic（而非 dangling UB）

## 5. [中] `ModifiersChanged` 事件缺失

- **位置**：`winit_drm/src/platform_impl/linux/linux_kms/input.rs` `seat_event_to_window_event` / `KmsKeyboard`
- **问题**：输入桥接未产生 `ModifiersChanged` 事件，M5 alacritty 快捷键路由（Ctrl+C/Ctrl+Q 等）依赖它；`character_with_control_keycode` 测试已将 `Key::Character("\u{3}")` 固化为预期，需标注 TODO 待 M5 完善 logical_key + modifiers 重建。
- **修复（M5 已完成）**：✅ 提交 727efaf4
  - KmsKeyboard 维护 ModifiersState（Ctrl/Shift/Alt/Super），seat Named/Release 变体直接推断修饰键
  - poll_once 检测变化发 `ModifiersChanged`
  - `text_with_all_modifiers` = seat text（含 Ctrl 效果）；`key_without_modifiers` 暂用 logical_key 兜底（Linux 主路径不依赖）

## 6. [低] `raw_window_handle` `.expect()` null panic

- **位置**：`winit_drm/src/platform_impl/linux/linux_kms/raw_handle.rs:45`
- **问题**：null 指针时 panic 而非返回 rwh 的 `HandleError`。
- **修复（M5 已完成）**：✅ 返回 `Result<_, HandleError>`，null 时 `HandleError::Unavailable`

## 7. [低] `translate_seat_events` 死参数

- **位置**：`winit_drm/src/platform_impl/linux/linux_kms/event_loop.rs:288`
- **问题**：`window_id` 参数传了但被 `_ = window_id` 丢弃。
- **修复（M5 已完成）**：✅ 实为传递用（传给 seat_event_to_window_event），删除冗余 `let _`

## 8. [低] PLAN 中 kms 构建命令不准确

- **位置**：`PLAN.md` M4 章节
- **问题**：声称"`cargo check -p winit --features kms` 编译通过"，实际 `--features kms` 叠加默认 x11+wayland 会触发 compile_error；正确命令为 `--no-default-features --features kms`。
- **修复（M5 已完成）**：✅ PLAN.md 命令修正

---

## 架构维护项（记录，不设节点）

- **双 xkb 并存**：决策为 cfg 门控（见 #1），kms 保留 alacritty_kms 的 xkb。
- **`[patch.crates-io] winit` 无条件生效**：所有 x11/wayland 构建也走 fork，fork 需与上游 0.30.13 持续同步，属长期维护点。
- **winit_drm 整库入库**：64k 行含 examples/tests/docs，仓库膨胀（fork 常规做法，成本明确）。

## 说明

- 已解决项（不归档）：issue_0803_m2 全部（含 O_NONBLOCK P0）、issue_0803_m3 全部、Release 逻辑键重建 bug（200fd690）。
- M4 实机测试证据：`kvm:/tmp/kms_m4_run.log`（EventLoop/Window/RawHandle Gbm/字符键 a,b + Enter 成对 PASS）。
