# usage: . shared-target.sh; shared_target DIR LOCKFILE PROFILE TRIPLE   Sets CARGO_TARGET_DIR to DIR. With the build
# cache mounted, DIR becomes a link to the one cargo target kept for this toolchain, lock file, profile and triple
# (tools/buildcache/buildcache), and the calling script holds that target's lock until it exits. Cargo then judges
# freshness by file content: clones check out the same /src path at different times, so mtimes say nothing about sources.
shared_target() {
  CARGO_TARGET_DIR=$1; export CARGO_TARGET_DIR
  export CARGO_UNSTABLE_CHECKSUM_FRESHNESS=true CARGO_BUILD_FINGERPRINT=content
  # an earlier build's link into a cache that is gone or not mounted now
  [ ! -L "$1" ] || [ -e "$1" ] || rm "$1"
  [ -n "${SHOJI_CACHE:-}" ] || return 0
  found=$(python3 -I "${SHOJI_SRC:-/src}/tools/buildcache/buildcache" target "$@" 2>/dev/null) || found=
  [ -n "$found" ] || return 0
  { read -r target; read -r lock; } <<EOT
$found
EOT
  exec 9>"$lock"
  flock 9
  mkdir -p "$target"
  [ -L "$1" ] || rm -rf "$1"
  ln -sfn "$target" "$1"
}
