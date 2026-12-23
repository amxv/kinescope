---
title: Continuous integration
description: Fail a build when a screen flickers, and keep the clip to look at.
order: 6
category: Guides
---

For a web page you need no display at all: [record the page](/docs/browsers) in a hidden browser. For anything else a virtual display is enough, so this works on ordinary Linux runners. Here it is for GitHub Actions:

```yaml
jobs:
  flicker:
    runs-on: ubuntu-24.04
    steps:
      - uses: actions/checkout@v6

      - name: Install kine and a virtual display
        run: |
          sudo apt-get update && sudo apt-get install -y xvfb
          curl -fsSL https://kinescope.ashray.xyz/install.sh | sh -s -- --version 0.2.0
          echo "$HOME/.local/bin" >> "$GITHUB_PATH"

      - name: Record the menu and check it
        run: xvfb-run -a -s "-screen 0 1280x800x24" ./scripts/check-menu.sh

      - name: Keep the clip if the check failed
        if: failure()
        uses: actions/upload-artifact@v7
        with:
          name: clip
          path: clip
```

And `scripts/check-menu.sh`:

```sh
#!/usr/bin/env bash
set -euo pipefail

./start-the-app &
./wait-until-it-is-loaded

kine record clip --events --until-still 1 --seconds 20 | while read -r event; do
  case "$event" in *'"ready"'*) ./open-the-menu & ;; esac
done

kine show clip
kine assert clip --no-flicker --settles-within 0.5
```

The names with `./` stand for your own scripts.

## Keep it reliable

- **Pin the version**, as above. A newer kine may find more.
- **Wait until the app has loaded** before you start to record, or its loading is part of the test.
- **Hide what always moves**, such as carets and spinners, or `--until-still` waits for its limit.
- **Leave some room in `--settles-within`.** Runners are slower than your computer and share their processor.
- A clip shows whatever your app showed. Don't upload it from builds with private data.
