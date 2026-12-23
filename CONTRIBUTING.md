# Contributing

Bug reports and changes are welcome. For anything larger than a fix, please open an issue first, so that we agree on the direction before you spend time on it.

A useful bug report has the system, `kine --version`, the command, and what happened instead of what you expected. For a flicker that was missed or reported wrongly, `timeline.json` helps most. Look through it first, and share pictures or video only if nothing private is on them.

To change something:

1. Build with `cargo build --release`. [AGENTS.md](AGENTS.md) lists what each system needs. boatparty, which it also mentions, is optional.
2. Make the change with a test. For flicker detection, run the accuracy scores before and after and include both.
3. Run `just check`.
4. Open a pull request that says what changes for people who use kine.

Contributions are licensed under [Apache-2.0](LICENSE), like the rest of the project.
