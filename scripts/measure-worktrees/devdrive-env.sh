#!/usr/bin/env bash
# T128.4 (#1707): run the rest with the Rust and pnpm caches on the Dev Drive, for this command only.
# A second sccache server on its own port keeps its cache on V: without touching the shared one.
export CARGO_HOME=V:/csp/cargo-home SCCACHE_DIR=V:/csp/sccache SCCACHE_SERVER_PORT=4227 \
  npm_config_store_dir=V:/csp/pnpm-store
exec "$@"
