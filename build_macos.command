#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")"

if ! command -v cargo >/dev/null 2>&1; then
  echo "未检测到 Rust 工具链 (cargo)，请先安装：curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"
  exit 1
fi

chmod +x scripts/package_macos.sh
./scripts/package_macos.sh
open dist
