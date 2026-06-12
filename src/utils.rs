use chrono::Local;
use fuzzy_matcher::skim::SkimMatcherV2;
use fuzzy_matcher::FuzzyMatcher;
use serde::{Deserialize, Deserializer};
use std::fs::File;
use std::path::Path;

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
}

#[derive(Debug, Clone)]
pub struct FuzzyMatch {
    pub storygraph_index: usize,
    pub goodreads_index: usize,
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
    pub fn new(isbn: String, bookshelf: String, title: Option<String>, author: Option<String>) -> Self {
        ExportRow {
            isbn,
            bookshelf,
            title,
            author,
            selected: true,
        }
    }
}

pub fn clean_isbn_from_str<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let s: String = Deserialize::deserialize(deserializer)?;
    let s_cleaned = s.replace("=", "").replace('"', "").replace(" ", "");
    Ok(s_cleaned)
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

pub fn get_storygraph_rows(contents: &str) -> Vec<StorygraphRow> {
    let mut sg_reader = csv::Reader::from_reader(contents.as_bytes());
    let mut cleaned_storygraph_rows: Vec<StorygraphRow> = Vec::new();
    for result in sg_reader.deserialize() {
        let record: StorygraphRow = result.unwrap();
        if record.isbn.len() > 0 && record.read_status.len() > 0 && record.read_status == "to-read" {
            cleaned_storygraph_rows.push(record);
        }
    }
    cleaned_storygraph_rows
}

pub fn check_if_exists_already(gd_rows: &[GoodreadsRow], isbn: &str) -> bool {
    gd_rows
        .iter()
        .any(|row| row.isbn == isbn || row.isbn13 == isbn)
}

/// Check if a Storygraph book already exists in Goodreads by ISBN or by title similarity
pub fn book_already_exists_in_goodreads(gd_rows: &[GoodreadsRow], sg_row: &StorygraphRow) -> bool {
    // First check by ISBN
    if check_if_exists_already(gd_rows, &sg_row.isbn) {
        return true;
    }
    
    // Then check by title similarity
    let sg_title = sg_row.title.as_deref().unwrap_or("");
    if sg_title.is_empty() {
        return false;
    }
    
    let matcher = SkimMatcherV2::default();
    for gd_row in gd_rows {
        let gd_title = gd_row.title.as_deref().unwrap_or("");
        if gd_title.is_empty() {
            continue;
        }
        
        // Use fuzzy matching to check if titles are similar
        if let Some(score) = matcher.fuzzy_match(gd_title, sg_title) {
            // High threshold - essentially exact match for practical purposes
            // This catches books with the same title but different ISBNs
            // The fuzzy matcher returns scores typically in the range of 0-1000+
            // Using 400 as threshold to catch most exact matches
            if score >= 400 {
                return true;
            }
        }
    }
    
    false
}

pub fn find_fuzzy_matches(
    gd_rows: &[GoodreadsRow],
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
        
        if check_if_exists_already(gd_rows, &sg_row.isbn) {
            continue;
        }
        
        for (gd_idx, gd_row) in gd_rows.iter().enumerate() {
            let gd_title = gd_row.title.as_deref().unwrap_or("");
            
            if gd_title.is_empty() {
                continue;
            }
            
            if let Some(score) = matcher.fuzzy_match(gd_title, sg_title) {
                if score >= threshold {
                    matches.push(FuzzyMatch {
                        storygraph_index: sg_idx,
                        goodreads_index: gd_idx,
                        similarity_score: score as f32 / 100.0,
                    });
                }
            }
        }
    }

    matches.sort_by(|a, b| b.similarity_score.partial_cmp(&a.similarity_score).unwrap());
    matches
}

pub fn find_missing_books(gd_rows: Vec<GoodreadsRow>, sg_rows: Vec<StorygraphRow>) -> Vec<ExportRow> {
    let mut export_rows = Vec::new();
    
    for sg_row in sg_rows {
        // Check if book already exists in Goodreads by ISBN or title
        if book_already_exists_in_goodreads(&gd_rows, &sg_row) {
            continue;
        }
        
        let new_row = ExportRow::new(
            sg_row.isbn.clone(),
            "to-read".to_string(),
            sg_row.title.clone(),
            sg_row.author.clone(),
        );
        export_rows.push(new_row);
    }
    
    export_rows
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

pub fn generate_output_filename() -> String {
    let today = Local::now().date_naive();
    let formatted_date = today.format("%Y-%m-%d").to_string();
    format!("export_{}.csv", formatted_date)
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
