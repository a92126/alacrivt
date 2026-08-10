# issue_0803_kms_xkb_alignment — KMS 键盘 X11 语义对齐（Ctrl+Shift 组合键）

> 来源：drm_0803 分支，vi 模式绑定回归发现
> 范围：alacritty_kms xkb/seat 翻译 + winit KMS 事件派发的 modifiers 时序
> 状态：✅ 已修复（`e6d90d24`）

---

## 1. [高] Ctrl+Shift+Space 无法激活 vi 模式

- **位置**：`alacritty_kms/src/input/seat.rs` `keysym_to_named` 分流；`winit_drm/.../linux_kms/event_loop.rs` modifiers 派发
- **问题**：两个独立根因叠加导致修饰组合键 binding 全部失效：
  1. **Space/Tab 被归为 Character**：seat.rs 的 `keysym_is_character` 让 Space(0x20)/Tab(0xff09) 走 `Character` 分支，`logical_key=Character(" ")`；X11/Wayland 的 `logical_key` 是 `Named(Space)`（keysym→`NamedKey::Space`）。binding `Space + SHIFT|CONTROL → ToggleViMode`（bindings.rs:462）匹配不上。
  2. **ModifiersChanged 从未在按键前派发**：KMS 只在整批 seat 事件处理后发一次 modifiers，且修饰键 release 会把 mods 归零；alacritty 的 `ctx.modifiers()` 始终为空，修饰组合 binding 全部失效（X11 在每次按键前经 `update_mods_from_core_event` 派发）。
- **修复（已完成）**：✅
  - seat.rs：删除 `keysym_is_character` 特殊分支，Space/Tab 走 `keysym_to_named` → `Named(Space)`/`Named(Tab)`，text 由下游 `Key::to_text` 重构（" "/"\t"）
  - event_loop.rs：`ModifiersChanged` 改为每个 `KeyboardInput` 前交错派发（镜像 X11 `update_mods_from_core_event`），修饰键 pressed 状态先于主键到达
- **验证**：kvm 注入 Ctrl+Shift+Space → vi 模式激活（`y`/`i` 被 vi 吃掉，退出后字符正常到达）；日志确认 ModifiersChanged(SHIFT|CONTROL) 在 Space KeyboardInput 前派发。

## 2. [中] keysym_to_named 覆盖不足 + 错误值

- **位置**：`alacritty_kms/src/xkb/keysym.rs`
- **问题**：KMS 的 `keysym_to_named` 只覆盖 83 个 keysym，`common/xkb` 的 `keysym_to_key` 覆盖 197 个（生效映射）。且 `KEY_XF86_AudioRewind`/`AudioForward` 值错误（0x1008ff18/19 → 应为 0x1008ff3e/97），导致媒体键映射错误。
- **修复（已完成）**：✅ 补齐至 197 条与 `common/xkb` 对齐（3270/ISO/SUN/XF86/IME/键区键）；NamedKey 枚举补 18 个缺失变体（LaunchApplication*、MediaAudioTrack、VideoModeNext 等）；修正 Rewind/Forward 值；`map_named_key` 补 `MediaTrackPrevious/Next`、修正 `MediaRewind/MediaFastForward` 错误映射。

## 3. [低] 测试守护

- **修复（已完成）**：✅ `keysym.rs` 新增 `matches_x11_keysym_to_key` 表驱动测试（197 条向量，从 `common/xkb` 生效映射派生），守护两侧 keysym→key 映射一致；`state.rs` 新增 modifier 矩阵测试（named/ascii × Shift/Ctrl/Alt）与 `ctrl_shift_space_keeps_space_logical`；`input_test.rs` Space/Tab 断言更新为 Named。

## 4. [中] Ctrl+Space / Ctrl+Tab 的 text 语义与 X11 微偏

- **位置**：`winit_drm/.../linux_kms/input.rs`（`KmsKeyboard::translate` Named 分支）
- **问题**：Space/Tab 改走 Named 后 `text` 固定为 `None`，`text_with_all_modifiers` 回退 `Key::to_text` → `" "`/`"\t"`；而 X11/Wayland 用 `xkb_state_key_get_utf8` 对 Ctrl+Space 得 **NUL(0x00)**。alacritty 主路径用 `text_with_all_modifiers`（keyboard.rs:39）写 PTY，KMS 因此写空格而非 NUL。
- **实证影响**（kvm + tmux 3.7b）：`tmux bind-key -T root C-Space run-shell "echo hello"` 在 alacritty_drm 内**不触发**（终端收到空格 0x20 而非 NUL）。对照 cage（Wayland compositor）：只拦截自身组合键（Alt + VT 切换），其余透传，终端用含修饰 utf8 翻译 → Ctrl+Space = NUL。
- **修复（已完成）**：✅ `KmsKeyboard::translate` Named 分支用 `self.state.key_utf8(keycode)` 填 text（含 Ctrl 修饰），替代固定 `None`。`text_with_all_modifiers` 随之正确。
- **影响矩阵**（与 X11 字节级一致）：Space→`" "`、Enter→`"\r"`、Tab→`"\t"`、Backspace→`"\x08"`、方向键→None、**Ctrl+Space→NUL**、Ctrl+Tab→控制字符。
- **验证**：kvm 实测 tmux `C-Space` 绑定触发（`ctrl-space-hit` 写入文件）；`Ctrl+Shift+Space` 仍被 alacritty 消费（ToggleViMode），tmux 不触发（预期）；普通 Space/Enter/Tab 文本正确。
- **测试**：新增 `named_text_matches_x11_utf8`（Ctrl+Space→NUL）+ `plain_space_text_is_space`；更新 `window_event_from_named`（Enter text 现为 `"\r"`）。
- **修复节点**：✅ 已修复（`9e2082e1`）。

---

## 说明

- 验证现状：alacritty_kms 44 + winit kms 34 测试全绿；三后端编译矩阵零 error；clippy 零 error；fmt 干净；kvm Ctrl+Shift+Space vi 模式激活 + 普通输入/方向键/Ctrl+C 无回归；kvm+tmux C-Space 绑定触发。
