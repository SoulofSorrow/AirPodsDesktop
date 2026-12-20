# Local builds and releases for AirPodsDesktop.
#
# Runs on Windows with GNU make and Git for Windows' bash on PATH (also from cmd), with Visual Studio 2022, Qt 6.8 and vcpkg.
# The installer and the GitHub release are built by .github/workflows/windows.yml when a tag is pushed.

SHELL := bash
.SHELLFLAGS := -euo pipefail -c
.DEFAULT_GOAL := help

# The release chain depends on strict ordering: preflight, check, bump, tag, push.
# Nothing here benefits from parallelism, so switch it off entirely.
.NOTPARALLEL:

BUILD_DIR  ?= Build
CONFIG     ?= RelWithDebInfo
# The newest Qt 6.8 MSVC kit under C:/Qt unless QT_ROOT is given; VCPKG_ROOT is usually set by the
# vcpkg installer already.
QT_ROOT    ?= $(lastword $(sort $(wildcard C:/Qt/6.8.*/msvc2022_64)))
VCPKG_ROOT ?= C:/vcpkg
GH         ?= gh
REMOTE     ?= origin
RELEASE_SCRIPT := scripts/release-version.sh

# BUMP picks the component to increment when VERSION is not given explicitly.
# VERSION (vX.Y.Z) is expanded once (:=): a recursive variable would be
# recomputed after `tag` created the new tag, so `push-tag` would look for the
# next one. A version raised by hand in CMakeLists.txt is released as it is.
BUMP       ?= patch
VERSION    := $(or $(VERSION),$(shell bash $(RELEASE_SCRIPT) next --bump $(BUMP) 2>/dev/null))

.PHONY: help configure build test check format clean next-version require-version \
        release-preflight bump release-notes tag push-tag release publish

help: ## Show available targets
	@grep -E '^[a-zA-Z_-]+:.*## ' $(MAKEFILE_LIST) | awk -F':.*## ' '{printf "  %-16s %s\n", $$1, $$2}'

configure: ## Configure CMake with tests enabled (QT_ROOT=, VCPKG_ROOT=)
	@[[ -f "$(QT_ROOT)/lib/cmake/Qt6/Qt6Config.cmake" ]] || { \
		echo "ERROR: no Qt 6 found at QT_ROOT='$(QT_ROOT)'" >&2; \
		echo "       Install Qt 6.8 with the MSVC 2022 64-bit and Qt Multimedia components, or pass" >&2; \
		echo "       its kit directory, e.g. make build QT_ROOT=D:/Qt/6.8.3/msvc2022_64" >&2; exit 1; }
	@[[ -f "$(VCPKG_ROOT)/scripts/buildsystems/vcpkg.cmake" ]] || { \
		echo "ERROR: no vcpkg found at VCPKG_ROOT='$(VCPKG_ROOT)'" >&2; exit 1; }
	cmake -S . -B "$(BUILD_DIR)" -G "Visual Studio 17 2022" -A x64 \
		-DCMAKE_TOOLCHAIN_FILE="$(VCPKG_ROOT)/scripts/buildsystems/vcpkg.cmake" \
		-DCMAKE_PREFIX_PATH="$(QT_ROOT)" \
		-DAPD_BUILD_TESTS=ON

build: configure ## Build the application and the tests (CONFIG=RelWithDebInfo by default)
	cmake --build "$(BUILD_DIR)" --config "$(CONFIG)"

test: build ## Run all test suites (same as CI)
	ctest --test-dir "$(BUILD_DIR)" -C "$(CONFIG)" --output-on-failure

check: test ## Build and test

format: ## Format the changed C++ lines with clang-format
	git clang-format

clean: ## Remove the build directory
	rm -rf "$(BUILD_DIR)"

next-version: ## Show the version the next release would get (BUMP=major|minor|patch)
	@echo $(VERSION)

# Guard shared by every release step. VERSION is derived automatically, so this
# only has to catch a malformed override or a failed derivation.
require-version:
	@case "$(VERSION)" in \
		v[0-9]*.[0-9]*.[0-9]*) ;; \
		*) echo "ERROR: VERSION must look like v1.2.3, got '$(VERSION)'" >&2; \
		   echo "       (run 'bash $(RELEASE_SCRIPT) next' to see why it could not be derived)" >&2; exit 1 ;; \
	esac

# Refuses before anything is written. bump commits, and a commit on top of a
# dirty tree or for a tag that already exists is awkward to undo.
release-preflight: require-version
	@if [[ -n "$$(git status --porcelain)" ]]; then \
		git status --short; \
		echo "ERROR: working tree is dirty, refusing to release" >&2; exit 1; \
	fi
	@if git rev-parse -q --verify "refs/tags/$(VERSION)" >/dev/null; then \
		echo "ERROR: tag $(VERSION) already exists" >&2; exit 1; \
	fi
	@if git ls-remote --exit-code --tags $(REMOTE) "refs/tags/$(VERSION)" >/dev/null 2>&1; then \
		echo "ERROR: tag $(VERSION) already exists on $(REMOTE)" >&2; exit 1; \
	fi
	@git symbolic-ref -q HEAD >/dev/null \
		|| { echo "ERROR: HEAD is detached, check out the release branch first" >&2; exit 1; }

# Writes VERSION into CMakeLists.txt and vcpkg.json, turns [Unreleased] in
# CHANGELOG.md into the release section and commits the result as
# "chore: release vX.Y.Z". A version that is already in place commits nothing.
bump: release-preflight ## Write VERSION into the version files and the changelog and commit it
	bash $(RELEASE_SCRIPT) set $(VERSION)
	git add CMakeLists.txt vcpkg.json CHANGELOG.md
	@if git diff --cached --quiet; then \
		echo "Version $(VERSION) is already set, nothing to commit."; \
	else \
		git commit -m "chore: release $(VERSION)"; \
	fi

release-notes: require-version ## Print the CHANGELOG section of VERSION
	@bash $(RELEASE_SCRIPT) notes $(VERSION)

# Make runs every prerequisite once, left to right: the checks pass before the
# release commit exists, and the tag lands on that commit.
tag: require-version release-preflight check bump ## Bump the version, commit it and create an annotated tag (VERSION= or BUMP= to override)
	bash $(RELEASE_SCRIPT) check $(VERSION)
	git tag -a $(VERSION) -m "Release $(VERSION)"
	@echo "Tagged $(VERSION)."

# The tag points at the release commit, which so far exists only locally.
# Branch and tag go out in one atomic push, so the remote never gets one
# without the other.
push-tag: require-version ## Push the current branch and an existing tag to origin
	@git rev-parse -q --verify "refs/tags/$(VERSION)" >/dev/null \
		|| { echo "ERROR: tag $(VERSION) does not exist. Run: make tag VERSION=$(VERSION)" >&2; exit 1; }
	@git symbolic-ref -q HEAD >/dev/null \
		|| { echo "ERROR: HEAD is detached, check out the release branch first" >&2; exit 1; }
	git push --atomic $(REMOTE) HEAD "refs/tags/$(VERSION)"
	@echo "Pushed $(VERSION). GitHub Actions builds the installers and creates a draft release."
	@echo "When it is done: make publish VERSION=$(VERSION)"

release: require-version tag push-tag ## Check, bump, tag and push; CI builds the assets and creates a draft release

# The workflow creates the release as a draft with generated notes. This
# replaces them with the CHANGELOG section. Publishing the draft stays a manual
# step after the assets were tested, see Docs/Release.md.
publish: require-version ## Put the CHANGELOG section of VERSION into its GitHub release
	@$(GH) release view $(VERSION) >/dev/null \
		|| { echo "ERROR: no release $(VERSION) yet, wait for the workflow to finish" >&2; exit 1; }
	bash $(RELEASE_SCRIPT) notes $(VERSION) | $(GH) release edit $(VERSION) --notes-file -
	@echo "Release notes set. Test the assets, then publish the draft on GitHub."
