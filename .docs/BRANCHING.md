# Branching and releases

formai-binaries is maintained by the owner and agents working on their behalf. The model is light: one release branch, short work branches, everything through a pull request. Releases here are GitHub releases of binaries, named by the records, not versions of this repository.

## The branches

```
main ──●──────────●──────────●─────── always releasable; the build workflows publish from it
        \        / (merge commit)
         feat/[topic], fix/[topic], docs/[topic], chore/[topic]   short-lived, deleted after merge
```

| Branch | Role | Rules |
| --- | --- | --- |
| `main` | The release branch | The `tests` workflow (and `formcad-preflight` for `formcad/`) must pass. No force-push. A push that touches `build/android.sh`, `formmark/build/` or the Android workflows starts a build and publish |
| `feat/[topic]`, `fix/[topic]` | Tools, scripts, workflows | Branch from `main`, pull request back to `main` |
| `docs/[topic]` | READMEs and this wiki | Branch from `main`, pull request back to `main` |
| `chore/[topic]` | Records coming back from a release, housekeeping | Branch from `main`, pull request back to `main` |

## Workflow

1. `git switch main && git pull`, then `git switch -c fix/[topic]`.
2. Commit with Conventional Commits naming the set, for example `fix(formmark): ...` or `ci(ffmpeg): ...`. Every commit has one author and committer, `nodemode-ai <mackin@nodemode.ai>`, with no attribution trailer and no emoji.
3. A series whose merge publishes something ends with `chore(release): <name>`, saying what will be published.
4. Open a pull request into `main`. The owner merges it with a **merge commit** through `fpush`. Never squash and never rebase-merge.

## Release names and tags

Tags are set prefixes with release names written with dots: `ffmpeg-7.1.5-3`, `ttfautohint-1.8.4`, `occt-8.0.1`. A published tag is never replaced; a rebuild of the same upstream version adds a number (`7.1.5-2`). Tags are created by the workflows (or by the owner with `gh release create`) from `main` only.

## Wiki

The wiki is edited only in `.docs/wiki/`, never in the GitHub wiki UI; `.github/workflows/wiki.yml` publishes the folder when it changes on `main`. The GitHub wiki must have one page created by hand once before the first publish.
