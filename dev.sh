#!/usr/bin/env bash
# Arranca backend (Rust, :8787) y frontend (Vite, :5173) en modo desarrollo.
set -euo pipefail
cd "$(dirname "$0")"
(cd backend && cargo run) &
BACK=$!
trap 'kill $BACK 2>/dev/null' EXIT
cd frontend && npm install --silent && npm run dev
