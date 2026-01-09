use std::{
    collections::HashMap,
    fs,
    ops::Range,
    path::Path,
};

use once_cell::sync::Lazy;
use ropey::Rope;
use tree_sitter::Language;
use tree_sitter_highlight::{HighlightConfiguration, HighlightEvent, Highlighter};

#[derive(Debug, Clone)]
pub struct HighlightSpan {
    pub range: Range<usize>,
    pub highlight_id: usize,
}

pub struct HighlightManager {
    highlighter: Highlighter,
    config: Option<HighlightConfiguration>,
    language: Option<&'static LanguageDefinition>,
}

impl Default for HighlightManager {
    fn default() -> Self {
        Self::new()
    }
}

impl HighlightManager {
    pub fn new() -> Self {
        Self {
            highlighter: Highlighter::new(),
            config: None,
            language: None,
        }
    }

    pub fn set_language_for_extension(&mut self, ext: Option<&str>) -> Option<Language> {
        let ext = ext.map(|e| e.to_ascii_lowercase());
        let definition = ext
            .as_deref()
            .and_then(|e| LANGUAGE_BY_EXTENSION.get(e).copied());
        self.set_language(definition)
    }

    pub fn set_language_by_name(&mut self, name: &str) -> Option<Language> {
        let lowered = name.to_ascii_lowercase();
        let definition = LANGUAGE_BY_ID.get(lowered.as_str()).copied();
        self.set_language(definition)
    }

    pub fn clear_language(&mut self) {
        self.language = None;
        self.config = None;
    }

    pub fn highlight_ranges(
        &mut self,
        rope: &Rope,
        ranges: &[Range<usize>],
    ) -> Option<Vec<HighlightSpan>> {
        let config = self.config.as_ref()?;
        let filtered: Vec<_> = ranges
            .iter()
            .filter(|range| range.start < range.end)
            .cloned()
            .collect();
        if filtered.is_empty() {
            return Some(Vec::new());
        }

        let source = rope.to_string();
        let bytes = source.as_bytes();
        let mut spans = Vec::new();
        let iter = self
            .highlighter
            .highlight(config, bytes, None, |_| None)
            .ok()?;
        let mut active: Option<usize> = None;

        for event in iter {
            match event.ok()? {
                HighlightEvent::Source { start, end } => {
                    if let Some(id) = active {
                        let span_range = start..end;
                        if ranges.iter().any(|r| r.start < span_range.end && r.end > span_range.start) {
                            spans.push(HighlightSpan {
                                range: span_range,
                                highlight_id: id,
                            });
                        }
                    }
                }
                HighlightEvent::HighlightStart(s) => active = Some(s.0),
                HighlightEvent::HighlightEnd => active = None,
            }
        }

        Some(spans)
    }

    fn set_language(&mut self, definition: Option<&'static LanguageDefinition>) -> Option<Language> {
        if let Some(def) = definition
            && let Some((language, config)) = def.build_configuration() 
        {
            self.language = Some(def);
            self.config = Some(config);
            //reset highlighter to clear any cached state from previous language
            self.highlighter = Highlighter::new();
            return Some(language);
        }
        self.clear_language();
        None
    }
}

const GRAMMAR_ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/grammars");

struct LanguageDefinition {
    id: &'static str,
    extensions: &'static [&'static str],
    queries_dir: &'static str,
    language_fn: unsafe extern "C" fn() -> Language,
}

impl LanguageDefinition {
    fn build_configuration(&self) -> Option<(Language, HighlightConfiguration)> {
        let language = unsafe { (self.language_fn)() };
        let queries_root = Path::new(GRAMMAR_ROOT).join(self.queries_dir);
        let highlights = read_query(&queries_root.join("highlights.scm"));
        let injections = read_query(&queries_root.join("injections.scm"));
        let locals = read_query(&queries_root.join("locals.scm"));
        let mut config = HighlightConfiguration::new(language.clone(), "utf-8", &highlights, &injections, &locals).ok()?;
        config.configure(HIGHLIGHT_NAMES);
        Some((language, config))
    }
}

fn read_query(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

macro_rules! language_ffi {
    ($($symbol:ident),* $(,)?) => {
        unsafe extern "C" {
            $(fn $symbol() -> Language;)*
        }
    };
}

language_ffi!(
/*    tree_sitter_bash,
    tree_sitter_c,
    tree_sitter_c_sharp,
    tree_sitter_cpp,
    tree_sitter_css,
    tree_sitter_dart,
    tree_sitter_elm,
    tree_sitter_go,
    tree_sitter_graphql,
    tree_sitter_haskell,
    tree_sitter_html,
    tree_sitter_java,
    tree_sitter_javascript,
    tree_sitter_json,
    tree_sitter_julia,
    tree_sitter_kotlin,
    tree_sitter_lua,
    tree_sitter_markdown,
    tree_sitter_objc,
    tree_sitter_ocaml,
    tree_sitter_php,*/
    tree_sitter_python,/*
    tree_sitter_ruby,
    tree_sitter_rust,
    tree_sitter_scala,
    tree_sitter_sql,
    tree_sitter_swift,
    tree_sitter_toml,
    tree_sitter_typescript,
    tree_sitter_tsx,
    tree_sitter_yaml,
    tree_sitter_zig,
    tree_sitter_dockerfile,
    tree_sitter_make,
    tree_sitter_cmake,
    tree_sitter_r,
    tree_sitter_vue,
    tree_sitter_svelte,
    tree_sitter_xml,
    tree_sitter_elixir,
    tree_sitter_erlang,
    tree_sitter_clojure,
    tree_sitter_solidity,*/
);

const LANGUAGES: &[LanguageDefinition] = &[/*
    LanguageDefinition {
        id: "bash",
        extensions: &["sh", "bash", "zsh"],
        queries_dir: "tree-sitter-bash/queries",
        language_fn: tree_sitter_bash,
    },
    LanguageDefinition {
        id: "c",
        extensions: &["c"],
        queries_dir: "tree-sitter-c/queries",
        language_fn: tree_sitter_c,
    },
    LanguageDefinition {
        id: "c_sharp",
        extensions: &["cs"],
        queries_dir: "tree-sitter-c-sharp/queries",
        language_fn: tree_sitter_c_sharp,
    },
    LanguageDefinition {
        id: "cpp",
        extensions: &["cpp", "cxx", "cc", "hpp", "hh", "hxx"],
        queries_dir: "tree-sitter-cpp/queries",
        language_fn: tree_sitter_cpp,
    },
    LanguageDefinition {
        id: "css",
        extensions: &["css"],
        queries_dir: "tree-sitter-css/queries",
        language_fn: tree_sitter_css,
    },
    LanguageDefinition {
        id: "dart",
        extensions: &["dart"],
        queries_dir: "tree-sitter-dart/queries",
        language_fn: tree_sitter_dart,
    },
    LanguageDefinition {
        id: "elm",
        extensions: &["elm"],
        queries_dir: "tree-sitter-elm/queries",
        language_fn: tree_sitter_elm,
    },
    LanguageDefinition {
        id: "go",
        extensions: &["go"],
        queries_dir: "tree-sitter-go/queries",
        language_fn: tree_sitter_go,
    },
    LanguageDefinition {
        id: "graphql",
        extensions: &["graphql", "gql"],
        queries_dir: "tree-sitter-graphql/queries",
        language_fn: tree_sitter_graphql,
    },
    LanguageDefinition {
        id: "haskell",
        extensions: &["hs"],
        queries_dir: "tree-sitter-haskell/queries",
        language_fn: tree_sitter_haskell,
    },
    LanguageDefinition {
        id: "html",
        extensions: &["html", "htm"],
        queries_dir: "tree-sitter-html/queries",
        language_fn: tree_sitter_html,
    },
    LanguageDefinition {
        id: "java",
        extensions: &["java"],
        queries_dir: "tree-sitter-java/queries",
        language_fn: tree_sitter_java,
    },
    LanguageDefinition {
        id: "javascript",
        extensions: &["js", "mjs", "cjs"],
        queries_dir: "tree-sitter-javascript/queries",
        language_fn: tree_sitter_javascript,
    },
    LanguageDefinition {
        id: "json",
        extensions: &["json"],
        queries_dir: "tree-sitter-json/queries",
        language_fn: tree_sitter_json,
    },
    LanguageDefinition {
        id: "julia",
        extensions: &["jl"],
        queries_dir: "tree-sitter-julia/queries",
        language_fn: tree_sitter_julia,
    },
    LanguageDefinition {
        id: "kotlin",
        extensions: &["kt", "kts"],
        queries_dir: "tree-sitter-kotlin/queries",
        language_fn: tree_sitter_kotlin,
    },
    LanguageDefinition {
        id: "lua",
        extensions: &["lua"],
        queries_dir: "tree-sitter-lua/queries",
        language_fn: tree_sitter_lua,
    },
    LanguageDefinition {
        id: "markdown",
        extensions: &["md", "markdown"],
        queries_dir: "tree-sitter-markdown/tree-sitter-markdown/queries",
        language_fn: tree_sitter_markdown,
    },
    LanguageDefinition {
        id: "objc",
        extensions: &["m", "mm"],
        queries_dir: "tree-sitter-objc/queries",
        language_fn: tree_sitter_objc,
    },
    LanguageDefinition {
        id: "ocaml",
        extensions: &["ml", "mli"],
        queries_dir: "tree-sitter-ocaml/queries",
        language_fn: tree_sitter_ocaml,
    },
    LanguageDefinition {
        id: "php",
        extensions: &["php", "phtml"],
        queries_dir: "tree-sitter-php/queries",
        language_fn: tree_sitter_php,
    },*/
    LanguageDefinition {
        id: "python",
        extensions: &["py"],
        queries_dir: "tree-sitter-python/queries",
        language_fn: tree_sitter_python,
    },/*
    LanguageDefinition {
        id: "ruby",
        extensions: &["rb"],
        queries_dir: "tree-sitter-ruby/queries",
        language_fn: tree_sitter_ruby,
    },
    LanguageDefinition {
        id: "rust",
        extensions: &["rs"],
        queries_dir: "tree-sitter-rust/queries",
        language_fn: tree_sitter_rust,
    },
    LanguageDefinition {
        id: "scala",
        extensions: &["scala"],
        queries_dir: "tree-sitter-scala/queries",
        language_fn: tree_sitter_scala,
    },
    LanguageDefinition {
        id: "sql",
        extensions: &["sql"],
        queries_dir: "tree-sitter-sql/queries",
        language_fn: tree_sitter_sql,
    },
    LanguageDefinition {
        id: "swift",
        extensions: &["swift"],
        queries_dir: "tree-sitter-swift/queries",
        language_fn: tree_sitter_swift,
    },
    LanguageDefinition {
        id: "toml",
        extensions: &["toml"],
        queries_dir: "tree-sitter-toml/queries",
        language_fn: tree_sitter_toml,
    },
    LanguageDefinition {
        id: "typescript",
        extensions: &["ts"],
        queries_dir: "tree-sitter-typescript/queries",
        language_fn: tree_sitter_typescript,
    },
    LanguageDefinition {
        id: "tsx",
        extensions: &["tsx"],
        queries_dir: "tree-sitter-typescript/queries",
        language_fn: tree_sitter_tsx,
    },
    LanguageDefinition {
        id: "yaml",
        extensions: &["yaml", "yml"],
        queries_dir: "tree-sitter-yaml/queries",
        language_fn: tree_sitter_yaml,
    },
    LanguageDefinition {
        id: "zig",
        extensions: &["zig"],
        queries_dir: "tree-sitter-zig/queries",
        language_fn: tree_sitter_zig,
    },
    LanguageDefinition {
        id: "dockerfile",
        extensions: &["dockerfile", "Dockerfile"],
        queries_dir: "tree-sitter-dockerfile/queries",
        language_fn: tree_sitter_dockerfile,
    },
    LanguageDefinition {
        id: "make",
        extensions: &["makefile", "Makefile", "mk"],
        queries_dir: "tree-sitter-make/queries",
        language_fn: tree_sitter_make,
    },
    LanguageDefinition {
        id: "cmake",
        extensions: &["cmake", "CMakeLists.txt"],
        queries_dir: "tree-sitter-cmake/queries",
        language_fn: tree_sitter_cmake,
    },
    LanguageDefinition {
        id: "r",
        extensions: &["r", "R"],
        queries_dir: "tree-sitter-r/queries",
        language_fn: tree_sitter_r,
    },
    LanguageDefinition {
        id: "vue",
        extensions: &["vue"],
        queries_dir: "tree-sitter-vue/queries",
        language_fn: tree_sitter_vue,
    },
    LanguageDefinition {
        id: "svelte",
        extensions: &["svelte"],
        queries_dir: "tree-sitter-svelte/queries",
        language_fn: tree_sitter_svelte,
    },
    LanguageDefinition {
        id: "xml",
        extensions: &["xml", "xsd", "svg"],
        queries_dir: "tree-sitter-xml/queries/xml",
        language_fn: tree_sitter_xml,
    },
    LanguageDefinition {
        id: "elixir",
        extensions: &["ex", "exs"],
        queries_dir: "tree-sitter-elixir/queries",
        language_fn: tree_sitter_elixir,
    },
    LanguageDefinition {
        id: "erlang",
        extensions: &["erl", "hrl"],
        queries_dir: "tree-sitter-erlang/queries",
        language_fn: tree_sitter_erlang,
    },
    LanguageDefinition {
        id: "clojure",
        extensions: &["clj", "cljs", "cljc", "edn"],
        queries_dir: "tree-sitter-clojure/queries",
        language_fn: tree_sitter_clojure,
    },
    LanguageDefinition {
        id: "solidity",
        extensions: &["sol"],
        queries_dir: "tree-sitter-solidity/queries",
        language_fn: tree_sitter_solidity,
    },*/
];

static LANGUAGE_BY_ID: Lazy<HashMap<&'static str, &'static LanguageDefinition>> = Lazy::new(|| {
    let mut map = HashMap::new();
    for lang in LANGUAGES {
        map.insert(lang.id, lang);
    }
    map
});

static LANGUAGE_BY_EXTENSION: Lazy<HashMap<&'static str, &'static LanguageDefinition>> = Lazy::new(|| {
    let mut map = HashMap::new();
    for lang in LANGUAGES {
        for ext in lang.extensions {
            map.insert(*ext, lang);
        }
    }
    map
});

pub const HIGHLIGHT_NAMES: &[&str] = &[
    "attribute",
    "attribute.builtin",
    "boolean",
    "comment",
    "comment.doc",
    "constant",
    "constant.builtin",
    "constant.character",
    "constant.enum",
    "constructor",
    "decorator",
    "embedded",
    "emphasis",
    "escape",
    "function",
    "function.builtin",
    "function.call",
    "function.macro",
    "function.method",
    "keyword",
    "keyword.control",
    "keyword.operator",
    "label",
    "module",
    "namespace",
    "number",
    "number.float",
    "number.hex",
    "operator",
    "parameter",
    "property",
    "punctuation",
    "punctuation.accessor",
    "punctuation.bracket",
    "punctuation.delimiter",
    "punctuation.special",
    "string",
    "string.escape",
    "string.special",
    "symbol",
    "tag",
    "text",
    "type",
    "type.builtin",
    "type.enum",
    "type.parameter",
    "variable",
    "variable.builtin",
    "variable.global",
    "variable.member",
    "variable.parameter",
    "markup.heading",
    "markup.list",
    "markup.bold",
    "markup.italic",
    "markup.quote",
    "markup.link",
    "markup.raw",
    "markup.inserted",
    "markup.deleted",
];

pub fn highlight_name(id: usize) -> &'static str {
    HIGHLIGHT_NAMES.get(id).copied().unwrap_or("text")
}
