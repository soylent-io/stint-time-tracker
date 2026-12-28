# shellcheck shell=bash
# build_number VERSION: the build number of a mobile app, YYMMPPCC. CC is the
# candidate number, or 99 for a final release: 26.12.0-rc6 -> 26120006,
# 26.12.0 -> 26120099. A store or phone takes a build only as an update if its
# number is higher than the last one.
build_number() {
  local n='([0-9]{1,2})'
  [[ "$1" =~ ^$n\.$n\.$n(-rc$n)?$ && "${BASH_REMATCH[5]:-}" != 99 ]] ||
    { echo "version $1 is not X.Y.Z or X.Y.Z-rcN with X, Y, Z up to 99 and N up to 98" >&2; return 1; }
  # 10#: "08" is not octal.
  echo $((10#${BASH_REMATCH[1]} * 1000000 + 10#${BASH_REMATCH[2]} * 10000 +
    10#${BASH_REMATCH[3]} * 100 + 10#${BASH_REMATCH[5]:-99}))
}
