# chord

## Tree-sitter Syntax Highlighting

Chord now ships with Tree-sitter based syntax highlighting for 30+ popular languages. The grammar sources live under `grammars/` and are tracked as git submodules so they stay in sync with upstream projects.

After cloning the repository (or pulling new changes), make sure to initialize/update the grammar submodules before building:

```
git submodule update --init --recursive
```

The build script automatically compiles every grammar via `cc`, so a normal `cargo build` or `cargo run` will fetch the generated parsers and enable highlighting inside the editor UI.