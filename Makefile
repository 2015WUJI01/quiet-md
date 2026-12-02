# Developer shortcuts. Thin wrappers over the existing cargo commands and
# scripts/ (see CONTRIBUTING.md); nothing here changes the build itself.
#
#   make build   release build (target/release/quiet_md)
#   make dev     build, then launch Quiet.md Preview.app on an isolated library
#   make check   tests + clippy (scripts/check.sh)
#   make clean   cargo clean
#
# `make dev LIB=<path>` uses another library for the preview. The default lives
# under dist-preview/ (git-ignored) so it never touches your real notes.

LIB ?= $(CURDIR)/dist-preview/library

.PHONY: help build dev check clean

help:
	@echo "make build   cargo build --release --locked"
	@echo "make dev     build, then launch Quiet.md Preview.app (library: $(LIB))"
	@echo "make check   scripts/check.sh (tests + clippy)"
	@echo "make clean   cargo clean"

build:
	cargo build --release --locked

dev: build
	@mkdir -p "$(LIB)"
	QUIET_MD_HOME="$(LIB)" scripts/preview.sh

check:
	scripts/check.sh

clean:
	cargo clean
