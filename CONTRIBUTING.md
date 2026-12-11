# Contributing to TeX Draftroom

For a bug report, include the IDE version, operating system and CPU architecture, LaTeX engine, and the relevant build output. A small example project helps others reproduce the issue. Review logs before posting them so they contain no private project data.

## Check a change locally

From the repository root, run:

```sh
cd ide
pnpm install --frozen-lockfile
pnpm test
pnpm run build
```

Run `pnpm start` to open the IDE from source. For a change to compiling, previewing, or source navigation, build **Field Notes** and exercise build-on-save, **Jump to PDF**, and clicking the preview to return to the source. Use a disposable copy of the project when editing it. [Source requirements](ide/README.md#run-from-source)

## Check installers

Package the IDE natively for the target operating system and CPU. The package workflow tests the installed or mounted payload on Linux, Windows, and macOS. It verifies the bundled TeX toolchain and compiles **Field Notes** from the first graphical launch with a new profile.

Push a branch named `verify/ide-v<VERSION>-package` to run the source build and installer checks, using the version in `ide/package.json`. Use the **Verify the installed TeX Draftroom first launch** workflow to check already published installers. Build logs, PDFs, and local caches belong outside source commits.
