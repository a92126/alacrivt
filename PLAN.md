## 产品概述

将 alacritty 终端模拟器改造为可在 Linux 纯虚拟终端（VT）下通过 DRM/KMS 直接渲染运行，脱离 X11/Wayland 图形环境依赖。最终交付一个可用的 DRM 环境 alacritty 制品。

## 核心特性

- 通过 fork winit 新增 `linux_kms` 后端，实现 DRM/KMS + GBM + EGL 图形上下文
- 通过 libinput + xkbcommon 实现无 X11/Wayland 的原生输入处理
- 利用 glutin 0.32 的 rwh 0.6 路径，使现有 EGL 后端直接接收 GBM 指针，避免 patch glutin
- 所有自动化测试均以 headless 方式运行（软件渲染 + 逻辑抽象 mock）
- 分多个里程碑逐步交付，每个里程碑包含 headless 自动化测试 + 人工确认
- 第一阶段使用 root 权限直接打开 `/dev/dri/card0`，后续里程碑引入 libseat 实现 rootless

## 里程碑结构

- M1: KMS 显示设备抽象层（DRM 设备操作 + GBM buffer 管理，纯逻辑层）
- M2: EGL 图形上下文桥接（GBM surface → glutin EGL 连通）
- M3: 输入子系统（libinput + xkbcommon 事件转码）
- M4: winit KMS 后端集成（fork winit，实现 EventLoop/Window trait）
- M5: alacritty 适配与条件编译（Cargo.toml feature + 平台检测）
- M6: 系统集成与端到端验证（VT 环境全链路测试 + rootless）


## 技术栈

### 核心依赖
- **Rust 1.85+** (edition 2024)，与现有项目一致
- **winit 0.30.9**：fork 后新增 `linux_kms` 后端，通过 `[patch.crates-io]` 注入
- **glutin 0.32.2**：不修改，利用其 EGL 后端 + rwh 0.6 直接接收 GBM 指针
- **drm-rs (drm = "0.12")**：DRM/KMS 子系统交互（设备打开、connector/CRTC、page flip）
- **gbm-rs (gbm = "0.15")**：GPU 显存 buffer 分配，桥接 DRM 与 EGL
- **khronos-egl (6.0)**：在 GBM surface 上建立 OpenGL ES 上下文
- **input (0.9)** + **udev (0.9)**：libinput 绑定，原生输入设备事件捕获
- **xkbcommon (0.7)**：扫描码 → 字符/Keysym 转码（无 X11 依赖）
- **libseat-sys**：M6 阶段引入，实现 rootless（通过 logind 借 DRM fd）
- **tokio (1.0)**：单线程 current_thread runtime + AsyncFd 驱动事件循环

### 关键技术决策

**1. 不 patch glutin 的原理依据**
`alacritty/src/renderer/platform.rs` 中 `create_gl_display()` 完全基于 `RawDisplayHandle` 创建 glutin `Display`。当 `RawDisplayHandle` 为 GBM device 指针时，glutin 0.32 的 EGL 路径（`DisplayApiPreference::Egl`）会调用 `eglGetPlatformDisplay(EGL_PLATFORM_GBM_KHR, ...)`。同理 `create_gl_surface()` 通过 `RawWindowHandle` 调用 `eglCreatePlatformWindowSurface`，当 `RawWindowHandle` 携带 GBM surface 指针时可直接工作。只要 fork 的 winit 后端正确返回这些 handle，glutin 无需修改。

**2. headless 测试策略**
当前环境无 TTY→KMS 硬件，采用三层策略：
- **逻辑层测试**：将 DRM/GBM/EGL 操作抽象为 trait，在测试中用 mock 实现验证控制流
- **软件渲染测试**：使用 Mesa 的 llvmpipe 软件渲染器 + `kmsdummy` 或 `vkms` 内核模块创建虚拟 DRM 设备
- **编译验证测试**：CI 中 `cargo check --features drm` 确保条件编译正确性

**2.1 KVM 实机测试与输入注入（2026-08-04 新增）**
- **实机测试环境**：KVM 虚拟机（virtio-gpu `card0`，1280x800，纯 console 无 Xorg）+ drmtty 容器构建 + 宿主机 `transfer/` 中转 + PPM 像素验证（复用 M2 方案）
- **输入注入方案**：宿主机 `virsh qemu-monitor-command debian input-send-event` 向 kvm 注入键盘/指针事件，经 QEMU USB Tablet + PS/2 键盘 → kvm `/dev/input/event*` → libinput → M3 input 后端，全链路已字节级验证（KEY_A=0x1e、KEY_ENTER=0x1c、EV_ABS X/Y）。这解决了自动化测试"无交互方式"的问题：宿主可脚本化注入任意按键/坐标，kvm 内程序断言收到的 winit 事件
- **QEMU qcode 键名**：`a`-`z`、`0`-`9`、`ret`/`spc`/`esc`/`tab`/`up`/`down`/`left`/`right`/`backspace`/`ctrl`/`alt`/`shift` 等（`sendkey` 与 `input-send-event` 均支持）

**3. winit 后端隔离策略**
在 fork 的 winit 中，通过 `cfg(feature = "kms")` 条件编译隔离 KMS 后端代码。alacritty 侧通过新增 `drm` feature 启用，与现有 `x11`/`wayland` feature 互斥。编译时通过 `compile_error!` 保证至少一个后端被启用。

## 架构设计

### 系统架构图

```mermaid
graph TB
    subgraph "Alacritty 应用层"
        A[main.rs EventLoop]
        B[event.rs Processor]
        C[display/mod.rs Display]
        D[renderer/mod.rs Renderer]
        E[input/keyboard.rs]
    end

    subgraph "winit fork (patched)"
        F[platform_impl/linux_kms/]
        F1[EventLoop - mio/epoll]
        F2[Window - GBM surface wrapper]
        F3[DisplayHandle - GbmDevice ptr]
        F4[WindowHandle - GbmSurface ptr]
    end

    subgraph "glutin 0.32 (不修改)"
        G[platform.rs create_gl_display]
        H[platform.rs create_gl_surface]
        I[EGL Context]
    end

    subgraph "DRM 子系统"
        J[kms module - Device/Connector/CRTC]
        K[gbm module - Buffer/Surface]
        L[input module - Libinput/Seat]
        M[xkb module - Keymap/State]
    end

    A --> F
    B --> F1
    C --> F2
    D --> G
    G --> F3
    H --> F4
    F3 --> J
    F4 --> K
    F1 --> L
    F1 --> M
    E --> B
```

### 数据流

1. **渲染流**：alacritty Renderer → OpenGL 指令 → glutin Surface (EGL) → GBM Buffer → DRM Page Flip → 屏幕
2. **输入流**：libinput fd (epoll) → winit EventLoop → KeyboardEvent → xkbcommon 转码 → winit::KeyEvent → alacritty input/keyboard.rs
3. **帧同步流**：DRM Page Flip 完成 → 内核写入 fd 缓冲区 → epoll 唤醒 → 触发下一帧渲染

### 模块划分

所有 KMS 相关的新代码放在独立 crate `alacritty_kms` 中（workspace 新成员），避免污染 alacritty 主 crate。该 crate 提供：
- `kms::display` — DRM 设备/connector/CRTC 抽象 + trait
- `kms::buffer` — GBM buffer/surface 管理 + trait
- `kms::context` — EGL 上下文创建（封装 khronos-egl）
- `kms::input` — libinput 事件循环 + seat 管理
- `kms::xkb` — xkbcommon 状态机封装
- `kms::event_loop` — 基于 mio 的单线程事件循环（DRM fd + libinput fd）

## 目录结构

### 新增 crate: alacritty_kms

```
/workspace/
├── alacritty_kms/                    # [NEW] KMS 后端独立 crate
│   ├── Cargo.toml                    # [NEW] crate 清单，声明 drm/gbm/input/xkbcommon/libseat 依赖
│   ├── src/
│   │   ├── lib.rs                    # [NEW] crate 入口，re-export 公共 API
│   │   ├── kms/
│   │   │   ├── mod.rs                # [NEW] KMS 模块入口
│   │   │   ├── device.rs             # [NEW] DRM 设备封装：打开 /dev/dri/cardN，获取 resource/connector/crtc
│   │   │   ├── connector.rs          # [NEW] Connector 枚举与状态查询
│   │   │   ├── crtc.rs               # [NEW] CRTC 控制与 mode setting
│   │   │   ├── framebuffer.rs        # [NEW] DRM framebuffer 创建与管理
│   │   │   ├── page_flip.rs          # [NEW] Page Flip 请求与 VBlank 事件处理
│   │   │   └── mode.rs               # [NEW] 显示模式（分辨率/刷新率）抽象
│   │   ├── gbm/
│   │   │   ├── mod.rs                # [NEW] GBM 模块入口
│   │   │   ├── device.rs             # [NEW] GBM Device 封装，从 DRM fd 创建
│   │   │   └── surface.rs            # [NEW] GBM Surface 封装，分配 scanout buffer
│   │   ├── egl/
│   │   │   ├── mod.rs                # [NEW] EGL 模块入口
│   │   │   ├── context.rs            # [NEW] EGL Context 创建：eglCreateContext + GLES2
│   │   │   ├── surface.rs            # [NEW] EGL Surface 创建：eglCreatePlatformWindowSurface(gbm_surface)
│   │   │   └── display.rs            # [NEW] EGL Display 创建：eglGetPlatformDisplay(gbm_device)
│   │   ├── input/
│   │   │   ├── mod.rs                # [NEW] 输入模块入口
│   │   │   ├── libinput.rs           # [NEW] libinput 上下文：udev_assign_seat + 事件分发
│   │   │   ├── seat.rs               # [NEW] Seat 抽象：设备聚合与状态管理
│   │   │   └── pointer.rs            # [NEW] 虚拟鼠标指针（KMS 无系统鼠标）
│   │   ├── xkb/
│   │   │   ├── mod.rs                # [NEW] xkb 模块入口
│   │   │   ├── keymap.rs             # [NEW] Keymap 加载（pc105/us 布局）
│   │   │   └── state.rs              # [NEW] State 状态机：update_key + key_get_utf8/keysym
│   │   ├── event_loop.rs             # [NEW] 基于 mio 的事件循环：DRM fd + libinput fd 多路复用
│   │   ├── traits.rs                 # [NEW] 抽象 trait 定义（DrmDevice/GbmSurface/EglContext），用于 mock 测试
│   │   └── error.rs                  # [NEW] 统一错误类型
│   └── tests/                        # [NEW] 集成测试
│       ├── kms_device_test.rs        # [NEW] KMS 设备逻辑测试（mock trait）
│       ├── gbm_surface_test.rs       # [NEW] GBM surface 逻辑测试
│       ├── egl_context_test.rs       # [NEW] EGL context 创建测试（llvmpipe）
│       ├── input_test.rs             # [NEW] 输入事件转码测试
│       ├── xkb_test.rs               # [NEW] xkbcommon 转码测试
│       └── event_loop_test.rs        # [NEW] 事件循环多路复用测试
```

### 修改: winit fork

```
/workspace/winit_drm/                 # [NEW] winit 0.30.9 fork（沿用仓库已有目录，PLAN 原 forks/winit 已废弃）
    ├── Cargo.toml                    # [MODIFY] 新增 kms feature + drm/gbm/input/xkbcommon 依赖
    └── src/
        ├── platform_impl/mod.rs      # [MODIFY] cfg_aliases 新增 kms_platform，路由到 linux_kms
        └── platform_impl/
            └── linux_kms/            # [NEW] KMS 后端实现
                ├── mod.rs            # [NEW] 后端入口，条件编译注册
                ├── event_loop.rs     # [NEW] EventLoop 实现：poll 驱动 DRM + libinput fd
                ├── window.rs          # [NEW] Window 实现：全屏 GBM surface，返回 rwh handle
                ├── monitor.rs        # [NEW] MonitorHandle 实现：DRM connector 信息
                ├── keyboard.rs       # [NEW] 键盘事件：libinput → xkb → winit KeyEvent
                ├── pointer.rs        # [NEW] 指针事件：libinput → 虚拟坐标 → winit MouseEvent
                └── raw_handle.rs     # [NEW] RawDisplayHandle/RawWindowHandle：返回 GBM 指针
```

> 注：winit 0.30 后端需实现的最小接口面（2026-08-04 探索结论，详见 `gemini.md`/code-explorer）：
> - `platform_impl::EventLoop<T>`：`new`/`run_on_demand`/`pump_events`/`create_proxy`/`window_target`/`AsFd`
> - `platform_impl::ActiveEventLoop`：`create_window`、`set_control_flow`/`exit`/`exiting`、`raw_display_handle_rwh_06`
> - `platform_impl::Window`：`raw_window_handle_rwh_06`/`raw_display_handle_rwh_06` + inner_size/request_redraw 等
> - `linux/mod.rs` 的 `Backend`/`Window`/`EventLoop`/`ActiveEventLoop`/`OsError` 枚举新增 `#[cfg(kms_platform)]` 变体 + `EventLoop::new` 环境探测分支
> - cfg 定义在 `build.rs` 的 `cfg_aliases!`：新增 `kms_platform: { all(feature = "kms", free_unix, not(redox)) }`

### 修改: alacritty 主项目

```
/workspace/
├── Cargo.toml                        # [MODIFY] workspace members 添加 alacritty_kms + forks/winit patch
├── alacritty/
│   ├── Cargo.toml                    # [MODIFY] 新增 drm feature，声明 alacritty_kms 依赖
│   └── src/
│       ├── main.rs                   # [MODIFY] 放行 drm feature 的 compile_error，添加平台检测日志
│       ├── display/
│       │   ├── window.rs             # [MODIFY] get_platform_window 增加 drm 分支
│       │   └── mod.rs                # [MODIFY] Display::new 适配 KMS（swap_buffers → page_flip）
│       ├── renderer/
│       │   └── platform.rs           # [MODIFY] create_gl_display 增加 GBM display handle 分支
│       └── event.rs                  # [MODIFY] Processor 平台检测适配
```

## 实施方案

### 里程碑 M1: KMS 显示设备抽象层

**目标**：封装 DRM 设备操作和 GBM buffer 管理，提供可测试的抽象 trait。

**技术要点**：
- `kms::device` 封装 `/dev/dri/cardN` 的打开、DRM Master 获取、resource 枚举
- `kms::connector` 遍历连接器，找到 `State::Connected` 的显示器
- `kms::crtc` 绑定 connector → crtc → mode
- `kms::framebuffer` 从 GBM buffer 创建 DRM framebuffer
- `gbm::device` 从 DRM fd 创建 GBM device
- `gbm::surface` 分配 scanout-capable surface
- `traits.rs` 定义 `DrmDeviceOps`/`GbmSurfaceOps` trait，便于 mock

**Headless 测试方案**：
1. **trait mock 测试**：mock `DrmDeviceOps` 返回预定义的 connector/crtc 列表，验证 connector 选择逻辑、CRTC 绑定逻辑
2. **vkms 集成测试**（如有内核模块）：使用 `vkms` 内核模块创建虚拟 DRM 设备，测试实际 device 打开和 resource 枚举
3. **编译测试**：`cargo check -p alacritty_kms --features kms`
4. **buffer 生命周期测试**：mock GBM surface，验证 buffer 分配/释放的 Drop 行为，确保无 fd 泄漏

### 里程碑 M2: EGL 图形上下文桥接

**目标**：在 GBM surface 上创建 EGL display/surface/context，验证 glutin rwh 路径可行。

**技术要点**：
- `egl::display` 通过 `eglGetPlatformDisplay(EGL_PLATFORM_GBM_KHR, gbm_device_ptr)` 创建 EGL display
- `egl::surface` 通过 `eglCreatePlatformWindowSurface(egl_display, config, gbm_surface_ptr)` 创建 EGL window surface
- `egl::context` 配置 GLES2 context attributes，调用 `eglCreateContext`
- 验证 `RawDisplayHandle`/`RawWindowHandle` 携带 GBM 指针时 glutin `create_gl_display`/`create_gl_surface` 的行为

**Headless 测试方案**：
1. **llvmpipe 软件渲染测试**：设置 `EGL_DRIVER=llvmpipe` / `LIBGL_ALWAYS_SOFTWARE=1`，在无 GPU 环境下创建 EGL context，执行 `glClearColor` + `glClear` + `eglSwapBuffers`，读取 buffer 像素验证颜色
2. **glutin 路径验证测试**：构造携带 GBM 指针的 `RawDisplayHandle`/`RawWindowHandle`，调用 `alacritty::renderer::platform::create_gl_display`，验证返回的 `Display` 可用
3. **surface 尺寸测试**：创建不同分辨率的 GBM surface + EGL surface，验证 viewport 正确映射
4. **context loss 测试**：mock context 创建失败，验证错误处理与降级（GLES2 → fallback）

### 里程碑 M3: 输入子系统

**目标**：实现 libinput 事件捕获 + xkbcommon 转码，产出 winit 兼容的 KeyEvent。

**技术要点**：
- `input::libinput` 初始化 `Libinput::new_with_udev`，调用 `udev_assign_seat("seat0")`
- `input::seat` 管理设备聚合，维护 keyboard/pointer 设备列表
- `xkb::keymap` 加载 `pc105/us` 布局（`xkb::Keymap::new_from_names`）
- `xkb::state` 维护修饰键状态机，`update_key(scan_code + 8, direction)` + `key_get_utf8`/`key_get_one_sym`
- 扫描码 → xkb Keysym → winit `NamedKey` 映射表
- 修饰键状态掩码（Ctrl/Alt/Shift/CapsLock）

**Headless 测试方案**：
1. **xkbcommon 转码单元测试**（纯内存，无需硬件）：
   - 测试扫描码 30 → 'a'（无修饰键）
   - 测试 Shift + 扫描码 30 → 'A'
   - 测试 Backspace 扫描码 → `KEY_BackSpace` Keysym
   - 测试方向键 → `KEY_Up`/`KEY_Down`/`KEY_Left`/`KEY_Right`
   - 测试 Ctrl+C 修饰键检测
   - 测试 CapsLock 切换
2. **libinput mock 测试**：mock `Libinput` trait，注入预定义键盘事件序列，验证事件分发逻辑
3. **seat 分配测试**：mock udev 上下文，验证 `udev_assign_seat("seat0")` 调用路径
4. **NamedKey 映射完备性测试**：遍历所有 xkb Keysym → winit NamedKey 映射，确保无遗漏

### 里程碑 M4: winit KMS 后端集成

**目标**：在 fork 的 winit 中实现 `linux_kms` 后端，满足 winit 0.30 的 EventLoop/Window 公共接口。

**技术要点**：
- `EventLoop`：基于 `mio` poll，监听 DRM fd（page flip 事件）+ libinput fd（输入事件）
- `Window`：全屏 GBM surface，`inner_size()` = connector mode resolution
- `RawDisplayHandle`：返回 `GbmDevice` 指针（`RawDisplayHandle::Gbm(GbmDisplayHandle)`）
- `RawWindowHandle`：返回 `GbmSurface` 指针（`RawWindowHandle::Gbm(GbmWindowHandle)`）
- 事件转换：libinput keyboard event → xkb 转码 → `WindowEvent::KeyboardInput`
- 帧调度：DRM page flip complete → `WindowEvent::RedrawRequested`
- `MonitorHandle`：返回 DRM connector 信息（分辨率、刷新率）

**Headless 测试方案**：
1. **EventLoop 逻辑测试**：mock mio 事件源，注入定时器 + 输入事件，验证 `run_app` 的事件分发顺序
2. **RawHandle 返回测试**：创建 mock KMS Window，验证 `window_handle()` 返回 `RawWindowHandle::Gbm`，`display_handle()` 返回 `RawDisplayHandle::Gbm`
3. **事件转换完备性测试**：注入 mock libinput 事件序列，验证产出的 `WindowEvent` 类型和数量正确
4. **编译测试**：`cargo check -p winit --no-default-features --features kms` 确保后端编译通过（`--features kms` 会叠加默认 x11+wayland 触发 compile_error，必须加 `--no-default-features`）
5. **窗口生命周期测试**：mock EventLoop，验证 Window 创建 → 事件处理 → 销毁的完整生命周期无 panic

> **M4 headless 完成状态（2026-08-04）**：
> - 事件转换：`input.rs` 的 `KmsKeyboard::translate` / `physical_key`（evdev→KeyCode 映射）+ `seat_event_to_window_event` / `cursor_moved_event`，含字符/命名键/Release/Unknown 丢弃/控制键测试
> - RawHandle：`raw_handle.rs` 单测验证 `RawDisplayHandle::Gbm` / `RawWindowHandle::Gbm` 类型 + 指针往返 + Copy
> - 分发逻辑：`event_loop.rs` 的 `translate_seat_events` 纯函数（mock SeatEvent 序列 → 回调顺序）
> - 帧调度：`poll_once` 内 `drm_events_pending`（libc::poll timeout=0）→ page flip 完成发 `RedrawRequested`
> - 共 23 个 winit kms lib 测试 + 89 个 alacritty_kms 测试通过；`cargo check -p winit --no-default-features --features kms` 编译通过（x11/wayland 单后端回归也通过）
> - 顺带修复：`DrmDevice` 打开设 `O_NONBLOCK`（issue_0803_m2 P0，receive_events 不再阻塞事件循环）

**KVM 实机测试方案**（2026-08-04 新增，解决自动化交互问题）：

**输入注入方案（核心）**：利用宿主机 libvirt/QEMU 的 QMP `input-send-event` 命令向 kvm 虚拟机注入键盘/指针事件，已验证完整链路：
- 注入命令：`virsh qemu-monitor-command debian '{"execute":"input-send-event","arguments":{"events":[...]}}'`
- 键盘注入：`{"type":"key","data":{"down":true,"key":{"type":"qcode","data":"a"}}}` — QEMU qcode 名（`a`/`ret`/`up`/`down`/`left`/`right`/`spc`/`esc`/`tab` 等）
- 指针绝对坐标：`{"type":"abs","data":{"axis":"x","value":640}}` + `axis:"y"`（QEMU USB Tablet 上报 EV_ABS ABS_X/ABS_Y）
- 鼠标按键：`{"type":"btn","data":{"down":true,"button":"left"}}`
- **已验证**：注入 `a` 键后 kvm `/dev/input/event0` 收到 `EV_KEY code=0x1e value=1/0`；注入 Enter 收到 `code=0x1c`；注入 abs 后 event1 收到 `EV_ABS ABS_X=640 ABS_Y=400`。即：宿主 virsh → QEMU → kvm evdev → libinput → M3 input 后端 → winit KMS 键盘事件，全链路可行
- 该方案为自动化测试提供"外部键盘/鼠标"来源，替代人工交互

**实机测试项**：
1. **KMS EventLoop 冒烟测试**：在 kvm 启动 winit KMS 后端，验证 EventLoop 创建成功、Window 全屏创建、`RedrawRequested` 事件循环正常
2. **键盘事件端到端**：启动测试程序后，宿主注入 `sendkey`/`input-send-event` 键盘序列（如 `hello<enter>`），断言 kvm 内程序收到对应 `WindowEvent::KeyboardInput`（字符 'h'/'e'/'l'/'l'/'o'、Enter NamedKey）
3. **方向键/修饰键端到端**：注入 `up`/`down`/`ctrl-c`，断言收到 `ArrowUp`/`ArrowDown`/`Control`+`c` 事件
4. **指针事件端到端**：注入 abs 坐标序列，断言收到 `CursorMoved` 且坐标值正确
5. **RawHandle 实机验证**：在 kvm 上调用 `window_handle()`/`display_handle()`，断言返回 `RawWindowHandle::Gbm`/`RawDisplayHandle::Gbm` 且指针非空
6. **帧渲染验证**：页面渲染后通过 GBM buffer `glReadPixels`/PPM 落盘验证（复用 M2 的 PPM 方案），确认 KMS 后端渲染链路（EventLoop → RedrawRequested → renderer → page flip）正确

**实机测试脚本**：`scripts/kvm_m4_test.sh`
- drmtty 内 `cargo build --release --features kms`（winit fork + alacritty_kms）
- 二进制经宿主 `transfer/` → `scp kvm:/tmp/`
- kvm 上 `chvt 1` + 前台运行测试程序
- 宿主用 `virsh input-send-event` 注入输入序列
- kvm 内程序输出 PASS/FAIL + PPM，scp 回宿主验证像素

> **M4 KVM 实机测试状态（2026-08-06）**：
> - **全部通过**（重复运行稳定）：EventLoop 创建、Window 全屏创建、`window_handle`/`display_handle` 返回 `Gbm`（RawHandle 验证）、键盘端到端
> - **键盘端到端已验证**：
>   - 字符键：`h`/`i`/`a`/`b` 的 Pressed/Released 成对，`logical_key=Character` + text 正确
>   - 方向键：`ArrowLeft`/`ArrowRight`/`ArrowUp` 正确
>   - 修饰键：`Control` 键识别正确
>   - 组合键：Ctrl 按住 + C → `Character("\u{3}")`（ETX 控制字符，与 M3 语义一致）
> - **修复的实机 bug**（headless 未覆盖）：`SeatEvent::Release` 原只携带 `named`，字符键释放落回 `Unidentified` 且物理键丢失。修复：Release 增加 `text` 字段（seat 层用 xkb 状态计算），winit 层用 keycode 重建物理键 + text/named 重建逻辑键。测试：winit 24 + alacritty_kms 89 通过
> - **已知延后项**：
>   - 指针端到端（`EventSource` 无 pointer 接口，M3 已知延后至 M4/M6，需单独扩展）
>   - `RedrawRequested` 实机验证（winit `request_redraw` 为 no-op，依赖上层渲染器提交 page flip；渲染链路 M2 已验证 + M5 集成 alacritty 时验证）
> - **脚本增强**：`--hold KEYS` 参数支持按住序列（组合键测试，先全 down 再全 up）

### 里程碑 M5: alacritty 适配与条件编译

**目标**：在 alacritty 主项目中启用 DRM 后端，完成条件编译和平台适配。

**技术要点**：
- `alacritty/Cargo.toml`：新增 `drm` feature，声明 `alacritty_kms` 依赖，`winit/kms` feature
- `Cargo.toml`（workspace）：`[patch.crates-io] winit = { path = "forks/winit" }`
- `main.rs`：修改 `compile_error!` 放行 drm，添加 `Running on DRM/KMS` 日志
- `display/window.rs`：`get_platform_window()` 增加 `#[cfg(feature = "drm")]` 分支
- `display/mod.rs`：`Display::new()` 适配 KMS（`swap_buffers` → page flip，`set_visible` → no-op）
- `renderer/platform.rs`：`create_gl_display()` 确保 GBM handle 走 `DisplayApiPreference::Egl` 路径

**Headless 测试方案**：
1. **编译矩阵测试**：
   - `cargo check --features drm`（仅 DRM）
   - `cargo check --features x11`（仅 X11，确保不回归）
   - `cargo check --features wayland`（仅 Wayland，确保不回归）
   - `cargo check`（默认 wayland+x11，确保不回归）
2. **条件编译完备性测试**：静态分析 `#[cfg(feature = "drm")]` 代码块，确保所有 KMS 路径被正确隔离
3. **Display::new 逻辑测试**：mock glutin context/surface，验证 KMS 路径下 Display 初始化的控制流
4. **config 兼容性测试**：验证 DRM feature 下，`alacritty.toml` 中 window.position/size 等配置项被正确忽略或适配

> **M5 完成状态（2026-08-06，实机验证通过）**：
> - **编译矩阵**：`--no-default-features --features drm` / `x11` / `wayland` / 默认 全通过；workspace 全通过
> - **条件编译**：alacritty `drm` feature + `WindowExtKms`/`WindowAttributesExtKms`（winit `platform/kms.rs`），x11/wayland 零回归
> - **Display::new 适配**：`swap_buffers` → KMS present（`KmsWindowExt::present` → `lock_front_buffer → add_framebuffer → set_crtc/page_flip`，PresentContext 封装 DRM 细节）；`create_gl_display` 走 `DisplayApiPreference::Egl`（GBM handle）
> - **KMS 事件协议修复**（实机发现）：run_on_demand 补 `NewEvents(Init)`（alacritty 在 Init 时创建窗口）；`request_redraw` 用 `AtomicBool` flag 触发 `RedrawRequested`（替代 no-op）
> - **实机验证（kvm + virtio-gpu/virgl）**：alacritty DRM 完整运行——`Running on DRM/KMS`、EGL 1.5、virgl GL、1280x800、PTY 27x98、首帧 set_crtc + 持续 page flip；QEMU 画面显示终端界面，背景/前景/字体色完美
> - **键盘端到端**：ASCII 可打印字符/数字/大小写/标点/回车/空格/Tab 全部可输入；修复空格/Tab（seat 层 `keysym_is_character`，Space→`" "`、Tab→`"\t"`）；实现按键 autorepeat（`SeatEvent::Named` 携带 keycode + KMS 定时器合成 repeat，按住方向键连续移动）
> - **vim/nano 实测**：nano 完美；vim 初次启动空白是 lazyvim 安装插件（git clone）耗时，非渲染 bug，初始化完成后正常
> - **测试**：winit kms 30 + alacritty_kms 35；三后端 clippy 全零 error；fmt 零 diff
> - **issue_0803_m4 全部处理**（#1 clippy 清零 / #2 page flip 接入 / #3-#8 全部修复）

### 里程碑 M6: 系统集成与端到端验证

**目标**：在真实 VT 环境完成全链路集成，引入 libseat 实现 rootless，交付可用制品。

**技术要点**：
- libseat 集成：通过 `libseat-sys` 调用 `libseat_open_device("/dev/dri/card0")` 获取已提权的 fd
- VT 切换处理：监听 `SIGUSR1`/`SIGUSR2`（VT acquire/release），在 VT 切走时释放 DRM Master，切回时重新获取
- 渲染同步：alacritty 的 damage-based 重绘模型对接 DRM page flip（仅在终端内容变化时提交 flip）
- PTY 适配：确保 `tty::setup_env()` 设置 `TERM=alacritty` 和正确的 `COLS`/`LINES`
- 信号处理：Ctrl+C → SIGINT 转发到 PTY 子进程

> **M6 完成状态（2026-08-06，实机验证通过）**：
> - **issue_0803_m5 全部处理**：#1 input_test keypad 断言、#2 PresentContext 两个 P0（GBM buffer 提前释放 + framebuffer 泄漏，`current_fb` 持有 `(DrmFramebuffer, BufferObject)`）、#3 restore_crtc 保存 connectors、#4 Window::present cfg、#5 x11/wayland+drm 互斥、#6 非 root 输入（libseat 后验证）
> - **新需求 #7**：`[keyboard]` 配置节新增 `repeat_delay`（默认 500ms）/`repeat_interval`（默认 33ms），`EventLoopBuilderExtKms::with_autorepeat` 传参，非 drm 忽略
> - **libseat rootless**：`alacritty_kms::seat::SeatSession`（open_seat/open_device/dispatch），DrmDevice `open_with_fd` + `is_master` 改 AtomicBool，winit KMS 优先 libseat 打开 fallback root 直开
> - **VT 切换**：libseat enable/disable 回调驱动，disable → `PresentContext::suspend`（恢复 CRTC + 释放 master），enable → `resume`（重获 master + 首帧重做 set_crtc）；Ctrl+Alt+F1..F12 通过 XF86Switch_VT keysym 识别（参考 cage/wlroots seat.c），走 `libseat_switch_session` 或内核 `VT_ACTIVATE`；libseat 不可用时 SIGUSR1/2 信号兜底
> - **libseat rootless input**：`UdevInterface` 持 libseat，`open_restricted` 优先 `libseat_open_device`（evdev 授权 fd，摆脱 input 组依赖）；修复 libseat dispatch 崩溃（listener 泄漏生命周期）
> - **damage 同步**：移除 flip 完成的自动 RedrawRequested，渲染完全由 alacritty damage 驱动（实机：静止零渲染，内容变化才 flip）
> - **实机验证（用户实机 Radeon GPU）**：
>   - VT 切换：Ctrl+Alt+F1..F12 切换成功，X11 切回 alacritty 画面恢复 + 键盘可用
>   - 修复链路：VT 切回黑屏（resume 触发 redraw）→ 键盘失效（libinput suspend/resume + 设备重开）→ present EBUSY framebuffer 泄漏（错误路径显式 destroy + EBUSY 重绘）
> - **测试**：winit kms 32 + alacritty_kms 37（lib）+ 27（input_test）；三后端 clippy 全零；fmt 零 diff；编译矩阵全通过
> - **issue_0803_m5 #6 状态**：非 root 输入正常（libseat input）、VT 切换完整、present EBUSY 修复


**Headless 测试方案**：
1. **libseat 集成测试**：mock libseat 返回 fd，验证设备打开/关闭路径
2. **VT 信号处理测试**：mock `SIGUSR1`/`SIGUSR2` 信号，验证 DRM Master 释放/重新获取逻辑
3. **渲染同步逻辑测试**：mock DRM page flip 事件，验证仅在 damage 非空时提交 flip
4. **PTY 环境变量测试**：验证 `TERM`、`COLS`、`LINES` 在 KMS 模式下正确设置
5. **端到端集成测试（vkms + llvmpipe）**：
   - 加载 `vkms` 内核模块创建虚拟 DRM 设备
   - 设置 `LIBGL_ALWAYS_SOFTWARE=1` 启用 llvmpipe
   - 启动 alacritty DRM 二进制，通过 PTY 注入测试字符序列
   - 读取 GBM buffer 内容，验证字符是否正确渲染（像素级对比）
6. **交叉编译验证**：确保 `cargo build --features drm --release` 产出独立二进制

## 实施注意事项

### 性能
- **事件循环**：使用 mio（非 tokio）在 winit 后端内部，因为 winit 0.30 自身基于 mio。保持与 winit 现有架构一致，避免引入额外 runtime
- **渲染同步**：alacritty 是 damage-based 重绘，不是逐帧渲染。必须只在终端内容变化时提交 page flip，否则浪费 GPU 带宽。通过 `DamageTracker` 的 damage 列表决定是否提交
- **buffer 交换**：使用 GBM surface 的 queue 深度 = 2（双缓冲），避免三缓冲的延迟

### 日志
- 复用 alacritty 现有 `log` crate + `LOG_TARGET_*` 常量模式
- KMS 模块新增 `LOG_TARGET_KMS = "alacritty_kms"`
- DRM/GBM/EGL 初始化关键步骤用 `info!`，事件分发细节用 `debug!`
- 避免在每帧 page flip 事件中输出日志（高频率）

### 向后兼容性
- 所有 KMS 代码通过 `#[cfg(feature = "drm")]` 隔离，默认构建（`wayland + x11`）零影响
- `[patch.crates-io] winit` 仅在 `--features drm` 时激活（通过 `[target.'cfg(...)']` 条件 patch）
- 现有 `x11`/`wayland`/`macos`/`windows` 构建路径不受影响

### 风险控制
- **glutin rwh 路径未验证**：M2 是关键验证点。如果 glutin 0.32 不支持 GBM handle，需在 M4 引入最小 glutin patch（仅修改 EGL surface 创建路径）。M2 测试先行验证，降低后期返工风险
- **winit 0.30 API 复杂度**：`ActiveEventLoop`/`ApplicationHandler`/`WindowHandle` 接口比 winit 0.27 复杂得多。M4 需预留充足时间
- **软件渲染兼容性**：llvmpipe 不支持所有 GLES2 扩展（如 `GL_EXT_blend_func_extended`），测试时需验证 alacritty 的 Gles2Renderer fallback 逻辑

## 关键代码结构

### KMS 抽象 trait（用于 headless 测试 mock）

```rust
/// DRM 设备操作抽象，可在测试中 mock
pub trait DrmDeviceOps {
    type ResourceIter: Iterator<Item = ConnectorInfo>;
    
    /// 打开 DRM 设备并获取资源句柄
    fn open(&mut self, path: &str) -> Result<()>;
    
    /// 获取所有连接器信息
    fn connectors(&self) -> Self::ResourceIter;
    
    /// 获取可用的 CRTC
    fn crtcs(&self) -> impl Iterator<Item = CrtcInfo>;
    
    /// 绑定 connector → crtc 并设置模式
    fn set_mode(&mut self, connector: ConnectorInfo, crtc: CrtcInfo, mode: ModeInfo) -> Result<()>;
    
    /// 提交 page flip 请求
    fn page_flip(&mut self, crtc: CrtcInfo, fb: FramebufferInfo) -> Result<()>;
    
    /// 读取并分发 DRM 事件（page flip complete / vblank）
    fn poll_events(&mut self) -> impl Iterator<Item = DrmEvent>;
}

/// xkbcommon 状态机封装
pub struct XkbState {
    state: xkb::State,
}

impl XkbState {
    pub fn new(keymap: &xkb::Keymap) -> Self { ... }
    
    /// 处理 libinput 按键事件，更新修饰键状态
    pub fn update_key(&mut self, scan_code: u32, direction: KeyDirection) { ... }
    
    /// 获取按键的 UTF8 文本（普通字符键）
    pub fn key_utf8(&self, scan_code: u32) -> String { ... }
    
    /// 获取按键的 Keysym（控制键/功能键）
    pub fn key_keysym(&self, scan_code: u32) -> Keysym { ... }
    
    /// 检查指定修饰键是否激活
    pub fn is_modifier_active(&self, mod_name: &str) -> bool { ... }
}

/// winit KMS 后端的 RawWindowHandle 返回
/// 这是让 glutin EGL 路径工作的关键
impl HasWindowHandle for KmsWindow {
    fn window_handle(&self) -> Result<WindowHandle> {
        // 返回 GBM surface 指针，glutin 会据此调用
        // eglCreatePlatformWindowSurface(display, config, gbm_surface_ptr, ...)
        let mut handle = GbmWindowHandle::new(self.gbm_surface.as_ptr());
        Ok(unsafe { WindowHandle::borrow_raw(handle.into()) })
    }
}

impl HasDisplayHandle for KmsEventLoop {
    fn display_handle(&self) -> Result<DisplayHandle> {
        // 返回 GBM device 指针，glutin 会据此调用
        // eglGetPlatformDisplay(EGL_PLATFORM_GBM_KHR, gbm_device_ptr, ...)
        let mut handle = GbmDisplayHandle::new(self.gbm_device.as_ptr());
        Ok(unsafe { DisplayHandle::borrow_raw(handle.into()) })
    }
}
```


## Agent Extensions

### Skill
- **cnb-code-commit**
  - Purpose: 在每个里程碑开发任务完成后，提交代码并创建 PR 以供代码评审
  - Expected outcome: 每个里程碑产出独立 PR，包含完整代码变更和测试，通过 CI 编译和 headless 测试验证

### SubAgent
- **code-explorer**
  - Purpose: 在 M4（winit KMS 后端集成）阶段，需要深入探索 winit 0.30.9 的 `platform_impl` 内部结构，了解 EventLoop/Window/ApplicationHandler 的完整 trait 签名和实现要求
  - Expected outcome: 产出 winit 0.30 后端实现的精确接口清单，指导 KMS 后端的 trait 实现不遗漏任何必需方法

## TODOS

- [x] M1: 实现 KMS 设备抽象层 - 封装 DRM device/connector/crtc/framebuffer 和 GBM device/surface，定义 DrmDeviceOps/GbmSurfaceOps trait（alacritty_kms/src/kms/ + gbm/ + traits.rs），约 300 行（2026-08-03 分支 drm_0803_m1，提交 6fde0c60）
- [x] M1: 实现 DRM page flip 请求与 VBlank 事件处理逻辑（alacritty_kms/src/kms/page_flip.rs），约 250 行（同上）
- [x] M1: 编写 headless 测试 - mock trait 验证 connector 选择/CRTC 绑定/buffer 生命周期（alacritty_kms/tests/），约 300 行（27 测试通过，vkms 集成测试因容器无内核模块延后）
- [x] M2: 实现 EGL display/surface/context 创建 - 从 GBM 指针初始化 EGL（alacritty_kms/src/egl/），约 280 行（2026-08-03 分支 drm_0803_m2，提交 10eff4ce）
- [x] M2: 验证 glutin rwh 路径 - 构造 GBM RawDisplayHandle/RawWindowHandle（alacritty_kms/tests/glutin_rwh_test.rs），glatin 0.32.3 已确认原生支持 RawDisplayHandle::Gbm → EGL_PLATFORM_GBM_KHR；完整 runtime 验证待 M6 真实硬件
- [x] M2: 编写 headless 测试 - llvmpipe 软件渲染下创建 EGL context + glClear + 像素验证（egl_context_test.rs 10 测试，Surfaceless 平台 + pbuffer；glutin 路径集成测试 5 个），约 300 行
- [x] M2: 实机测试 - kvm 虚拟机（virtio-gpu）验证 GBM+EGL+GLES2 全链路（alacritty_kms/examples/kms_egl_demo.rs，2026-08-04 分支 drm_0803_m2）
  - 实测结果：GBM device(backend=drm) → XRGB8888 surface → EGL display(Mesa 1.5) → config 匹配(native visual id) → GLES2 context → glClear → 像素验证通过 → PPM 落盘 → eglSwapBuffers → drmModeSetCrtc → 屏幕显示 5s → CRTC 恢复，退出码 0
  - 颜色验证：绿 (0,255,0) 与红 (255,0,0) 两轮均通过，100% 像素匹配，确认 RGB 通道序正确（非 BGR）
  - 产物：transfer/kms_egl_demo_result.ppm（绿）+ transfer/kms_egl_demo_red.ppm（红，1280x800）
  - 新增 GbmDevice::create_surface_with_format（多格式回退，规避 virtio-gpu 格式限制）+ EglDisplay::choose_config_matching（按 native visual id 匹配 config）
  - 说明：libEGL 运行时动态加载（khronos-egl dynamic），kvm 无需装额外包；screendump 因 virtio-vga-gl 无 CPU framebuffer 不可用，spice tcp 亦不支持硬件加速（qemu 观测乱码），采用程序内 glReadPixels + PPM 验证
- [x] M3: 实现 xkbcommon keymap 加载与 state 状态机 - 扫描码转码 + 修饰键管理（alacritty_kms/src/xkb/），约 250 行（2026-08-04）
- [x] M3: 实现 libinput 上下文 + seat 绑定 + 事件分发 + Keysym→NamedKey 映射（alacritty_kms/src/input/），约 300 行（同上）
- [x] M3: 编写 headless 测试 - xkbcommon 纯内存转码测试（Shift/Ctrl/方向键/Backspace）+ libinput mock 事件分发测试，约 300 行（lib 34 + input_test 23 = 57 测试通过）
- [ ] M3: pointer/touch 输入未实现 - 延后至 M4/M6（`input::pointer` 虚拟鼠标依赖 winit 后端坐标映射，KMS 无系统鼠标；touch 暂不支持）。libinput 的 pointer/touch 事件已在 `keyboard_events` 中过滤忽略，不影响键盘链路
- [x] M4: 探索 winit 0.30 platform_impl 结构（code-explorer 产出接口清单，见 PLAN.md 目录结构注 + gemini.md），并验证 QEMU 输入注入链路（virsh input-send-event → kvm evdev → libinput，2026-08-04 实测 KEY_A/KEY_ENTER/ABS 坐标字节级确认）
- [x] M4: 搭建 winit fork（winit_drm/）：build.rs cfg_aliases 新增 kms_platform + Cargo.toml kms feature + platform_impl/mod.rs 路由（2026-08-04 分支 drm_0803_m4，提交 be2e8e96）
- [x] M4: 实现 KMS EventLoop - poll 驱动 DRM fd + libinput fd 多路复用（winit_drm/src/platform_impl/linux/linux_kms/event_loop.rs，提交 b25fe0b8）
- [x] M4: 实现 KMS Window - 全屏 GBM surface + RawDisplayHandle/RawWindowHandle 返回 GBM 指针（winit_drm/src/platform_impl/linux/linux_kms/window.rs + raw_handle.rs，提交 be2e8e96）
- [x] M4: 实现 KMS 事件桥接 - libinput→xkb→winit WindowEvent 转换 + MonitorHandle（winit_drm/src/platform_impl/linux/linux_kms/input.rs + monitor.rs，提交 be2e8e96 + b25fe0b8）
- [x] M4: 编写 headless 测试 - EventLoop mock 事件分发 + RawHandle 类型验证 + 事件转换完备性测试（winit kms lib 23 测试 + alacritty_kms 89 测试，提交 b25fe0b8）
- [x] M4: KVM 实机测试准备 - kms_m4_test 示例 + scripts/kvm_m4_test.sh（提交 10eb88c8，二进制 release 构建成功；实机执行待运行脚本）
- [x] M4: 顺带修复 - issue_0803_m2 记录的 P0（DrmDevice O_NONBLOCK 非阻塞 receive_events）+ issue_0803_m2/m3 全部修复（提交 bdfa82a7）
- [x] M4: KVM 实机测试执行 - 运行 scripts/kvm_m4_test.sh，验证冒烟/键盘/方向键/修饰键端到端 + RawHandle Gbm 断言（2026-08-06 全通过，含 Ctrl+C 组合键；顺带修复 Release 逻辑键重建 bug）
- [x] M5: 配置 Cargo.toml drm feature + workspace patch + 条件编译放行（Cargo.toml + alacritty/Cargo.toml + main.rs）— 2026-08-06 完成（提交 a1b0604b）
- [x] M5: 适配 alacritty 平台代码 - window.rs get_platform_window drm 分支 + mod.rs Display::new KMS 适配 + platform.rs EGL 路径 + KmsWindowExt::present page flip — 2026-08-06 完成（提交 ca4c6f11）
- [x] M5: 编写编译矩阵测试 - 验证 drm/x11/wayland/default 四种 feature 组合编译通过 + KMS 事件协议修复 + 实机验证 — 2026-08-06 完成（提交 81224156/2bd6b003，kvm 实机渲染+键盘端到端通过）
- [ ] M5: 编写自动化 headless 测试套件（Display::new mock + config 兼容性）— 部分完成，可延后至 M6
- [x] M6: 集成 libseat 实现 rootless + VT 信号处理（libseat enable/disable 回调 + SIGUSR1/2 信号 + XF86Switch_VT keysym + kernel VT_ACTIVATE）— 2026-08-06 完成（实机验证：Ctrl+Alt+F1..F12 切换 + 画面恢复 + 键盘可用）
- [x] M6: 对接 alacritty damage 重绘与 DRM page flip 同步 - 仅在 damage 非空时提交 flip — 2026-08-06 完成（实机静止零刷新/输入刷新）
- [ ] M6: 编写端到端集成测试 - vkms + llvmpipe 下启动 alacritty + PTY 注入字符 + GBM buffer 像素验证，约 300 行（可延后）
- [x] M6: 系统集成与制品验证 - cargo build --features drm --release 产出独立二进制 + 全链路人工确认 — 2026-08-06 完成（实机 Radeon GPU 全链路验证）

## 回归修复阶段（M6 后，drm_0803 分支）

> 里程碑交付后的实机回归发现与修复，每个对应独立 commit + issue 归档。

- [x] R1: 非黑背景画面撕裂 — page flip 完成前旧 buffer 被 GBM 提前回收（pending_release 队列，flip 完成才释放；read_drm_flip 锁外调 complete_flip 防死锁）— 提交 04b1696f，实机验证撕裂消失
- [x] R2: X11 桌面误入 DRM 版破坏会话 — auto 后端选择检测到 `DISPLAY`/`WAYLAND_DISPLAY` 时拒绝启动（不 acquire_master）— 提交 86e3a35e，纯 VT 不受影响
- [x] R3: 光标空心方块 — KMS 未派发 `Focused(true)`（`focused_sent` 一次性派发，KMS 单窗口恒聚焦）— 提交 a7a59b4f，实机光标正常
- [x] R4: 键盘语义对齐 X11 — logical_key 用基础字符（R4a，提交 106d05b8）；Space/Tab 走 Named + ModifiersChanged 交错派发 + keysym_to_named 补齐 197 条（R4b，提交 c3077446，含 issue_0803_kms_xkb_alignment）— kvm 实测 Ctrl+Shift+Space 激活 vi 模式
- [x] R5: KMS 内存剪贴板 — MemoryClipboardContext（单字符串）替代 NopClipboard，Selection 回退主 Clipboard — 提交 a89afb3f（含 issue_0803_kms_clipboard），实机 vi 复制→Ctrl+Shift+V 粘贴链路跑通
- [ ] M6 遗留: vkms + llvmpipe 端到端像素验证（同前，仍可延后）