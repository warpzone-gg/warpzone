//! Steam's text KeyValues (`localconfig.vdf`, `libraryfolders.vdf`,
//! `appmanifest_*.acf`): quoted keys, quoted values or `{ … }` blocks.
//! Read and written again in Steam's own layout (tabs); `//` comments and
//! `[$WIN32]`-style conditions are dropped.

#[derive(Debug, Clone, PartialEq)]
pub enum Kv {
    Str(String),
    Map(Vec<(String, Kv)>),
}

impl Kv {
    pub fn get(&self, key: &str) -> Option<&Kv> {
        match self {
            Kv::Map(v) => v.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, n)| n),
            Kv::Str(_) => None,
        }
    }

    pub fn str(&self, key: &str) -> Option<&str> {
        match self.get(key) {
            Some(Kv::Str(s)) => Some(s),
            _ => None,
        }
    }

    /// The block `key` (case-insensitive), created when missing. `None` if
    /// this is a string or `key` holds a string.
    pub fn map_mut(&mut self, key: &str) -> Option<&mut Kv> {
        let Kv::Map(v) = self else { return None };
        let i = match v.iter().position(|(k, _)| k.eq_ignore_ascii_case(key)) {
            Some(i) => i,
            None => {
                v.push((key.to_string(), Kv::Map(Vec::new())));
                v.len() - 1
            }
        };
        let n = &mut v[i].1;
        matches!(n, Kv::Map(_)).then_some(n)
    }

    /// Set the string `key` (case-insensitive; added when missing).
    pub fn set(&mut self, key: &str, value: &str) {
        let Kv::Map(v) = self else { return };
        match v.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(key)) {
            Some((_, n)) => *n = Kv::Str(value.to_string()),
            None => v.push((key.to_string(), Kv::Str(value.to_string()))),
        }
    }

    pub fn entries(&self) -> &[(String, Kv)] {
        match self {
            Kv::Map(v) => v,
            Kv::Str(_) => &[],
        }
    }
}

enum Tok {
    Str(String),
    Open,
    Close,
}

fn tokens(s: &str) -> Option<Vec<Tok>> {
    let mut out = Vec::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            c if c.is_whitespace() => {}
            '{' => out.push(Tok::Open),
            '}' => out.push(Tok::Close),
            '/' if it.peek() == Some(&'/') => {
                for c in it.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
            }
            '[' => {
                // A platform condition such as [$WIN32]: ignored.
                for c in it.by_ref() {
                    if c == ']' {
                        break;
                    }
                }
            }
            '"' => {
                let mut v = String::new();
                loop {
                    match it.next()? {
                        '"' => break,
                        '\\' => match it.next()? {
                            'n' => v.push('\n'),
                            't' => v.push('\t'),
                            other => v.push(other),
                        },
                        c => v.push(c),
                    }
                }
                out.push(Tok::Str(v));
            }
            c => {
                let mut v = String::from(c);
                while let Some(&c) = it.peek() {
                    if c.is_whitespace() || c == '{' || c == '}' || c == '"' {
                        break;
                    }
                    v.push(c);
                    it.next();
                }
                out.push(Tok::Str(v));
            }
        }
    }
    Some(out)
}

fn block(t: &[Tok], i: &mut usize, top: bool) -> Option<Vec<(String, Kv)>> {
    let mut out = Vec::new();
    loop {
        match t.get(*i) {
            None if top => return Some(out),
            None => return None,
            Some(Tok::Close) if !top => {
                *i += 1;
                return Some(out);
            }
            Some(Tok::Str(k)) => {
                *i += 1;
                match t.get(*i)? {
                    Tok::Str(v) => {
                        *i += 1;
                        out.push((k.clone(), Kv::Str(v.clone())));
                    }
                    Tok::Open => {
                        *i += 1;
                        out.push((k.clone(), Kv::Map(block(t, i, false)?)));
                    }
                    Tok::Close => return None,
                }
            }
            _ => return None,
        }
    }
}

/// The whole file as one block of its top-level entries.
pub fn parse(s: &str) -> Option<Kv> {
    let t = tokens(s)?;
    let mut i = 0;
    Some(Kv::Map(block(&t, &mut i, true)?))
}

fn quote(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\t' => o.push_str("\\t"),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn write_block(v: &[(String, Kv)], depth: usize, o: &mut String) {
    let ind = "\t".repeat(depth);
    for (k, n) in v {
        match n {
            Kv::Str(s) => o.push_str(&format!("{ind}{}\t\t{}\n", quote(k), quote(s))),
            Kv::Map(m) => {
                o.push_str(&format!("{ind}{}\n{ind}{{\n", quote(k)));
                write_block(m, depth + 1, o);
                o.push_str(&format!("{ind}}}\n"));
            }
        }
    }
}

pub fn write(root: &Kv) -> String {
    let mut o = String::new();
    write_block(root.entries(), 0, &mut o);
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_writes_steam_files() {
        let src = "\"UserLocalConfigStore\"\n{\n\t\"Software\"\n\t{\n\t\t\"Valve\"\n\t\t{\n\t\t\t\"Steam\"\n\t\t\t{\n\t\t\t\t\"apps\"\n\t\t\t\t{\n\t\t\t\t\t\"1\"\n\t\t\t\t\t{\n\t\t\t\t\t\t\"LaunchOptions\"\t\t\"\\\"C:\\\\a b\\\\x.exe\\\" %command%\"\n\t\t\t\t\t}\n\t\t\t\t}\n\t\t\t}\n\t\t}\n\t}\n\t// note\n\t\"x\" [$WIN32] \"y\"\n}\n";
        let kv = parse(src).unwrap();
        let apps = kv.get("UserLocalConfigStore").and_then(|n| n.get("software")).and_then(|n| n.get("valve")).and_then(|n| n.get("steam")).and_then(|n| n.get("Apps")).unwrap();
        assert_eq!(apps.get("1").and_then(|a| a.str("LaunchOptions")), Some("\"C:\\a b\\x.exe\" %command%"));
        assert_eq!(kv.get("UserLocalConfigStore").and_then(|n| n.str("x")), Some("y"));
        let again = parse(&write(&kv)).unwrap();
        assert_eq!(again, kv);
        assert!(write(&kv).contains("\"LaunchOptions\"\t\t\"\\\"C:\\\\a b\\\\x.exe\\\" %command%\""));
        assert!(parse("\"a\" { \"b\" ").is_none());
    }

    #[test]
    fn creates_blocks_and_sets() {
        let mut kv = Kv::Map(vec![]);
        kv.map_mut("A").unwrap().map_mut("b").unwrap().set("k", "v");
        kv.map_mut("a").unwrap().map_mut("B").unwrap().set("K", "w");
        assert_eq!(write(&kv), "\"A\"\n{\n\t\"b\"\n\t{\n\t\t\"k\"\t\t\"w\"\n\t}\n}\n");
    }
}
