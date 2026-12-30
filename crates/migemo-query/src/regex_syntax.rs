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
        let edges = trie.sorted_edges();
        pattern.reserve(edges.len() * 3);
        let mut offsets = vec![0; trie.node_count() + 1];
        for (key, _) in &edges {
            offsets[key.parent() as usize + 1] += 1;
        }
        for node in 0..trie.node_count() {
            offsets[node + 1] += offsets[node];
        }
        Writer {
            syntax: self,
            trie,
            longest,
            edges,
            offsets,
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
    offsets: Vec<usize>,
}

impl Writer<'_> {
    fn children(&self, node: u32) -> &[(EdgeKey, u32)] {
        let index = node as usize;
        &self.edges[self.offsets[index]..self.offsets[index + 1]]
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
        let is_leaf = |&&(key, child): &&(EdgeKey, u32)| {
            // 文字クラスの中で特別な意味を持つ記号は、処理系ごとに違うので含めない
            self.children(child).is_empty() && !key.char().is_ascii_punctuation()
        };
        let leaves = children.iter().filter(is_leaf);
        let leaf_count = leaves.clone().count();
        let is_class = leaf_count > 1 && leaf_count == children.len() && !self.trie.is_end(node);
        if !is_class {
            pattern.push_str(self.syntax.group_start());
        }
        // ここで終わる単語もあれば、続きがない場合も空の選択肢として加える。先に書いたほうが優先される
        let is_end = self.trie.is_end(node);
        if is_end && !self.longest {
            pattern.push_str(self.syntax.or());
        }
        if leaf_count > 1 {
            pattern.push('[');
        }
        pattern.extend(leaves.map(|&(key, _)| key.char()));
        if leaf_count > 1 {
            pattern.push(']');
        }
        for (i, &(key, child)) in children.iter().filter(|edge| !is_leaf(edge)).enumerate() {
            if i > 0 || leaf_count > 0 {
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
