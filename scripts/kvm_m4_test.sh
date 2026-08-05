#!/usr/bin/env bash
# KVM M4 实机测试脚本
#
# 流程:
#   1. 在 drmtty 容器内构建 kms_m4_test (release)
#   2. 复制到宿主 transfer/ 目录
#   3. scp 到 kvm:/tmp/
#   4. kvm chvt 1 + 后台运行测试程序
#   5. 宿主 virsh input-send-event 注入按键序列
#   6. 收集 kvm stdout, 断言 PASS/FAIL
#
# 用法:
#   scripts/kvm_m4_test.sh [--inject KEYS] [--timeout-ms N] [--expected-keys N]
#
# KEYS: 空格分隔的 qcode 列表 (如 "h e l l o ret")

set -euo pipefail

PROJ_DIR="$(cd "$(dirname "$0")/.." && pwd)"
VM="debian"
KVM_BIN="/tmp/kms_m4_test"
TRANSFER="$PROJ_DIR/transfer"
LOGDIR="/tmp"
LOG="$LOGDIR/kms_m4_run.log"

# 默认注入 "hi<enter>"
DEFAULT_KEYS=(h i ret)
INJECT_KEYS=("${DEFAULT_KEYS[@]}")
# 按住序列（组合键）：先 down 全部，再 up 全部，如 "ctrl c"
HOLD_KEYS=()
TIMEOUT_MS=15000
EXPECTED_KEYS=0

while [[ $# -gt 0 ]]; do
    case "$1" in
        --inject)
            shift
            INJECT_KEYS=($1)
            ;;
        --hold)
            shift
            HOLD_KEYS=($1)
            ;;
        --timeout-ms)
            shift
            TIMEOUT_MS=$1
            ;;
        --expected-keys)
            shift
            EXPECTED_KEYS=$1
            ;;
        *)
            echo "unknown arg: $1"
            exit 1
            ;;
    esac
    shift
done

echo "=== [1/6] 在 drmtty 构建 kms_m4_test ==="
podman exec -w /proj drmtty bash -c \
    "cargo build -p winit --no-default-features --features kms --example kms_m4_test --release 2>&1 | tail -1"

echo "=== [2/6] 复制二进制到 transfer/ ==="
mkdir -p "$TRANSFER"
podman exec -w /proj drmtty bash -c \
    "cp target/release/examples/kms_m4_test /proj/transfer/kms_m4_test"

echo "=== [3/6] scp 到 kvm ==="
scp -q "$TRANSFER/kms_m4_test" "kvm:$KVM_BIN"

echo "=== [4/6] kvm 启动测试程序 ==="
ssh kvm "pkill -x kms_m4_test 2>/dev/null || true; chvt 1; rm -f $LOG; \
    KMS_M4_TIMEOUT_MS=$TIMEOUT_MS KMS_M4_EXPECTED_KEYS=$EXPECTED_KEYS \
    nohup $KVM_BIN > $LOG 2>&1 < /dev/null & echo started"

# 等待事件循环初始化
sleep 2

echo "=== [5/6] 宿主注入按键序列: ${INJECT_KEYS[*]} ${HOLD_KEYS:+[hold ${HOLD_KEYS[*]}]} ==="
inject() {
    local key="$1" down="$2"
    virsh qemu-monitor-command "$VM" "{\"execute\":\"input-send-event\",\"arguments\":{\"events\":[{\"type\":\"key\",\"data\":{\"down\":$down,\"key\":{\"type\":\"qcode\",\"data\":\"$key\"}}}]}}" > /dev/null
}
for key in "${INJECT_KEYS[@]}"; do
    inject "$key" true
    inject "$key" false
    sleep 0.2
done
if [[ ${#HOLD_KEYS[@]} -gt 0 ]]; then
    for key in "${HOLD_KEYS[@]}"; do
        inject "$key" true
        sleep 0.1
    done
    sleep 0.3
    for key in "${HOLD_KEYS[@]}"; do
        inject "$key" false
        sleep 0.1
    done
fi

echo "=== [6/6] 收集结果 ==="
# 等待程序超时/退出
sleep 3
ssh kvm "cat $LOG"

echo "=== 断言 ==="
if ssh kvm "grep -q 'KMS_M4 OK event_loop created' $LOG" \
    && ssh kvm "grep -q 'KMS_M4 OK window created' $LOG" \
    && ssh kvm "grep -q 'window_handle=Gbm' $LOG" \
    && ssh kvm "grep -q 'display_handle=Gbm' $LOG"; then
    echo "KMS_M4 PASS (event_loop/window/raw_handle)"
    # 注入过按键时额外断言 KEY 事件
    if [[ $EXPECTED_KEYS -gt 0 ]]; then
        seen=$(ssh kvm "grep -c 'KMS_M4 KEY' $LOG" || true)
        if [[ $seen -ge $EXPECTED_KEYS ]]; then
            echo "KMS_M4 PASS (received $seen keys >= expected $EXPECTED_KEYS)"
            exit 0
        else
            echo "KMS_M4 FAIL (expected $EXPECTED_KEYS keys, got $seen)"
            exit 1
        fi
    fi
    exit 0
else
    echo "KMS_M4 FAIL"
    exit 1
fi
