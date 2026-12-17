# Print Studio for Android

Build from the repository root with `./mobile/build.sh`. The signed APK is written to
`mobile/build/Print-Studio.apk`. It includes arm64-v8a and x86_64 and requires
Android 8.0 or later with OpenGL ES 3.

The script uses Linux x86-64, JDK 17, Android SDK platform 36, build tools 36.0.0,
NDK 27.2.12479018 and Rust stable. Set ANDROID_HOME and JAVA_HOME if they differ
from the defaults in env.sh. Install the two Rust targets with
`rustup target add aarch64-linux-android x86_64-linux-android`. The script uses
the local Android debug keystore by default. For distribution supply KEYSTORE
and KS_PASS for a personal signing key. Keep using the same key to install updates.

## Using the app

- Open a document or select several pictures. Android's Open with and Share menus
  can also send files to Print Studio. Imported files are copied to private cache
  so the background renderer can seek in them. Watermark pictures are retained
  in private app storage for presets.
- Use Pages to select a thumbnail, then the page menu to duplicate, split, insert
  or delete. Use Settings to change paper and layout, document options, overlays,
  rendering or presets. The question mark opens the template manual.
- Print opens the Android system print dialog. Choose the matching paper size,
  check duplex and margins there, then select a printer or Save as PDF.
  Copies are already imposed in the output. Leave the system copy count at one.
  Manual duplex creates separate front and back jobs. Wait for the fronts to
  finish and reinsert them before continuing.
- For on-screen text entry, tap a text field, then ABC in the top bar. Enter the text and tap OK to insert it at the cursor.
- Export defaults to PDF each time the app starts. Select a destination file for
  one multipage PDF, or choose PNG or JPEG and a folder for one image per side.
  Export uses the current selection and sheet layout, without extra printer copies.
  The PDF contains rasterized pages at the selected export DPI. Text is not searchable.
- Android requests the pages it needs after the print dialog opens. The preview
  uses up to 120 DPI. Final output uses the configured print DPI (300 by default).
  If a sheet would exceed 20 megapixels, lower the DPI or select smaller paper.

## Platform differences

The Android crate imports the parent project's Rust modules directly. Android's
PdfRenderer, system fonts and image decoders can change rendering, pagination,
profiles and supported camera formats. Password support requires Android 15.
Print services control device discovery, status, trays, paper availability and
hardware margins. If the selected printable area differs, sheets are scaled to
fit. The Windows installer, Explorer extensions, driver spool formats, desktop
window controls and Windows updater are excluded. Large sheets, supersampling
and long jobs can exhaust phone memory or cache space. This is a test build.

## Android updates

Install build 50203 manually over older builds to enable updates. Open Settings
(the gear) and About to check now or change startup checks and automatic installation.
Startup checks are enabled by default. Automatic downloading and installation are
opt-in. Android may ask you to allow Print Studio to install apps and confirm the
update. Installing closes the app. Automatic installation is deferred to a prompt
when a document has been opened.

The updater checks the 100 most recent public GitHub releases, including Android
prereleases. It selects the highest Android version code, verifies the download
against the GitHub SHA-256 digest, and requires the installed package name and
signing certificate. It ignores the Windows executable. No GitHub credentials
or document contents are sent to the update service.

For each release, increment versionCode and versionName in AndroidManifest.xml,
build with the same signing key and test the APK. From a checkout with the desired
release commit, run `./mobile/publish.sh` to publish publicly. The tag must be
`android-<versionCode>` and the asset `Print-Studio-<versionCode>.apk`. Keep the
signing key private and backed up. The debug key is for test builds only.
