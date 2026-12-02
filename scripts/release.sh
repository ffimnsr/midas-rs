#!/usr/bin/env bash

set -Eeuo pipefail

readonly ROOT_MANIFEST="Cargo.toml"
readonly REMOTE_NAME="${REMOTE_NAME:-origin}"
# rustfmt.toml uses unstable options, so formatting must run on nightly.
readonly FMT_TOOLCHAIN="${FMT_TOOLCHAIN:-nightly}"
# Workspace-excluded manifests whose lockfiles CI verifies with --locked.
readonly EXTERNAL_LOCK_MANIFESTS=(
  fuzz/Cargo.toml
  crates/midas/tests/fixtures/embedded/Cargo.toml
)
readonly RELEASE_LOCKFILES=(
  Cargo.lock
  fuzz/Cargo.lock
  crates/midas/tests/fixtures/embedded/Cargo.lock
)

# Crates.io requires dependencies to be published before dependents.
readonly PUBLISH_ORDER=(
  midas-macros
  midas
  midas-schema
  midas-migrate-cli
)

usage() {
  cat <<'EOF'
Usage: scripts/release.sh [options] [<version>]

Bump the Midas workspace version, refresh Cargo.lock, run release gates, create
the release commit and bare X.Y.Z tag, push them to origin, and optionally
publish the workspace crates to crates.io.

The release tag must match the workspace version in Cargo.toml. Midas uses bare
tags (0.7.6), not v-prefixed tags, because the release workflow triggers on the
bare form.

Options:
  --major      Increment major version and reset minor/patch to zero.
  --minor      Increment minor version and reset patch to zero.
  --patch      Increment patch version.
  --publish    Publish all workspace crates to crates.io in dependency order.
  --no-verify  Pass --no-verify to git commit and git push to skip git hooks.
  --skip-push  Skip pushing the release commit and tag to origin.
  -h, --help   Show this help message.

Examples:
  scripts/release.sh --patch
  scripts/release.sh --patch --publish
  scripts/release.sh 0.8.0 --publish
  scripts/release.sh 0.7.6          # tag the already-bumped workspace version
  scripts/release.sh --minor --skip-push
EOF
}

die() {
  printf 'error: %s\n' "$*" >&2
  exit 1
}

need_cmd() {
  command -v "$1" >/dev/null 2>&1 || die "required command not found: $1"
}

ensure_fmt_toolchain() {
  need_cmd rustup
  rustup run "$FMT_TOOLCHAIN" rustfmt --version >/dev/null 2>&1 ||
    die "rustfmt not installed for '$FMT_TOOLCHAIN'; run: rustup component add rustfmt --toolchain $FMT_TOOLCHAIN"
}

original_head=""
original_branch=""
tag_name=""
started_changes=0
commit_created=0
tag_created=0
pushed=0
release_complete=0

cleanup_on_exit() {
  local status=$?
  trap - EXIT INT TERM

  if (( status == 0 )); then
    return 0
  fi
  if (( release_complete == 1 || started_changes == 0 )); then
    exit "$status"
  fi

  printf 'error: release failed; resetting local changes\n' >&2
  set +e
  if (( tag_created == 1 )) && [[ -n "$tag_name" ]]; then
    git tag -d "$tag_name" >/dev/null
  fi
  if [[ -n "$original_head" ]]; then
    git reset --hard "$original_head" >/dev/null
    printf 'reset working tree to %s\n' "$original_head" >&2
  fi
  exit "$status"
}

trap cleanup_on_exit EXIT INT TERM

ensure_clean_worktree() {
  git diff --quiet --exit-code || die "working tree has unstaged changes"
  git diff --cached --quiet --exit-code || die "index has staged but uncommitted changes"
}

current_version() {
  awk '
    /^\[workspace\.package\]$/ { in_section = 1; next }
    /^\[/ { in_section = 0 }
    in_section && /^version = "/ {
      sub(/^version = "/, "", $0)
      sub(/"$/, "", $0)
      print
      exit
    }
  ' "$ROOT_MANIFEST"
}

update_manifest_version() {
  local version="$1"
  local tmp

  tmp="$(mktemp)"

  awk -v version="$version" '
    /^\[workspace\.package\]$/ { section = "package"; print; next }
    /^\[workspace\.dependencies\]$/ { section = "deps"; print; next }
    /^\[/ { section = "" }

    section == "package" && /^version = "/ {
      sub(/version = "[^"]*"/, "version = \"" version "\"")
      print
      package_updated = 1
      next
    }

    section == "deps" && /^(midas|midas-migrate-cli|midas-macros|midas-schema) = \{/ {
      if ($0 ~ /version = "[^"]*"/) {
        sub(/version = "[^"]*"/, "version = \"" version "\"")
      } else {
        sub(/\{ /, "{ version = \"" version "\", ")
      }
      print
      dependency_updated = 1
      next
    }

    { print }

    END {
      if (!package_updated || !dependency_updated) {
        exit 1
      }
    }
  ' "$ROOT_MANIFEST" >"$tmp" || {
    rm -f "$tmp"
    die "failed to update workspace version in $ROOT_MANIFEST"
  }

  mv "$tmp" "$ROOT_MANIFEST"
}

refresh_external_lockfiles() {
  local manifest

  for manifest in "${EXTERNAL_LOCK_MANIFESTS[@]}"; do
    cargo metadata --manifest-path "$manifest" --format-version 1 >/dev/null
  done
}

increment_version() {
  local current="$1"
  local bump_kind="$2"
  local major minor patch

  IFS='.' read -r major minor patch <<<"$current"
  major=$((10#$major))
  minor=$((10#$minor))
  patch=$((10#$patch))

  case "$bump_kind" in
    major)
      major=$((major + 1))
      minor=0
      patch=0
      ;;
    minor)
      minor=$((minor + 1))
      patch=0
      ;;
    patch)
      patch=$((patch + 1))
      ;;
    *)
      die "unsupported bump kind: $bump_kind"
      ;;
  esac

  printf '%s.%s.%s\n' "$major" "$minor" "$patch"
}

version_is_greater() {
  local current="$1"
  local candidate="$2"

  awk -v current="$current" -v candidate="$candidate" '
    BEGIN {
      split(current, a, ".")
      split(candidate, b, ".")
      for (i = 1; i <= 3; i++) {
        if (b[i] + 0 > a[i] + 0) exit 0
        if (b[i] + 0 < a[i] + 0) exit 1
      }
      exit 1
    }
  '
}

ensure_remote_exists() {
  git remote get-url "$REMOTE_NAME" >/dev/null 2>&1 ||
    die "git remote '$REMOTE_NAME' is not configured"
}

ensure_tag_absent() {
  local tag="$1"

  if git rev-parse --verify "refs/tags/$tag" >/dev/null 2>&1; then
    die "tag '$tag' already exists locally"
  fi

  if (( pushed == 0 )) && git remote get-url "$REMOTE_NAME" >/dev/null 2>&1; then
    if git ls-remote --exit-code --tags "$REMOTE_NAME" "refs/tags/$tag" >/dev/null 2>&1; then
      die "tag '$tag' already exists on '$REMOTE_NAME'"
    fi
  fi
}

print_manual_publish() {
  local package

  printf 'Publish the remaining crates manually in dependency order:\n'
  for package in "$@"; do
    printf '  cargo publish -p %s --locked\n' "$package"
  done
}

main() {
  local run_push=1
  local run_verify=1
  local run_publish=0
  local version=""
  local bump_kind=""

  while (($# > 0)); do
    case "$1" in
      --major | --minor | --patch)
        [[ -z "$bump_kind" ]] || die "only one of --major, --minor, or --patch may be used"
        bump_kind="${1#--}"
        shift
        ;;
      --publish)
        run_publish=1
        shift
        ;;
      --no-verify)
        run_verify=0
        shift
        ;;
      --skip-push)
        run_push=0
        shift
        ;;
      -h | --help)
        usage
        exit 0
        ;;
      -*)
        die "unknown option: $1"
        ;;
      *)
        [[ -z "$version" ]] || die "version may only be provided once"
        version="$1"
        shift
        ;;
    esac
  done

  if [[ -z "$version" && -z "$bump_kind" ]]; then
    usage
    exit 1
  fi
  [[ -z "$version" || -z "$bump_kind" ]] || die "pass either an explicit version or one bump flag"

  need_cmd awk
  need_cmd cargo
  need_cmd git
  need_cmd mktemp

  local repo_root
  repo_root="$(git rev-parse --show-toplevel 2>/dev/null)" || die "must be run inside a git repository"
  cd "$repo_root"

  ensure_clean_worktree

  original_head="$(git rev-parse HEAD)"
  original_branch="$(git symbolic-ref --short HEAD 2>/dev/null)" ||
    die "release must run on a branch, not a detached HEAD"

  local old_version
  old_version="$(current_version)"
  [[ -n "$old_version" ]] || die "failed to read workspace version from $ROOT_MANIFEST"
  [[ "$old_version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "current version must match x.y.z"

  if [[ -n "$bump_kind" ]]; then
    version="$(increment_version "$old_version" "$bump_kind")"
  fi

  [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "version must match x.y.z"

  local version_changed=0
  if [[ "$old_version" != "$version" ]]; then
    version_is_greater "$old_version" "$version" ||
      die "new version $version must be greater than current version $old_version"
    version_changed=1
  fi

  tag_name="$version"

  if (( run_push == 1 )); then
    ensure_remote_exists
  fi
  ensure_tag_absent "$tag_name"

  started_changes=1

  if (( version_changed == 1 )); then
    printf 'Bumping workspace version %s -> %s\n' "$old_version" "$version"
    update_manifest_version "$version"
    refresh_external_lockfiles
    cargo check --workspace --all-targets --all-features
  else
    printf 'Releasing existing workspace version %s without a version bump\n' "$version"
  fi

  ensure_fmt_toolchain
  cargo "+$FMT_TOOLCHAIN" fmt --all --check
  cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
  cargo test --workspace --all-features --quiet --locked

  if (( version_changed == 1 )); then
    git add Cargo.toml "${RELEASE_LOCKFILES[@]}"
    if (( run_verify == 1 )); then
      git commit -m "chore: release $version"
    else
      git commit --no-verify -m "chore: release $version"
    fi
    commit_created=1
  fi

  git tag -a "$tag_name" -m "release $tag_name"
  tag_created=1

  if (( run_push == 1 )); then
    local push_args=(--atomic)
    if (( run_verify == 0 )); then
      push_args+=(--no-verify)
    fi
    if ! git push "${push_args[@]}" "$REMOTE_NAME" "HEAD:refs/heads/$original_branch" "refs/tags/$tag_name"; then
      die "failed to push release commit and tag to '$REMOTE_NAME'"
    fi
    pushed=1
    printf 'Pushed %s and tag %s to %s\n' "$original_branch" "$tag_name" "$REMOTE_NAME"
  fi

  release_complete=1

  local publish_failures=()

  if (( run_publish == 1 )); then
    local package
    for package in "${PUBLISH_ORDER[@]}"; do
      printf 'Publishing %s...\n' "$package"
      if cargo publish -p "$package" --locked; then
        printf 'Published %s\n' "$package"
      else
        printf 'warning: failed to publish %s; continuing\n' "$package" >&2
        publish_failures+=("$package")
      fi
    done
  fi

  if (( run_publish == 1 )); then
    if ((${#publish_failures[@]} == 0)); then
      printf 'Released %s (tag %s); all workspace crates published\n' "$version" "$tag_name"
      exit 0
    fi

    printf '\nwarning: crates.io publish did not complete for: %s\n' "${publish_failures[*]}" >&2
    print_manual_publish "${publish_failures[@]}" >&2
    exit 1
  fi

  printf 'Released %s (tag %s)\n' "$version" "$tag_name"
  print_manual_publish "${PUBLISH_ORDER[@]}"
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
  main "$@"
fi
