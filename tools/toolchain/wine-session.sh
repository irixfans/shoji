# Sourced by ctr and build-all.sh. wine_session keeps one wineserver until the calling shell exits: Debian's runs
# with -p0, so a command can meet the last one's server still exiting and give up on it.
wine_session() {
  command -v wineserver >/dev/null || return 0
  trap wine_stop EXIT
  wine_start
}
# for ctr, whose command may run no Wine: $1 is shim-wine, which calls wine_start on the first one
wine_session_lazy() {
  command -v wineserver >/dev/null || return 0
  SHOJI_WINE_SESSION=$(mktemp -d) || return 0
  export SHOJI_WINE_SESSION PATH="$1:$PATH"
  trap '[ ! -e "$SHOJI_WINE_SESSION/started" ] || wine_stop; rm -rf "$SHOJI_WINE_SESSION"' EXIT
}
wine_start() {
  # the server and the Windows services outlive the commands, so they start with none of the caller's pipes or locks
  wineserver -p </dev/null >/dev/null 2>&1 3>&- 4>&- 5>&- 6>&- 7>&- 8>&- 9>&- || return 0
  wine cmd /c exit </dev/null >/dev/null 2>&1 3>&- 4>&- 5>&- 6>&- 7>&- 8>&- 9>&-
}
# -k2 asks the server to save and exit; plain -k kills it after 10 s
wine_stop() {
  wineserver -k2
  wineserver -w
}
