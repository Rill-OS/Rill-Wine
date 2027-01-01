#!/usr/bin/env bash
set -euo pipefail

# Fetches official WineHQ upstream into .cache/upstream/wine at the commit
# pinned in upstream.json. Downstream forks are NEVER cloned or merged here.

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
UPSTREAM_JSON="${REPO_ROOT}/upstream.json"
CACHE_DIR="${REPO_ROOT}/.cache/upstream/wine"

read -r UPSTREAM_URL PINNED_TAG PINNED_COMMIT < <(
  python3 -c '
import json, sys
d = json.load(open(sys.argv[1]))["upstream"]
print(d["repository"], d["pinned_tag"], d["pinned_commit"])
' "${UPSTREAM_JSON}"
)

mkdir -p "$(dirname "${CACHE_DIR}")"

if [[ ! -d "${CACHE_DIR}/.git" ]]; then
  echo "Cloning official WineHQ upstream tag ${PINNED_TAG} (--depth=1, HTTP/1.1) into ${CACHE_DIR}..."
  git -c http.version=HTTP/1.1 clone --depth=1 --branch "${PINNED_TAG}" --single-branch "${UPSTREAM_URL}" "${CACHE_DIR}"
else
  echo "Fetching pinned tag ${PINNED_TAG} (${PINNED_COMMIT}) from WineHQ..."
  git -c http.version=HTTP/1.1 -C "${CACHE_DIR}" fetch --depth=1 origin "refs/tags/${PINNED_TAG}:refs/tags/${PINNED_TAG}"
  git -C "${CACHE_DIR}" checkout --detach "${PINNED_COMMIT}"
fi

ACTUAL_COMMIT="$(git -C "${CACHE_DIR}" rev-parse HEAD)"
if [[ "${ACTUAL_COMMIT}" != "${PINNED_COMMIT}" ]]; then
  echo "ERROR: Expected commit ${PINNED_COMMIT}, got ${ACTUAL_COMMIT}" >&2
  exit 1
fi

echo "Ready: official WineHQ ${PINNED_TAG} at ${ACTUAL_COMMIT}"
