# What the `rust-cache` check's fake Pi does in a Run ($1: the sample crate): builds it where a registry crate would be, under CARGO_HOME,
# into a target directory of the Run's own, says what sccache counted, and leaves a mark for the check. The target directory is a flag:
# sccache keys a compile by every CARGO_ variable, so CARGO_TARGET_DIR would make every Run a miss. CARGO_INCREMENTAL=0: sccache cannot
# cache an incremental compile, which Cargo makes of a workspace member; a registry crate never is one.
echo "env=$CARGO_HOME $(basename "$RUSTC_WRAPPER") $SCCACHE_DIR"
cp -rL --no-preserve=mode "$1" "$CARGO_HOME/sample" && cd "$CARGO_HOME/sample" || exit 1
CARGO_INCREMENTAL=0 cargo build --offline -q --target-dir "$HOME/target" 2>&1 || exit 1
"$RUSTC_WRAPPER" --show-stats --stats-format json | jq -r '"hits=\(.stats.cache_hits.counts.Rust // 0) misses=\(.stats.cache_misses.counts.Rust // 0)"'
touch "$HOME/built"
