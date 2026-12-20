#!/usr/bin/env bash
# Reads and writes the release version of AirPodsDesktop.
#
#   next [--bump major|minor|patch]  print the version the next release gets (vX.Y.Z)
#   set vX.Y.Z                       write it into Cargo.toml, package.json, tauri.conf.json and CHANGELOG.md
#   check vX.Y.Z                     fail unless every file carries it
#   notes vX.Y.Z                     print the CHANGELOG.md section of the version
set -euo pipefail

cd "$(dirname "$0")/.."

readonly TAURI_CONF=src-tauri/tauri.conf.json

fail() {
    echo "ERROR: $*" >&2
    exit 1
}

# The version of [workspace.package], which every crate inherits.
cargo_version() {
    awk '/^\[workspace\.package\]/ { found = 1; next } /^\[/ { found = 0 }
         found && /^version *=/ { gsub(/.*= *"|".*/, ""); print; exit }' Cargo.toml
}

# The first top-level "version" of a JSON file; package.json and tauri.conf.json both have it near the top.
json_version() {
    sed -nE 's/^  "version":[[:space:]]*"([^"]+)".*/\1/p' "$1" | head -n 1
}

# Strips the leading "v" and rejects anything but X.Y.Z.
plain_version() {
    local version="${1:-}"
    [[ "$version" =~ ^v([0-9]+\.[0-9]+\.[0-9]+)$ ]] || fail "version must look like v1.2.3, got '$version'"
    echo "${BASH_REMATCH[1]}"
}

has_section() {
    grep -qE "^## \[$(sed 's/\./\\./g' <<<"$1")\]" CHANGELOG.md
}

next() {
    local bump="patch"
    if [[ "${1:-}" == "--bump" ]]; then
        bump="${2:-}"
    fi
    [[ "$bump" =~ ^(major|minor|patch)$ ]] || fail "--bump must be major, minor or patch, got '$bump'"

    local current
    current="$(cargo_version)"
    [[ -n "$current" ]] || fail "no version found in Cargo.toml"

    local last
    last="$(git tag --list 'v[0-9]*.[0-9]*.[0-9]*' --sort=-v:refname | head -n 1)"
    last="${last#v}"

    # No release yet, or the version was raised by hand and is not released yet: release it as is.
    if [[ -z "$last" ]] ||
        [[ "$current" != "$last" && "$(printf '%s\n%s\n' "$last" "$current" | sort -V | tail -n 1)" == "$current" ]]; then
        echo "v$current"
        return
    fi

    local major minor patch
    IFS=. read -r major minor patch <<<"$last"
    case "$bump" in
    major) echo "v$((major + 1)).0.0" ;;
    minor) echo "v$major.$((minor + 1)).0" ;;
    patch) echo "v$major.$minor.$((patch + 1))" ;;
    esac
}

set_version() {
    local version
    version="$(plain_version "${1:-}")"

    awk -v version="$version" '/^\[workspace\.package\]/ { found = 1 } /^\[/ && !/^\[workspace\.package\]/ { found = 0 }
        found && /^version *=/ { $0 = "version = \"" version "\"" } { print }' Cargo.toml >Cargo.toml.tmp
    mv Cargo.toml.tmp Cargo.toml
    for file in package.json "$TAURI_CONF"; do
        sed -i -E "0,/^  \"version\":/s/^(  \"version\":[[:space:]]*\")[^\"]+\"/\1$version\"/" "$file"
    done
    # Keep the lock files in step, so the release commit leaves a clean tree behind.
    sed -i -E "0,/^  \"version\":/s/^(  \"version\":[[:space:]]*\")[^\"]+\"/\1$version\"/" package-lock.json
    sed -i -E "0,/^      \"version\":/s/^(      \"version\":[[:space:]]*\")[^\"]+\"/\1$version\"/" package-lock.json
    if command -v cargo >/dev/null; then
        cargo update --workspace --offline --quiet || fail "cargo could not update Cargo.lock"
    fi

    if has_section "$version"; then
        return
    fi
    grep -qE '^## \[Unreleased\]' CHANGELOG.md || fail "CHANGELOG.md has neither [Unreleased] nor [$version]"
    sed -i -E "s/^## \[Unreleased\].*/## [$version] - $(date +%Y-%m-%d)/" CHANGELOG.md
}

check() {
    local version
    version="$(plain_version "${1:-}")"
    [[ "$(cargo_version)" == "$version" ]] || fail "Cargo.toml has $(cargo_version), expected $version"
    for file in package.json "$TAURI_CONF"; do
        [[ "$(json_version "$file")" == "$version" ]] || fail "$file has $(json_version "$file"), expected $version"
    done
    has_section "$version" || fail "CHANGELOG.md has no section for $version"
}

notes() {
    local version
    version="$(plain_version "${1:-}")"
    has_section "$version" || fail "CHANGELOG.md has no section for $version"
    awk -v version="$version" \
        'index($0, "## [" version "]") == 1 { found = 1; next } /^## / { found = 0 } found' \
        CHANGELOG.md | tr -d '\r'
}

command="${1:-}"
shift || true
case "$command" in
next) next "$@" ;;
set) set_version "$@" ;;
check) check "$@" ;;
notes) notes "$@" ;;
*) fail "usage: $0 next [--bump major|minor|patch] | set vX.Y.Z | check vX.Y.Z | notes vX.Y.Z" ;;
esac
