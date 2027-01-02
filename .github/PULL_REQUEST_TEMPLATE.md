<!--
Title: the commit subject. type(scope): summary, one change, imperative,
at most 64 characters. One problem per pull request; split independent fixes.
Write in your own words and in prose, not a list of files. Don't hard-wrap
paragraphs. Report security problems privately (SECURITY.md), not here.
A change users see needs a file in changelog.d/ (see its README), and the docs
brought up to date. CI asks for that file on every feat, fix and perf; if users
won't notice, say so on a line of its own: "No changelog: <reason>". A breaking change has ! in the title and says below how to
move. Never paste a real key value, here or in code, tests or output.
-->

Closes #
<!-- The issue this resolves, if there is one; otherwise delete the line. -->

<!-- One to three sentences: the problem, and what this change does about it.
For output changes, paste before and after with made-up key names and values. -->

### Review focus

<!-- Where you want a careful look, and anything you are unsure about.
Delete this section if there is nothing. -->

### Testing

Tested: <!-- what you ran by hand beyond CI, where, and what you saw -->
Not tested: <!-- what you could not check, and why -->
