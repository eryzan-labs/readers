# Contributing

Thanks for helping.

1. Open an issue first for big changes, so we can agree on the approach.
2. Fork the repo and create a branch.
3. Before opening a pull request, run:
   ```bash
   cargo fmt --all
   cargo clippy --all-targets -- -D warnings
   cargo test --all
   ```
4. Add a test for any bug you fix or feature you add.
5. Add a line under "Unreleased" in [CHANGELOG.md](CHANGELOG.md).

## Releasing

For maintainers:

1. Set the version in `Cargo.toml` (and the `eldoc` dependency of each crate), move the
   "Unreleased" entries in `CHANGELOG.md` under the new version, and commit.
2. Tag the commit (`git tag -a v0.3.0 -m "v0.3.0"`), push it, and publish a GitHub
   release for the tag. The release workflow attaches the Linux and Windows downloads.
3. When that workflow has finished, build and attach the macOS downloads on a Mac:
   ```bash
   .github/scripts/release-mac.sh v0.3.0 --upload
   ```
   Without `--upload` the script only builds and checks them.
4. Publish the crates to crates.io, `eldoc` first because the others depend on it:
   ```bash
   cargo publish -p eldoc
   cargo publish -p elweb
   cargo publish -p eloffice
   cargo publish -p elpdf
   ```

By contributing, you agree that your work is dual licensed under MIT or Apache-2.0,
as described in the README.
