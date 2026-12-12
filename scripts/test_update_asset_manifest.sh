#!/usr/bin/env bash
# Runs scripts/update_asset_manifest.py in throwaway checkouts: a local git
# repository stands in for the upstream submodule. No network access.
#
# Pins: an item whose bytes did not change keeps the upstream_commit it was
# recorded with; a changed or new item is stamped with upstream.lock's
# source_commit (falling back to last_reviewed_commit) and must be
# byte-identical to the submodule file it maps to; the script refuses to run
# when the submodule is not checked out at that commit.
set -euo pipefail
cd "$(dirname "$0")/.."
script="$PWD/scripts/update_asset_manifest.py"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

fail() {
    echo "test_update_asset_manifest: $*" >&2
    exit 1
}

git_q() { git -c user.name=t -c user.email=t@example.invalid -c init.defaultBranch=master "$@" >/dev/null 2>&1; }

# Upstream history: "reviewed" has A and B, "newer" changes B and adds C.
git_q init "$work/src"
mkdir -p "$work/src/D4Companion/Data"
printf '[1]\n' >"$work/src/D4Companion/Data/A.json"
printf '[2]\n' >"$work/src/D4Companion/Data/B.json"
git_q -C "$work/src" add -A
git_q -C "$work/src" commit -m reviewed
reviewed="$(git -C "$work/src" rev-parse HEAD)"
printf '[2,3]\n' >"$work/src/D4Companion/Data/B.json"
printf '[4]\n' >"$work/src/D4Companion/Data/C.json"
git_q -C "$work/src" add -A
git_q -C "$work/src" commit -m newer
newer="$(git -C "$work/src" rev-parse HEAD)"

sha() { sha256sum "$1" | cut -d' ' -f1; }

case_dir=""
# new_case <name> <submodule commit> <lock extra lines>
new_case() {
    case_dir="$work/case-$1"
    mkdir -p "$case_dir/scripts" "$case_dir/assets/original/data" "$case_dir/assets/provenance" "$case_dir/upstream"
    cp "$script" "$case_dir/scripts/"
    git_q clone "$work/src" "$case_dir/upstream/Diablo4Companion"
    git_q -C "$case_dir/upstream/Diablo4Companion" checkout --detach "$2"
    {
        printf 'url = "https://example.invalid/up.git"\nbranch = "master"\n'
        printf 'last_reviewed_commit = "%s"\nlast_reviewed_release = "v1.0"\n' "$reviewed"
        printf '%b' "$3"
    } >"$case_dir/upstream.lock"
    # The vendored state of the reviewed commit, recorded at that commit.
    printf '[1]\n' >"$case_dir/assets/original/data/A.json"
    printf '[2]\n' >"$case_dir/assets/original/data/B.json"
    python3 - "$case_dir" "$reviewed" <<'PY'
import hashlib, json, sys
from pathlib import Path
root, commit = Path(sys.argv[1]), sys.argv[2]
items = []
for name in ("A.json", "B.json"):
    dest = root / "assets/original/data" / name
    items.append({
        "destination_path": "assets/original/data/" + name,
        "source_path": "D4Companion/Data/" + name,
        "upstream_commit": commit,
        "sha256": hashlib.sha256(dest.read_bytes()).hexdigest(),
        "license": "MIT",
    })
manifest = {"schema_version": 2, "upstream": {}, "items": items,
            "derived_files": [{"destination_path": "x", "upstream_commit": commit}]}
(root / "assets/provenance/asset-manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
PY
}

status=0
run_update() {
    status=0
    (cd "$case_dir" && python3 scripts/update_asset_manifest.py) >"$case_dir/out" 2>"$case_dir/err" || status=$?
}
item_commit() {
    python3 -c 'import json,sys; m=json.load(open(sys.argv[1])); print(next(i["upstream_commit"] for i in m["items"] if i["destination_path"].endswith("/"+sys.argv[2])))' \
        "$case_dir/assets/provenance/asset-manifest.json" "$1"
}
header() {
    python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["upstream"].get(sys.argv[2], "MISSING"))' \
        "$case_dir/assets/provenance/asset-manifest.json" "$1"
}

# 1. Refresh to the newer source commit: B changed, C is new, A unchanged.
new_case refresh "$newer" "source_commit = \"$newer\"\nsource_release = \"v1.1\"\n"
cp "$work/src/D4Companion/Data/B.json" "$case_dir/assets/original/data/B.json"
cp "$work/src/D4Companion/Data/C.json" "$case_dir/assets/original/data/C.json"
run_update
[ "$status" -eq 0 ] || fail "refresh: exit $status: $(cat "$case_dir/out" "$case_dir/err")"
[ "$(item_commit A.json)" = "$reviewed" ] || fail "refresh: unchanged A.json was restamped: $(item_commit A.json)"
[ "$(item_commit B.json)" = "$newer" ] || fail "refresh: changed B.json not stamped with source_commit: $(item_commit B.json)"
[ "$(item_commit C.json)" = "$newer" ] || fail "refresh: new C.json not stamped with source_commit: $(item_commit C.json)"
[ "$(header last_reviewed_commit)" = "$reviewed" ] || fail "refresh: header last_reviewed_commit changed"
[ "$(header source_commit)" = "$newer" ] || fail "refresh: header has no source_commit"
[ "$(header source_release)" = "v1.1" ] || fail "refresh: header has no source_release"
grep -q '"derived_files"' "$case_dir/assets/provenance/asset-manifest.json" || fail "refresh: derived_files dropped"

# 2. A lock without source keys stamps changes with the reviewed commit.
new_case fallback "$reviewed" ""
run_update
[ "$status" -eq 0 ] || fail "fallback: exit $status: $(cat "$case_dir/out" "$case_dir/err")"
[ "$(header source_commit)" = "$reviewed" ] || fail "fallback: source_commit is not the reviewed commit"

# 3. The submodule is not at source_commit: refuse, manifest untouched.
new_case wrong-head "$reviewed" "source_commit = \"$newer\"\nsource_release = \"v1.1\"\n"
before="$(sha "$case_dir/assets/provenance/asset-manifest.json")"
run_update
[ "$status" -ne 0 ] || fail "wrong-head: accepted a submodule that is not at source_commit"
grep -q "source_commit" "$case_dir/err" || fail "wrong-head: error does not name source_commit: $(cat "$case_dir/err")"
[ "$(sha "$case_dir/assets/provenance/asset-manifest.json")" = "$before" ] || fail "wrong-head: manifest was rewritten"

# 4. A changed item that does not match its submodule source: refuse.
new_case mismatch "$newer" "source_commit = \"$newer\"\nsource_release = \"v1.1\"\n"
printf '[9]\n' >"$case_dir/assets/original/data/B.json"
before="$(sha "$case_dir/assets/provenance/asset-manifest.json")"
run_update
[ "$status" -ne 0 ] || fail "mismatch: stamped bytes that differ from the submodule source"
grep -q "B.json" "$case_dir/err" || fail "mismatch: error does not name the file: $(cat "$case_dir/err")"
[ "$(sha "$case_dir/assets/provenance/asset-manifest.json")" = "$before" ] || fail "mismatch: manifest was rewritten"

echo "test_update_asset_manifest: ok"
