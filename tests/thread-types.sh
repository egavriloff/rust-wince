# Compile the positive control first so setup errors cannot count as rejections.
cargo check --offline --locked -p wince
deps=()
while read -r dir; do deps+=(-L "dependency=$dir"); done < <(
    find target/debug -type f \( -name '*.rmeta' -o -name '*.so' \) -printf '%h\n' | sort -u
)
check_types() {
    rustc --edition 2024 --crate-type lib --emit metadata -C panic=abort \
        "${deps[@]}" --extern wince="$(find target/debug -name 'libwince-*.rmeta' | head -1)" \
        tests/thread-types.rs "$@"
}
check_types
for case in escape short nested send guard lazy local; do
    if check_types --cfg "$case" 2>diagnostic; then
        echo "Unexpected acceptance of $case" >&2
        exit 1
    fi
    case "$case" in
        escape|local) expected='lifetime may not live long enough' ;;
        short|nested) expected='E0373|E0597' ;;
        *) expected='E0277' ;;
    esac
    grep -Eq "$expected" diagnostic || { cat diagnostic >&2; exit 1; }
    echo "Rejected $case as expected"
done
