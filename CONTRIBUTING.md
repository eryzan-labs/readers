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

By contributing, you agree that your work is dual licensed under MIT or Apache-2.0,
as described in the README.
