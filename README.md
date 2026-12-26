# Dockit

A Windows app for looking after an Android phone from your PC, over a cable or Wi-Fi. It needs no root and no app on the phone.

![Dockit showing a phone, its storage and its details](mockup/phone.png)

## What it does

- **Summary**: storage, battery and device details, with the phone's screen live.
- **Backups**: pick photos, files, chat media, contacts, SMS, call history and single apps. Everything is encrypted with your passphrase on this PC.
- **Restore**: checks the whole backup first, then puts back what is missing. Files already on the phone are not changed.
- **Files**: browse shared storage and copy files both ways.
- **Debloat**: remove preinstalled apps from a reviewed list, and put them back without a download.
- **Wireless**: pair with a QR code or a pairing code. Needs Android 11 or newer.

| Backups | Files |
|---|---|
| ![Choosing what to back up](mockup/backups.png) | ![Browsing the camera folder](mockup/files.png) |

## Limits

- Android locks what apps keep inside, like logins, settings and WhatsApp chats. Dockit cannot back those up.
- Picture messages, RCS chats and contact photos are not included.
- Contacts, messages and calls come back as files that you open on the phone. Messages and calls use the format of the app SMS Backup & Restore.
- Restoring has only been tested on a simulated phone so far. Keep another copy of anything you cannot lose.
- A lost passphrase cannot be recovered.
- The Tools page is a sample and does nothing yet.

## Use it

1. On the phone, open Settings, About phone, and tap Build number seven times.
2. In Developer options, turn on USB debugging.
3. Connect the phone, start Dockit and accept the question on the phone.

## Build it

You need Windows 10 or 11, [Rust](https://rustup.rs) with the MSVC tools, [Node.js](https://nodejs.org) and Android's [platform-tools](https://developer.android.com/tools/releases/platform-tools). Dockit looks for `adb.exe` beside itself, on `PATH` and in the Android SDK folder.

```powershell
npm --prefix web ci
npm --prefix web run build
cargo run --release
```

Run the tests with `cargo test`, after the window is built. `installer/build.ps1` makes a setup file and also needs [NSIS](https://nsis.sourceforge.io).

## Open a backup without Dockit

Backups are ordinary [age](https://github.com/FiloSottile/age) files:

```sh
age -d photos.tar.age | tar -x
age -d contacts.vcf.age > contacts.vcf
```

## License

[MIT](LICENSE). Setup files made with `installer/build.ps1` include Google's adb, which has its own terms.
