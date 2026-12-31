//! Canonical discovery engine over an authorized OS filesystem root.
//! Both AW and future dotlink adapters reuse traversal, selection and
//! rendering instead of maintaining their own copies.
use super::{
    backend::MetadataBackend, path, walk, Entry, Filter, MetaKey, Progress, Selection, Sort,
    MAX_WALK_DEPTH,
};
#[derive(Clone, Copy)]
pub struct Options<'a> {
    /// Caller/model namespace root used for output and path composability.
    pub path: &'a str,
    /// Resolved authorized backend root. None means identical to `path`.
    pub backend_path: Option<&'a str>,
    pub depth: usize,
    pub hidden: bool,
    pub gitignore: bool,
    pub filter: &'a Filter,
    pub sort: Sort,
    pub meta: &'a [MetaKey],
    pub offset: usize,
    pub limit: usize,
    pub basenames: bool,
    pub output_bytes: usize,
}
/// Globally ranked model paths and metadata, before any text encoding.
pub struct RankedPage {
    pub entries: Vec<Entry>,
    pub next_offset: Option<usize>,
    pub progress: Progress,
    window: super::OffsetWindow,
}
pub struct Page {
    pub content: String,
    pub truncated: bool,
    pub next_offset: Option<usize>,
    pub progress: Progress,
}
#[derive(Debug)]
pub enum Error<E> {
    InvalidOptions(&'static str),
    Walk(walk::WalkError<E>),
}
/// Select once under the work limits. `meta`, `basenames` and `output_bytes`
/// only affect the text projection, not which entries win the ranking.
pub fn ranked<B: MetadataBackend>(
    backend: &B,
    options: Options<'_>,
    cancelled: &dyn Fn() -> bool,
) -> Result<RankedPage, Error<B::Error>> {
    if options.depth == 0 || options.depth > MAX_WALK_DEPTH {
        return Err(Error::InvalidOptions("invalid bounded discovery depth"));
    }
    let mut selection = Selection::new(options.sort, options.offset, options.limit)
        .map_err(Error::InvalidOptions)?;
    let mut progress = Progress::default();
    let backend_path = options.backend_path.unwrap_or(options.path);
    let walk_state = walk::walk(
        backend,
        backend_path,
        options.depth,
        options.hidden,
        options.gitignore,
        cancelled,
        |node| {
            if !options.filter.kind.accepts(node.kind) {
                return Ok(false);
            }
            let Ok((relative, model_path)) = path::project(backend_path, &node.path, options.path)
            else {
                progress.path_encoding = true;
                return Ok(false);
            };
            let meta = match backend.entry_meta(&node.path) {
                Ok(meta) => meta,
                Err(_) => {
                    progress.unreadable_entries = true;
                    return Ok(false);
                }
            };
            let entry = Entry {
                path: model_path,
                name: node.name.clone(),
                meta,
            };
            if options.filter.matches(&entry, relative) {
                selection.add(entry);
            }
            Ok(false)
        },
    )
    .map_err(Error::Walk)?;
    progress.directory_budget |= walk_state.directory_budget;
    progress.traversal_error |= walk_state.traversal_error;
    progress.ignore_rules |= walk_state.ignore_rules;
    progress.path_encoding |= walk_state.path_encoding;
    let window = selection.window;
    let (entries, more) = selection.finish();
    let next_offset = window.continuation(entries.len(), more, &mut progress);
    Ok(RankedPage {
        entries,
        next_offset,
        progress,
        window,
    })
}

pub fn run<B: MetadataBackend>(
    backend: &B,
    options: Options<'_>,
    cancelled: &dyn Fn() -> bool,
) -> Result<Page, Error<B::Error>> {
    if options.meta.len() > 5 {
        return Err(Error::InvalidOptions("too many metadata columns"));
    }
    if options.output_bytes < super::status::QUERY_RESERVE + "f  a\n".len() {
        return Err(Error::InvalidOptions("discovery result ceiling too small"));
    }
    let page = ranked(backend, options, cancelled)?;
    let (content, next_offset, progress) = super::render_checked(
        &page.entries,
        |entry| {
            if options.basenames {
                &entry.name
            } else {
                &entry.path
            }
        },
        options.meta,
        page.window,
        page.next_offset.is_some(),
        page.progress,
        options.output_bytes,
    )
    .map_err(Error::InvalidOptions)?;
    Ok(Page {
        content,
        truncated: next_offset.is_some() || progress.incomplete(),
        next_offset,
        progress,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::filesystem::{EntryMeta, Kind};
    use std::collections::BTreeMap;
    struct Fake {
        dirs: BTreeMap<String, Vec<walk::WalkEntry>>,
        meta: BTreeMap<String, EntryMeta>,
    }
    impl walk::Backend for Fake {
        type Error = &'static str;
        fn list(&self, path: &str, _: usize) -> Result<walk::Listing, Self::Error> {
            Ok(walk::Listing {
                incomplete: false,
                path_encoding: false,
                entries: self.dirs.get(path).cloned().ok_or("absent")?,
            })
        }
        fn read_bytes(&self, _: &str, _: usize) -> Result<Vec<u8>, Self::Error> {
            Err("absent")
        }
        fn classify(&self, _: &&'static str) -> walk::BackendErrorKind {
            walk::BackendErrorKind::Missing
        }
    }
    impl MetadataBackend for Fake {
        fn entry_meta(&self, path: &str) -> Result<EntryMeta, Self::Error> {
            self.meta.get(path).cloned().ok_or("absent")
        }
    }
    #[test]
    fn oversized_first_record_is_actionable_error_not_stuck_cursor() {
        let name = format!("{}.rs", "a".repeat(600));
        let fake = Fake {
            dirs: BTreeMap::from([(
                "".into(),
                vec![walk::WalkEntry {
                    name: name.clone(),
                    path: name.clone(),
                    kind: Kind::File,
                    hidden: false,
                }],
            )]),
            meta: BTreeMap::from([(
                name.clone(),
                EntryMeta {
                    kind: Kind::File,
                    ..Default::default()
                },
            )]),
        };
        let filter = Filter::compile(None, None, Kind::File, None, None, None).unwrap();
        let result = run(
            &fake,
            Options {
                path: "",
                backend_path: None,
                depth: 1,
                hidden: false,
                gitignore: false,
                filter: &filter,
                sort: Sort::Path,
                meta: &[],
                offset: 0,
                limit: 1,
                basenames: true,
                output_bytes: 400,
            },
            &|| false,
        );
        assert!(matches!(result, Err(Error::InvalidOptions(_))));
    }
    #[test]
    fn resolved_backend_root_keeps_model_prefix() {
        let fake = Fake {
            dirs: BTreeMap::from([(
                "/".into(),
                vec![walk::WalkEntry {
                    name: "child.rs".into(),
                    path: "/child.rs".into(),
                    kind: Kind::File,
                    hidden: false,
                }],
            )]),
            meta: BTreeMap::from([(
                "/child.rs".into(),
                EntryMeta {
                    kind: Kind::File,
                    ..Default::default()
                },
            )]),
        };
        let filter =
            Filter::compile(None, Some(r"^child\.rs$"), Kind::File, None, None, None).unwrap();
        let page = run(
            &fake,
            Options {
                path: "alias",
                backend_path: Some("/"),
                depth: 1,
                hidden: false,
                gitignore: false,
                filter: &filter,
                sort: Sort::Path,
                meta: &[],
                offset: 0,
                limit: 10,
                basenames: false,
                output_bytes: 4096,
            },
            &|| false,
        )
        .unwrap();
        assert_eq!(page.content, "f  alias/child.rs\n");
    }

    #[test]
    fn shared_discovery_preserves_global_page_order() {
        let names = ["c.rs", "a.rs", "b.rs"];
        let fake = Fake {
            dirs: BTreeMap::from([(
                "".into(),
                names
                    .iter()
                    .map(|n| walk::WalkEntry {
                        name: (*n).into(),
                        path: (*n).into(),
                        kind: Kind::File,
                        hidden: false,
                    })
                    .collect(),
            )]),
            meta: names
                .iter()
                .map(|n| {
                    (
                        (*n).into(),
                        EntryMeta {
                            kind: Kind::File,
                            ..Default::default()
                        },
                    )
                })
                .collect(),
        };
        let filter = Filter::compile(Some("*.rs"), None, Kind::File, None, None, None).unwrap();
        let opts = Options {
            path: "",
            backend_path: None,
            depth: 1,
            hidden: false,
            gitignore: false,
            filter: &filter,
            sort: Sort::Path,
            meta: &[],
            offset: 1,
            limit: 1,
            basenames: false,
            output_bytes: 4096,
        };
        let ranked = ranked(
            &fake,
            Options {
                output_bytes: 1,
                ..opts
            },
            &|| false,
        )
        .unwrap();
        assert_eq!(ranked.entries[0].path, "b.rs");
        assert_eq!(ranked.next_offset, Some(2));
        let page = run(&fake, opts, &|| false).unwrap();
        assert_eq!(page.next_offset, ranked.next_offset);
        assert_eq!(page.content, "f  b.rs\nmore offset=2\n");
        assert!(page.truncated);

        let mut small = Options {
            offset: 0,
            limit: 3,
            ..opts
        };
        small.output_bytes = super::super::status::QUERY_RESERVE + "f  a.rs\n".len();
        let page = run(&fake, small, &|| false).unwrap();
        assert_eq!(page.content, "f  a.rs\nmore offset=1\n");
        assert_eq!(page.next_offset, Some(1));
        small.output_bytes = super::super::status::QUERY_RESERVE;
        assert!(matches!(
            run(&fake, small, &|| false),
            Err(Error::InvalidOptions(_))
        ));
    }
}
