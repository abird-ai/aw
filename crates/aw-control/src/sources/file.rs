use crate::{experiments::Digest, ValidationError};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeSet;

pub const MAX_FILE_CHANGE_BYTES: usize = 4096;

fn validate_path(path: &str) -> Result<(), ValidationError> {
    if path.is_empty()
        || path.len() > 4096
        || path.contains(['\\', '\0'])
        || path
            .split('/')
            .any(|part| part.is_empty() || matches!(part, "." | ".."))
    {
        return Err(ValidationError("file watch requires a clean relative path"));
    }
    Ok(())
}

/// A level-triggered predicate on a regular file under the issuing Agent's scoped root.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct FileWatch {
    #[cfg_attr(feature = "schema", schemars(length(min = 1, max = 4096)))]
    pub path: String,
    pub until: FileCondition,
}

impl FileWatch {
    pub fn validate(&self) -> Result<(), ValidationError> {
        validate_path(&self.path)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum FileCondition {
    Present,
    Absent,
    /// A present regular file whose SHA-256 differs from the caller's baseline.
    DiffersFrom(Digest),
}

/// Operations a continuous directory watch can select.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum FileChangeKind {
    Create,
    Modify,
    Remove,
    Rename,
}

/// The filter is a set. Serialization is canonical for keyed recovery.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct FileChanges {
    #[cfg_attr(feature = "schema", schemars(length(min = 1, max = 4096)))]
    pub path: String,
    #[serde(deserialize_with = "change_filter")]
    #[cfg_attr(
        feature = "schema",
        schemars(with = "BTreeSet<FileChangeKind>", length(min = 1, max = 4))
    )]
    pub on: BTreeSet<FileChangeKind>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub recursive: bool,
}

fn change_filter<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeSet<FileChangeKind>, D::Error> {
    let kinds = Vec::<FileChangeKind>::deserialize(d)?;
    let count = kinds.len();
    let filter: BTreeSet<_> = kinds.into_iter().collect();
    if filter.is_empty() || filter.len() != count {
        return Err(serde::de::Error::custom(
            "file change filter requires distinct operations",
        ));
    }
    Ok(filter)
}

impl FileChanges {
    pub fn new(path: impl Into<String>, on: impl IntoIterator<Item = FileChangeKind>) -> Self {
        Self {
            path: path.into(),
            on: on.into_iter().collect(),
            recursive: false,
        }
    }

    pub fn validate(&self) -> Result<(), ValidationError> {
        if self.on.is_empty() {
            return Err(ValidationError("file change filter requires an operation"));
        }
        if self.path == "." {
            return Ok(());
        }
        validate_path(&self.path)
    }

    pub fn includes(&self, change: &FileChange) -> bool {
        let in_scope = |path: &str| self.recursive || !path.contains('/');
        match change {
            FileChange::Create { path } => {
                self.on.contains(&FileChangeKind::Create) && in_scope(path)
            }
            FileChange::Modify { path } => {
                self.on.contains(&FileChangeKind::Modify) && in_scope(path)
            }
            FileChange::Remove { path } => {
                self.on.contains(&FileChangeKind::Remove) && in_scope(path)
            }
            FileChange::Rename { from, to } => {
                self.on.contains(&FileChangeKind::Rename) && in_scope(from) && in_scope(to)
            }
            FileChange::RescanRequired {} => true,
        }
    }
}

/// A durable occurrence. Paths are relative to the registered directory.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum FileChange {
    Create {
        #[cfg_attr(feature = "schema", schemars(length(min = 1, max = MAX_FILE_CHANGE_BYTES)))]
        path: String,
    },
    Modify {
        #[cfg_attr(feature = "schema", schemars(length(min = 1, max = MAX_FILE_CHANGE_BYTES)))]
        path: String,
    },
    Remove {
        #[cfg_attr(feature = "schema", schemars(length(min = 1, max = MAX_FILE_CHANGE_BYTES)))]
        path: String,
    },
    Rename {
        #[cfg_attr(feature = "schema", schemars(length(min = 1, max = MAX_FILE_CHANGE_BYTES)))]
        from: String,
        #[cfg_attr(feature = "schema", schemars(length(min = 1, max = MAX_FILE_CHANGE_BYTES)))]
        to: String,
    },
    RescanRequired {},
}

impl FileChange {
    pub fn validate(&self) -> Result<(), ValidationError> {
        match self {
            Self::Create { path } | Self::Modify { path } | Self::Remove { path } => {
                validate_path(path)?
            }
            Self::Rename { from, to } => {
                validate_path(from)?;
                validate_path(to)?;
            }
            Self::RescanRequired {} => return Ok(()),
        }
        crate::bounded_json::encoded_size(self, MAX_FILE_CHANGE_BYTES).map(|_| ())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum FileWatchSpec {
    Until(FileWatch),
    On(FileChanges),
}

impl FileWatchSpec {
    pub fn validate(&self) -> Result<(), ValidationError> {
        match self {
            Self::Until(watch) => watch.validate(),
            Self::On(changes) => changes.validate(),
        }
    }
}

impl From<FileWatch> for FileWatchSpec {
    fn from(watch: FileWatch) -> Self {
        Self::Until(watch)
    }
}

impl From<FileChanges> for FileWatchSpec {
    fn from(changes: FileChanges) -> Self {
        Self::On(changes)
    }
}

impl From<FileWatchSpec> for super::SourceCondition {
    fn from(spec: FileWatchSpec) -> Self {
        match spec {
            FileWatchSpec::Until(watch) => Self::File(watch),
            FileWatchSpec::On(changes) => Self::Changes(changes),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn continuous_watch_is_a_closed_alternative_with_a_stable_filter() {
        use crate::sources::WatchFileRequest;
        let turn = "/d:d/i:i/p:p/a:a/t:1";
        let decode = |fields: serde_json::Value| {
            let mut args = json!({"turn":turn, "path":"src"});
            args.as_object_mut()
                .unwrap()
                .extend(fields.as_object().unwrap().clone());
            serde_json::from_value::<WatchFileRequest>(args)
        };
        let config = decode(json!({"on":["rename","create"], "recursive":true})).unwrap();
        assert_eq!(
            serde_json::to_value(&config).unwrap()["on"],
            json!(["create", "rename"])
        );
        config.watch.validate().unwrap();
        let shallow = FileChanges::new("src", [FileChangeKind::Create]);
        assert!(shallow.includes(&FileChange::RescanRequired {}));
        assert!(!shallow.includes(&FileChange::Create {
            path: "sub/a".into()
        }));
        assert!(shallow.includes(&FileChange::Create { path: "a".into() }));

        for invalid in [
            json!({}),
            json!({"on":[]}),
            json!({"on":["remove","remove"]}),
            json!({"on":["touch"]}),
            json!({"on":["modify"],"until":"present"}),
            json!({"recursive":false,"until":"present"}),
            json!({"on":["modify"],"typo":true}),
            json!({"until":"present","typo":true}),
        ] {
            assert!(decode(invalid.clone()).is_err(), "{invalid}");
        }
    }

    #[test]
    fn change_data_is_bounded_and_belongs_to_its_source() {
        use crate::events::{EventReadResult, EventSubject};
        let job = format!("/d:d/i:i/p:p/a:a/t:1/j:src_{}", "a".repeat(32));
        let subject = EventSubject::from_resource_ref(&job, "changed").unwrap();
        let page = |subject: &str, data: serde_json::Value| {
            serde_json::from_value::<EventReadResult>(json!({
                "status":"page","next":"ec1_next","events":[{
                    "id":"change_1","subject":subject,"event_rev":"1","data":data
                }]
            }))
            .and_then(|page| {
                use serde::de::Error as _;
                page.validate().map_err(serde_json::Error::custom)?;
                Ok(page)
            })
        };
        let capacity = |selector: &str| {
            use crate::events::{EventPattern, ReadAfter, ReadEventsRequest};
            let mut read = ReadEventsRequest::new(
                EventPattern::parse_absolute(selector).unwrap(),
                ReadAfter::Checkpoint("ec1_start".to_owned().try_into().unwrap()),
            );
            read.limit_for_budget(8192).unwrap();
            read.limit
        };
        assert_eq!(capacity(subject.as_str()), 1);
        assert_eq!(capacity("d:d.i:i.p:p.a:a.>"), 1);
        assert_eq!(capacity("d:d.i:i.p:p.a:a.t:1.j:*.e:*"), 1);
        assert!(capacity("d:d.i:i.p:p.a:a.t:1.j:*.e:settled") > 1);
        assert!(capacity("d:d.i:i.p:p.a:a.e:*") > 1);
        for data in [
            json!({"kind":"create","path":"parser/new.rs"}),
            json!({"kind":"rename","from":"before","to":"after"}),
            json!({"kind":"rescan_required"}),
        ] {
            let good = page(subject.as_str(), data.clone()).unwrap();
            assert_eq!(
                serde_json::to_value(good).unwrap()["events"][0]["data"],
                data
            );
            assert!(page("d:d.i:i.p:p.a:a.e:#ready", data).is_err());
        }
        for data in [
            json!({"kind":"create","path":"../escape"}),
            json!({"kind":"rename","from":"old","to":"x".repeat(MAX_FILE_CHANGE_BYTES)}),
            json!({"kind":"rescan_required","path":"private"}),
            json!({"kind":"unknown"}),
            serde_json::Value::Null,
        ] {
            assert!(page(subject.as_str(), data.clone()).is_err(), "{data}");
        }
    }

    #[test]
    fn file_predicates_round_trip_the_compact_constructor_arguments() {
        let digest = "a".repeat(64);
        for until in [
            json!("present"),
            json!("absent"),
            json!({"differs_from": digest}),
        ] {
            let args = json!({"path":"artifacts/out","until":until});
            let watch: FileWatch = serde_json::from_value(args.clone()).unwrap();
            assert!(watch.validate().is_ok());
            assert_eq!(serde_json::to_value(&watch).unwrap(), args);
            let mut portable = args;
            portable["turn"] = json!("/d:d/i:i/p:p/a:a/t:1");
            portable["wake"] = json!(true);
            let request: crate::sources::WatchFileRequest =
                serde_json::from_value(portable.clone()).unwrap();
            assert_eq!(request.watch, FileWatchSpec::Until(watch));
            assert_eq!(serde_json::to_value(request).unwrap(), portable);
        }
        for until in [
            json!("differs_from"),
            json!({"differs_from":"short"}),
            json!({"kind":"present"}),
        ] {
            assert!(
                serde_json::from_value::<FileWatch>(json!({"path":"out","until":until})).is_err()
            );
        }
    }
}
