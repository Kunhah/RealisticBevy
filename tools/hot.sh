#!/bin/sh
# Runs the editor and swaps in changed Rust code while it runs. The first build takes several minutes.
# Arguments go to the game, for example: tools/hot.sh --quality medium
cd "$(dirname "$0")/.." || exit 1
DX=$(command -v dx || echo "$HOME/.cargo/bin/dx")
[ -x "$DX" ] || { echo "This needs the Dioxus command line tool: cargo install dioxus-cli --version 0.7.3 --locked"; exit 1; }
# Rust links with its own copy of lld, which dx 0.7.3 does not find by itself ("cannot find 'ld'").
export PATH="$PATH:$(rustc --print sysroot)/lib/rustlib/$(rustc --print host-tuple)/bin/gcc-ld"
exec "$DX" serve --hot-patch --linux --package realistic_bevy --bin realistic_bevy --profile hot --features hot ${DX_ARGS:-} --args="$*"
