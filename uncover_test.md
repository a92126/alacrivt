# uncover_test — M3 输入子系统测试覆盖缺口清单

> 来源：drm_0803_m3 分支 code review（M3 提交 ef6a7b88）
> 用途：供作者据此补充测试用例
> 状态：🕐 待补测试

---

## 1. [高] 未映射键/小键盘键的翻译无测试（Space 伪造 bug 盲区）

- **现状**：`input/seat.rs:80-81` 中未映射按键按下会被伪造为 `Named(Space)`（F25+、小键盘 Enter、媒体键等）。当前测试仅覆盖映射范围内的按键，未覆盖该 fallback 分支。
- **需补用例**：
  - 按下 F25（keysym 0xffd6）→ 断言当前行为与预期（应修复为 Unknown/忽略而非 Space）
  - 按下小键盘 Enter（XK_KP_Enter 0xff8d）→ 同上
  - 按下媒体键（如 XF86AudioMute 0x1008ff12）→ 同上
  - 按下未映射键后 `key_utf8` 为空且 `keysym_to_named` 为 None 的组合场景

## 2. [高] `LibinputContext::new`（udev_assign_seat 路径）无测试

- **现状**：`input/libinput.rs:66-77` 的 `udev_assign_seat` 调用依赖真实 udev/seat，无测试；PLAN M3 中"seat 分配测试（mock udev）"未实现。
- **需补用例**：
  - 将 `LibinputInterface`/seat 分配抽象为可 mock 的边界（trait），mock 验证：
    - `udev_assign_seat("seat0")` 调用路径与参数
    - 分配失败时返回 `Error::LibinputInitFailed`
    - `suspend`/`resume` 状态切换
  - 若无法 mock，则至少添加编译级验证并在 M4 真机环境验证

## 3. [中] NamedKey 映射完备性无测试

- **现状**：`xkb/keysym.rs` 仅有 7 个映射单测（导航/编辑/修饰/F 键个别/字符/AltGr）。PLAN M3 要求"遍历所有 Keysym 映射确保无遗漏"，未实现。
- **需补用例**：
  - F1–F40 全区间（当前 `function_key` 仅到 F24，F25–F27 区间不一致需暴露）
  - 小键盘全部 Keysym（KP_0..9、KP_Enter、KP_Add 等）
  - XF86 媒体键（AudioVolumeUp/Down/Mute、MediaPlay 等，对应 NamedKey 已定义）
  - 与 winit `NamedKey` 变体逐一对齐的完备性检查（或枚举驱动测试）

## 4. [中] 修饰键组合（Ctrl+字符）断言过宽

- **现状**：`xkb/state.rs:179` 的 `ctrl_plus_c_detects_modifier` 允许 `""` 或 `"\u{3}"` 两种结果，未锁定行为。
- **需补用例**：
  - 锁定 Ctrl+C 的确定性输出（`key_utf8` 与 keysym 的具体值）
  - Ctrl+其他字符（Ctrl+D/Ctrl+V）的输出
  - 修饰键组合后的 `key_keysym` 返回值（Ctrl+C 时应仍为 `c`）

## 5. [低] 死键/组合键（dead key / compose）无测试

- **现状**：`XkbState::key_utf8`/`key_keysym` 对死键、组合序列、`us(intl)` 等布局的行为未覆盖。
- **需补用例**：
  - 加载带死键的变体布局（如 `us(intl)`），验证死键按下 → 组合 → 输出的状态机
  - 验证 `key_utf8` 对死键返回空、组合后返回正确字符

## 6. [低] dispatch 调用路径无测试

- **现状**：`input/libinput.rs` 中 `dispatch()` 与 `EventSource::keyboard_events()` 内部重复调用 dispatch，M4 事件循环按 fd 就绪先 dispatch 再取事件时是否会重复/漏事件未验证。
- **需补用例**：
  - mock EventSource 验证连续多次 `keyboard_events()` 调用（含空队列）的幂等性
  - 验证 `poll_fd()` 与就绪读取的配合流程

## 7. [低] pointer/触摸事件未实现

- **现状**：`input/libinput.rs:111-121` 仅收集键盘事件，pointer/touch 被忽略；PLAN 中 `pointer` 模块（虚拟鼠标）未实现。
- **需补用例**（若 M3 范围内）：
  - pointer motion/button 事件翻译
  - 虚拟坐标映射
  - 若超出 M3 范围，请显式在 PLAN 标注延后至 M4/M6
