//! `analyze`: reads the text of the filter bar for its colours, its error and
//! its completions.
//!
//! It comes with every key press, and the text can be made to cost much. So a
//! tab has one text at work at most, and a newer one ends the older ones. The
//! lists under the boxes of the popup ask with a small text of their own, without
//! the tree: they and the filter do not end each other.

use std::collections::HashSet;
use std::sync::Arc;

use bigjson_core::cond::{self, Analysis};
use bigjson_core::container::Container;
use bigjson_core::error::Error;
use bigjson_core::limits::{MIB, TALLY_FILES_MAX};

use super::message::bad_request;
use super::requests::Context;
use super::tab::{Call, Tab};
use crate::failure::Failure;
use crate::files::{Files, Track, convert};
use crate::prefs::check_length;
use crate::protocol::{
    Analyze, AnalyzeAnswer, Completion, CompletionKind, ContainerPath, ErrorCode, FileId,
    FilterError, FilterJoin, FilterNode, FilterPart, FilterValue, FilterValueKind, Token,
    TokenKind,
};
use crate::server::work::{Kind, Typed, Work};

/// The most tokens in an answer. What stands behind them has no colour. No
/// person types such a text, and its tokens would need more than a message.
const TOKENS_MAX: usize = 100_000;

/// The most bytes that the completions of an answer take in the message. The
/// names of a file can be long, and there can be ten thousand of them.
const COMPLETIONS_MAX_BYTES: usize = 4 * MIB as usize;

pub(super) async fn answer(context: &Context, request: Analyze) -> Result<(), Failure> {
    let app = &context.app;
    work_off(&app.files, &app.work, &context.tab, &context.call, request).await
}

pub(super) async fn work_off(
    files: &Files,
    work: &Work,
    tab: &Tab,
    call: &Call,
    request: Analyze,
) -> Result<(), Failure> {
    let kind = if request.tree {
        Kind::Filter
    } else {
        Kind::List
    };
    let typed = work.typed(tab.id, kind, call.id());
    let answer = async {
        let answer = analysed(files, work, &typed, call, request).await?;
        tab.answer(call, &answer);
        Ok(())
    };
    until_replaced(&typed, call, answer).await
}

/// Ends when the request is answered, when a newer one has come, or when the tab
/// is gone.
pub(super) async fn until_replaced(
    typed: &Typed,
    call: &Call,
    answer: impl Future<Output = Result<(), Failure>>,
) -> Result<(), Failure> {
    tokio::select! {
        biased;
        () = call.ended() => Ok(()),
        () = typed.replaced() => {
            // The way to its container ends too.
            call.cancel.cancel();
            Err(Error::Cancelled.into())
        }
        answered = answer => answered,
    }
}

async fn analysed(
    files: &Files,
    work: &Work,
    typed: &Typed,
    call: &Call,
    request: Analyze,
) -> Result<AnalyzeAnswer, Failure> {
    check_length(&request.text)?;
    let several = several(files, request.file, &request.container, &request.more)?;
    let track = track(files, work, call, request.file, &request.container).await?;
    let files = files.clone();
    typed
        .run(move || {
            let profile = match several {
                Some(ids) => files.latest_common(&track, &ids),
                None => files.latest_profile(&track),
            };
            let cursor = usize::try_from(request.cursor).unwrap_or(usize::MAX);
            let analysis = cond::analyze(&request.text, cursor, track.kind(), profile.as_deref());
            let form = (request.tree && analysis.error.is_none())
                .then(|| cond::form(&request.text))
                .flatten();
            AnalyzeAnswer {
                tree: form.map(|form| node(&request.text, form)),
                ..converted(analysis)
            }
        })
        .await
}

/// The files of a request that names more than one, each of them once. Those that are not open
/// any more are among them.
///
/// # Errors
///
/// `bad_request`.
pub(super) fn several(
    files: &Files,
    file: FileId,
    container: &ContainerPath,
    more: &[FileId],
) -> Result<Option<Vec<FileId>>, Failure> {
    if more.is_empty() {
        return Ok(None);
    }
    if !container.0.is_empty() {
        // not a text: for whoever writes a page, ours never asks so
        return Err(bad_request("several files, and a list inside one of them"));
    }
    let mut seen = HashSet::new();
    let all = std::iter::once(&file).chain(more).copied();
    let ids: Vec<_> = all.filter(|&id| seen.insert(id)).collect();
    if ids.len() > TALLY_FILES_MAX {
        // not a text: for whoever writes a page, ours never asks so
        return Err(bad_request("a profile of too many files"));
    }
    if !files.are_lists(&ids) {
        // not a text: for whoever writes a page, ours never asks so
        return Err(bad_request("one of several files is no list"));
    }
    Ok((ids.len() > 1).then_some(ids))
}

/// The container that the request names. A tab has one such request at a time,
/// so this takes no turn of the tab, which a record could need.
pub(super) async fn track(
    files: &Files,
    work: &Work,
    call: &Call,
    file: FileId,
    path: &ContainerPath,
) -> Result<Arc<Track>, Failure> {
    let file = files.get(file)?;
    if path.0.is_empty() {
        // It is there: nothing is read.
        return file.track(path, &call.cancel);
    }
    let (of, path, cancel) = (Arc::clone(&file), path.clone(), call.cancel.clone());
    let track = work.run(&work.records, move || of.track(&path, &cancel));
    let track = track.await?;
    if let Err(failure) = &track
        && failure.code() == ErrorCode::Changed
    {
        files.check(&file);
    }
    track
}

fn converted(analysis: Analysis) -> AnalyzeAnswer {
    AnalyzeAnswer {
        tokens: tokens(&analysis.tokens),
        error: analysis.error.map(|error| FilterError {
            start: error.span().start as u64,
            end: error.span().end as u64,
            message: error.to_string(),
        }),
        completions: completions(analysis.completions),
        tree: None,
    }
}

/// The places of a form count in UTF-16 units, so the text is cut in them too.
fn node(text: &str, form: cond::Form) -> FilterNode {
    let units: Vec<u16> = text.encode_utf16().collect();
    node_of(&units, form)
}

fn node_of(units: &[u16], cond::Form { span, not, part }: cond::Form) -> FilterNode {
    let cut = |span: cond::TextSpan| String::from_utf16_lossy(&units[span.start..span.end]);
    let part = match part {
        cond::Part::Level { or, nodes } => FilterPart::Level {
            join: if or { FilterJoin::Or } else { FilterJoin::And },
            nodes: nodes.into_iter().map(|node| node_of(units, node)).collect(),
        },
        cond::Part::Row { field, op, right } => FilterPart::Row {
            field: cut(field),
            op: op.to_owned(),
            right: right
                .into_iter()
                .map(|value| FilterValue {
                    is: value_kind(value.is),
                    text: cut(value.span),
                    plain: value.text,
                })
                .collect(),
        },
        cond::Part::Code => FilterPart::Code { text: cut(span) },
    };
    FilterNode {
        start: span.start as u64,
        end: span.end as u64,
        not,
        part,
    }
}

fn value_kind(kind: cond::OperandKind) -> FilterValueKind {
    match kind {
        cond::OperandKind::Text => FilterValueKind::Text,
        cond::OperandKind::Number => FilterValueKind::Number,
        cond::OperandKind::Boolean => FilterValueKind::Bool,
        cond::OperandKind::Null => FilterValueKind::Null,
        cond::OperandKind::Date => FilterValueKind::Date,
        cond::OperandKind::Pattern => FilterValueKind::Pattern,
        cond::OperandKind::Kind => FilterValueKind::Kind,
        cond::OperandKind::Field => FilterValueKind::Field,
    }
}

/// As many as may be in an answer.
pub(super) fn tokens(tokens: &[cond::Token]) -> Vec<Token> {
    let tokens = tokens.iter().take(TOKENS_MAX).map(|token| Token {
        start: token.span.start as u64,
        end: token.span.end as u64,
        kind: token_kind(token.kind),
    });
    tokens.collect()
}

/// As many as may be in an answer.
pub(super) fn completions(completions: Vec<cond::Completion>) -> Vec<Completion> {
    let completions = completions.into_iter().map(|offer| Completion {
        label: offer.label,
        kind: completion_kind(offer.kind),
        detail: offer.detail,
        insert: offer.insert,
        from: offer.replace.start as u64,
        to: offer.replace.end as u64,
    });
    convert::first_that_fit(completions, COMPLETIONS_MAX_BYTES).0
}

fn token_kind(kind: cond::TokenKind) -> TokenKind {
    match kind {
        cond::TokenKind::Field => TokenKind::Field,
        cond::TokenKind::Dot => TokenKind::Dot,
        cond::TokenKind::Meta => TokenKind::Meta,
        cond::TokenKind::Function => TokenKind::Func,
        cond::TokenKind::Keyword => TokenKind::Keyword,
        cond::TokenKind::Kind => TokenKind::Kind,
        cond::TokenKind::Boolean => TokenKind::Bool,
        cond::TokenKind::Null => TokenKind::Null,
        cond::TokenKind::String => TokenKind::String,
        cond::TokenKind::Number => TokenKind::Number,
        cond::TokenKind::Date => TokenKind::Date,
        cond::TokenKind::Regex => TokenKind::Regex,
        cond::TokenKind::Operator => TokenKind::Op,
        cond::TokenKind::Punctuation => TokenKind::Punct,
        cond::TokenKind::Name => TokenKind::Name,
        cond::TokenKind::Comment => TokenKind::Comment,
        cond::TokenKind::Error => TokenKind::Error,
    }
}

fn completion_kind(kind: cond::CompletionKind) -> CompletionKind {
    match kind {
        cond::CompletionKind::Field => CompletionKind::Field,
        cond::CompletionKind::Function => CompletionKind::Function,
        cond::CompletionKind::Record => CompletionKind::Record,
        cond::CompletionKind::Operator => CompletionKind::Operator,
        cond::CompletionKind::Value => CompletionKind::Value,
        cond::CompletionKind::Type => CompletionKind::Type,
        cond::CompletionKind::Method => CompletionKind::Method,
        cond::CompletionKind::Query => CompletionKind::Query,
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bigjson_core::kind::ContainerKind;
    use bigjson_core::limits::MESSAGE_MAX_BYTES;
    use bigjson_core::path::{FieldPath, FieldStep};
    use bigjson_core::profile::{Field, Profile, SeenType};
    use serde_json::{Value, json};
    use tempfile::TempDir;
    use tokio::time::timeout;

    use super::*;
    use crate::browse::Access;
    use crate::folders::Folders;
    use crate::server::testing::{Hooks, runtime};
    use crate::session::tab::Stops;

    /// The same as in the tests of the server.
    const PATIENCE: Duration = Duration::from_secs(20);

    /// An open file and a tab, without a server.
    struct Place {
        files: Files,
        work: Work,
        tab: Arc<Tab>,
        file: FileId,
        _folder: TempDir,
    }

    impl Place {
        fn new() -> Self {
            let folder = tempfile::tempdir().expect("a temporary folder");
            let path = folder.path().join("a.jsonl");
            std::fs::write(&path, "{\"a\":1}\n").expect("it is written");
            let folders = Folders::under(&folder.path().join("data"), folder.path());
            let access = Access::new(&[], &folders).expect("no roots");
            let hooks = Hooks {
                no_watcher: true,
                ..Hooks::default()
            };
            let work = Work::new();
            let files = Files::new(folders, access, false, work.clone(), hooks);
            let file = files.open(&path, None).expect("it opens").id();
            let tab = files.hub().add_tab().expect("it runs");
            Self {
                files,
                work,
                tab,
                file,
                _folder: folder,
            }
        }

        /// A request that is at work, and what becomes of it.
        fn ask(&self, id: u64) -> tokio::task::JoinHandle<Result<(), Failure>> {
            self.ask_with(id, "a".to_owned()).1
        }

        fn ask_with(
            &self,
            id: u64,
            text: String,
        ) -> (Arc<Call>, tokio::task::JoinHandle<Result<(), Failure>>) {
            self.ask_for(id, text, true)
        }

        fn ask_for(
            &self,
            id: u64,
            text: String,
            tree: bool,
        ) -> (Arc<Call>, tokio::task::JoinHandle<Result<(), Failure>>) {
            let call = self.tab.begin(id, Stops::Never).expect("there is room");
            let begun = Arc::clone(&call);
            let request = Analyze {
                file: self.file,
                container: ContainerPath(Vec::new()),
                text,
                cursor: 1,
                tree,
                more: Vec::new(),
            };
            let (files, work) = (self.files.clone(), self.work.clone());
            let tab = Arc::clone(&self.tab);
            let end = tokio::spawn(async move {
                let result = work_off(&files, &work, &tab, &call, request).await;
                if let Err(failure) = &result {
                    tab.fail(&call, failure);
                }
                result
            });
            (begun, end)
        }

        async fn message(&self) -> Value {
            let text = timeout(PATIENCE, self.tab.next()).await;
            let text = text.expect("no message came").expect("the tab is open");
            serde_json::from_str(&text).expect("a message is JSON")
        }
    }

    impl Drop for Place {
        fn drop(&mut self) {
            self.files.stop();
        }
    }

    #[test]
    fn an_older_request_ends_with_cancelled() {
        let runtime = runtime().expect("a runtime");
        runtime.block_on(async {
            let place = Place::new();
            let all = place.work.conditions.available_permits();
            let all = u32::try_from(all).expect("they are few");
            let held = place.work.conditions.acquire_many(all).await;
            let held = held.expect("nobody closes it");
            let ends: Vec<_> = (1..=3).map(|id| place.ask(id)).collect();
            let mut cancelled = Vec::new();
            for _ in 0..2 {
                let message = place.message().await;
                assert_eq!(message["code"], "cancelled", "{message}");
                cancelled.push(message["re"].as_u64().expect("an id"));
            }
            cancelled.sort_unstable();
            assert_eq!(cancelled, [1, 2]);
            drop(held);
            let answer = place.message().await;
            assert_eq!((&answer["re"], &answer["error"]), (&json!(3), &json!(null)));
            for end in ends {
                let end = timeout(PATIENCE, end).await.expect("it ends");
                let _ = end.expect("no panic");
            }
        });
    }

    /// The lists under the boxes ask while the filter is looked at.
    #[test]
    fn a_list_does_not_replace_the_check() {
        let runtime = runtime().expect("a runtime");
        runtime.block_on(async {
            let place = Place::new();
            let all = place.work.conditions.available_permits();
            let all = u32::try_from(all).expect("they are few");
            let held = place.work.conditions.acquire_many(all).await;
            let held = held.expect("nobody closes it");
            let ask = |id, tree| place.ask_for(id, "a".to_owned(), tree).1;
            let mut ends = vec![ask(1, true), ask(2, false)];
            // A second one of either kind ends its first, and only that one.
            for (id, tree, older) in [(3, false, 2), (4, true, 1)] {
                ends.push(ask(id, tree));
                let message = place.message().await;
                assert_eq!(message["code"], "cancelled", "{message}");
                assert_eq!(message["re"], older, "{message}");
            }
            drop(held);
            let mut answers = [place.message().await, place.message().await];
            answers.sort_by_key(|answer| answer["re"].as_u64());
            let trees = answers.map(|answer| (answer["re"].clone(), answer["tree"].is_object()));
            assert_eq!(trees, [(json!(3), false), (json!(4), true)]);
            for end in ends {
                let _ = timeout(PATIENCE, end).await.expect("it ends");
            }
        });
    }

    #[test]
    fn a_tab_that_goes_stops_waiting() {
        let runtime = runtime().expect("a runtime");
        runtime.block_on(async {
            let place = Place::new();
            let all = place.work.conditions.available_permits();
            let all = u32::try_from(all).expect("they are few");
            let _held = place.work.conditions.acquire_many(all).await;
            let end = place.ask(1);
            place.tab.close();
            let end = timeout(PATIENCE, end).await.expect("it ends");
            assert_eq!(end.expect("no panic"), Ok(()));
        });
    }

    /// Also the way to its container.
    #[test]
    fn the_work_of_an_older_request_is_stopped() {
        let runtime = runtime().expect("a runtime");
        runtime.block_on(async {
            let place = Place::new();
            let all = u32::try_from(place.work.conditions.available_permits());
            let all = all.expect("they are few");
            let _held = place.work.conditions.acquire_many(all).await;
            let (older, end) = place.ask_with(1, "a".to_owned());
            assert!(!older.cancel.is_cancelled());
            let (newer, _) = place.ask_with(2, "a".to_owned());
            let end = timeout(PATIENCE, end).await.expect("it ends");
            assert!(end.expect("no panic").is_err());
            assert!(older.cancel.is_cancelled());
            assert!(!newer.cancel.is_cancelled());
        });
    }

    #[test]
    fn a_text_that_is_too_long_takes_no_place() {
        let runtime = runtime().expect("a runtime");
        runtime.block_on(async {
            let place = Place::new();
            let all = u32::try_from(place.work.conditions.available_permits());
            let all = all.expect("they are few");
            let _held = place.work.conditions.acquire_many(all).await;
            let (_call, end) = place.ask_with(1, "a".repeat(MIB as usize + 1));
            let end = timeout(PATIENCE, end).await.expect("it waits for a place");
            let failure = end.expect("no panic").expect_err("it is too long");
            assert_eq!(failure.code(), ErrorCode::Filter);
        });
    }

    fn message_bytes(answer: &AnalyzeAnswer) -> usize {
        serde_json::to_vec(answer).expect("JSON").len()
    }

    #[test]
    fn a_long_answer_is_cut() {
        let most = 10 * MIB as usize;
        let text = "(".repeat(MIB as usize);
        let answer = converted(cond::analyze(&text, 0, ContainerKind::List, None));
        assert_eq!(answer.tokens.len(), TOKENS_MAX);
        assert!(answer.error.is_some());
        assert!(message_bytes(&answer) < most);

        let field = |number: usize| Field {
            path: FieldPath(vec![FieldStep::Key(format!(
                "{number}{}",
                "\u{1}".repeat(4_000)
            ))]),
            presence: 1.0,
            types: vec![(SeenType::Null, 1.0)],
            values: Vec::new(),
            numbers: None,
            format: None,
        };
        let profile = Profile {
            fields: (0..300).map(field).collect(),
            ..Profile::default()
        };
        let answer = converted(cond::analyze("", 0, ContainerKind::List, Some(&profile)));
        assert!(answer.completions.len() > 10);
        assert!(message_bytes(&answer) < most);
    }

    /// Nothing is cut out of a tree, so the longest one must fit beside the rest.
    #[test]
    fn the_largest_tree_fits_into_a_message() {
        let most = MIB as usize;
        let list = |item: &str| {
            let items = vec![item; (most - 8) / (item.len() + 1)].join(",");
            format!("a in [{items}]")
        };
        let texts = [
            list("1"),
            list("\"\""),
            format!("a == \"{}\"", "\\\"".repeat(most / 2 - 4)),
            format!("\"{}\" == a", "\\\"".repeat(most / 2 - 4)),
        ];
        for text in texts {
            assert!(text.len() <= most);
            let worked = std::thread::Builder::new().stack_size(cond::STACK_BYTES);
            let worked = worked.spawn(move || {
                let analysis = cond::analyze(&text, 0, ContainerKind::List, None);
                assert!(analysis.error.is_none(), "{}", &text[..20]);
                let form = cond::form(&text).expect("it has few nodes");
                AnalyzeAnswer {
                    tree: Some(node(&text, form)),
                    ..converted(analysis)
                }
            });
            let answer = worked.expect("a thread").join().expect("no panic");
            let bytes = message_bytes(&answer) + COMPLETIONS_MAX_BYTES;
            assert!(bytes < MESSAGE_MAX_BYTES as usize, "{bytes}");
        }
    }

    #[test]
    fn every_value_is_passed_on() {
        let kinds = [
            (cond::OperandKind::Text, "text"),
            (cond::OperandKind::Number, "number"),
            (cond::OperandKind::Boolean, "bool"),
            (cond::OperandKind::Null, "null"),
            (cond::OperandKind::Date, "date"),
            (cond::OperandKind::Pattern, "pattern"),
            (cond::OperandKind::Kind, "kind"),
            (cond::OperandKind::Field, "field"),
        ];
        for (kind, name) in kinds {
            assert_eq!(json!(value_kind(kind)), name);
        }
    }

    #[test]
    fn every_kind_is_passed_on() {
        let tokens = [
            (cond::TokenKind::Field, "field"),
            (cond::TokenKind::Dot, "dot"),
            (cond::TokenKind::Meta, "meta"),
            (cond::TokenKind::Function, "func"),
            (cond::TokenKind::Keyword, "keyword"),
            (cond::TokenKind::Kind, "kind"),
            (cond::TokenKind::Boolean, "bool"),
            (cond::TokenKind::Null, "null"),
            (cond::TokenKind::String, "string"),
            (cond::TokenKind::Number, "number"),
            (cond::TokenKind::Date, "date"),
            (cond::TokenKind::Regex, "regex"),
            (cond::TokenKind::Operator, "op"),
            (cond::TokenKind::Punctuation, "punct"),
            (cond::TokenKind::Name, "name"),
            (cond::TokenKind::Comment, "comment"),
            (cond::TokenKind::Error, "error"),
        ];
        for (kind, name) in tokens {
            assert_eq!(json!(token_kind(kind)), name);
        }
        let offers = [
            (cond::CompletionKind::Field, "field"),
            (cond::CompletionKind::Function, "function"),
            (cond::CompletionKind::Record, "record"),
            (cond::CompletionKind::Operator, "operator"),
            (cond::CompletionKind::Value, "value"),
            (cond::CompletionKind::Type, "type"),
            (cond::CompletionKind::Method, "method"),
            (cond::CompletionKind::Query, "query"),
        ];
        for (kind, name) in offers {
            assert_eq!(json!(completion_kind(kind)), name);
        }
    }
}
