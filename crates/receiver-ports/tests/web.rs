//! The web unit's port against a stand-in of the routes the receiver states for it (`docs/boundary-api.md`,
//! 「The web unit」).

use bmo_chat_client::{ChatAccountWay, ChatMessengerAccount};
use receiver_ports::http::{Peer, PortFailure};
use receiver_ports::web::{HttpWeb, Offered, OrganisationUnit, Relation, Render, User, Web};
use serde_json::{Map, json};

use crate::stand_in::{StandIn, call};

#[tokio::test]
async fn the_account_model_a_user_and_a_fixed_line_go_out_as_the_receiver_states_them() {
  let unit = StandIn::start().await;
  let web = HttpWeb::new(&unit.peer("t"));

  unit.answer("GET /accounts/model", 200, json!({ "inForce": true }));
  unit.answer("GET /senders/42/user", 200, json!({ "user": "user-a" }));
  unit.answer(
    "GET /senders/43/user",
    404,
    json!({ "code": "not_found", "error": "No user is linked." }),
  );
  unit.answer("GET /users/user-a", 200, json!({ "user": "user-a", "administrator": true }));
  unit.answer("POST /words/render", 200, json!({ "text": "Resting until nine." }));

  assert!(web.model_in_force().await.unwrap());
  assert_eq!(web.user_of_sender(42).await.unwrap().as_deref(), Some("user-a"));
  assert_eq!(
    web.user_of_sender(43).await.unwrap(),
    None,
    "a sender linked to no user is found as none"
  );
  assert_eq!(
    web.user("user-a").await.unwrap(),
    User {
      user: "user-a".to_owned(),
      administrator: true,
    }
  );

  let mut fields = Map::new();

  fields.insert("until".to_owned(), json!(32_400));

  let line = Render {
    code: "rest-begins".to_owned(),
    fields,
    language: "en".to_owned(),
  };

  assert_eq!(web.render(&line).await.unwrap(), "Resting until nine.");

  assert_eq!(
    unit.took(),
    [
      call("GET /accounts/model", "", None),
      call("GET /senders/42/user", "", None),
      call("GET /senders/43/user", "", None),
      call("GET /users/user-a", "", None),
      call(
        "POST /words/render",
        "",
        Some(json!({ "code": "rest-begins", "until": 32400, "language": "en" }))
      ),
    ]
  );
}

#[tokio::test]
async fn an_organisation_unit_is_read_as_its_home_members_then_its_post_holders_each_once() {
  let unit = StandIn::start().await;
  let web = HttpWeb::new(&unit.peer("t"));

  unit.answer(
    "GET /units/5",
    200,
    json!({
      "id": 5, "name": "Design", "company": { "id": 1, "name": "Co" }, "path": [], "children": [],
      "heads": ["7"], "members": ["7", "8"], "roles": [], "acting": null,
      "concurrent": [{ "user": "9", "head": false }, { "user": "8", "head": true }],
    }),
  );
  unit.answer("GET /units/6", 404, json!({ "code": "not-found", "error": "No such unit." }));

  assert_eq!(
    web.organisation_unit(5).await.unwrap(),
    Some(OrganisationUnit {
      id: 5,
      name: "Design".to_owned(),
      people: vec![7, 8, 9],
    })
  );
  assert_eq!(web.organisation_unit(6).await.unwrap(), None, "a unit the web unit does not hold");
}

#[tokio::test]
async fn a_users_company_is_the_company_its_unit_names_and_none_for_a_user_placed_in_no_unit() {
  let unit = StandIn::start().await;
  let web = HttpWeb::new(&unit.peer("t"));

  unit.answer(
    "GET /users/7/unit",
    200,
    json!({
      "user": "7", "unit": { "id": 5, "name": "Design" }, "company": { "id": 1, "name": "Co" },
      "path": [{ "id": 1, "name": "Co" }, { "id": 5, "name": "Design" }],
    }),
  );
  unit.answer("GET /users/8/unit", 404, json!({ "code": "not-found", "error": "No such user." }));

  assert_eq!(web.company_of("7").await.unwrap(), Some(1));
  assert_eq!(web.company_of("8").await.unwrap(), None, "a user placed in no unit");
}

#[tokio::test]
async fn the_chat_services_an_account_may_use_are_what_its_chain_s_links_narrowed_and_nothing_else_narrows()
{
  let unit = StandIn::start().await;
  let web = HttpWeb::new(&unit.peer("t"));

  // A unit's link narrowed the setting: the list it resolved to stands.
  unit.answer(
    "GET /chain/kinds/chat.services/resolve",
    200,
    json!({
      "kind": "chat.services", "subject": "person:7", "value": ["telegram"],
      "layers": [{ "link": "unit:3", "value": ["telegram"] }], "path": ["platform", "unit:3", "person:7"],
    }),
  );

  assert_eq!(web.chat_services_of(7).await.unwrap(), Offered::Keys(vec!["telegram".to_owned()]));

  let asked = unit.calls().pop().unwrap();

  assert_eq!((asked.query.as_str(), asked.authorization.as_deref()), ("person=7", Some("Bearer t")));

  // No link said a word: the setting's default, the list it was declared with, narrows nothing.
  unit.answer(
    "GET /chain/kinds/chat.services/resolve",
    200,
    json!({
      "kind": "chat.services", "subject": "person:7", "value": ["telegram"], "layers": [],
      "path": ["platform", "unit:3", "person:7"],
    }),
  );

  assert_eq!(
    web.chat_services_of(7).await.unwrap(),
    Offered::Unnarrowed,
    "the declared default alone"
  );

  unit.answer(
    "GET /chain/kinds/chat.services/resolve",
    404,
    json!({ "code": "no-such-kind", "error": "No such kind." }),
  );

  assert_eq!(web.chat_services_of(7).await.unwrap(), Offered::Unnarrowed, "a kind no unit declared");

  unit.answer(
    "GET /chain/kinds/chat.services/resolve",
    503,
    json!({ "code": "down", "error": "Down." }),
  );

  assert!(web.chat_services_of(7).await.is_err(), "a chain that cannot be read is no answer");
}

#[tokio::test]
async fn a_persons_messenger_account_is_the_one_a_link_of_their_chain_set_and_none_where_none_did() {
  let unit = StandIn::start().await;
  let web = HttpWeb::new(&unit.peer("t"));
  let on_node = ChatMessengerAccount {
    mode: ChatAccountWay::Node,
    handle: None,
    node: Some("node-a".to_owned()),
  };

  unit.answer(
    "GET /chain/kinds/chat.road-a.account/resolve",
    200,
    json!({
      "kind": "chat.road-a.account", "subject": "person:7", "value": { "mode": "node", "node": "node-a" },
      "layers": [{ "link": "person:7", "value": { "mode": "node", "node": "node-a" } }],
      "path": ["person:7"],
    }),
  );

  assert_eq!(web.messenger_account_of(7, "road-a").await.unwrap(), Some(on_node));
  assert_eq!(unit.calls().pop().unwrap().query, "person=7");

  unit.answer(
    "GET /chain/kinds/chat.road-a.account/resolve",
    200,
    json!({ "kind": "chat.road-a.account", "subject": "person:7", "value": null, "layers": [], "path": ["person:7"] }),
  );

  assert_eq!(web.messenger_account_of(7, "road-a").await.unwrap(), None, "no link said a word");

  unit.answer(
    "GET /chain/kinds/chat.road-a.account/resolve",
    404,
    json!({ "code": "no-such-kind", "error": "No such kind." }),
  );

  assert_eq!(web.messenger_account_of(7, "road-a").await.unwrap(), None, "a kind no unit declared");

  unit.answer(
    "GET /chain/kinds/chat.road-a.account/resolve",
    200,
    json!({
      "kind": "chat.road-a.account", "subject": "person:7", "value": { "mode": "elsewhere" },
      "layers": [{ "link": "person:7", "value": { "mode": "elsewhere" } }], "path": ["person:7"],
    }),
  );

  assert!(
    web.messenger_account_of(7, "road-a").await.is_err(),
    "a value that is no messenger account"
  );

  unit.answer(
    "GET /chain/kinds/chat.road-a.account/resolve",
    503,
    json!({ "code": "down", "error": "Down." }),
  );

  assert!(
    web.messenger_account_of(7, "road-a").await.is_err(),
    "a chain that cannot be read is no answer"
  );
}

#[tokio::test]
async fn a_sender_is_linked_to_a_user_as_that_user_and_one_another_user_holds_is_refused() {
  let unit = StandIn::start().await;
  let web = HttpWeb::new(&unit.peer("t"));

  unit.answer_empty("PUT /users/7/senders/42", 204);
  unit.answer(
    "PUT /users/7/senders/43",
    409,
    json!({ "code": "sender-linked", "error": "Another user holds the sender." }),
  );

  web.link_sender("7", 42).await.unwrap();
  assert!(web.link_sender("7", 43).await.is_err());

  let linked: Vec<(String, Option<String>, Option<String>)> = unit
    .calls()
    .into_iter()
    .map(|call| (call.route, call.owner_key, call.authorization))
    .collect();
  let made = |sender: i64| {
    (
      format!("PUT /users/7/senders/{sender}"),
      Some("7".to_owned()),
      Some("Bearer t".to_owned()),
    )
  };

  assert_eq!(linked, [made(42), made(43)]);
}

#[tokio::test]
async fn the_people_are_read_under_the_service_credential_alone() {
  let unit = StandIn::start().await;
  let web = HttpWeb::new(&unit.peer("t"));

  unit.answer(
    "GET /users",
    200,
    json!({ "users": [
      { "user": "1", "name": "admin", "fullName": "", "administrator": true },
      { "user": "7", "name": "tester", "fullName": "", "administrator": false },
    ] }),
  );

  assert_eq!(web.users().await.unwrap(), ["1", "7"]);

  let asked = unit.calls().pop().unwrap();

  assert_eq!(
    (asked.route.as_str(), asked.owner_key.as_deref(), asked.owner_role.as_deref()),
    ("GET /users", None, None)
  );
}

#[tokio::test]
async fn the_relation_calls_go_out_in_the_account_services_shape() {
  let unit = StandIn::start().await;
  let web = HttpWeb::new(&unit.peer("t"));
  let room = Relation {
    subject: "user:7".to_owned(),
    relation: "owner".to_owned(),
    object: "receiver/room:-1001".to_owned(),
  };
  let admin = Relation {
    subject: "user:7".to_owned(),
    relation: "admin".to_owned(),
    object: "platform:root".to_owned(),
  };

  unit.answer("POST /relations/check", 200, json!({ "allowed": true }));
  unit.answer("POST /relations/checks", 200, json!({ "allowed": [true, false] }));
  unit.answer("POST /relations/subjects", 200, json!({ "subjects": ["user:7", "unit:3"] }));
  unit.answer_empty("PUT /relations", 204);
  unit.answer_empty("DELETE /relations", 204);

  assert!(web.relation_allowed(&room).await.unwrap());
  assert_eq!(web.relations_allowed(&[room.clone(), admin.clone()]).await.unwrap(), [true, false]);
  assert_eq!(web.relations_allowed(&[]).await.unwrap(), Vec::<bool>::new(), "no checks ask nothing");
  assert_eq!(web.relation_holders("admin", "platform:root").await.unwrap(), ["user:7", "unit:3"]);
  web.relation_written(&room).await.unwrap();
  web.relation_removed(&room).await.unwrap();

  let tuple = json!({ "subject": "user:7", "relation": "owner", "object": "receiver/room:-1001" });

  assert_eq!(
    unit.took(),
    [
      call("POST /relations/check", "", Some(tuple.clone())),
      call(
        "POST /relations/checks",
        "",
        Some(json!({ "checks": [
          tuple.clone(),
          { "subject": "user:7", "relation": "admin", "object": "platform:root" },
        ] }))
      ),
      call(
        "POST /relations/subjects",
        "",
        Some(json!({ "relation": "admin", "object": "platform:root" }))
      ),
      call("PUT /relations", "", Some(tuple.clone())),
      call("DELETE /relations", "", Some(tuple)),
    ]
  );
}

#[tokio::test]
async fn a_relation_call_with_no_token_is_not_made_and_refuses() {
  let unit = StandIn::start().await;
  let web = HttpWeb::new(&unit.peer(""));
  let room = Relation {
    subject: "user:7".to_owned(),
    relation: "owner".to_owned(),
    object: "receiver/room:-1001".to_owned(),
  };

  unit.answer("POST /relations/check", 200, json!({ "allowed": true }));
  unit.answer("POST /relations/checks", 200, json!({ "allowed": [true] }));
  unit.answer("POST /relations/subjects", 200, json!({ "subjects": ["user:7"] }));
  unit.answer_empty("PUT /relations", 204);
  unit.answer_empty("DELETE /relations", 204);

  assert!(matches!(web.relation_allowed(&room).await, Err(PortFailure::NoToken { .. })));
  assert!(web.relations_allowed(std::slice::from_ref(&room)).await.is_err());
  assert!(web.relation_holders("owner", "receiver/room:-1001").await.is_err());
  assert!(web.relation_written(&room).await.is_err());
  assert!(web.relation_removed(&room).await.is_err());
  assert_eq!(unit.took(), [], "no call goes out without a token");

  let unnamed = HttpWeb::new(&Peer {
    base: String::new(),
    token: "t".to_owned(),
    old_token: None,
  });

  assert!(matches!(unnamed.relation_allowed(&room).await, Err(PortFailure::NotAnAddress { .. })));
}

#[tokio::test]
async fn a_relation_check_answered_with_a_failure_an_unreadable_body_or_the_wrong_count_refuses() {
  let unit = StandIn::start().await;
  let web = HttpWeb::new(&unit.peer("t"));
  let room = Relation {
    subject: "user:7".to_owned(),
    relation: "owner".to_owned(),
    object: "receiver/room:-1001".to_owned(),
  };

  unit.answer("POST /relations/check", 503, json!({ "code": "not-ready", "error": "Not yet." }));
  unit.answer("POST /relations/checks", 200, json!({ "allowed": [true, true] }));

  assert!(web.relation_allowed(&room).await.is_err(), "a store that does not answer refuses");
  assert!(
    matches!(
      web.relations_allowed(std::slice::from_ref(&room)).await,
      Err(PortFailure::Undecodable { .. })
    ),
    "two answers to one check are no answer"
  );

  unit.answer("POST /relations/check", 200, json!({ "allowed": "yes" }));

  assert!(matches!(web.relation_allowed(&room).await, Err(PortFailure::Undecodable { .. })));
}

#[tokio::test]
async fn a_web_unit_called_under_a_key_names_it_in_a_caller_key_header_beside_the_bearer_and_asks_who_a_key_is()
 {
  let unit = StandIn::start().await;
  let web = HttpWeb::new(&unit.peer("t")).with_caller_key("receiver-key");
  let room = Relation {
    subject: "agency/agent:agent-a".to_owned(),
    relation: "member".to_owned(),
    object: "receiver/room:7".to_owned(),
  };

  unit.answer("PUT /relations", 204, json!({}));
  unit.answer("POST /callers/check", 200, json!({ "caller": "agent-b", "holds": true }));
  unit.answer("GET /chain/kinds/chat.services/resolve", 200, json!({ "value": [], "layers": [] }));

  web.relation_written(&room).await.unwrap();
  web.chat_services_of(7).await.unwrap();

  let verdict = web
    .caller_verdict("agent-b-key", "editor", "receiver/room:*", Some("user:5"))
    .await
    .unwrap();

  assert_eq!((verdict.caller.as_deref(), verdict.holds), (Some("agent-b"), true));

  let calls = unit.calls();

  assert_eq!(
    calls
      .iter()
      .map(|call| (call.route.as_str(), call.caller_key.as_deref(), call.authorization.as_deref()))
      .collect::<Vec<_>>(),
    [
      ("PUT /relations", Some("receiver-key"), Some("Bearer t")),
      ("GET /chain/kinds/chat.services/resolve", Some("receiver-key"), Some("Bearer t")),
      ("POST /callers/check", Some("receiver-key"), Some("Bearer t")),
    ]
  );
  assert_eq!(
    calls[2].body,
    Some(
      json!({ "key": "agent-b-key", "relation": "editor", "object": "receiver/room:*", "for": "user:5" })
    ),
    "the key judged goes in the body, and the person it acts for beside it, the receiver's own key in the header"
  );
}

#[tokio::test]
async fn a_web_unit_called_under_no_key_sends_no_caller_key_and_a_key_check_without_a_token_is_not_made() {
  let unit = StandIn::start().await;
  let web = HttpWeb::new(&unit.peer("t"));

  unit.answer("POST /callers/check", 200, json!({ "caller": null, "holds": false }));

  let verdict = web.caller_verdict("unknown", "viewer", "receiver/room:*", None).await.unwrap();

  assert_eq!(
    (verdict.caller, verdict.holds),
    (None, false),
    "a key the service does not know holds nothing"
  );
  assert_eq!(unit.calls()[0].caller_key, None);

  let tokenless = HttpWeb::new(&unit.peer(""));

  assert!(matches!(
    tokenless.caller_verdict("k", "viewer", "receiver/room:*", None).await,
    Err(PortFailure::NoToken { .. })
  ));
  assert_eq!(unit.calls().len(), 1, "no call goes out without a token");
}
