#!/bin/bash
# release.sh — Build shipping artifact with fat LTO and split debug info
# Usage: bash release.sh
# Output: dist/asx-satellite-YYYYMMDD.tar.gz (stripped binary + separate debug file)

set -euo pipefail

# Colors for output
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
RED='\033[0;31m'
NC='\033[0m' # No Color

echo -e "${YELLOW}=== ASX Satellite Release Build ===${NC}"
echo "Profile: dist (fat LTO, line-tables debug info)"
echo ""

# 1. Build with fat LTO
echo -e "${YELLOW}[1/5]${NC} Building with fat LTO (5-15 min, 8-12 GB peak RAM)..."
cargo build --profile dist 2>&1 | tail -5

BIN="target/dist/asx-satellite"
DEBUG="${BIN}.debug"

if [ ! -f "$BIN" ]; then
    echo -e "${RED}ERROR: Build failed. Binary not found at $BIN${NC}"
    exit 1
fi

echo -e "${GREEN}✓ Build complete${NC}"
echo "  Binary size: $(du -h "$BIN" | cut -f1)"
echo ""

# 2. Extract debug info
echo -e "${YELLOW}[2/5]${NC} Extracting debug symbols..."
objcopy --only-keep-debug "$BIN" "$DEBUG"
echo -e "${GREEN}✓ Debug info extracted to $DEBUG${NC}"
echo "  Debug file size: $(du -h "$DEBUG" | cut -f1)"
echo ""

# 3. Strip the shipping binary completely
echo -e "${YELLOW}[3/5]${NC} Stripping binary for distribution..."
objcopy --strip-all "$BIN"
echo -e "${GREEN}✓ Binary stripped${NC}"
echo "  Stripped size: $(du -h "$BIN" | cut -f1)"
echo ""

# 4. Link debug info
echo -e "${YELLOW}[4/5]${NC} Linking debug symbols (debugger auto-finds them)..."
objcopy --add-gnu-debuglink="$DEBUG" "$BIN"
echo -e "${GREEN}✓ Debug link added${NC}"
echo ""

# 5. Record hashes and package
echo -e "${YELLOW}[5/5]${NC} Recording hashes and packaging..."
mkdir -p dist
TIMESTAMP=$(date +%Y%m%d)
HASH_FILE="dist/SHA256SUMS-${TIMESTAMP}"

sha256sum "$BIN" "$DEBUG" | tee "$HASH_FILE"
echo -e "${GREEN}✓ Hashes saved to $HASH_FILE${NC}"
echo ""

# Package
TAR_FILE="dist/asx-satellite-${TIMESTAMP}.tar.gz"
tar -czf "$TAR_FILE" -C target/dist asx-satellite
echo -e "${GREEN}✓ Packaged: $TAR_FILE${NC}"
echo "  Archive size: $(du -h "$TAR_FILE" | cut -f1)"
echo ""

echo -e "${GREEN}=== Release Build Complete ===${NC}"
echo ""
echo "Distribution files:"
echo "  Binary: $BIN (ready to ship)"
echo "  Debug:  $DEBUG (keep for crash reports)"
echo "  Tar:    $TAR_FILE"
echo ""
echo "Next steps:"
echo "  1. Test the binary: ./$BIN"
echo "  2. Upload $TAR_FILE to release server"
echo "  3. Keep $DEBUG for symbolication of crash reports"
echo ""
