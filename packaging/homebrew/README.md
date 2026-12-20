# Homebrew cask

`opendj.rb` is the cask for [Homebrew/homebrew-cask](https://github.com/Homebrew/homebrew-cask), so Mac users can `brew install --cask opendj`.

To submit it (once, by a maintainer):

1. `brew tap --force homebrew/cask` and copy `opendj.rb` to `$(brew --repository homebrew/cask)/Casks/o/opendj.rb`.
2. `brew audit --cask --new opendj` and `brew style --fix opendj`, then `brew install --cask opendj` to try it.
3. Open the pull request from your fork, titled "opendj 0.9.7 (new cask)".

After that, Homebrew's autobump bot follows new releases on its own (the cask has `livecheck` and `auto_updates`). The `sha256` is the macOS zip's digest, shown next to each asset on the release page.
