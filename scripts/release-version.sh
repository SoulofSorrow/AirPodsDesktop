#!/usr/bin/env bash
# Reads and writes the release version of AirPodsDesktop.
#
#   next [--bump major|minor|patch]  print the version the next release gets (vX.Y.Z)
#   set vX.Y.Z                       write it into CMakeLists.txt, vcpkg.json and CHANGELOG.md
#   check vX.Y.Z                     fail unless every file carries it
#   notes vX.Y.Z                     print the CHANGELOG.md section of the version
set -euo pipefail

cd "$(dirname "$0")/.."

fail() {
    echo "ERROR: $*" >&2
    exit 1
}

current_version() {
    sed -nE 's/^[[:space:]]*VERSION ([0-9]+\.[0-9]+\.[0-9]+).*/\1/p' CMakeLists.txt | head -n 1
}

manifest_version() {
    sed -nE 's/.*"version-string":[[:space:]]*"([^"]+)".*/\1/p' vcpkg.json | head -n 1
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
    current="$(current_version)"
    [[ -n "$current" ]] || fail "no version found in CMakeLists.txt"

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

    sed -i -E "s/^([[:space:]]*VERSION )[0-9]+\.[0-9]+\.[0-9]+/\1$version/" CMakeLists.txt
    sed -i -E "s/(\"version-string\":[[:space:]]*\")[^\"]+\"/\1$version\"/" vcpkg.json

    if has_section "$version"; then
        return
    fi
    grep -qE '^## \[Unreleased\]' CHANGELOG.md || fail "CHANGELOG.md has neither [Unreleased] nor [$version]"
    sed -i -E "s/^## \[Unreleased\].*/## [$version] - $(date +%Y-%m-%d)/" CHANGELOG.md
}

check() {
    local version
    version="$(plain_version "${1:-}")"
    [[ "$(current_version)" == "$version" ]] || fail "CMakeLists.txt has $(current_version), expected $version"
    [[ "$(manifest_version)" == "$version" ]] || fail "vcpkg.json has $(manifest_version), expected $version"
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
