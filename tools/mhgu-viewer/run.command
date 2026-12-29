#!/bin/sh
set -eu
cd "$(dirname "$0")"
if [ -f "$HOME/.cargo/env" ]; then
    . "$HOME/.cargo/env"
fi
exec cargo run --offline --locked --release -- --port 0
