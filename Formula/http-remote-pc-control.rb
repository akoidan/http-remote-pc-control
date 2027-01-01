class HttpRemotePcControl < Formula
  desc "Lets other PCs control keyboard, mouse, windows and programs of this one"
  homepage "https://github.com/akoidan/http-remote-pc-control"
  # the release workflow updates the version and the checksum
  url "https://github.com/akoidan/http-remote-pc-control/releases/download/v4.2.0/http-remote-pc-control.macos"
  sha256 "0000000000000000000000000000000000000000000000000000000000000000"
  license "MIT"

  depends_on :macos

  def install
    bin.install "http-remote-pc-control.macos" => "http-remote-pc-control"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/http-remote-pc-control --version")
  end
end
