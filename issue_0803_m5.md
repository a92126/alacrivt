# issue_0803_m5 — M5 alacritty 适配 + DRM 呈现链路遗留问题清单

> 来源：drm_0803_m5 分支 code review（M5 完成态，10 commits，实机已验证 vim/nano）
> 范围：M5 统一归档 — 遗留问题 + M6 新增需求
> 状态：🕐 待处理 → ✅ M6 已全部处理

---

## 1. [中高] alacritty_kms input_test 2 个失败（断言未随 `Named{keycode}` 结构更新）

- **位置**：`alacritty_kms/tests/input_test.rs:149, 163`
- **问题**：M5 中 `SeatEvent::Named` 从 `Named(NamedKey)` 改为 `Named { keycode, named }` 后，keypad 两个测试断言仍用旧 keycode：
  - `keypad_enter_maps_to_named_enter`（`:149`）期望 `keycode: 28`，实际应为 96（KEY_KPENTER）
  - `keypad_navigation_maps_to_arrows`（`:163`）期望 `keycode: 102/105`，实际应为 evdev 键码 71/75/77
- **影响**：`cargo test -p alacritty_kms` 集成测试套件红色（22 通过 / 2 失败）；行为本身正确，纯断言过时。PLAN 声称"alacritty_kms 35"只计 lib 测试，掩盖了失败。
- **修复节点**：**M6 开始前**（保持测试套件绿）

## 2. [中高] PresentContext 呈现路径复发两个 P0（issue_0803_m2 遗留）

- **位置**：`alacritty_kms/src/kms/present.rs:88-132`
- **问题 1 — GBM buffer 提前释放**：`lock_front_buffer_raw()` 返回的 `gbm::BufferObject` 在 `present()` 末尾即 drop → `gbm_surface_release_buffer` 立即调用，缓冲池可能把同一 buffer 分配给下一帧，而 DRM 仍在其上扫描输出 → **撕裂**。
- **问题 2 — DRM framebuffer 逐帧泄漏**：`state.current_fb = Some(fb)` 替换旧 fb，旧 `DrmFramebuffer::drop` 仅警告不销毁 → 每帧泄漏一个 framebuffer（及其引用的 gem 内存），长时间运行耗尽 DRM 对象资源。
- **建议修复方向**：`PresentState` 同时持有 `(DrmFramebuffer, gbm::BufferObject)`，在新 flip 提交（或 flip 完成事件）后释放/销毁旧组合。
- **修复节点**：**M6 验收**（长时运行可靠性，M6 端到端的前提）

## 3. [中] `restore_crtc` 用空 connector 列表恢复

- **位置**：`alacritty_kms/src/kms/device.rs` `restore_crtc`（`set_crtc(crtc, fb, pos, &[], mode)`）
- **问题**：`SavedCrtcState` 未保存原始 connectors，恢复时传 `&[]`。部分驱动上等效 detach 或报错，退出时无法正确挂回原显示。
- **建议修复方向**：`save_crtc` 一并保存 connectors，恢复时回传。
- **修复节点**：**M6 验收**

## 4. [低] alacritty 默认构建 1 个 warning

- **位置**：`alacritty/src/display/window.rs:420` `Window::present`
- **问题**：方法未 cfg 门控，非 drm 构建下是死代码 → `#[warn(dead_code)]`，破坏"零警告"门禁。
- **建议修复方向**：方法本身加 `#[cfg(feature = "drm")]`。
- **修复节点**：M6 顺带

## 5. [低] alacritty 层无 x11/wayland 与 drm 互斥提示

- **位置**：`alacritty/src/main.rs` compile_error
- **问题**：`--features x11,drm` 在 winit 层才触发 compile_error，alacritty 自身无提示，报错信息难懂。
- **建议修复方向**：main.rs 增加 x11+drm / wayland+drm 的互斥 compile_error。
- **修复节点**：M6 顺带

## 6. [低] alacritty_kvm 在kvm中用非root打开，可以渲染，不能输入

- **问题**：使用用户anod登录/bin/login后运行/tmp/alacritty_kvm，输入无反应
- **修复（M6 已完成，提交 d9c24178 + ec8a5902 + 64617062）**：✅ 三层根因：
  1. `/dev/input/event*` 属 `root:input` 组，anod 不在 input 组 → libinput `open_restricted` 打不开设备 → 键盘未枚举 → 无输入。修复：`usermod -aG input anod`（环境层）；`libinput.rs` 加诊断日志（打开失败提示检查 input 组）
  2. `Named(Enter)` 的 `text_with_all_modifiers` 为 None → alacritty `key_input` 得空串不写 PTY。修复：KMS 对 Named 键 fallback 到 `Key::to_text()`（Enter→`\r`）
  3. **libseat 打开 input 设备（rootless，摆脱 input 组）**（提交 ec8a5902）：`SeatSession::open_device` 返回 `(fd, device_id)`，`UdevInterface` 持 `Arc<SeatSession>`，`open_restricted` 优先 libseat_open_device（evdev 授权 fd），维护 fd→device_id 映射
  4. **libseat dispatch 崩溃修复**（提交 64617062）：`libseat_open_seat` 保存 listener 指针并在 dispatch 时回调，原传栈变量 listener 悬垂 → dispatch `call *(%rax)` SIGSEGV。修复：listener 用 `Box::into_raw` 泄漏随 SeatSession 生命周期
- **VT 切换双路径**：libseat enable/disable 回调（dispatch 驱动）+ libseat 不可用时 SIGUSR1/2 信号
- **实机验证**：anod 非 root 登录下字符/空格/回车/Tab 全部正常（Ctrl+D 可用）；kvm 回归：libseat dispatch 正常、libinput 经 libseat 打开 6 设备、输入正常

---

## 7. [新增需求 M6] autorepeat 的 delay/interval 配置化

- **背景**：KMS 后端 autorepeat 由 `winit_drm/src/platform_impl/linux/linux_kms/event_loop.rs:74-76` 硬编码：
  - `KEY_REPEAT_DELAY_MS = 500`（首次重复延迟）
  - `KEY_REPEAT_INTERVAL_MS = 33`（重复间隔，≈30Hz）
  - 无外部来源，为沿用 X11 `xset` 默认值（500ms/30Hz）的惯例值；kbdrate 仅作用于裸 VT 内核路径，对 libinput/KMS 无效，故无系统配置可用。
- **需求**：在 `alacritty.toml` 中新增可配置项，覆盖 KMS 后端的 autorepeat 参数（如 `keyboard.repeat_delay` / `keyboard.repeat_interval`，或 KMS 专用配置节），用户可调（如 250ms / 50ms）。
- **技术要点**：
  - alacritty config → winit KMS 后端需要一条传参通道（如 `PlatformSpecificEventLoopAttributes` 或 winit 扩展 API / 环境变量兜底）。
  - 常量改为 `KmsKeyboard`/EventLoop 初始化参数，默认值保持 500/33 不变以保证既有手感。
  - 非 drm 后端忽略该配置项（或仅作提示）。
  - 需补 config 解析测试 + 实机验证（不同 delay/interval 生效）。
- **修复节点**：**M6**

---

## 说明

- 已解决项（不归档）：issue_0803_m4 全部（clippy 清零 / pump_events / owned_display_handle / raw_handle / ModifiersChanged / RedrawRequested / 死参数）；Space/Tab 输入；autorepeat 主体；NewEvents(Init)；共享 scancode；save/restore CRTC。
- 编译矩阵现状：drm-only ✅ / 默认 x11+wayland ✅（1 warning，见 #4）/ clippy 三后端零 error。
- M5 实机证据：kvm 上 alacritty DRM 完整运行、EGL 1.5 virgl、PTY 27x98、首帧 set_crtc + 持续 page flip、vim/nano 实测。
