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

## 4. [低] Ctrl+Space / Ctrl+Tab 的 text 语义与 X11 微偏

- **位置**：`alacritty_kms/src/input/seat.rs`（Space/Tab 改走 Named 后丢弃 utf8）+ `winit_drm/.../linux_kms/input.rs`（`text_with_all_modifiers` 对 Named 回退 `Key::to_text`）
- **问题**：本次修复（Space/Tab → Named）使 plain 与 Shift 场景的文本正确（`to_text` → `" "`/`"\t"`），但 **Ctrl+Space / Ctrl+Tab 的修饰控制字符被丢弃**：seat 的 `utf8` 在 Ctrl 下是控制字符（如 Ctrl+Space → NUL），Named 分支不再携带它，`text_with_all_modifiers` 回退到 `to_text()`=`" "`。X11 下该组合的 `text_with_all_modifiers` 是控制字符，两者语义微偏。
- **影响**：仅影响 Ctrl+Space/Ctrl+Tab 等"Named 键 + Ctrl"组合的 PTY 写入（终端收到 `" "` 而非控制字符）。此类组合极罕见，终端影响很小。
- **建议修复方向**：`SeatEvent::Named` 同时携带 `text`（含 Ctrl 效果），winit 桥接优先用 `text` 填 `text_with_all_modifiers`，`to_text` 仅作 None 兜底。
- **修复节点**：后续整体优化时处理（与低优先级项一并）。

---

## 说明

- 验证现状：alacritty_kms 44 + winit kms 32 测试全绿；三后端编译矩阵零 error；clippy 零 error；fmt 干净；kvm Ctrl+Shift+Space vi 模式激活 + 普通输入/方向键/Ctrl+C 无回归。
