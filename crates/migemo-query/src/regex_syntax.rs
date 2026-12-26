use crate::trie::{EdgeKey, Trie};

/// 正規表現の記法
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegexSyntax {
    /// Rustの`regex` crateや、`u`か`v`フラグを付けたJavaScriptなど、Perlに近い記法
    Perl,
    /// Vimの`magic`が有効なときの記法
    Vim,
    /// Emacs Lispの記法
    Emacs,
}

impl RegexSyntax {
    pub(crate) fn never_matches(self) -> &'static str {
        match self {
            Self::Perl => r"[^\s\S]",
            Self::Vim => r"\_.\@!\_.",
            Self::Emacs => r"\`a\`",
        }
    }

    /// trieに登録した単語に一致する正規表現を書き出す
    pub(crate) fn write(self, trie: &Trie, longest: bool, pattern: &mut String) {
        Writer {
            syntax: self,
            trie,
            longest,
            edges: trie.sorted_edges(),
        }
        .write_children(0, pattern);
    }

    fn group_start(self) -> &'static str {
        match self {
            Self::Perl => "(?:",
            Self::Vim => r"\%(",
            Self::Emacs => r"\(?:",
        }
    }

    fn group_end(self) -> &'static str {
        match self {
            Self::Perl => ")",
            Self::Vim | Self::Emacs => r"\)",
        }
    }

    fn or(self) -> &'static str {
        match self {
            Self::Perl => "|",
            Self::Vim | Self::Emacs => r"\|",
        }
    }

    fn push_literal(self, pattern: &mut String, c: char) {
        // VimとEmacsでは、「\(」のように\を付けると特別な意味になる記号がある
        let special = match self {
            Self::Perl => r"\^$.*+?()[]{}|",
            Self::Vim => r"\^$.*[~",
            Self::Emacs => r"\^$.*+?[",
        };
        // ほとんどの文字はASCIIではないので、記号の一覧を調べる前に除く
        if c.is_ascii() && special.contains(c) {
            pattern.push('\\');
        }
        pattern.push(c);
    }
}

struct Writer<'a> {
    syntax: RegexSyntax,
    trie: &'a Trie,
    longest: bool,
    edges: Vec<(EdgeKey, u32)>,
}

impl Writer<'_> {
    fn children(&self, node: u32) -> &[(EdgeKey, u32)] {
        let start = self.edges.partition_point(|&(key, _)| key.parent() < node);
        let len = self.edges[start..].partition_point(|&(key, _)| key.parent() == node);
        &self.edges[start..start + len]
    }

    /// nodeに続く部分を書き出す
    fn write_children(&self, mut node: u32, pattern: &mut String) {
        // 検索語が長いと枝分かれのない部分も長くなるので、再帰せずに進める
        while let &[(key, child)] = self.children(node)
            && !self.trie.is_end(node)
        {
            self.syntax.push_literal(pattern, key.char());
            node = child;
        }
        let children = self.children(node);
        if children.is_empty() {
            return;
        }
        let (leaves, branches): (Vec<_>, Vec<_>) = children.iter().partition(|&&(key, child)| {
            // 文字クラスの中で特別な意味を持つ記号は、処理系ごとに違うので含めない
            self.children(child).is_empty() && !key.char().is_ascii_punctuation()
        });
        let is_class = leaves.len() > 1 && branches.is_empty() && !self.trie.is_end(node);
        if !is_class {
            pattern.push_str(self.syntax.group_start());
        }
        // ここで終わる単語もあれば、続きがない場合も空の選択肢として加える。先に書いたほうが優先される
        let is_end = self.trie.is_end(node);
        if is_end && !self.longest {
            pattern.push_str(self.syntax.or());
        }
        if leaves.len() > 1 {
            pattern.push('[');
        }
        pattern.extend(leaves.iter().map(|&&(key, _)| key.char()));
        if leaves.len() > 1 {
            pattern.push(']');
        }
        for (i, &&(key, child)) in branches.iter().enumerate() {
            if i > 0 || !leaves.is_empty() {
                pattern.push_str(self.syntax.or());
            }
            self.syntax.push_literal(pattern, key.char());
            self.write_children(child, pattern);
        }
        if is_end && self.longest {
            pattern.push_str(self.syntax.or());
        }
        if !is_class {
            pattern.push_str(self.syntax.group_end());
        }
    }
}
