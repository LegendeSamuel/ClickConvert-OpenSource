# Third-party notices

## FFmpeg

The source repository does not include FFmpeg. `app/package/build-msix.ps1` copies the `ffmpeg.exe` found on the build machine's `PATH` into a locally built MSIX. Its version, configuration, and license therefore depend on the binary supplied by the builder.

The private `0.3.1` pilot used FFmpeg `8.1.2-full_build-www.gyan.dev`, configured with `--enable-gpl`, `--enable-version3`, and `--enable-libx264`. That pilot is not a public release. Before distributing any MSIX, pin the exact FFmpeg build and provide its applicable license notices and corresponding source as required by its license.
