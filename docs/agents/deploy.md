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
