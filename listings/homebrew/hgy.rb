# Homebrew Formula template for the `avive/homebrew-hgy` tap (`Formula/hgy.rb`).
#
# DRAFT ONLY — do not publish until `hgy v0.1.4` release tarballs are uploaded
# to https://github.com/avive/hgy/releases/tag/v0.1.4 and every placeholder
# SHA-256 below is replaced with the exact digest of the published tarball.

class Hgy < Formula
  desc "Open-source, post-quantum E2EE CLI for Hyperground (hg)"
  homepage "https://hyperground.net/docs/cli/"
  version "0.1.4"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/avive/hgy/releases/download/v0.1.4/hgy-v0.1.4-aarch64-apple-darwin.tar.gz"
      sha256 "REPLACE_WITH_SHA256_OF_HGY_V0_1_4_AARCH64_APPLE_DARWIN_TAR_GZ"
    else
      url "https://github.com/avive/hgy/releases/download/v0.1.4/hgy-v0.1.4-x86_64-apple-darwin.tar.gz"
      sha256 "REPLACE_WITH_SHA256_OF_HGY_V0_1_4_X86_64_APPLE_DARWIN_TAR_GZ"
    end
  end

  on_linux do
    if Hardware::CPU.arm?
      url "https://github.com/avive/hgy/releases/download/v0.1.4/hgy-v0.1.4-aarch64-unknown-linux-musl.tar.gz"
      sha256 "REPLACE_WITH_SHA256_OF_HGY_V0_1_4_AARCH64_UNKNOWN_LINUX_MUSL_TAR_GZ"
    else
      url "https://github.com/avive/hgy/releases/download/v0.1.4/hgy-v0.1.4-x86_64-unknown-linux-musl.tar.gz"
      sha256 "REPLACE_WITH_SHA256_OF_HGY_V0_1_4_X86_64_UNKNOWN_LINUX_MUSL_TAR_GZ"
    end
  end

  def install
    bin.install "hgy"
    pkgshare.install "SKILL.md", "RELEASE_SIGNING_KEY.pub"
  end

  def caveats
    <<~EOS
      Homebrew verified the tarball's SHA-256 checksum on download.

      For offline post-quantum ML-DSA-87 signature verification against the
      release's signed SHA384SUMS manifest, download SHA384SUMS,
      SHA384SUMS.mldsa87.sig, and your platform tarball from:
        https://github.com/avive/hgy/releases/tag/v#{version}

      Then verify offline using hgy's embedded release signing key (a copy is
      also installed at #{opt_pkgshare}/RELEASE_SIGNING_KEY.pub):
        hgy verify-release \\
          --version v#{version} \\
          --sums SHA384SUMS \\
          --sig SHA384SUMS.mldsa87.sig \\
          --file hgy-v#{version}-<target>.tar.gz

      Agent playbook (SKILL.md) installed at:
        #{opt_pkgshare}/SKILL.md
    EOS
  end

  test do
    assert_match "hgy #{version}", shell_output("#{bin}/hgy version")
    assert_match "account delete", shell_output("#{bin}/hgy help")
  end
end
