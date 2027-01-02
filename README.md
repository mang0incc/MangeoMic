# MangeoMic

Turn your Android phone into a microphone and audio receiver for your computer.

MangeoMic streams audio bidirectionally over your local network (LAN):

- **Phone → PC**: Use your Android phone as a microphone for any application
  on your computer (Discord, OBS, Zoom, recordings, etc.) via a virtual
  PulseAudio microphone.
- **PC → Phone**: Send your computer's audio output to your phone so it plays
  through Bluetooth headphones, effectively turning your phone into a
  wireless audio bridge.

Both directions can be used simultaneously.

## Architecture

    [PC]  <--- LAN / UDP --->  [Android Phone]  <--- Bluetooth --->  [Headphones]
     |                              |
     |  parec (monitor capture)     |  AudioTrack
     |  pacat (playback)            |  AudioRecord
     |  pactl (virtual mic setup)   |
     |                              |
     +-- Rust + egui desktop app    +-- Kotlin + Jetpack Compose app


### Components

- **Rust desktop client** (`mangeomic/`) — egui GUI, manages pairing,
  virtual microphone setup via PulseAudio, audio capture/playback.
- **Android app** (`mangeomic-android/`) — Jetpack Compose UI, mic capture,
  speaker playback, heartbeat/latency measurement.

## Protocol

All communication uses UDP.

| Port  | Direction       | Purpose                                              |
|-------|-----------------|------------------------------------------------------|
| 50004 | PC <-> Phone    | Pairing handshake                                    |
| 50006 | Phone -> PC     | Microphone audio + heartbeat (RTT measurement)       |
| 50008 | PC -> Phone     | Speaker audio (raw PCM, stereo, 44100 Hz, s16le)     |

### Pairing (port 50004)

1. PC broadcasts `MANGEO_DISCOVER` to `255.255.255.255:50004`
2. Phone replies with `MANGEO_HI` to the sender
3. PC sends `MANGEO_OK` to the phone
4. Both sides consider themselves paired; audio services start

### Microphone (port 50006)

- Phone sends raw PCM, mono, 44100 Hz, 16-bit signed little-endian
- Phone sends `MANGOVAR` + 8-byte epoch-ms timestamp every 500 ms
- PC echoes it back as `MANGOHI` + same timestamp
- Phone measures RTT from its own echo, PC measures RTT from its own echo
- Either side treats 5–10 seconds without a heartbeat as a disconnect
- Phone sends `MANGEO_BYE` when it stops streaming

### Speaker (port 50008)

- PC captures the default sink's monitor via `parec` and sends raw PCM,
  stereo, 44100 Hz, 16-bit signed little-endian, 4096 bytes per packet
  (~23 ms per packet)
- Phone receives on `AudioTrack` (streaming mode, low latency hint)
- Android routes audio to Bluetooth headphones automatically if connected;
  otherwise it plays through the phone's speaker

## Requirements

### Debian / Linux (desktop)

- Rust toolchain (1.70+)
- `pulseaudio-utils` (provides `pactl`, `pacat`, `parec`)
- `libx11-6`
- `libvulkan1`, `mesa-vulkan-drivers` (for egui rendering)
- A PulseAudio or PipeWire-Pulse session

### Android (phone)

- Android 11 (API 30) or newer
- Same Wi-Fi network as the computer
- RECORD_AUDIO and (Android 13+) POST_NOTIFICATIONS permissions

## Installation

### Debian package

Download the latest `.deb` from the releases page and install:

    sudo apt install ./mangeomic_0.3.0_amd64.deb

Or build from source:

    cd mangeomic
    cargo install cargo-deb
    cargo deb
    sudo apt install ./target/debian/mangeomic_0.3.0_amd64.deb

### Android

Install from Releases, or build the APK:

    cd mangeomic-android
    ./gradlew assembleRelease

## Usage

### First time

1. Make sure the phone and computer are on the same Wi-Fi network.
2. Open MangeoMic on the computer. It automatically creates a virtual
   microphone called `MangeoMic_Virtual_Mic` (visible to all apps through
   PulseAudio).
3. Open MangeoMic on the phone and grant microphone + notification permissions.
4. On the computer, press **FIND PHONE**.
5. On the phone, press the microphone button to enter pairing mode.
6. Within a few seconds the two devices pair and the microphone stream starts.

### Microphone only (Phone -> PC)

- Select `MangeoMic_Virtual_Mic` as the input device in the target application
  (Discord, OBS, etc.).
- Use the slider and the mute button on the phone to control input gain.
- The computer shows the live round-trip latency.

### Speaker only (PC -> Phone)

- Pair the phone with Bluetooth headphones (or earbuds) first.
- On the computer, press **SPEAKER: OFF** to start streaming.
- Play any audio on the computer. It now plays on the phone's audio output
  (Bluetooth headphones if connected, otherwise the phone's speaker).
- The phone will show a warning banner if no Bluetooth audio device is
  connected; audio still plays through the speaker.

### Both directions at once

- Both toggles can be active simultaneously.
- Useful for calls: phone as microphone, PC audio (including the caller's
  voice) playing on Bluetooth headphones.

### Stopping

- **DISCONNECT** on the computer stops both directions and unpairs.
- Pressing the pause button on the phone stops the microphone stream.
- Pressing the speaker button on the phone stops the speaker stream.

## Building from source

### Rust

    cd mangeomic
    cargo build --release
    ./target/release/mangeomic

Language is auto-detected from the system locale (`LANG`). Override with:

    LANG=en_US.UTF-8 ./target/release/mangeomic
    LANG=tr_TR.UTF-8 ./target/release/mangeomic

### Android

    cd mangeomic-android
    ./gradlew assembleDebug

The `.aab` for Google Play is produced by Android Studio
(Build > Generate Signed Bundle) or:

    ./gradlew bundleRelease

## Configuration

No configuration files. Settings that persist between sessions:

- Microphone gain (slider value, 0–200%)
- Mute state

These are stored in memory only; they reset when the app is restarted.

Latency, packet count, and connection status are shown live in the desktop UI.

## Known limitations

- **Bluetooth audio latency**: 100–200 ms is inherent to Bluetooth codecs
  (SBC, AAC, aptX, LDAC). Combined with Wi-Fi and buffering, total latency
  from PC to headphones is typically 200–350 ms. Fine for music, noticeable
  for video dubbing.
- **Phone media volume** is not remotely controlled by the PC. Adjust it on
  the phone.
- **Default sink interference**: if you set `mangeomic_sink` (the virtual
  mic's backing sink) as your PC's default output, the speaker stream will
  capture the microphone output, creating a feedback loop. Use a regular
  output device as the default.
- **Wi-Fi only**: the protocol assumes both devices are on the same LAN.
  Bluetooth is used only for the final hop from phone to headphones.

## TODO

- **Windows support** for the desktop client:
  - Replace the PulseAudio-specific code with `cpal` for cross-platform
    audio I/O.
  - Use VB-CABLE (or similar) as the virtual microphone on Windows.
  - Packaging as `.exe` / `.msi`.
- **Camera streaming** (Phone -> PC):
  - Phone-side camera capture with CameraX or Camera2.
  - H.264 hardware encoding via MediaCodec, or MJPEG as a prototype.
  - Separate UDP port for video; RTP-like framing.
  - PC-side decoding and display in egui.

## Credits

- Protocol and design: mang0incc
- Built with Rust (eframe, egui, egui_plot, rust-i18n) and Kotlin
  (Jetpack Compose, Material 3).
- Mic icon created by [Magnific - Flaticon](https://www.flaticon.com/free-icons/mic)

## License

Not yet chosen. Contact the author before redistribution.
