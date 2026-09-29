#!/usr/bin/env bash
# Domu en modo desarrollo: backend (Rust, :8787) y frontend (Vite, :5173).
set -euo pipefail
cd "$(dirname "$0")"
(cd backend && cargo run) &
BACK=$!
trap 'kill $BACK 2>/dev/null' EXIT
cd frontend && npm install --silent && npm run dev
