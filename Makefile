SHELL := /bin/bash
.DEFAULT_GOAL := help

# rustup installs here but may not be on PATH for non-login shells.
export PATH := $(HOME)/.cargo/bin:$(PATH)

# Ports used by local development (keep in sync with README and compose.yaml).
BACKEND_PORT ?= 8080
FRONTEND_PORT ?= 5173

.PHONY: help install dev dev-backend dev-frontend check build test test-backend test-frontend lint fmt clean \
        setup-whisper docker-build docker-up docker-down docker-logs

WHISPER_DIR ?= $(HOME)/.local/share/editors-desk/tools/whisper
WHISPER_MODEL ?= ggml-base.en.bin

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

test: test-backend test-frontend ## Run backend and frontend tests

test-backend: ## Run Rust unit and integration tests
	cd backend && cargo test

test-frontend: ## Run frontend component/unit tests with Vitest
	cd frontend && bun run test

lint: ## Lint backend (clippy) and frontend (oxlint)
	cd backend && cargo clippy --all-targets -- -D warnings
	cd frontend && bun run lint

fmt: ## Format Rust code
	cd backend && cargo fmt

setup-whisper: ## Build whisper.cpp and download the base.en model (needs cmake + git)
	@mkdir -p $(WHISPER_DIR)
	@if [ ! -d $(WHISPER_DIR)/src ]; then git clone --depth 1 https://github.com/ggml-org/whisper.cpp $(WHISPER_DIR)/src; fi
	@command -v cmake >/dev/null || { echo "cmake is required: https://cmake.org/download/"; exit 1; }
	cmake -B $(WHISPER_DIR)/src/build -S $(WHISPER_DIR)/src -DCMAKE_BUILD_TYPE=Release -DWHISPER_BUILD_TESTS=OFF
	cmake --build $(WHISPER_DIR)/src/build -j --target whisper-cli
	@ln -sf $(WHISPER_DIR)/src/build/bin/whisper-cli $(WHISPER_DIR)/whisper-cli
	@if [ ! -f $(WHISPER_DIR)/$(WHISPER_MODEL) ]; then \
		curl -L -o $(WHISPER_DIR)/$(WHISPER_MODEL) \
		https://huggingface.co/ggerganov/whisper.cpp/resolve/main/$(WHISPER_MODEL); \
	fi
	@echo "Whisper ready: $(WHISPER_DIR)"

clean: ## Remove build artifacts and installed frontend dependencies
	cd backend && cargo clean
	rm -rf frontend/dist frontend/node_modules

docker-build: ## Build container images
	docker compose build

docker-up: ## Start the stack in the background (frontend on :3000)
	docker compose up -d --build

docker-down: ## Stop the stack and remove containers
	docker compose down

docker-logs: ## Follow logs from all services
	docker compose logs -f
