#!/bin/sh
# Linux smoke test. Run from the repository root with a built Glint binary.
set -eu
binary=${1:-rust/app/target/debug/glint}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/home"
# Stop on ordinary libc DNS and Internet socket calls, even if callers
# would otherwise swallow the error and silently use a fallback.
cc -x c -shared -fPIC -o "$work/guard.so" - <<'C'
#include <errno.h>
#include <netdb.h>
#include <sys/socket.h>
#include <unistd.h>
int socket(int domain, int type, int protocol) {
    if (domain == AF_INET || domain == AF_INET6) _exit(97);
    errno = EPERM;
    return -1;
}
int getaddrinfo(const char *name, const char *service,
                const struct addrinfo *hints, struct addrinfo **result) {
    _exit(98);
}
C
env -i HOME="$work/home" PATH="" LD_PRELOAD="$work/guard.so" "$binary" build \
    -d fixtures/excalidraw/content -c fixtures/excalidraw/glint.config.yaml -o "$work/site"
for font in rust/app/src/units/drawing_fonts/*; do
    cmp "$font" "$work/site/static/excalidraw/${font##*/}"
done
grep -q 'viewBox="-46 -46 352 297"' "$work/site/geometry.excalidraw.html"
grep -q 'font-family="GlintExcalifont, sans-serif"' "$work/site/map.excalidraw.html"
if grep -rFl SENTINEL "$work/site"; then
    echo 'Unexpected source or deleted content in published output' >&2
    exit 1
fi
