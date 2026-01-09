use std::path::{Path, PathBuf};

struct Grammar {
    name: &'static str,
    repo: &'static str,
    src_dir: &'static str,
}

const LANGUAGES: &[Grammar] = &[/*
    Grammar { name: "bash", repo: "tree-sitter-bash", src_dir: "tree-sitter-bash/src" },
    Grammar { name: "c", repo: "tree-sitter-c", src_dir: "tree-sitter-c/src" },
    Grammar { name: "c_sharp", repo: "tree-sitter-c-sharp", src_dir: "tree-sitter-c-sharp/src" },
    Grammar { name: "cpp", repo: "tree-sitter-cpp", src_dir: "tree-sitter-cpp/src" },
    Grammar { name: "css", repo: "tree-sitter-css", src_dir: "tree-sitter-css/src" },
    Grammar { name: "dart", repo: "tree-sitter-dart", src_dir: "tree-sitter-dart/src" },
    Grammar { name: "elm", repo: "tree-sitter-elm", src_dir: "tree-sitter-elm/src" },
    Grammar { name: "go", repo: "tree-sitter-go", src_dir: "tree-sitter-go/src" },
    Grammar { name: "graphql", repo: "tree-sitter-graphql", src_dir: "tree-sitter-graphql/src" },
    Grammar { name: "haskell", repo: "tree-sitter-haskell", src_dir: "tree-sitter-haskell/src" },
    Grammar { name: "html", repo: "tree-sitter-html", src_dir: "tree-sitter-html/src" },
    Grammar { name: "java", repo: "tree-sitter-java", src_dir: "tree-sitter-java/src" },
    Grammar { name: "javascript", repo: "tree-sitter-javascript", src_dir: "tree-sitter-javascript/src" },
    Grammar { name: "json", repo: "tree-sitter-json", src_dir: "tree-sitter-json/src" },
    Grammar { name: "julia", repo: "tree-sitter-julia", src_dir: "tree-sitter-julia/src" },
    Grammar { name: "kotlin", repo: "tree-sitter-kotlin", src_dir: "tree-sitter-kotlin/src" },
    Grammar { name: "lua", repo: "tree-sitter-lua", src_dir: "tree-sitter-lua/src" },
    Grammar { name: "markdown", repo: "tree-sitter-markdown", src_dir: "tree-sitter-markdown/tree-sitter-markdown/src" },
    Grammar { name: "objc", repo: "tree-sitter-objc", src_dir: "tree-sitter-objc/src" },
    Grammar { name: "ocaml", repo: "tree-sitter-ocaml", src_dir: "tree-sitter-ocaml/grammars/ocaml/src" },
    Grammar { name: "php", repo: "tree-sitter-php", src_dir: "tree-sitter-php/php/src" },
    */Grammar { name: "python", repo: "tree-sitter-python", src_dir: "tree-sitter-python/src" },/*
    Grammar { name: "ruby", repo: "tree-sitter-ruby", src_dir: "tree-sitter-ruby/src" },
    Grammar { name: "rust", repo: "tree-sitter-rust", src_dir: "tree-sitter-rust/src" },
    Grammar { name: "scala", repo: "tree-sitter-scala", src_dir: "tree-sitter-scala/src" },
    Grammar { name: "sql", repo: "tree-sitter-sql", src_dir: "tree-sitter-sql/src" },
    Grammar { name: "swift", repo: "tree-sitter-swift", src_dir: "tree-sitter-swift/src" },
    Grammar { name: "toml", repo: "tree-sitter-toml", src_dir: "tree-sitter-toml/src" },
    Grammar { name: "typescript", repo: "tree-sitter-typescript", src_dir: "tree-sitter-typescript/typescript/src" },
    Grammar { name: "tsx", repo: "tree-sitter-typescript", src_dir: "tree-sitter-typescript/tsx/src" },
    Grammar { name: "yaml", repo: "tree-sitter-yaml", src_dir: "tree-sitter-yaml/src" },
    Grammar { name: "zig", repo: "tree-sitter-zig", src_dir: "tree-sitter-zig/src" },
    Grammar { name: "dockerfile", repo: "tree-sitter-dockerfile", src_dir: "tree-sitter-dockerfile/src" },
    Grammar { name: "make", repo: "tree-sitter-make", src_dir: "tree-sitter-make/src" },
    Grammar { name: "cmake", repo: "tree-sitter-cmake", src_dir: "tree-sitter-cmake/src" },
    Grammar { name: "r", repo: "tree-sitter-r", src_dir: "tree-sitter-r/src" },
    Grammar { name: "vue", repo: "tree-sitter-vue", src_dir: "tree-sitter-vue/src" },
    Grammar { name: "svelte", repo: "tree-sitter-svelte", src_dir: "tree-sitter-svelte/src" },
    Grammar { name: "xml", repo: "tree-sitter-xml", src_dir: "tree-sitter-xml/xml/src" },
    Grammar { name: "elixir", repo: "tree-sitter-elixir", src_dir: "tree-sitter-elixir/src" },
    Grammar { name: "erlang", repo: "tree-sitter-erlang", src_dir: "tree-sitter-erlang/src" },
    Grammar { name: "clojure", repo: "tree-sitter-clojure", src_dir: "tree-sitter-clojure/src" },
    Grammar { name: "solidity", repo: "tree-sitter-solidity", src_dir: "tree-sitter-solidity/src" },
*/];

fn main() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("manifest dir"));
    for grammar in LANGUAGES {
        build_language(&manifest_dir, grammar);
    }
}

fn build_language(manifest_dir: &Path, grammar: &Grammar) {
    let src_dir = manifest_dir.join("grammars").join(grammar.src_dir);
    let repo_root = manifest_dir.join("grammars").join(grammar.repo);

    if !src_dir.exists() {
        panic!("Missing source directory for {} at {}", grammar.name, src_dir.display());
    }

    let parser_path = src_dir.join("parser.c");
    if !parser_path.exists() {
        panic!("{} parser.c missing", grammar.name);
    }

    let scanner_c = src_dir.join("scanner.c");
    let scanner_cc = src_dir.join("scanner.cc");
    let lib_name = format!("tree-sitter-{}", grammar.name.replace('-', "_"));

    let mut c_build = cc::Build::new();
    c_build.include(&src_dir);
    c_build.include(&repo_root);

    let common_dir = repo_root.join("common");
    if common_dir.exists() {
        c_build.include(&common_dir);
    }

    println!("cargo:rerun-if-changed={}", parser_path.display());
    c_build.file(&parser_path);

    if scanner_c.exists() {
        println!("cargo:rerun-if-changed={}", scanner_c.display());
        c_build.file(&scanner_c);
    }

    c_build.compile(&lib_name);

    if scanner_cc.exists() {
        let mut cpp_build = cc::Build::new();
        cpp_build.cpp(true);
        cpp_build.include(&src_dir);
        cpp_build.include(&repo_root);
        if common_dir.exists() {
            cpp_build.include(&common_dir);
        }
        println!("cargo:rerun-if-changed={}", scanner_cc.display());
        cpp_build.file(&scanner_cc);
        cpp_build.flag_if_supported("-std=c++17");
        cpp_build.compile(&format!("{}-scanner", lib_name));
    }
}
