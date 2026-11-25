use sg_to_gd::utils::*;

// ============================================================================
// ISBN Cleaning Tests
// ============================================================================

// Helper struct to test clean_isbn_from_str
#[derive(serde::Deserialize)]
struct TestStruct {
    #[serde(deserialize_with = "clean_isbn_from_str")]
    isbn: String,
}

#[test]
fn test_clean_isbn_from_str_removes_equals() {
    let csv = "isbn\n=1234567890";
    let mut reader = csv::Reader::from_reader(csv.as_bytes());
    let record: TestStruct = reader.deserialize().next().unwrap().unwrap();
    assert_eq!(record.isbn, "1234567890");
}

#[test]
fn test_clean_isbn_from_str_removes_quotes() {
    let csv = "isbn\n\"1234567890\"";
    let mut reader = csv::Reader::from_reader(csv.as_bytes());
    let record: TestStruct = reader.deserialize().next().unwrap().unwrap();
    assert_eq!(record.isbn, "1234567890");
}

#[test]
fn test_clean_isbn_from_str_removes_spaces() {
    let csv = "isbn\n 123 456 ";
    let mut reader = csv::Reader::from_reader(csv.as_bytes());
    let record: TestStruct = reader.deserialize().next().unwrap().unwrap();
    assert_eq!(record.isbn, "123456");
}

#[test]
fn test_clean_isbn_from_str_removes_all() {
    let csv = "isbn\n=\" 1234567890 \"=";
    let mut reader = csv::Reader::from_reader(csv.as_bytes());
    let record: TestStruct = reader.deserialize().next().unwrap().unwrap();
    assert_eq!(record.isbn, "1234567890");
}

// ============================================================================
// Goodreads CSV Parsing Tests
// ============================================================================

#[test]
fn test_get_goodreads_rows_empty() {
    let csv = "Title,Author,ISBN,ISBN13\n";
    let rows = get_goodreads_rows(csv);
    assert_eq!(rows.len(), 0);
}

#[test]
fn test_get_goodreads_rows_single() {
    let csv = "Title,Author,ISBN,ISBN13\nBook One,Author One,1234567890,9781234567890\n";
    let rows = get_goodreads_rows(csv);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].title, Some("Book One".to_string()));
    assert_eq!(rows[0].author, Some("Author One".to_string()));
    assert_eq!(rows[0].isbn, "1234567890");
    assert_eq!(rows[0].isbn13, "9781234567890");
}

#[test]
fn test_get_goodreads_rows_multiple() {
    let csv = "Title,Author,ISBN,ISBN13\nBook One,Author One,1234567890,9781234567890\nBook Two,Author Two,0987654321,9780987654321\n";
    let rows = get_goodreads_rows(csv);
    assert_eq!(rows.len(), 2);
}

#[test]
fn test_get_goodreads_rows_filters_empty_isbn() {
    let csv = "Title,Author,ISBN,ISBN13\nBook No ISBN,Author One,,\nBook With ISBN,Author Two,1234567890,\n";
    let rows = get_goodreads_rows(csv);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].title, Some("Book With ISBN".to_string()));
}

#[test]
fn test_get_goodreads_rows_filters_empty_isbn13() {
    let csv = "Title,Author,ISBN,ISBN13\nBook No ISBN13,Author One,1234567890,\nBook With ISBN13,Author Two,,9781234567890\n";
    let rows = get_goodreads_rows(csv);
    assert_eq!(rows.len(), 2);
}

#[test]
fn test_get_goodreads_rows_missing_optional_fields() {
    let csv = "Title,Author,ISBN,ISBN13\n,,1234567890,9781234567890\n";
    let rows = get_goodreads_rows(csv);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].isbn, "1234567890");
}

// ============================================================================
// Storygraph CSV Parsing Tests
// ============================================================================

#[test]
fn test_get_storygraph_rows_empty() {
    let csv = "ISBN/UID,Title,Author,Read Status\n";
    let rows = get_storygraph_rows(csv);
    assert_eq!(rows.len(), 0);
}

#[test]
fn test_get_storygraph_rows_single_to_read() {
    let csv = "ISBN/UID,Title,Author,Read Status\n9781234567890,Book One,Author One,to-read\n";
    let rows = get_storygraph_rows(csv);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].isbn, "9781234567890");
    assert_eq!(rows[0].title, Some("Book One".to_string()));
    assert_eq!(rows[0].author, Some("Author One".to_string()));
    assert_eq!(rows[0].read_status, "to-read");
}

#[test]
fn test_get_storygraph_rows_filters_non_to_read() {
    let csv = "ISBN/UID,Title,Author,Read Status\n9781234567890,Book One,Author One,read\n9780987654321,Book Two,Author Two,to-read\n9781122334455,Book Three,Author Three,currently-reading\n";
    let rows = get_storygraph_rows(csv);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].title, Some("Book Two".to_string()));
}

#[test]
fn test_get_storygraph_rows_filters_empty_isbn() {
    let csv = "ISBN/UID,Title,Author,Read Status\n,Book One,Author One,to-read\n9781234567890,Book Two,Author Two,to-read\n";
    let rows = get_storygraph_rows(csv);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].title, Some("Book Two".to_string()));
}

#[test]
fn test_get_storygraph_rows_filters_empty_read_status() {
    let csv = "ISBN/UID,Title,Author,Read Status\n9781234567890,Book One,Author One,\n9780987654321,Book Two,Author Two,to-read\n";
    let rows = get_storygraph_rows(csv);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].title, Some("Book Two".to_string()));
}

// ============================================================================
// ISBN Existence Check Tests
// ============================================================================

#[test]
fn test_check_if_exists_already_isbn_match() {
    let gd_rows = vec![
        GoodreadsRow {
            title: Some("Book One".to_string()),
            author: Some("Author One".to_string()),
            isbn: "1234567890".to_string(),
            isbn13: "".to_string(),
        }
    ];
    assert!(check_if_exists_already(&gd_rows, "1234567890"));
}

#[test]
fn test_check_if_exists_already_isbn13_match() {
    let gd_rows = vec![
        GoodreadsRow {
            title: Some("Book One".to_string()),
            author: Some("Author One".to_string()),
            isbn: "".to_string(),
            isbn13: "9781234567890".to_string(),
        }
    ];
    assert!(check_if_exists_already(&gd_rows, "9781234567890"));
}

#[test]
fn test_check_if_exists_already_no_match() {
    let gd_rows = vec![
        GoodreadsRow {
            title: Some("Book One".to_string()),
            author: Some("Author One".to_string()),
            isbn: "1234567890".to_string(),
            isbn13: "".to_string(),
        }
    ];
    assert!(!check_if_exists_already(&gd_rows, "0000000000"));
}

#[test]
fn test_check_if_exists_already_empty_collections() {
    let gd_rows: Vec<GoodreadsRow> = vec![];
    assert!(!check_if_exists_already(&gd_rows, "1234567890"));
}

// ============================================================================
// Missing Books Tests
// ============================================================================

#[test]
fn test_find_missing_books_all_missing() {
    let gd_rows = vec![
        GoodreadsRow {
            title: Some("Existing Book".to_string()),
            author: Some("Author".to_string()),
            isbn: "1111111111".to_string(),
            isbn13: "".to_string(),
        }
    ];
    let sg_rows = vec![
        StorygraphRow {
            isbn: "2222222222".to_string(),
            read_status: "to-read".to_string(),
            title: Some("New Book One".to_string()),
            author: Some("Author One".to_string()),
        },
        StorygraphRow {
            isbn: "3333333333".to_string(),
            read_status: "to-read".to_string(),
            title: Some("New Book Two".to_string()),
            author: Some("Author Two".to_string()),
        }
    ];
    let missing = find_missing_books(gd_rows, sg_rows);
    assert_eq!(missing.len(), 2);
}

#[test]
fn test_find_missing_books_none_missing() {
    let gd_rows = vec![
        GoodreadsRow {
            title: Some("Book One".to_string()),
            author: Some("Author One".to_string()),
            isbn: "1234567890".to_string(),
            isbn13: "9781234567890".to_string(),
        }
    ];
    let sg_rows = vec![
        StorygraphRow {
            isbn: "1234567890".to_string(),
            read_status: "to-read".to_string(),
            title: Some("Book One".to_string()),
            author: Some("Author One".to_string()),
        }
    ];
    let missing = find_missing_books(gd_rows, sg_rows);
    assert_eq!(missing.len(), 0);
}

#[test]
fn test_find_missing_books_partial_missing() {
    let gd_rows = vec![
        GoodreadsRow {
            title: Some("Existing Book".to_string()),
            author: Some("Author".to_string()),
            isbn: "1234567890".to_string(),
            isbn13: "".to_string(),
        }
    ];
    let sg_rows = vec![
        StorygraphRow {
            isbn: "1234567890".to_string(),
            read_status: "to-read".to_string(),
            title: Some("Existing Book".to_string()),
            author: Some("Author".to_string()),
        },
        StorygraphRow {
            isbn: "9999999999".to_string(),
            read_status: "to-read".to_string(),
            title: Some("New Book".to_string()),
            author: Some("New Author".to_string()),
        }
    ];
    let missing = find_missing_books(gd_rows, sg_rows);
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].title, Some("New Book".to_string()));
}

#[test]
fn test_find_missing_books_empty_inputs() {
    let gd_rows: Vec<GoodreadsRow> = vec![];
    let sg_rows: Vec<StorygraphRow> = vec![];
    let missing = find_missing_books(gd_rows, sg_rows);
    assert_eq!(missing.len(), 0);
}

#[test]
fn test_find_missing_books_preserves_metadata() {
    let gd_rows: Vec<GoodreadsRow> = vec![];
    let sg_rows = vec![
        StorygraphRow {
            isbn: "1234567890".to_string(),
            read_status: "to-read".to_string(),
            title: Some("Test Title".to_string()),
            author: Some("Test Author".to_string()),
        }
    ];
    let missing = find_missing_books(gd_rows, sg_rows);
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].title, Some("Test Title".to_string()));
    assert_eq!(missing[0].author, Some("Test Author".to_string()));
    assert_eq!(missing[0].isbn, "1234567890");
    assert_eq!(missing[0].bookshelf, "to-read");
}

// ============================================================================
// Book Already Exists Tests
// ============================================================================

#[test]
fn test_book_already_exists_in_goodreads_by_isbn() {
    let gd_rows = vec![
        GoodreadsRow {
            title: Some("Book One".to_string()),
            author: Some("Author One".to_string()),
            isbn: "1234567890".to_string(),
            isbn13: "9781234567890".to_string(),
        }
    ];
    let sg_row = StorygraphRow {
        isbn: "1234567890".to_string(),
        read_status: "to-read".to_string(),
        title: Some("Different Title".to_string()),
        author: Some("Different Author".to_string()),
    };
    
    assert!(book_already_exists(&gd_rows, &sg_row));
}

#[test]
fn test_book_already_exists_in_goodreads_by_isbn13() {
    let gd_rows = vec![
        GoodreadsRow {
            title: Some("Book One".to_string()),
            author: Some("Author One".to_string()),
            isbn: "".to_string(),
            isbn13: "9781234567890".to_string(),
        }
    ];
    let sg_row = StorygraphRow {
        isbn: "9781234567890".to_string(),
        read_status: "to-read".to_string(),
        title: Some("Different Title".to_string()),
        author: Some("Different Author".to_string()),
    };
    
    assert!(book_already_exists(&gd_rows, &sg_row));
}

#[test]
fn test_book_already_exists_in_goodreads_by_title() {
    // Test that books with the same title but different ISBNs are considered duplicates
    let gd_rows = vec![
        GoodreadsRow {
            title: Some("Tuntematon Kimi Räikkönen".to_string()),
            author: Some("Kari Hotakainen".to_string()),
            isbn: "9522345385".to_string(),
            isbn13: "9789522345387".to_string(),
        }
    ];
    let sg_row = StorygraphRow {
        isbn: "9789522346254".to_string(),
        read_status: "to-read".to_string(),
        title: Some("Tuntematon Kimi Räikkönen".to_string()),
        author: Some("Kari Hotakainen".to_string()),
    };
    
    // Should detect as duplicate even though ISBNs are different
    assert!(book_already_exists(&gd_rows, &sg_row));
}

#[test]
fn test_book_already_exists_in_goodreads_different_titles() {
    // Test that books with different titles are NOT considered duplicates
    let gd_rows = vec![
        GoodreadsRow {
            title: Some("Book One".to_string()),
            author: Some("Author One".to_string()),
            isbn: "1111111111".to_string(),
            isbn13: "".to_string(),
        }
    ];
    let sg_row = StorygraphRow {
        isbn: "9999999999".to_string(),
        read_status: "to-read".to_string(),
        title: Some("Book Two".to_string()),
        author: Some("Author Two".to_string()),
    };
    
    assert!(!book_already_exists(&gd_rows, &sg_row));
}

#[test]
fn test_find_missing_books_excludes_by_title() {
    // Test that find_missing_books excludes books with matching titles but different ISBNs
    let gd_rows = vec![
        GoodreadsRow {
            title: Some("Tuntematon Kimi Räikkönen".to_string()),
            author: Some("Kari Hotakainen".to_string()),
            isbn: "9522345385".to_string(),
            isbn13: "9789522345387".to_string(),
        }
    ];
    let sg_rows = vec![
        StorygraphRow {
            isbn: "9789522346254".to_string(),
            read_status: "to-read".to_string(),
            title: Some("Tuntematon Kimi Räikkönen".to_string()),
            author: Some("Kari Hotakainen".to_string()),
        }
    ];
    
    let missing = find_missing_books(gd_rows, sg_rows);
    // Should be excluded because title matches even though ISBN is different
    assert_eq!(missing.len(), 0);
}

// ============================================================================
// Fuzzy Matching Tests
// ============================================================================

#[test]
fn test_find_fuzzy_matches_basic() {
    let gd_rows = vec![
        GoodreadsRow {
            title: Some("The Hobbit".to_string()),
            author: Some("J.R.R. Tolkien".to_string()),
            isbn: "1111111111".to_string(),
            isbn13: "".to_string(),
        }
    ];
    let sg_rows = vec![
        StorygraphRow {
            isbn: "9999999999".to_string(),
            read_status: "to-read".to_string(),
            title: Some("The Hobbit".to_string()),
            author: Some("J.R.R. Tolkien".to_string()),
        }
    ];
    // ISBN matches should be excluded from fuzzy matches
    let matches = find_fuzzy_matches(&gd_rows, &sg_rows, 8500);
    assert_eq!(matches.len(), 0);
}

#[test]
fn test_find_fuzzy_matches_no_exact_isbn() {
    // Use shorter, simpler titles that fuzzy matcher will match better
    let gd_rows = vec![
        GoodreadsRow {
            title: Some("Hobbit".to_string()),
            author: Some("Tolkien".to_string()),
            isbn: "1111111111".to_string(),
            isbn13: "".to_string(),
        }
    ];
    let sg_rows = vec![
        StorygraphRow {
            isbn: "9999999999".to_string(),
            read_status: "to-read".to_string(),
            title: Some("Hobbit".to_string()),
            author: Some("Tolkien".to_string()),
        }
    ];
    // Use a lower threshold to ensure we get matches
    let matches = find_fuzzy_matches(&gd_rows, &sg_rows, 100);
    assert!(matches.len() > 0, "Expected fuzzy matches with exact title match but different ISBN. Got {} matches", matches.len());
}

#[test]
fn test_find_fuzzy_matches_similarity_is_percentage() {
    // Long titles used to produce raw skim scores well above 100 after the
    // old score/100 conversion
    let long_title = "The Extremely Long and Complicated Title of a Very Famous Book";
    let gd_rows = vec![
        GoodreadsRow {
            title: Some(long_title.to_string()),
            author: Some("Author".to_string()),
            isbn: "1111111111".to_string(),
            isbn13: "".to_string(),
        }
    ];
    let sg_rows = vec![
        StorygraphRow {
            isbn: "9999999999".to_string(),
            read_status: "to-read".to_string(),
            title: Some(long_title.to_string()),
            author: Some("Author".to_string()),
        }
    ];
    
    let matches = find_fuzzy_matches(&gd_rows, &sg_rows, 100);
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].similarity_score, 100.0);
}

#[test]
fn test_find_fuzzy_matches_sorted_by_score() {
    let gd_rows = vec![
        GoodreadsRow {
            title: Some("The Hobbit".to_string()),
            author: Some("J.R.R. Tolkien".to_string()),
            isbn: "1111111111".to_string(),
            isbn13: "".to_string(),
        }
    ];
    let sg_rows = vec![
        StorygraphRow {
            isbn: "9999999999".to_string(),
            read_status: "to-read".to_string(),
            title: Some("The Hobbit".to_string()),
            author: Some("Author".to_string()),
        },
        StorygraphRow {
            isbn: "8888888888".to_string(),
            read_status: "to-read".to_string(),
            title: Some("Hobbit".to_string()),
            author: Some("Author".to_string()),
        }
    ];
    let matches = find_fuzzy_matches(&gd_rows, &sg_rows, 8500);
    if matches.len() > 1 {
        // Scores should be in descending order
        assert!(matches[0].similarity_score >= matches[1].similarity_score);
    }
}

#[test]
fn test_find_fuzzy_matches_empty_titles() {
    let gd_rows = vec![
        GoodreadsRow {
            title: None,
            author: Some("Author".to_string()),
            isbn: "1111111111".to_string(),
            isbn13: "".to_string(),
        }
    ];
    let sg_rows = vec![
        StorygraphRow {
            isbn: "9999999999".to_string(),
            read_status: "to-read".to_string(),
            title: Some("Some Title".to_string()),
            author: Some("Author".to_string()),
        }
    ];
    let matches = find_fuzzy_matches(&gd_rows, &sg_rows, 8500);
    assert_eq!(matches.len(), 0);
}

// ============================================================================
// Output Filename Tests
// ============================================================================

#[test]
fn test_generate_output_filename_format() {
    for target in [Target::Goodreads, Target::Hardcover] {
        let filename = generate_output_filename_with_mode(target);
        assert!(filename.starts_with(&format!("export_{}_", target.as_str())));
        assert!(filename.ends_with(".csv"));
        // Format should be export_<mode>_YYYY-MM-DD.csv
        let parts: Vec<&str> = filename.split('_').collect();
        assert_eq!(parts.len(), 3);
        let date_part = parts[2].strip_suffix(".csv").unwrap();
        let date_parts: Vec<&str> = date_part.split('-').collect();
        assert_eq!(date_parts.len(), 3);
        assert_eq!(date_parts[0].len(), 4); // Year
        assert_eq!(date_parts[1].len(), 2); // Month
        assert_eq!(date_parts[2].len(), 2); // Day
    }
}

// ============================================================================
// CSV Files in Directory Tests
// ============================================================================

#[test]
fn test_get_csv_files_in_directory() {
    let files = get_csv_files_in_directory("tests/fixtures");
    assert!(files.len() > 0);
    assert!(files.iter().all(|f| f.ends_with(".csv")));
}

// ============================================================================
// Raw Storygraph Index Tests
// ============================================================================

#[test]
fn test_get_storygraph_rows_with_indices_maps_raw_positions() {
    let contents = "ISBN/UID,Title,Author,Read Status\n\
                    9781234567890,Book One,Author One,read\n\
                    9780987654321,Book Two,Author Two,to-read\n\
                    9781122334455,Book Three,Author Three,currently-reading\n\
                    9785555555555,Book Four,Author Four,to-read\n";
    
    let indexed = get_storygraph_rows_with_indices(contents);
    
    // Only to-read rows are kept, with their raw (unfiltered) record positions
    assert_eq!(indexed.len(), 2);
    assert_eq!(indexed[0].0, 1);
    assert_eq!(indexed[0].1.title, Some("Book Two".to_string()));
    assert_eq!(indexed[1].0, 3);
    assert_eq!(indexed[1].1.title, Some("Book Four".to_string()));
}

#[test]
fn test_get_storygraph_rows_matches_with_indices_version() {
    let contents = "ISBN/UID,Title,Author,Read Status\n\
                    9781234567890,Book One,Author One,to-read\n\
                    9780987654321,Book Two,Author Two,read\n";
    
    let plain = get_storygraph_rows(contents);
    let indexed = get_storygraph_rows_with_indices(contents)
        .into_iter()
        .map(|(_, row)| row)
        .collect::<Vec<_>>();
    
    assert_eq!(plain.len(), indexed.len());
    assert_eq!(plain[0].title, indexed[0].title);
}

// ============================================================================
// Hardcover Export Tests
// ============================================================================

#[test]
fn test_find_hardcover_missing_books_uses_raw_source_indices() {
    let sg_contents = "ISBN/UID,Title,Author,Read Status\n\
                       9781234567890,Book One,Author One,read\n\
                       0987654321,Book Two,Author Two,to-read\n\
                       9781122334455,Book Three,Author Three,to-read\n\
                       5555555555,Book Four,Author Four,to-read\n";
    let hc_contents = "Title,Author,ISBN 10,ISBN 13\n\
                       Book Three,Author Three,,9781122334455\n";
    
    let hc_rows = get_hardcover_rows(hc_contents);
    let indexed_sg_rows = get_storygraph_rows_with_indices(sg_contents);
    
    let export_rows = find_hardcover_missing_books(hc_rows, indexed_sg_rows);
    
    // Book Three exists in Hardcover by ISBN 13; Books Two and Four are missing.
    // source_index must be the raw record position (1 and 3), not the cleaned-list position.
    assert_eq!(export_rows.len(), 2);
    assert_eq!(export_rows[0].title, Some("Book Two".to_string()));
    assert_eq!(export_rows[0].source_index, 1);
    assert_eq!(export_rows[1].title, Some("Book Four".to_string()));
    assert_eq!(export_rows[1].source_index, 3);
}

#[test]
fn test_hardcover_export_end_to_end_preserves_raw_records() {
    use tempfile::TempDir;
    
    // A realistic Storygraph export: read books and a missing-ISBN row before the to-read rows
    let sg_contents = "ISBN/UID,Title,Author,Read Status,Format\n\
                       9781234567890,Book One,Author One,read,hardcover\n\
                       ,Untracked Book,Some Author,to-read,paperback\n\
                       0987654321,Book Two,Author Two,to-read,hardcover\n\
                       9781122334455,Book Three,Author Three,to-read,paperback\n";
    let hc_contents = "Title,Author,ISBN 10,ISBN 13\n\
                       Book Three,Author Three,,9781122334455\n";
    
    let hc_rows = get_hardcover_rows(hc_contents);
    let indexed_sg_rows = get_storygraph_rows_with_indices(sg_contents);
    let export_rows = find_hardcover_missing_books(hc_rows, indexed_sg_rows);
    
    // Book Three is in Hardcover; the ISBN-less row is filtered from matching.
    // Only Book Two survives, with its raw record index (2).
    assert_eq!(export_rows.len(), 1);
    assert_eq!(export_rows[0].title, Some("Book Two".to_string()));
    assert_eq!(export_rows[0].source_index, 2);
    
    let storygraph_csv = StorygraphCsv::from_string(sg_contents).unwrap();
    let source_indices = selected_source_indices(&export_rows);
    assert_eq!(source_indices, vec![2]);
    
    let temp_dir = TempDir::new().unwrap();
    let output_path = temp_dir.path().join("hardcover_export.csv");
    save_hardcover_export(&storygraph_csv, &source_indices, output_path.to_str().unwrap()).unwrap();
    
    // The output preserves all original columns and contains exactly the selected raw record
    let output_contents = std::fs::read_to_string(&output_path).unwrap();
    let mut reader = csv::Reader::from_reader(output_contents.as_bytes());
    let headers: Vec<String> = reader.headers().unwrap().iter().map(|h| h.to_string()).collect();
    assert_eq!(headers, vec!["ISBN/UID", "Title", "Author", "Read Status", "Format"]);
    
    let records: Vec<csv::StringRecord> = reader.records().map(|r| r.unwrap()).collect();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].get(1), Some("Book Two"));
    assert_eq!(records[0].get(4), Some("hardcover"));
}

#[test]
fn test_selected_source_indices_only_selected_rows() {
    let mut rows = vec![
        ExportRow::new("1".to_string(), "to-read".to_string(), Some("A".to_string()), None, 4),
        ExportRow::new("2".to_string(), "to-read".to_string(), Some("B".to_string()), None, 7),
    ];
    rows[0].selected = false;
    
    assert_eq!(selected_source_indices(&rows), vec![7]);
}

// ============================================================================
// File Validation Tests
// ============================================================================

#[test]
fn test_validate_goodreads_only_isbn13_column() {
    let contents = "Title,Author,ISBN13\nBook,Author,9781234567890\n";
    assert!(validate_file(Target::Goodreads, contents).is_ok());
}

#[test]
fn test_validate_goodreads_only_isbn_column() {
    let contents = "Title,Author,ISBN\nBook,Author,1234567890\n";
    assert!(validate_file(Target::Goodreads, contents).is_ok());
}

#[test]
fn test_validate_goodreads_missing_title() {
    let contents = "Author,ISBN13\nAuthor,9781234567890\n";
    let err = validate_file(Target::Goodreads, contents).unwrap_err();
    assert!(err.contains("Goodreads"));
    assert!(err.contains("Title"));
}

#[test]
fn test_validate_goodreads_no_isbn_columns() {
    let contents = "Title,Author\nBook,Author\n";
    let err = validate_file(Target::Goodreads, contents).unwrap_err();
    assert!(err.contains("ISBN or ISBN13"));
}

#[test]
fn test_validate_hardcover_only_isbn13_column() {
    let contents = "Title,Author,ISBN 13\nBook,Author,9781234567890\n";
    assert!(validate_file(Target::Hardcover, contents).is_ok());
}

#[test]
fn test_validate_hardcover_only_isbn10_column() {
    let contents = "Title,Author,ISBN 10\nBook,Author,1234567890\n";
    assert!(validate_file(Target::Hardcover, contents).is_ok());
}

#[test]
fn test_validate_hardcover_missing_author() {
    let contents = "Title,ISBN 10\nBook,1234567890\n";
    let err = validate_file(Target::Hardcover, contents).unwrap_err();
    assert!(err.contains("Hardcover"));
    assert!(err.contains("Author"));
}

#[test]
fn test_validate_hardcover_no_isbn_columns() {
    let contents = "Title,Author\nBook,Author\n";
    let err = validate_file(Target::Hardcover, contents).unwrap_err();
    assert!(err.contains("ISBN 10 or ISBN 13"));
}

#[test]
fn test_validate_hardcover_full_export_headers() {
    let contents = "Title,Author,Series,Status,Privacy,Hardcover Book ID,Hardcover Edition ID,ISBN 10,ISBN 13,ASIN\n\
                    Book,Author,,Want to Read,Public,1,2,1234567890,9781234567890,\n";
    assert!(validate_file(Target::Hardcover, contents).is_ok());
}

// ============================================================================
// ISBN-10 <-> ISBN-13 Conversion Tests
// ============================================================================

#[test]
fn test_isbn13_to_10_known_value() {
    // 9780306406157 -> 0306406152 (standard worked example)
    assert_eq!(isbn13_to_10("9780306406157"), Some("0306406152".to_string()));
}

#[test]
fn test_isbn10_to_13_known_value() {
    assert_eq!(isbn10_to_13("0306406152"), Some("9780306406157".to_string()));
}

#[test]
fn test_isbn10_with_x_check_digit() {
    // 080442957X -> 9780804429573
    assert_eq!(isbn10_to_13("080442957X"), Some("9780804429573".to_string()));
    // and back
    assert_eq!(isbn13_to_10("9780804429573"), Some("080442957X".to_string()));
}

#[test]
fn test_isbn13_not_978_has_no_isbn10() {
    // 979-prefixed ISBN-13 has no ISBN-10 equivalent
    assert_eq!(isbn13_to_10("9791234567890"), None);
}

#[test]
fn test_isbn10_invalid_check_digit_rejected() {
    assert_eq!(isbn10_to_13("0306406159"), None);
}

#[test]
fn test_isbn13_invalid_check_digit_rejected() {
    assert_eq!(isbn13_to_10("9780306406158"), None);
}

#[test]
fn test_isbn_variants_returns_both_forms() {
    let v = isbn_variants("9780306406157");
    assert!(v.contains(&"9780306406157".to_string()));
    assert!(v.contains(&"0306406152".to_string()));
    assert_eq!(v.len(), 2);
}

#[test]
fn test_isbn_variants_from_isbn10() {
    let v = isbn_variants("0306406152");
    assert!(v.contains(&"0306406152".to_string()));
    assert!(v.contains(&"9780306406157".to_string()));
}

#[test]
fn test_isbn_variants_non_isbn_passthrough() {
    assert_eq!(isbn_variants("not-an-isbn"), vec!["notanisbn".to_string()]);
    assert_eq!(isbn_variants(""), Vec::<String>::new());
}

#[test]
fn test_isbn_variants_strips_formatting() {
    let v = isbn_variants("=\"9780306406157\"");
    assert!(v.contains(&"9780306406157".to_string()));
}
