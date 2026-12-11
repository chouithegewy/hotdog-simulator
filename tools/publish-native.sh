#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 David Nunes-Childs
#
# What the self-updating Linux client fetches (crates/client), made from the Linux package (tools/build-linux.sh):
#
#   tools/publish-native.sh PACKAGE OUT [RELEASE]
#
# PACKAGE is the package's .tar.gz or its folder; OUT is the folder the server hands out as /native/linux-x86_64/
# (ROOT/native/linux-x86_64 of a server started with --root ROOT; the deploy writes it into the bundle's web/). Into OUT:
#
#   manifest.json      {format: "hotdog-native", version: 1, release, files: [{path, size, sha256, exec, cpu?}]}
#   blobs/SHA256.gz    each file's bytes, gzipped, under the SHA-256 of the bytes
#   hotdog-client      the client itself, for a player to download once (when the package has it)
#
# The game's files only: bin/hotdog-simulator-v2 and -v3 (cpu: v2, v3), the assets and the documents. The server's
# programs, the launchers and the client are left out: the client chooses the game's build for its processor itself.
# RELEASE names the build (the deploy's release name); without one, the first 16 digits of the SHA-256 of the list of
# files and their sums, so the same files are the same release. A blob already in OUT is not written again, and blobs
# of an earlier manifest are removed, so OUT holds one release.
# Needs tar, gzip, sha256sum, find, sort.
set -euo pipefail
package=${1:?usage: publish-native.sh PACKAGE OUT [RELEASE]} out=${2:?usage: publish-native.sh PACKAGE OUT [RELEASE]} release=${3:-}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
if [ -d "$package" ]; then
  from=$package
else
  tar -xzf "$package" -C "$work"
  [ "$(find "$work" -mindepth 1 -maxdepth 1 | wc -l)" -eq 1 ] || { echo "publish-native: $package is not one folder" >&2; exit 1; }
  from=$(find "$work" -mindepth 1 -maxdepth 1)
fi
[ -f "$from/bin/hotdog-simulator-v2" ] && [ -f "$from/bin/hotdog-simulator-v3" ] || {
  echo "publish-native: $package has no bin/hotdog-simulator-v2 and -v3 (a package of both levels is published, not a CPU= build)" >&2
  exit 1
}
mkdir -p "$out/blobs"
list=$work/.list
(cd "$from" && find . -type f | sed 's|^\./||' | LC_ALL=C sort) | while IFS= read -r path; do
  case $path in
    hotdog-simulator | hotdog-server | hotdog-client | bin/hotdog-server-*) continue ;;
  esac
  if ! [[ $path =~ ^[0-9A-Za-z_-][0-9A-Za-z._-]*(/[0-9A-Za-z_-][0-9A-Za-z._-]*)*$ ]]; then
    echo "publish-native: a file whose name the client would refuse: $path" >&2
    exit 1
  fi
  sum=$(sha256sum "$from/$path" | cut -d' ' -f1)
  exec=false cpu=
  case $path in
    bin/hotdog-simulator-v2) exec=true cpu=v2 ;;
    bin/hotdog-simulator-v3) exec=true cpu=v3 ;;
  esac
  echo "$path $(wc -c <"$from/$path" | tr -d ' ') $sum $exec $cpu"
  if [ ! -s "$out/blobs/$sum.gz" ]; then
    gzip -9 -n -c "$from/$path" >"$out/blobs/$sum.gz.part"
    mv "$out/blobs/$sum.gz.part" "$out/blobs/$sum.gz"
  fi
done >"$list"
[ -s "$list" ] || { echo "publish-native: nothing to publish in $package" >&2; exit 1; }
if [ -z "$release" ]; then release=$(sha256sum "$list" | cut -c1-16); fi
[[ $release =~ ^[0-9A-Za-z_-][0-9A-Za-z._-]{0,79}$ ]] || { echo "publish-native: not a release's name: $release" >&2; exit 1; }
{
  printf '{"format":"hotdog-native","version":1,"release":"%s","files":[' "$release"
  first=1
  while read -r path size sum exec cpu; do
    [ "$first" = 1 ] || printf ','
    first=0
    printf '\n{"path":"%s","size":%s,"sha256":"%s","exec":%s' "$path" "$size" "$sum" "$exec"
    if [ -n "$cpu" ]; then printf ',"cpu":"%s"' "$cpu"; fi
    printf '}'
  done <"$list"
  printf '\n]}\n'
} >"$out/manifest.json.part"
# The blobs are all in place before the manifest that names them is; those of an earlier one go after.
mv "$out/manifest.json.part" "$out/manifest.json"
for blob in "$out"/blobs/*; do
  sum=$(basename "$blob" .gz)
  grep -q " $sum " "$list" || rm -f "$blob"
done
if [ -f "$from/hotdog-client" ]; then
  cp "$from/hotdog-client" "$out/hotdog-client.part" && chmod 755 "$out/hotdog-client.part" && mv "$out/hotdog-client.part" "$out/hotdog-client"
fi
echo "== native build $release: $(wc -l <"$list" | tr -d ' ') files, $(du -sh "$out" | cut -f1) in $out"
