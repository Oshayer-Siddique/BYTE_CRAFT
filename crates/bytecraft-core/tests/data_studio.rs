use bytecraft_core::data::{
    Algorithm, StructuredFormat, TableFormat, TableOptions, checksum, convert_structured,
    convert_table,
};
use std::fs;

#[test]
fn calculates_and_verifies_four_known_digests() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("abc.txt");
    fs::write(&file, b"abc").unwrap();
    for (algorithm, expected) in [
        (
            Algorithm::Sha256,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        ),
        (
            Algorithm::Sha512,
            "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f",
        ),
        (
            Algorithm::Blake3,
            "6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85",
        ),
        (Algorithm::Md5, "900150983cd24fb0d6963f7d28e17f72"),
    ] {
        let result = checksum(
            &file,
            algorithm,
            Some(&expected.to_ascii_uppercase()),
            || false,
        )
        .unwrap();
        assert_eq!(result.value, expected);
        assert_eq!(result.bytes, 3);
        assert_eq!(result.matches, Some(true));
        assert_eq!(
            checksum(&file, algorithm, Some(&"0".repeat(expected.len())), || {
                false
            })
            .unwrap()
            .matches,
            Some(false)
        );
        assert!(checksum(&file, algorithm, None, || true).is_err());
    }
}

fn table_options() -> TableOptions {
    TableOptions {
        header: true,
        input_delimiter: None,
        output_delimiter: None,
        quote: '"',
    }
}

#[test]
fn table_routes_preserve_quoted_cells_and_report_json_type_changes() {
    let root = tempfile::tempdir().unwrap();
    let csv = root.path().join("notes.csv");
    let tsv = root.path().join("table.tsv");
    let json = root.path().join("table.json");
    let csv2 = root.path().join("again.csv");
    fs::write(
        &csv,
        "\u{feff}name,code,note\r\nবাংলা,007,\"line 1, line 2\nline 3\"\r\n",
    )
    .unwrap();
    convert_table(
        &csv,
        &tsv,
        TableFormat::Csv,
        TableFormat::Tsv,
        table_options(),
        || false,
    )
    .unwrap();
    convert_table(
        &tsv,
        &json,
        TableFormat::Tsv,
        TableFormat::Json,
        table_options(),
        || false,
    )
    .unwrap();
    let value: serde_json::Value = serde_json::from_slice(&fs::read(&json).unwrap()).unwrap();
    assert_eq!(value[0]["code"], "007");
    assert_eq!(value[0]["note"], "line 1, line 2\nline 3");
    assert_eq!(value[0]["name"], "বাংলা");
    let result = convert_table(
        &json,
        &csv2,
        TableFormat::Json,
        TableFormat::Csv,
        table_options(),
        || false,
    )
    .unwrap();
    assert!(result.note.is_some());
    assert!(
        convert_table(
            &csv,
            &tsv,
            TableFormat::Csv,
            TableFormat::Tsv,
            table_options(),
            || false
        )
        .is_err()
    );
}

#[test]
fn structured_routes_verify_compatible_data_and_xml_child_order() {
    use StructuredFormat::{Json, Toml, Xml, Yaml};
    let root = tempfile::tempdir().unwrap();
    let json = root.path().join("config.json");
    let yaml = root.path().join("config.yaml");
    let toml = root.path().join("config.toml");
    let json2 = root.path().join("converted.json");
    let config = r#"{"retries":3,"enabled":true,"location":{"name":"বাংলা","ids":["007","008"]}}"#;
    fs::write(&json, config).unwrap();
    convert_structured(&json, &yaml, Json, Yaml, || false).unwrap();
    convert_structured(&yaml, &toml, Yaml, Toml, || false).unwrap();
    convert_structured(&toml, &json2, Toml, Json, || false).unwrap();
    let data = |path| {
        serde_json::from_str::<serde_json::Value>(&fs::read_to_string(path).unwrap()).unwrap()
    };
    assert_eq!(data(&json), data(&json2));

    let xml = root.path().join("source.xml");
    let tree = root.path().join("tree.json");
    let rebuilt = root.path().join("rebuilt.xml");
    fs::write(
        &xml,
        "<note id=\"a&amp;b\">before<item>one</item>after<item>two</item></note>",
    )
    .unwrap();
    convert_structured(&xml, &tree, Xml, Json, || false).unwrap();
    assert_eq!(data(&tree)["children"][2], "after");
    convert_structured(&tree, &rebuilt, Json, Xml, || false).unwrap();
    assert!(
        fs::read_to_string(&rebuilt)
            .unwrap()
            .contains("<note id=\"a&amp;b\">before<item>one</item>after<item>two</item></note>")
    );
    let generic = root.path().join("generic.xml");
    assert!(
        convert_structured(&json, &generic, Json, Xml, || false)
            .unwrap()
            .note
            .is_some()
    );
}

#[test]
fn rejects_ambiguous_or_invalid_data_without_creating_an_output() {
    let root = tempfile::tempdir().unwrap();
    let json = root.path().join("input.json");
    let toml = root.path().join("output.toml");
    for invalid in [r#"{"duplicate":1,"duplicate":2}"#, r#"{"missing":null}"#] {
        fs::write(&json, invalid).unwrap();
        assert!(
            convert_structured(
                &json,
                &toml,
                StructuredFormat::Json,
                StructuredFormat::Toml,
                || false
            )
            .is_err()
        );
        assert!(!toml.exists());
    }
    let csv = root.path().join("input.csv");
    let output = root.path().join("output.json");
    for invalid in [
        b"one,one\n1,2\n".as_slice(),
        b"one,two\n\"unclosed,2\n",
        b"one,two\n\xff,2\n",
    ] {
        fs::write(&csv, invalid).unwrap();
        assert!(
            convert_table(
                &csv,
                &output,
                TableFormat::Csv,
                TableFormat::Json,
                table_options(),
                || false
            )
            .is_err()
        );
        assert!(!output.exists());
    }
}
