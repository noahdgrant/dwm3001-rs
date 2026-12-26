#!/usr/bin/env bash
# Checks that a change request holds exactly one commit, as AGENTS.md asks:
#
#   GH_TOKEN=... REPO=owner/name PR=12 .github/scripts/check-conventions.sh one-commit
#
# The title and the issue have workflows of their own, pr-title.yml and closes-issue.yml. This has
# no `title` mode, which the pr-title.yml that `ns init` writes would call: keep the pr-title.yml
# that is here, or replace both files together. This needs only bash and gh, and reads everything
# from the forge as it is now, so a failed run that is run again sees what was fixed since. What an
# outsider wrote, such as a branch's name, is only compared and printed. EVENT is the event of the
# workflow, `pull_request` when it is not set.
set -euo pipefail

fail() {
  echo "::error::$1 See AGENTS.md."
  exit 1
}

# Reads from the forge, again when it fails for a reason that can pass. Returns 4 for what is not
# there.
api() {
  local try out said
  said="$(mktemp)"
  for try in 1 2 3; do
    if out="$(gh api "$@" 2>"$said")"; then
      printf '%s\n' "$out"
      return 0
    fi
    cat "$said" >&2
    if grep -Eq 'HTTP (404|410)' "$said"; then return 4; fi
    if [ "$try" != 3 ]; then sleep 5; fi
  done
  echo "The forge could not be read, so nothing was checked. Run this job again." >&2
  return 1
}

check_one_commit() {
  [ "$count" = 1 ] || fail "The change request holds $count commits, and a change is exactly one. Rebase onto its base branch and squash: \`git rebase -i origin/$base\`, then \`git push --force-with-lease\`. A merge commit, such as the one from the 'Update branch' button, counts too. One stacked on another change request has that one's branch as its base, and is rebased once that one has merged."
  echo "One commit"
}

case "${1-}" in
  one-commit) ;;
  *)
    echo "usage: $0 one-commit" >&2
    exit 2
    ;;
esac

case "${EVENT:-pull_request}" in
  pull_request) ;;
  merge_group)
    # What the queue merges is not a change request, so it has no commit count of its own to read.
    # Its commits are those of change requests that each passed this check, which the branch rule
    # requires before one enters the queue.
    echo "Nothing to check in the merge queue: '$1' was proven on each change request before it entered."
    exit 0
    ;;
  *)
    echo "::error::This check runs on pull_request and merge_group, not on ${EVENT}."
    exit 1
    ;;
esac

# With no control characters a branch's name is one line, so it cannot start a command to the runner.
pr="$(api "repos/$REPO/pulls/$PR" --jq '[.head.repo.full_name // "", .head.ref, .base.repo.full_name, .base.ref, (.commits | tostring)] | .[] | gsub("[[:cntrl:]]"; "")')"
{
  IFS= read -r head_repo
  IFS= read -r head
  IFS= read -r base_repo
  IFS= read -r base
  IFS= read -r count
} <<<"$pr"

# The changes a release makes are not held to this. They are known by their branches, and only in
# this repository itself, where nobody without write access can make one: a fork can name its branch
# anything. A label, one click away, would not do.
if [ "$head_repo" = "$base_repo" ]; then
  case "$head" in
    release-please--* | ns-pin--v*)
      echo "Exempt: $head is a release's own change."
      exit 0
      ;;
  esac
fi

check_one_commit
