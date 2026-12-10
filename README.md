# Lenovo 24-Zone RGB Controller (Linux Port)

[![Linux / Rust](https://skillicons.dev/icons?i=linux,rust)](https://github.com/JVN321/LOQ-24-zone-RGB-controller)

A lightweight, native high-performance Linux daemon and web controller for managing **24 independent RGB zones** on Lenovo LOQ laptops. Driven by a native Rust backend with direct USB HID control and a glassmorphic Axum web interface.

---

## Quick Start & Installation

### Option A: Prebuilt Universal Release (Recommended — No Compiler Needed)

Download and extract the latest precompiled release archive for your Linux system:

```bash
# 1. Download and extract the latest release archive
curl -sSL https://github.com/JVN321/LOQ-24-zone-RGB-controller/releases/latest/download/loq-rgb-controller-linux-x86_64.tar.gz | tar -xz
cd loq-rgb-controller-linux-x86_64

# 2. Run the quick installer
./install.sh
```

Open your browser at **[http://127.0.0.1:7070](http://127.0.0.1:7070)**.

---

### Option B: Build from Source (Git Clone)

If you prefer to compile directly from source:

```bash
git clone https://github.com/JVN321/LOQ-24-zone-RGB-controller.git
cd LOQ-24-zone-RGB-controller
./install.sh
```

#### Updating & Deploying Changes
Whenever you pull updates or modify code, use the automated deployment script to rebuild, stop running daemons safely, update binaries, and restart the service:

```bash
./deploy.sh
```

---

### Option C: Manual Installation


#### 1. Install System Dependencies

Select your Linux distribution to install required dependencies (HID drivers, PipeWire audio, Wayland/X11, Clang compiler):

#### Arch Linux
```bash
sudo pacman -S --needed \
    alsa-lib \
    libx11 \
    libxi \
    libxrandr \
    hidapi \
    pkgconf \
    base-devel \
    clang \
    wayland \
    libxkbcommon \
    mesa \
    pipewire \
    dbus \
    grim
```

#### Fedora (Workstation / Silverblue / Kinoite)
```bash
sudo dnf install -y \
    alsa-lib-devel \
    libX11-devel \
    libXi-devel \
    libXrandr-devel \
    hidapi-devel \
    pkgconf-pkg-config \
    gcc \
    wayland-devel \
    libxkbcommon-devel \
    mesa-libEGL-devel \
    mesa-libgbm-devel \
    pipewire-devel \
    dbus-devel \
    clang \
    grim
```

#### Debian / Ubuntu
```bash
sudo apt-get update && sudo apt-get install -y \
    libasound2-dev \
    libx11-dev \
    libxi-dev \
    libxrandr-dev \
    libhidapi-dev \
    pkg-config \
    build-essential \
    libwayland-dev \
    libxkbcommon-dev \
    libegl1-mesa-dev \
    libgbm-dev \
    libpipewire-0.3-dev \
    libdbus-1-dev \
    clang \
    grim
```

---

### 2. Configure Hardware Permissions (udev)

Allow non-root access to the USB HID keyboard controller:

```bash
# 1. Copy the udev rule
sudo cp 99-loq-rgb.rules /etc/udev/rules.d/

# 2. Reload and trigger udev rules
sudo udevadm control --reload-rules
sudo udevadm trigger

# 3. Add your user to input and plugdev groups
sudo usermod -aG input $USER
sudo usermod -aG plugdev $USER

# Log out and log back in (or run 'newgrp input')
```

---

### 3. Build & Run

```bash
# 1. Compile the Rust workspace
./build.sh

# 2. Start the controller daemon
./target/release/rgb-server

# 3. Open the Web UI in your browser
# Navigate to: http://127.0.0.1:7070
```

---

### 4. Enable Startup Service (systemd) & Automated Deployment

#### Automated Deployment (Recommended)
To deploy, update, or restart the RGB controller service cleanly in one step without encountering `Text file busy` errors:

```bash
./deploy.sh
```

`deploy.sh` automatically stops active services, compiles the workspace in release mode, copies `rgb-server` and `rgb-server-wrapper.sh` to `~/.local/bin/`, performs the LampArray host unlock handshake, and starts/reloads the systemd service.

#### Manual Service Setup
To configure the user systemd service manually:

```bash
# 1. Install binary and Wayland wrapper script
mkdir -p ~/.local/bin
cp target/release/rgb-server ~/.local/bin/
cp rgb-server-wrapper.sh ~/.local/bin/
chmod +x ~/.local/bin/rgb-server ~/.local/bin/rgb-server-wrapper.sh

# 2. Install user systemd service
mkdir -p ~/.config/systemd/user
cp rgb-controller.service ~/.config/systemd/user/

# 3. Enable and start the service
systemctl --user daemon-reload
systemctl --user enable rgb-controller.service
systemctl --user start rgb-controller.service
```

**Service Management Commands:**
```bash
# Check service status
systemctl --user status rgb-controller.service

# View live logging output
journalctl --user -u rgb-controller.service -f

# Restart daemon service
systemctl --user restart rgb-controller.service
```

---

## Keyboard Zone Layout

The Lenovo LOQ keyboard features 24 physical RGB zones across the keyboard:

![Keyboard Zone Layout](rgb-server/static/layout.png)

---

## Features & Supported Effects

- **24 Granular RGB Zones:** Independent color and animation control per zone.
- **High Performance:** Low-latency updates up to 60 FPS driven directly by Rust.
- **Favorites & Preset Cycle:** Star your favorite lighting presets in the Web UI and cycle through them globally using a custom assignable hotkey (Default: `Alt+P`).
- **Direct USB HID Control:** Native LampArray protocol communication with zero bloatware.

### Available Lighting Presets

| Category | Presets |
|---|---|
| **Dynamic & Ambient** | Rainbow Wave, Rainbow Cycle, Rainbow Breath, Color Wheel, Color Sweep, Color Scan, Aurora, Nebula, Sparkle, Chromatic Breath, Breathing, Pulse, Ferrari RPM |
| **System & Hardware** | CPU-Mem-GPU Thermal Status, Screen Ambiance *(Wayland/X11 Screen Capture)* |
| **Audio Reactive** | Audio Sparkle, Audio Sparkle Rainbow, Audio Sparkle Media, Audio Ripple *(PipeWire Loopback)* |
| **Typing Reactive** | Typing Rainbow Ripple, Keyboard Wave *(Water ripple physics on keypress)*, Reactive Row *(Row keypress hold & fade with multi-mode rainbow shifts & inversion)* |
| **Custom & Layering** | Interactive 24-Zone Static Color Palette, Multi-Effect Layering with opacity & priority stacking |

---

## Troubleshooting & Recovery

### 1. What is Autonomous Mode & The LampArray Handshake Protocol?
Under the USB HID LampArray specification (Usage Page `0x59`), **Autonomous Mode** (Report ID `0x06`) toggles LED control authority:
- **Enabled (`0x01`)**: The keyboard's internal firmware plays built-in hardware color waves.
- **Disabled (`0x00`)**: The firmware halts built-in animations and surrenders full control to `rgb-server` for custom per-zone frame updates (Reports `0x04`/`0x05`).

**Cold Boot / Hard Reset Discovery Requirement:**
When the laptop undergoes a full hard reset or battery drain, the ITE 8258 controller boots into `STATE_UNINITIALIZED`. In this state, the firmware ignores standalone `0x06 0x00` control reports until the host performs the **LampArray Discovery Handshake Protocol**:
1. Host queries **Report `0x01`** (`LampArrayAttributesReport`) -> Microcontroller transitions to `STATE_ATTRIBUTES_DISCOVERED`.
2. Host queries **Report `0x02`/`0x03`** (`LampAttributesRequestReport`/`ResponseReport`) for **every lamp** -> Microcontroller prepares the complete lamp map.
3. Host sends **Report `0x06`** (`[0x06, 0x01]`, then `[0x06, 0x00]`) -> Microcontroller unlocks and enters `STATE_HOST_CONTROLLED`.

`rgb-server` and `disable_autonomous` execute this complete handshake automatically, so Windows Dynamic Lighting is **not** required to unlock host control on Linux.

### 1a. Why did booting Windows and toggling Dynamic Lighting seem to fix it?
The ITE controller can end up in a **stale control state**: its internal `AutonomousMode` value is already `0`, but the lighting engine has fallen back to the firmware effect (for example after a shutdown, S4/hibernate, power-state change, or a Windows/Linux switch while standby power keeps the controller alive).

Per the HID spec, writing `0` when the controller already believes it is host-controlled is a **no-op**, so Linux's `0x06 0x00` was silently ignored and the firmware kept painting over every frame. Toggling Windows Dynamic Lighting forced a real **`1 -> 0` transition**, which is why the Windows round-trip appeared to restore Linux control.

The daemon now:
- always forces a real **`0x06 0x01` -> `0x06 0x00`** transition during takeover (plus a retry), and
- sends **`0x06 0x01`** on a clean shutdown so the next boot starts from a genuine firmware-controlled state.

This makes the Windows Dynamic Lighting round-trip unnecessary.

### 2. Microcontroller Recovery from Upgrade Mode (`048d:89db`)
If the ITE Tech keyboard controller receives malformed or unpadded packets, it may crash into fallback bootloader mode (`048d:89db ITE Upgrade Mode` in `lsusb`).

Because USB VBUS standby lines remain powered even during soft reboots, the chip stays in bootloader mode. To reset back to Normal Mode (`048d:c693`):
1. **Shut down the laptop completely.**
2. **Unplug the power adapter for 5–10 seconds** to completely discharge motherboard standby capacitors (or run `cargo run --example usb_reset`).
3. **Power back on.** The keyboard controller cold-boots back into normal mode, and `rgb-server` takes host control.

---

## Architecture Overview

- **Frontend (UI):** Embedded HTML5/CSS3/JS page (`rgb-server/static/index.html`) using WebSockets and REST API for real-time visualization and settings management.
- **Server:** `rgb-server/` — Axum web server hosting REST endpoints and WebSocket frame broadcast hubs.
- **Backend (Rust):** `rust-backend/` — Core Rust crate managing HID hardware drivers, PipeWire audio samplers, evdev hotkeys, and preset modules.

---

## Creating Custom Effects

You can implement customized static or dynamic effects using Rust:

1. Create a new file under `rust-backend/src/presets/` (e.g., `my_custom_effect.rs`) implementing the `Effect` trait.
2. Expose your module in `rust-backend/src/presets/mod.rs`:
   ```rust
   pub mod my_custom_effect;
   ```
3. Add your `PresetMetadata` config block inside `get_available_presets()` in `presets/mod.rs`.
4. Hook your constructor into `build_effect_inner` in `rust-backend/src/lib.rs`.

---

## Credits & Acknowledgments

This project was initially based on and ported from the original Windows version by [DChitale](https://github.com/DChitale):
- **Original Windows Repository:** [DChitale/LOQ-24-zone-RGB-controller](https://github.com/DChitale/LOQ-24-zone-RGB-controller)

It was subsequently completely remade into a high-performance Linux native daemon and web interface. Special thanks to [DChitale](https://github.com/DChitale) for laying the initial groundwork for Lenovo LOQ 24-zone RGB keyboard control!

---

## License

This project is licensed under the [MIT License](LICENSE).
