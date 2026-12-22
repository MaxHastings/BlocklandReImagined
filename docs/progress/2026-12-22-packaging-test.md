# The release packaging test follows the packager again

`tools/tests/Test-PlaytestPackaging.ps1` still staged an Add-On bundle and a copy
of the real default list, from before releases shipped from `content/` alone, and
failed once the Duplicator left that list.

It now puts invented Add-Ons in the fixture's content with its own one-entry
list, so changes to the real defaults cannot break it, and checks what the
packager does today: content travels as it is and originals stay credited.

It also found that verifying a package checked credits against the script's
checkout instead of `-RepoRoot`; writing them already used `-RepoRoot`.
