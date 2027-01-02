# MangeoMic Privacy Policy

**Last updated:** January 2, 2027

MangeoMic is a local network audio bridge between an Android phone and a computer (Linux or Windows). It allows the phone to be used as a microphone and/or as a wireless audio receiver. This privacy policy explains what data the app processes and how.

## Summary

MangeoMic does **not** collect, store, transmit, or share any personal data with the developer or any third party. All audio processing happens locally on your devices and over your own local network.

## Data collection

MangeoMic collects **no data**. Specifically:

- No personal information (name, email, phone number, contacts) is collected.
- No analytics, crash reporting, tracking, or advertising SDKs are included.
- No usage statistics are sent anywhere.
- No location data is accessed.
- No files or media on your device are accessed outside of real-time audio streaming.

## Audio processing

- **Microphone (Phone → PC):** Audio captured from your phone's microphone is streamed in real time to the computer you explicitly pair with, over your local network (LAN) using UDP. Audio is not recorded, not stored, and not sent to any server.
- **Speaker (PC → Phone):** Audio playing on your computer is captured locally and streamed to your phone, where it is played through your phone's audio output (Bluetooth headphones or speaker). This audio is not recorded or stored.
- **No cloud:** MangeoMic does not use any cloud service, remote server, or third-party relay. All communication occurs directly between your phone and your computer on your local network.

## Network communication

MangeoMic uses UDP on your local network for:

- Device pairing (port 3169)
- Microphone audio and heartbeat signals (port 50006)
- Speaker audio (port 50008)

All communication is limited to the local network. No data leaves your local network. The paired computer's IP address is stored only in memory during a session and is not persisted. The optional "last octet" IP configuration is stored locally on your device (Android SharedPreferences / desktop config file) and never transmitted anywhere except as the target of your own pairing request.

## Permissions

### Android

- **RECORD_AUDIO**: Required to capture microphone audio when you start microphone streaming.
- **POST_NOTIFICATIONS**: Required on Android 13+ to show the ongoing notification while streaming is active in the background.
- **INTERNET / ACCESS_NETWORK_STATE / ACCESS_WIFI_STATE**: Required for local network communication.
- **FOREGROUND_SERVICE / FOREGROUND_SERVICE_MICROPHONE / FOREGROUND_SERVICE_MEDIA_PLAYBACK**: Required to keep audio streaming active while the app is in the background.
- **BLUETOOTH_CONNECT**: Required to detect whether Bluetooth audio output is connected, so the app can show a warning if not.

### Desktop

- **Audio device access** (PulseAudio/PipeWire on Linux, WASAPI/cpal on Windows): Required to play incoming audio and to capture system audio for the speaker stream.
- **Virtual microphone setup**: On Linux, `pactl` is used to create a virtual microphone via PulseAudio. On Windows, the user must install VB-CABLE separately; MangeoMic detects it but does not install anything.

## Data retention

No data is retained. Audio is processed in real time and discarded immediately after playback. Configuration values (microphone sensitivity, mute state, optional IP last octet) are stored locally on your device and can be cleared by uninstalling the app.

## Children's privacy

MangeoMic does not knowingly collect any data from anyone, including children under 13. Since no data is collected at all, the app is safe for all ages.

## Third-party services

MangeoMic does not include any third-party SDKs that collect data. No ads, no analytics, no crash reporting.

## Changes to this policy

Any changes to this policy will be reflected in this document and in the "Last updated" date above.

## Contact

For questions about this privacy policy, contact:

contactmangodev27@gmail.com
