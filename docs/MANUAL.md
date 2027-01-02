# Typecase manual

Typecase is a font manager for the COSMIC desktop. It shows and compares the fonts on your computer, adds
and deletes them, and installs fonts from Google Fonts.

This manual covers using it. For installing and building, see the [README](../README.md).

## Contents

- [The list](#the-list)
- [Finding a font](#finding-a-font)
- [Looking at one font](#looking-at-one-font)
- [Comparing](#comparing)
- [Adding font files](#adding-font-files)
- [Google Fonts](#google-fonts)
- [Deleting and undoing](#deleting-and-undoing)
- [Keyboard reference](#keyboard-reference)
- [Command line](#command-line)
- [Troubleshooting](#troubleshooting)

## The list

Every font shows the same text in its own letters. Type your own in the box over the list. The slider beside it changes
the size.

![The list of fonts](images/list.png)

The sidebar has these places:

- **All fonts**: everything programs can use.
- **Added by you**: the fonts you can delete.
- **Favorites**: the fonts you gave a star.
- **System**: the fonts that came with the computer or with a program.
- **Google Fonts**: about 2,000 fonts you can install.

A font made for many writing systems is one row with an arrow at its right end. Click it to see its parts.

A font that doesn't have the letters of your text shows some of its own.

## Finding a font

Ctrl+F goes to the search box. A search looks in the place you are in.

The buttons over the list show one kind: sans serif, serif, monospace, handwriting or display.

The star beside a font puts it in **Favorites**.

Right-click a font on your computer for **Favorite** and **Delete**, and for **Compare** when the font is one of two to four checked ones.

## Looking at one font

Click a font to open its page.

![The page of a font](images/font.png)

- **Styles** shows your text in every style.
- **Text** shows the alphabet, the digits and your text in several sizes.
- **Characters** shows every character the font has. Click one to copy it.

The line under the name says what you may do with the font, if the font says so itself. For a font that needs a paid
license, read its license before you print or publish with it.

## Comparing

Check two to four fonts and click **Compare**.

![Three fonts side by side](images/compare.png)

The names stay at the top while you scroll. Click a name to open that font, or the × to leave one out.

This works in **Google Fonts** as well, before you install anything.

## Adding font files

Click **Add font files**, or drop the files on the window from a file manager or a web browser. You can add `.ttf`,
`.otf` and `.ttc` files, whole folders, and `.zip` files as you downloaded them. If something you drop cannot be used,
the window says so.

The fonts are added for you only, without a password. Programs that are open see them after you start them again.

A double-click on a font file in COSMIC Files shows it in a small window with an **Install** button.

## Google Fonts

Click **Install** beside a font. The fonts can be sorted by popularity, by how new they are or by name, and limited to a language.

![Google Fonts](images/google.png)

Google sees which fonts you look at and which letters are in your sample text. Typecase contacts Google only while you use
this page.

Fonts you installed aren't updated by themselves. To get a newer version, delete the font and install it again.

## Deleting and undoing

Point at a font you added and click the trash can, or check several and click **Delete**. The files go to the trash.
**Undo** in the message, or Ctrl+Z, brings them back.

Fonts that came with the system can't be deleted here. A font that came with a program goes away when you remove that
program.

## Keyboard reference

| Key | Does |
|---|---|
| ↑, ↓ | Move in the list |
| Page Up, Page Down | Move by a page |
| Home, End | First or last font |
| Enter | Open the font |
| Space | Select or unselect the font |
| Ctrl+A | Select all |
| Ctrl+D | Favorite |
| Ctrl+E | Compare the selected fonts |
| Delete | Delete the selected fonts, if you added them |
| Ctrl+Z | Undo |
| Ctrl+F | Search |
| Ctrl+O | Add font files |
| Ctrl++, Ctrl+−, Ctrl+0 | Larger, smaller, usual size |
| F9 | Show or hide the sidebar |
| Esc | Close, clear or go back |
| Ctrl+? | Keyboard shortcuts |
| Ctrl+Q | Quit |

## Command line

| Command | Does |
|---|---|
| `cosmic-ext-typecase` | Opens the window |
| `cosmic-ext-typecase FILE…` | Shows font files and offers to install them |
| `cosmic-ext-typecase --show "FONT NAME"` | Opens the page of an installed font |

## Troubleshooting

**A new font is missing in a program.** Close the program and start it again.

**"… is damaged".** The file is not complete. Download it again.

**"No connection to Google Fonts".** Check the network and click **Try again**. The fonts on your computer work without it.

**"The fonts folder cannot be written to".** The disk is full, or `~/.local/share/fonts` belongs to another user.
