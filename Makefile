IMAGE := rust-wince-sdk:dev
CONTAINER := rust-wince-dev

.DEFAULT_GOAL := help

.PHONY: help build rebuild shell stop clean

help:
	@echo "make build   - Build SDK image"
	@echo "make rebuild - Rebuild SDK without cache"
	@echo "make shell   - Enter development container"
	@echo "make stop    - Stop development container"
	@echo "make clean   - Remove development container"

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
