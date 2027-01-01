# SDK
IMAGE := rust-wince-sdk:dev
CONTAINER := rust-wince-dev

# Emulator
EMULATOR_DIR := $(CURDIR)/target/emulator
EMULATOR_INSTALL_DIR := $(CURDIR)/.local/emulator
EMULATOR_IMAGES_DIR := $(EMULATOR_INSTALL_DIR)/images

CERF_DIR := $(EMULATOR_DIR)/cerf
CERF_BUILD_DIR := $(CERF_DIR)/build/Release/macos-arm64
CERF_INSTALL_DIR := $(EMULATOR_INSTALL_DIR)/cerf

.DEFAULT_GOAL := help

.PHONY: help build rebuild shell stop clean \
        emulator-build emulator-install emulator-clean emulator

help:
	@echo "SDK:"
	@echo "  make wince-test       - Build native compatibility runner"
	@echo "  make check-ce         - Build runner and all examples, inspect PEs"
	@echo "  make test-signing   - Build CE fixtures and run host signing checks"
	@echo "  make runtime-cabs CAB_INPUTS=... - Sign and verify Runtime and Browser CABs"
	@echo "  make test-host        - Run formatting, Rust and report checks"
	@echo "  make report REPORT=... [BASELINE=...] - Analyze exported JSONL"
	@echo "  make build            - Build SDK image"
	@echo "  make rebuild          - Rebuild SDK without cache"
	@echo "  make shell            - Enter development container"
	@echo "  make stop             - Stop development container"
	@echo "  make clean            - Remove development container"
	@echo ""
	@echo "Emulator:"
	@echo "  make emulator-build   - Build CERF emulator"
	@echo "  make emulator-install - Install built emulator"
	@echo "  make emulator-clean   - Remove emulator build files"
	@echo "  make emulator         - Launch installed emulator"

# SDK targets

build:
	docker build -t $(IMAGE) -f toolchain/Dockerfile .

rebuild:
	docker build --no-cache -t $(IMAGE) -f toolchain/Dockerfile .

shell:
	@if docker inspect $(CONTAINER) >/dev/null 2>&1; then \
		docker start $(CONTAINER) >/dev/null && \
		docker exec -it $(CONTAINER) bash; \
	else \
		docker run -dit \
			--name $(CONTAINER) \
			-v "$(CURDIR):/workspace" \
			$(IMAGE) && \
		docker exec -it $(CONTAINER) bash; \
	fi

stop:
	docker stop $(CONTAINER)

clean:
	docker rm -f $(CONTAINER)

# Emulator targets

emulator-build: export VCPKG_ROOT := $(EMULATOR_DIR)/vcpkg
emulator-build: export VCPKG_DEFAULT_BINARY_CACHE := $(EMULATOR_DIR)/cache/vcpkg
emulator-build: export CCACHE_DIR := $(EMULATOR_DIR)/cache/ccache

emulator-build:
	mkdir -p "$(VCPKG_DEFAULT_BINARY_CACHE)" "$(CCACHE_DIR)"
	python3 "$(CERF_DIR)/build.py"

emulator-install:
	test -x "$(CERF_BUILD_DIR)/CERF.app/Contents/MacOS/CERF"
	mkdir -p "$(CERF_INSTALL_DIR)" "$(EMULATOR_IMAGES_DIR)"
	rsync -a \
		--exclude='*.log' \
		--exclude='ce_apps/' \
		--exclude='devices/' \
		--exclude='cerf.json' \
		"$(CERF_BUILD_DIR)/" \
		"$(CERF_INSTALL_DIR)/"

emulator-clean:
	test -x "$(CERF_INSTALL_DIR)/CERF.app/Contents/MacOS/CERF"
	rm -rf "$(CERF_DIR)" \
		"$(EMULATOR_DIR)/vcpkg" \
		"$(EMULATOR_DIR)/cache"

emulator:
	open "$(CERF_INSTALL_DIR)/CERF.app"

# Compatibility checks use a fresh SDK instance and isolated build tree.
.PHONY: wince-test test-host test-signing check-ce report
REPORT ?= test-results.jsonl
PROFILE ?= unspecified

wince-test check-ce test-host:
	@mkdir -p target/wince
	docker run --rm --network none \
	    -v "$(CURDIR):/source:ro" -v "$(CURDIR)/target/wince:/out" \
	    -e WINCE_REVISION="$$(git rev-parse HEAD)$$(test -z "$$(git status --porcelain)" || echo -dirty)" \
	    -e WINCE_IMAGE="$$(docker image inspect --format '{{.Id}}' $(IMAGE))" \
	    -e WINCE_DEFAULT_ARGS="$(strip $(if $(MODULE),--module $(MODULE)) $(if $(TIMEOUT_MS),--timeout-ms $(TIMEOUT_MS)))" \
	    -e WINCE_PROFILE="$(PROFILE)" $(IMAGE) bash /source/tests/sdk.sh $@
	@if [ "$@" = test-host ]; then WINCE_SAMPLE=target/wince/host-fixture.jsonl python3 -B -m unittest discover -s tests -p 'test_*.py'; fi

test-signing: check-ce
	cargo build --offline --locked -p cargo-wince
	bash tests/signing/host.sh target/debug/cargo-wince target/wince/bin/signing-wince.exe target/wince/bin/signing-fixture.dll

report:
	python3 -B tests/report.py "$(REPORT)" $(if $(BASELINE),--baseline "$(BASELINE)")

# Stage fresh isolated builds with a prepared CA bundle before signing.
.PHONY: runtime-cabs
runtime-cabs:
	bash tools/package-runtime-cabs.sh "$(CAB_INPUTS)" target
