<!--
Title: the commit subject. type(scope): summary, one change, imperative,
at most 64 characters. One problem per pull request; split independent fixes.
Write in your own words and in prose, not a list of files. Don't hard-wrap
paragraphs. Report security problems privately (SECURITY.md), not here.
-->

Closes #
<!-- The issue this resolves. Maintainers, and changes to Markdown files only,
need none: delete the line. -->

<!-- One to three sentences: the problem, and what this change does about it.
For output changes, paste before and after with made-up key names and values. -->

### Review focus

<!-- Where you want a careful look, and anything you are unsure about.
Delete this section if there is nothing. -->

### Testing

Tested: <!-- what you ran by hand beyond CI, where, and what you saw -->
Not tested: <!-- what you could not check, and why -->

- [ ] `CHANGELOG.md` has an entry under Unreleased saying what a user now sees, or nothing user-visible changed.
- [ ] Docs are updated, or the change needs none.
- [ ] No real key value appears in the code, tests, output or this description.
- [ ] A breaking change has `!` in the title and the migration above.
