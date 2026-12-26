<p align="center">
  <img src="mockup/banner.png" alt="Dockit: back up, browse and clean up your Android phone from Windows" width="100%">
</p>

<p align="center">
  <a href="https://github.com/rady96/dockit/releases/latest"><img src="https://img.shields.io/github/v/release/rady96/dockit?label=release&color=c73d2a" alt="Latest release"></a>
  <img src="https://img.shields.io/badge/Windows-10%20and%2011-1b1f2a" alt="Windows 10 and 11">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-33a577" alt="MIT license"></a>
</p>

<p align="center">
  <b><a href="https://github.com/rady96/dockit/releases/latest">Download for Windows</a></b>
  &nbsp;·&nbsp; <a href="#first-steps">First steps</a>
  &nbsp;·&nbsp; <a href="#what-android-keeps-locked">Limits</a>
  &nbsp;·&nbsp; <a href="#build-it-yourself">Build it</a>
</p>

Dockit manages an Android phone from your PC, over a cable or Wi-Fi. It uses adb, Google's own tool for talking to Android, and talks only to your phone. There is no account and no cloud.

## Choose exactly what to back up

<img src="mockup/backups.png" alt="Backup page with photos, files, contacts, messages, call history and apps to choose from" width="100%">

Photos, files, chat media, contacts, SMS, call history, single apps, or any folder you picked. Your passphrase encrypts all of it on this PC, unless you tick **Do not encrypt this backup**. Then it is saved as ordinary files that anyone with access to the folder can read.

The **Restore** tab lists the backups in any folder and lets you pick which parts go back. An encrypted backup is checked in full before the phone is touched. A file that is already on the phone is never replaced.

## And the rest of the phone

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="mockup/files.png" alt="Files page showing the Download folder">
      <h3>Files</h3>
      Browse shared storage and copy both ways. Nothing is overwritten on either side.
    </td>
    <td width="50%" valign="top">
      <img src="mockup/debloat.png" alt="Debloat page listing preinstalled apps that are safe to remove">
      <h3>Debloat</h3>
      Remove preinstalled apps from a reviewed list. Put them back later without a download.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="mockup/phone.png" alt="Summary page with the live phone screen, storage chart and device details">
      <h3>Summary</h3>
      The phone's screen live, with its storage, battery and hardware details beside it.
    </td>
    <td width="50%" valign="top">
      <img src="mockup/wireless.png" alt="Wi-Fi page with a pairing QR code">
      <h3>Wireless</h3>
      Scan a QR code or type a pairing code, then put the cable away. Needs Android 11 or newer.
    </td>
  </tr>
</table>

## First steps

1. Download the setup file from the [latest release](https://github.com/rady96/dockit/releases/latest) and run it. It is not signed yet, so Windows may show a warning. The release page has a checksum to compare.
2. On the phone, open **Settings**, **About phone**, and tap **Build number** seven times.
3. In **Developer options**, turn on **USB debugging**.
4. Connect the phone, open Dockit, and accept the question on the phone.

## What Android keeps locked

| | In a backup | How it comes back |
|---|---|---|
| Photos, files, chat media | Yes | Automatically |
| Apps and their files in shared storage | Yes | Reinstalled if missing |
| Contacts | Yes, without photos | A file you open on the phone |
| SMS and call history | Yes | A file for the app SMS Backup & Restore |
| Picture messages and RCS chats | No | |
| Logins, app settings, WhatsApp chats | No, Android blocks this without root | |

> [!IMPORTANT]
> Dockit is young. Restoring files has worked on one real phone, but reinstalling apps has only been tested on a simulated one, so keep another copy of anything you cannot lose. A lost passphrase cannot be recovered.

The Tools page is a sample and does nothing yet.

## Open a backup without Dockit

Encrypted backups are ordinary [age](https://github.com/FiloSottile/age) files, so you never depend on this app to read them:

```sh
age -d photos.tar.age | tar -x
age -d contacts.vcf.age > contacts.vcf
```

## Build it yourself

Dockit is written in Rust with Tauri 2, and its window in Vue 3 with Reka UI. You need [Rust](https://rustup.rs) with the MSVC tools, [Node.js](https://nodejs.org) and Android's [platform-tools](https://developer.android.com/tools/releases/platform-tools).

```powershell
npm --prefix web ci
npm --prefix web run build
cargo run --release
```

Dockit looks for `adb.exe` beside itself, on `PATH` and in the Android SDK folder. Run the tests with `cargo test`, after the window is built. To make a setup file, install [NSIS](https://nsis.sourceforge.io) and run `installer/build.ps1`.

## License

Dockit is [MIT](LICENSE) licensed. Its setup file includes adb from the Android Open Source Project, under the Apache License 2.0, with its notices.
