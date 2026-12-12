# TeX Draftroom v0.3.2 installer release checkpoint

## Milestone 1 · Scope and packaging plan

**Changed** — Established the release target as `ide-v0.3.2` and recorded the packaging plan. Linux x64 gets Debian, RPM, and pacman packages. Windows x64 gets a per-user NSIS installer. macOS gets separate disk images for Intel and Apple Silicon with an Applications shortcut.

**Verified** — The checkout started clean on `main` at `04987aa`. The existing native build makes a complete Electron payload with the compact TeX Live distribution. Its verification script already checks pdfLaTeX, XeLaTeX, LuaLaTeX, BibTeX, Biber, and SyncTeX without system TeX. The new installers can reuse that payload and those checks.

**Remaining** — Implement packaging and installed-payload checks, run the four native GitHub Actions jobs, publish the six installers with checksums, and verify the public release. The new release is scoped to installers. The earlier v0.3.1 release holds the portable archives.

## Milestone 2 · Installer implementation

**Changed** — Added the DEB, RPM, pacman, NSIS, and DMG build steps and updated the release workflow to collect six installer files. Linux packages install under `/opt/tex-draftroom` with a launcher and application menu entry. The Windows installer adds a Start menu shortcut and an uninstaller. The DMGs expose the app and an Applications shortcut. Updated the download instructions and bumped the IDE version to `0.3.2`.

**Verified** — The existing Node tests and Vite production build passed. The shell scripts and packaging module passed syntax checks, the workflow YAML parsed, and `git diff --check` passed.

**Remaining** — Run the native packaging workflow on `release/ide-v0.3.2-build`. The Linux job installs each format with its distribution package manager in a clean container. Windows runs silent setup and removal. Both macOS jobs mount their images and verify the signed app. Each format must pass bundled LaTeX PDF checks before publication.

**In progress** — GitHub Actions accepted commit `2601622` on `release/ide-v0.3.2-build`. [Installer workflow run](https://github.com/adnan343/tex-draftroom/actions/runs/48732271209)

## Milestone 3 · Native builds and installed-payload checks

**Changed** — Built the six v0.3.2 installers from commit `2601622d9474c23373f035eb799a42176b77ec06` using the four native runner jobs.

**Verified** — Ubuntu, Fedora, and Arch each installed and removed their package with the distribution package manager. Windows ran the NSIS installer and uninstaller. Both Mac runners mounted and verified the checksummed DMG and the ad-hoc signature on the app inside. All six installed or mounted payloads passed the bundled pdfLaTeX, XeLaTeX, LuaLaTeX, BibTeX, Biber, and SyncTeX checks with system TeX excluded. [Completed workflow](https://github.com/adnan343/tex-draftroom/actions/runs/48732271209)

**Remaining** — Verify the public release tag, asset list, and published checksum file independently of the workflow. Save the release result on `main`.

## Milestone 4 · Publication and public verification

**Changed** — Published all six installers and `SHA256SUMS` in the public v0.3.2 release. [TeX Draftroom v0.3.2](https://github.com/adnan343/tex-draftroom/releases/tag/ide-v0.3.2)

**Verified** — Downloaded the public checksum manifest and matched all six entries to GitHub's uploaded asset digests. The release was public and stable, and the remote `ide-v0.3.2` tag pointed at the tested commit. [SHA256SUMS](https://github.com/adnan343/tex-draftroom/releases/download/ide-v0.3.2/SHA256SUMS)

**Remaining** — The installer release is complete. Windows Setup is unsigned, and both macOS apps are ad-hoc signed. The bundled Biber processor on Apple Silicon requires macOS 14.2 or later.

## Milestone 5 · Published installer first launch

**Changed** — Added a first-launch workflow that downloads and verifies the published installers, installs or copies their payloads, then starts the real IDE with a new user profile. The test checks the **Field Notes** editor, the automatically rendered two-page PDF, the bundled toolchain indicator, and the SyncTeX output. It provides a PDF and a desktop result file for each successful target.

**Verified** — The workflow YAML parses with six targets and the smoke test passes a Node syntax check. The matrix covers Ubuntu, clean Fedora and Arch containers, Windows Server 2025, and macOS 15 on Intel and Apple Silicon.

**Remaining** — Run `verify/ide-v0.3.2-first-launch` on GitHub Actions and record the observed first-launch results. This is a verification workflow for the public release.

## Milestone 6 · First-launch results

**Changed** — Tested the six published v0.3.2 downloads in a separate workflow and collected the generated PDF and desktop state from each target. [First-launch workflow and artifacts](https://github.com/adnan343/tex-draftroom/actions/runs/48742209600)

**Verified** — The DEB on Ubuntu 24.04, RPM on Fedora 44, pacman package on Arch, Setup EXE on Windows Server 2025, and both macOS 15 DMGs passed. Each target started with no system TeX and a new IDE profile. The IDE opened **Field Notes**, selected bundled LaTeX, and automatically generated and rendered a two-page PDF with SyncTeX. I separately checked all six output files for their page count and sample text. Fedora and Arch used clean containers with the test-only `--no-sandbox` flag. Ubuntu used a fresh hosted VM with the default sandbox settings.

**Remaining** — First-launch verification is complete for the six targets above.

## Milestone 7 · Standalone IDE repository

**Changed** — Removed the tracked external editor setup scripts and rewrote the project and contribution guides for the desktop IDE. Moved the original two-page example into `ide/examples` without changing its contents. Kept the IDE, bundled TeX, installers, tests, license, and historical GitHub releases. The packaging workflow now has a build-only verification branch and runs first-launch smoke tests on freshly built installers.

**Verified** — The Node tests, Vite production build, documentation link checks, workflow and script syntax checks, and `git diff --check` passed. The moved example compiled and SyncTeX jumped to the included file on page two. The IDE still discovers existing system TeX and previously installed toolchains.

**Remaining** — Verify the clean GitHub checkout by packaging and launching all six installers. Update the repository description, topics, and default download to point to the standalone IDE.

**Handoff** — The clean-checkout test ran on commit `15aa6f3`. The final results are in milestone 8. [Source packaging and first-launch workflow](https://github.com/adnan343/tex-draftroom/actions/runs/48749630232)

## Milestone 8 · Standalone repository end-to-end verification

**Changed** — Updated the GitHub description and topics for the standalone IDE and promoted `ide-v0.3.2` as the Latest download. The IDE release assets, existing TeX discovery, and historical tags were preserved. [Current IDE release](https://github.com/adnan343/tex-draftroom/releases/latest)

**Verified** — A clean checkout of commit `15aa6f3` built all six installer formats. The DEB, RPM, and pacman packages passed in Ubuntu, Fedora, and Arch containers. Windows Setup passed on Windows Server 2025, and both copied DMG apps passed on macOS 15. Each opened the editor with a new profile, used bundled LaTeX, and compiled and rendered **Field Notes** with SyncTeX. All six generated PDFs were checked again for page count and sample text. Linux container checks use a test-only Electron sandbox override. [Workflow and generated PDFs](https://github.com/adnan343/tex-draftroom/actions/runs/48749630232)

**Remaining** — The standalone repository cleanup and end-to-end checks are complete.

## Milestone 9 · Fedora Wayland startup fix for v0.3.3

**Changed** — The Linux window opens when created. The window's theme background covers the initial load, and Linux startup no longer waits for Electron's first-paint event. Added a documented XWayland launch command for graphics troubleshooting.

**Verified** — On Fedora 45 KDE, RPM verification found no package changes. KDE listed no windows for the two affected processes. The NVIDIA kernel module was version 620.73.04 and its userspace library reported 620.85. With isolated profiles, the existing RPM compiled a PDF under XWayland with software rendering. The patched packaged app opened on the native Wayland session and compiled a PDF with the existing graphics configuration.

**Regression test** — The controlled test withheld the first-paint show callback. The old app compiled a PDF without showing a window. The patched app mapped a native Wayland window and compiled a PDF.

**Build and publication** — GitHub Actions built and tested all six installers from commit `512400a`, including first-launch PDF compilation with bundled TeX. GitHub published v0.3.3 as the latest stable release. Its installer digests match the published `SHA256SUMS`. [Patch release workflow](https://github.com/adnan343/tex-draftroom/actions/runs/48756390590) · [v0.3.3 release](https://github.com/adnan343/tex-draftroom/releases/tag/ide-v0.3.3)

**Published RPM check** — Downloaded the v0.3.3 RPM from the public release, verified its SHA-256, and extracted it into the workspace. On the affected Fedora 45 KDE session, its executable mapped the TeX Draftroom window over native Wayland with a fresh profile and no graphics overrides. On first launch it compiled the two-page **Field Notes** PDF. The page count and text on both pages were checked independently. The local test used the extracted files and made no system package changes.

**Remaining** — The release and verification are complete.

## Milestone 10 · TeX Draftroom icon and themed title bar

**Changed** — The app’s green TeX mark is registered with the Linux desktop, embedded in the Windows app and Setup, and included in the macOS app bundle. The top toolbar is also the draggable title bar. Its colors follow the appearance setting, with room for the native window controls and for the editor actions at the minimum window width.

**Verified** — A packaged candidate opened over native Wayland on Fedora KDE. The title bar and window controls appeared without a second KDE title bar. The toolbar changed between light and dark, reserved space for the window controls, and compiled the sample PDF with bundled LaTeX. The Node tests and Vite build passed.

**Installer and layout checks** — The locally built RPM contains the desktop entry and the hicolor icon. On Fedora Wayland, the Appearance and Compile controls fit inside the native caption area at the 760-pixel minimum window width.

**First CI run** — Ubuntu and macOS Apple Silicon passed the first-launch and appearance checks. The Fedora container installed the RPM and reached the icon check, where the unavailable `cmp` command stopped the job. The Linux check now compares the installed icon’s SHA-256 with the source asset using the same tool as the existing app-bundle check. [Initial v0.3.4 workflow](https://github.com/adnan343/tex-draftroom/actions/runs/48788435295)

**Published** — The release workflow built and tested all six installers from commit `371a3ef` and published v0.3.4 as the latest stable release. Every installer passed the light and dark title bar checks and compiled and rendered the **Field Notes** PDF with bundled LaTeX. The six PDFs were independently checked for page count and sample text. The published asset digests match `SHA256SUMS`. [v0.3.4 release workflow](https://github.com/adnan343/tex-draftroom/actions/runs/48789970627) · [v0.3.4 release](https://github.com/adnan343/tex-draftroom/releases/tag/ide-v0.3.4)

**Remaining** — The release and verification are complete.

## Milestone 11 · Continuous PDF scrolling for v0.3.5

**Changed** — The preview shows PDF pages in a continuous vertical layout. The page counter follows scrolling, the toolbar jumps between pages, and the preview retains its position through zoom and successful recompilation. Rendering is limited to pages near the viewport, and SyncTeX uses the coordinates on the selected page.

**Verified** — On Fedora KDE Wayland, the preview RPM compiled and rendered the two-page sample with bundled LaTeX. The test exercised wheel scrolling, page buttons, zoom, and forward and inverse SyncTeX. A 32-page document also verified mixed page sizes, rendering after a long scroll, release of offscreen canvases, and position retention after recompilation.

**Published** — GitHub Actions built all six installers from commit `bb01473` and published v0.3.5 as the latest stable release. Every installer compiled and rendered **Field Notes** with bundled LaTeX, scrolled to the second page, and returned to the first with the toolbar. The six generated PDFs were checked independently for page count and sample text. The published asset digests match `SHA256SUMS`. [v0.3.5 release workflow](https://github.com/adnan343/tex-draftroom/actions/runs/48797568776) · [v0.3.5 release](https://github.com/adnan343/tex-draftroom/releases/tag/ide-v0.3.5)

**Remaining** — The release and verification are complete.

## Milestone 12 · Fedora Copr publishing for v0.3.5

**Prepared** — Created a source RPM from the published v0.3.5 commit `bb01473` in `ide/release/copr-v0.3.5/`. It uses the existing source packaging entry point, with internet access inside the Copr builders to fetch build dependencies. The tested RPM specification is at `.github/tools/installers/fedora-copr.spec`.

**Verified** — RPM checked the source package digests and extracted the release archive. Clean Fedora 44 and 45 containers both built v0.3.5 and passed the bundled TeX checks.

**Submitted** — Created the public `adnan343/tex-draftroom` project after Fedora Account sign-in. Copr accepted build `11478265` for Fedora 44 and 45 on x86-64. [Copr project](https://copr.fedorainfracloud.org/coprs/adnan343/tex-draftroom/) · [Copr build](https://copr.fedorainfracloud.org/coprs/adnan343/tex-draftroom/build/11478265/)

**Published** — Build `11478265` succeeded on both targets. The public Fedora 44 and 45 repository metadata lists the matching v0.3.5 x86-64 packages and DNF enables package signature checks. On a clean Fedora 44 container, `dnf copr enable` and `dnf install tex-draftroom` installed the signed package from Copr. The app compiled the two-page sample and passed the scrolling check on first launch.

**Upgrade check** — A clean Fedora 45 container installed the GitHub RPM, enabled Copr, and used `dnf upgrade tex-draftroom` to replace `0.3.5-1` with signed `0.3.5-1.fc45` from Copr. Signature verification passed. The app compiled the sample with bundled LaTeX and scrolled through both pages. The public Fedora 44 and 45 packages use Copr key fingerprint `4CF0B32D8F0A4F82FB4652BBB22015B739C647D6`.

**Remaining** — Publication and DNF verification are complete.

## Milestone 13 · Automatic Fedora Copr publishing

**Changed** — The installer release workflow submits stable releases to Copr once GitHub publishes them. The Copr workflow also handles releases published manually on GitHub and can be dispatched for a retry. It checks for a successful or active build of the same stable version before submitting a new one.

**Configured** — The Copr package uses a custom source script to read the release tag and commit from the webhook payload. The script loads the source helper and spec template from the repository's default branch. The helper verifies the public release and the IDE's version before preparing the source RPM from the published commit. The GitHub Actions secret `TEX_DRAFTROOM_COPR_WEBHOOK` holds the webhook URL scoped to this Copr project.

**Verified locally** — Downloaded the published v0.3.5 source, matched its IDE manifest to the release tag, generated the SRPM, and ran RPM's source extraction and preparation. The helper rejected a prerelease tag and a commit that did not match the published tag.

**Verified in GitHub and Copr** — A stable rerun found the existing successful Copr build `11478265` and completed without queuing another build. A separate run submitted build `11478314` to a temporary Copr subrepository for Fedora 44 and 45 x86-64. The resulting SRPM contains the exact GitHub release archive and locally verified spec. [Stable rerun](https://github.com/adnan343/tex-draftroom/actions/runs/48936453476) · [Isolated run](https://github.com/adnan343/tex-draftroom/actions/runs/48936450919) · [Copr test build](https://copr.fedorainfracloud.org/coprs/adnan343/tex-draftroom/build/11478314/)

**Verified end to end** — Copr completed both isolated binary builds and the GitHub Actions run succeeded. The isolated repositories list `0.3.5-1.fc44` and `0.3.5-1.fc45`. Both public RPM URLs responded with file sizes matching the repository metadata.

**Remaining** — The next stable GitHub release will use the production path. The end-to-end test reused the existing v0.3.5 GitHub release.

**Retry** — Use **Actions → Publish TeX Draftroom to Fedora Copr → Run workflow** with the published tag. Select the temporary subrepository option for a test build.
