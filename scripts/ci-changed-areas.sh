#!/usr/bin/env bash
# Classify a pull-request diff so CI can skip jobs whose inputs did not change.
# Push, workflow_dispatch, ci-full labels, and an empty diff run every area.
set -euo pipefail

emit() {
  if [ -n "${GITHUB_OUTPUT:-}" ]; then
    printf '%s=%s\n' "$1" "$2" >> "$GITHUB_OUTPUT"
  else
    printf '%s=%s\n' "$1" "$2"
  fi
}

run_all() {
  emit rust true
  emit test true
  emit lint true
  emit frontend true
  emit native true
  emit supply true
}

if [ "${GITHUB_EVENT_NAME:-}" != "pull_request" ] || [ "${GITHUB_EVENT_ACTION:-}" = "labeled" ]; then
  run_all
  exit 0
fi

base="${BASE_SHA:?BASE_SHA is required for pull requests}"
git fetch --no-tags --depth=1 origin "$base"
mapfile -t files < <(git diff --name-only "$base" HEAD)
if [ "${#files[@]}" -eq 0 ]; then
  run_all
  exit 0
fi

rust=false
test=false
lint=false
frontend=false
native=false
supply=false

under() { [[ "$1" == "$2" || "$1" == "$2"/* ]]; }

for f in "${files[@]}"; do
  if under "$f" ".github"; then
    rust=true; test=true; lint=true; frontend=true; native=true; supply=true
    continue
  fi
  if under "$f" "crates" || under "$f" "vendor" \
    || [ "$f" = "Cargo.toml" ] || [ "$f" = "Cargo.lock" ] \
    || [ "$f" = "rust-toolchain.toml" ] || [ "$f" = "rustfmt.toml" ] || [ "$f" = "deny.toml" ]; then
    rust=true; test=true; lint=true; native=true; supply=true
    continue
  fi
  if under "$f" "apps/desktop/src-tauri"; then
    rust=true; test=true; lint=true; frontend=true; native=true; supply=true
    continue
  fi
  if [ "$f" = "apps/desktop/package.json" ] || [ "$f" = "apps/desktop/package-lock.json" ]; then
    frontend=true; native=true; lint=true; supply=true
    continue
  fi
  if under "$f" "apps/desktop"; then
    frontend=true; native=true
    continue
  fi
  if [ "$f" = "site/package.json" ] || [ "$f" = "site/package-lock.json" ]; then
    supply=true
    continue
  fi
  if [ "$f" = "version.txt" ]; then
    lint=true
    continue
  fi
  if [ "$f" = "README.md" ]; then
    test=true; lint=true
    continue
  fi
  if [[ "$f" =~ \.md$ ]] || under "$f" "docs"; then
    test=true
    continue
  fi
  if under "$f" "scripts"; then
    test=true; supply=true
  fi
done

emit rust "$rust"
emit test "$test"
emit lint "$lint"
emit frontend "$frontend"
emit native "$native"
emit supply "$supply"
