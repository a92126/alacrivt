#!/usr/bin/env bash
# check_fork_diff.sh — 校验 winit_drm fork 与上游 winit 的分叉面
#
# 目的：确保 fork 相对上游的差异严格落在"已知白名单"内，防止：
#   - 意外修改了非白名单文件（merge 误操作、手滑改动）
#   - 上游升级后丢失了关键文件（src 下任何上游文件缺失都会报警）
#   - 新增了未登记的文件/目录
# 任何"意外差异"都会打印并返回非零退出码。
#
# 用法:
#   scripts/check_fork_diff.sh                 # 用默认 SSH 地址拉取默认 tag 对比
#   scripts/check_fork_diff.sh --tag v0.31.0   # 对比新版本 tag
#   scripts/check_fork_diff.sh --dir /path/to/winit  # 对比本地已存在的上游 checkout
#   scripts/check_fork_diff.sh --repo git@github.com:rust-windowing/winit.git
#
# 升级 winit 后：若白名单需要更新（新增/移除分叉文件），更新下方两个数组即可。

set -euo pipefail

PROJ_DIR="$(cd "$(dirname "$0")/.." && pwd)"
FORK_DIR="$PROJ_DIR/winit_drm"
WORK_DIR="${TMPDIR:-/tmp}/winit-fork-check"
DEFAULT_TAG="v0.30.13"
UPSTREAM_REPO="git@github.com:rust-windowing/winit.git"

UPSTREAM_DIR=""
TAG="$DEFAULT_TAG"
REPO="$UPSTREAM_REPO"

# ---------- 白名单：相对 winit_drm 的路径 ----------

# 相对上游被修改的文件（含原因见 DRM_MAINTENANCE.md 第 3 节）
MODIFIED_WHITELIST=(
    "build.rs"
    "Cargo.toml"
    "src/cursor.rs"
    "src/event.rs"
    "src/event_loop.rs"
    "src/platform/mod.rs"
    "src/platform/startup_notify.rs"
    "src/platform_impl/mod.rs"
    "src/platform_impl/linux/mod.rs"
    "src/platform_impl/linux/common/mod.rs"
    "src/platform_impl/linux/common/xkb/mod.rs"
    "src/platform_impl/linux/common/xkb/keymap.rs"
)

# fork 新增的文件/目录（上游没有）
NEW_WHITELIST=(
    "Cargo.toml.orig"
    "examples/kms_m4_test.rs"
    "src/platform/kms.rs"
    "src/platform_impl/linux/common/scancode.rs"
    "src/platform_impl/linux/linux_kms"
)

# ---------- 参数解析 ----------
while [[ $# -gt 0 ]]; do
    case "$1" in
        --dir)
            UPSTREAM_DIR="$2"
            shift 2
            ;;
        --tag)
            TAG="$2"
            shift 2
            ;;
        --repo)
            REPO="$2"
            shift 2
            ;;
        -h|--help)
            grep '^#' "$0" | head -20
            exit 0
            ;;
        *)
            echo "unknown arg: $1 (see --help)" >&2
            exit 1
            ;;
    esac
done

# ---------- 解析 diff ----------
# 返回: "modified|new|missing" 三类，按路径
parse_diff() {
    local upstream="$1"
    # 注意: `|| true` 必须放在子 shell 内，否则 `diff ... || true | while`
    # 会因优先级把 while 绑到 true 上，diff 输出进不了管道。
    ( diff -rq --exclude=.git "$upstream" "$FORK_DIR" 2>/dev/null || true ) |
        while IFS= read -r line; do
            if [[ "$line" == Files\ * ]]; then
                # Files A and B differ
                local a="${line#Files }"
                a="${a%% and *}"
                local b="${line##* and }"
                b="${b%% differ}"
                local rel="${b#"$FORK_DIR"/}"
                echo "modified|$rel"
            elif [[ "$line" == Only\ in\ "$FORK_DIR"* ]]; then
                local rest="${line#Only in }"
                local dir="${rest%%: *}"
                local name="${rest##*: }"
                dir="${dir#"$FORK_DIR"}"
                echo "new|${dir#/}/$name"
            elif [[ "$line" == Only\ in\ "$upstream"* ]]; then
                local rest="${line#Only in }"
                local dir="${rest%%: *}"
                local name="${rest##*: }"
                dir="${dir#"$upstream"}"
                echo "missing|${dir#/}/$name"
            fi
        done
}

# ---------- 主流程 ----------
echo "=== winit fork 分叉面检查 ==="
echo "fork 目录: $FORK_DIR"

# 1. 准备上游源码
if [[ -n "$UPSTREAM_DIR" ]]; then
    if [[ ! -f "$UPSTREAM_DIR/build.rs" || ! -f "$UPSTREAM_DIR/Cargo.toml" ]]; then
        echo "ERROR: $UPSTREAM_DIR 不是有效的 winit 源码目录" >&2
        exit 1
    fi
    UPSTREAM="$UPSTREAM_DIR"
    echo "上游: $UPSTREAM (本地目录)"
else
    UPSTREAM="$WORK_DIR/upstream-$TAG"
    if [[ ! -d "$UPSTREAM" ]]; then
        mkdir -p "$WORK_DIR"
        echo "拉取上游 winit $TAG ..."
        git clone --depth 1 --branch "$TAG" "$REPO" "$UPSTREAM" 2>&1 || {
            echo "ERROR: 拉取失败（检查网络或 --repo）。可用 --dir 指向本地 checkout。" >&2
            exit 1
        }
    fi
    echo "上游: $UPSTREAM ($TAG)"
fi

# 2. 分类
MODIFIED_OK=0; MODIFIED_UNEXPECTED=0
NEW_OK=0; NEW_UNEXPECTED=0
MISSING=0
META_NOT_VENDORED=0
UNEXPECTED=()

while IFS='|' read -r kind rel; do
    [[ -z "$rel" ]] && continue
    # 规整路径（diff 输出 linux_kms 目录时带斜杠前缀）
    rel="${rel#/}"

    case "$kind" in
        modified)
            if printf '%s\n' "${MODIFIED_WHITELIST[@]}" | grep -qx "$rel"; then
                MODIFIED_OK=$((MODIFIED_OK + 1))
            else
                MODIFIED_UNEXPECTED=$((MODIFIED_UNEXPECTED + 1))
                UNEXPECTED+=("modified: $rel")
            fi
            ;;
        new)
            # 白名单目录前缀匹配（如 linux_kms/ 下所有新文件）
            local_ok=0
            for w in "${NEW_WHITELIST[@]}"; do
                if [[ "$rel" == "$w" || "$rel" == "$w"/* ]]; then
                    local_ok=1
                    break
                fi
            done
            if [[ $local_ok -eq 1 ]]; then
                NEW_OK=$((NEW_OK + 1))
            else
                NEW_UNEXPECTED=$((NEW_UNEXPECTED + 1))
                UNEXPECTED+=("new: $rel")
            fi
            ;;
        missing)
            # 仅 src/ 下的上游文件缺失是致命问题（破坏编译）；顶层元文件/dpi 属有意不 vendored
            if [[ "$rel" == src/* ]]; then
                MISSING=$((MISSING + 1))
                UNEXPECTED+=("missing (upstream src file not in fork): $rel")
            else
                META_NOT_VENDORED=$((META_NOT_VENDORED + 1))
            fi
            ;;
    esac
done < <(parse_diff "$UPSTREAM")

# 3. 汇总
echo ""
echo "=== 结果 ==="
echo "  白名单内已修改文件: $MODIFIED_OK"
echo "  白名单内新增文件:   $NEW_OK"
echo "  上游未 vendored 元文件: $META_NOT_VENDORED (有意排除，见 DRM_MAINTENANCE.md)"
if [[ ${#UNEXPECTED[@]} -eq 0 ]]; then
    echo "  OK: fork 分叉面与白名单一致 ✓"
    exit 0
else
    echo "  意外差异 (${#UNEXPECTED[@]} 项):"
    for u in "${UNEXPECTED[@]}"; do
        echo "    ✗ $u"
    done
    echo ""
    echo "处理建议:"
    echo "  - 若为有意改动: 更新本脚本顶部的 MODIFIED_WHITELIST / NEW_WHITELIST，并同步 DRM_MAINTENANCE.md 第 3 节"
    echo "  - 若为意外改动/合并残留: 对照上游修复，保持白名单不变"
    exit 1
fi
