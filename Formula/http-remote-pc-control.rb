class HttpRemotePcControl < Formula
  desc "Lets other PCs control keyboard, mouse, windows and programs of this one"
  homepage "https://github.com/akoidan/http-remote-pc-control"
  # the release workflow updates the version, the addresses and the checksums
  version "4.3.0"
  license "MIT"

  depends_on :macos

  on_arm do
    url "https://github.com/akoidan/http-remote-pc-control/releases/download/v4.3.0/http-remote-pc-control-macos-arm64"
    sha256 "b2864b7a08684a199bd0a900638580787dfa88454e4e501d3997ef3d5857c6dd"
  end

  on_intel do
    url "https://github.com/akoidan/http-remote-pc-control/releases/download/v4.3.0/http-remote-pc-control-macos-x86_64"
    sha256 "9287093b9ad9ac44d08e301c3e09d4a36c1f949b93a67b178a309ea106f70566"
  end

  def install
    bin.install Dir["http-remote-pc-control*macos*"].first => "http-remote-pc-control"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/http-remote-pc-control --version")
  end
end
