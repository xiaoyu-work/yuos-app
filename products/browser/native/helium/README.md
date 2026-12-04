# Helium source

This directory vendors the Helium sources matching the installed
`helium-bin` 0.22.6.1:

- `linux/` is `imputnet/helium-linux` tag `0.22.6.1`
  (`2bbc49a7139847c9df810ce6c72573aef007e57d`).
- `linux/helium-chromium/` is the Helium source tree pinned by that Linux tag
  (`imputnet/helium` commit `6f1d0ff021fab2350e031740ef156fc1cf02c531`).

Both trees retain their upstream license and attribution files. The Linux
repository's `helium-chromium` submodule is flattened into the vendored tree so
the Helium source is present in this repository.

The generic Chromium source is not duplicated here. Helium's build scripts
fetch the pinned Chromium release and apply the included patches. To build a
development browser with a fresh Chromium source checkout, run:

```bash
cd products/browser/native/helium/linux
scripts/docker-build.sh -c
```

This requires Docker and substantial disk space. Build artifacts and fetched
Chromium sources stay under the ignored `linux/build/` directory. The vendored
source is not yet wired into Yu OS's installed-browser package.
