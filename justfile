# ASX Satellite build automation

# Default: show help
default:
    @just --list

# Clean build (dev): thin LTO, fast iteration (~2-3 min on 64GB machine)
check:
    cargo clean
    cargo build --release

# Shipping build: fat LTO, maximum optimization (~10-15 min on 64GB machine)
# After build, extract debug symbols and strip binary
release:
    cargo clean
    cargo build --profile dist
    @echo "Build complete. Extracting debug symbols..."
    objcopy --only-keep-debug target/dist/asx-satellite target/dist/asx-satellite.debug
    objcopy --strip-all target/dist/asx-satellite
    objcopy --add-gnu-debuglink=target/dist/asx-satellite.debug target/dist/asx-satellite
    mkdir -p ~/.local/share/copper/symbols/
    cp target/dist/asx-satellite.debug ~/.local/share/copper/symbols/
    @echo "Debug symbols saved to ~/.local/share/copper/symbols/asx-satellite.debug"
    @ls -lh target/dist/asx-satellite

# Run tests
test:
    cargo test --lib
    cargo test --test roundtrip

# Run tests with output
test-verbose:
    cargo test --lib -- --nocapture
    cargo test --test roundtrip -- --nocapture

# Format code
fmt:
    cargo fmt --all

# Lint
lint:
    cargo clippy --all-targets --all-features -- -D warnings

# Full CI check: format, lint, test
check-all: fmt lint test

# Quick check: just lint and test (no format)
ci: lint test

# View binary info
info:
    @echo "=== ASX Satellite Build Info ==="
    @echo "Release (thin LTO):"
    @ls -lh target/release/asx-satellite 2>/dev/null || echo "  Not built"
    @echo ""
    @echo "Shipping (fat LTO):"
    @ls -lh target/dist/asx-satellite 2>/dev/null || echo "  Not built"
    @echo ""
    @file target/release/asx-satellite 2>/dev/null || true
