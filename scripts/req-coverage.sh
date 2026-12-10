#!/usr/bin/env bash
# R-FND-05: fail when a requirement in an Approved/Done spec has no test named after it.
set -euo pipefail
cd "$(dirname "$0")/.."
exec cargo run --quiet -p xtask -- req-coverage
