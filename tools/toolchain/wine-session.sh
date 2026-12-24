# Sourced by ctr and build-all.sh. wine_session keeps one wineserver until the calling shell exits: Debian's runs
# with -p0, so a command can meet the last one's server still exiting and give up on it.
wine_session() {
  command -v wineserver >/dev/null || return 0
  # the server and the Windows services outlive the commands, so they start with none of the caller's pipes or locks
  wineserver -p </dev/null >/dev/null 2>&1 3>&- 4>&- 5>&- 6>&- 7>&- 8>&- 9>&- || return 0
  trap 'wineserver -k2; wineserver -w' EXIT  # -k2 asks it to save and exit; plain -k kills it after 10 s
  wine cmd /c exit </dev/null >/dev/null 2>&1 3>&- 4>&- 5>&- 6>&- 7>&- 8>&- 9>&-
}
