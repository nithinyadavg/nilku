# Contributing

Bug reports, fixes and forks are all welcome. This is a hobby project, so replies may take a while.

1. Run it with `cargo run`. Changes in `ui/` need a rebuild, because those files are built into the app.
2. Run `cargo test` before opening a pull request. GitHub then builds all three systems for you.
3. Keep one pull request to one change.

Two rules protect the people using it:

- A message from a web page (`Ev::Page`) is never trusted. If a page needs to trigger something new, add it to `PAGE_KEYS` and ask what a hostile page could do with it.
- Nothing new may be written to disk or sent over the network without the person choosing it.
