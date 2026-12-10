TeX Draftroom now selects a standalone LaTeX document when you open a project. It skips code examples in included files and prefers a root document at the top of the project folder. If the selected document has a local `.latexmkrc`, the IDE uses that configuration by default.

This fixes the Beamer presentation build that selected `demo_documentation.tex` instead of `lecture.tex` or `talk.tex`. You can still switch decks in **Build settings**.

| Platform | Download |
| --- | --- |
| Linux x64 | `tex-draftroom-ide-0.1.2-linux-x64.tar.gz` |
| Windows 11 x64 | `tex-draftroom-ide-0.1.2-windows-x64.zip` |
| macOS 13 or later, Apple Silicon | `tex-draftroom-ide-0.1.2-macos-arm64.zip` |
| macOS 13 or later, Intel | `tex-draftroom-ide-0.1.2-macos-x64.zip` |

Extract the archive for your platform. The IDE uses your local LaTeX installation with `latexmk` and `synctex`. Windows builds are unsigned. macOS app bundles are ad-hoc signed. Compare the archive with its entry in `SHA256SUMS`. [Launch instructions](https://github.com/adnan343/tex-draftroom/blob/main/ide/README.md#download-and-launch)

All four archives were built on their target platforms. Root detection was tested on each runner, the LaTeX and SyncTeX integration test ran on Linux, and both macOS bundles passed signature verification.
