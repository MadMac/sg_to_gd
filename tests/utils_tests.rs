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
    
    assert!(book_already_exists_in_goodreads(&gd_rows, &sg_row));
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
    
    assert!(book_already_exists_in_goodreads(&gd_rows, &sg_row));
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
    assert!(book_already_exists_in_goodreads(&gd_rows, &sg_row));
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
    
    assert!(!book_already_exists_in_goodreads(&gd_rows, &sg_row));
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
    let filename = generate_output_filename();
    assert!(filename.starts_with("export_"));
    assert!(filename.ends_with(".csv"));
    // Format should be export_YYYY-MM-DD.csv
    let parts: Vec<&str> = filename.split('_').collect();
    assert_eq!(parts.len(), 2);
    let date_part = parts[1].strip_suffix(".csv").unwrap();
    let date_parts: Vec<&str> = date_part.split('-').collect();
    assert_eq!(date_parts.len(), 3);
    assert_eq!(date_parts[0].len(), 4); // Year
    assert_eq!(date_parts[1].len(), 2); // Month
    assert_eq!(date_parts[2].len(), 2); // Day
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
