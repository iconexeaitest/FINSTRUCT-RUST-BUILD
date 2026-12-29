#!/usr/bin/env bash
# Commits the tested installer, its SHA-256, a short README and the download (FinStruct-<version>-x64.zip with the
# installer, the user guide, the test report and the invented trial balances to test with) to installers/FinStruct-<version>/ on the branch.
# The folder holds the newest installer only. The branch may have moved on during the build, so each try starts from
# the branch as it is now.
#   installer/publish.sh <folder with the installer> <branch> <commit it was built from>
#   installer/publish.sh --check        only looks whether the two documents are there, before the long build
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
version=$(sed -n 's/^version = "\([0-9]*\.[0-9]*\).*/\1/p' "$here/Cargo.toml" | head -1)
papers=("docs/guide/FinStruct version $version - User guide.docx" "docs/test-report/FinStruct version $version - Test report.docx")
for f in "${papers[@]}"; do
  if [ ! -s "$here/$f" ]; then echo "Nothing is published: $f is missing"; exit 1; fi
done
if [ "${1:-}" = --check ]; then echo "The user guide and the test report are there"; exit 0; fi
package=$1 branch=$2 built=$3
if [ "$branch" = main ]; then echo "Never on main"; exit 1; fi
files=("$package"/FinStruct-*-setup-x64.exe)
if [ ${#files[@]} -ne 1 ] || [ ! -f "${files[0]}" ]; then echo "One installer was expected in $package"; exit 1; fi
name=$(basename "${files[0]}")
title=${name%-setup-x64.exe}
folder=installers/FinStruct-$version
case "$title" in "FinStruct-$version" | "FinStruct-$version".*) ;; *) echo "$name is not version $version"; exit 1 ;; esac
sum=$(sha256sum "${files[0]}" | cut -d' ' -f1)
# The download is made once, before the branch is changed below.
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/in"
cp "${files[0]}" "$work/in/"
for f in "${papers[@]}"; do cp "$here/$f" "$work/in/"; done
cp -r "$package/Test files" "$work/in/"
zip=$title-x64.zip
(cd "$work/in" && zip -q -r -X -9 "../$zip" ./*)
# GitHub refuses a file of 100 MB.
if [ "$(stat -c %s "$work/$zip")" -ge $((95 * 1024 * 1024)) ]; then echo "$zip is larger than 95 MB"; exit 1; fi
zipsum=$(sha256sum "$work/$zip" | cut -d' ' -f1)
git config user.name 'github-actions[bot]'
git config user.email '41898282+github-actions[bot]@users.noreply.github.com'

for try in 1 2 3 4 5; do
  git fetch --no-tags origin "+refs/heads/$branch:refs/remotes/origin/$branch"
  git checkout --quiet --force --detach "refs/remotes/origin/$branch"
  if ! git merge-base --is-ancestor "$built" HEAD; then echo "$branch no longer holds $built"; exit 1; fi
  # A build that is run again later does not replace a newer one.
  before=$(sed -n 's/^Built from commit \([0-9a-f]\{40\}\).*/\1/p' "$folder/README.md" 2>/dev/null || true)
  if [ -n "$before" ] && [ "$before" != "$built" ] && git merge-base --is-ancestor "$built" "$before" 2>/dev/null; then
    echo "A newer installer is there already, built from $before"; exit 0
  fi
  rm -rf "$folder"
  mkdir -p "$folder"
  cp "${files[0]}" "$work/$zip" "$folder/"
  echo "$sum  $name" > "$folder/$name.sha256"
  cat > "$folder/README.md" <<EOF
# ${title/-/ } for Windows

1. Download **$zip** (open it above, then choose Download raw file) and unzip it. It holds the installer, the user guide, the test report and a folder of test files.
2. Open **$name**. The program is not signed, so Windows may show "Windows protected your PC". Choose More info, then Run anyway.
3. Open **FinStruct $version** from the desktop.

It needs 64-bit Windows 10 or 11 and no administrator rights. It goes over versions 4.0 and 4.1 and keeps their data. It stands beside version 3 and does not change its program or data. The first screen can bring in a copy of the version 3 data.

To check a download, run \`Get-FileHash\` with its name in PowerShell. It must show:

    $sum  $name
    $zipsum  $zip

Built from commit $built
EOF
  git add --all --force "$folder"
  if git diff --cached --quiet; then echo "This installer is there already"; exit 0; fi
  git commit --quiet -m "Installer $name [skip ci]"
  if git push origin "HEAD:refs/heads/$branch"; then exit 0; fi
  echo "Try $try: the branch moved on"
  sleep $((try * 3))
done
echo "The installer could not be put on $branch"
exit 1
