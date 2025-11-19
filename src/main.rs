use chrono::Local;
use serde::{Deserialize, Deserializer, Serialize};
use std::env;
use std::fs;
use std::fs::File;
use std::path::Path;

#[derive(Debug, Deserialize, Clone)]
struct GoodreadsRow {
    #[serde(rename = "ISBN", deserialize_with = "clean_isbn_from_str")]
    isbn: String,
    #[serde(rename = "ISBN13", deserialize_with = "clean_isbn_from_str")]
    isbn13: String,
}

#[derive(Debug, Deserialize, Clone)]
struct StorygraphRow {
    #[serde(rename = "ISBN/UID", deserialize_with = "clean_isbn_from_str")]
    isbn: String,
    #[serde(rename = "Read Status")]
    read_status: String,
}

#[derive(Debug, Serialize, Clone)]
struct ExportRow {
    #[serde(rename = "ISBN")]
    isbn: String,
    #[serde(rename = "Shelves")]
    bookshelf: String,
}

pub fn clean_isbn_from_str<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let s: String = Deserialize::deserialize(deserializer)?;
    let s_cleaned = s.replace("=", "").replace("\"", "").replace(" ", "");
    Ok(s_cleaned)
}

fn get_goodreads_rows(contents: &str) -> Vec<GoodreadsRow> {
    let mut gd_reader = csv::Reader::from_reader(contents.as_bytes());
    let mut cleaned_goodreads_rows: Vec<GoodreadsRow> = Vec::new();
    for result in gd_reader.deserialize() {
        let record: GoodreadsRow = result.unwrap();
        if record.isbn.len() > 0 || record.isbn13.len() > 0 {
            cleaned_goodreads_rows.push(record.clone());
        }
    }
    cleaned_goodreads_rows
}

fn get_storygraph_rows(contents: &str) -> Vec<StorygraphRow> {
    let mut sg_reader = csv::Reader::from_reader(contents.as_bytes());
    let mut cleaned_storygraph_rows: Vec<StorygraphRow> = Vec::new();
    for result in sg_reader.deserialize() {
        let record: StorygraphRow = result.unwrap();
        if record.isbn.len() > 0 && record.read_status.len() > 0 && record.read_status == "to-read"
        {
            cleaned_storygraph_rows.push(record.clone());
        }
    }
    cleaned_storygraph_rows
}

fn check_if_exists_already(gd_rows: Vec<GoodreadsRow>, isbn: &str) -> bool {
    gd_rows
        .iter()
        .any(|row| row.isbn == isbn || row.isbn13 == isbn)
}

fn main() {
    let args: Vec<String> = env::args().collect();

    if args.len() < 3 {
        println!("Usage: sg_to_gd <input_file> <output_file>");
        return;
    }

    let goodreads_contents =
        fs::read_to_string(&args[1]).expect("Should have been able to read the goodreads file");
    let storygraph_contents =
        fs::read_to_string(&args[2]).expect("Should have been able to read the storygraph file");

    let cleaned_goodreads_rows = get_goodreads_rows(&goodreads_contents);
    let cleaned_storygraph_rows = get_storygraph_rows(&storygraph_contents);
    let mut export_rows = Vec::new();

    // println!("{:?}", cleaned_goodreads_rows);
    // println!("{:?}", cleaned_storygraph_rows);

    for sg_row in cleaned_storygraph_rows {
        if check_if_exists_already(cleaned_goodreads_rows.clone(), &sg_row.isbn) {
            continue;
        }

        let new_row = ExportRow {
            isbn: sg_row.isbn.clone(),
            bookshelf: "to-read".to_string(),
        };
        export_rows.push(new_row);
    }

    // println!("{:?}", export_rows);

    let today = Local::now().date_naive();
    let formatted_date = today.format("%Y-%m-%d").to_string();
    let filename = format!("export_{}.csv", formatted_date);
    let file_path = Path::new(&filename);

    if file_path.exists() {
        panic!("The file {} already exists.", file_path.display());
    }

    let file = File::create(file_path).unwrap();

    let mut writer = csv::Writer::from_writer(file);
    for row in export_rows {
        writer.serialize(row).unwrap();
    }

    writer.flush().unwrap();
}
