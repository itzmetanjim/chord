# installation
**NOTE** Regardless of platform you need to install a Nerd Font and set it up for your terminal. 
Unless your terminal only supports monospace, use `NerdFont` and not `NerdFontMono`. So `RobotoMonoNerdFont` instead of `RobotoMonoNerdFontMono`. `NerdFontMono` has small icons while `NerdFont` icons span 2 charecters
## gnu+linux


**Copy this into a terminal**
```bash
wget https://github.com/itzmetanjim/shelledit/raw/refs/heads/main/shelledit
sudo cp shelledit /usr/bin
sudo chmod +x /usr/bin/shelledit
```

**recommended**: copy it to `/usr/bin`.  that way, you dont have to be in that directory and you can type `shelledit` anywhere like a command.

## windows

**Windows support is untested!**
Copy this into `cmd`/`Command Prompt` administrator:
```bash
curl -L -o "%TEMP%\shelledit. exe" "https://github.com/itzmetanjim/shelledit/raw/refs/heads/main/shelledit.exe" && (if not exist "C:\bin" mkdir "C:\bin") && copy "%TEMP%\shelledit.exe" "C:\bin\shelledit.exe" && setx PATH "%PATH%;C:\bin" && setx \M PATH "%PATH%;C:\bin" 
```
Or PowerShell (also as admin):
```
Invoke-WebRequest -Uri "https://github.com/itzmetanjim/shelledit/raw/refs/heads/main/shelledit.exe" -OutFile "$env:TEMP\shelledit.exe"; if (!(Test-Path "C:\bin")) { New-Item -ItemType Directory -Path "C:\bin" }; Copy-Item "$env:TEMP\shelledit.exe" "C:\bin\shelledit.exe"; [Environment]::SetEnvironmentVariable("Path", $env:Path + ";C:\bin", "User"); [Environment]::SetEnvironmentVariable("Path", $env:Path + ";C:\bin", "Machine")
```
If you run any of these as user and not admin it will simply install for user only and not systemwide.(and an error may be thrown at the end; you can ignore that if you are installing for user only)

## uninstall

no matter the platform, just delete the `shelledit` or `shelledit.exe` binary from `/usr/bin`/ or `C:\bin\`

<img width="1353" height="662" alt="image" src="https://github.com/user-attachments/assets/b32727fe-837e-42d6-8c57-abf1ec4936a1" />

Demo video: https://github.com/user-attachments/assets/c69a9613-b9d9-447e-8203-310cc1debda7



first release!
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


# acknowledgements
special thanks to @infinitecrafter for testing! without him this would be an unusable buggy mess with billions of edge cases.
