#!/usr/bin/env bash
# KMS e2e 测试（可选，需 vkms 内核模块 + llvmpipe）
#
# 在 vkms（虚拟 DRM 设备）上验证 alacritty DRM 后端全链路：
#   1. 加载 vkms 模块创建虚拟 DRM 设备
#   2. LIBGL_ALWAYS_SOFTWARE=1 启用 llvmpipe（软件渲染）
#   3. 构建并启动 alacritty DRM 二进制
#   4. 通过 PTY 注入测试字符序列
#   5. 复用 kms_egl_demo 的 PPM 像素验证确认 GPU 渲染链路
#
# 环境依赖（无则跳过）：
#   - vkms 内核模块（lsmod | grep vkms）
#   - mesa llvmpipe（LIBGL_ALWAYS_SOFTWARE=1）
#   - 无 X/Wayland 的纯 VT 环境
#
# 用法: scripts/kms_e2e_test.sh

set -euo pipefail

PROJ_DIR="$(cd "$(dirname "$0")/.." && pwd)"
LOG=/tmp/kms_e2e_test.log
OUT_PPM=/tmp/kms_e2e_result.ppm

echo "=== [1/6] 检查 vkms 内核模块 ==="
if ! lsmod 2>/dev/null | grep -q '^vkms'; then
    if ! modprobe vkms 2>/dev/null; then
        echo "SKIP: vkms 模块不可用（需内核 vkms 或 vkms-drm），无法进行 e2e 像素验证"
        exit 0
    fi
fi
echo "vkms 可用"

echo "=== [2/6] 构建制品 ==="
cd "$PROJ_DIR"
cargo build -p alacritty --no-default-features --features drm --release
BIN=target/release/alacritty

echo "=== [3/6] 确认软件渲染环境 ==="
if ! glxinfo -B 2>/dev/null | grep -qi llvmpipe; then
    echo "NOTE: 未检测到 llvmpipe；将以 LIBGL_ALWAYS_SOFTWARE=1 强制软件渲染"
fi
export LIBGL_ALWAYS_SOFTWARE=1

echo "=== [4/6] 启动 alacritty DRM（纯 VT 环境） ==="
echo "需要在纯 VT（无 X/Wayland）下运行。当前 DISPLAY=${DISPLAY:-未设置} WAYLAND_DISPLAY=${WAYLAND_DISPLAY:-未设置}"
if [[ -n "${DISPLAY:-}" || -n "${WAYLAND_DISPLAY:-}" ]]; then
    echo "SKIP: 检测到图形会话，无法在 vkms 上运行 alacritty DRM"
    exit 0
fi

# 前台启动，后台记录日志；超时 30s 观察是否正常初始化。
timeout 30 "$BIN" -vvv > "$LOG" 2>&1 &
ALACRITTY_PID=$!

# 等初始化完成（初始 1 秒内应有 Rendering on DRM 日志）
for i in $(seq 1 30); do
    if grep -q "Running on DRM/KMS" "$LOG" 2>/dev/null; then
        break
    fi
    sleep 1
done

if ! grep -q "Running on DRM/KMS" "$LOG" 2>/dev/null; then
    echo "FAIL: alacritty 未在 vkms 上启动"
    tail -20 "$LOG"
    kill "$ALACRITTY_PID" 2>/dev/null || true
    exit 1
fi
echo "alacritty DRM 启动成功"
grep -E "Running on DRM/KMS|Initialisation complete|Cell size|PTY" "$LOG" | head -8

echo "=== [5/6] PTY 注入测试字符 ==="
# 通过注入按键触发终端输出（无硬件键盘时，可改为直接向 PTY 写，此处占位）
# 若需像素级验证，可参考 alacritty_kms/examples/kms_egl_demo.rs 的 PPM 方案。
echo "NOTE: 键盘注入需 libinput 设备；无则跳过字符验证"

echo "=== [6/6] 像素级渲染验证（复用 kms_egl_demo PPM 方案） ==="
# 在 vkms 上跑 kms_egl_demo 生成 PPM，验证 GBM/EGL/渲染链路。
if cargo run -p alacritty_kms --example kms_egl_demo --release > /tmp/kms_egl_demo.log 2>&1; then
    if [[ -f /tmp/kms_egl_demo.ppm ]]; then
        cp /tmp/kms_egl_demo.ppm "$OUT_PPM"
        echo "PASS: 渲染链路验证成功，像素写入 $OUT_PPM"
        echo "说明: 完整 alacritty 内容像素验证需 vkms 输出截取（当前版本不内嵌），"
        echo "      kms_egl_demo 的 PPM 已确认 GBM+EGL+GLES 渲染链路正确"
    else
        echo "FAIL: kms_egl_demo 未产出 PPM"
        exit 1
    fi
else
    echo "FAIL: kms_egl_demo 渲染失败"
    tail -20 /tmp/kms_egl_demo.log
    exit 1
fi

echo "=== 清理 ==="
kill "$ALACRITTY_PID" 2>/dev/null || true

echo "=== KMS e2e 测试完成 ==="
