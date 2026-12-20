#!/usr/bin/env bash
# 小满的歌 · Linux 启动器
# 依赖：Node.js 18+（推荐 20+），Chrome/Chromium/Edge 任一（用于 --app 无地址栏窗口）
# 用法：./启动-linux.sh            正常启动（自动开窗口）
#       ./启动-linux.sh --no-window  只起服务，手动开浏览器
set -e
HERE="$(cd "$(dirname "$0")" && pwd)"
cd "$HERE"

NODE=""
if command -v node >/dev/null 2>&1; then
  NODE="$(command -v node)"
elif [ -x "$HERE/runtime/node" ]; then
  NODE="$HERE/runtime/node"
else
  # 从桌面菜单启动时 PATH 里可能没有 nvm；兜底找 nvm 最新版和常见路径
  for c in "$HOME/.nvm/versions/node"/*/bin/node /usr/local/bin/node /usr/bin/node; do
    if [ -x "$c" ]; then NODE="$c"; fi
  done
fi

if [ -z "$NODE" ]; then
  echo "[启动] 没找到 Node.js。先装：sudo apt install nodejs npm（或 nvm 装 20+）"
  exit 1
fi

echo "[启动] 用 $NODE 启动小满的歌…"
exec "$NODE" shell.mjs "$@"
