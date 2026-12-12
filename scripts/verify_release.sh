#!/usr/bin/env bash
# Verify that local release files (e.g. the package you are about to upload to Nexus)
# are byte-identical to the GitHub Release and carry a valid build provenance attestation.
# Usage: scripts/verify_release.sh <tag> <file> [<file> ...]
set -euo pipefail
REPO="${JUNIMOBOX_REPO:-WilliamWang1721/JunimoBOX}"
if [[ $# -lt 2 ]]; then echo "usage: $0 <tag> <file>..." >&2; exit 2; fi
TAG="$1"; shift
WORK="$(mktemp -d)"; trap 'rm -rf "$WORK"' EXIT
gh release download "$TAG" --repo "$REPO" --pattern SHA256SUMS.txt --dir "$WORK"
status=0
for f in "$@"; do
  name="$(basename "$f")"
  want="$(awk -v n="$name" '$2==n || $2=="*"n {print $1}' "$WORK/SHA256SUMS.txt")"
  have="$( (sha256sum "$f" 2>/dev/null || shasum -a 256 "$f") | awk '{print $1}')"
  if [[ -z "$want" ]]; then echo "FAIL  $name: not listed in release $TAG SHA256SUMS.txt"; status=1; continue; fi
  if [[ "$want" != "$have" ]]; then echo "FAIL  $name: sha256 mismatch (release $want, local $have)"; status=1; continue; fi
  gh attestation verify "$f" --repo "$REPO" >/dev/null && echo "OK    $name  $have" || { echo "FAIL  $name: attestation verification failed"; status=1; }
done
exit $status
