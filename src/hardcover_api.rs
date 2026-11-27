//! Client for the Hardcover GraphQL API (https://docs.hardcover.app/).
//!
//! The API is Hasura-style: POST {"query": ..., "variables": ...} to the GraphQL
//! endpoint with an `Authorization: Bearer <token>` header. The token is a personal
//! access token from https://hardcover.app/account/api/keys/new — the read-only
//! fallback needs the read scopes `read:me`, `read:library` and `read:catalog`;
//! the opt-in writes (edition switch, shelf dedup) additionally need `write:library`.
//!
//! Reads are always available; writes are opt-in per run and degrade gracefully:
//! a 403 `insufficient_scope` naming `write:library` disables further write
//! attempts for the run (see `is_missing_scope`). All response parsing lives in
//! free functions (`parse_*`) so it can be tested against fixture JSON without
//! network access.

use serde_json::{Value, json};
use std::fmt;
use std::time::Duration;

pub const GRAPHQL_ENDPOINT: &str = "https://api.hardcover.app/v1/graphql";
pub const TOKEN_ENV_VAR: &str = "HARDCOVER_API_TOKEN";
/// Optional override of the GraphQL endpoint (used by tests to point at a local
/// fake server).
pub const ENDPOINT_ENV_VAR: &str = "HARDCOVER_API_ENDPOINT";

/// Hardcover reading status IDs (docs: "User Books" schema page).
pub const STATUS_WANT_TO_READ: i64 = 1;
pub const STATUS_CURRENTLY_READING: i64 = 2;
pub const STATUS_READ: i64 = 3;
pub const STATUS_PAUSED: i64 = 4;
pub const STATUS_DID_NOT_FINISH: i64 = 5;
pub const STATUS_IGNORED: i64 = 6;

/// Scopes a token needs for the read-only fallback (surfaced in error hints).
pub const REQUIRED_SCOPES: &str = "read:me, read:library, read:catalog";
/// Additional scope that enables the opt-in writes (edition switch / shelf dedup).
pub const WRITE_SCOPE: &str = "write:library";

/// True when the API rejected a request for lacking the given scope (403
/// `insufficient_scope` responses name the missing scope in the body/hint).
pub fn is_missing_scope(e: &ApiError, scope: &str) -> bool {
    e.status == Some(403) && e.message.contains(scope)
}

/// True when the API rejected a write because the token cannot write at all:
/// either a 403 `insufficient_scope` naming `write:library`, or a 403
/// `unsupported_operation` ("Not available to API token"). Both mean writes
/// are disabled for the rest of the run, not just one failed action.
pub fn is_write_unavailable(e: &ApiError) -> bool {
    if e.status != Some(403) {
        return false;
    }
    is_missing_scope(e, WRITE_SCOPE)
        || e.message.contains("unsupported_operation")
        || e.message.contains("Not available to API token")
}

pub const MAX_RETRIES_429: u32 = 4;
pub const DEFAULT_RETRY_AFTER_SECS: u64 = 5;
/// Row cap for the `editions` query per the API docs.
pub const EDITIONS_QUERY_LIMIT: i64 = 5000;

#[derive(Debug, Clone, PartialEq)]
pub struct ApiError {
    pub message: String,
    pub status: Option<u16>,
}

impl ApiError {
    pub fn new(message: impl Into<String>, status: Option<u16>) -> Self {
        ApiError {
            message: message.into(),
            status,
        }
    }
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.status {
            Some(code) => write!(f, "HTTP {}: {}", code, self.message),
            None => write!(f, "{}", self.message),
        }
    }
}

impl std::error::Error for ApiError {}

/// A specific published version of a Book — ISBN, publisher, format.
#[derive(Debug, Clone, PartialEq)]
pub struct Edition {
    pub id: i64,
    pub book_id: i64,
    pub title: Option<String>,
    pub isbn_10: String,
    pub isbn_13: String,
    pub format: Option<String>,
    /// Catalog state (pending, linking, linked, normalized, error, duplicate).
    pub state: Option<String>,
    pub book_slug: Option<String>,
}

impl Edition {
    /// True if this edition carries the given ISBN in either ISBN-10 or
    /// ISBN-13 form (the two are converted, so format differences don't
    /// hide a match).
    pub fn matches_isbn(&self, isbn: &str) -> bool {
        crate::utils::isbn_pair_matches(&self.isbn_10, &self.isbn_13, isbn)
    }

    /// True when the edition is in a final, usable catalog state (not a
    /// duplicate/error/pending record).
    pub fn is_usable(&self) -> bool {
        matches!(
            self.state.as_deref(),
            None | Some("linked") | Some("normalized")
        )
    }

    pub fn label(&self) -> String {
        let mut parts = Vec::new();
        if let Some(t) = &self.title {
            parts.push(t.clone());
        }
        if !self.isbn_13.is_empty() {
            parts.push(format!("ISBN-13 {}", self.isbn_13));
        } else if !self.isbn_10.is_empty() {
            parts.push(format!("ISBN-10 {}", self.isbn_10));
        }
        if let Some(f) = &self.format {
            parts.push(f.clone());
        }
        if parts.is_empty() {
            format!("edition {}", self.id)
        } else {
            parts.join(" — ")
        }
    }
}

/// One hit from the Typesense-backed `search(query_type: "Book")` query.
#[derive(Debug, Clone, PartialEq)]
pub struct BookSearchHit {
    pub book_id: i64,
    pub title: String,
    pub author_names: Vec<String>,
    pub alternative_titles: Vec<String>,
    pub isbns: Vec<String>,
    pub slug: String,
}

impl BookSearchHit {
    /// True if any of the book's known ISBNs matches the given ISBN in either
    /// ISBN-10 or ISBN-13 form — positive same-book evidence.
    pub fn carries_isbn(&self, isbn: &str) -> bool {
        if isbn.is_empty() {
            return false;
        }
        let variants = crate::utils::isbn_variants(isbn);
        self.isbns.iter().any(|i| variants.contains(i))
    }
}

/// A Book (the conceptual work) with its editions and authors.
#[derive(Debug, Clone, PartialEq)]
pub struct BookDetails {
    pub id: i64,
    pub title: String,
    pub slug: String,
    pub author_names: Vec<String>,
    pub editions: Vec<Edition>,
    pub default_edition_id: Option<i64>,
}

impl BookDetails {
    /// The edition carrying the given ISBN, falling back to the default edition.
    pub fn edition_for_isbn(&self, isbn: &str) -> Option<&Edition> {
        self.editions
            .iter()
            .find(|e| e.is_usable() && e.matches_isbn(isbn))
            .or_else(|| {
                self.editions
                    .iter()
                    .find(|e| Some(e.id) == self.default_edition_id && e.is_usable())
            })
    }
}

/// An entry on one of the user's shelves (`me { user_books }`).
#[derive(Debug, Clone, PartialEq)]
pub struct UserBook {
    pub id: i64,
    pub book_id: i64,
    pub edition_id: i64,
    pub status_id: i64,
    pub book_title: Option<String>,
    pub edition_isbn_10: String,
    pub edition_isbn_13: String,
    /// Row data used to pick the dedup survivor (kept when others are deleted).
    pub has_review: bool,
    pub rating: Option<f64>,
    pub updated_at: Option<String>,
}

impl UserBook {
    pub fn status_name(&self) -> &'static str {
        status_name(self.status_id)
    }

    /// True if this shelf entry's edition carries the given ISBN in either form.
    pub fn matches_isbn(&self, isbn: &str) -> bool {
        crate::utils::isbn_pair_matches(&self.edition_isbn_10, &self.edition_isbn_13, isbn)
    }
}

pub fn status_name(status_id: i64) -> &'static str {
    match status_id {
        STATUS_WANT_TO_READ => "Want to Read",
        STATUS_CURRENTLY_READING => "Currently Reading",
        STATUS_READ => "Read",
        STATUS_PAUSED => "Paused",
        STATUS_DID_NOT_FINISH => "Did Not Finish",
        STATUS_IGNORED => "Ignored",
        _ => "Unknown",
    }
}

/// Permanent Hardcover links that survive slug changes (docs: "Linking to
/// Resources by ID").
pub fn book_link(book_id: i64) -> String {
    format!("https://hardcover.app/id/book/{}", book_id)
}

pub fn edition_link(edition_id: i64) -> String {
    format!("https://hardcover.app/id/edition/{}", edition_id)
}

/// How to query the catalog `search` endpoint. `fields`/`weights`/`typos` are
/// comma-separated lists applied to the searched fields; when all are `None`
/// the API uses its website defaults (title, isbns, series_names, author_names,
/// alternative_titles with typo tolerance 0 on `isbns`).
#[derive(Debug, Clone, PartialEq)]
pub struct SearchOptions {
    pub per_page: i64,
    pub max_pages: i64,
    pub fields: Option<String>,
    pub weights: Option<String>,
    pub typos: Option<String>,
}

impl SearchOptions {
    /// Exact ISBN lookup: search only the `isbns` field with zero typo
    /// tolerance, a single page.
    pub fn exact_isbn() -> Self {
        SearchOptions {
            per_page: 10,
            max_pages: 1,
            fields: Some("isbns".to_string()),
            weights: Some("1".to_string()),
            typos: Some("0".to_string()),
        }
    }

    /// Title+author search using the API defaults, up to two pages.
    pub fn title_author() -> Self {
        SearchOptions {
            per_page: 10,
            max_pages: 2,
            fields: None,
            weights: None,
            typos: None,
        }
    }
}

/// The seam the resolver codes against; tests inject a fake implementation.
pub trait HardcoverApi {
    /// Editions carrying any of the given ISBNs (pass all 10/13 variants).
    /// Implementations batch internally up to the API row cap.
    fn editions_by_isbns(&self, isbns: &[String]) -> Result<Vec<Edition>, ApiError>;
    fn search_books(&self, query: &str, opts: &SearchOptions) -> Result<Vec<BookSearchHit>, ApiError>;
    fn book_details(&self, book_id: i64) -> Result<Option<BookDetails>, ApiError>;
    /// All of the authenticated user's shelf entries, all statuses, paged.
    fn my_user_books(&self) -> Result<Vec<UserBook>, ApiError>;
    /// Opt-in write: set a shelf entry's edition (`update_user_book` with
    /// `_set: { edition_id }` — touches only that field). Needs `write:library`.
    fn set_user_book_edition(&self, user_book_id: i64, edition_id: i64) -> Result<(), ApiError>;
    /// Opt-in write: remove a shelf entry (`delete_user_book`, the same
    /// action the official clients send on "remove from library"; irreversible
    /// for the row). Needs `write:library`.
    fn delete_user_book(&self, user_book_id: i64) -> Result<(), ApiError>;
    /// Opt-in write: add a book to a shelf (`insert_user_book`); returns
    /// the new shelf entry's id. Needs `write:library`.
    fn add_user_book(&self, book_id: i64, edition_id: i64, status_id: i64) -> Result<i64, ApiError>;
    /// Number of API requests issued so far (for run summaries).
    fn request_count(&self) -> u64 {
        0
    }
}

/// Load the API token: a real environment variable wins over a `.env` file in the
/// current working directory. The token is never written to disk by this tool.
pub fn load_api_token() -> Result<String, String> {
    if let Ok(t) = std::env::var(TOKEN_ENV_VAR) {
        let t = t.trim().to_string();
        if !t.is_empty() {
            return Ok(t);
        }
    }
    if let Ok(contents) = std::fs::read_to_string(".env")
        && let Some(token) = parse_env_file(&contents)
    {
        return Ok(token);
    }
    Err(format!(
        "No Hardcover API token found. Set {} as an environment variable or in a .env file \
         in the current directory. Required scopes: {} \
         (create one at https://hardcover.app/account/api/keys/new?scope=read:me+read:library+read:catalog; \
         add {} to also enable edition-switch/dedup writes).",
        TOKEN_ENV_VAR, REQUIRED_SCOPES, WRITE_SCOPE
    ))
}

/// Parse a dotenv-style file, returning the value for HARDCOVER_API_TOKEN.
pub fn parse_env_file(contents: &str) -> Option<String> {
    for line in contents.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line);
        if let Some((key, value)) = line.split_once('=')
            && key.trim() == TOKEN_ENV_VAR
        {
            let value = value.trim().trim_matches('"').trim_matches('\'');
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// GraphQL documents. Query root names follow the published Hasura-style schema
// (https://docs.hardcover.app/api/graphql/schemas/); they are centralized here
// so they can be adjusted in one place if the API changes.
// ---------------------------------------------------------------------------

const Q_EDITIONS_BY_ISBN: &str = r#"
query EditionsByIsbn($isbns: [String!]!) {
  editions(where: { _or: [{ isbn_13: { _in: $isbns } }, { isbn_10: { _in: $isbns } }] }, limit: 5000, order_by: [{ id: asc }]) {
    id book_id title isbn_10 isbn_13 edition_format state
    book { id slug }
  }
}
"#;

const Q_SEARCH_BOOKS: &str = r#"
query SearchBooks($q: String!, $page: Int!, $per_page: Int!, $fields: String, $weights: String, $typos: String) {
  search(query: $q, query_type: "Book", per_page: $per_page, page: $page, fields: $fields, weights: $weights, typos: $typos) {
    results
  }
}
"#;

const Q_BOOK_DETAILS: &str = r#"
query BookDetails($id: Int!) {
  books(where: { id: { _eq: $id } }, limit: 1) {
    id title slug cached_default_edition_id
    contributions { author { name } }
    editions(limit: 100) { id book_id title isbn_10 isbn_13 edition_format state }
  }
}
"#;

const Q_MY_USER_BOOKS: &str = r#"
query MyUserBooks($limit: Int!, $offset: Int!) {
  me {
    user_books(limit: $limit, offset: $offset, order_by: [{ id: asc }]) {
      id book_id edition_id status_id has_review rating updated_at
      book { title slug }
      edition { id isbn_10 isbn_13 }
    }
  }
}
"#;

// The token-available library mutations are the singular custom root fields
// (insert_user_book / update_user_book / delete_user_book — the operations the
// write:library scope grants in https://api.hardcover.app/capabilities.json).
// The Hasura-style *_one / *_by_pk variants are NOT available to API tokens and
// answer 403 unsupported_operation.
const M_UPDATE_USER_BOOK_EDITION: &str = r#"
mutation UpdateUserBookEdition($id: Int!, $edition: Int!) {
  update_user_book(id: $id, object: { edition_id: $edition }) {
    id
    error
  }
}
"#;

const M_DELETE_USER_BOOK: &str = r#"
mutation DeleteUserBook($id: Int!) {
  delete_user_book(id: $id) {
    id
  }
}
"#;

const M_INSERT_USER_BOOK: &str = r#"
mutation InsertUserBook($book: Int!, $edition: Int!, $status: Int!) {
  insert_user_book(object: { book_id: $book, edition_id: $edition, status_id: $status }) {
    id
    error
  }
}
"#;

/// Whether a 429 should be retried given the attempts made so far.
pub fn should_retry_429(attempt: u32) -> bool {
    attempt < MAX_RETRIES_429
}

/// Parse a Retry-After header value (seconds) into a wait time.
pub fn retry_after_secs(header: Option<&str>) -> u64 {
    header
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(DEFAULT_RETRY_AFTER_SECS)
}

pub struct HttpHardcoverApi {
    token: String,
    endpoint: String,
    agent: ureq::Agent,
    requests: std::sync::atomic::AtomicU64,
}

impl HttpHardcoverApi {
    pub fn new(token: String) -> Self {
        let endpoint = std::env::var(ENDPOINT_ENV_VAR)
            .ok()
            .filter(|e| !e.trim().is_empty())
            .unwrap_or_else(|| GRAPHQL_ENDPOINT.to_string());
        Self::with_endpoint(token, &endpoint)
    }

    pub fn with_endpoint(token: String, endpoint: &str) -> Self {
        let config = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(30)))
            .build();
        HttpHardcoverApi {
            token,
            endpoint: endpoint.to_string(),
            agent: config.into(),
            requests: std::sync::atomic::AtomicU64::new(0),
        }
    }

    /// Execute a GraphQL document, retrying 429s with Retry-After backoff.
    /// Returns the `data` object; GraphQL-level errors become ApiError.
    pub fn graphql(&self, query: &str, variables: Value) -> Result<Value, ApiError> {
        let body = json!({ "query": query, "variables": variables });
        let mut attempt: u32 = 0;
        loop {
            self.requests
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let mut resp = self
                .agent
                .post(&self.endpoint)
                .header("Content-Type", "application/json")
                .header("Authorization", format!("Bearer {}", self.token))
                .header(
                    "User-Agent",
                    "sg_to_gd (https://github.com/mhallfors/sg_to_gd)",
                )
                .send_json(&body)
                .map_err(|e| ApiError::new(e.to_string(), None))?;

            let status = resp.status().as_u16();
            let text = resp
                .body_mut()
                .read_to_string()
                .map_err(|e| ApiError::new(e.to_string(), Some(status)))?;

            if status == 429 {
                attempt += 1;
                if !should_retry_429(attempt) {
                    return Err(ApiError::new(
                        format!(
                            "rate limited after {} retries: {}",
                            MAX_RETRIES_429,
                            truncate(&text)
                        ),
                        Some(status),
                    ));
                }
                let wait = retry_after_secs(
                    resp.headers()
                        .get("retry-after")
                        .and_then(|v| v.to_str().ok()),
                );
                std::thread::sleep(Duration::from_secs(wait));
                continue;
            }

            if !(200..300).contains(&status) {
                let mut hint = String::new();
                if status == 401 || status == 403 {
                    hint = format!(
                        " (check that your token has the required scopes: {})",
                        REQUIRED_SCOPES
                    );
                    // A 403 insufficient_scope response names the missing scope,
                    // either top-level or nested under errors/extensions.
                    if let Ok(v) = serde_json::from_str::<Value>(&text) {
                        let scope = v
                            .get("scope")
                            .and_then(|s| s.as_str())
                            .or_else(|| {
                                v.get("errors").and_then(|e| e.as_array()).and_then(|arr| {
                                    arr.first().and_then(|e| {
                                        e.get("scope")
                                            .and_then(|s| s.as_str())
                                            .or_else(|| {
                                                e.get("extensions")
                                                    .and_then(|x| x.get("scope"))
                                                    .and_then(|s| s.as_str())
                                            })
                                    })
                                })
                            });
                        if let Some(scope) = scope {
                            hint = format!(" (missing scope: {})", scope);
                        }
                    }
                }
                return Err(ApiError::new(
                    format!("{}{}", truncate(&text), hint),
                    Some(status),
                ));
            }

            let value: Value = serde_json::from_str(&text).map_err(|e| {
                ApiError::new(format!("invalid JSON response: {}", e), Some(status))
            })?;
            if let Some(errors) = value.get("errors")
                && !errors.as_array().map(|a| a.is_empty()).unwrap_or(true)
            {
                return Err(ApiError::new(
                    format!("GraphQL errors: {}", errors),
                    Some(status),
                ));
            }
            return Ok(value.get("data").cloned().unwrap_or(Value::Null));
        }
    }
}

impl HardcoverApi for HttpHardcoverApi {
    fn editions_by_isbns(&self, isbns: &[String]) -> Result<Vec<Edition>, ApiError> {
        let mut all = Vec::new();
        for chunk in isbns.chunks(EDITIONS_QUERY_LIMIT as usize) {
            if chunk.is_empty() {
                continue;
            }
            let data = self.graphql(Q_EDITIONS_BY_ISBN, json!({ "isbns": chunk }))?;
            all.extend(parse_editions(&data));
        }
        Ok(all)
    }

    fn search_books(&self, query: &str, opts: &SearchOptions) -> Result<Vec<BookSearchHit>, ApiError> {
        let mut all = Vec::new();
        let mut page: i64 = 1;
        loop {
            let data = self.graphql(
                Q_SEARCH_BOOKS,
                json!({
                    "q": query,
                    "page": page,
                    "per_page": opts.per_page,
                    "fields": opts.fields,
                    "weights": opts.weights,
                    "typos": opts.typos,
                }),
            )?;
            let hits = parse_search_hits(&data);
            let count = hits.len() as i64;
            all.extend(hits);
            if count < opts.per_page || page >= opts.max_pages {
                break;
            }
            page += 1;
        }
        Ok(all)
    }

    fn book_details(&self, book_id: i64) -> Result<Option<BookDetails>, ApiError> {
        let data = self.graphql(Q_BOOK_DETAILS, json!({ "id": book_id }))?;
        Ok(parse_book_details(&data))
    }

    fn my_user_books(&self) -> Result<Vec<UserBook>, ApiError> {
        let mut all = Vec::new();
        let limit: i64 = 500;
        let mut offset: i64 = 0;
        loop {
            let data =
                self.graphql(Q_MY_USER_BOOKS, json!({ "limit": limit, "offset": offset }))?;
            let page = parse_user_books(&data);
            let count = page.len() as i64;
            all.extend(page);
            if count < limit {
                break;
            }
            offset += limit;
        }
        Ok(all)
    }

    fn set_user_book_edition(&self, user_book_id: i64, edition_id: i64) -> Result<(), ApiError> {
        // Mutations are issued sequentially by the caller; only edition_id is
        // set, so status/rating/review/progress on the row are preserved.
        let data = self.graphql(
            M_UPDATE_USER_BOOK_EDITION,
            json!({ "id": user_book_id, "edition": edition_id }),
        )?;
        if mutation_returned_row(&data, "update_user_book", user_book_id) {
            Ok(())
        } else {
            Err(ApiError::new(
                format!("update_user_book returned no row for id {}", user_book_id),
                None,
            ))
        }
    }

    fn delete_user_book(&self, user_book_id: i64) -> Result<(), ApiError> {
        let data = self
            .graphql(M_DELETE_USER_BOOK, json!({ "id": user_book_id }))?;
        if mutation_returned_row(&data, "delete_user_book", user_book_id) {
            Ok(())
        } else {
            Err(ApiError::new(
                format!("delete_user_book returned no row for id {}", user_book_id),
                None,
            ))
        }
    }

    fn add_user_book(&self, book_id: i64, edition_id: i64, status_id: i64) -> Result<i64, ApiError> {
        let data = self.graphql(
            M_INSERT_USER_BOOK,
            json!({ "book": book_id, "edition": edition_id, "status": status_id }),
        )?;
        // The singular mutation reports application-level failures in `error`;
        // a non-null error must not be read as success.
        let row = data.get("insert_user_book");
        let err = row
            .and_then(|r| r.get("error"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        match row.and_then(|r| r.get("id")).and_then(|v| v.as_i64()) {
            Some(id) if err.is_empty() => Ok(id),
            _ => Err(ApiError::new(
                format!("insert_user_book failed for book {} (error: {})", book_id, if err.is_empty() { "no id returned" } else { err }),
                None,
            )),
        }
    }

    fn request_count(&self) -> u64 {
        self.requests.load(std::sync::atomic::Ordering::Relaxed)
    }
}

// ---------------------------------------------------------------------------
// Response parsing (pure, unit-tested with fixtures)
// ---------------------------------------------------------------------------

fn as_string(v: Option<&Value>) -> String {
    v.and_then(|v| v.as_str()).unwrap_or("").to_string()
}

fn as_opt_string(v: Option<&Value>) -> Option<String> {
    v.and_then(|v| v.as_str()).map(|s| s.to_string())
}

fn as_str_vec(v: Option<&Value>) -> Vec<String> {
    v.and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default()
}

fn parse_edition_list(v: Option<&Value>) -> Vec<Edition> {
    v.and_then(|e| e.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|e| {
                    Some(Edition {
                        id: e.get("id")?.as_i64()?,
                        book_id: e.get("book_id")?.as_i64()?,
                        title: as_opt_string(e.get("title")),
                        isbn_10: as_string(e.get("isbn_10")),
                        isbn_13: as_string(e.get("isbn_13")),
                        format: as_opt_string(e.get("edition_format")),
                        state: as_opt_string(e.get("state")),
                        book_slug: e
                            .get("book")
                            .and_then(|b| b.get("slug"))
                            .and_then(|s| s.as_str())
                            .map(|s| s.to_string()),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_editions(data: &Value) -> Vec<Edition> {
    parse_edition_list(data.get("editions"))
}

/// The search endpoint returns Typesense hits; the document may be nested under
/// `document` or be the hit itself depending on API version — handle both.
pub fn parse_search_hits(data: &Value) -> Vec<BookSearchHit> {
    let results = data
        .get("search")
        .and_then(|s| s.get("results"))
        .and_then(|r| r.as_array());
    let Some(results) = results else {
        return Vec::new();
    };
    results
        .iter()
        .filter_map(|hit| {
            let doc = hit.get("document").unwrap_or(hit);
            let book_id = doc
                .get("id")
                .or_else(|| doc.get("book_id"))
                .and_then(|v| v.as_i64())?;
            Some(BookSearchHit {
                book_id,
                title: as_string(doc.get("title")),
                author_names: as_str_vec(doc.get("author_names")),
                alternative_titles: as_str_vec(doc.get("alternative_titles")),
                isbns: as_str_vec(doc.get("isbns")),
                slug: as_string(doc.get("slug")),
            })
        })
        .collect()
}

pub fn parse_book_details(data: &Value) -> Option<BookDetails> {
    let book = data.get("books")?.as_array()?.first()?;
    let id = book.get("id")?.as_i64()?;
    let mut author_names: Vec<String> = book
        .get("contributions")
        .and_then(|c| c.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|c| {
                    c.get("author")
                        .and_then(|a| a.get("name"))
                        .and_then(|n| n.as_str())
                })
                .map(|s| s.to_string())
                .collect()
        })
        .unwrap_or_default();
    if author_names.is_empty()
        && let Some(cached) = book.get("cached_contributors").and_then(|c| c.as_array())
    {
        author_names = cached
            .iter()
            .filter_map(|c| {
                c.get("author")
                    .and_then(|a| a.get("name"))
                    .and_then(|n| n.as_str())
            })
            .map(|s| s.to_string())
            .collect();
    }
    let editions = parse_edition_list(book.get("editions"));
    Some(BookDetails {
        id,
        title: as_string(book.get("title")),
        slug: as_string(book.get("slug")),
        author_names,
        editions,
        default_edition_id: book
            .get("cached_default_edition_id")
            .and_then(|v| v.as_i64()),
    })
}

pub fn parse_user_books(data: &Value) -> Vec<UserBook> {
    let me = data.get("me").and_then(|m| m.as_array());
    let Some(me) = me else { return Vec::new() };
    let Some(first) = me.first() else {
        return Vec::new();
    };
    first
        .get("user_books")
        .and_then(|u| u.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|u| {
                    Some(UserBook {
                        id: u.get("id")?.as_i64()?,
                        book_id: u.get("book_id")?.as_i64()?,
                        edition_id: u.get("edition_id").and_then(|v| v.as_i64()).unwrap_or(0),
                        status_id: u.get("status_id").and_then(|v| v.as_i64()).unwrap_or(0),
                        book_title: as_opt_string(u.get("book").and_then(|b| b.get("title"))),
                        edition_isbn_10: as_string(u.get("edition").and_then(|e| e.get("isbn_10"))),
                        edition_isbn_13: as_string(u.get("edition").and_then(|e| e.get("isbn_13"))),
                        has_review: u.get("has_review").and_then(|v| v.as_bool()).unwrap_or(false),
                        rating: u.get("rating").and_then(|v| v.as_f64()),
                        updated_at: as_opt_string(u.get("updated_at")),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn truncate(s: &str) -> String {
    s.chars().take(500).collect()
}

/// Strict check that a singular mutation returned the expected row with no
/// application-level error. A missing key, a null row, a mismatched id, or a
/// non-null `error` field all count as failure — for irreversible mutations a
/// malformed success response must not be read as success.
fn mutation_returned_row(data: &Value, key: &str, expected_id: i64) -> bool {
    match data.get(key) {
        Some(row) if !row.is_null() => {
            let err = row.get("error").and_then(|v| v.as_str()).unwrap_or("");
            row.get("id")
                .and_then(|v| v.as_i64())
                .map(|id| id == expected_id && err.is_empty())
                .unwrap_or(false)
        }
        _ => false,
    }
}
