//! A send asked of the running receiver: how it is written, who asks it, and what the receiver's answer says
//! of it (docs/chat-mcp.md, 「How a call runs」).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use room_calls::bot::Service;
use room_calls::line::{Line, Room};
use room_calls::sends::{
  Act, Asked, Asker, BriefInput, BriefKind, FileInput, FileToSend, PhotoInput, Picture, RandomDrawInput,
  ReactInput, SENDS_PATH, SayInput, SpeakInput, StickerInput, TalkInput, Unsent, VoiceInput, answered,
  ask_within,
};
use schemars::schema_for;
use serde_json::{Value, json};
use tokio::io::AsyncReadExt;
use tokio::net::TcpListener;

const ROOM: i64 = 4_200;

#[test]
fn an_asked_send_is_written_with_its_tool_its_input_and_its_asker() {
  let asked = Asked {
    asker: Asker {
      room: Some(ROOM),
      agent_name: Some("agent-a".to_owned()),
      by: Some(format!("chat:{ROOM}")),
      ..Asker::default()
    },
    act: Act::Sticker(StickerInput {
      chat: None,
      via: None,
      emoji: ":+1:".to_owned(),
      reply_to: None,
    }),
  };
  let written = serde_json::to_value(&asked).unwrap();

  assert_eq!(
    written,
    json!({
      "asker": { "room": ROOM, "agentName": "agent-a", "by": format!("chat:{ROOM}") },
      "tool": "sticker",
      "input": { "emoji": ":+1:" },
    }),
  );
  assert_eq!(serde_json::from_value::<Asked>(written).unwrap(), asked);
}

#[test]
fn a_message_number_past_2_to_the_53_is_read_whole_from_a_string_or_an_integer() {
  let number = 3_995_234_153_169_031_169_i64;
  let replied = |reply_to: Value| {
    serde_json::from_value::<SayInput>(json!({ "text": "hi", "replyTo": reply_to }))
      .map(|input| input.reply_to)
  };
  let reacted = |message: Value| {
    serde_json::from_value::<ReactInput>(json!({ "message": message, "emoji": "" }))
      .map(|input| input.message)
  };

  for written in [json!("3995234153169031169"), json!(number)] {
    assert_eq!(replied(written.clone()).unwrap(), Some(number));
    assert_eq!(reacted(written).unwrap(), number);
  }

  for none in [json!(null), json!("")] {
    assert_eq!(replied(none.clone()).unwrap(), None);
    assert!(reacted(none).is_err());
  }

  for wrong in [json!("12a"), json!("+12"), json!(1.5), json!("9223372036854775808")] {
    assert!(replied(wrong.clone()).is_err(), "{wrong}");
    assert!(reacted(wrong.clone()).is_err(), "{wrong}");
  }
}

// A number typed as one of a union is read by the caller as JSON, which rounds a long one.
#[test]
fn a_replied_message_is_declared_as_a_plain_string_no_call_has_to_name() {
  for schema in [
    schema_for!(SayInput),
    schema_for!(PhotoInput),
    schema_for!(FileInput),
    schema_for!(VoiceInput),
    schema_for!(TalkInput),
    schema_for!(SpeakInput),
    schema_for!(StickerInput),
  ] {
    let schema = schema.to_value();
    let replied = &schema["properties"]["replyTo"];

    assert_eq!(replied["type"], json!("string"), "{}", schema["title"]);
    assert_eq!(replied["pattern"], json!("^-?[0-9]+$"), "{}", schema["title"]);
    assert!(
      !schema["required"]
        .as_array()
        .is_some_and(|required| required.contains(&json!("replyTo")))
    );
  }
}

#[test]
fn a_picture_or_file_send_may_name_the_owners_message_and_no_other_send_does() {
  for schema in [schema_for!(PhotoInput), schema_for!(FileInput)] {
    let schema = schema.to_value();
    let named = &schema["properties"]["ownerMessage"];

    assert_eq!(named["type"], json!("string"), "{}", schema["title"]);
    assert_eq!(named["pattern"], json!("^-?[0-9]+$"), "{}", schema["title"]);
    assert!(
      !schema["required"]
        .as_array()
        .is_some_and(|required| required.contains(&json!("ownerMessage")))
    );
  }

  assert!(schema_for!(SayInput).to_value()["properties"].get("ownerMessage").is_none());
}

#[test]
fn a_brief_is_written_under_its_tool_with_its_kind_message_and_script() {
  let asked = Asked {
    asker: Asker {
      room: Some(ROOM),
      agent_name: Some("agent-a".to_owned()),
      ..Asker::default()
    },
    act: Act::Brief(BriefInput {
      chat: None,
      kind: BriefKind::Summary,
      message: 900,
      text: "The backup finished.".to_owned(),
      title: Some("Backup done".to_owned()),
      emotion: Some("happy".to_owned()),
      as_is: vec![],
    }),
  };

  assert_eq!(asked.act.tool(), "brief");
  assert!(!asked.act.holds_words());
  let written = serde_json::to_value(&asked).unwrap();

  assert_eq!(
    written,
    json!({
      "asker": { "room": ROOM, "agentName": "agent-a" },
      "tool": "brief",
      "input": {
        "kind": "summary",
        "message": 900,
        "text": "The backup finished.",
        "title": "Backup done",
        "emotion": "happy",
      },
    }),
  );
  assert_eq!(serde_json::from_value::<Asked>(written).unwrap(), asked);

  let schema = schema_for!(BriefInput).to_value();
  let message = &schema["properties"]["message"];

  assert_eq!(message["type"], json!("string"));
  assert_eq!(message["pattern"], json!("^-?[0-9]+$"));
  assert!(
    schema["required"]
      .as_array()
      .is_some_and(|required| required.contains(&json!("message"))),
    "{schema}"
  );
  assert_eq!(schema["properties"]["kind"]["enum"], json!(["summary", "full"]));
}

#[test]
fn a_file_send_is_written_with_its_files_and_caption() {
  let asked = Asked {
    asker: Asker {
      room: Some(ROOM),
      agent_name: Some("agent-a".to_owned()),
      ..Asker::default()
    },
    act: Act::File(FileInput {
      chat: None,
      via: None,
      files: vec![
        FileToSend {
          path: "/tmp/notes.txt".to_owned(),
          name: None,
        },
        FileToSend {
          path: "/tmp/report.pdf".to_owned(),
          name: Some("report.pdf".to_owned()),
        },
      ],
      caption: Some("the two of them".to_owned()),
      reply_to: None,
      owner_message: None,
      as_is: vec![],
    }),
  };
  let written = serde_json::to_value(&asked).unwrap();

  assert_eq!(
    written,
    json!({
      "asker": { "room": ROOM, "agentName": "agent-a" },
      "tool": "file",
      "input": {
        "files": [
          { "path": "/tmp/notes.txt" },
          { "path": "/tmp/report.pdf", "name": "report.pdf" },
        ],
        "caption": "the two of them",
      },
    }),
  );
  assert_eq!(serde_json::from_value::<Asked>(written).unwrap(), asked);
}

#[test]
fn a_voice_send_is_written_with_its_path_its_caption_and_what_it_says() {
  let asked = Asked {
    asker: Asker {
      room: Some(ROOM),
      agent_name: Some("agent-a".to_owned()),
      ..Asker::default()
    },
    act: Act::Voice(VoiceInput {
      chat: None,
      via: None,
      path: "/tmp/note.ogg".to_owned(),
      caption: Some("the news".to_owned()),
      said: Some("today's news".to_owned()),
      transcript: Some("the whole of the news".to_owned()),
      reply_to: None,
      as_is: vec![],
    }),
  };
  let written = serde_json::to_value(&asked).unwrap();

  assert_eq!(
    written,
    json!({
      "asker": { "room": ROOM, "agentName": "agent-a" },
      "tool": "voice",
      "input": {
        "path": "/tmp/note.ogg",
        "caption": "the news",
        "said": "today's news",
        "transcript": "the whole of the news",
      },
    }),
  );
  assert_eq!(serde_json::from_value::<Asked>(written).unwrap(), asked);
}

#[test]
fn a_line_a_spoken_talk_a_voice_note_and_a_caption_hold_words_and_nothing_else_does() {
  let photo = |caption: Option<&str>| {
    Act::Photo(PhotoInput {
      chat: None,
      via: None,
      pictures: vec![Picture {
        url: "https://example.com/a.png".to_owned(),
        label: None,
      }],
      caption: caption.map(str::to_owned),
      reply_to: None,
      owner_message: None,
      as_is: vec![],
    })
  };
  let say = Act::Say(SayInput {
    chat: None,
    via: None,
    text: "Done.".to_owned(),
    reply: false,
    reply_to: None,
    as_is: vec![],
  });
  let sticker = Act::Sticker(StickerInput {
    chat: None,
    via: None,
    emoji: "👍".to_owned(),
    reply_to: None,
  });

  assert!(say.holds_words());
  assert!(photo(Some("Here it is.")).holds_words());
  assert!(!photo(None).holds_words());
  assert!(!photo(Some("  ")).holds_words());
  assert!(!sticker.holds_words());
}

#[test]
fn a_draws_own_fields_leave_out_the_room_and_the_road() {
  let input: RandomDrawInput = serde_json::from_value(json!({
    "chat": ROOM,
    "via": "road-a",
    "shape": "range",
    "min": 1,
    "max": 6,
  }))
  .unwrap();

  assert_eq!(Value::Object(input.request()), json!({ "shape": "range", "min": 1, "max": 6 }));
}

#[test]
fn a_draw_naming_a_mode_does_not_read() {
  let read =
    serde_json::from_value::<RandomDrawInput>(json!({ "mode": "async", "shape": "dice", "sides": 6 }));

  assert!(read.unwrap_err().to_string().contains("mode"));
}

#[test]
fn the_asker_of_a_line_sets_the_send_off_from_the_lines_own_chat() {
  let line = Line {
    agent: Some("agent-a".to_owned()),
    began: Some(1_000),
    chat: Some(ROOM),
    via: Some("road-a".to_owned()),
    job: true,
    ..Line::default()
  };

  assert_eq!(
    Asker::of_line(&line, Some(&line.room(-200))),
    Asker {
      room: Some(-200),
      via: None,
      agent_name: Some("agent-a".to_owned()),
      began: Some(1_000),
      by: Some(format!("chat:{ROOM}")),
      job: true,
      from: None,
      session: None,
    },
  );
  assert_eq!(Line::default().room(ROOM).via, None);
  assert_eq!(
    line.room(ROOM),
    Room {
      chat: ROOM,
      via: Some("road-a".to_owned())
    },
  );
}

#[test]
fn the_receivers_answer_says_the_lines_the_refusal_or_that_nothing_came_back() {
  assert_eq!(answered(SENDS_PATH, 200, &json!({ "lines": ["sent"] })), Ok(vec!["sent".to_owned()]));
  assert_eq!(
    answered(SENDS_PATH, 200, &json!({ "lines": ["one went"], "refusal": "the other did not" })),
    Err(Unsent::Refused {
      lines: vec!["one went".to_owned()],
      refusal: "the other did not".to_owned(),
    },),
  );
  assert_eq!(
    answered(SENDS_PATH, 409, &json!({ "error": "nobody answers there" })),
    Err(Unsent::Refused {
      lines: Vec::new(),
      refusal: "nobody answers there".to_owned(),
    },),
  );
  assert_eq!(answered(SENDS_PATH, 502, &Value::Null), Err(Unsent::Untaken(502)));
  assert!(matches!(answered(SENDS_PATH, 200, &json!({})), Err(Unsent::Unreached(_))));
}

#[test]
fn a_spoken_talk_is_asked_by_its_words_under_the_talk_act() {
  let asked = Asked {
    asker: Asker {
      room: Some(ROOM),
      from: Some("bmo talk".to_owned()),
      session: None,
      ..Asker::default()
    },
    act: Act::Talk(TalkInput {
      chat: None,
      via: None,
      voice: "voice-a".to_owned(),
      text: "Written words.".to_owned(),
      spoken: Some("Spoken words.".to_owned()),
      reply_to: None,
    }),
  };

  assert_eq!(asked.act.tool(), "talk");
  assert_eq!(
    serde_json::to_value(&asked).unwrap(),
    json!({
      "asker": { "room": ROOM, "from": "bmo talk" },
      "tool": "talk",
      "input": { "voice": "voice-a", "text": "Written words.", "spoken": "Spoken words." },
    }),
  );
}

#[tokio::test]
async fn a_line_of_several_lines_asked_of_a_receiver_that_does_not_answer_ends_within_its_bound() {
  // A receiver that takes every request whole and never answers it.
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = format!("http://{}", listener.local_addr().unwrap());
  let heard = Arc::new(Mutex::new(Vec::<u8>::new()));
  let held = heard.clone();
  let silent = tokio::spawn(async move {
    let (mut connection, _) = listener.accept().await.unwrap();
    let mut read = vec![0_u8; 4096];

    // Everything the call writes is read, and the connection is held until the call lets it go.
    while let Ok(count) = connection.read(&mut read).await {
      if count == 0 {
        break;
      }

      held.lock().unwrap().extend_from_slice(&read[..count]);
    }
  });
  let receiver = Service {
    address,
    token: Some("the-token".to_owned()),
    ..Service::default()
  };
  let text = (1..=9).map(|line| format!("line {line} of the words")).collect::<Vec<_>>().join("\n");
  let asked = Asked {
    asker: Asker {
      room: Some(ROOM),
      via: Some("road-a".to_owned()),
      from: Some("bmo room say".to_owned()),
      session: None,
      ..Asker::default()
    },
    act: Act::Say(SayInput {
      chat: None,
      via: None,
      text,
      reply: false,
      reply_to: None,
      as_is: vec![],
    }),
  };

  let ended = tokio::time::timeout(
    Duration::from_secs(10),
    ask_within(&receiver, &asked, Duration::from_millis(200)),
  )
  .await
  .expect("the call ends by its own bound");

  // The call has let its connection go, so the receiver has read the whole of what it wrote.
  tokio::time::timeout(Duration::from_secs(10), silent)
    .await
    .expect("the call let its connection go")
    .unwrap();

  let Err(Unsent::Unreached(why)) = ended else {
    panic!("the call is refused as unanswered: {ended:?}")
  };

  assert!(why.contains("did not answer /sends within 1 seconds"), "{why}");
  assert!(String::from_utf8_lossy(&heard.lock().unwrap()).contains("line 9 of the words"));
}

#[test]
fn a_phrase_of_as_is_must_stand_in_the_acts_own_words() {
  let absent = |as_is: &[&str]| {
    let act = Act::Say(SayInput {
      chat: None,
      via: None,
      text: "the meeting moved".to_owned(),
      reply: false,
      reply_to: None,
      as_is: as_is.iter().map(|phrase| (*phrase).to_owned()).collect(),
    });

    act.absent_as_is().map(str::to_owned)
  };

  assert_eq!(absent(&["meeting moved"]), None);
  assert_eq!(absent(&["meeting moved", "Meeting"]), Some("Meeting".to_owned()));
  assert_eq!(absent(&[" "]), Some(" ".to_owned()));
}
