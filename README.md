<img src="https://raw.githubusercontent.com/kuiperbelt-dev/cosmic-ext-typecase/main/res/dev.kuiperbelt.Typecase.svg" alt="" width="96" align="right">

# Typecase

A font manager for COSMIC. Browse the fonts you have, compare up to four side by side with your own text, and install any of about 2,000 more from Google Fonts.

[Manual](https://github.com/kuiperbelt-dev/cosmic-ext-typecase/blob/main/docs/MANUAL.md) · [kuiperbelt.dev/typecase](https://kuiperbelt.dev/typecase/) · [What's new](https://github.com/kuiperbelt-dev/cosmic-ext-typecase/blob/main/CHANGELOG.md)

![The list of fonts, each in its own letters](https://raw.githubusercontent.com/kuiperbelt-dev/cosmic-ext-typecase/main/docs/images/list.png)

Adding and deleting fonts takes no password, and **Undo** brings a deleted font back.

## Install

For Pop!_OS, Ubuntu 24.04 or newer, Debian 13, and Fedora 44 and 45, on 64-bit Intel and AMD processors.

On Pop!_OS, Ubuntu and Debian, add my package source once, and you get updates with the rest of your system:

```sh
wget https://apt.kuiperbelt.dev/kuiperbelt-archive.deb
sudo apt install ./kuiperbelt-archive.deb
sudo apt update
sudo apt install cosmic-ext-typecase
```

After that all my apps are in COSMIC Store too.

On Fedora:

```sh
sudo curl -Lo /etc/yum.repos.d/kuiperbelt.repo \
  https://dnf.kuiperbelt.dev/kuiperbelt.repo
sudo dnf install cosmic-ext-typecase
```

To install without the package source, download the `.deb` from the [releases page](https://github.com/kuiperbelt-dev/cosmic-ext-typecase/releases), open a terminal in that folder and run `sudo apt install ./cosmic-ext-typecase_*_amd64.deb`. The Fedora `.rpm` is on the same page.

## First steps

Type your own text in the box over the list, and every font shows it. Click a font to see all its styles, a page of text and every character it has.

To choose between fonts, check two to four of them and click **Compare**. That works in **Google Fonts** too, before you install anything.

**Add font files** takes `.ttf`, `.otf`, `.ttc` and `.zip` files. You can also drop them on the window, from a file manager or a web browser.

| Key | Does |
|---|---|
| Ctrl+F | Search |
| Space | Select the font |
| Ctrl+E | Compare the selected fonts |
| Ctrl+D | Add to favorites |
| Delete | Delete fonts you added. **Undo** is there for 15 seconds, and in the Edit menu after that |

## Known limits

- Fonts are added for you, not for other users of the computer. Fonts that came with the system can't be deleted.
- Programs that are open see a new font only after you start them again.
- Google fonts you installed aren't updated by themselves.
- Of a variable font you see the weights from thin to black, not its other settings, such as width.
- English only.

## Privacy and files

Typecase doesn't collect anything. It contacts Google only while you use **Google Fonts**. Google then sees which fonts you look at and which letters are in your sample text.

| Where | What |
|---|---|
| `~/.local/share/fonts/typecase/` | Fonts you add |
| `~/.config/cosmic/dev.kuiperbelt.Typecase/` | Settings and favorites |
| `~/.cache/cosmic-ext-typecase/` | Google's list and samples you have seen, at most about 100 MB |

## Build it yourself

You need a current stable [Rust](https://rustup.rs) and these packages:

```sh
sudo apt install build-essential just pkg-config libxkbcommon-dev libwayland-dev
git clone https://github.com/kuiperbelt-dev/cosmic-ext-typecase
cd cosmic-ext-typecase
just build-release
sudo just install
```

## Feedback and contributing

My apps don't phone home, so I only know what you tell me. What broke, what's missing, what gets on your nerves? [Send feedback](https://kuiperbelt.dev/feedback/) or open an [issue](https://github.com/kuiperbelt-dev/cosmic-ext-typecase/issues). Tell me if you like something, too.

If you like to tinker, it's all here. Take Typecase apart, build your own version, send me a pull request. [docs/DESIGN.md](https://github.com/kuiperbelt-dev/cosmic-ext-typecase/blob/main/docs/DESIGN.md) explains how it works inside.

## License

[GPL-3.0-or-later](https://github.com/kuiperbelt-dev/cosmic-ext-typecase/blob/main/LICENSE). The package includes some GPL-3.0-only code from COSMIC, so the package as a whole is GPL-3.0. [THIRD-PARTY-LICENSES.md](https://github.com/kuiperbelt-dev/cosmic-ext-typecase/blob/main/THIRD-PARTY-LICENSES.md) lists everything built into it. Each font has a license of its own, shown on its page once it is installed.

COSMIC is a trademark of System76, Inc. Google Fonts is a service of Google. Typecase is an independent project and is not affiliated with or endorsed by either.

This project was written with substantial help from AI coding tools, and reviewed and tested by a human.
