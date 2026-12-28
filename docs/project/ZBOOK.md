# HP ZBook 15 development guide

Expected hardware is Haswell with 32 GB RAM, a 250 GB SSD, Intel HD 4600 and Quadro K1100M. Verify what the current session actually exposes. Checked on 2026-12-28: both GPUs have Vulkan drivers, the session is KDE on Wayland, and Rune picks the Intel GPU because the compositor uses it. A remote shell may lack access to the graphical session.

## Read-only inventory

```sh
uname -m
cat /etc/os-release
free -h
df -h .
lscpu
printf '%s / %s / %s
' "$XDG_SESSION_TYPE" "$WAYLAND_DISPLAY" "$DISPLAY"
command -v blood cargo rustc cc pkg-config
blood --version
rustc -Vv
cargo --version
command -v lspci && lspci -k | grep -EA3 'VGA|3D|Display'
command -v vulkaninfo && vulkaninfo --summary
command -v glxinfo && glxinfo -B
```

Run available probes independently. Missing optional utilities do not establish missing driver support. Check the renderer selected by Rune itself. Do not presume the discrete GPU is faster or required.

## Build discipline

Start with `CARGO_BUILD_JOBS=2` and `CARGO_PROFILE_DEV_DEBUG=1` scoped to the build shell. Compile the smallest upstream example first. Check target directory growth and available space before release builds. Avoid global compiler settings, machine-specific distribution binaries and driver changes. Keep one reusable local build directory, `.work/target`. Four jobs were comfortable for the bridge build, with about 25 GB of memory still available. No automatic cache purges.

If native startup fails, save the adapter, renderer, session type and first actionable error. Try documented upstream alternatives only. A headless pass does not prove Wayland support. Reserve Arc B580 testing and large sustained workloads for a separate machine later.
