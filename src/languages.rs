use std::collections::HashMap;
use std::sync::LazyLock;

use crate::js;
use crate::types::Category;

pub struct LanguageDef {
    pub name: &'static str,
    pub category: Category,
    pub extensions: &'static [&'static str],
    pub filenames: &'static [&'static str],
    pub shebangs: &'static [&'static str],
    pub line_comments: &'static [&'static str],
    pub block_comments: &'static [(&'static str, &'static str)],
    pub nested_comments: bool,
    /// A line comment opener counts only at line start or after whitespace (shell `$#`, YAML `"#fff"`).
    pub comment_needs_space: bool,
    /// String delimiters that end at the end of the line when left open.
    pub strings: &'static [&'static str],
    /// String delimiters that may span lines.
    pub multiline_strings: &'static [&'static str],
    pub keywords: &'static [&'static str],
    pub operators: &'static [&'static str],
    pub ternary: bool,
}

const NONE: LanguageDef = LanguageDef {
    name: "",
    category: Category::Programming,
    extensions: &[],
    filenames: &[],
    shebangs: &[],
    line_comments: &[],
    block_comments: &[],
    nested_comments: false,
    comment_needs_space: false,
    strings: &[],
    multiline_strings: &[],
    keywords: &[],
    operators: &[],
    ternary: false,
};

const AND_OR: &[&str] = &["&&", "||"];
const DQ: &[&str] = &["\""];
const DQ_SQ: &[&str] = &["\"", "'"];
const TRIPLE_DQ: &[&str] = &["\"\"\""];
const TRIPLE_BOTH: &[&str] = &["\"\"\"", "'''"];
const SLASH_STAR: &[(&str, &str)] = &[("/*", "*/")];
const HTML_COMMENT: &[(&str, &str)] = &[("<!--", "-->")];
const SCRIPT_AND_HTML_COMMENTS: &[(&str, &str)] = &[("/*", "*/"), ("<!--", "-->")];

const C_STYLE: LanguageDef = LanguageDef {
    line_comments: &["//"],
    block_comments: SLASH_STAR,
    strings: DQ_SQ,
    operators: AND_OR,
    ..NONE
};
const HASH: LanguageDef = LanguageDef {
    line_comments: &["#"],
    strings: DQ_SQ,
    ..NONE
};

const KW_C: &[&str] = &["if", "for", "while", "case", "catch"];
const KW_CSHARP: &[&str] = &["if", "for", "while", "case", "catch", "foreach"];
const KW_GO: &[&str] = &["if", "for", "case"];
const KW_KOTLIN: &[&str] = &["if", "for", "while", "when", "catch"];
const KW_SWIFT: &[&str] = &["if", "for", "while", "repeat", "case", "catch", "guard"];
const KW_RUST: &[&str] = &["if", "for", "while", "loop", "match"];
const KW_PYTHON: &[&str] = &["if", "elif", "for", "while", "except", "case", "and", "or"];
const KW_RUBY: &[&str] = &[
    "if", "elsif", "unless", "for", "while", "until", "when", "rescue", "and", "or",
];
const KW_SHELL: &[&str] = &["if", "elif", "for", "while", "until", "case"];
const KW_PHP: &[&str] = &[
    "if", "elseif", "for", "foreach", "while", "case", "catch", "and", "or",
];
const KW_LUA: &[&str] = &["if", "elseif", "for", "while", "repeat", "and", "or"];
const KW_PERL: &[&str] = &["if", "elsif", "unless", "for", "foreach", "while", "until"];
const KW_LISP: &[&str] = &["if", "when", "unless", "cond", "case"];
const KW_ML: &[&str] = &["if", "for", "while", "match", "when"];
const KW_FSHARP: &[&str] = &["if", "for", "while", "match", "when", "elif"];

const C_FAMILY: LanguageDef = LanguageDef {
    keywords: KW_C,
    ternary: true,
    ..C_STYLE
};
const JS_FAMILY: LanguageDef = LanguageDef {
    multiline_strings: &["`"],
    keywords: KW_C,
    ternary: true,
    ..C_STYLE
};

use Category::{Data, Docs, Markup, Programming};

pub static LANGUAGES: &[LanguageDef] = &[
    // Programming
    LanguageDef {
        name: "JavaScript",
        category: Programming,
        extensions: &[".js", ".mjs", ".cjs", ".jsx"],
        shebangs: &["node", "nodejs", "bun", "deno"],
        ..JS_FAMILY
    },
    LanguageDef {
        name: "TypeScript",
        category: Programming,
        extensions: &[".ts", ".mts", ".cts", ".tsx"],
        shebangs: &["ts-node", "tsx"],
        ..JS_FAMILY
    },
    LanguageDef {
        name: "Java",
        category: Programming,
        extensions: &[".java"],
        multiline_strings: TRIPLE_DQ,
        ..C_FAMILY
    },
    LanguageDef {
        name: "Kotlin",
        category: Programming,
        extensions: &[".kt", ".kts"],
        nested_comments: true,
        multiline_strings: TRIPLE_DQ,
        keywords: KW_KOTLIN,
        ..C_STYLE
    },
    LanguageDef {
        name: "Scala",
        category: Programming,
        extensions: &[".scala", ".sc"],
        multiline_strings: TRIPLE_DQ,
        keywords: KW_C,
        ..C_STYLE
    },
    LanguageDef {
        name: "Groovy",
        category: Programming,
        extensions: &[".groovy", ".gvy", ".gradle"],
        filenames: &["Jenkinsfile"],
        multiline_strings: TRIPLE_BOTH,
        ..C_FAMILY
    },
    LanguageDef {
        name: "C",
        category: Programming,
        extensions: &[".c"],
        ..C_FAMILY
    },
    LanguageDef {
        name: "C++",
        category: Programming,
        extensions: &[
            ".cpp", ".cc", ".cxx", ".c++", ".hpp", ".hh", ".hxx", ".h++", ".ipp", ".tpp", ".inl",
            ".ino",
        ],
        ..C_FAMILY
    },
    LanguageDef {
        name: "C/C++ Header",
        category: Programming,
        extensions: &[".h"],
        ..C_FAMILY
    },
    LanguageDef {
        name: "Objective-C",
        category: Programming,
        extensions: &[".m"],
        ..C_FAMILY
    },
    LanguageDef {
        name: "Objective-C++",
        category: Programming,
        extensions: &[".mm"],
        ..C_FAMILY
    },
    LanguageDef {
        name: "C#",
        category: Programming,
        extensions: &[".cs", ".csx"],
        keywords: KW_CSHARP,
        ternary: true,
        ..C_STYLE
    },
    LanguageDef {
        name: "Go",
        category: Programming,
        extensions: &[".go"],
        multiline_strings: &["`"],
        keywords: KW_GO,
        ..C_STYLE
    },
    LanguageDef {
        name: "Rust",
        category: Programming,
        extensions: &[".rs"],
        line_comments: &["//"],
        block_comments: SLASH_STAR,
        nested_comments: true,
        multiline_strings: DQ,
        operators: AND_OR,
        keywords: KW_RUST,
        ..NONE
    },
    LanguageDef {
        name: "Swift",
        category: Programming,
        extensions: &[".swift"],
        strings: DQ,
        nested_comments: true,
        multiline_strings: TRIPLE_DQ,
        keywords: KW_SWIFT,
        ternary: true,
        ..C_STYLE
    },
    LanguageDef {
        name: "Dart",
        category: Programming,
        extensions: &[".dart"],
        multiline_strings: TRIPLE_BOTH,
        ..C_FAMILY
    },
    LanguageDef {
        name: "PHP",
        category: Programming,
        extensions: &[".php", ".phtml"],
        shebangs: &["php"],
        line_comments: &["//", "#"],
        keywords: KW_PHP,
        ternary: true,
        ..C_STYLE
    },
    LanguageDef {
        name: "Python",
        category: Programming,
        extensions: &[".py", ".pyw", ".pyi"],
        shebangs: &["python"],
        multiline_strings: TRIPLE_BOTH,
        keywords: KW_PYTHON,
        ..HASH
    },
    LanguageDef {
        name: "Ruby",
        category: Programming,
        extensions: &[".rb", ".rake", ".gemspec", ".ru"],
        filenames: &[
            "Gemfile",
            "Rakefile",
            "Podfile",
            "Fastfile",
            "Vagrantfile",
            "Brewfile",
            "Appfile",
            "Guardfile",
        ],
        shebangs: &["ruby"],
        keywords: KW_RUBY,
        operators: AND_OR,
        ternary: true,
        ..HASH
    },
    LanguageDef {
        name: "Perl",
        category: Programming,
        extensions: &[".pl", ".pm"],
        shebangs: &["perl"],
        keywords: KW_PERL,
        operators: AND_OR,
        ternary: true,
        ..HASH
    },
    LanguageDef {
        name: "Shell",
        category: Programming,
        extensions: &[".sh", ".bash", ".zsh", ".ksh"],
        filenames: &[
            ".bashrc",
            ".bash_profile",
            ".zshrc",
            ".zprofile",
            ".profile",
        ],
        shebangs: &["sh", "bash", "zsh", "ksh", "dash", "ash", "mksh"],
        comment_needs_space: true,
        keywords: KW_SHELL,
        operators: AND_OR,
        ..HASH
    },
    LanguageDef {
        name: "Fish",
        category: Programming,
        extensions: &[".fish"],
        shebangs: &["fish"],
        comment_needs_space: true,
        keywords: &["if", "for", "while", "switch"],
        ..HASH
    },
    LanguageDef {
        name: "PowerShell",
        category: Programming,
        extensions: &[".ps1", ".psm1", ".psd1"],
        shebangs: &["pwsh"],
        line_comments: &["#"],
        block_comments: &[("<#", "#>")],
        strings: DQ_SQ,
        keywords: &["if", "elseif", "for", "foreach", "while", "switch", "catch"],
        ..NONE
    },
    LanguageDef {
        name: "Batch",
        category: Programming,
        extensions: &[".bat", ".cmd"],
        line_comments: &["::", "REM ", "rem "],
        strings: DQ,
        ..NONE
    },
    LanguageDef {
        name: "Lua",
        category: Programming,
        extensions: &[".lua"],
        shebangs: &["lua"],
        line_comments: &["--"],
        block_comments: &[("--[[", "]]")],
        strings: DQ_SQ,
        keywords: KW_LUA,
        ..NONE
    },
    LanguageDef {
        name: "R",
        category: Programming,
        extensions: &[".r"],
        shebangs: &["Rscript"],
        keywords: &["if", "for", "while", "repeat"],
        operators: AND_OR,
        ..HASH
    },
    LanguageDef {
        name: "Julia",
        category: Programming,
        extensions: &[".jl"],
        shebangs: &["julia"],
        line_comments: &["#"],
        block_comments: &[("#=", "=#")],
        nested_comments: true,
        strings: DQ,
        multiline_strings: TRIPLE_DQ,
        keywords: &["if", "elseif", "for", "while", "catch"],
        operators: AND_OR,
        ternary: true,
        ..NONE
    },
    LanguageDef {
        name: "Elixir",
        category: Programming,
        extensions: &[".ex", ".exs"],
        shebangs: &["elixir"],
        multiline_strings: TRIPLE_DQ,
        keywords: &[
            "if", "unless", "case", "cond", "with", "rescue", "catch", "and", "or",
        ],
        operators: AND_OR,
        ..HASH
    },
    LanguageDef {
        name: "Erlang",
        category: Programming,
        extensions: &[".erl", ".hrl"],
        shebangs: &["escript"],
        line_comments: &["%"],
        strings: DQ,
        keywords: &["if", "case", "receive", "catch"],
        ..NONE
    },
    LanguageDef {
        name: "Haskell",
        category: Programming,
        extensions: &[".hs"],
        line_comments: &["--"],
        block_comments: &[("{-", "-}")],
        nested_comments: true,
        strings: DQ,
        keywords: &["if", "case"],
        operators: AND_OR,
        ..NONE
    },
    LanguageDef {
        name: "Elm",
        category: Programming,
        extensions: &[".elm"],
        line_comments: &["--"],
        block_comments: &[("{-", "-}")],
        nested_comments: true,
        strings: DQ,
        multiline_strings: TRIPLE_DQ,
        keywords: &["if", "case"],
        operators: AND_OR,
        ..NONE
    },
    LanguageDef {
        name: "OCaml",
        category: Programming,
        extensions: &[".ml", ".mli"],
        block_comments: &[("(*", "*)")],
        nested_comments: true,
        strings: DQ,
        keywords: KW_ML,
        operators: AND_OR,
        ..NONE
    },
    LanguageDef {
        name: "F#",
        category: Programming,
        extensions: &[".fs", ".fsi", ".fsx"],
        line_comments: &["//"],
        block_comments: &[("(*", "*)")],
        strings: DQ,
        multiline_strings: TRIPLE_DQ,
        keywords: KW_FSHARP,
        operators: AND_OR,
        ..NONE
    },
    LanguageDef {
        name: "Clojure",
        category: Programming,
        extensions: &[".clj", ".cljs", ".cljc"],
        line_comments: &[";"],
        strings: DQ,
        keywords: KW_LISP,
        ..NONE
    },
    LanguageDef {
        name: "Common Lisp",
        category: Programming,
        extensions: &[".lisp", ".lsp"],
        line_comments: &[";"],
        block_comments: &[("#|", "|#")],
        nested_comments: true,
        strings: DQ,
        keywords: KW_LISP,
        ..NONE
    },
    LanguageDef {
        name: "Scheme",
        category: Programming,
        extensions: &[".scm", ".ss"],
        line_comments: &[";"],
        block_comments: &[("#|", "|#")],
        nested_comments: true,
        strings: DQ,
        keywords: KW_LISP,
        ..NONE
    },
    LanguageDef {
        name: "Racket",
        category: Programming,
        extensions: &[".rkt"],
        line_comments: &[";"],
        block_comments: &[("#|", "|#")],
        nested_comments: true,
        strings: DQ,
        keywords: KW_LISP,
        ..NONE
    },
    LanguageDef {
        name: "Emacs Lisp",
        category: Programming,
        extensions: &[".el"],
        line_comments: &[";"],
        strings: DQ,
        keywords: KW_LISP,
        ..NONE
    },
    LanguageDef {
        name: "Zig",
        category: Programming,
        extensions: &[".zig"],
        line_comments: &["//"],
        strings: DQ_SQ,
        keywords: &[
            "if", "for", "while", "switch", "catch", "orelse", "and", "or",
        ],
        ..NONE
    },
    LanguageDef {
        name: "Nim",
        category: Programming,
        extensions: &[".nim", ".nims"],
        line_comments: &["#"],
        block_comments: &[("#[", "]#")],
        nested_comments: true,
        strings: DQ_SQ,
        multiline_strings: TRIPLE_DQ,
        keywords: &[
            "if", "elif", "for", "while", "case", "except", "when", "and", "or",
        ],
        ..NONE
    },
    LanguageDef {
        name: "Crystal",
        category: Programming,
        extensions: &[".cr"],
        shebangs: &["crystal"],
        keywords: KW_RUBY,
        operators: AND_OR,
        ternary: true,
        ..HASH
    },
    LanguageDef {
        name: "CoffeeScript",
        category: Programming,
        extensions: &[".coffee"],
        line_comments: &["#"],
        block_comments: &[("###", "###")],
        strings: DQ_SQ,
        multiline_strings: TRIPLE_BOTH,
        keywords: &["if", "unless", "for", "while", "when", "catch", "and", "or"],
        operators: AND_OR,
        ..NONE
    },
    LanguageDef {
        name: "D",
        category: Programming,
        extensions: &[".d"],
        block_comments: &[("/*", "*/"), ("/+", "+/")],
        ..C_FAMILY
    },
    LanguageDef {
        name: "Fortran",
        category: Programming,
        extensions: &[".f90", ".f95", ".f03", ".f08", ".f", ".for"],
        line_comments: &["!"],
        strings: DQ_SQ,
        ..NONE
    },
    LanguageDef {
        name: "Visual Basic",
        category: Programming,
        extensions: &[".vb", ".bas", ".vbs"],
        line_comments: &["'"],
        strings: DQ,
        ..NONE
    },
    LanguageDef {
        name: "Pascal",
        category: Programming,
        extensions: &[".pas", ".dpr", ".lpr"],
        line_comments: &["//"],
        block_comments: &[("{", "}"), ("(*", "*)")],
        strings: &["'"],
        ..NONE
    },
    LanguageDef {
        name: "Ada",
        category: Programming,
        extensions: &[".adb", ".ads"],
        line_comments: &["--"],
        strings: DQ,
        ..NONE
    },
    LanguageDef {
        name: "COBOL",
        category: Programming,
        extensions: &[".cob", ".cbl"],
        line_comments: &["*>"],
        strings: DQ_SQ,
        ..NONE
    },
    LanguageDef {
        name: "VHDL",
        category: Programming,
        extensions: &[".vhd", ".vhdl"],
        line_comments: &["--"],
        strings: DQ,
        ..NONE
    },
    LanguageDef {
        name: "Verilog",
        category: Programming,
        extensions: &[".v", ".vh"],
        strings: DQ,
        keywords: &["if", "for", "while", "case"],
        ternary: true,
        ..C_STYLE
    },
    LanguageDef {
        name: "SystemVerilog",
        category: Programming,
        extensions: &[".sv", ".svh"],
        strings: DQ,
        keywords: &["if", "for", "foreach", "while", "case"],
        ternary: true,
        ..C_STYLE
    },
    LanguageDef {
        name: "Assembly",
        category: Programming,
        extensions: &[".asm", ".s"],
        line_comments: &[";", "//"],
        block_comments: SLASH_STAR,
        strings: DQ,
        ..NONE
    },
    LanguageDef {
        name: "CUDA",
        category: Programming,
        extensions: &[".cu", ".cuh"],
        ..C_FAMILY
    },
    LanguageDef {
        name: "GLSL",
        category: Programming,
        extensions: &[
            ".glsl", ".vert", ".frag", ".geom", ".comp", ".tesc", ".tese",
        ],
        ..C_FAMILY
    },
    LanguageDef {
        name: "HLSL",
        category: Programming,
        extensions: &[".hlsl", ".fx"],
        ..C_FAMILY
    },
    LanguageDef {
        name: "Metal",
        category: Programming,
        extensions: &[".metal"],
        ..C_FAMILY
    },
    LanguageDef {
        name: "WGSL",
        category: Programming,
        extensions: &[".wgsl"],
        keywords: &["if", "for", "while", "loop", "case"],
        ..C_STYLE
    },
    LanguageDef {
        name: "Solidity",
        category: Programming,
        extensions: &[".sol"],
        ..C_FAMILY
    },
    LanguageDef {
        name: "AIDL",
        category: Programming,
        extensions: &[".aidl"],
        ..C_STYLE
    },
    LanguageDef {
        name: "HIDL",
        category: Programming,
        extensions: &[".hal"],
        ..C_STYLE
    },
    LanguageDef {
        name: "Vala",
        category: Programming,
        extensions: &[".vala"],
        ..C_FAMILY
    },
    LanguageDef {
        name: "Haxe",
        category: Programming,
        extensions: &[".hx"],
        ..C_FAMILY
    },
    LanguageDef {
        name: "ActionScript",
        category: Programming,
        extensions: &[".as"],
        ..C_FAMILY
    },
    LanguageDef {
        name: "QML",
        category: Programming,
        extensions: &[".qml"],
        ..JS_FAMILY
    },
    LanguageDef {
        name: "Odin",
        category: Programming,
        extensions: &[".odin"],
        nested_comments: true,
        keywords: &["if", "for", "switch", "case"],
        ..C_STYLE
    },
    LanguageDef {
        name: "Gleam",
        category: Programming,
        extensions: &[".gleam"],
        line_comments: &["//"],
        strings: DQ,
        keywords: &["case"],
        operators: AND_OR,
        ..NONE
    },
    LanguageDef {
        name: "Mojo",
        category: Programming,
        extensions: &[".mojo"],
        multiline_strings: TRIPLE_BOTH,
        keywords: KW_PYTHON,
        ..HASH
    },
    LanguageDef {
        name: "Vue",
        category: Programming,
        extensions: &[".vue"],
        block_comments: SCRIPT_AND_HTML_COMMENTS,
        ..JS_FAMILY
    },
    LanguageDef {
        name: "Svelte",
        category: Programming,
        extensions: &[".svelte"],
        block_comments: SCRIPT_AND_HTML_COMMENTS,
        ..JS_FAMILY
    },
    LanguageDef {
        name: "Astro",
        category: Programming,
        extensions: &[".astro"],
        block_comments: SCRIPT_AND_HTML_COMMENTS,
        ..JS_FAMILY
    },
    LanguageDef {
        name: "SQL",
        category: Programming,
        extensions: &[".sql"],
        line_comments: &["--"],
        block_comments: SLASH_STAR,
        strings: &["'", "\""],
        ..NONE
    },
    LanguageDef {
        name: "Awk",
        category: Programming,
        extensions: &[".awk"],
        shebangs: &["awk", "gawk"],
        keywords: &["if", "for", "while"],
        operators: AND_OR,
        ..HASH
    },
    LanguageDef {
        name: "Tcl",
        category: Programming,
        extensions: &[".tcl"],
        shebangs: &["tclsh"],
        keywords: &["if", "for", "foreach", "while", "switch"],
        ..HASH
    },
    LanguageDef {
        name: "Jsonnet",
        category: Programming,
        extensions: &[".jsonnet", ".libsonnet"],
        line_comments: &["//", "#"],
        keywords: &["if"],
        ..C_STYLE
    },
    LanguageDef {
        name: "Makefile",
        category: Programming,
        extensions: &[".mk", ".mak"],
        filenames: &["Makefile", "makefile", "GNUmakefile"],
        line_comments: &["#"],
        keywords: &["ifeq", "ifneq", "ifdef", "ifndef"],
        ..NONE
    },
    LanguageDef {
        name: "CMake",
        category: Programming,
        extensions: &[".cmake"],
        filenames: &["CMakeLists.txt"],
        line_comments: &["#"],
        block_comments: &[("#[[", "]]")],
        strings: DQ,
        keywords: &["if", "elseif", "foreach", "while"],
        ..NONE
    },
    LanguageDef {
        name: "Dockerfile",
        category: Programming,
        extensions: &[".dockerfile"],
        filenames: &["Dockerfile", "Containerfile"],
        line_comments: &["#"],
        ..NONE
    },
    LanguageDef {
        name: "Starlark",
        category: Programming,
        extensions: &[".bzl", ".star"],
        filenames: &[
            "BUILD",
            "BUILD.bazel",
            "WORKSPACE",
            "WORKSPACE.bazel",
            "MODULE.bazel",
        ],
        multiline_strings: TRIPLE_BOTH,
        keywords: KW_PYTHON,
        ..HASH
    },
    LanguageDef {
        name: "GN",
        category: Programming,
        extensions: &[".gn", ".gni"],
        keywords: &["if", "foreach"],
        ..HASH
    },
    LanguageDef {
        name: "Meson",
        category: Programming,
        filenames: &["meson.build", "meson_options.txt"],
        line_comments: &["#"],
        strings: &["'"],
        multiline_strings: &["'''"],
        keywords: &["if", "elif", "foreach", "and", "or"],
        ..NONE
    },
    LanguageDef {
        name: "Nix",
        category: Programming,
        extensions: &[".nix"],
        line_comments: &["#"],
        block_comments: SLASH_STAR,
        strings: DQ,
        multiline_strings: &["''"],
        keywords: &["if"],
        operators: AND_OR,
        ..NONE
    },
    LanguageDef {
        name: "HCL",
        category: Programming,
        extensions: &[".tf", ".tfvars", ".hcl"],
        line_comments: &["#", "//"],
        block_comments: SLASH_STAR,
        strings: DQ,
        keywords: &["if", "for"],
        operators: AND_OR,
        ternary: true,
        ..NONE
    },
    // Markup and styles
    LanguageDef {
        name: "HTML",
        category: Markup,
        extensions: &[".html", ".htm", ".xhtml"],
        block_comments: HTML_COMMENT,
        ..NONE
    },
    LanguageDef {
        name: "XML",
        category: Data,
        extensions: &[
            ".xml", ".xsd", ".xsl", ".xslt", ".plist", ".xaml", ".resx", ".csproj", ".fsproj",
            ".vbproj", ".props", ".targets", ".nuspec",
        ],
        block_comments: HTML_COMMENT,
        ..NONE
    },
    LanguageDef {
        name: "CSS",
        category: Markup,
        extensions: &[".css", ".pcss"],
        block_comments: SLASH_STAR,
        strings: DQ_SQ,
        ..NONE
    },
    LanguageDef {
        name: "SCSS",
        category: Markup,
        extensions: &[".scss"],
        line_comments: &["//"],
        block_comments: SLASH_STAR,
        strings: DQ_SQ,
        ..NONE
    },
    LanguageDef {
        name: "Sass",
        category: Markup,
        extensions: &[".sass"],
        line_comments: &["//"],
        block_comments: SLASH_STAR,
        ..NONE
    },
    LanguageDef {
        name: "Less",
        category: Markup,
        extensions: &[".less"],
        line_comments: &["//"],
        block_comments: SLASH_STAR,
        strings: DQ_SQ,
        ..NONE
    },
    LanguageDef {
        name: "Stylus",
        category: Markup,
        extensions: &[".styl"],
        line_comments: &["//"],
        block_comments: SLASH_STAR,
        ..NONE
    },
    LanguageDef {
        name: "Handlebars",
        category: Markup,
        extensions: &[".hbs", ".handlebars"],
        block_comments: &[("{{!--", "--}}"), ("{{!", "}}"), ("<!--", "-->")],
        ..NONE
    },
    LanguageDef {
        name: "Mustache",
        category: Markup,
        extensions: &[".mustache"],
        block_comments: &[("{{!", "}}"), ("<!--", "-->")],
        ..NONE
    },
    LanguageDef {
        name: "EJS",
        category: Markup,
        extensions: &[".ejs"],
        block_comments: &[("<%#", "%>"), ("<!--", "-->")],
        ..NONE
    },
    LanguageDef {
        name: "ERB",
        category: Markup,
        extensions: &[".erb"],
        block_comments: &[("<%#", "%>"), ("<!--", "-->")],
        ..NONE
    },
    LanguageDef {
        name: "JSP",
        category: Markup,
        extensions: &[".jsp"],
        block_comments: &[("<%--", "--%>"), ("<!--", "-->")],
        ..NONE
    },
    LanguageDef {
        name: "Razor",
        category: Markup,
        extensions: &[".cshtml", ".razor"],
        block_comments: &[("@*", "*@"), ("<!--", "-->")],
        ..NONE
    },
    LanguageDef {
        name: "Pug",
        category: Markup,
        extensions: &[".pug", ".jade"],
        line_comments: &["//-", "//"],
        ..NONE
    },
    LanguageDef {
        name: "Jinja",
        category: Markup,
        extensions: &[".j2", ".jinja", ".jinja2"],
        block_comments: &[("{#", "#}")],
        ..NONE
    },
    LanguageDef {
        name: "Twig",
        category: Markup,
        extensions: &[".twig"],
        block_comments: &[("{#", "#}")],
        ..NONE
    },
    // Data and config
    LanguageDef {
        name: "JSON",
        category: Data,
        extensions: &[".json", ".jsonc", ".json5"],
        line_comments: &["//"],
        block_comments: SLASH_STAR,
        strings: DQ,
        ..NONE
    },
    LanguageDef {
        name: "YAML",
        category: Data,
        extensions: &[".yml", ".yaml"],
        line_comments: &["#"],
        comment_needs_space: true,
        ..NONE
    },
    LanguageDef {
        name: "TOML",
        category: Data,
        extensions: &[".toml"],
        line_comments: &["#"],
        strings: DQ_SQ,
        multiline_strings: TRIPLE_BOTH,
        ..NONE
    },
    LanguageDef {
        name: "INI",
        category: Data,
        extensions: &[".ini", ".cfg", ".conf"],
        line_comments: &[";", "#"],
        ..NONE
    },
    LanguageDef {
        name: "Properties",
        category: Data,
        extensions: &[".properties"],
        line_comments: &["#"],
        ..NONE
    },
    LanguageDef {
        name: "Protocol Buffers",
        category: Data,
        extensions: &[".proto"],
        strings: DQ,
        ..C_STYLE
    },
    LanguageDef {
        name: "GraphQL",
        category: Data,
        extensions: &[".graphql", ".gql"],
        line_comments: &["#"],
        strings: DQ,
        multiline_strings: TRIPLE_DQ,
        ..NONE
    },
    LanguageDef {
        name: "Thrift",
        category: Data,
        extensions: &[".thrift"],
        line_comments: &["//", "#"],
        block_comments: SLASH_STAR,
        strings: DQ,
        ..NONE
    },
    LanguageDef {
        name: "Blueprint",
        category: Data,
        extensions: &[".bp"],
        line_comments: &["//"],
        block_comments: SLASH_STAR,
        strings: DQ,
        ..NONE
    },
    LanguageDef {
        name: "SVG",
        category: Data,
        extensions: &[".svg"],
        block_comments: HTML_COMMENT,
        ..NONE
    },
    // Docs
    LanguageDef {
        name: "Markdown",
        category: Docs,
        extensions: &[".md", ".markdown", ".mdx"],
        block_comments: HTML_COMMENT,
        ..NONE
    },
    LanguageDef {
        name: "reStructuredText",
        category: Docs,
        extensions: &[".rst"],
        ..NONE
    },
    LanguageDef {
        name: "AsciiDoc",
        category: Docs,
        extensions: &[".adoc", ".asciidoc"],
        line_comments: &["//"],
        ..NONE
    },
    LanguageDef {
        name: "TeX",
        category: Docs,
        extensions: &[".tex", ".sty"],
        line_comments: &["%"],
        ..NONE
    },
    LanguageDef {
        name: "Text",
        category: Docs,
        extensions: &[".txt"],
        ..NONE
    },
];

struct Index {
    by_filename: HashMap<&'static str, &'static LanguageDef>,
    by_extension: HashMap<&'static str, &'static LanguageDef>,
    by_shebang: HashMap<&'static str, &'static LanguageDef>,
}

static INDEX: LazyLock<Index> = LazyLock::new(|| {
    let mut index = Index {
        by_filename: HashMap::new(),
        by_extension: HashMap::new(),
        by_shebang: HashMap::new(),
    };
    for lang in LANGUAGES {
        for f in lang.filenames {
            index.by_filename.insert(f, lang);
        }
        for e in lang.extensions {
            index.by_extension.insert(e, lang);
        }
        for s in lang.shebangs {
            index.by_shebang.insert(s, lang);
        }
    }
    index
});

#[cfg(test)]
pub fn by_name(name: &str) -> &'static LanguageDef {
    LANGUAGES
        .iter()
        .find(|l| l.name == name)
        .expect("a known language")
}

/// Extension used for grouping unrecognised files: lowercase, or "" when the name has none.
pub fn extension_of(path: &str) -> String {
    js::extname(js::basename(path)).to_lowercase()
}

/// Detects a language from the file name alone: exact name, then `Dockerfile.*`, then extension.
pub fn detect_by_name(path: &str) -> Option<&'static LanguageDef> {
    let name = js::basename(path);
    if let Some(lang) = INDEX.by_filename.get(name) {
        return Some(lang);
    }
    if name.starts_with("Dockerfile.") {
        return INDEX.by_filename.get("Dockerfile").copied();
    }
    INDEX.by_extension.get(extension_of(path).as_str()).copied()
}

/// Detects a language from a `#!` first line, following `/usr/bin/env [-S] tool`.
pub fn detect_by_shebang(first_line: &str) -> Option<&'static LanguageDef> {
    let rest = first_line.strip_prefix("#!")?;
    let parts: Vec<&str> = split_js_space(js::trim(rest));
    let mut tool = js::basename(parts.first().copied().unwrap_or(""));
    if tool == "env" {
        tool = js::basename(
            parts
                .iter()
                .skip(1)
                .find(|p| !p.starts_with('-'))
                .copied()
                .unwrap_or(""),
        );
    }
    INDEX
        .by_shebang
        .get(tool)
        .or_else(|| {
            INDEX
                .by_shebang
                .get(tool.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.'))
        })
        .copied()
}

/// `s.split(/\s+/)` on text that is already trimmed.
fn split_js_space(s: &str) -> Vec<&str> {
    if s.is_empty() {
        return vec![""];
    }
    s.split(js::is_space).filter(|p| !p.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name_of(lang: Option<&LanguageDef>) -> Option<&'static str> {
        lang.map(|l| l.name)
    }

    #[test]
    fn detects_languages_by_extension_ignoring_case() {
        for (path, name) in [
            ("src/app.ts", "TypeScript"),
            ("src/App.TSX", "TypeScript"),
            ("a/B.KT", "Kotlin"),
            ("tool.py", "Python"),
            ("run.sh", "Shell"),
            ("Main.java", "Java"),
            ("app/build.gradle.kts", "Kotlin"),
            ("include/x.h", "C/C++ Header"),
            ("res/layout/main.xml", "XML"),
        ] {
            assert_eq!(name_of(detect_by_name(path)), Some(name), "{path}");
        }
    }

    #[test]
    fn detects_languages_by_exact_file_name_before_extension() {
        for (path, name) in [
            ("Makefile", "Makefile"),
            ("docker/Dockerfile", "Dockerfile"),
            ("Dockerfile.dev", "Dockerfile"),
            ("CMakeLists.txt", "CMake"),
            ("Jenkinsfile", "Groovy"),
            ("Gemfile", "Ruby"),
            ("home/.bashrc", "Shell"),
        ] {
            assert_eq!(name_of(detect_by_name(path)), Some(name), "{path}");
        }
    }

    #[test]
    fn detects_languages_by_shebang() {
        assert_eq!(name_of(detect_by_shebang("#!/bin/bash")), Some("Shell"));
        assert_eq!(
            name_of(detect_by_shebang("#!/usr/bin/env python3")),
            Some("Python")
        );
        assert_eq!(
            name_of(detect_by_shebang("#!/usr/bin/python3.11")),
            Some("Python")
        );
        assert_eq!(
            name_of(detect_by_shebang("#!/usr/bin/env -S node --no-warnings")),
            Some("JavaScript")
        );
        assert_eq!(name_of(detect_by_shebang("#!/bin/unknown-tool")), None);
        assert_eq!(name_of(detect_by_shebang("echo hi")), None);
    }

    #[test]
    fn returns_nothing_for_unknown_files() {
        assert_eq!(name_of(detect_by_name("photo.png")), None);
        assert_eq!(name_of(detect_by_name("LICENSE")), None);
    }
}
