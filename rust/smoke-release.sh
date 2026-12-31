#!/bin/sh
set -eu

binary=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
version=$2
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"

step() {
	printf 'smoke: %s\n' "$*"
}

step "version"
test "$("$binary" --version | tr -d '\r')" = "glint $version"
step "create"
"$binary" create --no-interactive
test -s glint.config.yaml
test ! -e themes/default
"$binary" config validate
step "info"
"$binary" info --json | grep -Fq "\"version\": \"$version\""
step "build"
"$binary" build --strict-links
step "output"
grep -Fq -- "--color-background" public/index-*.css
grep -Fq 'Welcome to Glint' public/index.html
test -s public/index-og-image.webp
test -s public/static/og-image.png
step "ok"
