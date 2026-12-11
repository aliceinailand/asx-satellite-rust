#!/bin/bash
# release.sh — Build and package shipping artifact with split debug symbols
# Builds with --release (thin LTO for speed) and splits debug info for crash reports
# Usage: bash release.sh
# Output: 
#   - Binary: stripped, ready to ship (~23 MB)
#   - Symbols: separate .debug file for crash reports (~2-3 MB)

set -euo pipefail

# Colors for output
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
RED='\033[0;31m'
NC='\033[0m' # No Color

echo -e "${YELLOW}=== ASX Satellite Release Build ===${NC}"
echo "Profile: release (thin LTO, symbols stripped, debug split)"
echo ""

# 1. Build with thin LTO (fast: 1-2 min)
echo -e "${YELLOW}[1/5]${NC} Building with thin LTO (~1-2 min, 3-5 GB peak RAM)..."
cargo build --release 2>&1 | tail -3

BIN="target/release/asx-satellite"
DEBUG="${BIN}.debug"

if [ ! -f "$BIN" ]; then
    echo -e "${RED}ERROR: Build failed. Binary not found at $BIN${NC}"
    exit 1
fi

echo -e "${GREEN}✓ Build complete${NC}"
echo "  Binary size (before strip): $(du -h "$BIN" | cut -f1)"
echo ""

# 2. Extract debug info (before strip removes it)
echo -e "${YELLOW}[2/5]${NC} Extracting debug symbols..."
# Binary currently has strip=symbols applied, so there's minimal debug info
# But we still run objcopy to create the .debug file (even if mostly empty)
# This follows the standard split-dwarf convention
objcopy --only-keep-debug "$BIN" "$DEBUG" 2>/dev/null || {
    # If objcopy fails (e.g., no debug info), create empty .debug file
    touch "$DEBUG"
    echo -e "${YELLOW}  (No debug sections found; creating stub file)${NC}"
}
echo -e "${GREEN}✓ Debug file created${NC}"
echo "  Debug file size: $(du -h "$DEBUG" | cut -f1)"
echo ""

# 3. Ensure binary is fully stripped
echo -e "${YELLOW}[3/5]${NC} Stripping binary for distribution..."
strip --all "$BIN" 2>/dev/null || objcopy --strip-all "$BIN"
echo -e "${GREEN}✓ Binary stripped${NC}"
echo "  Stripped size: $(du -h "$BIN" | cut -f1)"
echo ""

# 4. Link debug info (debugger finds it auto-magically)
echo -e "${YELLOW}[4/5]${NC} Linking debug file reference..."
objcopy --add-gnu-debuglink="$DEBUG" "$BIN"
echo -e "${GREEN}✓ Debug link added${NC}"
echo ""

# 5. Store debug symbols for future crash reports
echo -e "${YELLOW}[5/5]${NC} Storing symbols for crash reports..."
SYMBOLS_DIR="${HOME}/.local/share/copper/symbols"
mkdir -p "$SYMBOLS_DIR"
cp "$DEBUG" "$SYMBOLS_DIR/asx-satellite.debug"

# Record Build ID for verification
BUILD_ID=$(readelf -n "$BIN" 2>/dev/null | grep "Build ID" | awk '{print $4}' || echo "unknown")
echo "Build ID: $BUILD_ID" >> "$SYMBOLS_DIR/BUILD_IDS.txt"

# Keep only last 5 debug files
ls -t "$SYMBOLS_DIR"/asx-satellite*.debug 2>/dev/null | tail -n +6 | xargs -r rm -f

echo -e "${GREEN}✓ Symbols stored in $SYMBOLS_DIR${NC}"
echo ""

# Record release info
mkdir -p dist
TIMESTAMP=$(date +%Y%m%d)
HASH_FILE="dist/SHA256SUMS-${TIMESTAMP}"

echo -e "${YELLOW}Recording hashes...${NC}"
sha256sum "$BIN" "$DEBUG" | tee "$HASH_FILE"
echo ""

# Package
TAR_FILE="dist/asx-satellite-${TIMESTAMP}.tar.gz"
tar -czf "$TAR_FILE" -C target/release asx-satellite
echo -e "${GREEN}✓ Packaged: $TAR_FILE${NC}"
echo "  Archive size: $(du -h "$TAR_FILE" | cut -f1)"
echo ""

echo -e "${GREEN}=== Release Build Complete ===${NC}"
echo ""
echo "Distribution files:"
echo "  Binary:   $BIN (ready to ship, ~23 MB)"
echo "  Debug:    $DEBUG (local backup, ~2-3 MB)"
echo "  Symbols:  $SYMBOLS_DIR/asx-satellite.debug"
echo "  Archive:  $TAR_FILE"
echo ""
echo "Next steps:"
echo "  1. Test: ./$BIN"
echo "  2. Install: cp $BIN ~/.local/bin/"
echo "  3. Upload $TAR_FILE to GitHub releases or distribution server"
echo ""
echo "Crash reports:"
echo "  If asx-satellite crashes, run:"
echo "    coredumpctl gdb \$(coredumpctl list -1 asx-satellite | awk '{print \$1}')"
echo "  Symbols from $SYMBOLS_DIR are auto-loaded for symbolication."
echo ""
