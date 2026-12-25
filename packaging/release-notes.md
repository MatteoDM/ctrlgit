
## Installing and checking the download

**Windows warns before the first start.** The installer is not signed with a paid certificate yet, so
Microsoft Defender SmartScreen may stop it with *Windows protected your PC* (*Microsoft Defender SmartScreen
prevented an unrecognized app from starting*) and only a **Don't run** button. Click **More info**: the window
names the file (`ctrlgit-v{version}-windows-x86_64-setup.exe`) and *Publisher: Unknown publisher*, and adds
**Run anyway**. The portable `ctrlgit.exe` may show the same window the first time it starts. A window that
names *Smart App Control* (Windows 11) offers no way past it: see the user guide.

**The macOS packages are a preview.** The tests run on macOS and each `.dmg` is checked to open, but nobody has
tried CtrlGit's window on a Mac yet. The app is not notarized by Apple, so macOS stops it at the first start.

**Check the file you downloaded** against `SHA256SUMS.txt`, in this release's *Assets*: one line per file, its
SHA-256 hash, two spaces and the file's name. In the folder where you saved the file and `SHA256SUMS.txt`:

- **Windows**, in PowerShell: `(Get-FileHash .\ctrlgit-v{version}-windows-x86_64-setup.exe).Hash`, or in a Command
  Prompt: `certutil -hashfile ctrlgit-v{version}-windows-x86_64-setup.exe SHA256` (for the portable zip, its
  name). The hash it prints must be the one on that file's line of `SHA256SUMS.txt` (capital or small letters
  alike).
- **Linux**: `sha256sum -c --ignore-missing SHA256SUMS.txt`
- **macOS**: `shasum -a 256 -c --ignore-missing SHA256SUMS.txt`

On Linux and macOS a good file is listed with `OK`; `--ignore-missing` skips the files of the list you did not
download. A hash that differs, or `FAILED`, means the file is not the one published here: delete it and
download it again. *no file was verified* means the file is not in that folder under its published name (a
second download may be saved as `…setup (1).exe`): rename it or move it there.

More in the user guide: [Installing and First Launch](https://github.com/MatteoDM/ctrlgit/blob/v{version}/docs/USER_GUIDE.md#installing-and-first-launch).
