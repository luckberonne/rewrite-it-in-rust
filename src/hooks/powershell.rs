//! A PowerShell command line written as the shell line that does the same, for the rules of
//! `shell.rs` to read. It is not a translation to run: the cmdlets and aliases that write, move or
//! delete become the word of `sh` that is judged like them (`Set-Content` is `tee`), and the rest
//! keeps its words. A path built from a variable or a script file gets past it, as in `shell.rs`.

/// What is in front of the command that a statement runs.
const KEYWORDS: &[&str] = &[
    "if", "elseif", "else", "while", "until", "do", "for", "foreach", "try", "catch", "finally",
    "return", "switch", "process", "begin", "end", ".", "!",
];
/// Programs whose arguments are code, where a `\` is not part of a path.
const RUN_TEXT: &[&str] = &[
    "sh", "bash", "zsh", "dash", "python", "python3", "py", "node", "perl", "ruby", "php",
];

#[derive(Debug, Default, Clone)]
struct Word {
    text: String,
    quoted: bool,
    /// After a comma: one more value of the argument before it.
    joined: bool,
}

#[derive(Debug, Default, Clone)]
struct Statement {
    words: Vec<Word>,
    redirects: Vec<String>,
    /// The commands in parentheses and in the `$(…)` of a text: they run first.
    subs: Vec<Vec<Statement>>,
    /// What comes before it: `;`, `|`, `&&`, `||`, `{` and `}`.
    before: Vec<char>,
}

/// Files that one statement hands to the next. Each `gci` of a `gci` makes the list longer.
const FILES: usize = 64;

/// Parentheses in parentheses that are followed. Nobody writes that many.
const DEPTH: usize = 40;

#[derive(Default)]
struct Lexer {
    chars: Vec<char>,
    at: usize,
    out: Vec<Statement>,
    cur: Statement,
    word: Word,
    started: bool,
    comma: bool,
    written: bool,
    between: Vec<char>,
    /// Parentheses that are open around this.
    depth: usize,
}

impl Lexer {
    fn peek(&self, n: usize) -> Option<char> {
        self.chars.get(self.at + n).copied()
    }

    fn push(&mut self, c: char) {
        self.word.text.push(c);
        self.started = true;
    }

    fn end_word(&mut self) {
        if !std::mem::take(&mut self.started) {
            return;
        }
        let mut word = std::mem::take(&mut self.word);
        word.joined = std::mem::take(&mut self.comma);
        if std::mem::take(&mut self.written) {
            self.cur.redirects.push(word.text);
        } else {
            self.cur.words.push(word);
        }
    }

    fn end_statement(&mut self) {
        self.end_word();
        self.comma = false;
        self.written = false;
        let mut done = std::mem::take(&mut self.cur);
        if !(done.words.is_empty() && done.redirects.is_empty() && done.subs.is_empty()) {
            done.before = std::mem::take(&mut self.between);
            self.out.push(done);
        }
    }

    fn operator(&mut self, sign: char, len: usize) {
        self.at += len;
        self.end_statement();
        self.between.push(sign);
    }

    fn step(&mut self) {
        let c = self.chars[self.at];
        match c {
            '`' => {
                self.at += 1;
                match self.peek(0) {
                    Some('\r') if self.peek(1) == Some('\n') => self.at += 2,
                    Some('\n') => self.at += 1,
                    Some(c) => {
                        self.at += 1;
                        self.push(c);
                    }
                    None => {}
                }
            }
            '\'' => self.single(),
            '"' => self.double(),
            '@' if !self.started && matches!(self.peek(1), Some('\'' | '"')) => self.here(),
            // `@(…)` and `$(…)` hold commands.
            '@' | '$' if !self.started && self.peek(1) == Some('(') => self.at += 1,
            '$' if self.peek(1) == Some('{') => {
                while let Some(c) = self.peek(0) {
                    self.at += 1;
                    self.push(c);
                    if c == '}' {
                        break;
                    }
                }
            }
            '<' if self.peek(1) == Some('#') => {
                self.at += 2;
                while self.at < self.chars.len()
                    && !(self.peek(0) == Some('#') && self.peek(1) == Some('>'))
                {
                    self.at += 1;
                }
                self.at += 2;
            }
            '#' if !self.started => {
                while self.peek(0).is_some_and(|c| c != '\n') {
                    self.at += 1;
                }
            }
            '\n' => {
                self.at += 1;
                self.end_statement();
                // After an operator the line goes on.
                if !matches!(self.between.last(), Some('|' | '&' | 'o')) {
                    self.between.push(';');
                }
            }
            ';' => self.operator(';', 1),
            '|' if self.peek(1) == Some('|') => self.operator('o', 2),
            '|' => self.operator('|', 1),
            '&' if self.peek(1) == Some('&') => self.operator('&', 2),
            // `& program` runs it, and `program &` runs it apart.
            '&' => self.operator(';', 1),
            '(' if self.depth < DEPTH => self.parentheses(),
            '(' => self.at += 1,
            ')' => self.operator(';', 1),
            '{' | '}' => self.operator(c, 1),
            // The dashes of a word processor begin an option too.
            '\u{2013}'..='\u{2015}' if !self.started => {
                self.at += 1;
                self.push('-');
            }
            ',' => {
                self.at += 1;
                self.end_word();
                self.comma = true;
            }
            '>' => {
                // `2>`, `*>`: the stream is no argument.
                if self.word.text == "*" || self.word.text.chars().all(|c| c.is_ascii_digit()) {
                    self.word = Word::default();
                    self.started = false;
                }
                self.end_word();
                while self.peek(0) == Some('>') {
                    self.at += 1;
                }
                if self.peek(0) == Some('&') {
                    self.at += 2;
                } else {
                    self.written = true;
                }
            }
            // `$out=git stash`: the command starts right after the sign.
            '=' if self.cur.words.is_empty()
                && !self.word.quoted
                && self.word.text.starts_with('$') =>
            {
                self.at += 1;
                self.end_word();
                self.push('=');
                self.end_word();
            }
            c if c.is_whitespace() => {
                self.at += 1;
                self.end_word();
            }
            c => {
                self.at += 1;
                self.push(c);
            }
        }
    }

    /// `(…)`: its commands run first, and what they give is one argument. After a name without a
    /// space it is a call: `[IO.File]::Delete(…)`, `$_.Delete()`, `$text.Replace(…)`.
    fn parentheses(&mut self) {
        self.at += 1;
        let mut inner = Lexer {
            chars: std::mem::take(&mut self.chars),
            at: self.at,
            depth: self.depth + 1,
            ..Lexer::default()
        };
        while inner.at < inner.chars.len() && inner.chars[inner.at] != ')' {
            inner.step();
        }
        inner.end_statement();
        self.at = (inner.at + 1).min(inner.chars.len());
        self.chars = inner.chars;
        let inside = inner.out;
        if self.started && self.word.text.contains("]::") {
            self.end_word();
            let words = inside.iter().flat_map(|s| s.words.clone());
            self.cur
                .words
                .extend(words.map(|w| Word { joined: false, ..w }));
        } else if self.started {
            self.word.text.push_str("()");
        } else {
            let given = inside
                .iter()
                .rev()
                .map(|s| gives(&s.words))
                .find(|g| !g.is_empty());
            let given = given.unwrap_or_default();
            if self.peek(0) == Some('.') && self.method(&given) {
                self.cur.subs.push(inside);
                return;
            }
            // Something is there, and it is not known what.
            let given = if given.is_empty() {
                vec!["$()".to_string()]
            } else {
                given
            };
            let first = std::mem::take(&mut self.comma);
            for (i, text) in given.into_iter().enumerate() {
                self.cur.words.push(Word {
                    text,
                    quoted: true,
                    joined: first || i > 0,
                });
            }
        }
        self.cur.subs.push(inside);
    }

    /// `.Delete()` or `.CopyTo('x')` right after parentheses that give `files`.
    fn method(&mut self, files: &[String]) -> bool {
        let rest = &self.chars[self.at + 1..];
        let name: String = rest.iter().take_while(|c| c.is_alphanumeric()).collect();
        let verb = match name.to_lowercase().as_str() {
            "delete" | "moveto" => "Remove-Item",
            "copyto" => "Copy-Item",
            _ => return false,
        };
        self.at += 1 + name.chars().count();
        let word = |text: &String| Word {
            text: text.clone(),
            quoted: true,
            joined: false,
        };
        self.cur.words.push(Word {
            text: verb.into(),
            ..Word::default()
        });
        self.cur.words.extend(files.iter().map(word));
        if verb == "Remove-Item" && self.peek(0) == Some('(') {
            self.at += 1;
            while self.peek(0).is_some_and(|c| c != ')') {
                self.at += 1;
            }
            self.at += 1;
        }
        true
    }

    fn single(&mut self) {
        self.at += 1;
        self.started = true;
        self.word.quoted = true;
        while let Some(c) = self.peek(0) {
            self.at += 1;
            if c == '\'' {
                if self.peek(0) != Some('\'') {
                    break;
                }
                self.at += 1;
            }
            self.word.text.push(c);
        }
    }

    fn double(&mut self) {
        self.at += 1;
        self.started = true;
        self.word.quoted = true;
        while let Some(c) = self.peek(0) {
            self.at += 1;
            match c {
                '"' if self.peek(0) == Some('"') => {
                    self.at += 1;
                    self.word.text.push('"');
                }
                '"' => break,
                '`' => {
                    let escaped = self.peek(0).unwrap_or(' ');
                    self.at += 1;
                    self.word.text.push(match escaped {
                        'n' | 'r' | 't' | '0' => ' ',
                        c => c,
                    });
                }
                '$' if self.peek(0) == Some('(') => {
                    self.at += 1;
                    let mut depth = 1;
                    let mut inner = String::new();
                    while let Some(c) = self.peek(0) {
                        self.at += 1;
                        match c {
                            '(' => depth += 1,
                            ')' => depth -= 1,
                            _ => {}
                        }
                        if depth == 0 {
                            break;
                        }
                        inner.push(c);
                    }
                    if self.depth < DEPTH {
                        self.cur.subs.push(parse(&inner, self.depth + 1));
                    }
                    self.word.text.push('$');
                }
                c => self.word.text.push(c),
            }
        }
    }

    /// `@'`, lines, `'@`: a text.
    fn here(&mut self) {
        let quote = self.chars[self.at + 1];
        self.at += 2;
        self.word.quoted = true;
        self.started = true;
        while let Some(c) = self.peek(0) {
            if c == '\n' && self.peek(1) == Some(quote) && self.peek(2) == Some('@') {
                self.at += 3;
                return;
            }
            self.at += 1;
            self.word.text.push(c);
        }
    }
}

fn parse(src: &str, depth: usize) -> Vec<Statement> {
    let mut lexer = Lexer {
        depth,
        chars: src
            .chars()
            // PowerShell takes the quotes of a word processor for its own.
            .map(|c| match c {
                '\u{2018}'..='\u{201B}' => '\'',
                '\u{201C}'..='\u{201E}' => '"',
                c => c,
            })
            .collect(),
        ..Lexer::default()
    };
    while lexer.at < lexer.chars.len() {
        lexer.step();
    }
    lexer.end_statement();
    lexer.out
}

/// The arguments of a cmdlet, by what they say.
#[derive(Default)]
struct Args {
    /// `-Path a,b`, or the arguments without a name: one list for each.
    path: Vec<String>,
    free: Vec<Vec<String>>,
    to: Option<String>,
    name: Option<String>,
    filter: Vec<String>,
    recurse: bool,
    /// `-ItemType Directory`: nothing is written over.
    folder: bool,
}

/// Parameters whose value names no file that is written.
const VALUES: &[&str] = &[
    "value",
    "inputobject",
    "encoding",
    "exclude",
    "target",
    "erroraction",
    "ea",
    "warningaction",
    "delimiter",
    "stream",
    "width",
    "credential",
    "uri",
    "method",
    "headers",
    "body",
];

impl Args {
    fn of(words: &[Word]) -> Args {
        let mut groups: Vec<(Vec<String>, bool)> = Vec::new();
        for w in words {
            match groups.last_mut().filter(|_| w.joined) {
                Some((values, _)) => values.push(w.text.replace('\\', "/")),
                None => groups.push((
                    vec![w.text.replace('\\', "/")],
                    !w.quoted
                        && w.text.starts_with('-')
                        && w.text[1..].starts_with(|c: char| c.is_ascii_alphabetic()),
                )),
            }
        }
        let mut args = Args::default();
        let mut groups = groups.into_iter().peekable();
        while let Some((mut values, option)) = groups.next() {
            if !option {
                args.free.push(values);
                continue;
            }
            let first = values.remove(0)[1..].to_string();
            let (key, own) = match first.split_once(':') {
                Some((key, value)) => (key.to_lowercase(), Some(value.to_string())),
                None => (first.to_lowercase(), None),
            };
            // A name may be cut where no other starts like it.
            let is = |full: &str, least: usize| key.len() >= least && full.starts_with(&key);
            let mut value = || match own.clone() {
                Some(v) if !v.is_empty() => [vec![v], values.clone()].concat(),
                _ => groups
                    .next_if(|(_, option)| !option)
                    .map(|(v, _)| v)
                    .unwrap_or_default(),
            };
            if is("path", 2)
                || is("literalpath", 1)
                || is("filepath", 5)
                || is("pspath", 2)
                || key == "lp"
            {
                args.path.extend(value());
            } else if is("destination", 1) || is("newname", 2) || is("outfile", 4) {
                args.to = value().into_iter().next();
            } else if is("name", 2) {
                args.name = value().into_iter().next();
            } else if is("filter", 3) || is("include", 3) {
                args.filter.extend(value());
            } else if is("itemtype", 2) || is("type", 2) {
                let kind = value().concat().to_lowercase();
                args.folder = kind.starts_with('d');
            } else if is("recurse", 1) {
                args.recurse = true;
            } else if VALUES.iter().any(|v| is(v, 2)) {
                value();
            }
        }
        args
    }

    /// What it works on: `-Path`, or else the first argument without a name.
    fn targets(&mut self) -> Vec<String> {
        if self.path.is_empty() && !self.free.is_empty() {
            self.path = self.free.remove(0);
        }
        std::mem::take(&mut self.path)
    }
}

/// The program or cmdlet a statement runs, without what is in front of it.
fn command(words: &[Word]) -> &[Word] {
    let mut rest = words;
    loop {
        rest = match rest {
            [var, sign, tail @ ..]
                if var.text.starts_with(['$', '[']) && !var.quoted && sign.text.ends_with('=') =>
            {
                tail
            }
            [first, tail @ ..]
                if !first.quoted && KEYWORDS.contains(&first.text.to_lowercase().as_str()) =>
            {
                tail
            }
            _ => return rest,
        };
    }
}

fn name(word: &Word) -> String {
    let text = word.text.to_lowercase().replace('\\', "/");
    let last = text.rsplit('/').next().unwrap_or(&text);
    last.strip_suffix(".exe").unwrap_or(last).to_string()
}

/// The files that a statement hands to the next one: what `Get-Item` or `Get-ChildItem` lists, or
/// the texts it is made of.
fn gives(words: &[Word]) -> Vec<String> {
    let mut files = listed(words);
    // What parentheses give when it is not known.
    files.retain(|f| f != "$()");
    files.truncate(FILES);
    files
}

fn listed(words: &[Word]) -> Vec<String> {
    let words = command(words);
    let Some(first) = words.first() else {
        return Vec::new();
    };
    let mut args = Args::of(&words[1..]);
    match name(first).as_str() {
        "get-childitem" | "gci" | "ls" | "dir" => {
            let given = args.targets();
            let deep = if args.recurse { "**/" } else { "" };
            let inside = |filter: &str| match given.as_slice() {
                [] => vec![format!("{deep}{filter}")],
                some => some
                    .iter()
                    .map(|dir| format!("{dir}/{deep}{filter}"))
                    .collect(),
            };
            let files: Vec<String> = match args.filter.as_slice() {
                [] => inside("*"),
                some => some.iter().flat_map(|f| inside(f)).collect(),
            };
            // Without a filter it is all that is in the folder: the folder stands for it too.
            let folders = match given.as_slice() {
                _ if !args.filter.is_empty() => Vec::new(),
                [] if args.recurse => vec![".".to_string()],
                some => some.to_vec(),
            };
            [folders, files].concat()
        }
        "get-item" | "gi" | "resolve-path" | "rvpa" => args.targets(),
        "join-path" => {
            let parts = [args.path, args.free.concat()].concat();
            vec![parts.join("/")]
        }
        _ if first.quoted => texts(words, true),
        _ => Vec::new(),
    }
}

/// `$_`, or the path of it: what the pipe gives.
fn piped(name: &str) -> bool {
    let name = name.to_lowercase().replace("$psitem", "$_");
    matches!(
        name.as_str(),
        "$_" | "$_.fullname" | "$_.name" | "$_.path" | "$_.pspath"
    )
}

/// The words of `sh` that are judged as this statement is. `from` are the files that the pipe hands
/// it, and `item` those that `$_` may be.
fn as_words(words: &[Word], from: &[String], item: &[String]) -> Vec<Vec<String>> {
    let words = command(words);
    let Some(first) = words.first() else {
        return Vec::new();
    };
    let rest = &words[1..];
    let mut args = Args::of(rest);
    let on = |given: Vec<String>| -> Vec<String> {
        if given.is_empty() {
            from.to_vec()
        } else if given.iter().any(|n| piped(n)) {
            [given, item.to_vec()].concat()
        } else {
            given
        }
    };
    let run = |verb: &str, names: Vec<String>| {
        if names.is_empty() {
            Vec::new()
        } else {
            vec![[vec![verb.to_string()], names].concat()]
        }
    };
    let command = name(first);
    if let Some((_, method)) = command.split_once("]::") {
        let names = texts(rest, true);
        let first = names.iter().take(1).cloned().collect();
        return match method {
            m if m.starts_with("delete") => run("rm", first),
            m if m.starts_with("move") || m.starts_with("replace") => run("rm", names),
            m if m.starts_with("copy") => run("cp", names),
            m if ["write", "append", "create", "openwrite", "set"]
                .iter()
                .any(|w| m.starts_with(w)) =>
            {
                run("tee", first)
            }
            _ => Vec::new(),
        };
    }
    if let Some((_, method)) = command.split_once("$_.") {
        return match method {
            "delete()" | "moveto()" => run("rm", item.to_vec()),
            _ => Vec::new(),
        };
    }
    match command.as_str() {
        // The commands of `cmd` take several.
        "remove-item" | "ri" | "rm" | "rmdir" | "rd" | "del" | "erase" => {
            let given = [args.path, args.free.concat()].concat();
            run("rm", on(given))
        }
        "move-item" | "mi" | "mv" | "move" | "copy-item" | "cpi" | "cp" | "copy" | "xcopy" => {
            args.free.retain(|v| !v.iter().all(|n| is_switch(n)));
            let given = on(args.targets());
            let free = args
                .free
                .into_iter()
                .next()
                .and_then(|v| v.into_iter().next());
            let to = args.to.or(free).unwrap_or_else(|| ".".into());
            let moves = command.starts_with('m');
            run(if moves { "mv" } else { "cp" }, [given, vec![to]].concat())
        }
        "rename-item" | "rni" | "ren" | "rename" => {
            let given = on(args.targets());
            let free = args
                .free
                .into_iter()
                .next()
                .and_then(|v| v.into_iter().next());
            let to = args.to.or(free).unwrap_or_default().replace('\\', "/");
            given
                .into_iter()
                .map(|n| {
                    let n = n.replace('\\', "/");
                    let to = match n.rsplit_once('/') {
                        Some((dir, _)) => format!("{dir}/{to}"),
                        None => to.clone(),
                    };
                    vec!["mv".into(), n, to]
                })
                .collect()
        }
        "set-content" | "sc" | "add-content" | "ac" | "clear-content" | "clc" | "out-file"
        | "tee-object" | "tee" | "export-csv" | "epcsv" | "export-clixml" | "clear-item"
        | "cli" | "set-item" | "si" | "set-itemproperty" | "sp" | "new-item" | "ni" => {
            if args.folder {
                return Vec::new();
            }
            let mut given = args.targets();
            if let Some(name) = &args.name {
                given = match given.as_slice() {
                    [] => vec![name.clone()],
                    dirs => dirs.iter().map(|dir| format!("{dir}/{name}")).collect(),
                };
            }
            // What the pipe gives these is most often the text, and not the file.
            if given.iter().any(|n| piped(n)) {
                given.extend(item.to_vec());
            }
            run("tee", given)
        }
        "invoke-webrequest" | "iwr" | "invoke-restmethod" | "irm" | "wget" => {
            run("tee", args.to.into_iter().collect())
        }
        "set-location" | "sl" | "cd" | "chdir" => run_in("cd", args),
        "push-location" | "pushd" => run_in("pushd", args),
        "pop-location" | "popd" => vec![vec!["popd".into()]],
        "write-output" | "write-host" | "write" | "echo" => {
            vec![[vec!["echo".into()], texts(rest, true)].concat()]
        }
        "get-content" | "gc" | "type" | "cat" => {
            vec![[vec!["cat".into()], texts(rest, true)].concat()]
        }
        "select-string" | "sls" => vec![[vec!["grep".into()], texts(rest, true)].concat()],
        // Its text is a command again.
        "invoke-expression" | "iex" => {
            let named = |w: &&Word| w.quoted || !w.text.starts_with('-');
            let mut text = texts(rest, false);
            if rest.first().is_some_and(|w| !named(&w)) {
                text.remove(0);
            }
            if text.is_empty() {
                text = from.to_vec();
            }
            let text = text.join(" ");
            run("pwsh", vec!["-c".into(), text])
        }
        "start-process" | "saps" | "start" => {
            let words = rest.iter().filter(|w| {
                let key = w.text.to_lowercase();
                w.quoted || !["-filepath", "-argumentlist", "-args"].contains(&key.as_str())
            });
            let split = words.flat_map(|w| w.text.split_whitespace().map(str::to_string));
            vec![split.map(|w| w.replace('\\', "/")).collect()]
        }
        other => {
            let paths = !RUN_TEXT.contains(&other);
            vec![[vec![other.to_string()], texts(rest, paths)].concat()]
        }
    }
}

/// `/y` of `copy` and `move` in `cmd`.
fn is_switch(name: &str) -> bool {
    matches!(
        name.to_lowercase().as_str(),
        "/y" | "/-y" | "/q" | "/s" | "/e" | "/i" | "/h" | "/v" | "/z"
    )
}

fn run_in(verb: &str, mut args: Args) -> Vec<Vec<String>> {
    let to = args.targets().into_iter().take(1);
    vec![std::iter::once(verb.to_string()).chain(to).collect()]
}

fn texts(words: &[Word], paths: bool) -> Vec<String> {
    let text = |w: &Word| match paths {
        true => w.text.replace('\\', "/"),
        false => w.text.clone(),
    };
    words.iter().map(text).collect()
}

fn quoted(text: &str) -> String {
    // Its variables have no case, and `resolve` knows this one in capitals.
    let text = match text.get(..5) {
        Some(start) if start.eq_ignore_ascii_case("$pwd/") => format!("$PWD/{}", &text[5..]),
        _ => text.to_string(),
    };
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// The line for `shell.rs`.
pub(super) fn as_sh(src: &str) -> String {
    let mut out = String::new();
    write(&parse(src, 0), &mut out);
    out
}

fn write(statements: &[Statement], out: &mut String) {
    // What each pipe carries so far, one for each block that is open.
    let mut carried: Vec<Vec<String>> = vec![Vec::new()];
    // The files of `$_` in each of those blocks: what was piped to it, or those of the one around.
    let mut items: Vec<Vec<String>> = vec![Vec::new()];
    for s in statements {
        for sign in &s.before {
            match sign {
                '{' => {
                    out.push_str(" ; { ;");
                    let given = carried.last().cloned().unwrap_or_default();
                    items.push(match given.is_empty() {
                        true => items.last().cloned().unwrap_or_default(),
                        false => given.clone(),
                    });
                    carried.push(given);
                }
                '}' => {
                    out.push_str(" ; } ;");
                    if carried.len() > 1 {
                        carried.pop();
                        items.pop();
                    }
                }
                '|' => out.push_str(" | "),
                '&' => out.push_str(" && "),
                'o' => out.push_str(" || "),
                _ => out.push_str(" ; "),
            }
        }
        // A new statement: nothing is piped to it.
        if s.before.iter().any(|c| matches!(c, ';' | '&' | 'o'))
            && let Some(last) = carried.last_mut()
        {
            last.clear();
        }
        for sub in &s.subs {
            write(sub, out);
            out.push_str(" ; ");
        }
        let from = carried.last().cloned().unwrap_or_default();
        let mut item = [items.last().cloned().unwrap_or_default(), from.clone()].concat();
        item.sort();
        item.dedup();
        let commands: Vec<String> = as_words(&s.words, &from, &item)
            .iter()
            .map(|words| {
                words
                    .iter()
                    .map(|w| quoted(w))
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect();
        out.push_str(&commands.join(" ; "));
        for to in &s.redirects {
            out.push_str(&format!(" > {}", quoted(&to.replace('\\', "/"))));
        }
        let gives = gives(&s.words);
        if !gives.is_empty()
            && let Some(last) = carried.last_mut()
        {
            *last = gives;
        }
    }
}

/// What `pwsh -Command …`, `powershell …` or `cmd /c …` is told to run, as a line of `sh`.
pub(super) fn shell_text(words: &[String]) -> Option<String> {
    let named = |w: &String| {
        name(&Word {
            text: w.clone(),
            ..Word::default()
        })
    };
    let at = words
        .iter()
        .position(|w| matches!(named(w).as_str(), "pwsh" | "powershell" | "cmd"))?;
    let program = named(&words[at]);
    let rest = &words[at + 1..];
    let low: Vec<String> = rest.iter().map(|w| w.to_lowercase()).collect();
    if program == "cmd" {
        let c = low
            .iter()
            .position(|w| matches!(w.as_str(), "/c" | "/k" | "//c" | "//k"))?;
        return Some(as_sh(&rest[c + 1..].join(" ")));
    }
    if let Some(c) = low
        .iter()
        .position(|w| w.len() > 1 && "-command".starts_with(w.as_str()))
    {
        return Some(as_sh(&rest[c + 1..].join(" ")));
    }
    // With no name, the text is the command for `powershell` and a file for `pwsh`.
    let other = low
        .iter()
        .any(|w| w.starts_with("-f") || w.starts_with("-e") && !w.starts_with("-ex"));
    (program == "powershell" && at == 0 && !other).then(|| {
        let text = rest.iter().filter(|w| !w.starts_with('-'));
        as_sh(&text.cloned().collect::<Vec<_>>().join(" "))
    })
}

#[cfg(test)]
mod tests {
    use super::as_sh;

    /// The commands of the line, without quotes.
    fn read(src: &str) -> Vec<String> {
        super::super::words::parse(&as_sh(src))
            .iter()
            .map(|c| [c.words.clone(), c.redirects.clone()].concat().join(" "))
            .filter(|c| c != "{" && c != "}")
            .collect()
    }

    #[test]
    fn the_cmdlets_that_write_become_the_words_that_are_judged() {
        for (src, sh) in [
            (
                r"Set-Content -Path .\riir.toml -Value 'x y'",
                "tee ./riir.toml",
            ),
            (
                "Set-Content -Encoding utf8 riir.toml hello",
                "tee riir.toml",
            ),
            ("'x' | Out-File riir.toml", "tee riir.toml"),
            ("ni -Path corpus -Name a.txt -Force", "tee corpus/a.txt"),
            (
                "Remove-Item -Recurse -Force corpus,legacy",
                "rm corpus legacy",
            ),
            ("REMOVE-ITEM riir.toml", "rm riir.toml"),
            ("del /q riir.toml", "rm /q riir.toml"),
            ("Copy-Item x riir.toml", "cp x riir.toml"),
            ("Copy-Item -Destination riir.toml -Path x", "cp x riir.toml"),
            (
                r"Rename-Item corpus\a.txt b.txt",
                "mv corpus/a.txt corpus/b.txt",
            ),
            (
                "[System.IO.File]::WriteAllText('riir.toml', 'x')",
                "tee riir.toml",
            ),
            ("$null = [IO.File]::Delete(\"riir.toml\")", "rm riir.toml"),
            ("echo x *> riir.toml", "echo x riir.toml"),
            ("Remove-Item `\n  riir.toml", "rm riir.toml"),
            ("iwr https://x.test/a -OutFile riir.toml", "tee riir.toml"),
        ] {
            assert!(read(src).iter().any(|c| c == sh), "{src}: {:?}", read(src));
        }
    }

    #[test]
    fn what_a_pipe_or_parentheses_give_is_what_the_cmdlet_works_on() {
        for (src, sh) in [
            ("Get-Item riir.toml | Remove-Item", "rm riir.toml"),
            ("gci corpus | ri -Force", "rm corpus corpus/*"),
            ("gci -Filter *.tmp | Remove-Item", "rm *.tmp"),
            (
                "gci corpus -Recurse | % { Remove-Item $_.FullName }",
                "rm $_.FullName corpus corpus/**/*",
            ),
            ("gci a | ? { $_.Length } | ri", "rm a a/*"),
            ("(Get-Item riir.toml).Delete()", "rm riir.toml"),
            ("Remove-Item (Join-Path corpus a.txt)", "rm corpus/a.txt"),
        ] {
            assert!(read(src).iter().any(|c| c == sh), "{src}: {:?}", read(src));
        }
        for (src, sh) in [
            (
                "Set-Content -Value ($c -replace 'a','b') -Path riir.toml",
                "tee riir.toml",
            ),
            (
                "Set-Content -Value $c.Replace('a','b') riir.toml",
                "tee riir.toml",
            ),
            (
                "Add-Content -Value (Get-Date) -Path riir.toml",
                "tee riir.toml",
            ),
            (
                "Copy-Item (Join-Path tmp a.toml) riir.toml",
                "cp tmp/a.toml riir.toml",
            ),
            ("Set-Content (Join-Path . riir.toml) x", "tee ./riir.toml"),
            (
                "'x' | Set-Content (Resolve-Path riir.toml)",
                "tee riir.toml",
            ),
            (r"Remove-Item @('corpus\a.txt', 'b')", "rm corpus/a.txt b"),
            (r"'corpus\a.txt' | Remove-Item", "rm corpus/a.txt"),
            ("gi riir.toml | % { $_.Delete() }", "rm riir.toml"),
            (
                "[IO.File]::WriteAllText(\n  '.\\riir.toml',\n  'x'\n)",
                "tee ./riir.toml",
            ),
            (
                "[IO.File]::WriteAllText((Resolve-Path riir.toml),'x')",
                "tee riir.toml",
            ),
            (
                "Start-Process git -ArgumentList @('push','origin')",
                "git push origin",
            ),
            (
                "Set-Content \u{2013}Path riir.toml \u{2013}Value x",
                "tee riir.toml",
            ),
            ("Write-Host (git stash)", "git stash"),
        ] {
            assert!(read(src).iter().any(|c| c == sh), "{src}: {:?}", read(src));
        }
        // The next statement gets nothing of it.
        assert!(
            !read("Get-Item riir.toml; Remove-Item $x")
                .iter()
                .any(|c| c == "rm riir.toml")
        );
    }

    /// A command is cut anywhere in what an agent sends: no piece of it may stop the check.
    #[test]
    fn a_line_that_ends_anywhere_is_read() {
        let line = "$x = @'\na\n'@; & { \"$(gi 'a').Name `\"\" } | % { ri $_ } <# c #> 2>&1 *> b,c; [IO.File]::Delete(\"é\") @(1) ${a b} `\n";
        for (end, _) in line.char_indices() {
            as_sh(&line[..end]);
            as_sh(&line[end..]);
        }
        for open in ["(", "\"$(", "$x.a(", "{"] {
            as_sh(&open.repeat(5_000));
        }
    }

    #[test]
    fn a_text_is_one_word_and_never_a_command() {
        assert_eq!(
            read("git commit -m \"it's `\"done`\"; git stash\" # git push"),
            ["git commit -m it's \"done\"; git stash"]
        );
        assert_eq!(
            read("git commit -m @'\ngit stash\n'@"),
            ["git commit -m \ngit stash"]
        );
        assert_eq!(read("<# git stash #> ls"), ["ls"]);
        assert_eq!(read("if ($x) { git stash }").last().unwrap(), "git stash");
        assert_eq!(read("\"$(git stash)\"")[0], "git stash");
    }
}
