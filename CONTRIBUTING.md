# Contributing to Sankasi OS

Thank you for your interest in Sankasi OS. It is in early development, so
expect things to move quickly.

## Ways to contribute

- Report bugs and request features with the issue templates.
- Fix a bug or improve the docs with a pull request.
- For larger changes, open an issue first so we can agree on the approach.

## Development setup

See the "Building" section of `README.md`. In short, on Debian or Ubuntu:

    sudo apt-get install build-essential pkg-config libwayland-dev libxkbcommon-dev \
        libinput-dev libudev-dev libgbm-dev libdrm-dev libseat-dev libpam0g-dev
    cargo build --workspace
    cargo test --workspace

## Pull requests

- Keep each pull request focused on one change.
- Add or update tests for behaviour you change. Do not weaken or delete an
  existing test to make it pass; fix the code or explain the test change in
  the pull request.
- Run `cargo fmt` on the code you touched and make sure `cargo build` and
  `cargo test` pass.
- Describe what changed and why. Screenshots help for visual changes.

## Developer Certificate of Origin (DCO)

We use the [Developer Certificate of Origin 1.1](https://developercertificate.org/)
instead of a contributor licence agreement. By signing off a commit you certify
that you wrote it, or otherwise have the right to submit it under the
project's licence (Apache-2.0).

Sign off every commit by adding a line to the commit message:

    Signed-off-by: Your Name <your.email@example.com>

`git commit -s` adds it for you. Use your real name. Pull requests with
commits that are not signed off cannot be merged. To sign off commits you
already made, run `git rebase --signoff main` and force-push your branch.

## Licence

By contributing, you agree that your contributions are licensed under the
Apache License 2.0 (see `LICENSE`). The Sankasi name and logo are not covered
by that licence; see `TRADEMARKS.md`.

## Code of conduct

Everyone taking part in the project follows our
[Code of Conduct](CODE_OF_CONDUCT.md).
