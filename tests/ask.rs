//! What a round is handed beside its words: each document as it went in.

use bmo_receiver::chat::ask::handed_of;

#[test]
fn a_round_is_handed_each_document_by_its_source_and_its_path() {
  let built = vec![
    ("knowledge".to_owned(), "knowledge/sample.md".to_owned()),
    ("person".to_owned(), "people/tester.md".to_owned()),
  ];
  let handed = handed_of(&built);

  assert_eq!(
    handed
      .iter()
      .map(|(source, text, state)| (source.as_str(), text.as_str(), *state))
      .collect::<Vec<_>>(),
    vec![("knowledge", "knowledge/sample.md", None), ("person", "people/tester.md", None)],
  );
  assert_eq!(handed_of(&[]), vec![]);
}
