#!/bin/sh
# Installs code-analyzer on Linux or macOS:
#   curl -fsSL https://github.com/lordarcadius/code-analyzer/releases/latest/download/install.sh | sh
# Optional environment variables:
#   CODE_ANALYZER_VERSION=0.2.0     install that release instead of the latest
#   CODE_ANALYZER_INSTALL_DIR=DIR   install into DIR (default: ~/.local/bin)
#   CODE_ANALYZER_NO_MODIFY_PATH=1  never edit shell config files
#   CODE_ANALYZER_BASE_URL=URL      download the release files from URL instead of GitHub

set -eu

REPO="lordarcadius/code-analyzer"

say() { printf '%s\n' "$*"; }
die() { printf 'code-analyzer install: %s\n' "$*" >&2; exit 1; }

detect_platform() {
  case "$(uname -s)" in
    Linux) os=linux ;;
    Darwin) os=darwin ;;
    *) die "unsupported operating system: $(uname -s). See https://github.com/$REPO/releases" ;;
  esac
  case "$(uname -m)" in
    x86_64 | amd64) arch=x64 ;;
    arm64 | aarch64) arch=arm64 ;;
    *) die "unsupported processor: $(uname -m)" ;;
  esac
  # A shell running under Rosetta reports x86_64 on Apple silicon.
  if [ "$os" = darwin ] && [ "$arch" = x64 ] && [ "$(sysctl -n sysctl.proc_translated 2>/dev/null || echo 0)" = 1 ]; then
    arch=arm64
  fi
  if [ "$os" = linux ] && ldd --version 2>&1 | grep -qi musl; then
    die "Linux with musl (such as Alpine) is not supported yet"
  fi
}

sha256_of() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1
}

add_to_path() {
  dir="$1"
  case ":$PATH:" in *":$dir:"*) return 0 ;; esac
  case "$dir" in "$HOME"/*) shown="\$HOME${dir#"$HOME"}" ;; *) shown="$dir" ;; esac

  if [ "${CODE_ANALYZER_NO_MODIFY_PATH:-}" = 1 ]; then
    say ""
    say "$dir is not on your PATH. To run code-analyzer from any folder, add this to your shell config:"
    say "  export PATH=\"$shown:\$PATH\""
    return 0
  fi

  line="export PATH=\"$shown:\$PATH\""
  case "$(basename "${SHELL:-sh}")" in
    zsh) rc="$HOME/.zshrc" ;;
    bash) if [ "$os" = darwin ]; then rc="$HOME/.bash_profile"; else rc="$HOME/.bashrc"; fi ;;
    fish) rc="$HOME/.config/fish/config.fish"; line="fish_add_path \"$shown\"" ;;
    *) rc="$HOME/.profile" ;;
  esac

  say ""
  if [ -f "$rc" ] && grep -qxF "$line" "$rc"; then
    say "$rc already adds $dir to your PATH."
  else
    mkdir -p "$(dirname "$rc")"
    printf '\n# Added by the code-analyzer installer\n%s\n' "$line" >>"$rc"
    say "Added $dir to your PATH in $rc."
  fi
  say "Open a new terminal, or run this in the current one:"
  say "  $line"
}

main() {
  for tool in curl tar awk; do
    command -v "$tool" >/dev/null 2>&1 || die "$tool is needed. Install it and run this again."
  done
  command -v sha256sum >/dev/null 2>&1 || command -v shasum >/dev/null 2>&1 ||
    die "sha256sum or shasum is needed to check the download. Install one and run this again."

  detect_platform
  version="${CODE_ANALYZER_VERSION:-}"
  version="${version#v}"
  if [ -n "$version" ]; then
    base="https://github.com/$REPO/releases/download/v$version"
  else
    base="https://github.com/$REPO/releases/latest/download"
  fi
  base="${CODE_ANALYZER_BASE_URL:-$base}"
  install_dir="${CODE_ANALYZER_INSTALL_DIR:-$HOME/.local/bin}"
  asset="code-analyzer-$os-$arch.tar.gz"

  tmp="$(mktemp -d)"
  trap 'rm -rf "$tmp"' EXIT
  trap 'exit 1' INT TERM

  say "Downloading code-analyzer ${version:-latest} for $os-$arch"
  curl -fsSL "$base/SHA256SUMS" -o "$tmp/SHA256SUMS" ||
    die "could not download $base/SHA256SUMS. Check the version and your connection."
  curl -fL --progress-bar "$base/$asset" -o "$tmp/$asset" ||
    die "could not download $base/$asset"

  expected="$(awk -v name="$asset" '$2 == name { print $1 }' "$tmp/SHA256SUMS")"
  [ -n "$expected" ] || die "SHA256SUMS has no entry for $asset"
  actual="$(sha256_of "$tmp/$asset")"
  [ "$actual" = "$expected" ] ||
    die "checksum mismatch for $asset (expected $expected, got $actual). Nothing was installed."

  tar -xzf "$tmp/$asset" -C "$tmp" code-analyzer || die "could not unpack $asset"
  mkdir -p "$install_dir" || die "could not create $install_dir"
  target="$install_dir/code-analyzer"
  cp "$tmp/code-analyzer" "$target.new" || die "could not write to $install_dir"
  chmod 755 "$target.new"
  mv -f "$target.new" "$target"

  installed="$("$target" --version)" || die "the installed binary did not run: $target"
  say "Installed code-analyzer $installed to $target"
  add_to_path "$install_dir"
  say ""
  say "Try it: cd <project> && code-analyzer --open"
}

main "$@"
