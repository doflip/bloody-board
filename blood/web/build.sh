#!/usr/bin/env bash
# Builds and checks the browser trial. A Blood workspace member must be a real directory below the
# workspace, so this copies blood/core and the packages here into target/stage and works there.
#
#   ./build.sh            build the server and the page into target/out
#   ./build.sh check      check, lint and test every package
#
# BLOOD_WEB_OPT picks the optimisation level. The default avoids -O2 and -O3: Blood warns that Clang
# 23.1.5, the version on this machine, miscompiles some code at those levels.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
stage="$here/target/stage"
out="$here/target/out"
opt="${BLOOD_WEB_OPT:---opt 1}"
export PATH="$HOME/.blood/bin:$PATH"

mkdir -p "$stage"
for package in core server ui; do
    source="$here/$package"
    [[ $package == core ]] && source="$here/../core"
    rsync -a --delete --exclude target --exclude .blood "$source/" "$stage/$package/"
done
cp "$here/workspace.blood" "$here/package.lock" "$stage/"
cd "$stage"

if [[ "${1:-build}" == check ]]; then
    # The core's tests read samples/ by a path relative to its own folder.
    for package in "$here/../core" "$stage/server" "$stage/ui"; do
        printf '== %s\n' "${package##*/}"
        (cd "$package" && blood check . && blood lint . && blood test .)
    done
    exit
fi

mkdir -p "$out/page"
# shellcheck disable=SC2086 # the level is a flag and its value
(cd server && blood build $opt -o "$out/bloody-board-web")
# shellcheck disable=SC2086
(cd ui && blood build --emit cdylib --target wasm32-unknown-unknown $opt -o "$out/page/surface.wasm")

# The browser host is pkg/ui/web's own. host.patch adds what it lacks for this page.
cached() { blood pkg info "$1" | sed -n 's/^  cached: //p'; }
host="$(cached ui.web)/js"
install -m 644 "$host"/{abi,trap,host,window,render,editor}.js "$out/page/"
install -m 644 "$(cached ui)/linux/shaders.wgsl.inc" "$out/page/ui.wgsl"
patch --quiet --directory "$out/page" --strip 1 < "$here/page/host.patch"
cp "$here/page/"{index.html,page.css,board.js} "$out/page/"
cp "$here/../../linux/fonts/InterVariable.ttf" "$out/page/inter.ttf"
cp "$here/page/plex-mono.ttf" "$out/page/plex-mono.ttf"
printf 'built %s\n' "$out"
