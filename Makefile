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
