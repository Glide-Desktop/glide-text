#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Language {
    Plain,
    Markdown,
    Rust,
    Python,
    JavaScript,
    TypeScript,
    Tsx,
    Json,
    Toml,
    Yaml,
    Bash,
    C,
    Cpp,
    Go,
    Java,
    Lua,
    Html,
    Css,
    Xml,
}

impl Language {
    pub const ALL: [Self; 19] = [
        Self::Plain,
        Self::Markdown,
        Self::Bash,
        Self::C,
        Self::Cpp,
        Self::Css,
        Self::Go,
        Self::Html,
        Self::Java,
        Self::JavaScript,
        Self::Json,
        Self::Lua,
        Self::Python,
        Self::Rust,
        Self::Toml,
        Self::Tsx,
        Self::TypeScript,
        Self::Xml,
        Self::Yaml,
    ];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Plain => "Plain Text",
            Self::Markdown => "Markdown",
            Self::Rust => "Rust",
            Self::Python => "Python",
            Self::JavaScript => "JavaScript",
            Self::TypeScript => "TypeScript",
            Self::Tsx => "TSX",
            Self::Json => "JSON",
            Self::Toml => "TOML",
            Self::Yaml => "YAML",
            Self::Bash => "Shell",
            Self::C => "C",
            Self::Cpp => "C++",
            Self::Go => "Go",
            Self::Java => "Java",
            Self::Lua => "Lua",
            Self::Html => "HTML",
            Self::Css => "CSS",
            Self::Xml => "XML",
        }
    }

    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Plain => "plain",
            Self::Markdown => "markdown",
            Self::Rust => "rust",
            Self::Python => "python",
            Self::JavaScript => "javascript",
            Self::TypeScript => "typescript",
            Self::Tsx => "tsx",
            Self::Json => "json",
            Self::Toml => "toml",
            Self::Yaml => "yaml",
            Self::Bash => "bash",
            Self::C => "c",
            Self::Cpp => "cpp",
            Self::Go => "go",
            Self::Java => "java",
            Self::Lua => "lua",
            Self::Html => "html",
            Self::Css => "css",
            Self::Xml => "xml",
        }
    }

    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        let key = key.trim().to_ascii_lowercase();
        let language = match key.as_str() {
            "plain" | "text" | "txt" | "plaintext" => Self::Plain,
            "markdown" | "md" | "mkd" => Self::Markdown,
            "rust" | "rs" => Self::Rust,
            "python" | "py" | "python3" | "py3" => Self::Python,
            "javascript" | "js" | "jsx" | "mjs" | "cjs" | "node" => Self::JavaScript,
            "typescript" | "ts" | "mts" | "cts" => Self::TypeScript,
            "tsx" => Self::Tsx,
            "json" | "jsonc" | "json5" => Self::Json,
            "toml" => Self::Toml,
            "yaml" | "yml" => Self::Yaml,
            "bash" | "sh" | "shell" | "zsh" | "console" | "shellsession" | "ksh" | "dash" => Self::Bash,
            "c" | "h" => Self::C,
            "cpp" | "c++" | "cxx" | "cc" | "hpp" => Self::Cpp,
            "go" | "golang" => Self::Go,
            "java" => Self::Java,
            "lua" => Self::Lua,
            "html" | "htm" | "xhtml" => Self::Html,
            "css" => Self::Css,
            "xml" | "svg" | "xsl" | "plist" => Self::Xml,
            _ => return None,
        };
        Some(language)
    }

    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Plain => "txt",
            Self::Markdown => "md",
            Self::Rust => "rs",
            Self::Python => "py",
            Self::JavaScript => "js",
            Self::TypeScript => "ts",
            Self::Tsx => "tsx",
            Self::Json => "json",
            Self::Toml => "toml",
            Self::Yaml => "yaml",
            Self::Bash => "sh",
            Self::C => "c",
            Self::Cpp => "cpp",
            Self::Go => "go",
            Self::Java => "java",
            Self::Lua => "lua",
            Self::Html => "html",
            Self::Css => "css",
            Self::Xml => "xml",
        }
    }

    #[must_use]
    pub(crate) const fn line_comment(self) -> Option<&'static str> {
        match self {
            Self::Rust
            | Self::JavaScript
            | Self::TypeScript
            | Self::Tsx
            | Self::C
            | Self::Cpp
            | Self::Go
            | Self::Java
            | Self::Json => Some("//"),
            Self::Python | Self::Toml | Self::Yaml | Self::Bash => Some("#"),
            Self::Lua => Some("--"),
            Self::Plain | Self::Markdown | Self::Html | Self::Css | Self::Xml => None,
        }
    }

    #[must_use]
    pub(crate) const fn block_comment(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::Markdown | Self::Html | Self::Xml => Some(("<!--", "-->")),
            Self::Css | Self::C | Self::Cpp | Self::Rust | Self::JavaScript | Self::TypeScript | Self::Tsx => {
                Some(("/*", "*/"))
            }
            Self::Go | Self::Java => Some(("/*", "*/")),
            Self::Lua => Some(("--[[", "]]")),
            Self::Plain | Self::Python | Self::Json | Self::Toml | Self::Yaml | Self::Bash => None,
        }
    }

    #[must_use]
    pub(crate) fn grammar(self) -> Option<tree_sitter::Language> {
        let function = match self {
            Self::Plain => return None,
            Self::Markdown => tree_sitter_md::LANGUAGE,
            Self::Rust => tree_sitter_rust::LANGUAGE,
            Self::Python => tree_sitter_python::LANGUAGE,
            Self::JavaScript => tree_sitter_javascript::LANGUAGE,
            Self::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT,
            Self::Tsx => tree_sitter_typescript::LANGUAGE_TSX,
            Self::Json => tree_sitter_json::LANGUAGE,
            Self::Toml => tree_sitter_toml_ng::LANGUAGE,
            Self::Yaml => tree_sitter_yaml::LANGUAGE,
            Self::Bash => tree_sitter_bash::LANGUAGE,
            Self::C => tree_sitter_c::LANGUAGE,
            Self::Cpp => tree_sitter_cpp::LANGUAGE,
            Self::Go => tree_sitter_go::LANGUAGE,
            Self::Java => tree_sitter_java::LANGUAGE,
            Self::Lua => tree_sitter_lua::LANGUAGE,
            Self::Html => tree_sitter_html::LANGUAGE,
            Self::Css => tree_sitter_css::LANGUAGE,
            Self::Xml => tree_sitter_xml::LANGUAGE_XML,
        };
        Some(function.into())
    }

    pub(super) fn queries(self) -> (String, String) {
        let pair = |highlights: &[&str], injections: &str| (highlights.concat(), injections.to_string());
        match self {
            Self::Plain => (String::new(), String::new()),
            Self::Markdown => (
                tree_sitter_md::HIGHLIGHT_QUERY_BLOCK.replace("  (fenced_code_block)\n", ""),
                tree_sitter_md::INJECTION_QUERY_BLOCK
                    .replace(
                        "(#set! injection.language \"markdown_inline\"))",
                        "(#set! injection.language \"markdown_inline\")\n  (#set! injection.include-children))",
                    )
                    .replace(
                        "(code_fence_content) @injection.content)",
                        "(code_fence_content) @injection.content\n  (#set! injection.include-children))",
                    ),
            ),
            Self::Rust => pair(&[tree_sitter_rust::HIGHLIGHTS_QUERY], tree_sitter_rust::INJECTIONS_QUERY),
            Self::Python => pair(&[tree_sitter_python::HIGHLIGHTS_QUERY], ""),
            Self::JavaScript => pair(
                &[tree_sitter_javascript::JSX_HIGHLIGHT_QUERY, tree_sitter_javascript::HIGHLIGHT_QUERY],
                tree_sitter_javascript::INJECTIONS_QUERY,
            ),
            Self::TypeScript => pair(
                &[tree_sitter_typescript::HIGHLIGHTS_QUERY, tree_sitter_javascript::HIGHLIGHT_QUERY],
                tree_sitter_javascript::INJECTIONS_QUERY,
            ),
            Self::Tsx => pair(
                &[
                    tree_sitter_typescript::HIGHLIGHTS_QUERY,
                    tree_sitter_javascript::JSX_HIGHLIGHT_QUERY,
                    tree_sitter_javascript::HIGHLIGHT_QUERY,
                ],
                tree_sitter_javascript::INJECTIONS_QUERY,
            ),
            Self::Json => pair(&[tree_sitter_json::HIGHLIGHTS_QUERY], ""),
            Self::Toml => pair(&[tree_sitter_toml_ng::HIGHLIGHTS_QUERY], ""),
            Self::Yaml => pair(&[tree_sitter_yaml::HIGHLIGHTS_QUERY], ""),
            Self::Bash => pair(&[tree_sitter_bash::HIGHLIGHT_QUERY], ""),
            Self::C => pair(&[tree_sitter_c::HIGHLIGHT_QUERY], ""),
            Self::Cpp => pair(&[tree_sitter_cpp::HIGHLIGHT_QUERY, tree_sitter_c::HIGHLIGHT_QUERY], ""),
            Self::Go => pair(&[tree_sitter_go::HIGHLIGHTS_QUERY], ""),
            Self::Java => pair(&[tree_sitter_java::HIGHLIGHTS_QUERY], ""),
            Self::Lua => pair(&[tree_sitter_lua::HIGHLIGHTS_QUERY], tree_sitter_lua::INJECTIONS_QUERY),
            Self::Html => pair(&[tree_sitter_html::HIGHLIGHTS_QUERY], tree_sitter_html::INJECTIONS_QUERY),
            Self::Css => pair(&[tree_sitter_css::HIGHLIGHTS_QUERY], ""),
            Self::Xml => pair(&[tree_sitter_xml::XML_HIGHLIGHT_QUERY], ""),
        }
    }
}
