# Known files of apps

`macos.tsv`, `windows.tsv` and `linux.tsv` say which app writes where. Alpona reads them after an uninstall
and when it looks for files of apps that are gone. They are compiled into the program; Alpona never downloads
anything.

Do not edit them by hand. `tools/known.py --fetch <empty folder>` builds them again from these lists:

| Source | Licence | Used for |
|---|---|---|
| [Homebrew Cask](https://github.com/Homebrew/homebrew-cask), `zap` and `uninstall` steps | BSD-2-Clause, © Homebrew Cask contributors | macOS |
| [Winapp2.ini](https://github.com/MoscaDotTo/Winapp2) | CC-BY-SA-4.0, © Winapp2 contributors | Windows |
| [BleachBit](https://github.com/bleachbit/bleachbit) and [CleanerML](https://github.com/bleachbit/cleanerml) | GPL-3.0-or-later, © Andrew Ziem and contributors | all |
| [Mackup](https://github.com/lra/mackup) | GPL-3.0, © Laurent Raufaste and contributors | macOS, Linux |
| [xdg-ninja](https://github.com/b3nj5m1n/xdg-ninja) | MIT, © b3nj5m1n and contributors | Linux |

Changes made to them: paths are reduced to the app's own folder, joined per app, and left out when they are
shared, personal, part of the system, or hold keys, passwords or wallets. CC-BY-SA-4.0 allows use of adapted
material under GPL-3.0, which is the licence of these tables.

Format, one app per line, separated by tabs: `name`, `key|key|…` (app names and ids, lower-case letters and digits
only), then the paths. `~` is the home folder, `{programdata}` is `C:\ProgramData`, `*` stands for any part of a name.

Found a wrong or missing path? Please open an issue; fixes belong in the generator or in the source list.
