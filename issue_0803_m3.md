# issue_0803_m3 — M3 输入子系统残留问题清单

> 来源：drm_0803_m3 分支 code review（M3 提交 1825eef1 复核）
> 说明：uncover_test.md 中 7 项测试覆盖缺口已全部关闭，以下为复核后仍存的代码问题
> 状态：🕐 待修复

---

## 1. [中] 字符事件丢失修饰键语义，影响 M5 快捷键路由

- **位置**：`alacritty_kms/src/input/seat.rs:16`（`SeatEvent::Character(String)`）
- **问题**：Ctrl+C 被翻译为 `Character("\u{3}")`，只保留 UTF-8 文本，`logical_key='c'` 与 ctrl 修饰信息被丢弃。alacritty 的快捷键路由（Ctrl+C/Ctrl+Q/Ctrl+V 等）依赖 `Key::Character` + `modifiers.control()`，当前模型无法在 M5 重建 winit `KeyEvent`。
- **建议修复方向**：`SeatEvent::Character` 同时携带 keysym 与修饰键状态（或由 M4 事件桥接层直接从 `XkbState` 二次查询）。
- **修复节点**：**M4 验收**（winit 后端 KeyEvent 转换设计时一并解决），**M5 生效**。

## 2. [低] 两个测试命名与断言语义不符

- **位置**：`alacritty_kms/tests/input_test.rs:117`（`media_key_is_unknown_when_unmapped`）、`:125`（`f25_falls_back_to_unknown`）
- **问题**：前者命名含 "unknown"，实际断言 `Named(MediaPlay)`（KEY_PLAYPAUSE 已映射）；后者命名含 "F25"，实际是任意未映射键码 192（evdev 无 F25 键码，仅为说明性名称）。
- **建议修复方向**：改名为 `media_key_maps_to_named` / `arbitrary_unmapped_key_is_unknown`，并在注释中说明 evdev 无 >F24 键码的事实。
- **修复节点**：**M4 验收**顺带修复。

## 3. [低] `Pipe` trait 多余抽象 + `0xff00..0xff12` 兜底分支极少命中

- **位置**：`alacritty_kms/src/input/seat.rs:107-115`；`alacritty_kms/src/xkb/keysym.rs:304-308`
- **问题**：`Pipe` 仅用于 `seat.rs:90` 一处，`keysym_to_named(self.xkb.key_keysym(...))` 更直白；keysym 的 `0xff00..0xff12` 分支中 Return/Tab/BackSpace/Clear 已被显式 arm 匹配（`c3077446` 补齐 Clear 映射后），余下 Linefeed(0xff0a) 等无映射 keysym 在真实键盘上极少产生（Linefeed 非物理键），故该兜底分支实际几乎不命中。**注意**：分支并非严格死代码——若 xkb 产出 Linefeed 等仍会命中并返回 None；`common/xkb` 的 `keysym_to_key` 对 Linefeed 同样注释未映射（落入 `Unidentified`），两侧语义一致。
- **建议修复方向**：删除 `Pipe` trait（已删）；`0xff00..0xff12` 分支保留以显式表达"该范围未映射键"意图，无需删除（删除后 fall-through 到通用 `_` 行为相同，但丢失注释意图）。
- **修复节点**：**M5 验收前**整体优化时处理（与低优先级项一并）。`Pipe` trait 已于 M3 复核删除，`0xff00..0xff12` 兜底分支保留（极少命中，与 X11 语义一致）。

## 4. [低] `LibinputContext::dispatch()` 公共方法冗余

- **位置**：`alacritty_kms/src/input/libinput.rs:184`
- **问题**：`EventSource::keyboard_events` 已内部调用 dispatch，M4 事件循环只需走 `Seat::poll()`；单独暴露的 `dispatch()` 易被误用造成双重分发（现有幂等测试已覆盖该行为，但 API 面可精简或文档化调用约定）。
- **建议修复方向**：M4 接入事件循环时确认唯一调用路径，或将 `dispatch` 设为私有/仅文档说明"由 keyboard_events 统一处理"。
- **修复节点**：**M4 验收**（接入事件循环时确认）。

## 5. [低] `NamedKey::MediaAudioPrev/Next` 不可达死变体

- **位置**：`alacritty_kms/src/xkb/keysym.rs:145-146`
- **问题**：M3 的 `NamedKey` 枚举镜像 winit 变体时包含了 `MediaAudioPrev/Next`，但 `keysym_to_named` 从未产生它们（winit 也没有对应变体）；`c3077446` 将 `XF86_AudioPrev/Next` 改映射到 `MediaTrackPrevious/Next` 后，这两个变体完全不可达，仅剩 winit `map_named_key` 中永不命中的匹配臂。
- **修复（已完成）**：✅ 删除枚举变体 `MediaAudioPrev/Next` 及 `map_named_key` 中对应匹配臂，KMS `NamedKey` 与 winit 对齐；全量测试通过（alacritty_kms 44 + winit kms 32），clippy 零、fmt 干净。
- **修复节点**：✅ 已修复。

---

## 说明

- uncover_test.md 已关闭项：未映射键 Space 伪造、seat 分配 mock、NamedKey 完备性、Ctrl 断言锁定、死键、dispatch 幂等、pointer 延后。
- 首轮 review 关联 P0（buffer 所有权、receive_events 阻塞、framebuffer 泄漏、master 状态）见 `issue_0803_m2.md`，仍跟踪。
