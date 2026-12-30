class Billet < Formula
  desc "Per-app gamepad profile editor for Niello Handheld"
  homepage "https://github.com/Akinus21/Billet"
  version "{{VERSION}}"
  url "{{URL}}"
  sha256 "{{SHA256}}"
  license "MIT"

  depends_on "gtk4"

  def install
    bin.install "billet-v#{version}/billet" => "billet"
    (share/"applications").install "billet-v#{version}/share/applications/org.blueak.billet.desktop"
    (share/"icons/hicolor/scalable/apps").install "billet-v#{version}/share/icons/hicolor/scalable/apps/billet.svg"
  end

  test do
    assert_predicate bin/"billet", :exist?
    assert_predicate bin/"billet", :executable?
  end
end
