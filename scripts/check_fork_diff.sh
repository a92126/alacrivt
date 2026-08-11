#!/usr/bin/env bash
# check_fork_diff.sh — 校验 winit_drm fork 与上游 winit 的分叉面 + alacritty 主项目 DRM 改动清单
#
# 目的：确保分叉相对上游的差异严格落在"已知白名单"内，防止：
#   - 意外修改了非白名单文件（merge 误操作、手滑改动）
#   - 上游升级后丢失了关键文件（src 下任何上游文件缺失都会报警）
#   - 新增了未登记的文件/目录
# 任何"意外差异"都会打印并返回非零退出码。
#
# 用法:
#   scripts/check_fork_diff.sh                 # 用默认 SSH 地址拉取默认 tag 对比 winit
#   scripts/check_fork_diff.sh --tag v0.31.0   # 对比新版本 tag
#   scripts/check_fork_diff.sh --dir /path/to/winit  # 对比本地已存在的上游 winit checkout
#   scripts/check_fork_diff.sh --repo git@github.com:rust-windowing/winit.git
#   scripts/check_fork_diff.sh --alacritty-upstream /path/to/alacritty  # 额外核对 alacritty 主项目 DRM 改动清单
#
# 升级 winit 后：若白名单需要更新（新增/移除分叉文件），更新下方两个数组即可。
# 上游 alacritty 合并后：运行 --alacritty-upstream 核对 §3.2 清单（新增 DRM 改动文件时同步下方 ALACRITTY_MODIFIED_WHITELIST 与 DRM_MAINTENANCE.md 第 3.2 节）。

set -euo pipefail

PROJ_DIR="$(cd "$(dirname "$0")/.." && pwd)"
FORK_DIR="$PROJ_DIR/winit_drm"
WORK_DIR="${TMPDIR:-/tmp}/winit-fork-check"
DEFAULT_TAG="v0.30.13"
UPSTREAM_REPO="git@github.com:rust-windowing/winit.git"

UPSTREAM_DIR=""
TAG="$DEFAULT_TAG"
REPO="$UPSTREAM_REPO"
# 上游 alacritty 源码目录（workspace 根）；提供时额外核对 alacritty 主项目 DRM 改动清单
ALACRITTY_UPSTREAM=""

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

# ---------- 白名单：alacritty 主项目 DRM 改动（相对仓库根） ----------

# 相对上游 alacritty 被修改的文件（含原因见 DRM_MAINTENANCE.md 第 3.2 节）
ALACRITTY_MODIFIED_WHITELIST=(
    "alacritty/Cargo.toml"
    "alacritty/src/main.rs"
    "alacritty/src/clipboard.rs"
    "alacritty/src/config/ui_config.rs"
    "alacritty/src/display/mod.rs"
    "alacritty/src/display/window.rs"
    "alacritty/src/event.rs"
)
# 注：仓库根 Cargo.lock 随依赖变动，不设白名单（属 workspace 级，上游/依赖升级都会改）。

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
        --alacritty-upstream)
            ALACRITTY_UPSTREAM="$2"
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

# ---------- alacritty 主项目分叉面检查 ----------
# 核对 alacritty/ 相对上游的改动严格落在 ALACRITTY_MODIFIED_WHITELIST 内。
# 返回 0=一致, 1=有意外差异, 2=上游目录无效。
check_alacritty() {
    local upstream="$1"
    if [[ ! -f "$upstream/alacritty/Cargo.toml" ]]; then
        echo "ERROR: $upstream 不是有效的 alacritty 源码目录（缺少 alacritty/Cargo.toml）" >&2
        return 2
    fi

    echo "=== alacritty 分叉面检查（上游: $upstream） ==="
    local unexpected=()

    while IFS='|' read -r kind rel; do
        [[ -z "$rel" ]] && continue
        rel="${rel#/}"
        case "$kind" in
            modified)
                if printf '%s\n' "${ALACRITTY_MODIFIED_WHITELIST[@]}" | grep -qx "$rel"; then
                    echo "  ✓ 白名单内修改: $rel"
                else
                    unexpected+=("modified: $rel")
                fi
                ;;
            new)
                unexpected+=("new (未登记): $rel")
                ;;
            missing)
                unexpected+=("missing (上游文件缺失): $rel")
                ;;
        esac
    done < <( ( diff -rq --exclude=.git "$upstream/alacritty" "$PROJ_DIR/alacritty" 2>/dev/null || true ) |
        while IFS= read -r line; do
            # 统一产出相对仓库根、带 alacritty/ 前缀的路径，与白名单一致
            if [[ "$line" == Files\ * ]]; then
                local b="${line##* and }"
                b="${b%% differ}"
                echo "modified|${b#"$PROJ_DIR"/}"
            elif [[ "$line" == Only\ in\ "$PROJ_DIR/alacritty"* ]]; then
                local rest="${line#Only in }"
                local dir="${rest%%: *}"
                local name="${rest##*: }"
                dir="${dir#"$PROJ_DIR"/}"
                echo "new|${dir}/$name"
            elif [[ "$line" == Only\ in\ "$upstream/alacritty"* ]]; then
                local rest="${line#Only in }"
                local dir="${rest%%: *}"
                local name="${rest##*: }"
                dir="${dir#"$upstream"/}"
                echo "missing|${dir}/$name"
            fi
        done )

    if [[ ${#unexpected[@]} -eq 0 ]]; then
        echo "  OK: alacritty/ 分叉面与白名单一致 ✓"
        return 0
    else
        echo "  意外差异 (${#unexpected[@]} 项，不在 ALACRITTY_MODIFIED_WHITELIST):"
        for u in "${unexpected[@]}"; do
            echo "    ✗ $u"
        done
        return 1
    fi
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

# 3. 汇总（winit）
echo ""
echo "=== winit 结果 ==="
echo "  白名单内已修改文件: $MODIFIED_OK"
echo "  白名单内新增文件:   $NEW_OK"
echo "  上游未 vendored 元文件: $META_NOT_VENDORED (有意排除，见 DRM_MAINTENANCE.md)"
if [[ ${#UNEXPECTED[@]} -eq 0 ]]; then
    echo "  OK: winit fork 分叉面与白名单一致 ✓"
    WINIT_OK=1
else
    echo "  意外差异 (${#UNEXPECTED[@]} 项):"
    for u in "${UNEXPECTED[@]}"; do
        echo "    ✗ $u"
    done
    WINIT_OK=0
fi

# 4. alacritty 分叉面检查（可选，需提供上游 alacritty 目录）
echo ""
ALACRITTY_OK=1
if [[ -n "$ALACRITTY_UPSTREAM" ]]; then
    if ! check_alacritty "$ALACRITTY_UPSTREAM"; then
        ALACRITTY_OK=0
    fi
else
    echo "=== alacritty 分叉面检查（跳过：未提供 --alacritty-upstream） ==="
    echo "  提示: 传入上游 alacritty checkout 目录（workspace 根）可核对 DRM_MAINTENANCE.md §3.2 清单"
fi

# 5. 总体结论
echo ""
if [[ $WINIT_OK -eq 1 && $ALACRITTY_OK -eq 1 ]]; then
    echo "总体: 分叉面全部与白名单一致 ✓"
    exit 0
else
    echo "总体: 存在意外差异，见上方报告 ✗"
    echo ""
    echo "处理建议:"
    echo "  - 若为有意改动: 更新本脚本顶部的 MODIFIED_WHITELIST / NEW_WHITELIST / ALACRITTY_MODIFIED_WHITELIST，并同步 DRM_MAINTENANCE.md 第 3 节"
    echo "  - 若为意外改动/合并残留: 对照上游修复，保持白名单不变"
    exit 1
fi
