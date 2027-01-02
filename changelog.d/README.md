# Changelog entries

One file for each pull request that people who use Keynook will notice, named after its branch, such as
`fix-list-order.md`. Leave `CHANGELOG.md` alone: the release puts these files into it.

```markdown
### Fixed

- `keynook list` shows keys in the order you added them.
```

- Headings: Action needed, Security, Highlights, Added, Changed, Deprecated, Removed, Fixed.
- Say what people now see, not how the code changed.
- End an entry with `by @your-handle`, or `reported by @handle in #N`, for anyone who isn't a maintainer.
- The pull request link is added at the release.

`scripts/changelog.sh print` shows what the next release has so far.
