# Releasing

## Before the first release

- [ ] Make the GitHub repo public. While it is private, nobody else can see its releases or the README's download link.
- [ ] Try the zip on a PC with a real graphics card, and on one without Rust or Visual Studio.
- [ ] Record a trailer and a GIF. Put the GIF at the top of the README.
- [ ] Make the itch.io page (below).

## Every release

1. Raise `version` in `Cargo.toml` and run `cargo test`, which updates `Cargo.lock` too. Commit and push.
2. Check the zip: `powershell -ExecutionPolicy Bypass -File tools\package.ps1`. It lands in `target\dist`.
3. Tag it with the same version and push the tag: `git tag v0.0.65`, then `git push origin v0.0.65`.
4. GitHub Actions tests, builds and leaves a **draft** release. Download its zip, play it, then publish.
5. Upload that same zip to itch.io and write a short devlog.

## The itch.io page

| Setting | Value |
|---|---|
| Kind of project | Downloadable |
| Upload | The zip from the GitHub release, ticked as Windows |
| Tagline | A real terminal where every letter is a 3D object and the cursor is a dinosaur |
| Price | To decide: no payments, or free with donations |
| Generative AI | Yes for code. Music and sound come from that code |
| Description | Paste `itch.html` through the `<>` view. It does not read Markdown |
| Tags | To decide, up to 10 |
| Visibility | Draft until it has been checked, then Public |

Pictures needed: cover 630x500, about 8 screenshots at 1280x720, and optionally a banner and background.
`--script` can take the screenshots (commands are in `src/headless.rs`).
