# DRM_MAINTENANCE — DRM/KMS 分支维护施工指引

> 面向单人维护者的规范，确保在上游 alacritty / winit 更新后，能可靠地合并、验证、发布，而不破坏 DRM 功能。
>
> 适用分支：`drm_0803_*`（当前主线 `drm_0803_m6`）。
> 基线：本指引基于 M1–M6 完成态（commit `6b421942`，2026-08-06）。

---

## 1. 总览

本项目把 alacritty 改造为可在 Linux 纯 VT 下通过 DRM/KMS 直接渲染。核心手段是 **fork winit 新增 `kms` 后端** + **独立 crate `alacritty_kms`** + **alacritty 主项目 `drm` feature**。

维护的核心矛盾：**分叉面（diff surface）越大，上游更新时越难合并**。因此本指引的核心原则：

> **铁律：新增 KMS 代码必须用 `cfg(kms_platform)` / `cfg(feature = "drm")` 完全隔离，非 KMS 构建（x11 / wayland / 其他平台）的行为必须与上游一致。**

只要守住这条铁律，上游更新大多能自动合并，kms 差异始终是"同一组已知文件"。

---

## 2. 架构与目录边界

```
alacritty/            [改] drm feature + 平台适配（见 §3.2）
alacritty_kms/        [新] DRM/GBM/EGL/libinput/libseat/xkb 底层库
winit_drm/            [fork] winit 0.30.13 完整拷贝 + linux_kms 后端
  └─ src/platform_impl/linux/linux_kms/   [新] KMS 后端
scripts/              [新] kvm_m4_test.sh / kms_e2e_test.sh / check_fork_diff.sh
PLAN.md               [改] 里程碑计划与实机验证记录
issue_0803_m*.md      [新] 各里程碑 review 归档（历史决策与债务）
```

依赖关系（`[patch.crates-io]` 强制生效）：

```
alacritty --drm feature--> winit (path = "winit_drm", 全 workspace 生效)
                              └──> alacritty_kms
glutin 0.32.x <── 不 patch（rwh 0.6 的 RawDisplayHandle::Gbm / RawWindowHandle::Gbm 直通 EGL_PLATFORM_GBM_KHR）
```

关键版本基线：

| 组件 | 版本 | 说明 |
|---|---|---|
| winit fork | 0.30.13 | 上游 tag `v0.30.13`；**升级须整体 rebase**（见 §5.2） |
| glutin | 0.32.x（Cargo.toml `0.32.2`，lock 解析 `0.32.3`） | 依赖其 EGL + rwh 0.6 GBM 路径，**不要 patch** |
| alacritty_kms 依赖 | drm 0.14 / gbm 0.18 / khronos-egl 6.0 / input 0.10 / libseat-sys 0.1 | crates.io |
| rust | 1.85+，edition 2024 | workspace 统一 |

---

## 3. 分叉差异清单（必须与 `check_fork_diff.sh` 白名单保持一致）

### 3.1 winit_drm（相对上游 v0.30.13）

运行 `scripts/check_fork_diff.sh` 可自动核对本清单。**升级 winit 后先跑该脚本，再据实际 diff 更新白名单与本表。**

**已修改文件（12）：**

| 文件 | 修改内容 | 合并关注点 |
|---|---|---|
| `Cargo.toml` | `kms` feature + `alacritty_kms`/`input` 依赖；`dpi` 从 `path="dpi"` 改为 crates.io | 上游加/删依赖时要同步 |
| `build.rs` | cfg_aliases 新增 `kms_platform` | 新增平台 alias 时保持 |
| `src/event.rs` | `InnerSizeWriter::new` 加 `#[allow(dead_code)]`（kms 下未用） | 若上游改此结构，重放 allow |
| `src/cursor.rs` | `CustomCursorSource.inner` 加 `#[allow(dead_code)]` | 同上 |
| `src/event_loop.rs` | `ActiveEventLoop::set_autorepeat_kms`（autorepeat 热更新） | 若上游重构 event_loop，移植该方法 |
| `src/platform/mod.rs` | 新增 `pub mod kms`；startup_notify / modifier_supplement / scancode 的 cfg 加 `kms_platform` | cfg 集合易被上游改动冲掉 |
| `src/platform/startup_notify.rs` | `read_token_from_env` 增加 Kms 分支返回 None | 上游若改签名，重放 |
| `src/platform_impl/mod.rs` | Kms 路由的 cfg 集合扩展 | 同上 |
| `src/platform_impl/linux/mod.rs` | **最大改动**：`Backend::Kms`、`OsError::KmsError`、Window/ActiveEventLoop/EventLoop/DeviceId/MonitorHandle 的 Kms 变体、`Window::present`/`set_autorepeat_kms`、`scancode` import、`native_identifier`/`is_wayland`/`min_timeout`/`reset_dead_keys` 的 cfg 门控、`Misc` 变体 allow | **上游改动的最高风险文件**，逐 hunk 核对 |
| `src/platform_impl/linux/common/mod.rs` | `pub mod scancode` + `common/xkb` 加 `cfg(any(x11, wayland))` 门控 | 门控是 clippy 清零的关键 |
| `src/platform_impl/linux/common/xkb/mod.rs` | 整体 `cfg(any(x11, wayland))` 门控 | 同上 |
| `src/platform_impl/linux/common/xkb/keymap.rs` | scancode↔KeyCode 函数抽出到 `common/scancode.rs` | 与上游结构分叉，合并时注意 |

**新增文件（5，上游没有）：**

| 文件 | 说明 |
|---|---|
| `Cargo.toml.orig` | cargo 编辑 Cargo.toml 的备份，可忽略 |
| `examples/kms_m4_test.rs` | KVM 实机测试程序（`required-features=kms`） |
| `src/platform/kms.rs` | `WindowAttributesExtKms` / `WindowExtKms` / `EventLoopBuilderExtKms` / `ActiveEventLoopExtKms` |
| `src/platform_impl/linux/common/scancode.rs` | 从 keymap.rs 抽出的共享 scancode 映射 |
| `src/platform_impl/linux/linux_kms/` | KMS 后端整目录（event_loop/window/input/monitor/raw_handle/mod） |

**有意未 vendored（上游有、fork 无）**：`dpi/`（改用 crates.io）、`.github`/`.cargo`/`docs` 等元文件。

### 3.2 alacritty 主项目（相对上游 master 基线 `a0123b81`）

> 本清单由 `scripts/check_fork_diff.sh --alacritty-upstream <上游 checkout>` 自动守护（与 `ALACRITTY_MODIFIED_WHITELIST` 一致）；新增 DRM 改动文件时同步更新脚本白名单与本表。

| 文件 | 修改内容 |
|---|---|
| `Cargo.toml` | `drm` feature（`alacritty_kms` + `winit/kms` + `glutin/egl`） |
| `Cargo.lock` | 随依赖更新（workspace 级，随上游/依赖升级变动，不设白名单） |
| `src/main.rs` | compile_error 放行 drm + x11/wayland 互斥提示；`config::load` 提前（autorepeat 参数需在 EventLoop 构建前拿到）+ `EventLoopBuilderExtKms::with_autorepeat`；"Running on DRM/KMS" 日志 |
| `src/clipboard.rs` | `MemoryClipboardContext`（DRM 内存剪贴板，`#[cfg(feature="drm")]`）+ `store` 对 `(Selection, None)` 回退到主 Clipboard（vi 选择可粘贴） |
| `src/display/mod.rs` | `swap_buffers` 成功后按 `RawWindowHandle::Gbm` 调 `present()` |
| `src/display/window.rs` | `present()`/`set_autorepeat()`（`#[cfg(feature="drm")]`）+ drm 条件 import |
| `src/event.rs` | config reload 时 `window.set_autorepeat` 热更新 |
| `src/config/ui_config.rs` | `[keyboard] repeat_delay / repeat_interval`（默认 500/33，X11 `xset` 惯例）+ 解析测试 |

---

## 4. 构建与测试环境复现

### 4.1 构建环境：podman 容器 `drmtty`
- 挂载：`/proj` = 宿主工作区（同一文件系统）。
- 必需系统包：`libwayland-dev`、`libxkbcommon-dev`、`libinput-dev`、`libseat-dev`、`libegl1-mesa-dev`、`libgbm-dev`；rustup clippy/rustfmt + nightly。
- 命令模板：
  ```bash
  podman exec -w /proj drmtty bash -c "cargo check -p alacritty --no-default-features --features drm"
  ```

### 4.2 实机测试环境：KVM 虚拟机 `kvm`（192.168.122.80，virtio-gpu，纯 console，无 rust）
- 宿主命令：`ssh kvm`（root）；QMP 输入注入 `virsh qemu-monitor-command debian ...`。
- 传输链路：drmtty 构建 → 复制到 `transfer/`（宿主工作区，已 .gitignore）→ `scp transfer/<bin> kvm:/tmp/` → kvm 运行。
- 真实 GPU 验证可在宿主机 Radeon 上进行（M6 已验证 VT 切换/画面恢复/键盘可用）。

### 4.3 脚本
| 脚本 | 用途 | 前提 |
|---|---|---|
| `scripts/check_fork_diff.sh` | 校验 winit fork 分叉面 + alacritty DRM 改动清单（`--alacritty-upstream`）与白名单一致 | 网络（SSH）或 `--dir`；alacritty 检查需上游 checkout（workspace 根） |
| `scripts/kvm_m4_test.sh` | KVM 冒烟 + 键盘端到端（virsh 注入） | kvm + virsh 域 `debian` |
| `scripts/kms_e2e_test.sh` | 可选 e2e（vkms + llvmpipe + kms_egl_demo PPM） | 宿主内核有 vkms、纯 VT |

---

## 5. 升级/合并协议

### 5.1 alacritty 上游合并（常规）

```bash
git remote add upstream git@github.com:alacritty/alacritty.git   # 一次
git fetch upstream
git merge upstream/master
```

**热文件冲突清单**（按风险排序）：
1. `alacritty/src/main.rs` — config 加载顺序、compile_error、with_autorepeat 段
2. `alacritty/src/display/mod.rs` — swap_buffers 后的 present 调用
3. `alacritty/src/display/window.rs` — present/set_autorepeat + drm import
4. `alacritty/src/event.rs` — config reload 的 set_autorepeat
5. `alacritty/src/clipboard.rs` — MemoryClipboardContext + drm 分支
6. `alacritty/src/config/ui_config.rs` — keyboard.repeat_* 字段
7. `alacritty/Cargo.toml` + `Cargo.lock` — drm feature / patch

合并后**必须**过 §6 验收门；并用 `scripts/check_fork_diff.sh --alacritty-upstream <上游 checkout>` 核对 §3.2 清单。上游对渲染/swap/事件循环的大改（如换成新的 winit API）可能波及 `winit_drm`，见 5.2。

### 5.2 winit 升级（重大，整体 rebase）

winit 上游发新版本（如 0.31）时，fork 必须整体跟进（不能长期钉在 0.30.13，否则 alacritty 依赖会与其冲突）。

```bash
# 1. 更新 fork 基线到新 tag
cd winit_drm
git fetch git@github.com:rust-windowing/winit.git tag v0.31.0 --depth 1
# （或用第三方 merge 工具将新 tag 合并进 winit_drm）

# 2. 重新叠加 kms 改动，重点核对 §3.1 的 12 个修改文件：
#    - build.rs: kms_platform alias
#    - Cargo.toml: kms feature + alacritty_kms 依赖 + dpi 改 crates.io
#    - platform/mod.rs / platform_impl/mod.rs / linux/mod.rs: kms cfg 路由
#    - common/xkb 门控 + scancode.rs 抽回
#    - linux_kms/ 后端适配新 API（EventLoop/ActiveEventLoop/Window trait 可能变）

# 3. 核对差异面
scripts/check_fork_diff.sh --tag v0.31.0   # 若报意外差异，更新白名单并同步 §3.1

# 4. 过 §6 验收门（尤其编译矩阵 + clippy + KVM 冒烟）
```

**上游变更关注点（一变就要重点回归）**：
- winit `ActiveEventLoop`/`ApplicationHandler`/`Window` trait 签名
- rwh 0.6 API（RawDisplayHandle::Gbm 是否存在/字段名）
- glutin 版本/EGL 后端行为
- alacritty 的 `swap_buffers`/renderer 重构

---

## 6. 验收标准（Definition of Done）

任何维护改动合入前**全部必过**：

```bash
# 编译矩阵（四组合）
cargo check -p alacritty --no-default-features --features drm
cargo check -p alacritty --no-default-features --features x11
cargo check -p alacritty --no-default-features --features wayland
cargo check -p alacritty

# clippy（winit 有 deny(warnings)，kms-only 必须干净）
cargo clippy -p winit --lib --no-default-features --features kms

# 测试基线（至少不低于）
cargo test -p alacritty_kms          # 96（37 lib + 27 input + 11 kms + 10 egl + 6 gbm + 5 rwh）
cargo test -p winit --lib --no-default-features --features kms   # 32

# 分叉面
scripts/check_fork_diff.sh

# 制品
cargo build -p alacritty --no-default-features --features drm --release
```

实机冒烟（KVM 或 Radeon）：EventLoop/Window 创建、`RawHandle=Gbm`、键盘端到端（字符/方向/修饰/Ctrl+C）、VT 切换（Ctrl+Alt+F1..F12 去回）。

---

## 7. 架构决策记录（ADR 摘要，勿"优化"成回归）

| 决策 | 理由 |
|---|---|
| 不 patch glutin | rwh 0.6 Gbm handle 直通 `EGL_PLATFORM_GBM_KHR`（M2 实证） |
| kms 用 alacritty_kms 的 xkb，winit 自带 `common/xkb` 用 `cfg(x11\|wayland)` 门控 | 双 xkb 取舍；门控保证 kms-only clippy 干净（M4 #1） |
| `drm` feature 与 x11/wayland 互斥（winit compile_error + alacritty compile_error 双保险） | 防止组合构建 |
| 渲染 damage 驱动，非 flip 驱动 | flip 完成不自动重绘，静止零刷新（M6） |
| autorepeat 自建（KMS 无窗口系统），默认 500ms/33ms 沿用 X11 `xset` 惯例，可配置 | kbdrate 只作用于裸 VT 内核路径，对 libinput 无效 |
| libseat 优先、SIGUSR1/2 兜底；信号处理器只写 self-pipe（async-signal-safe） | VT 切换双路径 + 消除信号上下文死锁（M6 review #1） |
| 检测到 `DISPLAY`/`WAYLAND_DISPLAY` 时 KMS 后端拒绝启动（报错退出，不 acquire_master） | 避免 DRM 版误入图形桌面抢走 X/Wayland 的 DRM master 破坏会话 |
| `logical_key` 用基础字符（含 Ctrl 的控制字符只在 `text`/`text_with_all_modifiers`） | 与 X11/Wayland 的 `key()` 语义对齐，kitty 协议键码编码正确（Ctrl+P → `\x1b[112;5u`） |
| `ModifiersChanged` 在每个 KeyboardInput 前交错派发（镜像 X11 `update_mods_from_core_event`） | KMS 的 seat 事件一批到达（press+release 同批），否则 alacritty 的 `ctx.modifiers()` 恒空，修饰组合 binding 全失效 |
| Space/Tab 报告为 `Named(Space)`/`Named(Tab)`（text 由下游 `Key::to_text` 重构） | 与 X11/Wayland 一致，`Space+Ctrl+Shift` 等 binding 可匹配 |
| `keysym_to_named` 与 `common/xkb` 的 `keysym_to_key` 对齐（197 条生效映射）+ 表驱动测试守护 | 消除 KMS 与 X11 的 keysym→key 映射差异（双实现，靠共享测试向量对齐） |
| DRM 构建用内存剪贴板 `MemoryClipboardContext`（单字符串），Selection 回退到主 Clipboard | KMS 无剪贴板服务；单槽即可覆盖 vi 复制→Ctrl+Shift+V 粘贴；Selection 无鼠标 PRIMARY 场景 |

## 8. 已知技术债与风险

- `issue_0803_m2/m3/m4/m5/m6.md`：各里程碑归档（多数已闭环；m6 余 SIGUSR/e2e 等低项）。
- `issue_0803_logical_key.md` / `issue_0803_kms_xkb_alignment.md` / `issue_0803_kms_clipboard.md`：M6 后回归修复归档（logical_key 语义、xkb 对齐 + Modifiers 时序、内存剪贴板）。
- **待处理低优先级项（M6 后回归 review 发现，作者后续开发）**：
  - `issue_0803_m3.md#3`：keysym `0xff00..0xff12` 兜底分支极少命中（Linefeed 等非物理键；非严格死代码，与 X11 的 `Unidentified` 语义一致），保留以表达未映射意图。
- **已关闭项（已修复）**：
  - `issue_0803_m3.md#5`：`NamedKey::MediaAudioPrev/Next` 不可达死变体 —— ✅ 已修复（删除变体 + 匹配臂，全量测试通过）。
  - `issue_0803_kms_xkb_alignment.md#4`：Ctrl+Space/Ctrl+Tab 的 `text_with_all_modifiers` 回退 `to_text`（丢失 Ctrl 控制字符）—— ✅ 已修复（Named 分支用 `key_utf8` 填 text，Ctrl+Space→NUL，kvm+tmux 实测触发）。
- **已关闭项（用户确认）**：`issue_0803_m6.md#7` VT 切换不派发 `Focused(false/true)` —— ✅ 用户确认的既有行为（KMS 单窗口独占，VT 切换不视为失焦），无需修复。
- `uncover_test.md`：M3 测试覆盖缺口记录（已闭环）。
- unsafe Send+Sync 断言：`SeatSession` / `Seat` / `DrmDevice` / `GbmSurface` / `Window`（均有文档化理由，引入多线程前需复审）。
- e2e 像素验证未全自动化（仅 kms_egl_demo 渲染链 PPM；终端内容像素需 vkms 输出截取）。
- `[patch.crates-io] winit` 无条件生效：所有构建走 fork，与上游同步是长期维护点。

## 9. 文档索引

- `PLAN.md`：里程碑计划、headless/实机验证记录、TODO。
- `issue_0803_m2~m6.md`：逐里程碑 code review 归档（问题、决策、修复节点）。
- `issue_0803_logical_key.md` / `issue_0803_kms_xkb_alignment.md` / `issue_0803_kms_clipboard.md`：M6 后回归修复归档。
- `scripts/check_fork_diff.sh`：fork 分叉面守护（本指引第 3 节的可执行形式）。
