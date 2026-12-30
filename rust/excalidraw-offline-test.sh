#!/bin/sh
# Linux smoke test. Run from the repository root with a built Glint binary.
set -eu
binary=${1:-rust/app/target/debug/glint}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# Stop on ordinary libc DNS and Internet socket calls, even if callers
# would otherwise swallow the error and silently use a fallback.
cc -x c -shared -fPIC -o "$work/guard.so" - <<'C'
#include <errno.h>
#include <unistd.h>
#include <linux/filter.h>
#include <linux/seccomp.h>
#include <sys/prctl.h>
#include <sys/syscall.h>
// Block direct socket syscalls too, including those made by child threads.
__attribute__((constructor)) static void offline(void) {
    struct sock_filter rules[] = {
        BPF_STMT(BPF_LD | BPF_W | BPF_ABS, 0),
        BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, SYS_socket, 0, 1),
        BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_KILL_PROCESS),
        BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ALLOW)
    };
    struct sock_fprog program = {4, rules};
    if (prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) ||
        prctl(PR_SET_SECCOMP, SECCOMP_MODE_FILTER, &program)) _exit(99);
}
#include <netdb.h>
#include <sys/socket.h>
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
cp "$binary" "$work/glint"
cp -R fixtures/excalidraw/content "$work/content"
cp fixtures/excalidraw/glint.config.yaml "$work/config.yaml"
printf '\n  og-image: true\n' >> "$work/config.yaml"
for out in site repeat; do
    mkdir "$work/$out-home"
    (cd "$work" && env -i HOME="$work/$out-home" PATH="" TZ=UTC GLINT_FIXED_NOW=1797120000000 LD_PRELOAD="$work/guard.so" ./glint build -d content -c config.yaml -o "$out")
    test -s "$work/$out/map.excalidraw-og-image.webp"
done
diff -qr "$work/site" "$work/repeat"
for font in rust/app/src/units/drawing_fonts/*; do
    cmp "$font" "$work/site/static/excalidraw/${font##*/}"
done
grep -q 'viewBox="-46 -46 352 297"' "$work/site/geometry.excalidraw.html"
grep -q 'font-family="GlintExcalifont, sans-serif"' "$work/site/map.excalidraw.html"
if grep -rFl SENTINEL "$work/site"; then
    echo 'Unexpected source or deleted content in published output' >&2
    exit 1
fi
# Repeated drawings share one viewer definition and a unique set of font files.
test "$(grep -ho 'customElements.define("glint-drawing"' "$work/site"/static/scripts/drawing-*.js | wc -l)" -eq 1
test -z "$(sha256sum "$work/site"/static/excalidraw/*.woff2 | cut -d' ' -f1 | sort | uniq -d)"
test "$(head -c4 "$work/site/map.excalidraw-og-image.webp")" = RIFF
grep -q 'href="https://youtu.be/' "$work/site/embeds.excalidraw.html"
grep -q 'href="https://gist.github.com/' "$work/site/embeds.excalidraw.html"
