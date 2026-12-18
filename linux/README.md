# VODKA on Linux (experimental)

Windows and Linux share one Tauri desktop launcher. On Linux, run the native `vodka-launcher` directly from the extracted package. It starts the Windows runtime with [umu-launcher](https://github.com/Open-Wine-Components/umu-launcher) and Proton, or with a configured Wine prefix. The scripts launch the command-line runtime directly. They do not require WebView2 or the Windows installer. Direct3D 12 runs through [vkd3d-proton](https://github.com/HansKristian-Work/vkd3d-proton). Skip the Windows Agility SDK download on Linux.

You need an x86-64-v3 CPU with AVX2, a current 64-bit Vulkan driver, a supported GPU and your own game files. Check `vulkaninfo --summary` for the hardware GPU before troubleshooting VODKA. A software renderer is unsuitable. The community reported gameplay on NVIDIA with GE-Proton 11-17 in [#204](https://github.com/skuza-oss/vodka/pull/204). That report covers an earlier build. Other drivers, GPUs and releases need testing.

## Desktop quick start

Use a graphical Linux session with GTK 3, WebKitGTK 4.1, desktop fonts and `xdg-utils` for opening folders and links. On Ubuntu 22.04 the runtime packages include `libgtk-3-0` and `libwebkit2gtk-4.1-0`. Keep the launcher, `vodka.exe`, `linux/` and `shader-replace/` together.

1. Install Bash, coreutils, grep, curl, cabextract, [umu-launcher](https://github.com/Open-Wine-Components/umu-launcher) and a recent [GE-Proton](https://github.com/GloriousEggroll/proton-ge-custom) or Proton Experimental. For plain Wine, see [Existing Wine installation](#existing-wine-installation).
2. Download `vodka-linux-x86_64.tar.gz` and `SHA256SUMS.txt` from the same release. Check the archive against its SHA-256 entry. Extract in a new, writable directory on a Linux filesystem apart from your game files.

```bash
sha256sum vodka-linux-x86_64.tar.gz
# Compare with the published checksum before extracting.
tar -xzf vodka-linux-x86_64.tar.gz
cd vodka
./vodka-launcher
```

3. If you have settings from an earlier Linux release, choose **Import settings** to bring them across or use the defaults. The original file stays unchanged. Choose the game executable, its folder or the parent of a `game/` subdirectory.
4. Open **System** and select your **Runner**. Start with **Proton**, **Series S** and frame generation **Off**. Automatic discovery prefers the newest GE-Proton 11-16 or later, then Proton Experimental, then older GE releases. Under **Runner paths**, you can select the folder containing `proton` or the Wine executable and set a separate prefix for each runner.
5. Select **Check setup**. If the compiler is missing, choose **Install shader compiler…**, review the Microsoft Windows SDK license and confirm the download. The launcher verifies the cabinet and DLL before installation. Check again to verify the files and paths.
6. Use **Prepare shaders** before the first session. **Full** checks all available pipelines up front. **Balanced** checks compute and previously used graphics pipelines. **Fast** only translates shaders. The first run can take a while as umu initializes the prefix and downloads its Steam runtime.
7. Choose **Play**. Close the game normally before exiting the launcher. Check **Logs** for skips or failures. Use **Copy** or **Open Logs Folder** and review personal paths before sharing.

Use **Saves** to import existing saves, back up current progress or restore a backup. In **Settings**, **Create shortcut** writes a quick-play entry named `VODKA.desktop` that runs this installation with `--play`. Remove it before moving the installation and recreate it afterwards.

Settings live in `$XDG_CONFIG_HOME/vodka/launcher-config.json` (usually `~/.config/vodka/launcher-config.json`), with launcher logs under `logs/` in the same directory. For portable settings, create `vodka-portable.txt` beside the launcher before first use. **Inherit** preserves environment variables and in-game settings. Explicit graphics overrides pin the corresponding F10 settings until you switch back to **Inherit**. Blank paths use the defaults below. An exported `WINEPREFIX` applies only to the runner selected by `VODKA_RUNNER` in the shell (Proton by default).

**Compatibility** remains experimental. For example, [#1107](https://github.com/skuza-oss/vodka/issues/1107) reported gameplay on a Radeon RX 6700 XT with GE-Proton 11-17 on v0.7.0, along with facial animation problems and a later crash. Linux updates are manual. Extract the new package into a fresh folder, retain your configuration, prefixes, saves and cache, then repeat the setup checks. If the previous installation is still present and the launcher reports a different core, choose **Use bundled core** to select the new copy of `vodka.exe`.

## Terminal quick start with Proton

1. Use the extracted Linux package above or download `vodka-win64.zip` and `SHA256SUMS.txt` from the same release. Compare `sha256sum vodka-win64.zip` with the ZIP entry. Extract into a new, writable folder on a Linux filesystem, separate from the game. Open a terminal there.
2. Install Bash, coreutils, curl, cabextract and umu-launcher through your distribution or trusted upstream packages. Install a recent [GE-Proton](https://github.com/GloriousEggroll/proton-ge-custom) or Proton Experimental. The scripts look in common Steam locations. To pick a specific install, set `PROTONPATH` to its directory, for example `export PROTONPATH="$HOME/.local/share/Steam/steamapps/common/Proton - Experimental"`.
3. Review the Microsoft Windows SDK license for your use. To download its x64 shader compiler from Microsoft, run the first command below. It verifies the SHA-256 of both the cabinet and DLL, then places `d3dcompiler_47.dll` beside `vodka.exe`. It leaves existing files and links alone. Skip this step if the same verified compiler is already installed in your prefix.
4. Run the checks and substitute your game path below. The folder can contain `game_scarlett_master.exe` directly or in a `game/` subfolder. An explicit executable path also works.

```bash
bash linux/setup.sh --install-compiler
bash linux/setup.sh --check
bash linux/run.sh --config
bash linux/run.sh --dry-run "/path/to/title" -- --console series-s
bash linux/run.sh --prepare full "/path/to/title"
LARP_FRAME_GENERATION=off bash linux/run.sh "/path/to/title" -- --console series-s
```

**Only the last command starts gameplay.** Substitute `balanced` or `fast` for `full` to change preparation mode. Preparation uses the same prefix and cache as gameplay. `setup.sh --check` checks local files and tools. `run.sh --print-env "/path/to/title"` previews the command. Both avoid starting a runner or creating state. `--config` starts the runtime to show paths. The first Proton invocation may initialize the prefix and let umu provision its Steam runtime. `--dry-run` loads the supplied image and binds imports without passing `--execute`. Use only trusted files and mods. Neither check confirms rendering.

## Existing Wine installation

Use a dedicated, initialized 64-bit prefix with the standard `Z:` mapping to `/`. Configure x64 **vkd3d-proton** (`d3d12.dll`, `d3d12core.dll`) and **[DXVK](https://github.com/doitsujin/dxvk)** (`dxgi.dll`) in the prefix's `drive_c/windows/system32`, or put the three trusted x64 DLLs next to `vodka.exe`. Wine's built-ins alone are insufficient. Do not mix the same prefix between plain Wine and Proton.

```bash
export VODKA_RUNNER=wine
export WINEPREFIX="$HOME/.local/share/vodka/wine"
# If needed, select an executable with export WINE=/absolute/path/to/wine
```

Then use the same setup and run commands above. The wrapper requests native D3D12 and DXGI for Wine and the native shader compiler for either runner. No prefix DLLs are overwritten by the wrapper.

## Graphics and optional libraries

Neither portable archive includes the optional GPU runtimes. Auto uses DLSS where available, then FSR, then the game's own upscaler. For FSR, use a trusted matching pair of Windows x64 files named `amd_fidelityfx_loader_dx12.dll` and `amd_fidelityfx_upscaler_dx12.dll`. Point to their folder before starting the wrapper.

```bash
export LARP_FSR_PATH="$HOME/.local/share/vodka/fsr"
bash linux/run.sh --print-env "/path/to/title"
```

The preview shows the translated path. Check the runtime log for the actual upscaler. The wrapper also converts absolute Linux paths in `LARP_DLSS_PATH`, `LARP_STREAMLINE_DIR`, `LARP_XESS_PATH`, `LARP_SDL_PATH`, `LARP_MODS_DIR` and `LARP_MNK_BINDINGS`. The last names a file. The others name directories. Windows paths in these variables pass through unchanged.

The graphics driver must expose Shader Model 6.6 and enhanced barriers through vkd3d-proton. Steam Deck and other integrated GPUs are unverified. For a game on removable storage, use its full path under `/run/media/` and confirm the drive is mounted before launching.

## Paths, options and troubleshooting

- If the window does not open, run `./vodka-launcher` from a terminal in your graphical session. The system loader reports missing libraries before the launcher can show a dialog. For a trusted release, `ldd ./vodka-launcher | grep 'not found'` lists missing dependencies. Check GTK 3, WebKitGTK 4.1 and your display session. For problems opening folders, check `/usr/bin/xdg-open`.
- Saves default to `$XDG_DATA_HOME/vodka/data` (usually `~/.local/share/vodka/data`). The default prefix is a sibling named `proton` or `wine`. Cache defaults to `$XDG_CACHE_HOME/vodka` (usually `~/.cache/vodka`). Keep saves, prefix and cache separate and outside the source tree. Back up saves before changing builds or runners.
- Set `LARP_LINUX_DATA`, `LARP_LINUX_CACHE` and `WINEPREFIX` to absolute Linux directories to override these defaults. The wrapper also accepts absolute Linux paths in `LARP_DATA_DIR` and `LARP_CACHE_DIR`. It converts paths to Windows syntax before launching. Avoid colons and backslashes in Linux filenames.
- Set `LARP_GAME_EXE` to reuse a game path. Put runtime options after `--`. For example, `LARP_FRAME_RATE=60 bash linux/run.sh "$LARP_GAME_EXE" -- --console series-s`. For runner output, append `>>"$HOME/vodka.log" 2>&1`.
- Some Proton versions lose VODKA’s terminal output. Under Proton, `run.sh` prints the path to a separate VODKA log (normally `~/.cache/vodka/last-run.log`). Copy it before the next run, including `--config` or shader preparation. Set `LARP_LOG_FILE=` to disable it. Wine leaves file logging off by default. The wrapper also streams that log to your terminal while the game runs; set `LARP_LOG_TAIL=0` to keep the terminal quiet.
- To choose a log on Proton or Wine, set `LARP_LOG_FILE` to an absolute file path in an existing writable directory outside the checkout. Each launch overwrites that file. The wrapper skips Linux paths pointing to symlinks or special files. If the file cannot be opened, logging continues on stderr. Review paths before sharing.
- For missing imports, check the complete archive and the chosen runner's x64 libraries. For shader errors, check the matching `shader-replace/` folder and verified compiler. Use a fresh folder if an existing DLL conflicts. An SDK cabinet warning about extra bytes at the end can occur during extraction. Both hashes must pass.
- If the log says `Load4` is missing on `RWByteAddressBuffer` while compiling `copies of positions`, check which shader compiler Wine loaded. Run `bash linux/setup.sh --check` from the extracted archive. If the compiler is missing, use `bash linux/setup.sh --install-compiler`, then launch through `linux/run.sh`. It requests the native compiler for that launch only. The expected x64 DLL SHA-256 is `3e56c1a0867aa04cbca948b3664fcac5d51275865cd044a45a3fd6ce636ee914`. With hardware ray tracing enabled and supported, look for `host ray tracing: on` in the startup log. See [the Proton report in #3](https://github.com/skuza-oss/vodka/issues/3).
- On Radeon with Resizable BAR (Smart Access Memory), the wrapper adds `nosam` to `RADV_PERFTEST`. Without it, the card's memory fills over an hour of play with command buffers the driver keeps, and the frame rate drops to about 11 fps once the card is full. If you launch without the wrapper, set `RADV_PERFTEST=nosam` yourself. `LARP_RADV_SAM=1` leaves it out.
- If the PC's RAM fills over a long session, watch `drm-memory-gtt` in the log's `card memory, as the kernel counts it` lines. With `nosam`, the driver's command buffers live there and vkd3d-proton's command allocators keep the largest size they reached. Under Wine, vodka destroys and remakes each allocator after 600 resets by default so that memory is given back (`LARP_ALLOCATOR_RESETS=<n>` sets the count, `0` turns it off).
- Under Wine, the shader forms that work around AMD's Windows driver (`LARP_PLAIN_INTS`, `LARP_HEAP_FIRST_LANE`, `LARP_NO_LIVE_QUADS`) are off by default, since that driver isn't used. If a shader looks wrong or the device is lost, set one of them to `1` to compare. Changing them translates the shaders again.
- On Radeon with Mesa RADV, try `LARP_RADV_TRANSFER_QUEUE=1` for frame rate. The wrapper adds `transfer_queue` to `RADV_EXPERIMENTAL`, so vkd3d-proton's copy queue runs on a real transfer queue. [LarpCity #498](https://github.com/larpcity/larp/issues/498) reported about half the frame time on an RX 7900 XTX. This is an experimental Mesa option; unset it if you see corruption or hangs. The wrapper also sets `AMD_VULKAN_ICD=RADV` unless you choose another AMD Vulkan driver.
- On Intel processors, the title's AMD-only instructions (`monitorx`, `mwaitx`, `insertq`) are patched in place where they first fault, so they no longer trap on every execution. The log shows `console instructions: monitorx/mwaitx patched in place` at start and `insertq calls a native thunk` for each site. If you suspect a problem, set `LARP_PATCH_WAITS=0` or `LARP_PATCH_INSERTQ=0` to emulate them each time instead.
- For steadier frame times, set the frame-rate cap (F10 → Picture, or `LARP_FRAME_RATE=30`) to a rate your CPU holds all the time, and try `LARP_EVEN_PACING=1`. To see what each long frame spent its time on, set `LARP_HITCH_MS=40`: every frame longer than 40 ms then logs a `hitch:` line with a breakdown. With FSR frame generation, the `frame generation shown:` lines report how evenly the generated and real pictures reach the screen; `LARP_FG_PACE_MADE=0` turns off timing the game's picture from when the GPU made the generated one (on with midframe pacing), to compare. `LARP_FG_MIDFRAME=0` turns off midframe pacing, which puts the game's own picture into the next frame's GPU work halfway through.
- For audio crackle, watch the log's `XMA audio, the last 10 s:` lines. If the count of emptied voices rises when you hear it, the decoders fell behind. The line splits that count by cause. `while a decoder held that voice` points at decoders paused by the CPU mid-pass; raising their priority helps (see `renice` below). `with too little decoded ahead` can be helped with `LARP_AUDIO_BUFFER_MS=200`. If it stays at 0 while it crackles, the output itself ran dry: the `audio output, the last 10 s:` line counts the game's writes that found nothing queued. If those rise with the crackle, raise the lead with `LARP_AUDIO_OUT_MS=80` (40 by default). Also check `pw-top`'s ERR column for the game. Under Proton the audio threads' priority has no effect unless your user may raise priority, so while in game you can raise them by hand: `for t in /proc/[0-9]*/task/[0-9]*; do case "$(cat $t/comm 2>/dev/null)" in "larp XMA decode"*|audio_client*|larp-apu-*|larp-dsp-*) sudo renice -n -10 -p "${t##*/}";; esac; done`.
- To compare frame rates against the previous defaults: `LARP_SWAP_BUFFERS=2` (swap chain buffers, default 3), `LARP_LATE_MOST=256` (host lists in flight, default 512) and `LARP_GEOMETRY_WHOLE=0` (tile-map streamed geometry on 16 GB cards).
- If streamed textures or geometry show garbage, try `LARP_TILES_AFTER_COPIES=1`, which makes new tile mappings wait for the copy queue as on Windows. Under Wine it's off by default because the wait stalled the queues.
- With Resizable BAR, the log line `host: card memory the CPU writes directly` should say `supported=true`, also with `nosam`. To test writing straight into the card's memory, set `LARP_HEAP_DIRECT=1` and `LARP_OBJECT_DIRECT=1`, and compare frame rates with them unset.
- For a vkd3d-proton shader translation failure, try the experimental `LARP_LOOP_SHAPE=1` on a build that includes [#745](https://github.com/skuza-oss/vodka/pull/745). This changes shader translation and may rebuild caches. Unset it to restore the default. Include the runner, GPU, driver and terminal output when reporting a problem.

## Build from a source checkout

The source-only `linux/build.sh` cross-compiles the Windows CLI. It requires rustup, [cargo-xwin](https://github.com/rust-cross/cargo-xwin), LLVM (`clang-cl`, `llvm-lib`, `lld-link`) and the Linux [DirectX Shader Compiler](https://github.com/microsoft/DirectXShaderCompiler/releases) on PATH. Set `DXC` to the compiler executable if needed. On Ubuntu 22.04, DXC v1.8.2505.1 works with the system glibc. Review cargo-xwin's Microsoft license terms before building. It may download SDK and CRT files on first use.

```bash
bash linux/build.sh --check-deps
bash linux/build.sh
```

With [devenv](https://devenv.sh), `devenv shell` (or direnv with the included `.envrc`) provides these tools, rustup and ShellCheck. On first entry it installs the Rust toolchain from `rust-toolchain.toml` with the `x86_64-pc-windows-msvc` target. The shell adds `vodka-build`, `vodka-setup`, `vodka-run` and `vodka-check`, which wrap the scripts in `linux/`. `vodka-check` lints and tests them. Based on LarpCity's devenv setup.

The dependency check reports the required Rust toolchain and target if missing. The executable goes to `target/x86_64-pc-windows-msvc/release/vodka.exe`. Keep the same `CARGO_TARGET_DIR` if you override the Cargo output path. The build always puts compiled shaders in `target/shader-replace/`. Run the same setup and launch commands from the checkout root. Run `bash linux/tests/launcher.sh` for offline wrapper tests.

### Building the shared launcher

Use a clean checkout of the release commit on x86-64 Ubuntu 22.04 with the pinned Rust toolchain, Node 24, pnpm 11.21.0 and the native dependencies listed in `.github/workflows/linux.yml`. Run `bash linux/build-native.sh`. It builds the shared frontend and the native release executable, then prints the build ID, path and SHA-256. To match an existing Windows build, set `VODKA_BUILD_ID` to that build’s ID before running the script.

Transfer the binary and independently recorded digest from a trusted build to the Windows release host. Run `scripts/build-release.ps1 -WithLinux -LinuxLauncher <file> -LinuxLauncherSha256 <digest> -BuildId <id>` on the same clean commit. With `-SkipBuild` the executable IDs must still match. The packager requires Python 3.10+ and verifies ELF architecture, embedded commit and version, build identity and SHA-256. Only the Linux archive includes the native Linux executable.

To package an already extracted matching portable ZIP on Linux, use the path, digest and build ID printed above and the release version without the leading `v`.

```bash
python3 -B linux/package.py /path/to/vodka-win64 vodka-linux-x86_64.tar.gz \
  --native "$LinuxLauncher" --sha256 "$LinuxLauncherSha256" \
  --commit "$(git rev-parse HEAD)" --version "$version" --build-id "$BuildId"
```

Run `python3 -B -m unittest discover -s linux/tests` for archive checks. After building the frontend, run `cargo test --locked --manifest-path launcher/src-tauri/Cargo.toml`. The Linux workflow also tests the extracted launcher under Xvfb and a private D-Bus session with a simulated runner.

Thanks to [HadesX23](https://github.com/skuza-oss/vodka/pull/1103) for the GE-Proton selection improvements and [XiRIseven](https://github.com/skuza-oss/vodka/pull/204) for the Proton launch flow, compiler source, Opus cross-build fixes and NVIDIA testing, [LarpCity](https://github.com/larpcity/larp) for the original Linux scripts, portastorta for independent build testing and theolindqvistcode for the Wine GPU and shader investigations ([#745](https://github.com/skuza-oss/vodka/pull/745), [#746](https://github.com/skuza-oss/vodka/pull/746)).
