# Homebrew cask for openDJ, for a pull request to Homebrew/homebrew-cask
# (Casks/o/opendj.rb). See packaging/homebrew/README.md.
cask "opendj" do
  version "0.9.7"
  sha256 "27b96d72f04eddf631ed34cd9bb33e74c6ee24caf536dba81f96454df5bee6c1"

  url "https://github.com/openwave-studio/opendj/releases/download/v#{version}/openDJ-#{version}-macos.zip",
      verified: "github.com/openwave-studio/opendj/"
  name "openDJ"
  desc "Free, open-source DJ software"
  homepage "https://opendj.app/"

  livecheck do
    url :url
    strategy :github_latest
  end

  auto_updates true
  depends_on macos: ">= :big_sur"

  app "openDJ.app"

  zap trash: [
    "~/Library/Application Support/openDJ",
    "~/Library/Caches/openDJ",
  ]
end
