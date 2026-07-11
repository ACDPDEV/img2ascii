#!/bin/bash
# gif2headers.sh - Extract frames from GIF and convert to C++ headers
# Usage: ./gif2headers.sh <input.gif> [frames_to_extract] [output_base_name] [width] [height] [--single-file] [--bg COLOR]
# Example: ./gif2headers.sh animation.gif 10 my_anim 80 60 --single-file --bg "#1a1a2e"

echo "DEPRECATED: use 'img2ascii gif2headers' instead" >&2

set -euo pipefail

# Detect OS and pick binary
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
if [[ "$OSTYPE" == "msys" || "$OSTYPE" == "cygwin" || "$OSTYPE" == "win32" ]]; then
    IMG2ASCII="$SCRIPT_DIR/img2ascii-windows.exe"
else
    IMG2ASCII="$SCRIPT_DIR/img2ascii-linux"
fi

# Check binary exists
if [[ ! -f "$IMG2ASCII" ]]; then
    echo "Error: Binary not found: $IMG2ASCII"
    exit 1
fi

# Parse arguments
INPUT_GIF="${1:-}"
FRAMES="${2:-10}"
BASE_NAME="${3:-}"
WIDTH="${4:-55}"
HEIGHT="${5:-55}"
SINGLE_FILE="${6:-}"
BG_COLOR=""

# Parse remaining flags
shift 6 2>/dev/null || true
while [[ $# -gt 0 ]]; do
    case "$1" in
        --bg)
            BG_COLOR="$2"
            shift 2
            ;;
        --single-file)
            SINGLE_FILE="--single-file"
            shift
            ;;
        *)
            shift
            ;;
    esac
done

# Also handle --single-file in positional arg 6
if [[ "$SINGLE_FILE" == "--single-file" ]]; then
    SINGLE_FILE="--single-file"
fi

if [[ -z "$INPUT_GIF" ]]; then
    echo "Usage: $0 <input.gif> [frames_to_extract] [output_base_name] [width] [height] [--single-file] [--bg COLOR]"
    echo "Example: $0 animation.gif 10 my_anim 80 60 --single-file --bg '#1a1a2e'"
    echo "Defaults: frames=10, base_name=input_filename, width=55, height=55"
    echo "Options:"
    echo "  --single-file      Combine all headers into one file instead of multiple"
    echo "  --bg COLOR         Background color for transparent pixels (hex: #FF0000 or RGB: 255,0,0)"
    exit 1
fi

if [[ ! -f "$INPUT_GIF" ]]; then
    echo "Error: Input file not found: $INPUT_GIF"
    exit 1
fi

# Validate width/height are numbers
if ! [[ "$WIDTH" =~ ^[0-9]+$ ]] || ! [[ "$HEIGHT" =~ ^[0-9]+$ ]]; then
    echo "Error: Width and height must be positive integers"
    exit 1
fi

# Check for --single-file flag
if [[ "$SINGLE_FILE" == "--single-file" ]]; then
    SINGLE_FILE_MODE=true
else
    SINGLE_FILE_MODE=false
fi

# Derive base name from input if not provided
if [[ -z "$BASE_NAME" ]]; then
    BASE_NAME=$(basename "$INPUT_GIF" .gif)
fi

# Output directories
FRAMES_DIR="${BASE_NAME}_frames"
OUTPUT_DIR="${BASE_NAME}"

echo "=== GIF to C++ Headers Pipeline ==="
echo "Input:          $INPUT_GIF"
echo "Frames:         $FRAMES"
echo "Base name:      $BASE_NAME"
echo "Width:          $WIDTH"
echo "Height:         $HEIGHT"
echo "Background:     ${BG_COLOR:-<none>}"
echo "Single file:    $SINGLE_FILE_MODE"
echo "Frames dir:     $FRAMES_DIR"
echo "Output dir:     $OUTPUT_DIR"
echo "Binary:         $IMG2ASCII"
echo ""

# Step 1: Extract frames from GIF
echo "Step 1: Extracting $FRAMES frames from GIF..."
"$IMG2ASCII" gif --input "$INPUT_GIF" --frames "$FRAMES" --output-dir "$FRAMES_DIR"

if [[ $? -ne 0 ]]; then
    echo "Error: Frame extraction failed"
    exit 1
fi

echo "Frames extracted to $FRAMES_DIR/"
echo ""

# Step 2: Create output directory for headers
mkdir -p "$OUTPUT_DIR"

# Step 3: Convert each frame to C++ header
echo "Step 2: Converting frames to C++ headers..."

# Find all extracted frame files (sorted)
frame_files=("$FRAMES_DIR"/frame_*.png)
frame_count=${#frame_files[@]}

if [[ $frame_count -eq 0 ]]; then
    echo "Error: No frames found in $FRAMES_DIR/"
    exit 1
fi

echo "Found $frame_count frames to process"
echo ""

# Track header names for barrel
header_names=()

for i in "${!frame_files[@]}"; do
    frame_file="${frame_files[$i]}"
    # Zero-padded index: 00, 01, 02...
    idx=$(printf "%02d" "$i")
    header_name="${BASE_NAME}${idx}"
    header_names+=("$header_name")
    
    echo "  Processing frame $idx: $(basename "$frame_file") -> ${header_name}.h"
    
    BG_ARG=""
    if [[ -n "$BG_COLOR" ]]; then
        BG_ARG="--bg $BG_COLOR"
    fi
    "$IMG2ASCII" "$frame_file" --name "$header_name" --width "$WIDTH" --height "$HEIGHT" $BG_ARG
    
    # Move generated header to output directory
    if [[ -f "${header_name}.h" ]]; then
        mv "${header_name}.h" "$OUTPUT_DIR/"
    else
        echo "    Warning: Header not generated for $frame_file"
    fi
done

echo ""

# Step 4: Generate barrel header or single file
if [[ "$SINGLE_FILE_MODE" == "true" ]]; then
    echo "Step 3: Combining all headers into single file..."
    SINGLE_FILE_NAME="${BASE_NAME}.h"
    
    # Start with shared preamble
    cat > "$OUTPUT_DIR/$SINGLE_FILE_NAME" <<EOF
#pragma once

#include <string>
#include <vector>

using namespace std;

EOF
    
    # Append each frame's data (skip preamble: pragma, includes, using — 7 lines)
    for header in "${header_names[@]}"; do
        if [[ -f "$OUTPUT_DIR/${header}.h" ]]; then
            echo "// --- ${header} ---" >> "$OUTPUT_DIR/$SINGLE_FILE_NAME"
            tail -n +8 "$OUTPUT_DIR/${header}.h" >> "$OUTPUT_DIR/$SINGLE_FILE_NAME"
            echo "" >> "$OUTPUT_DIR/$SINGLE_FILE_NAME"
        fi
    done
    
    echo "  Single file created: $SINGLE_FILE_NAME"
else
    echo "Step 3: Generating barrel header..."
    BARREL_NAME="${BASE_NAME}_barrel"

    # Join header names with comma for --sprites arg
    sprites_list=$(IFS=,; echo "${header_names[*]}")
    "$IMG2ASCII" barrel --name "$BARREL_NAME" --sprites "$sprites_list"

    # Move barrel header to output directory
    if [[ -f "${BARREL_NAME}.h" ]]; then
        mv "${BARREL_NAME}.h" "$OUTPUT_DIR/"
        echo "  Barrel header created: ${BARREL_NAME}.h"
    else
        echo "    Warning: Barrel header not generated"
    fi
fi

echo ""
echo "=== Done ==="
echo "Headers created in $OUTPUT_DIR/:"
ls -1 "$OUTPUT_DIR"/*.h 2>/dev/null | wc -l
echo "files"

# Optional: Clean up frames directory
read -p "Delete temporary frames directory ($FRAMES_DIR)? [y/N] " -n 1 -r
echo
if [[ $REPLY =~ ^[Yy]$ ]]; then
    rm -rf "$FRAMES_DIR"
    echo "Cleaned up $FRAMES_DIR"
fi