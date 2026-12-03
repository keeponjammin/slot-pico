# Merging slot releases

This fork follows [slot](https://github.com/slot-cfw/slot) one release at a time. Only slot's release tags
(`vX.Y.Z`) are merged, never slot's `main`, which is where unfinished work lands.

## Once

```sh
git remote add upstream https://github.com/slot-cfw/slot
git config remote.upstream.tagOpt --no-tags
```

`--no-tags` keeps slot's tags out of a plain `git fetch upstream`, so only the release you ask for comes in.

## Each release

```sh
git fetch upstream tag v1.17.0 --no-tags
git switch -c slot-1.17.0 main
git merge v1.17.0
```

Fix the conflicts, open a pull request to `main` and let CI run: `lint` and `fork tests` both have to pass. Merge
it with a merge commit, not a squash or rebase, so `main` keeps slot's history and the next release merges on top of
it. Then add the release to `CHANGELOG.md` and start the `release` workflow on `main`.

`CHANGELOG.md` merges with git's union driver (`.gitattributes`), so it never conflicts: slot's new entries and the
fork's are both kept. Union only keeps lines, it does not understand them, so where both sides added near the same
place their lines can come out interleaved, or a heading twice. Read the top of the merged changelog before committing
the merge and put each release's entries back under its own heading.

## Version numbers

A release of this fork is slot's version with a fourth number: `1.17.0.1` is the first after merging slot 1.17.0,
then `1.17.0.2` and so on. A device only offers an update whose number is higher than its own, which the release
workflow checks before it releases anything.

## The upstream check

`.github/workflows/upstream-check.yml` runs every night (and from the Actions tab). It looks for the newest slot
release `main` has not merged and tries the merge without committing it. It goes red with the conflicting files in
its summary, or red if the merged tree no longer compiles; green means there is nothing to merge, or the newest release
would merge cleanly.
