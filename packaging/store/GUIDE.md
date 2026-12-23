# Alpona in the Microsoft Store

The first submission is made by hand in [Partner Center](https://partner.microsoft.com/dashboard). After that, every
published release goes there by itself. Limits below come from Microsoft's documentation, read on 2026-12-23.

## 1. Reserve the name

1. Partner Center, **Apps and games**, **New product**, **MSIX or PWA app**. Reserve **Alpona**.
2. Open **Product identity** and compare it with [`AppxManifest.xml`](AppxManifest.xml). `Identity Name` there is a
   guess (`Dizitart.Alpona`); `Publisher` is the one Kruftle uses. If either differs, change the manifest and make a
   new release: the upload is refused unless both match exactly.
3. Note the **Store ID** (12 characters, starts with 9) for step 7.

## 2. The packages

Take both `.msix` files from the [newest release](https://github.com/dizitart/alpona/releases/latest):
`alpona-<version>-windows-x64.msix` and `…-arm64.msix`. They are not signed. That is right: the Store signs them.
It would not sign the `-setup.exe`, which needs a bought certificate. The fourth part of the version must stay 0.

The x64 package was tried on Windows Server 2025 on 2026-12-23, registered the way below: it opens, says that the Store
updates it, writes to the real AppData and leaves nothing behind when removed. Not tried yet, so check before you submit:

- a removed test file can be put back from History into its real place
- a cleanup that needs an administrator asks for one and works
- a startup item can be switched off and on

To try it on a PC of yours, switch on **Developer Mode** in the Windows settings, unpack the `.msix` like a `.zip` into a
folder, delete `AppxBlockMap.xml` and `[Content_Types].xml` there, and run `Add-AppxPackage -Register AppxManifest.xml`.

## 3. Submission: pricing, properties, age

| Page | Entry |
|---|---|
| Pricing and availability | All markets, public, **Free**. Automatic submissions work only for free apps |
| Category | Utilities & tools |
| Privacy policy | `https://alpona.dizitart.com/privacy/` |
| Website | `https://alpona.dizitart.com` |
| Support | `https://github.com/dizitart/alpona/issues` |
| Age ratings | Answer the questionnaire: no violence, no chat, no sharing of user content, no purchases, no location. The only network use is the look for a new version, which the Store version does not do |

## 4. Packages and restricted capabilities

Upload both `.msix` files under **Packages**, for Windows Desktop only. Under **Submission options** Partner Center asks
why the app needs its two restricted capabilities:

`runFullTrust`

```
Alpona is a native Win32 desktop program. It reads the sizes of files across the disk, including folders outside the user's library folders, to draw a disk map.
```

`unvirtualizedResources`

```
Alpona removes files the user chose and can put them back from the Recycle Bin into AppData. It also lets the user switch startup entries on and off in the registry. If Windows redirected these writes to a private copy, files would not return to their real place and the switches would have no effect. Nothing is changed before the user has seen and confirmed it.
```

Notes for certification:

```
Dry run is on at the first start, and nothing can be removed while it is on. To test a removal: create a file on the disk, find it on the Disk map, tick it, switch off Dry run at the bottom left, press Review and confirm. The file goes to the Recycle Bin and can be put back from the History page. No account is needed. Some removals and maintenance tasks show the Windows administrator prompt.
```

## 5. Listing in English

**Description** (up to 10,000 characters, plain text)

```
See what fills your disk. Sweep out what you choose.

Alpona draws your whole disk as one picture. Each ring is one level deeper into your folders, and a wide slice is a big folder. Click to go in, tick what you no longer need, and read every path before anything is removed.

NOTHING GOES BEFORE YOU HAVE SEEN IT

Dry run is on from the start, and nothing can be removed while it is on. A review lists every item, why it is there and how much space it frees. Removed items go to the Recycle Bin unless you choose otherwise, and History can put them back.

WHAT IT DOES

Disk map: a whole disk or one folder as rings, with search and a list beside it.
Smart Scan: caches, logs, old installers and build files, each marked Safe, Review or Careful.
Large and old files: your biggest files, by when you last used them.
Duplicates: files with exactly the same content. One copy always stays.
Apps: uninstalls an app the way Windows does it, then lists what it left behind. It also looks for leftovers of apps that are already gone.
Startup items: programs that start by themselves, each with a switch.
Maintenance: Windows' own repair tools, with a plain note on when each one helps.

CAREFUL BY DESIGN

System folders, your main folders themselves, keys and password stores are refused, whatever is ticked. Just before removal every item is compared with what you saw, and anything that changed is skipped. Files that exist only in a cloud drive are not downloaded.

SMALL AND QUIET

One native program, without a web page inside. No account, no statistics, no advertising, nothing left running after you quit.

Alpona is free software under the GNU General Public License. Manual: alpona.dizitart.com/manual
```

**Short description** (270 characters are shown)

```
Alpona draws your disk as one picture, finds caches, duplicates and what removed apps left behind, and shows every path before anything goes. Dry run is on from the start. Free software, no account.
```

**Product features** (up to 20, each up to 200 characters)

```
Disk map with search
Smart Scan for caches, logs and temporary files, each marked by risk
Dry run that shows every path, reason and size
Large and old files
Duplicate finder that always keeps one copy
Uninstaller that finds leftovers
Leftovers of apps that are already gone
Switches for startup items
History that puts items back from the Recycle Bin
Works on Intel, AMD and Arm processors
```

**Keywords** (up to 7)

```
disk cleaner
disk space
disk map
duplicate files
uninstaller
temporary files
storage
```

**Copyright and trademark info**

```
© 2026 Dizitart. Alpona is free software under the GNU General Public License, version 3 or later.
```

**Additional licence terms** (in place of the Store's standard ones)

```
Alpona is free software: you can redistribute it and/or modify it under the terms of the GNU General Public License as published by the Free Software Foundation, either version 3 of the License, or (at your option) any later version. It comes WITHOUT ANY WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.

Licence: https://www.gnu.org/licenses/gpl-3.0.html
Source code: https://github.com/dizitart/alpona

These terms apply in place of the Microsoft Standard Application License Terms.
```

**Developed by**: `Dizitart`. Leave **What's new** empty the first time.

**System requirements**: Windows 10 version 2004 or later, 64-bit; 4 GB memory; 100 MB disk space.

## 6. Pictures

All are in [`images`](images), PNG, made by `python3 packaging/store/art.py`.

| Partner Center field | File |
|---|---|
| Desktop screenshots (1 needed, 4 or more advised, up to 10; at least 1366 × 768) | `screenshot-*.png`, captions below |
| 1:1 app tile icon, 300 × 300 (advised) | `icon-300.png`; also `icon-150.png`, `icon-71.png` |
| 16:9 super hero art (advised; no text allowed) | `hero-3840x2160.png` or `hero-1920x1080.png` |
| 1:1 box art | `box-2160x2160.png` or `box-1080x1080.png` |
| 2:3 poster art | `poster-1440x2160.png` or `poster-720x1080.png` |

| Screenshot | Caption |
|---|---|
| `screenshot-1-map.png` | Your whole disk in one picture. Each ring is one folder deeper. |
| `screenshot-2-smart-scan.png` | Smart Scan marks every find as Safe, Review or Careful. |
| `screenshot-3-review.png` | The review lists every path, reason and size. Dry run changes nothing. |
| `screenshot-4-large.png` | Your biggest files, by when you last used them. |
| `screenshot-5-duplicates.png` | Files with exactly the same content. One copy always stays. |
| `screenshot-6-apps.png` | Uninstall an app, then clear what it left behind. |
| `screenshot-7-maintenance.png` | Windows' own repair tools, and when each one helps. |

They show the real app on Windows with made-up files.

Tiles for the Start menu and taskbar are in [`tiles`](tiles) and go into the package by themselves.

## 7. After the first approval: submissions by GitHub

[`microsoft-store.yml`](../../.github/workflows/microsoft-store.yml) runs when a release is published. It joins both
packages into one bundle, replaces the packages of the last submission and keeps all texts and pictures. Microsoft
then reviews it as usual. Set it up once:

1. In the [Microsoft Entra admin centre](https://entra.microsoft.com), register an app, for example "Store releases",
   and give it a client secret. Secrets run out; note the date.
2. In Partner Center, **Account settings**: link that tenant under **Tenants**, then add the app under
   **User management**, **Microsoft Entra applications**, with the role **Manager**.
3. In GitHub, add these. As organization secrets they serve Kruftle, too:

| Kind | Name | Value |
|---|---|---|
| Secret | `AZURE_AD_TENANT_ID` | Tenant ID, from Entra's overview |
| Secret | `AZURE_AD_APPLICATION_CLIENT_ID` | Application (client) ID |
| Secret | `AZURE_AD_APPLICATION_SECRET` | The client secret's value |
| Secret | `SELLER_ID` | Partner Center, Account settings, Identifiers |
| Variable, in this repository | `STORE_PRODUCT_ID` | The Store ID from step 1 |

Until all five exist, the workflow makes the bundle and stops with a note. To send a release again, run it by hand with
the release's tag. While a submission made by GitHub is in progress, do not edit it in Partner Center: Microsoft then
no longer accepts changes from GitHub for it.

When Alpona is live, add the Store link to `site/pages/download.html` and the README.
