//! The web addresses of `src/web_address.rs`: where an address ends, and what a markdown link is.

use bmo_receiver::js::chars;
use bmo_receiver::web_address::{address_as_written, markdown_link_at};

#[test]
fn an_address_ends_where_the_sentence_takes_over() {
  let korean = std::fs::read_to_string("tests/fixtures/korean-address-path.txt")
    .expect("the Korean address path fixture reads");

  assert_eq!(address_as_written("https://example.com/a)."), "https://example.com/a");
  assert_eq!(
    address_as_written("https://en.wikipedia.org/wiki/A_(b))"),
    "https://en.wikipedia.org/wiki/A_(b)",
  );
  assert_eq!(
    address_as_written(&format!("https://example.com/{}", korean.trim())),
    "https://example.com/",
  );
}

#[test]
fn a_link_needs_its_parentheses_and_no_space() {
  assert!(markdown_link_at(&chars("[a](b c)"), 0).is_none());
  assert!(markdown_link_at(&chars("[a] (b)"), 0).is_none());
  assert_eq!(markdown_link_at(&chars("[a [b]](c(d))"), 0).map(|link| link.url), Some("c(d)".into()));
}
