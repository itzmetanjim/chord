
After cloning the repository (or pulling new changes), make sure to initialize/update the grammar submodules before building:

```
git submodule update --init --recursive
```
first release! download binaries from https://github.com/itzmetanjim/shelledit/releases/tag/v0.1.0n

# linux install
**NOTE** Regardless of platform you need to install a Nerd Font and set it up for your terminal. 
Unless your terminal only supports monospace, use `NerdFont` and not `NerdFontMono`. So `RobotoMonoNerdFont` instead of `RobotoMonoNerdFontMono`. `NerdFontMono` has small icons while `NerdFont` icons span 2 charecters
```bash
wget https://github.com/itzmetanjim/shelledit/raw/refs/heads/main/shelledit
sudo cp shelledit /usr/bin
sudo chmod +x /usr/bin/shelledit
```
# features:
## general
- a full-fledged IDE
- cool TUI
- Mouse Cursor + scroll support
- NerdFont Icons
- many,many,many shortcuts! see keymap-draft (186 lines) for all of them
## tui features
- Tree-sitter syntax highlighting
- Explorer sidebar (resizeable)
- Integrated Terminal (resizeable)
- Command Palette (useless)
- Find & Replace
- (bad )LSP support for detecting problems 
## shortcuts
- including standard VScode/CUA shorcuts like Ctrl-Arrows
- and also powerful shortcuts including (but not limited to):
- - instantly wrap try-catch, if statement, parentheses, quotes, XML/HTML tags
- - instantly select in or around brackets, indented (usually Python) block, parenthesis, or quotes
- - Example: Lets say you have a huge style tag you need to refactor to a CSS file.
- - - vscode: click the beginning of the style tag, go find the end manually, shift+click, ctrl+x, mash backspace (or Ctrl+Backspace) a couple times to remove the style tags, go to the CSS file, ctrl+v,
- - - vim/neovim: `dit <next tab> p <previous tab> dd` - delete in tag, put, delete 2 lines (for the style tags themselves)
(or you can do `dit"_dd <next tab> p` . The `"_` is needed here since delete is the same as cut in vim)
- - - shelledit: `M-t C-x M-l Del<next tab>C-v` - select in tag,cut,select line,delete,paste
# All shortcuts are in keymap-draft
# installation
## gnu+linux
copy the `shelledit` binary somewhere in PATH and type `shelledit`.

**recommended**: copy it to `/usr/bin`.  that way, you dont have to be in that directory and you can type `shelledit` anywhere like a command

##windows

**Windows support is untested!**

make a folder `C:/bin` (or anywhere else), then type
```bash
setx PATH "%PATH%;C:\bin"
```
into CMD. If you want to install for all users:
```bash
setx /M PATH "%PATH%;C:\bin"
```
as CMD administrator.

Then download then paste `shelledit.exe` into `C:\bin` (or whatever folder)

## uninstall

no matter the platform, just delete the `shelledit` or `shelledit.exe` binary from where you put it.

<img width="1353" height="662" alt="image" src="https://github.com/user-attachments/assets/b32727fe-837e-42d6-8c57-abf1ec4936a1" />

Demo video: https://github.com/user-attachments/assets/c69a9613-b9d9-447e-8203-310cc1debda7
