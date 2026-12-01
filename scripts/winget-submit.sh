#!/usr/bin/env bash
# Opens a pull request in microsoft/winget-pkgs with the manifests
# scripts/winget-manifest.sh writes for a Keynook release, the same files the
# end-to-end test installs. It commits them to a branch of the token owner's
# fork of winget-pkgs through the API, so nothing clones that large repository.
#
#   GH_TOKEN=<token> ./scripts/winget-submit.sh <version> <windows-x86_64 sha256> <windows-aarch64 sha256>
#
# The token is a classic one with the public_repo scope only. The branch starts
# from Microsoft's newest commit, which the fork shares, so the fork itself is
# never synced: syncing can bring in workflow changes, which would need the
# workflow scope too. The first submission adds the package, later ones a
# version. Run again for a version with an open pull request, it stops.
set -euo pipefail
if [[ $# -ne 3 ]]; then
  echo 'Usage: winget-submit.sh <version> <windows-x86_64 sha256> <windows-aarch64 sha256>' >&2
  exit 2
fi
version=$1
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
upstream=microsoft/winget-pkgs
id=Tyldra.Keynook
folder=manifests/t/Tyldra/Keynook

user=$(gh api user --jq .login)
fork="$user/winget-pkgs"
branch="$id-$version"
if [[ -n $(gh pr list --repo "$upstream" --head "$branch" --author "$user" --state open --json url --jq '.[0].url // empty') ]]; then
  echo "winget-submit.sh: $upstream already has an open pull request for $id $version."
  exit 0
fi
if gh api "repos/$upstream/contents/$folder/$version" --silent 2>/dev/null; then
  echo "winget-submit.sh: $upstream already has $id $version."
  exit 0
fi
if gh api "repos/$upstream/contents/$folder" --silent 2>/dev/null; then
  title="New version: $id version $version"
else
  title="New package: $id version $version"
fi

# The fork, made once.
if ! gh api "repos/$fork" --silent 2>/dev/null; then
  gh api "repos/$upstream/forks" -X POST -f default_branch_only=true --silent
  for _ in $(seq 30); do gh api "repos/$fork" --silent 2>/dev/null && break; sleep 5; done
fi
default=$(gh api "repos/$upstream" --jq .default_branch)

manifests=$(mktemp -d)
trap 'rm -rf "$manifests"' EXIT
"$root/scripts/winget-manifest.sh" "$version" "$2" "$3" "$manifests"

base=$(gh api "repos/$upstream/git/ref/heads/$default" --jq .object.sha)
base_tree=$(gh api "repos/$upstream/git/commits/$base" --jq .tree.sha)
tree=$(
  for file in "$manifests"/*.yaml; do
    jq -n --arg path "$folder/$version/$(basename "$file")" --rawfile content "$file" \
      '{path: $path, mode: "100644", type: "blob", content: $content}'
  done | jq -s --arg base "$base_tree" '{base_tree: $base, tree: .}' |
    gh api "repos/$fork/git/trees" --input - --jq .sha
)
commit=$(jq -n --arg message "$title" --arg tree "$tree" --arg parent "$base" \
  '{message: $message, tree: $tree, parents: [$parent]}' |
  gh api "repos/$fork/git/commits" --input - --jq .sha)
if gh api "repos/$fork/git/ref/heads/$branch" --silent 2>/dev/null; then
  gh api "repos/$fork/git/refs/heads/$branch" -X PATCH -f sha="$commit" -F force=true --silent
else
  gh api "repos/$fork/git/refs" -f ref="refs/heads/$branch" -f sha="$commit" --silent
fi

body=$(mktemp)
cat >"$body" <<BODY
$title, from the [v$version release](https://github.com/tyldra/keynook/releases/tag/v$version).

Keynook is a command-line API key manager. Its release workflow builds the Windows archives from the tag on GitHub Actions, with checksums and build provenance attestations, and installs this package from these manifests with winget before publishing.
BODY
url=$(gh pr create --repo "$upstream" --base "$default" --head "$user:$branch" --title "$title" --body-file "$body")
rm -f "$body"
echo "Pull request: $url"
