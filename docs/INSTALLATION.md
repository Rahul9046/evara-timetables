# Installing Evara Timetables

Evara Timetables is a desktop application for building school timetables. It runs entirely on
your own computer: there is no account to create, no server to connect to, and **no part of
normal operation uses the internet**. Your timetable files live wherever you choose to save
them, like a spreadsheet.

This page covers installing it, what the security warnings mean, where your data lives, and
what happens when you upgrade or uninstall. Once it is installed,
[USER-GUIDE.md](USER-GUIDE.md) takes you from an empty screen to a finished timetable.

> **One word, two spellings.** The application calls the file it keeps a school in a **campus**
> — *New campus*, *Open campus…*, *Export campus file…*. On disk it ends in `.evaraproj`. This
> page says *project file* in a few places for the same thing; they are one and the same, and
> the application's own word is *campus*.

> ## Read this first: these are test builds
>
> The current installers are **not code-signed and not notarised.** They work, but because
> nobody has paid a certificate authority or Apple to vouch for them, **Windows and macOS will
> both warn you before letting them run.** Those warnings are covered below, with the exact
> steps.
>
> Practically, that means these builds are suitable for **evaluation and pilot use by someone
> comfortable clicking past an operating-system warning.** They are not yet suitable for
> handing to a whole staff. Signed and notarised releases are a separate decision that has not
> been taken — see [OPEN-DECISIONS.md](OPEN-DECISIONS.md), D11.
>
> Everything else about the application is the real thing: the same code, the same file
> formats, the same data guarantees.

---

## 1. Which download do I want?

| Your computer | Download | Notes |
| --- | --- | --- |
| **Windows 10 or 11, 64-bit** — one person's machine, or you are not an administrator | `Evara-Timetables_<version>_windows-x64.exe` | **The recommended choice.** Installs for your account only. **No administrator password needed.** |
| **Windows 10 or 11, 64-bit** — a shared machine, or a school deploying centrally | `Evara-Timetables_<version>_windows-x64.msi` | Installs for **all users** into `C:\Program Files`. **Requires an administrator.** Deployable by Group Policy or Intune. |
| **macOS 11 (Big Sur) or later** — Apple Silicon *or* Intel | `Evara-Timetables_<version>_macos-universal.dmg` | One file for both chip families. |
| Windows on ARM, Linux, a tablet, a phone | — | Not supported. See [§10](#10-what-is-not-supported-yet). |

If you are a single timetabler installing this on your own laptop, you want the **`.exe`** on
Windows or the **`.dmg`** on macOS, and you can skip to §3.

### Why there are two Windows installers

They are not two versions of the same thing — they install to different places for different
people.

|  | `.exe` (NSIS) | `.msi` (WiX) |
| --- | --- | --- |
| Installs for | just you | everyone on the machine |
| Administrator needed | **no** | **yes** |
| Installs into | `%LOCALAPPDATA%\Evara Timetables` | `C:\Program Files\Evara Timetables` |
| Start Menu entry | yes — you can choose the folder | yes |
| Desktop shortcut | **only if you tick the box** on the installer's last page | yes, automatically |
| Deployable by Group Policy / Intune | awkwardly | **yes — this is its purpose** |

---

## 2. Before you start, on Windows: WebView2

Evara draws its interface using **Microsoft Edge WebView2**, a standard Windows component.
Almost certainly you already have it:

- **Windows 11** — it is part of the operating system. Nothing to do.
- **Windows 10** — Microsoft has delivered it to the vast majority of machines. Nothing to do.

If it happens to be missing, Evara's installer fetches Microsoft's own small (~2 MB) installer
for it automatically. **This is the one moment an Evara installer uses the internet**, and only
when the component is absent. Once installed, the application itself never does.

### If the computer has no internet access

Then there is one combination that will not work: a machine that has **neither** WebView2
**nor** an internet connection. The installer stops with a WebView2 download error rather than
installing something broken.

The fix, which an IT administrator does once:

1. On any connected machine, download the **Microsoft Edge WebView2 Evergreen Standalone
   Installer** from <https://developer.microsoft.com/microsoft-edge/webview2/>.
2. Copy it to the offline machine and run it.
3. Then run the Evara installer, which will find WebView2 present and not try to download
   anything.

Evara deliberately does **not** bundle a copy of the WebView2 runtime. Doing so would add
roughly 127–250 MB to every download, redistribute Microsoft's software under Microsoft's
terms, and — for the fixed-version option — break on the network drives and roaming profiles
that are ordinary in schools.

**macOS needs no equivalent step.** Its webview is part of the operating system.

---

## 3. Verifying your download (optional but recommended)

Every release publishes a `SHA256SUMS.txt` listing a fingerprint for each file. Checking it
confirms the download is intact and is the file the build produced.

**Windows** (PowerShell), from the folder containing the download:

```powershell
Get-FileHash .\Evara-Timetables_0.1.0_windows-x64.exe -Algorithm SHA256
```

**macOS** (Terminal):

```bash
shasum -a 256 Evara-Timetables_0.1.0_macos-universal.dmg
```

Compare the result with the matching line in `SHA256SUMS.txt`. They should be identical,
ignoring upper/lower case.

A matching checksum proves the file **arrived intact**. It does not prove who built it — that
is what code signing does, and these builds are not signed.

---

## 4. Installing on Windows

### The recommended `.exe`

1. Double-click `Evara-Timetables_<version>_windows-x64.exe`.
2. **Windows will show a blue SmartScreen warning**, something like *"Windows protected your
   PC"* or *"Microsoft Defender SmartScreen prevented an unrecognised app from starting"*.
   This is expected — see [§6](#6-about-those-security-warnings).
   Click **More info**, then **Run anyway**.
3. Follow the installer. No administrator password is requested. You can choose the Start Menu
   folder, and the last page offers a **desktop shortcut** — tick it if you want one, because
   this installer does not create one otherwise.
4. Evara appears in the Start Menu.

### The `.msi`, for a managed or shared machine

1. Double-click `Evara-Timetables_<version>_windows-x64.msi`, or deploy it with your usual
   tooling.
2. SmartScreen may warn, as above.
3. **Windows will ask for administrator permission.** This is correct: this installer writes to
   `C:\Program Files` and installs for every user on the machine.
4. Follow the installer. This one creates the Start Menu entry **and** a desktop shortcut for
   every user, without asking.

For silent deployment:

```
msiexec /i Evara-Timetables_0.1.0_windows-x64.msi /qn
```

---

## 5. Installing on macOS

Works on both **Apple Silicon** (M-series) and **Intel** Macs — one download contains both.

1. Double-click `Evara-Timetables_<version>_macos-universal.dmg`. A window opens.
2. Drag **Evara Timetables** into your **Applications** folder.
3. Eject the disk image.
4. Open **Applications** and double-click **Evara Timetables**.
5. **macOS will refuse the first launch**, saying the app is from an unidentified developer or
   cannot be verified. This is expected. To allow it:
   - Open **System Settings ▸ Privacy & Security**.
   - Scroll to the **Security** section. There will be a message about *Evara Timetables*
     having been blocked, with an **Open Anyway** button.
   - Click **Open Anyway**, then authenticate.
   - **This button appears only for about an hour after you tried to open the app.** If it is
     not there, double-click the application again and go straight back to Privacy & Security.
6. Evara opens. You will not be asked again.

> On older macOS versions you may have been able to right-click an app and choose *Open*. Apple
> removed that shortcut; the System Settings route above is the current one.

---

## 6. About those security warnings

Both warnings exist for a good reason, and it is worth understanding what they do and do not
tell you.

### Windows: SmartScreen

SmartScreen checks a downloaded program against a reputation database. Microsoft's own
description: *if a file, app or certificate has an established reputation, users see no
warnings; if there is no reputation, the item is marked as higher risk and a warning is
shown.*

Evara's installers are unsigned and new, so they have no reputation, so you get a warning. It
says *"we have not seen this before"*, not *"we have found something wrong with it"*.

Worth knowing: **signing alone would not remove the warning immediately.** Reputation attaches
to the signing certificate and builds up as downloads accumulate.

### macOS: Gatekeeper

macOS requires applications from outside the App Store to be signed with an Apple-issued
Developer ID and **notarised** — scanned by Apple and issued a ticket. Evara's test builds are
neither, so Gatekeeper blocks the first launch.

Apple is blunt about the override, and they are right to be: *"Overriding security settings to
open an app is the most common way that a Mac gets infected with malware."*

So treat the step in §5 as what it is — a deliberate exception you are making for software you
have a reason to trust. Check the SHA-256 (§3), get the file from the project's own releases
page, and do not make a habit of it for software you did not go looking for.

### What we do **not** suggest

**Never turn off SmartScreen, Gatekeeper, or your antivirus to install Evara.** There is no
need: both warnings have a per-application override, which is all §4 and §5 use. Any
instruction to disable a protection system wholesale is bad advice regardless of who it comes
from.

---

## 7. First launch, and where your data lives

On first launch Evara shows a start screen offering to create a project or open an existing
one. There is no sign-in, no setup wizard and no network activity.

Two completely separate kinds of data, and the distinction matters when you come to uninstall:

### Your project files — yours, and wherever you put them

| | |
| --- | --- |
| A campus/project file | `.evaraproj`, saved where **you** choose — Documents, a network share, a USB stick |
| Sidecar files | `.evaraproj-wal` and `.evaraproj-shm` may sit beside it. They are part of the database; **copy or move them with it**, and do not delete them separately |
| A portable export | `.evara`, also where you choose. This is the format for moving a project to another computer |
| Spreadsheets and printouts you export | wherever you save them |

**No installer, upgrade or uninstaller ever touches these.** They are your documents.

> **One caution about synced folders.** A project file is a live database. Keeping one in a
> folder that OneDrive, Dropbox, Google Drive or iCloud syncs *while Evara has it open* can
> cause the sync client and Evara to fight over the file. Keep working copies on local disk and
> use **Export** to a `.evara` archive for backup and transfer.

### Evara's own settings — small, and separate

A tiny database holding this installation's identity and your recent-projects list. **No school
data.**

| | |
| --- | --- |
| Windows | `%APPDATA%\Evara\Evara Timetables\data\settings.sqlite` |
| macOS | `~/Library/Application Support/app.Evara.Evara-Timetables/settings.sqlite` |

It is created on first launch, not by the installer.

---

## 8. Upgrading, reinstalling and uninstalling

### Upgrading or reinstalling

Run the new installer over the old one. On Windows use **the same installer type** you
installed with — `.exe` over `.exe`, `.msi` over `.msi` — otherwise you will end up with two
copies, because the two install to different places. On macOS, replace the app in Applications.

- **Your project files are untouched.** They are not in the installation folder.
- **Your settings and recent-projects list survive.**
- A project created by an older version is upgraded **when you open it**, as it always has
  been. Nothing is converted at install time.

### Uninstalling

| | |
| --- | --- |
| Windows | **Settings ▸ Apps ▸ Installed apps**, find *Evara Timetables*, **Uninstall** |
| macOS | Drag **Evara Timetables** from Applications to the Trash |

**Uninstalling should never delete your project files**, and the reason is structural rather
than a policy: the uninstaller removes only what it installed, and a project file is never in the
installation folder — it is wherever you saved it.

That is an argument from how the installers are built, and it has **not yet been confirmed by
somebody uninstalling on a real machine** — see §10. It is row U-3 of
[acceptance/MVP-ACCEPTANCE-CHECKLIST.md](acceptance/MVP-ACCEPTANCE-CHECKLIST.md), and one of the
first things that pass will check.
In the meantime, the advice that costs nothing: **keep a `.evara` export of anything you care
about**, the same way you would keep a copy of an important spreadsheet.

#### What the Windows "delete application data" checkbox actually does

The `.exe` uninstaller offers to delete application data. Read this before ticking it, because
the label is broader than the effect:

- It deletes the **WebView2 browser cache** (`%LOCALAPPDATA%\app.evara.timetables`). That is a
  rendering cache. Nothing of yours is in it.
- It does **not** delete Evara's settings database at
  `%APPDATA%\Evara\Evara Timetables\`, and it does **not** touch any project file.

So after uninstalling — with or without the checkbox — your recent-projects list and this
installation's identity remain, and a later reinstall picks them up again. That is deliberate:
the identity is what lets Evara attribute edits correctly when projects move between
computers, and regenerating it on every reinstall would lose that.

**To remove Evara's settings as well**, delete that folder by hand after uninstalling:

```powershell
# Windows
Remove-Item -Recurse "$env:APPDATA\Evara\Evara Timetables"
```

```bash
# macOS
rm -rf ~/Library/Application\ Support/app.Evara.Evara-Timetables
```

Neither command touches a `.evaraproj` or `.evara` file.

---

## 9. Offline operation

Once installed, **Evara makes no network requests in normal operation.** Not for licensing, not
for updates, not for telemetry — there is no telemetry, and the auto-updater is disabled and
not built. You can disconnect the machine permanently and everything continues to work:
creating projects, generating timetables, exporting, importing, printing.

Two deliberate exceptions, neither of which is the application running:

1. **Installation**, on a Windows machine that lacks WebView2 — §2.
2. **Printing**, which hands your document to the operating system's own print system. Where
   that goes afterwards (a network printer, a PDF file) is between the OS and you.

---

## 10. What is not supported yet

| | |
| --- | --- |
| Windows on ARM | No. A separate build that has not been made. |
| Linux | No. |
| 32-bit Windows | No. |
| macOS 10.15 Catalina and earlier | No. The minimum is macOS 11. |
| Automatic updates | **Deliberately not built.** Download a new installer when you want one. |
| Signed / notarised installers | **Not yet** — see the notice at the top. |
| A verified clean-machine install, printing, and spreadsheet compatibility | **Not yet verified.** The installers are built and their *contents* are checked automatically, but nobody has yet installed one on a clean machine, pressed Print, or opened an exported workbook in Excel. [acceptance/MVP-ACCEPTANCE-CHECKLIST.md](acceptance/MVP-ACCEPTANCE-CHECKLIST.md) is the list somebody will work through, and [§16 of the packaging record](M12-PACKAGING-DISTRIBUTION-PROPOSAL.md#16-acceptance-criteria) records what has been run so far. The repository does not claim a check it has not performed. |
| Student sectioning, non-lesson activities, daily operations | **Not built.** [§10 of the user guide](USER-GUIDE.md) is the full list of what this release does not do. |

---

## 11. Reporting an installation problem

Open an issue at <https://github.com/Rahul9046/evara-timetables/issues> and include:

1. **Operating system and version** — e.g. *Windows 11 23H2*, *macOS 15.1*, and on a Mac
   whether it is Apple Silicon or Intel.
2. **Which file you downloaded**, by its exact name.
3. **Its SHA-256**, from §3.
4. **What happened**, with the exact wording of any error. A screenshot of a dialogue is ideal.
5. **How far it got** — download, security warning, installer, first launch?

> **Please do not attach a real project file, spreadsheet or screenshot containing real student,
> teacher, parent or school names.** This project holds no real school data anywhere, and that
> includes bug reports. If a file is needed to reproduce something, we will help you build a
> synthetic one.

---

## Related documentation

- [README.md](../README.md) — what Evara is.
- [USER-GUIDE.md](USER-GUIDE.md) — using it, from a new campus to a printed timetable.
- [PROJECT-FORMAT.md](PROJECT-FORMAT.md) — the `.evara` portable format.
- [TIMETABLE-OUTPUT.md](TIMETABLE-OUTPUT.md) — CSV, Excel and printing.
- [M12-PACKAGING-DISTRIBUTION-PROPOSAL.md](M12-PACKAGING-DISTRIBUTION-PROPOSAL.md) — how the
  installers are built, and the signing decision that is still open.
- [THIRD-PARTY-NOTICES.md](../THIRD-PARTY-NOTICES.md) — every third-party component in the
  application. A copy is installed alongside it.
