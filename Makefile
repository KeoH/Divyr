.DEFAULT_GOAL := help

UV ?= uv
CARGO ?= cargo
PYTHON ?= python3
NPM ?= npm

ENGINE_DIR := engine
IDE_DIR := ide
DOCS_DIR := docs-site
SMOKE_FRAMES ?= 120
PROJECT ?= examples/shmup_demo
DEBUG_PORT ?= 19890

.PHONY: help sync \
	run run-ide run-ide-debug run-shmup run-platformer run-ui run-platformer-25d run-dungeon-3d run-lumen-crypt run-project run-debug run-docs docs \
	test test-engine test-ide smoke check \
	build build-ide build-ide-debug build-docs deb appimage package assets \
	clean clean-venv

help: ## Show this help message
	@awk 'BEGIN {FS = ":.*##"; printf "\n\033[1mDivyr Studio & Engine\033[0m\n\nUsage: make <target> [VAR=value]\n"} \
		/^##@/ { printf "\n\033[1m%s\033[0m\n", substr($$0, 5) } \
		/^[a-zA-Z0-9_-]+:.*?##/ { printf "  \033[36m%-18s\033[0m %s\n", $$1, $$2 } \
		END { printf "\nVariables:\n  PROJECT=%s  DEBUG_PORT=%s  SMOKE_FRAMES=%s\n\n", "$(PROJECT)", "$(DEBUG_PORT)", "$(SMOKE_FRAMES)" }' $(MAKEFILE_LIST)

##@ Setup
sync: ## Sync Python engine dependencies with uv
	cd $(ENGINE_DIR) && $(UV) sync

##@ Run
run: run-ide ## Run Divyr Studio IDE (release mode)

run-ide: ## Run Divyr Studio IDE (release mode)
	cd $(IDE_DIR) && $(CARGO) run --release

run-ide-debug: ## Run Divyr Studio IDE (debug mode)
	cd $(IDE_DIR) && $(CARGO) run

run-shmup: ## Run the vertical shoot'em up demo
	$(UV) run --project $(ENGINE_DIR) divyr run examples/shmup_demo

run-platformer: ## Run the 2D platformer demo
	$(UV) run --project $(ENGINE_DIR) divyr run examples/platformer_demo

run-ui: ## Run the declarative UI toolkit demo
	$(UV) run --project $(ENGINE_DIR) divyr run examples/ui_demo

run-platformer-25d: ## Run the 2.5D platformer demo (3D level + 2D sprites)
	$(UV) run --project $(ENGINE_DIR) divyr run examples/platformer_25d_demo

run-dungeon-3d: ## Run the 3D action/dungeon demo
	$(UV) run --project $(ENGINE_DIR) divyr run examples/dungeon_3d_demo

run-lumen-crypt: ## Run the 2D dynamic lighting dungeon demo
	$(UV) run --project $(ENGINE_DIR) divyr run examples/lumen_crypt_demo

run-project: ## Run a project (override with PROJECT=path/to/game)
	$(UV) run --project $(ENGINE_DIR) divyr run $(PROJECT)

run-debug: ## Run a project with IPC debug server (PROJECT=... DEBUG_PORT=19890)
	$(UV) run --project $(ENGINE_DIR) divyr run $(PROJECT) --debug-port $(DEBUG_PORT)

docs: run-docs ## Run Astro documentation dev server

run-docs: ## Run Astro documentation dev server (docs-site/)
	cd $(DOCS_DIR) && $(NPM) run dev

##@ Test & Verify
test: test-engine test-ide ## Run all engine and IDE tests

test-engine: ## Run Python engine test suite (headless)
	cd $(ENGINE_DIR) && SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy $(UV) run pytest -v

test-ide: ## Run Rust IDE tests
	cd $(IDE_DIR) && $(CARGO) test

smoke: ## Run headless smoke tests on all 7 example games
	SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy $(UV) run --project $(ENGINE_DIR) divyr run examples/shmup_demo --headless --max-frames $(SMOKE_FRAMES)
	SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy $(UV) run --project $(ENGINE_DIR) divyr run examples/platformer_demo --headless --max-frames $(SMOKE_FRAMES)
	SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy $(UV) run --project $(ENGINE_DIR) divyr run examples/ui_demo --headless --max-frames $(SMOKE_FRAMES)
	SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy $(UV) run --project $(ENGINE_DIR) divyr run examples/platformer_25d_demo --headless --max-frames $(SMOKE_FRAMES)
	SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy $(UV) run --project $(ENGINE_DIR) divyr run examples/dungeon_3d_demo --headless --max-frames $(SMOKE_FRAMES)
	SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy $(UV) run --project $(ENGINE_DIR) divyr run examples/lumen_crypt_demo --headless --max-frames $(SMOKE_FRAMES)
	SDL_VIDEODRIVER=dummy SDL_AUDIODRIVER=dummy $(UV) run --project $(ENGINE_DIR) divyr run examples/styx_arena_demo --headless --max-frames $(SMOKE_FRAMES)

check: test build-ide-debug smoke ## Run full verification (tests, IDE build, headless smoke tests)

##@ Build & Package
build: build-ide ## Build Divyr Studio IDE (release mode)

build-ide: ## Build Divyr Studio IDE (release mode)
	cd $(IDE_DIR) && $(CARGO) build --release

build-ide-debug: ## Build Divyr Studio IDE (debug mode)
	cd $(IDE_DIR) && $(CARGO) build

build-docs: ## Build Astro documentation site (docs-site/dist/)
	cd $(DOCS_DIR) && $(NPM) run build

deb: ## Build Ubuntu/Debian .deb package in dist/
	./packaging/build-deb.sh

appimage: ## Build portable Linux .AppImage package in dist/
	./packaging/build-appimage.sh

package: ## Build both .deb and .AppImage packages in dist/
	./packaging/build-deb.sh && ./packaging/build-appimage.sh --skip-build

assets: ## Regenerate example sprites and retro WAV SFX
	$(PYTHON) examples/generate_assets.py

##@ Maintenance
clean: ## Clean Rust target, packages, coverage reports, and Python caches
	cd $(IDE_DIR) && $(CARGO) clean
	rm -f dist/*.deb dist/*.AppImage
	rm -rf coverage-python coverage-rust
	find $(ENGINE_DIR) -type d \( -name "__pycache__" -o -name ".pytest_cache" \) -prune -exec rm -rf {} +

clean-venv: ## Remove the Python engine virtual environment (.venv)
	rm -rf $(ENGINE_DIR)/.venv
