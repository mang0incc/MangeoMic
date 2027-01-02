// Platforma göre ses arka ucunu seçer.
// Her iki modül de şu arayüzü sağlar:
//
//   ensure_virtual_mic() -> bool
//   check_virtual_mic()  -> bool
//   PhonePlayer          (telefondan gelen sesi PC'de çalar)
//   SpeakerCapture       (PC'nin sesini yakalar, callback'e verir)

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::{check_virtual_mic, ensure_virtual_mic, PhonePlayer, SpeakerCapture};

#[cfg(target_os = "windows")]
pub use windows::{check_virtual_mic, ensure_virtual_mic, PhonePlayer, SpeakerCapture};