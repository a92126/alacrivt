# issue_0803_logical_key — KMS logical_key 语义修复（Ctrl 组合键）

> 来源：drm_0803 分支，撕裂修复后实机回归发现
> 范围：alacritty_kms xkb/seat 翻译 + winit KMS 桥接的 `logical_key` 构造
> 状态：✅ 已修复（`d468765a`）

---

## 1. [中] Ctrl 组合键 logical_key 错误使用控制字符

- **位置**：`winit_drm/src/platform_impl/linux/linux_kms/input.rs` `translate`（Character/Release 分支）；`alacritty_kms/src/input/seat.rs`
- **问题**：KMS 后端把 seat 翻译出的 `text` 直接当作 `logical_key`。Ctrl+P 时 seat 的 `key_utf8` 产生控制字符 `\x10`（DLE），于是 `logical_key = Character("\x10")`。X11/Wayland 的 `logical_key` 是基础字符 `Character("p")`，控制字符只存在于 `text` / `text_with_all_modifiers`。
  - 影响：TUI 应用（opencode-ai）启用 kitty 键盘协议后，alacritty 按 `logical_key` 编码键码：`Character("p")` → `\x1b[112;5u`（opencode 识别 Ctrl+P），`Character("\x10")` → `\x1b[16;5u`（键码 16 = DLE，无法识别）→ Ctrl+P 弹窗不激活。
  - 旁证：tmux 内正常——TERM 非 alacritty，opencode 不协商 kitty 协议，回退用普通控制字符 `\x10` 发送，能被识别。
- **修复（已完成）**：✅
  - `XkbState::key_logical_utf8()`（`alacritty_kms/src/xkb/state.rs`）：用 `keymap.key_get_syms_by_level(key, layout, level)` 查询只受 Shift/CapsLock 影响的 keysym（`key_get_level` 不计算 Ctrl/Alt），转基础字符。
  - `SeatEvent::Character` / `SeatEvent::Release` 新增 `logical` 字段携带基础字符；`text` 保留含全部修饰的输出（Ctrl+P → `\x10`）。
  - winit KMS 用 `logical` 构造 `logical_key`，`text_with_all_modifiers` 仍取 `text`（含 Ctrl 效果），`key_without_modifiers` 为基础字符。
- **验证**：kvm 注入按键——Ctrl+P → `logical_key: Character("p")` + `text: "\x10"`（Pressed/Released 一致）；Ctrl+C → `logical_key: Character("c")` + `text: "\x03"`（无回归）；方向键/修饰键正常。实机确认 opencode-ai Ctrl+P 弹窗激活。

---

## 说明

- 新增测试：`alacritty_kms` `logical_key_ignores_ctrl` / `logical_key_keeps_shift_uppercase`；winit KMS `character_with_control_keycode` 断言更新为基础字符。
- 验证现状：alacritty_kms 全绿（39 单测 + 集成测试）+ winit kms 32 测试通过；三后端 clippy 零 error；fmt 干净。
