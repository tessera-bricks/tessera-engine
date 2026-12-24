# Tessera engine commands. `make` alone lists them.
CARGO ?= $(shell command -v cargo || echo $(HOME)/.cargo/bin/cargo)
export PATH := $(HOME)/.cargo/bin:$(PATH)

PORT ?= 8000
LDRAW ?= $(HOME)/Library/Application Support/Tessera/ldraw

.DEFAULT_GOAL := help
.PHONY: help web dev demo-test pack test check-wasm check-windows check-linux check targets clean clean-web

help: ## List the commands
	@if [ -t 1 ] && [ -z "$$NO_COLOR" ]; then \
	  b=$$(printf '\033[1m'); c=$$(printf '\033[36m'); y=$$(printf '\033[33m'); d=$$(printf '\033[2m'); r=$$(printf '\033[0m'); \
	fi; \
	printf '\n%sTessera engine%s  %smake <command> [VARIABLE=value]%s\n' "$$b" "$$r" "$$d" "$$r"; \
	awk -v b="$$b" -v c="$$c" -v y="$$y" -v r="$$r" -F':.*## ' \
	  '/^##@/{printf "\n%s%s%s%s\n", b, y, substr($$0,5), r} /^[a-z-]+:.*## /{printf "  %s%-15s%s %s\n", c, $$1, r, $$2}' $(firstword $(MAKEFILE_LIST)); \
	printf '\n%s%sVariables%s\n' "$$b" "$$y" "$$r"; \
	printf "  $$c%-15s$$r %s\n" PORT "of dev ($(PORT))" LDRAW "LDraw library ($(LDRAW))"; \
	printf '\n%sExample%s  make dev PORT=8080\n\n' "$$d" "$$r"

##@ Viewer
web: ## Build the viewer into web/dist (wasm, element, demo; LDRAW for the demo's library)
	LDRAWDIR="$(LDRAW)" web/build.sh

dev: ## Serve web/dist on http://127.0.0.1:PORT/demo/ (builds the wasm if missing)
	LDRAWDIR="$(LDRAW)" web/dev.sh $(PORT)

pack: ## The npm package @tessera/viewer (tarball in web/dist/)
	web/build.sh --no-ldraw
	cd web/dist && npm pack

demo-test: ## Tests of the <tessera-viewer> element and of the acceptance scripts (node)
	cd web && node --test test/*.test.mjs

##@ Check
test: ## Rust tests of this workspace
	$(CARGO) test --workspace

check: ## Core, engine and studio (needs the whole Tessera folder)
	../scripts/check-all.sh

targets: ## Install the Rust targets used by the checks
	rustup target add wasm32-unknown-unknown x86_64-pc-windows-msvc x86_64-unknown-linux-gnu

check-wasm: ## Type check for the browser
	$(CARGO) check -p tessera-web --target wasm32-unknown-unknown

check-windows: ## Type check for Windows (no binary)
	$(CARGO) check --workspace --target x86_64-pc-windows-msvc

check-linux: ## Type check for Linux (no binary)
	$(CARGO) check --workspace --target x86_64-unknown-linux-gnu

##@ Clean
clean: ## Remove all build outputs (target/ is large: a full rebuild follows)
	$(CARGO) clean
	rm -rf web/dist

clean-web: ## Remove only web/dist
	rm -rf web/dist
