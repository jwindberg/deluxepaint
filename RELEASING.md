# Releasing DeluxePaint

Releases stay private: the repository and its releases are private, and
DeluxePaint must never be published (see CLAUDE.md).

Versions are `MAJOR.MINOR.PATCH`, one for the whole workspace, in the
root `Cargo.toml`. The About box, the packages and the installers all
take it from there.

1. `tools/bump_version.sh 0.2.0` sets the version in `Cargo.toml`,
   `Cargo.lock` and the Linux metadata, and starts
   `release-notes/0.2.0.md`.
2. Write the release notes: what's new since the last version, for people
   trying it.
3. Commit, then tag and push:

   ```
   git commit -am "DeluxePaint 0.2.0"
   git tag v0.2.0
   git push origin main v0.2.0
   ```

4. The Release workflow (`.github/workflows/release.yml`) checks that the
   tag matches the version, builds the packages and attaches them to a
   draft pre-release with the notes:
   - `DeluxePaint-0.2.0-macOS.dmg`: Apple silicon and Intel
   - `deluxepaint_0.2.0_amd64.deb`, `deluxepaint_0.2.0_arm64.deb`
   - `DeluxePaint-0.2.0-x86_64.AppImage`, `DeluxePaint-0.2.0-aarch64.AppImage`
   - `DeluxePaint-0.2.0-windows-x64-setup.exe` and `DeluxePaint-0.2.0-windows-x64.zip`
5. Try the packages, then publish the draft on GitHub's Releases page
   (still private to the repository's collaborators).

To build the packages without a release, run the workflow by hand
(Actions ▸ Release ▸ Run workflow); they're left as the run's artifacts.

## Building packages by hand

- Linux: `cargo build --release && tools/make_linux_packages.sh` makes the
  `.deb` (and the AppImage, with `appimagetool` installed) in
  `target/packages`.
- Mac: `tools/make_mac_app.sh` installs the app in `/Applications`;
  `tools/make_mac_app.sh --universal --dmg target/packages` makes the disk
  image.
- Windows: see the top of `packaging/windows/DeluxePaint.iss` (Inno Setup 6).

## From source

`tools/install.sh` (Linux, Mac) and `tools/install.ps1` (Windows) build and
install DeluxePaint for this user, offering to install Rust and the build
tools first, and put it in the app menu or Start menu.

## Signing

The Mac app is signed ad hoc and not notarized, and the Windows installer
isn't signed, so each system warns the first time (the release notes say
how to open it). Signing needs an Apple Developer ID and a Windows
code-signing certificate; `tools/make_mac_app.sh` uses a Developer ID when
the Mac has one.
