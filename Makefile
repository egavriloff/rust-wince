# SDK
IMAGE := rust-wince-sdk:dev
CONTAINER := rust-wince-dev

# Emulator
EMULATOR_DIR := $(CURDIR)/target/emulator
EMULATOR_INSTALL_DIR := $(CURDIR)/.local/emulator
CERF_DIR := $(EMULATOR_DIR)/cerf
CERF_BUILD_DIR := $(CERF_DIR)/build/Release/macos-arm64

.DEFAULT_GOAL := help

.PHONY: help build rebuild shell stop clean \
        emulator-build emulator-install emulator-clean emulator

help:
	@echo "SDK:"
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
	docker build -t $(IMAGE) ./toolchain

rebuild:
	docker build --no-cache -t $(IMAGE) ./toolchain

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
	test -d "$(CERF_BUILD_DIR)/CERF.app"
	mkdir -p "$(EMULATOR_INSTALL_DIR)"
	rsync -a \
		--exclude='*.log' \
		--exclude='ce_apps/' \
		--exclude='devices/' \
		--exclude='cerf.json' \
		"$(CERF_BUILD_DIR)/" \
		"$(EMULATOR_INSTALL_DIR)/"

emulator-clean:
	test -d "$(EMULATOR_INSTALL_DIR)/CERF.app"
	rm -rf "$(EMULATOR_DIR)"

emulator:
	open "$(EMULATOR_INSTALL_DIR)/CERF.app"
