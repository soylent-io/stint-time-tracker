# shellcheck shell=bash
# Helpers for signing and checking macOS builds, without side effects. Source this file.
# They read the output of Apple's tools from stdin.

# macos_identity TEAM: SHA-1 of the team's "Developer ID Application" identity in the
# output of `security find-identity -p codesigning`. That lists the valid ones again at
# the end; an expired one is found too, so that the expiry can be reported.
macos_identity() {
  awk -v team="($1)" '
    /"Developer ID Application:/ && index($0, team) { id = $2 }
    END { if (id) print id }'
}

# macos_certificate SHA1: the PEM of that certificate in the output of
# `security find-certificate -a -Z -p`.
macos_certificate() {
  awk -v sha1="$1" '
    /^SHA-1 hash: / { wanted = ($3 == sha1) }
    /^-----BEGIN/ && wanted { pem = 1 }
    pem { print }
    /^-----END/ { pem = 0 }'
}

# macos_cert_expiry_status PEM_FILE: ok, warn (expires within 60 days) or expired.
macos_cert_expiry_status() {
  openssl x509 -in "$1" -noout || return 1
  if ! openssl x509 -in "$1" -noout -checkend 0 >/dev/null; then
    echo expired
  elif ! openssl x509 -in "$1" -noout -checkend $((60 * 24 * 60 * 60)) >/dev/null; then
    echo warn
  else
    echo ok
  fi
}

# The next ones read `codesign -dv --verbose=4`.

macos_is_adhoc() {
  grep -qx 'Signature=adhoc'
}

# macos_signature_problems TEAM: prints what a release signature lacks, one per line.
macos_signature_problems() {
  local info
  info="$(cat)"
  grep -q '^Authority=Developer ID Application: ' <<<"$info" || echo "no Developer ID Application signature"
  grep -qx "TeamIdentifier=$1" <<<"$info" ||
    echo "Team ID is '$(sed -n 's/^TeamIdentifier=//p' <<<"$info")', expected '$1'"
  grep -Eq '^CodeDirectory .*flags=[^ ]*[(,]runtime[,)]' <<<"$info" || echo "no hardened runtime"
  # Without a secure timestamp codesign prints "Signed Time=" instead.
  grep -q '^Timestamp=' <<<"$info" || echo "no secure timestamp"
}

# macos_is_notarized: reads `spctl -a -vv`. The source counts as well as the verdict,
# which is always "accepted" where Gatekeeper is turned off.
macos_is_notarized() {
  local info
  info="$(cat)"
  grep -q ': accepted$' <<<"$info" && grep -qx 'source=Notarized Developer ID' <<<"$info"
}
