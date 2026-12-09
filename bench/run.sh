#!/usr/bin/env bash
# Compare stdlib email + html2text against langmail on the bench corpus.
# Usage: bench/run.sh [--show <fixture>]
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"

if [ -z "${VIRTUAL_ENV:-}" ]; then
  if [ -f "$root/.venv/bin/activate" ]; then
    # shellcheck disable=SC1091
    source "$root/.venv/bin/activate"
  else
    echo "No virtualenv: set one up as CONTRIBUTING.md (Dev setup, Python bindings) says." >&2
    exit 1
  fi
fi

pip install --quiet --disable-pip-version-check -r "$root/bench/requirements.txt" maturin
# Builds the binding from this checkout; cargo only recompiles what changed.
(cd "$root/crates/langmail-python" && maturin develop --quiet >&2)
python "$root/bench/compare.py" "$@"
