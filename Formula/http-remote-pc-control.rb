class HttpRemotePcControl < Formula
  desc "Lets other PCs control keyboard, mouse, windows and programs of this one"
  homepage "https://github.com/akoidan/http-remote-pc-control"
  # the release workflow updates the version, the addresses and the checksums
  version "4.2.0"
  license "MIT"

  depends_on :macos

  on_arm do
    url "https://github.com/akoidan/http-remote-pc-control/releases/download/v4.2.0/http-remote-pc-control.macos"
    sha256 "79aebe5e1d4bed6c1182f5fe71f9aca88a7a9bda92950f063c7da6cee03b98ec"
  end

  on_intel do
    url "https://github.com/akoidan/http-remote-pc-control/releases/download/v4.2.0/http-remote-pc-control.macos"
    sha256 "79aebe5e1d4bed6c1182f5fe71f9aca88a7a9bda92950f063c7da6cee03b98ec"
  end

  def install
    bin.install Dir["http-remote-pc-control*macos*"].first => "http-remote-pc-control"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/http-remote-pc-control --version")
  end
end
