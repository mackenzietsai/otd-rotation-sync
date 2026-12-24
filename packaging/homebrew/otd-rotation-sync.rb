# Homebrew Tap formula for otd-rotation-sync.
#
# Drop-in location: Formula/otd-rotation-sync.rb in mackenzietsai/homebrew-tap
# Users install with: brew install mackenzietsai/tap/otd-rotation-sync
#
# Before the first release, replace the two sha256 placeholders below with the values
# from the release's SHA256SUMS.txt. After that, the release workflow's homebrew-tap
# job bumps the version line and both sha256 lines automatically when the
# HOMEBREW_TAP_TOKEN secret is configured.

class OtdRotationSync < Formula
  desc "Keep OpenTabletDriver display, tablet, and rotation settings synced with macOS displays"
  homepage "https://github.com/mackenzietsai/otd-rotation-sync"
  version "0.1.0"
  license "MIT"

  depends_on :macos

  on_macos do
    on_arm do
      url "https://github.com/mackenzietsai/otd-rotation-sync/releases/download/v#{version}/otd-rotation-sync-v#{version}-aarch64-apple-darwin.tar.gz"
      sha256 "REPLACE_WITH_SHA256_FROM_v0.1.0_SHA256SUMS_TXT_AARCH64"
    end

    on_intel do
      url "https://github.com/mackenzietsai/otd-rotation-sync/releases/download/v#{version}/otd-rotation-sync-v#{version}-x86_64-apple-darwin.tar.gz"
      sha256 "REPLACE_WITH_SHA256_FROM_v0.1.0_SHA256SUMS_TXT_X86_64"
    end
  end

  def install
    bin.install "otd-rotation-sync"
  end

  def caveats
    <<~EOS
      otd-rotation-sync drives OpenTabletDriver.Console and expects OpenTabletDriver.app
      at /Applications/OpenTabletDriver.app. OpenTabletDriver.Daemon must be running for
      a sync to apply. The tablet is currently fixed to the Huion Kamvas Pro 24 (4K).
    EOS
  end

  test do
    # `--once` talks to a live OpenTabletDriver daemon and rewrites its saved settings,
    # so the test only checks that the release binary was installed and is executable.
    assert_path_exists bin/"otd-rotation-sync"
    assert_predicate bin/"otd-rotation-sync", :executable?
  end
end
