use federation::ids::{EventId, Local, ServerName, UserId};

#[test]
fn names_read_back_as_written() {
  for name in ["a.example", "a.example/bmo", "a.example:8443/bmo/two", "[::1]:8443"] {
    assert_eq!(name.parse::<ServerName>().expect(name).to_string(), name);
  }
  for id in ["@7:a.example:8443/bmo", "@helper-agent:a.example/bmo"] {
    assert_eq!(id.parse::<UserId>().expect(id).to_string(), id);
  }
  let agent: UserId = "@my-helper-agent:a.example".parse().expect("an agent");
  assert_eq!(agent.local(), &Local::Supervisor("my-helper".to_owned()));
  let id = EventId([9; 32]);
  assert_eq!(id.to_string().parse(), Ok(id));
}

#[test]
fn a_name_written_another_way_is_refused() {
  let servers = [
    "",
    "https://a.example",
    "a.example/",
    "A.example",
    "a.example:443",
    "a@a.example",
    "a.example/x?y",
    "a.example/x,y",
    "a.example/../b",
  ];
  for name in servers {
    assert!(name.parse::<ServerName>().is_err(), "{name}");
  }
  for id in [
    "7:a.example",
    "@07:a.example",
    "@0:a.example",
    "@name:a.example",
    "@-agent:a.example",
    "@7",
  ] {
    assert!(id.parse::<UserId>().is_err(), "{id}");
  }
  assert!("short".parse::<EventId>().is_err());
}
