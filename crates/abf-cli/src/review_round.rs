//! One offline author-to-reviewer handback. No account, signature or release authority.
use std::path::{Path, PathBuf};

use abf_pipeline::batch_release::{read_review_round_file, write_review_round_card};
use clap::{Args as ClapArgs, Subcommand, ValueEnum};
use serde_json::{Value, json};

use crate::authoring_io::{self as io, Result};

const CARD_CAP: u64 = 32 * 1024;
const EPUB_CAP: u64 = 128 * 1024 * 1024;

#[derive(Clone, Copy, ValueEnum)]
enum Scope { Editorial, Proofreading, Layout }

impl Scope {
    fn id(self) -> &'static str {
        match self { Self::Editorial => "editorial", Self::Proofreading => "proofreading", Self::Layout => "layout" }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum Decision { ChangesRequested, RecommendFinalize }

impl Decision {
    fn id(self) -> &'static str {
        match self { Self::ChangesRequested => "changes_requested", Self::RecommendFinalize => "recommend_finalize" }
    }
}

#[derive(Subcommand)]
enum Mode {
    /// Prepare one reviewer request referencing only exact local EPUB bytes.
    Request {
        #[arg(long)] epub: PathBuf,
        #[arg(long)] round: String,
        #[arg(long)] scope: Scope,
        #[arg(long)] out: PathBuf,
    },
    /// Record one advisory response after verifying the selected EPUB.
    Respond {
        #[arg(long)] epub: PathBuf,
        #[arg(long)] request: PathBuf,
        #[arg(long)] request_blake3: String,
        #[arg(long)] decision: Decision,
        #[arg(long)] reason: String,
        #[arg(long)] out: PathBuf,
    },
    /// Inspect status against the exact retained request and currently selected EPUB; never writes.
    Inspect {
        #[arg(long)] epub: PathBuf,
        #[arg(long)] request: PathBuf,
        #[arg(long)] request_blake3: String,
        #[arg(long)] response: PathBuf,
    },
}

#[derive(ClapArgs)]
pub(crate) struct Args {
    #[command(subcommand)]
    mode: Mode,
}

fn good_digest(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn good_round(s: &str) -> bool {
    (1..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b,b'-'|b'_'))
}
fn good_reason(s: &str) -> bool {
    !s.trim().is_empty() && s.len() <= 2400 && s.chars().count() <= 800
        && !s.chars().any(|c| c.is_control() || (c as u32 & 0xffff) >= 0xfffe
            || matches!(c, '\u{061c}'|'\u{200e}'|'\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{feff}'))
}

#[derive(PartialEq, Eq)]
struct Artifact { digest: String, bytes: u64 }

fn artifact(epub: &Path) -> Result<Artifact> {
    if epub.extension().and_then(|ext| ext.to_str()) != Some("epub") { return Err("choose one explicit local .epub".into()); }
    let bytes = read_review_round_file(epub, EPUB_CAP)?;
    let scope = Path::new("review.epub");
    let book = abf_ingest::epub::normalize_epub_bytes(&bytes, scope).map_err(|_| "selected EPUB is unreadable or unsupported for local review")?;
    if !book.chapters.iter().any(|chapter| !chapter.blocks.is_empty()) {
        return Err("selected EPUB has no reviewable body".into());
    }
    Ok(Artifact { digest: abf_ir::content_fingerprint(&bytes), bytes: bytes.len() as u64 })
}

fn canonical(value: &Value) -> Result<Vec<u8>> {
    let mut bytes = serde_json::to_vec(value)?;
    bytes.push(b'\n');
    Ok(bytes)
}
fn read_card(path: &Path) -> Result<(Vec<u8>,Value)> {
    if path.extension().and_then(|ext| ext.to_str()) != Some("json") { return Err("choose one explicit local .json review card".into()); }
    let bytes = read_review_round_file(path, CARD_CAP)?;
    let value: Value = serde_json::from_slice(&bytes).map_err(|_| "invalid review card JSON")?;
    if canonical(&value)? != bytes { return Err("review card must be the exact original command output, not a reformatted or duplicate-field copy".into()); }
    Ok((bytes,value))
}

fn card_artifact(card: &Value) -> Result<Artifact> {
    let digest = card["epub_blake3"].as_str().filter(|s| good_digest(s)).ok_or("invalid review EPUB digest")?;
    let bytes = card["epub_bytes"].as_u64().filter(|s| (1..=EPUB_CAP).contains(s)).ok_or("invalid review EPUB byte count")?;
    Ok(Artifact { digest:digest.into(), bytes })
}
fn load_request(path: &Path, expected_digest: &str) -> Result<(Value, Artifact)> {
    let (bytes, request) = read_card(path)?;
    if !good_digest(expected_digest) || abf_ir::content_fingerprint(&bytes) != expected_digest {
        return Err("request does not match the separately retained review request digest".into());
    }
    io::object(&request, &["schema_version","kind","round","scope","epub_blake3","epub_bytes"])?;
    if request["schema_version"] != 1 || request["kind"] != "offline_editorial_request"
        || !request["round"].as_str().is_some_and(good_round)
        || !matches!(request["scope"].as_str(), Some("editorial"|"proofreading"|"layout"))
    {
        return Err("invalid editorial review request schema".into());
    }
    let selected = card_artifact(&request)?;
    Ok((request,selected))
}

fn emit(value: &Value) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

pub(crate) fn run(args: Args) -> Result<()> {
    match args.mode {
        Mode::Request { epub, round, scope, out } => {
            if !good_round(&round) { return Err("round must be 1–64 ASCII letters, digits, dashes or underscores".into()); }
            let proof = artifact(&epub)?;
            let request = json!({"schema_version":1,"kind":"offline_editorial_request","round":round,"scope":scope.id(),
                "epub_blake3":proof.digest,"epub_bytes":proof.bytes});
            let bytes = canonical(&request)?;
            write_review_round_card(&out,&bytes)?;
            emit(&json!({"request_blake3":abf_ir::content_fingerprint(&bytes),
                "scope":scope.id(),"status":"request_created","publication_approved":false}))
        }
        Mode::Respond { epub, request, request_blake3, decision, reason, out } => {
            if !good_reason(&reason) { return Err("reason must be nonempty plain text within 800 characters and 2400 UTF-8 bytes".into()); }
            let (_, bound) = load_request(&request,&request_blake3)?;
            if artifact(&epub)? != bound { return Err("selected EPUB does not match the exact requested review edition".into()); }
            let response = json!({"schema_version":1,"kind":"offline_editorial_response","request_blake3":request_blake3,
                "epub_blake3":bound.digest,"epub_bytes":bound.bytes,"decision":decision.id(),"reason":reason});
            let bytes = canonical(&response)?;
            write_review_round_card(&out,&bytes)?;
            emit(&json!({"response_blake3":abf_ir::content_fingerprint(&bytes),
                "status":"unverified_endorsement_recorded","reviewer_identity_verified":false,
                "publication_approved":false}))
        }
        Mode::Inspect { epub, request, request_blake3, response } => {
            let (request,bound) = load_request(&request,&request_blake3)?;
            let (bytes,response) = read_card(&response)?;
            io::object(&response, &["schema_version","kind","request_blake3","epub_blake3","epub_bytes","decision","reason"])?;
            if response["schema_version"] != 1 || response["kind"] != "offline_editorial_response"
                || !response["request_blake3"].as_str().is_some_and(good_digest)
                || !matches!(response["decision"].as_str(), Some("changes_requested"|"recommend_finalize"))
                || !response["reason"].as_str().is_some_and(good_reason)
            {
                return Err("invalid editorial review response schema".into());
            }
            let response_edition = card_artifact(&response)?;
            let current = response["request_blake3"] == request_blake3 && response_edition == bound && artifact(&epub)? == bound;
            let result = json!({"read_only":true,"status":if current {"current"} else {"stale"},
                "round":request["round"],"scope":request["scope"],"request_blake3":request_blake3,
                "response_blake3":abf_ir::content_fingerprint(&bytes),
                "decision":if current { response["decision"].clone() } else { Value::Null },
                "unverified_reason":if current { response["reason"].clone() } else { Value::Null },
                "reviewer_identity_verified":false,"authority_to_finalize":false,"publication_approved":false});
            emit(&result)?;
            if !current { return Err("review response is stale for the selected request or EPUB; no decision was applied".into()); }
            Ok(())
        }
    }
}
