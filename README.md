# FluxScale Official Website (`website` branch)

Static bilingual (English / Simplified Chinese) website for [FluxScale](https://github.com/kldhsh123/FluxScale), designed for direct GitHub Pages deployment with zero build step.

## GitHub Pages Setup

1. Push this branch to GitHub: `git push -u origin website`
2. Open **Settings → Pages** in the repository.
3. Under **Build and deployment**, set **Source** to **Deploy from a branch**.
4. Select branch **`website`** and folder **`/ (root)`**, then save.

## Features

- Automatic English / Simplified Chinese detection (`?lang=en` / `?lang=zh`, `localStorage`, and `navigator.languages`) with instant toggle and localized UI screenshots.
- Live GitHub Releases API integration for Windows x64 & ARM64 `Setup.exe`, `Portable.zip`, file sizes, and `SHA256SUMS.txt`.
- Pure static HTML, CSS, and vanilla JavaScript (`.nojekyll` included).
