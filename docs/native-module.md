# Native audio module — packaging & troubleshooting

Astra ships a native C++ addon, **`visualizer_dsp.node`** (the file name is historical), that
powers bit-perfect output. This guide is for anyone **packaging Astra from source** and for
triaging "exclusive output is unavailable" reports.

## What depends on the native module

- Bit-perfect / exclusive output (WASAPI Exclusive, CoreAudio HAL, ALSA hw)
- Process memory figures in the developer diagnostics

Regular playback goes through Web Audio and keeps working when the addon is missing.

## How the module is loaded at runtime

The addon is `require`d in the preload and backs `window.nativeAudioAPI`
([`src/preload/index.ts`](../src/preload/index.ts)):

- **Development:** `native/build/Release/visualizer_dsp.node` (relative to the preload output).
- **Packaged:** **`<app>/resources/native/visualizer_dsp.node`** (`process.resourcesPath/native/…`).

If that `require` throws, it is caught and native output is reported as unavailable. The failure
reason is logged to the DevTools console.

## Building & bundling the addon (for packagers)

1. **Build dependencies** (Linux): `build-essential`, `python3`, and **`libasound2-dev`** — the
   addon links ALSA (`-lasound`). macOS needs the Xcode Command Line Tools; Windows needs the
   Visual Studio Build Tools.

2. **Compile against the shipping Electron ABI**, not system Node:

   ```bash
   npm run rebuild:native      # node-gyp rebuild --target=<electron ver> --dist-url=electron headers
   ```

   A plain `node-gyp rebuild` / `npm run build:native` compiles against your system Node's ABI; the
   resulting `.node` will throw at load time inside Electron. Always use `rebuild:native`.

3. **Place the binary at `resources/native/visualizer_dsp.node`.** The official
   [`electron-builder`](../package.json) config does this automatically via `extraResources`
   (`native/build/Release/*.node` → `resources/native/`). If you repackage the app by hand or with
   a different tool, you must reproduce that layout — moving or flattening `resources/` breaks the
   packaged `require` path.

4. **Verify the artifact exists — the compile step is non‑fatal.** `postinstall` runs
   `npm run rebuild:native || echo '…'`, so a failed native build does **not** fail `npm install`;
   a broken package can ship silently. Mirror the CI check
   ([`.github/workflows/main.yml`](../.github/workflows/main.yml),
   [`release.yml`](../.github/workflows/release.yml)) and hard‑fail if the file is absent:

   ```bash
   test -f native/build/Release/visualizer_dsp.node || { echo "native module missing"; exit 1; }
   ```

> The reference AUR binary package sidesteps all of this by extracting the official prebuilt
> AppImage, which already contains a correctly‑placed `.node`. Building from source or repackaging
> a different artifact does not get that for free.

## Diagnosing a missing/broken module

Open DevTools (**Ctrl+Shift+I** / **F12** → Console) and look for:

```
Failed to load native addon: <error>
```

The `<error>` tells you which class of problem it is:

| Error text | Meaning | Fix |
|---|---|---|
| `ENOENT` / "no such file or directory" | The `.node` was not included at `resources/native/` | Fix packaging layout (step 3) |
| `cannot open shared object file: libasound.so.2` (or similar) | The binary is present but a shared library it links is missing/moved | Ensure `libasound`/`libstdc++`/`glibc` are present; rebuild for the target environment |
| `undefined symbol …` / `NODE_MODULE_VERSION` mismatch | Built against the wrong ABI (system Node instead of Electron) | Rebuild with `npm run rebuild:native` (step 2) |

Note that a binary which **worked before and then stopped after a system update** points to the
shared‑library / ABI cases above (the distro moved underneath a dynamically‑linked build), not a
missing file.
