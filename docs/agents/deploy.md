# Deploy

How the crates are published, how to tell that it worked, and what there is instead of a way back.

A session does not publish or take back anything. Only the owner does.

## Where it goes

| Channel | Who may authorize a release to it |
| --- | --- |
| crates.io: `dw3110`, `dwm3001c` and `dwm3001cdk`, with one version | The owner, Noah Grant, never a session |
| GitHub releases: the tag and the changelog | The owner, Noah Grant, never a session |

`uwb-session` is not released: its `Cargo.toml` says `publish = false`. Taking that away is the owner's decision too.

## Deploy

release-please keeps one pull request open, `chore(main): release <version>`, from a branch that starts with `release-please--branches--`. The owner merging it is the release: `.github/workflows/release-please.yml` then makes the tag and the GitHub release, and publishes the crates.

A session never:

- merges, approves or edits that pull request, or turns on its auto-merge;
- runs `cargo publish` or `cargo yank`, or starts the release-please workflow by hand;
- makes or moves a tag or a GitHub release;
- changes a version, `CHANGELOG.md` or `.release-please-manifest.json`, which release-please writes.

Merging any other pull request releases nothing. It only updates the open release pull request.

## Healthy

```sh
gh release view --json tagName --jq .tagName
cargo info dw3110 --registry crates-io
cargo info dwm3001c --registry crates-io
cargo info dwm3001cdk --registry crates-io
```

The first prints the new tag, and the others the new version. The workflow is green even when it published nothing because its token is missing, so look at crates.io itself.

## Roll back

There is no way back. A version on crates.io cannot be deleted or replaced, and `cargo yank`, which only the owner runs, just keeps new projects from picking it. The fix is a new release, so what counts is the review of each pull request before it merges.

## Guarded commands

A session runs none of these, as the page says above. A hook of `ns` stops one that is about to run by mistake: the harness asks first, and only the owner may say yes. Where nobody can be asked, the command is refused. The hook knows a command by its text alone, so it does not see one that a script or another tool runs, nor every other spelling of it. This page forbids those just the same.

One to a line: how the command starts, with `*` for any text, or `merge: <branch>` for merging the pull request of a branch. Some harmless commands are asked about too:

- `cargo publish --dry-run`. To see what a crate would hold, use `cargo package`.
- A `git tag` that only reads, when it names a whole version or a pattern with two dots: `git tag -v v0.2.0`, `git tag --contains v0.2.0`, `git tag --list 'v0.2.*'`. `git tag` and `git tag --list 'v*'` are free.
- `gh pr merge --auto`, for any pull request. Written as `gh pr merge <number> --squash`, only the merge of the release pull request is asked about.

```guarded
# Merging the release pull request
merge: release-please--branches--*
# crates.io
cargo publish
cargo yank
# Tags
git tag v*.*.*
git tag -a
git tag -f
git tag -d
git push origin v*.*.*
git push origin +v*.*.*
git push origin :v*.*.*
git push origin tag
git push origin *refs/tags/*
git push origin * v*.*.*
git push --tags
git push origin --tags
git push origin * --tags
git push --follow-tags
git push origin --follow-tags
git push origin * --follow-tags
# GitHub releases
gh release create
gh release edit
gh release upload
gh release delete
gh release delete-asset
# The release-please workflow
gh workflow run *release-please*
gh api *release-please.yml/dispatches
```
