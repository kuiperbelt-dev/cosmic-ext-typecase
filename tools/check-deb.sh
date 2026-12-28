#!/usr/bin/env bash
# Installs the package with apt in a fresh container, runs the program, then removes it and checks
# that nothing is left. Usage: tools/check-deb.sh <folder with the .deb file> <image>
# (image: ubuntu:24.04, debian:13). DOCKER_CPUS limits the container's cores.
set -euo pipefail

dir=$(realpath "${1:?usage: check-deb.sh folder image}")
image=${2:?usage: check-deb.sh folder image}
cpus=()
[ -z "${DOCKER_CPUS:-}" ] || cpus=(--cpus "$DOCKER_CPUS")

docker run --rm "${cpus[@]}" -v "$dir":/dist:ro "$image" bash -euo pipefail -c '
export DEBIAN_FRONTEND=noninteractive
p=cosmic-ext-typecase
id=dev.kuiperbelt.Typecase
apt-get update -qq
apt-get install -y --no-install-recommends /dist/${p}_*.deb
echo "installed: $p $(dpkg-query -W -f="\${Version}" $p)"

echo "--- version and help"
$p --version
$p --help | grep "^usage:"

echo "--- files"
dpkg -L $p | sort > /tmp/files
for f in /usr/bin/$p /usr/share/applications/$id.desktop /usr/share/metainfo/$id.metainfo.xml \
    /usr/share/icons/hicolor/scalable/apps/$id.svg \
    /usr/share/icons/hicolor/symbolic/apps/$id-symbolic.svg \
    /usr/share/doc/$p/copyright; do
    test -e "$f" || { echo "missing $f"; exit 1; }
done
# Container images drop man pages and most docs from what dpkg unpacks, so these are
# checked in the package itself. grep reads the whole list: with -q it stops at the match
# and dpkg-deb fails on the closed pipe.
in_package() { dpkg-deb -c /dist/${p}_*.deb | grep " $1\$" > /dev/null || { echo "not in the package: $1"; exit 1; }; }
in_package ./usr/share/man/man1/$p.1.gz
in_package ./usr/share/doc/$p/THIRD-PARTY-LICENSES.md.gz

echo "--- dependencies"
dpkg -s $p | grep -E "^(Package|Depends|Recommends):"
missing=$(ldd /usr/bin/$p | grep "not found" || true)
test -z "$missing" || { echo "unresolved libraries:"; echo "$missing"; exit 1; }

echo "--- purge"
apt-get purge -y $p
hash -r
if command -v $p > /dev/null; then echo "$p still on PATH"; exit 1; fi
while read -r f; do
    if [ -f "$f" ] || [ -L "$f" ]; then echo "left behind: $f"; exit 1; fi
done < /tmp/files
echo "OK $(sed -n "s/^PRETTY_NAME=//p" /etc/os-release)"
'
