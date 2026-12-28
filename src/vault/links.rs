use super::{Note, TAG};
use pulldown_cmark::{Event, LinkType, Parser, Tag};
use regex::Regex;
use std::collections::{BTreeSet, HashMap};
use std::ops::Range;
use std::sync::LazyLock;

static WIKI: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[\[([^\[\]\n\r]+)\]\]").unwrap());

#[derive(Debug)]
pub(super) struct Reference {
    pub span: Range<usize>,
    pub target: String,
    pub markdown: bool,
}

fn path_part(raw: &str) -> &str {
    raw.trim()
        .trim_start_matches("[[")
        .trim_end_matches("]]")
        .split(['|', '#'])
        .next()
        .unwrap_or_default()
        .trim()
}

fn link_target(raw: &str) -> &str {
    let path = path_part(raw);
    if let Some(ext) = path.get(path.len().saturating_sub(3)..)
        && ext.eq_ignore_ascii_case(".md")
    {
        &path[..path.len() - 3]
    } else {
        path
    }
}

fn markdown_ref(body: &str, range: Range<usize>, dest: &str) -> Option<Reference> {
    let target = path_part(dest);
    if !target.to_ascii_lowercase().ends_with(".md")
        || target.contains([':', '?', '\\'])
        || target.starts_with("//")
    {
        return None;
    }
    let source = &body[range.clone()];
    let (label, url) = source.rsplit_once("](")?;
    let raw = url
        .trim_start()
        .strip_prefix('<')
        .unwrap_or(url.trim_start());
    if !raw.starts_with(dest) {
        return None;
    }
    let start = range.start + label.len() + 2 + url.len() - raw.len();
    Some(Reference {
        span: start..start + target.len(),
        target: link_target(target).replace("%20", " "),
        markdown: true,
    })
}

// Use Markdown source offsets so edits preserve aliases, anchors and all
// surrounding formatting, including CRLF and Unicode. Skip escaped links and code.
pub(super) fn references(body: &str) -> Vec<Reference> {
    if !body.contains("[[") && !body.contains("](") {
        return Vec::new();
    }
    let mut skipped = vec![];
    let mut refs = vec![];
    for (event, range) in Parser::new(body).into_offset_iter() {
        match event {
            Event::Start(Tag::CodeBlock(_) | Tag::HtmlBlock | Tag::Image { .. })
            | Event::Code(_)
            | Event::Html(_)
            | Event::InlineHtml(_) => skipped.push(range),
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                ..
            }) => {
                if link_type == LinkType::Inline
                    && let Some(link) = markdown_ref(body, range.clone(), &dest_url)
                {
                    refs.push(link);
                }
                skipped.push(range);
            }
            _ => (),
        }
    }
    let mut ignore = skipped.into_iter().peekable();
    for caps in WIKI.captures_iter(body) {
        let span = caps.get(0).unwrap().range();
        while ignore.peek().is_some_and(|r| r.end <= span.start) {
            ignore.next();
        }
        if ignore.peek().is_some_and(|r| r.start < span.end)
            || body[..span.start]
                .bytes()
                .rev()
                .take_while(|c| *c == b'\\')
                .count()
                % 2
                == 1
        {
            continue;
        }
        let raw = caps.get(1).unwrap();
        let target = path_part(raw.as_str());
        if target.is_empty() {
            continue;
        }
        let start = raw.start() + raw.as_str().len() - raw.as_str().trim_start().len();
        refs.push(Reference {
            span: start..start + target.len(),
            target: link_target(target).to_owned(),
            markdown: false,
        });
    }
    refs.sort_by_key(|r| r.span.start);
    refs
}

pub(super) fn metadata_for(body: &str) -> (Vec<String>, Vec<(usize, String)>) {
    let mut tags = BTreeSet::new();
    let mut headings = vec![];
    let mut code = false;
    for (event, span) in Parser::new(body).into_offset_iter() {
        match event {
            Event::Start(Tag::CodeBlock(_)) => code = true,
            Event::End(pulldown_cmark::TagEnd::CodeBlock) => code = false,
            Event::Start(Tag::Heading { level, .. }) => {
                let raw = body[span].trim_start();
                if raw.starts_with('#') {
                    headings.push((
                        level as usize,
                        raw.trim_start_matches('#').trim().to_owned(),
                    ));
                }
            }
            Event::Text(_) if !code => {
                for tag in TAG.captures_iter(&body[span]) {
                    if !tag[1].chars().all(char::is_numeric) {
                        tags.insert(tag[1].to_owned());
                    }
                }
            }
            _ => (),
        }
    }
    (tags.into_iter().collect(), headings)
}

#[derive(Default)]
pub(super) struct Names {
    ids: Vec<String>,
    exact: HashMap<String, usize>,
    folded: HashMap<String, Option<usize>>,
    leaves: HashMap<String, Option<usize>>,
}

impl Names {
    pub fn from_ids<'a>(ids: impl Iterator<Item = &'a str>) -> Self {
        let mut names = Self::default();
        for (i, id) in ids.enumerate() {
            names.ids.push(id.to_owned());
            names.exact.insert(id.to_owned(), i);
            let folded = id.to_lowercase();
            let leaf = folded.rsplit('/').next().unwrap_or_default().to_owned();
            names
                .folded
                .entry(folded)
                .and_modify(|v| *v = None)
                .or_insert(Some(i));
            names
                .leaves
                .entry(leaf)
                .and_modify(|v| *v = None)
                .or_insert(Some(i));
        }
        names
    }
    pub fn resolve(&self, from: &str, target: &str) -> Option<&str> {
        let target = link_target(target);
        if target.is_empty() {
            return None;
        }
        let lookup = |key: &str| {
            self.exact
                .get(key)
                .copied()
                .or_else(|| self.folded.get(&key.to_lowercase()).copied().flatten())
        };
        let idx = if let Some(rooted) = target.strip_prefix('/') {
            lookup(rooted)?
        } else {
            let mut pieces: Vec<&str> = from
                .rsplit_once('/')
                .map(|(folder, _)| folder.split('/').collect())
                .unwrap_or_default();
            for part in target.split('/') {
                match part {
                    "." => (),
                    ".." => {
                        pieces.pop()?;
                    }
                    _ => pieces.push(part),
                }
            }
            lookup(&pieces.join("/"))
                .or_else(|| lookup(target))
                .or_else(|| self.leaves.get(&target.to_lowercase()).copied().flatten())?
        };
        Some(&self.ids[idx])
    }
}

#[derive(Default)]
struct SearchRow {
    title: String,
    body: String,
    tags: Vec<String>,
    outgoing: BTreeSet<String>,
}

#[derive(Default)]
pub struct LinkIndex {
    names: Names,
    incoming: HashMap<String, Vec<String>>,
    rows: Vec<SearchRow>,
}

impl LinkIndex {
    pub fn new(notes: &[Note]) -> Self {
        let mut db = Self {
            names: Names::from_ids(notes.iter().map(|n| n.id.as_str())),
            incoming: HashMap::new(),
            rows: Vec::with_capacity(notes.len()),
        };
        for note in notes {
            let row = db.row(note);
            for dest in &row.outgoing {
                db.incoming
                    .entry(dest.clone())
                    .or_default()
                    .push(note.id.clone());
            }
            db.rows.push(row);
        }
        for sources in db.incoming.values_mut() {
            sources.sort_unstable();
        }
        db
    }
    fn row(&self, n: &Note) -> SearchRow {
        SearchRow {
            title: n.id.to_lowercase(),
            body: n.body.to_lowercase(),
            tags: n.tags.iter().map(|t| t.to_lowercase()).collect(),
            outgoing: n
                .links
                .iter()
                .filter_map(|t| self.resolve(&n.id, t).map(str::to_owned))
                .collect(),
        }
    }
    pub fn update(&mut self, notes: &[Note], changed: usize) {
        if notes.len() != self.rows.len()
            || changed >= notes.len()
            || self.names.ids[changed] != notes[changed].id
        {
            *self = Self::new(notes);
            return;
        }
        let note = &notes[changed];
        let row = self.row(note);
        let old = &self.rows[changed].outgoing;
        for removed in old.difference(&row.outgoing) {
            if let Some(ids) = self.incoming.get_mut(removed) {
                ids.retain(|id| id != &note.id);
            }
        }
        for added in row.outgoing.difference(old) {
            let ids = self.incoming.entry(added.clone()).or_default();
            if let Err(i) = ids.binary_search(&note.id) {
                ids.insert(i, note.id.clone());
            }
        }
        self.rows[changed] = row;
    }
    pub fn resolve(&self, from: &str, target: &str) -> Option<&str> {
        self.names.resolve(from, target)
    }
    pub fn position(&self, id: &str) -> Option<usize> {
        self.names.exact.get(id).copied()
    }
    pub fn backlinks(&self, id: &str) -> &[String] {
        self.incoming.get(id).map(Vec::as_slice).unwrap_or_default()
    }
    pub fn search(&self, query: &str) -> Vec<usize> {
        let q = query.trim().to_lowercase();
        let mut hits = Vec::new();
        for (i, row) in self.rows.iter().enumerate() {
            let matched = if let Some(tag) = q.strip_prefix('#') {
                row.tags.iter().any(|t| t.starts_with(tag))
            } else {
                row.title.contains(&q) || row.body.contains(&q)
            };
            if matched {
                hits.push(i);
            }
        }
        hits
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::index;
    use std::time::Instant;

    #[test]
    fn updates_only_edited_search_terms_and_edges() {
        let mut notes = [
            index("First", "[[Next]] #α"),
            index("Next", ""),
            index("Third", ""),
        ];
        let mut db = LinkIndex::new(&notes);
        assert_eq!(db.search("#Α"), [0]);
        assert_eq!(db.backlinks("Next"), ["First"]);
        notes[0] = index("First", "[[Third]] [[Third|label]] #beta");
        db.update(&notes, 0);
        assert!(db.search("#α").is_empty());
        assert_eq!(db.search("#BE"), [0]);
        assert_eq!(db.search("label"), [0]);
        assert!(db.backlinks("Next").is_empty());
        assert_eq!(db.backlinks("Third"), ["First"]);
        assert_eq!(db.position("Third"), Some(2));
    }

    #[test]
    #[ignore = "Manual timing benchmark. Run with --ignored --nocapture"]
    fn benchmark_10k() {
        let started = Instant::now();
        let mut notes: Vec<_> = (0..10000)
            .map(|i| {
                index(
                    &format!("Folder/N{i}"),
                    &format!(
                        "# Topic {i}\n[[N{}]] #project/{} and sample text",
                        (i + 1) % 10000,
                        i % 10
                    ),
                )
            })
            .collect();
        let parsed = started.elapsed();
        let t = Instant::now();
        let mut db = LinkIndex::new(&notes);
        let built = t.elapsed();
        let t = Instant::now();
        let edges = notes
            .iter()
            .flat_map(|n| n.links.iter().filter_map(|s| db.resolve(&n.id, s)))
            .count();
        let graph = t.elapsed();
        assert_eq!(edges, 10000);
        let t = Instant::now();
        let result = db.search("#project/1");
        let search = t.elapsed();
        assert_eq!(result.len(), 1000);
        let t = Instant::now();
        notes[123] = index("Folder/N123", "[[N8]] #changed");
        db.update(&notes, 123);
        let update = t.elapsed();
        assert!(db.backlinks("Folder/N124").is_empty());
        println!(
            "10,000 notes: parse {parsed:?}, build {built:?}, resolve {edges} edges {graph:?}, tag search {search:?}, single edit {update:?}"
        );
    }
}
