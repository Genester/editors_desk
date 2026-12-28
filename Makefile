SHELL := /bin/bash
.DEFAULT_GOAL := help

# rustup installs here but may not be on PATH for non-login shells.
export PATH := $(HOME)/.cargo/bin:$(PATH)

# Ports used by local development (keep in sync with README and compose.yaml).
BACKEND_PORT ?= 8080
FRONTEND_PORT ?= 5173

.PHONY: help install dev dev-backend dev-frontend check build test test-backend test-frontend lint fmt clean \
        setup-whisper package backup restore docker-build docker-up docker-up-whisper docker-down \
        docker-logs e2e

# Keep in sync with dirs::data_dir() in backend/src/config.rs.
ifeq ($(shell uname -s),Darwin)
DATA_DIR ?= $(HOME)/Library/Application Support/editors-desk
else
DATA_DIR ?= $(HOME)/.local/share/editors-desk
endif

WHISPER_DIR ?= $(DATA_DIR)/tools/whisper
WHISPER_MODEL ?= ggml-base.en.bin
BACKUP_DIR ?= $(HOME)/.local/share/editors-desk-backups
DOCKER_TARGET ?= runtime
# The image must match the installed Playwright, so take the version from there.
PLAYWRIGHT_VERSION := $(shell sed -n 's/.*"@playwright\/test": *"[^0-9]*\([0-9.]*\)".*/\1/p' frontend/package.json)
PLAYWRIGHT_IMAGE ?= mcr.microsoft.com/playwright:v$(PLAYWRIGHT_VERSION)-noble

help: ## Show this help
	@grep -E '^[a-zA-Z_-]+:.*?## ' $(MAKEFILE_LIST) | \
		awk 'BEGIN {FS = ":.*?## "}; {printf "  \033[36m%-16s\033[0m %s\n", $$1, $$2}'

install: ## Install frontend dependencies
	cd frontend && bun install

dev: ## Run backend and frontend together (Ctrl-C stops both)
	@trap 'kill 0' INT TERM EXIT; \
	(cd backend && HOST=127.0.0.1 PORT=$(BACKEND_PORT) cargo run) & \
	(cd frontend && bun run dev --port $(FRONTEND_PORT)) & \
	wait

dev-backend: ## Run the Rust backend (default port 8080)
	cd backend && HOST=127.0.0.1 PORT=$(BACKEND_PORT) cargo run

dev-frontend: ## Run the Vite dev server (default port 5173)
	cd frontend && bun run dev --port $(FRONTEND_PORT)

check: ## Type-check / compile both sides without producing release artifacts
	cd backend && cargo check
	cd frontend && bunx tsc -b

build: ## Build release backend and production frontend bundle
	cd backend && cargo build --release
	cd frontend && bun run build

package: ## Build a single release binary with the embedded UI
	cd frontend && bun install && bun run build
	rm -rf backend/static
	mkdir -p backend/static
	cp -r frontend/dist/. backend/static/
	cd backend && cargo build --release --features embed-ui
	@echo "Single binary: backend/target/release/editors_desk_backend"

test: test-backend test-frontend ## Run backend and frontend tests

test-backend: ## Run Rust unit and integration tests
	cd backend && cargo test

test-frontend: ## Run frontend component/unit tests with Vitest
	cd frontend && bun run test

lint: ## Lint backend (clippy) and frontend (oxlint)
	cd backend && cargo clippy --all-targets -- -D warnings
	cd frontend && bun run lint

fmt: ## Format Rust and frontend code
	cd backend && cargo fmt
	cd frontend && bun run format

setup-whisper: ## Build whisper.cpp and download the base.en model (needs cmake + git)
	@mkdir -p "$(WHISPER_DIR)"
	@if [ ! -d "$(WHISPER_DIR)/src" ]; then git clone --depth 1 https://github.com/ggml-org/whisper.cpp "$(WHISPER_DIR)/src"; fi
	@command -v cmake >/dev/null || { echo "cmake is required: https://cmake.org/download/"; exit 1; }
	cmake -B "$(WHISPER_DIR)/src/build" -S "$(WHISPER_DIR)/src" -DCMAKE_BUILD_TYPE=Release -DWHISPER_BUILD_TESTS=OFF
	cmake --build "$(WHISPER_DIR)/src/build" -j --target whisper-cli
	@ln -sf "$(WHISPER_DIR)/src/build/bin/whisper-cli" "$(WHISPER_DIR)/whisper-cli"
	@if [ ! -f "$(WHISPER_DIR)/$(WHISPER_MODEL)" ]; then \
		curl -L -o "$(WHISPER_DIR)/$(WHISPER_MODEL)" \
		https://huggingface.co/ggerganov/whisper.cpp/resolve/main/$(WHISPER_MODEL); \
	fi
	@echo "Whisper ready: $(WHISPER_DIR)"

clean: ## Remove build artifacts and installed frontend dependencies
	cd backend && cargo clean
	rm -rf frontend/dist frontend/node_modules backend/static

backup: ## Back up the data directory (stop the server first)
	@if [ ! -d "$(DATA_DIR)" ]; then echo "No data directory at $(DATA_DIR)"; exit 1; fi
	@mkdir -p "$(BACKUP_DIR)"
	tar -czf "$(BACKUP_DIR)/editors-desk-$$(date +%Y%m%d-%H%M%S).tar.gz" \
		-C "$$(dirname "$(DATA_DIR)")" "$$(basename "$(DATA_DIR)")"
	@echo "Backup written to $(BACKUP_DIR)"

restore: ## Restore a backup: make restore BACKUP=path/to/backup.tar.gz
	@if [ -z "$(BACKUP)" ]; then echo "usage: make restore BACKUP=path/to/backup.tar.gz"; exit 1; fi
	@if [ -d "$(DATA_DIR)" ]; then echo "$(DATA_DIR) already exists; move it aside first."; exit 1; fi
	tar -xzf "$(BACKUP)" -C "$$(dirname "$(DATA_DIR)")"
	@echo "Restored to $(DATA_DIR)"

docker-build: ## Build the container image (DOCKER_TARGET=runtime by default)
	DOCKER_TARGET=$(DOCKER_TARGET) docker compose build

docker-up: ## Build and start the single-container app on :8080
	DOCKER_TARGET=$(DOCKER_TARGET) docker compose up -d --build

docker-up-whisper: ## Build/start the app with bundled Whisper (base.en, larger image)
	DOCKER_TARGET=runtime-whisper docker compose up -d --build

docker-down: ## Stop the stack and remove containers
	docker compose down

docker-logs: ## Follow logs from all services
	docker compose logs -f

e2e: ## Run Playwright smoke tests in Docker against the app container on :8080
	cd frontend && bun install --frozen-lockfile
	docker compose up -d --build
	@echo "Waiting for http://127.0.0.1:$(BACKEND_PORT)/api/health"
	@for i in $$(seq 1 120); do \
		curl -fsS http://127.0.0.1:$(BACKEND_PORT)/api/health >/dev/null 2>&1 && break; \
		sleep 1; \
	done
	docker run --rm --network host \
		--user "$(shell id -u):$(shell id -g)" \
		-e HOME=/tmp \
		-e E2E_BASE_URL=http://127.0.0.1:$(BACKEND_PORT) \
		-v "$(CURDIR)/frontend:/work" -w /work \
		$(PLAYWRIGHT_IMAGE) npx playwright test $(E2E_ARGS)
