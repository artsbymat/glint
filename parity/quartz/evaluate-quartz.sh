#!/usr/bin/env bash
set -euo pipefail

if [[ $# -lt 1 || $# -gt 2 || ! $1 =~ ^[0-9a-fA-F]{40}$ ]]; then
  echo "Usage: bash parity/quartz/evaluate-quartz.sh <full Quartz commit SHA> [Glint revision]" >&2
  exit 2
fi
quartz_revision=${1,,}
root=$(cd "$(dirname "$0")/../.." && pwd)
if ! glint_revision=$(git -C "$root" rev-parse --verify --end-of-options "${2-HEAD}^{commit}"); then
  echo "Could not resolve the requested Glint revision." >&2
  exit 2
fi

mkdir -p "$root/rust/.parity"
run=$(mktemp -d "$root/rust/.parity/quartz-candidate.XXXXXXXX")
worktree="$run/glint"
printf 'Candidate run: %s\nGlint revision: %s\nQuartz revision: %s\n' \
  "$run" "$glint_revision" "$quartz_revision"
printf 'GLINT_REVISION=%s\nQUARTZ_REVISION=%s\n' \
  "$glint_revision" "$quartz_revision" > "$run/revisions.env"

if ! git -C "$root" worktree add --detach "$worktree" "$glint_revision" 2>&1 | tee "$run/worktree.log"; then
  echo "Could not create the candidate worktree. See $run/worktree.log." >&2
  exit 1
fi

cd "$worktree"
# The legacy entry points are available in revisions before and after the move.
export CARGO_TARGET_DIR="$worktree/rust/app/target"
if ! bash rust/setup-quartz.sh "$quartz_revision" 2>&1 | tee "$run/setup.log"; then
  echo "Candidate setup failed. See $run/setup.log." >&2
  exit 1
fi

status=0
for profile in default docs; do
  if ! bash rust/compare-docs.sh "$profile" 2>&1 | tee "$run/$profile.log"; then
    echo "Candidate comparison failed for $profile. See $run/$profile.log." >&2
    status=1
  fi
done
exit "$status"
