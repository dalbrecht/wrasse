# SPDX-License-Identifier: MIT OR Apache-2.0
.PHONY: help sync-standards diff-standards worktree-gc

help: ## Show this help message
	@echo "Available targets:"
	@grep -E '^[a-zA-Z_-]+:.*?## .*$$' $(MAKEFILE_LIST) | awk 'BEGIN {FS = ":.*?## "}; {printf "  \033[36m%-20s\033[0m %s\n", $$1, $$2}'

sync-standards: ## Sync project standards to latest version (run from project root)
	@if [ -d ".standards" ]; then \
		./.standards/scripts/sync-standards.sh; \
	else \
		echo "❌ .standards directory not found. Run install script first."; \
		exit 1; \
	fi

diff-standards: ## Show what sync-standards would change (add --exit-code to gate CI)
	@if [ -d ".standards" ]; then \
		./.standards/scripts/diff-standards.sh; \
	else \
		echo "❌ .standards directory not found. Run install script first."; \
		exit 1; \
	fi

worktree-gc: ## Remove merged, gone and idle agent worktrees; report the rest (ARGS="--dry-run" to preview)
	@if [ -d ".standards" ]; then \
		./.standards/scripts/worktree-gc.sh $(ARGS); \
	else \
		echo "❌ .standards directory not found. Run install script first."; \
		exit 1; \
	fi

# ---- Wrasse CI gate (CI calls only these targets; lanes are in .github/ci/routing.yml) ----
.PHONY: gen-schema ci ci-deps ci-rs ci-js ci-ui ci-apple ci-android ci-windows ci-golden ci-standards golden \
	gen-bindings check-bindings wasm check-wasm xcframework ios-build ios-snapshots ios-example aar coverage lint-standards spdx test-repo ui-generate ui-tools fmt lint test

ci: ci-rs ci-js ci-ui ci-apple ci-android ci-windows ci-golden ci-standards ci-deps ## Everything CI runs

# Not a routing lane: CI runs it on every PR as the required dep-age-gate workflow. The report
# goes to a fresh temporary directory whose two files are removed again on exit.
DEP_AGE_BASE ?= origin/main
ci-deps: ## Dependency age gate: no lockfile version younger than 72 h (vs DEP_AGE_BASE)
	@report="$$(mktemp -d)"; \
	trap 'rm -f "$$report/offenders.txt" "$$report/offenders.txt.done"; rmdir "$$report"' EXIT; \
	node scripts/dep-age-check.mjs --max-age-hours 72 --offenders "$$report/offenders.txt" --base "$(DEP_AGE_BASE)"

# Installs a cargo subcommand on demand so `make ci` is identical locally and in CI.
define ensure_cargo_tool
	@cargo $(1) --version >/dev/null 2>&1 || cargo install --locked $(2)
endef

# A platform lane checks its package once the package exists. Until its phase lands there is
# nothing to build, and the lane prints that it skipped rather than passing silently.
# Usage: $(call run_when_exists,<path>,<lane>,<plan task>,<commands joined with &&>)
define run_when_exists
	@if [ -e "$(1)" ]; then set -x; $(4); else echo "$(2): skipped, $(1) does not exist yet ($(3))"; fi
endef

# Incremental caches are most of the target dir size and CI never reuses them.
ci-rs: export CARGO_INCREMENTAL = 0
ci-rs: ## Rust gate: fmt, clippy, tests, coverage, deny, audit
	$(call ensure_cargo_tool,deny,cargo-deny)
	$(call ensure_cargo_tool,llvm-cov,cargo-llvm-cov)
	$(call ensure_cargo_tool,audit,cargo-audit)
	cargo fmt --all -- --check
	cargo clippy --workspace --all-targets --all-features -- -D warnings
	cargo test --workspace
	$(MAKE) coverage
	cargo deny --all-features check
	cargo audit

coverage: ## Enforce line coverage: 95% workspace, 100% for wrasse-core and wrasse-server
	./scripts/coverage.sh

ci-js: ## pnpm workspace gate: wasm drift and clippy, install, lint, full build, audit, tests with coverage
	$(MAKE) check-wasm
	cargo clippy --locked -p wrasse-wasm --target wasm32-unknown-unknown -- -D warnings
	cargo clippy --locked -p wrasse-worker --target wasm32-unknown-unknown -- -D warnings
	cargo clippy --locked -p wrasse-worker --target wasm32-unknown-unknown --all-features -- -D warnings
	pnpm install --frozen-lockfile
	pnpm run lint
	pnpm run build
	pnpm audit --audit-level=high
	pnpm run test

ci-ui: ## UIJig: reef-ui base, Airframe tokens, Starboard screens, Gantry rulings
	bash scripts/uijig.sh check

ui-generate: ## Format UIJig sources and regenerate the checked-in outputs
	bash scripts/uijig.sh generate

ui-tools: ## Install the pinned UIJig CLIs (requires Go 1.27+)
	bash scripts/uijig.sh install

ci-apple: ## Swift package: binding drift, XCFramework, swift-format, warnings-as-errors, tests, iOS builds, iOS snapshots (macOS)
	$(call run_when_exists,platforms/apple/Package.swift,ci-apple,Phase 2 Task 2.2,$(MAKE) check-bindings && $(MAKE) xcframework && find platforms/apple/Sources platforms/apple/Tests examples/ios -name '*.swift' -not -path '*/Generated/*' -print0 | xargs -0 swift format lint --strict && swift build --package-path platforms/apple -Xswiftc -warnings-as-errors && swift test --package-path platforms/apple && $(MAKE) ios-build && $(MAKE) ios-snapshots && $(MAKE) ios-example)

xcframework: ## Build platforms/apple/build/WrasseFFIC.xcframework (iOS, iOS simulator, macOS; needs Xcode)
	./scripts/build-xcframework.sh

ios-example: ## Build the examples/ios app for the simulator, unsigned, stamped with this commit
	./scripts/ios-example.sh

ios-snapshots: ## WrasseKit tests on the iOS simulator through Xcode, snapshots included (RECORD=1 re-records; CI only)
	./scripts/ios-snapshots.sh

ios-build: ## Build the Swift package against the XCFramework for an iOS device and the simulator
	for platform in "iphoneos arm64-apple-ios17.0" "iphonesimulator arm64-apple-ios17.0-simulator"; do \
		set -- $$platform; \
		swift build --package-path platforms/apple --scratch-path platforms/apple/.build/$$1 \
			--sdk "$$(xcrun --sdk $$1 --show-sdk-path)" --triple $$2 -Xswiftc -warnings-as-errors || exit 1; \
	done

ci-android: ## Kotlin binding: drift, ktlint, detekt, JVM tests against the host library, then the AAR
	$(call run_when_exists,platforms/android/build.gradle.kts,ci-android,Phase 2 Task 2.2,$(MAKE) check-bindings && cargo build -p wrasse-ffi && (cd platforms/android && ./gradlew --no-daemon ktlintCheck detekt test) && $(MAKE) aar)

aar: ## Build the Android AAR (arm64-v8a, armeabi-v7a, x86_64; needs ANDROID_HOME and ANDROID_NDK_HOME)
	./scripts/build-aar.sh

ci-windows: ## WinUI package tests and binding drift (Windows runner)
	$(call run_when_exists,platforms/windows,ci-windows,Phase 10 Task 10.1,dotnet test platforms/windows)

ci-golden: ## Replay conformance/ through the Rust core (each binding's own lane replays it through that binding)
	$(call run_when_exists,conformance,ci-golden,Phase 1 Task 1.1,cargo test --workspace --test golden)

golden: ci-golden ## Replay conformance/ through Rust, TypeScript, Kotlin and, where swift exists, Swift
	(cd packages/web && pnpm exec vitest run tests/golden.test.ts)
	cargo build -p wrasse-ffi
	(cd platforms/android && ./gradlew --no-daemon test --tests dev.wrasse.ffi.GoldenTest)
	@if command -v swift >/dev/null 2>&1; then \
		swift test --package-path platforms/apple --filter GoldenTests; \
	else \
		echo "golden: no swift here; the macOS lane (make ci-apple) replays the vectors through Swift"; \
	fi

gen-bindings: ## Regenerate the UniFFI Swift and Kotlin bindings from crates/wrasse-ffi
	./scripts/gen-bindings.sh

check-bindings: ## Binding drift gate: fail when a committed binding differs from a fresh generation
	./scripts/gen-bindings.sh --check

wasm: ## Build crates/wrasse-wasm into packages/web/wasm (needs the pinned wasm-bindgen CLI)
	./scripts/build-wasm.sh

check-wasm: ## Wasm drift gate: fail when packages/web/wasm differs from a cold build
	./scripts/build-wasm.sh --check

gen-schema: ## Regenerate conformance/schema/ from the Rust report types
	WRASSE_BLESS=1 cargo test -p wrasse-core --test golden should_match_the_committed_json_schema

ci-standards: lint-standards spdx test-repo ## Standards lint, SPDX headers, repository tests

lint-standards: ## Standards compliance lint
	@if [ -x ./.standards/scripts/lint-standards.sh ]; then \
		./.standards/scripts/lint-standards.sh; \
	else \
		echo "lint-standards: .standards/scripts/lint-standards.sh not found (run git submodule update --init)"; \
		exit 1; \
	fi

spdx: ## Check SPDX license headers
	./scripts/check_spdx.sh

test-repo: ## Repository tests: CI routing covers every file and lane
	node --test "tests/*.test.mjs"

fmt: ## Format everything
	cargo fmt --all
	pnpm run format

lint: ## Lint everything
	cargo clippy --workspace --all-targets --all-features -- -D warnings
	pnpm run lint

test: ## Run unit tests
	cargo test --workspace
	pnpm run test
