# issue_0803_kms_clipboard — KMS 内存剪贴板（替代 NopClipboard）

> 来源：drm_0803 分支，vi 复制粘贴回归发现
> 范围：`alacritty/src/clipboard.rs`
> 状态：✅ 已修复（`a56facae`）

---

## 1. [高] DRM 构建下复制粘贴失效

- **位置**：`alacritty/src/clipboard.rs` `Clipboard::default()`；`copypasta::nop_clipboard::NopClipboardContext`
- **问题**：DRM 构建（无 x11/wayland feature）下 `Clipboard::default()` 落到 `new_nop()`，用 `NopClipboardContext`。其 `set_contents` 仅打印不存储，`get_contents` 恒返回空串。vi 模式 `y` 复制（`copy_selection(Clipboard)`）后 `Ctrl+Shift+V` 粘贴（`load(Clipboard)`）读到的永远是空，粘贴失败。
- **修复（已完成）**：✅
  - 新增 `MemoryClipboardContext`：内存保存单个字符串，实现 `copypasta::ClipboardProvider`（`get_contents` 返回存储串，`set_contents` 覆盖存储），纯 `&mut self` 操作满足 `Send`，无需锁。
  - `Clipboard::default()` 在 `all(feature = "drm", not(any(x11, macos, windows)))` 下用 `MemoryClipboardContext`；其他非 GUI 构建保持 `new_nop()`。
  - `Clipboard::store` 对 `(Selection, None)` 从"静默丢弃"改为"回退到主 Clipboard"——使 vi 模式 `v` 选中的内容（`copy_selection(Selection)`）也进主 Clipboard，`Ctrl+Shift+V` 可粘贴（方案 A：Selection 走 Clipboard，KMS 无鼠标 PRIMARY 场景）。
- **验证**：实机 vi mode → 移动光标选取 → `y` 复制 → 退出 → `Ctrl+Shift+V` 粘贴链路在 kvm 和 host 均跑通。

---

## 说明

- 单测：`MemoryClipboardContext` 4 个（空初始 / set-get 往返 / 覆盖 / unicode）。
- 验证现状：编译矩阵零 error；`cargo test -p alacritty --features drm clipboard` 4 通过；clippy 零；fmt 干净。
- kvm 调试备注：测试时确认 store/load 链路工作（日志 `Clipboard store/load`）、粘贴 `write_to_pty` 执行正常；kvm 的 PTY 规范模式（ICANON）行缓冲会延迟无换行输入的回显，故早期 `cat` 测试有干扰，实机验证为准。
