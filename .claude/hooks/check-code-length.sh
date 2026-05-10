#!/bin/bash
# Hook: Check Rust code length constraints after Edit/Write
# - Functions over 40 lines → WARN
# - Files over 500 lines → WARN
# - unwrap()/expect()/panic!() in non-test code → BLOCK

# Get the file path from the hook input
INPUT=$(cat)
FILE_PATH=$(echo "$INPUT" | grep -o '"file_path":"[^"]*"' | head -1 | cut -d'"' -f4)

# Only check .rs files
if [[ ! "$FILE_PATH" =~ \.rs$ ]]; then
    exit 0
fi

# Skip if file doesn't exist
if [[ ! -f "$FILE_PATH" ]]; then
    exit 0
fi

WARNINGS=""
ERRORS=""

# 1. Check file length (warn over 500 lines)
LINE_COUNT=$(wc -l < "$FILE_PATH")
if [[ $LINE_COUNT -gt 500 ]]; then
    WARNINGS="${WARNINGS}[LENGTH] File is ${LINE_COUNT} lines (limit: 500). Consider splitting into smaller modules.\n"
fi

# 2. Check function length (warn over 40 lines)
LONG_FUNCS=$(awk '
/^[[:space:]]*(pub(\(crate\))?\s+)?(async\s+)?fn\s+/ {
    if (name != "" && count > 40) {
        printf "  - %s (line %d, %d lines)\n", name, start, count
    }
    # Extract function name
    match($0, /fn\s+([a-zA-Z_][a-zA-Z0-9_]*)/, arr)
    name = arr[1]
    start = NR
    count = 0
}
{ count++ }
END {
    if (name != "" && count > 40) {
        printf "  - %s (line %d, %d lines)\n", name, start, count
    }
}' "$FILE_PATH")

if [[ -n "$LONG_FUNCS" ]]; then
    WARNINGS="${WARNINGS}[FUNCTION LENGTH] Functions exceeding 40 lines:\n${LONG_FUNCS}\n"
fi

# 3. Check for unwrap()/expect()/panic!() outside test modules
# Skip lines inside #[cfg(test)] mod tests blocks and #[test] functions
IN_TEST=0
VIOLATIONS=""
LINE_NUM=0
while IFS= read -r line; do
    LINE_NUM=$((LINE_NUM + 1))

    # Track test module boundaries
    if echo "$line" | grep -q '#\[cfg(test)\]'; then
        IN_TEST=1
        continue
    fi
    if echo "$line" | grep -q '#\[test\]'; then
        IN_TEST=1
        continue
    fi

    # Skip if in test code
    if [[ $IN_TEST -eq 1 ]]; then
        # Reset after closing brace at column 0 (end of test module)
        if echo "$line" | grep -q '^}'; then
            IN_TEST=0
        fi
        continue
    fi

    # Skip comments
    if echo "$line" | grep -q '^\s*//'; then
        continue
    fi

    # Check for unwrap()
    if echo "$line" | grep -q '\.unwrap()'; then
        VIOLATIONS="${VIOLATIONS}  - line ${LINE_NUM}: .unwrap() → use ? or unwrap_or_default()\n"
    fi

    # Check for expect()
    if echo "$line" | grep -q '\.expect('; then
        VIOLATIONS="${VIOLATIONS}  - line ${LINE_NUM}: .expect() → use .context() with anyhow or map_err()\n"
    fi

    # Check for panic!()
    if echo "$line" | grep -q 'panic!('; then
        VIOLATIONS="${VIOLATIONS}  - line ${LINE_NUM}: panic!() → return an error instead\n"
    fi
done < "$FILE_PATH"

if [[ -n "$VIOLATIONS" ]]; then
    ERRORS="${ERRORS}[SAFETY] Found unwrap/expect/panic in production code:\n${VIOLATIONS}"
fi

# Output results
if [[ -n "$ERRORS" ]]; then
    echo "BLOCKED"
    echo ""
    echo "=== Code Quality Gate FAILED ==="
    echo -e "$ERRORS"
    if [[ -n "$WARNINGS" ]]; then
        echo -e "$WARNINGS"
    fi
    echo "Fix these issues before proceeding."
    exit 1
fi

if [[ -n "$WARNINGS" ]]; then
    echo "=== Code Quality Warnings ==="
    echo -e "$WARNINGS"
    echo "Consider addressing these in your next pass."
fi

exit 0
