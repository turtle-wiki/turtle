#!/usr/bin/env bash
# Makes the fixture of a Release for the update test (server/tests/updates.rs):
# a data directory that Release's own server wrote, kept in
# server/tests/fixtures/updates/<tag>, on which every later build is started.
#
#   scripts/make-update-fixture.sh v0.7.0
#
# It builds the server from the tag in a worktree of its own, without the web
# app, which writes nothing to the data directory, starts it on a fresh data
# directory, fills that through the operations (POST /api/<operation>) and
# stops it the way an operator does. To use the binary a Release published
# instead of building one, name it in TURTLE_BINARY.
#
# What it writes is what the test expects to find, so the two change
# together: content added here is in the fixtures made from then on, and the
# test has to know which those are.
#
# The passwords are made up anew on every run and the Token is the one that
# server created, so a fixture holds no secret of any installation. They are
# written beside the data directory, in credentials.json, for the test.
set -euo pipefail
# Made absolute before the cd, so a path relative to where it was run works.
binary="${TURTLE_BINARY:+$(realpath "$TURTLE_BINARY")}"
cd "$(dirname "$0")/.."

tag="${1:-}"
if [ -z "$tag" ] || ! git rev-parse --verify --quiet "refs/tags/$tag" >/dev/null; then
  echo "Name the tag of the Release to make a fixture of, such as v0.7.0." >&2
  exit 1
fi
fixture="server/tests/fixtures/updates/$tag"
if [ -e "$fixture" ]; then
  echo "$fixture is there already. A fixture stays as its Release wrote it; remove it by hand to make it anew." >&2
  exit 1
fi

work=$(mktemp -d "${TMPDIR:-/tmp}/turtle-fixture.XXXXXX")
turtle=""
cleanup() {
  [ -z "$turtle" ] || kill "$turtle" 2>/dev/null || true
  [ ! -d "$work/source" ] || git worktree remove --force "$work/source" 2>/dev/null || true
  rm -rf "$work"
}
trap cleanup EXIT

if [ -z "$binary" ]; then
  source scripts/lib/find-cargo.sh
  git worktree add --quiet --detach "$work/source" "$tag"
  # One target directory for every tag, so only Turtle itself is compiled
  # anew. A debug build goes without the web app (server/build.rs).
  target="$PWD/server/target/update-fixtures"
  CARGO_TARGET_DIR="$target" cargo build --quiet --locked --manifest-path "$work/source/server/Cargo.toml"
  binary="$target/debug/turtle"
fi
printed=$("$binary" --version)
case "$printed" in
  "turtle ${tag#v}" | "turtle ${tag#v}+"*) ;;
  *)
    echo "$binary says it is \"$printed\", not Turtle ${tag#v}." >&2
    exit 1
    ;;
esac

port=$(python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')
base="http://127.0.0.1:$port"
data="$work/data"
# Nothing of this shell's settings reaches it, so it sends no mail and is no Demo.
env -i PATH="$PATH" HOME="$HOME" TURTLE_DATA="$data" TURTLE_PORT="$port" "$binary" >"$work/log" 2>&1 &
turtle=$!
until curl --silent --output /dev/null "$base/"; do
  if ! kill -0 "$turtle" 2>/dev/null; then
    cat "$work/log" >&2
    echo "Turtle $tag stopped before it listened on $base." >&2
    exit 1
  fi
  sleep 0.2
done

# Calls an operation as whoever $who says and prints its answer; stops with the operation's message if it failed.
op() {
  local answer
  # An operation the tag does not have answers 404 with no JSON, so the status
  # is checked as well as the answer's error.
  answer=$(curl --silent --show-error --fail-with-body "${who[@]}" --header 'content-type: application/json' \
    --data-binary @- "$base/api/$1" <<<"$2") || {
    echo "$1 failed: $answer" >&2
    exit 1
  }
  if [ "$(jq 'type == "object" and (has("error") | not)' <<<"$answer" 2>/dev/null)" != true ]; then
    echo "$1 failed: $answer" >&2
    exit 1
  fi
  printf '%s' "$answer"
}
password() { head -c 24 /dev/urandom | base64 | tr -d '/+='; }

ada_email="ada@example.test"
ada_password=$(password)
grace_email="grace@example.test"
grace_password=$(password)
as_ada=(--cookie "$work/ada" --cookie-jar "$work/ada")
as_grace=(--cookie "$work/grace" --cookie-jar "$work/grace")

# Two people: a Workspace Admin, and a Member who is given one Page.
who=("${as_ada[@]}")
op create_first_account "$(jq -n --arg email "$ada_email" --arg password "$ada_password" \
  '{email: $email, name: "Ada Example", password: $password}')" >/dev/null
invitation=$(op invite_member "$(jq -n --arg email "$grace_email" '{email: $email}')" | jq -r '.address')
who=("${as_grace[@]}")
grace=$(op accept_invitation "$(jq -n --arg secret "${invitation##*/}" --arg password "$grace_password" \
  '{secret: $secret, name: "Grace Example", password: $password}')" | jq -r '.id')
who=("${as_ada[@]}")

# Two Areas, a Folder, and Pages beneath one another.
platform=$(op create_area '{"name": "Platform"}' | jq -r '.id')
handbook=$(op create_area '{"name": "Handbook"}' | jq -r '.id')
# Creates a Page or Folder and prints its ID. $1: page or folder, $2: the Area, $3: title, $4: the ID to put it beneath, if any.
entry() {
  op "create_$1" "$(jq -n --arg area "$2" --arg title "$3" --arg parent "${4:-}" \
    '{area_id: $area, title: $title} + (if $parent == "" then {} else {parent_id: $parent} end)')" | jq -r '.id'
}
runbooks=$(entry folder "$platform" "Runbooks")
deploying=$(entry page "$platform" "Deploying to production" "$runbooks")
rollback=$(entry page "$platform" "Rollback" "$deploying")
glossary=$(entry page "$platform" "Glossary")
incidents=$(entry page "$platform" "Incident notes")
old_plan=$(entry page "$platform" "Old plan")
welcome=$(entry page "$handbook" "Welcome")

# Each write is a Version of its own.
write() {
  op replace_page "$(jq -n --arg page "$1" --arg markdown "$2" '{page_id: $page, markdown: $markdown}')" >/dev/null
}
attach() {
  op attach_file "$(jq -n --arg page "$1" --arg name "$2" --arg content "$3" '{page_id: $page, name: $name, content: $content}')" | jq -r '.url'
}

# Two Attachments, their files included: a one-pixel PNG the Page shows, and a text file.
pixel=iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=
picture=$(attach "$deploying" pipeline.png "$pixel")
attach "$deploying" checklist.txt "$(printf 'Check the canary first.\n' | base64)" >/dev/null

# A Page with three Versions: two by Ada, the third by an Agent through her Token.
write "$deploying" "$(printf '## Steps\n\n1. Check the terms in the [Glossary](turtle:%s).\n2. Release a canary.' "$glossary")"
write "$deploying" "$(printf '## Steps\n\n1. Check the terms in the [Glossary](turtle:%s).\n2. Release a canary and run the smoke tests.\n3. If it fails, follow [Rollback](turtle:%s).\n\n![The pipeline](<%s>)\n\nState: :status[ON TRACK]{color=green}' "$glossary" "$rollback" "$picture")"
token=$(op create_token '{"name": "Fixture agent"}' | jq -r '.value')
who=(--header "authorization: Bearer $token")
op append_to_page "$(jq -n --arg page "$deploying" \
  '{page_id: $page, markdown: "## After the release\n\n- [x] Tell the team.\n- [ ] Close the release ticket."}')" >/dev/null
who=("${as_ada[@]}")

write "$rollback" "$(printf 'Go back to [Deploying to production](turtle:%s) and release the previous version.' "$deploying")"
write "$glossary" "$(printf '| Term | Meaning |\n| --- | --- |\n| Rollback | Going back to the last release |\n| Canary | A release to a few first |')"
write "$incidents" "$(printf 'Only the people on call read this.\n\n> Keep customer names out of these notes.')"
write "$old_plan" "This plan was replaced by the runbooks."
write "$welcome" "$(printf '## How we work\n\nWe write things down, **briefly** and in `plain` words.\n\n```sh\nscripts/check.sh\n```')"

# Tags, a Comment, a Grant on a Page of its own, and a Page in the Trash.
tag_page() { op add_tag "$(jq -n --arg page "$1" --arg tag "$2" '{page_id: $page, tag: $tag}')" >/dev/null; }
tag_page "$deploying" ops
tag_page "$deploying" release
tag_page "$glossary" reference
op add_comment "$(jq -n --arg page "$deploying" '{page_id: $page, text: "Is the canary step still right?"}')" >/dev/null
op break_inheritance "$(jq -n --arg entry "$incidents" '{entry_id: $entry}')" >/dev/null
op set_grant "$(jq -n --arg area "$platform" --arg entry "$incidents" --arg member "$grace" \
  '{area_id: $area, entry_id: $entry, holder: {kind: "member", member_id: $member}, role: "read"}')" >/dev/null
op move_to_trash "$(jq -n --arg id "$old_plan" '{id: $id}')" >/dev/null

# Stopped the way an operator stops it, so the database and the search index are closed as that Release closes them.
kill -TERM "$turtle"
if ! wait "$turtle"; then
  cat "$work/log" >&2
  echo "Turtle $tag did not stop cleanly." >&2
  exit 1
fi
turtle=""
# Git leaves out *.db-wal (.gitignore), so a write still in it would be
# missing from the fixture committed.
if [ -s "$data/turtle.db-wal" ]; then
  echo "Turtle $tag left writes in turtle.db-wal that the fixture would lose." >&2
  exit 1
fi

mkdir -p "$fixture"
mv "$data" "$fixture/data"
jq -n --arg tag "$tag" --arg ada "$ada_email" --arg ada_password "$ada_password" \
  --arg grace "$grace_email" --arg grace_password "$grace_password" --arg token "$token" '{
    note: "Made up for this fixture alone by scripts/make-update-fixture.sh and used nowhere else: they open nothing but a copy of the data directory beside this file.",
    release: $tag,
    ada: {email: $ada, password: $ada_password},
    grace: {email: $grace, password: $grace_password},
    token: $token
  }' >"$fixture/credentials.json"

kilobytes=$(du -sk "$fixture" | cut -f1)
echo "Made $fixture from $printed: $kilobytes KB."
if [ "$kilobytes" -gt 1024 ]; then
  echo "That is more than the 1 MB a fixture should stay under." >&2
fi
echo "Run the update test on it, then commit it:"
echo "  scripts/cargo test --manifest-path server/Cargo.toml --test updates"
