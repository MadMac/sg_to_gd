use chrono::Local;
use csv::StringRecord;
use fuzzy_matcher::skim::SkimMatcherV2;
use fuzzy_matcher::FuzzyMatcher;
use serde::{Deserialize, Deserializer};
use std::fs::File;
use std::path::Path;

// Target sync mode
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Goodreads,
    Hardcover,
}

impl Target {
    pub fn as_str(&self) -> &'static str {
        match self {
            Target::Goodreads => "goodreads",
            Target::Hardcover => "hardcover",
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            Target::Goodreads => "Goodreads",
            Target::Hardcover => "Hardcover",
        }
    }
}

// Trait for shared book matching logic
pub trait TargetBook {
    fn isbn(&self) -> &str;
    fn isbn13(&self) -> &str;
    fn title(&self) -> Option<&str>;
}

#[derive(Debug, Deserialize, Clone)]
pub struct GoodreadsRow {
    #[serde(rename = "Title", default)]
    pub title: Option<String>,
    #[serde(rename = "Author", default)]
    pub author: Option<String>,
    #[serde(rename = "ISBN", deserialize_with = "clean_isbn_from_str", default)]
    pub isbn: String,
    #[serde(rename = "ISBN13", deserialize_with = "clean_isbn_from_str", default)]
    pub isbn13: String,
}

#[derive(Debug, Deserialize, Clone)]
pub struct StorygraphRow {
    #[serde(rename = "ISBN/UID", deserialize_with = "clean_isbn_from_str", default)]
    pub isbn: String,
    #[serde(rename = "Read Status", default)]
    pub read_status: String,
    #[serde(rename = "Title", default)]
    pub title: Option<String>,
    #[serde(rename = "Author", default)]
    pub author: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ExportRow {
    pub isbn: String,
    pub bookshelf: String,
    pub title: Option<String>,
    pub author: Option<String>,
    pub selected: bool,
    pub source_index: usize,
}

#[derive(Debug, Clone)]
pub struct FuzzyMatch {
    pub storygraph_index: usize,
    pub target_index: usize,
    /// Title similarity as a percentage (0.0-100.0) of the target title's
    /// self-match score
    pub similarity_score: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DuplicateResolution {
    KeepBoth,
    SkipStorygraph,
}

impl Default for GoodreadsRow {
    fn default() -> Self {
        GoodreadsRow {
            title: None,
            author: None,
            isbn: String::new(),
            isbn13: String::new(),
        }
    }
}

impl TargetBook for GoodreadsRow {
    fn isbn(&self) -> &str {
        &self.isbn
    }
    fn isbn13(&self) -> &str {
        &self.isbn13
    }
    fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }
}

// Hardcover CSV export structure
#[derive(Debug, Deserialize, Clone)]
pub struct HardcoverRow {
    #[serde(rename = "Title", default)]
    pub title: Option<String>,
    #[serde(rename = "Author", default)]
    pub author: Option<String>,
    #[serde(rename = "ISBN 10", deserialize_with = "clean_isbn_from_str", default)]
    pub isbn: String,
    #[serde(rename = "ISBN 13", deserialize_with = "clean_isbn_from_str", default)]
    pub isbn13: String,
}

impl Default for HardcoverRow {
    fn default() -> Self {
        HardcoverRow {
            title: None,
            author: None,
            isbn: String::new(),
            isbn13: String::new(),
        }
    }
}

impl TargetBook for HardcoverRow {
    fn isbn(&self) -> &str {
        &self.isbn
    }
    fn isbn13(&self) -> &str {
        &self.isbn13
    }
    fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }
}

impl Default for StorygraphRow {
    fn default() -> Self {
        StorygraphRow {
            isbn: String::new(),
            read_status: String::new(),
            title: None,
            author: None,
        }
    }
}

impl ExportRow {
    pub fn new(isbn: String, bookshelf: String, title: Option<String>, author: Option<String>, source_index: usize) -> Self {
        ExportRow {
            isbn,
            bookshelf,
            title,
            author,
            selected: true,
            source_index,
        }
    }
}

/// Strip spreadsheet formatting (`="..."`, spaces) from a raw CSV value.
fn strip_spreadsheet_formatting(s: &str) -> String {
    s.replace("=", "").replace('"', "").replace(" ", "")
}

pub fn clean_isbn_from_str<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let s: String = Deserialize::deserialize(deserializer)?;
    Ok(strip_spreadsheet_formatting(&s))
}

/// Normalize an ISBN-ish string the same way CSV values are cleaned, plus
/// hyphen removal; a lowercase trailing x in a 10-char value becomes 'X'.
fn normalize_isbn(s: &str) -> String {
    let stripped: String = strip_spreadsheet_formatting(s)
        .replace('-', "")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    if stripped.len() == 10 && stripped.ends_with('x') {
        format!("{}X", &stripped[..9])
    } else {
        stripped
    }
}

/// True if `isbn` (in either ISBN-10/13 form) equals the given isbn_10 or
/// isbn_13 value.
pub fn isbn_pair_matches(isbn_10: &str, isbn_13: &str, isbn: &str) -> bool {
    if isbn.is_empty() {
        return false;
    }
    isbn_variants(isbn)
        .iter()
        .any(|v| isbn_10 == v || isbn_13 == v)
}

fn isbn10_check_digit(first9: &str) -> Option<char> {
    if first9.len() != 9 || !first9.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let sum: u32 = first9
        .chars()
        .enumerate()
        .map(|(i, c)| (10 - i as u32) * c.to_digit(10).unwrap())
        .sum();
    let check = (11 - (sum % 11)) % 11;
    Some(if check == 10 { 'X' } else { char::from_digit(check, 10)? })
}

fn isbn13_check_digit(first12: &str) -> Option<char> {
    if first12.len() != 12 || !first12.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let sum: u32 = first12
        .chars()
        .enumerate()
        .map(|(i, c)| if i % 2 == 0 { 1 } else { 3 } * c.to_digit(10).unwrap())
        .sum();
    let check = (10 - (sum % 10)) % 10;
    char::from_digit(check, 10)
}

/// Convert a valid ISBN-10 to its ISBN-13 equivalent (978 prefix).
pub fn isbn10_to_13(isbn10: &str) -> Option<String> {
    let n = normalize_isbn(isbn10);
    if n.len() != 10 {
        return None;
    }
    let first9 = &n[..9];
    if isbn10_check_digit(first9) != Some(n.chars().nth(9).unwrap()) {
        return None;
    }
    let first12 = format!("978{}", first9);
    let check = isbn13_check_digit(&first12)?;
    Some(format!("{}{}", first12, check))
}

/// Convert a valid 978-prefixed ISBN-13 to its ISBN-10 equivalent.
pub fn isbn13_to_10(isbn13: &str) -> Option<String> {
    let n = normalize_isbn(isbn13);
    if n.len() != 13 || !n.starts_with("978") {
        return None;
    }
    let first12 = &n[..12];
    if isbn13_check_digit(first12) != Some(n.chars().nth(12).unwrap()) {
        return None;
    }
    let first9 = &n[3..12];
    let check = isbn10_check_digit(first9)?;
    Some(format!("{}{}", first9, check))
}

/// All ISBN forms of the given value: the normalized input plus its
/// converted ISBN-10/ISBN-13 counterpart when one exists. Used to match
/// across ISBN format differences without extra API calls.
pub fn isbn_variants(isbn: &str) -> Vec<String> {
    let n = normalize_isbn(isbn);
    if n.is_empty() {
        return Vec::new();
    }
    let mut variants = vec![n.clone()];
    let converted = if n.len() == 10 {
        isbn10_to_13(&n)
    } else if n.len() == 13 {
        isbn13_to_10(&n)
    } else {
        None
    };
    if let Some(c) = converted
        && !variants.contains(&c)
    {
        variants.push(c);
    }
    variants
}

pub fn get_goodreads_rows(contents: &str) -> Vec<GoodreadsRow> {
    let mut gd_reader = csv::Reader::from_reader(contents.as_bytes());
    let mut cleaned_goodreads_rows: Vec<GoodreadsRow> = Vec::new();
    for result in gd_reader.deserialize() {
        let record: GoodreadsRow = result.unwrap();
        if record.isbn.len() > 0 || record.isbn13.len() > 0 {
            cleaned_goodreads_rows.push(record);
        }
    }
    cleaned_goodreads_rows
}

#[allow(dead_code)] // used by the library/tests; the CLI path goes through Run
pub fn get_storygraph_rows(contents: &str) -> Vec<StorygraphRow> {
    get_storygraph_rows_with_indices(contents)
        .into_iter()
        .map(|(_, row)| row)
        .collect()
}

/// Parse Storygraph rows, pairing each cleaned row with its raw record index:
/// the row's position in the unfiltered CSV, matching StorygraphCsv::records.
pub fn get_storygraph_rows_with_indices(contents: &str) -> Vec<(usize, StorygraphRow)> {
    let mut sg_reader = csv::Reader::from_reader(contents.as_bytes());
    let mut cleaned_storygraph_rows: Vec<(usize, StorygraphRow)> = Vec::new();
    for (raw_index, result) in sg_reader.deserialize().enumerate() {
        let record: StorygraphRow = result.unwrap();
        if record.isbn.len() > 0 && record.read_status.len() > 0 && record.read_status == "to-read" {
            cleaned_storygraph_rows.push((raw_index, record));
        }
    }
    cleaned_storygraph_rows
}

pub fn check_if_exists_already<T: TargetBook>(target_rows: &[T], isbn: &str) -> bool {
    target_rows
        .iter()
        .any(|row| row.isbn() == isbn || row.isbn13() == isbn)
}

/// Check if a Storygraph book already exists in target by ISBN or by title similarity
pub fn book_already_exists<T: TargetBook>(target_rows: &[T], sg_row: &StorygraphRow) -> bool {
    // First check by ISBN
    if check_if_exists_already(target_rows, &sg_row.isbn) {
        return true;
    }
    
    // Then check by title similarity
    let sg_title = sg_row.title.as_deref().unwrap_or("");
    if sg_title.is_empty() {
        return false;
    }
    
    let matcher = SkimMatcherV2::default();
    for target_row in target_rows {
        let target_title = target_row.title().unwrap_or("");
        if target_title.is_empty() {
            continue;
        }
        
        // Use fuzzy matching to check if titles are similar
        if let Some(score) = matcher.fuzzy_match(target_title, sg_title) {
            if score >= 400 {
                return true;
            }
        }
    }
    
    false
}

pub fn find_fuzzy_matches<T: TargetBook>(
    target_rows: &[T],
    sg_rows: &[StorygraphRow],
    threshold: i64,
) -> Vec<FuzzyMatch> {
    let mut matches = Vec::new();
    let matcher = SkimMatcherV2::default();

    for (sg_idx, sg_row) in sg_rows.iter().enumerate() {
        let sg_title = sg_row.title.as_deref().unwrap_or("");
        
        if sg_title.is_empty() {
            continue;
        }
        
        if check_if_exists_already(target_rows, &sg_row.isbn) {
            continue;
        }
        
        for (target_idx, target_row) in target_rows.iter().enumerate() {
            let target_title = target_row.title().unwrap_or("");
            
            if target_title.is_empty() {
                continue;
            }
            
            if let Some(score) = matcher.fuzzy_match(target_title, sg_title) {
                if score >= threshold {
                    // Skim scores are unbounded and scale with title length,
                    // so normalize against the target title's self-match score
                    // to get a 0-100 percent.
                    let self_score = matcher
                        .fuzzy_match(target_title, target_title)
                        .unwrap_or(score)
                        .max(1);
                    matches.push(FuzzyMatch {
                        storygraph_index: sg_idx,
                        target_index: target_idx,
                        similarity_score: (score as f32 / self_score as f32 * 100.0).min(100.0),
                    });
                }
            }
        }
    }

    matches.sort_by(|a, b| b.similarity_score.partial_cmp(&a.similarity_score).unwrap());
    matches
}

/// Shared logic: find Storygraph books missing from the target library.
/// Each sg row carries its raw Storygraph record index, used as the export's source_index.
fn find_missing_rows<T: TargetBook>(
    target_rows: &[T],
    sg_rows: Vec<(usize, StorygraphRow)>,
) -> Vec<ExportRow> {
    let mut export_rows = Vec::new();
    
    for (source_index, sg_row) in sg_rows {
        // Check if book already exists in the target by ISBN or title
        if book_already_exists(target_rows, &sg_row) {
            continue;
        }
        
        export_rows.push(ExportRow::new(
            sg_row.isbn.clone(),
            "to-read".to_string(),
            sg_row.title.clone(),
            sg_row.author.clone(),
            source_index,
        ));
    }
    
    export_rows
}

pub fn find_missing_books(gd_rows: Vec<GoodreadsRow>, sg_rows: Vec<StorygraphRow>) -> Vec<ExportRow> {
    let indexed_rows = sg_rows.into_iter().enumerate().collect();
    find_missing_rows(&gd_rows, indexed_rows)
}

/// sg_rows must be paired with raw record indices (get_storygraph_rows_with_indices),
/// since source_index is used to select records from the full Storygraph CSV on export.
pub fn find_hardcover_missing_books(hc_rows: Vec<HardcoverRow>, sg_rows: Vec<(usize, StorygraphRow)>) -> Vec<ExportRow> {
    find_missing_rows(&hc_rows, sg_rows)
}

pub fn get_hardcover_rows(contents: &str) -> Vec<HardcoverRow> {
    let mut hc_reader = csv::Reader::from_reader(contents.as_bytes());
    let mut cleaned_hardcover_rows: Vec<HardcoverRow> = Vec::new();
    for result in hc_reader.deserialize() {
        let record: HardcoverRow = result.unwrap();
        if record.isbn.len() > 0 || record.isbn13.len() > 0 {
            cleaned_hardcover_rows.push(record);
        }
    }
    cleaned_hardcover_rows
}

pub fn save_export(rows: &[ExportRow], filename: &str) -> Result<(), String> {
    let file_path = Path::new(filename);
    
    if file_path.exists() {
        return Err(format!("The file {} already exists.", file_path.display()));
    }
    
    let file = File::create(file_path).map_err(|e| e.to_string())?;
    let mut writer = csv::Writer::from_writer(file);
    
    for row in rows.iter().filter(|r| r.selected) {
        let simple_row = SimpleExportRow {
            isbn: row.isbn.clone(),
            bookshelf: row.bookshelf.clone(),
        };
        writer.serialize(simple_row).map_err(|e| e.to_string())?;
    }
    
    writer.flush().map_err(|e| e.to_string())?;
    Ok(())
}

#[derive(Debug, serde::Serialize)]
struct SimpleExportRow {
    #[serde(rename = "ISBN")]
    isbn: String,
    #[serde(rename = "Shelves")]
    bookshelf: String,
}

pub fn generate_output_filename_with_mode(target: Target) -> String {
    let today = Local::now().date_naive();
    let formatted_date = today.format("%Y-%m-%d").to_string();
    format!("export_{}_{}.csv", target.as_str(), formatted_date)
}

/// Collect the raw source indices of the selected export rows
pub fn selected_source_indices(rows: &[ExportRow]) -> Vec<usize> {
    rows.iter()
        .filter(|r| r.selected)
        .map(|r| r.source_index)
        .collect()
}

/// Storygraph CSV data with headers and records for full format preservation
#[derive(Debug, Clone)]
pub struct StorygraphCsv {
    pub headers: StringRecord,
    pub records: Vec<StringRecord>,
}

impl StorygraphCsv {
    pub fn from_string(contents: &str) -> Result<Self, String> {
        let mut reader = csv::Reader::from_reader(contents.as_bytes());
        let headers = reader.headers().cloned().map_err(|e| e.to_string())?;
        let records: Vec<StringRecord> = reader.records()
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        Ok(StorygraphCsv { headers, records })
    }
}

/// Save export in full Storygraph format for Hardcover mode
pub fn save_hardcover_export(
    storygraph_csv: &StorygraphCsv,
    selected_indices: &[usize],
    filename: &str,
) -> Result<(), String> {
    let file_path = Path::new(filename);
    
    if file_path.exists() {
        return Err(format!("The file {} already exists.", file_path.display()));
    }
    
    let file = File::create(file_path).map_err(|e| e.to_string())?;
    let mut writer = csv::Writer::from_writer(file);
    
    // Write headers
    writer.write_record(&storygraph_csv.headers).map_err(|e| e.to_string())?;
    
    // Write selected records
    for &idx in selected_indices {
        if idx < storygraph_csv.records.len() {
            writer.write_record(&storygraph_csv.records[idx]).map_err(|e| e.to_string())?;
        }
    }
    
    writer.flush().map_err(|e| e.to_string())?;
    Ok(())
}

pub fn get_csv_files_in_directory(dir: &str) -> Vec<String> {
    let mut files = Vec::new();
    
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries {
            if let Ok(entry) = entry {
                if let Some(name) = entry.file_name().to_str() {
                    if name.ends_with(".csv") {
                        files.push(name.to_string());
                    }
                }
            }
        }
    }
    
    files.sort();
    files
}

/// Validate that a CSV file has the required headers for a given target.
/// Required columns plus at least one column from an OR group must be present.
pub fn validate_file(target: Target, contents: &str) -> Result<(), String> {
    let mut reader = csv::Reader::from_reader(contents.as_bytes());
    let headers = reader.headers().map_err(|e| e.to_string())?;
    
    let has = |column: &str| headers.iter().any(|h| h == column);
    
    let (required, either): (&[&str], &[&str]) = match target {
        Target::Goodreads => (&["Title"], &["ISBN", "ISBN13"]),
        Target::Hardcover => (&["Title", "Author"], &["ISBN 10", "ISBN 13"]),
    };
    
    let mut missing: Vec<String> = required
        .iter()
        .filter(|column| !has(column))
        .map(|column| column.to_string())
        .collect();
    
    if !either.iter().any(|column| has(column)) {
        missing.push(either.join(" or "));
    }
    
    if !missing.is_empty() {
        return Err(format!(
            "File does not appear to be a valid {} CSV. Missing required column(s): {}",
            target.display_name(),
            missing.join(", ")
        ));
    }
    
    Ok(())
}
